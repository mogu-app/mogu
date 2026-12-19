"""Local worktrees, develop pushes and release-only pull requests."""

import json
from pathlib import Path
import re
import shutil
import subprocess
import sys


BASE = "origin/main"
DEVELOP = "origin/develop"
VERSION = r"v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"
JOBS = {"Rust (macos-latest)", "Rust (windows-latest)"}
PR_FIELDS = (
    "number,url,state,isDraft,headRefName,headRefOid,baseRefName,isCrossRepository,"
    "mergeStateStatus,reviewDecision,reviewRequests,latestReviews,statusCheckRollup,"
    "mergeCommit"
)


def output(*args, **kwargs):
    return subprocess.check_output(args, encoding="utf-8", **kwargs).rstrip("\n")


def git(*args):
    return output("git", *args)


def repository():
    # Always address the same repo for push and gh, including in a fork.
    fetch = git("remote", "get-url", "origin")
    push = git("remote", "get-url", "--push", "--all", "origin")
    match = re.fullmatch(
        r"(?:https://github\.com/|git@github\.com:|ssh://git@github\.com/)"
        r"([\w.-]+/[\w.-]+?)(?:\.git)?/?", fetch,
    )
    if not match or fetch != push:
        raise SystemExit("Expected a single matching github.com fetch and push URL for origin.")
    return match[1]


def gh(repo, *args, **kwargs):
    return output("gh", *args, "--repo", "github.com/" + repo, **kwargs)


def task_branch(name):
    # Existing numbered worktrees can finish locally alongside new named ones.
    if re.fullmatch(r"[1-9][0-9]*", name):
        return "issue/" + name
    if not re.fullmatch(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*", name):
        raise SystemExit("Use a short task name such as month-scroll.")
    return "task/" + name


def fetch(*branches):
    subprocess.run(["git", "fetch", "--no-tags", "origin",
                    *(f"refs/heads/{b}:refs/remotes/origin/{b}" for b in branches)], check=True)


def require_ancestor(earlier, later):
    if subprocess.run(["git", "merge-base", "--is-ancestor", earlier, later]).returncode:
        raise SystemExit(f"Expected {earlier} to be included in {later}.")


def start(name, path, primary):
    branch = task_branch(name)
    dest = path or primary.with_name(f"{primary.name}-{branch.replace('/', '-')}")
    base = "refs/heads/develop"
    if subprocess.run(["git", "show-ref", "--verify", "--quiet", base]).returncode:
        fetch("develop")
        base = "refs/remotes/" + DEVELOP
    subprocess.run(["git", "worktree", "add", "--no-track", "-b", branch,
                    str(dest.resolve()), base], check=True)
    print(branch, dest.resolve())


def body(path):
    if str(path) == "-":
        value = sys.stdin.read()
    else:
        resolved = path.resolve()
        parts = [part.casefold() for part in resolved.parts]
        if ("docs", "local") in zip(parts, parts[1:]) or any(
            p == ".env" or p.startswith(".env.") for p in parts
        ):
            raise SystemExit("Use a separate public description.")
        value = resolved.read_text(encoding="utf-8")
    if not value.strip():
        raise SystemExit("A non-empty description is required.")
    return value.strip()


def issue_command(args):
    repo = repository()
    if args.operation == "list":
        flags = ["--milestone", args.milestone] if args.milestone else []
        print(gh(repo, "issue", "list", "--state", args.state, "--limit", "100",
                 "--json", "number,title,state,milestone,url", *flags))
    else:
        print(gh(repo, "issue", "create", "--title", args.title, "--milestone",
                 args.milestone, "--body-file", "-", input=body(args.body_file)))


def clean_head():
    if git("status", "--porcelain", "--untracked-files=all"):
        raise SystemExit("Commit or move pending changes before publishing.")
    return git("rev-parse", "HEAD")


def develop_head():
    if git("branch", "--show-current") != "develop":
        raise SystemExit("Run from develop. Keep task branches local.")
    return clean_head()


def validated_push(commit, branch, check):
    check()
    if develop_head() != commit:
        raise SystemExit("Checkout changed during validation.")
    subprocess.run(["git", "push", "--no-follow-tags", "origin",
                    f"{commit}:refs/heads/{branch}"], check=True)


def publish(check):
    commit = develop_head()
    repository()
    fetch("main")
    require_ancestor(BASE, commit)
    validated_push(commit, "develop", check)


def desktop_version():
    # Resolve the same inherited package version as packaging/package.py.
    if not Path("Cargo.toml").is_file():
        raise SystemExit("Missing workspace Cargo.toml.")
    cargo = shutil.which("cargo") or output("rustup", "which", "cargo")
    metadata = output(cargo, "metadata", "--locked", "--no-deps", "--format-version=1")
    try:
        packages = json.loads(metadata)["packages"]
        version, = (p["version"] for p in packages if p["name"] == "mogu-desktop")
    except (TypeError, KeyError, ValueError) as error:
        raise SystemExit("Expected exactly one mogu-desktop package in Cargo metadata.") from error
    return version


def release(args, check):
    commit = develop_head()
    if not re.fullmatch(VERSION, args.version):
        raise SystemExit("Expected a release version such as v0.1.0.")
    version = desktop_version()
    if args.version != f"v{version}":
        raise SystemExit(f"Release {args.version} does not match mogu-desktop v{version}.")
    branch = "release/" + args.version
    repo = repository()
    fetch("main", "develop")
    if commit != git("rev-parse", DEVELOP):
        raise SystemExit("Publish the reviewed develop commit first.")
    require_ancestor(BASE, commit)
    if not git("diff", "--name-only", BASE, commit):
        raise SystemExit("No changes relative to origin/main.")
    if git("ls-remote", "--tags", "origin", "refs/tags/" + args.version):
        raise SystemExit("This version already has a tag.")
    results = json.loads(gh(repo, "pr", "list", "--state", "open", "--limit", "100",
                            "--json", "number,isCrossRepository,headRefName,baseRefName,url"))
    releases = [pr for pr in results if not pr["isCrossRepository"]
                and pr["headRefName"].startswith("release/")]
    if releases and (len(releases) != 1 or releases[0]["headRefName"] != branch
                     or releases[0]["baseRefName"] != "main"):
        raise SystemExit("Resolve the existing release pull request first.")
    description = None if releases else body(args.body_file)
    validated_push(commit, branch, check)
    if releases:
        print(releases[0]["url"])
        return
    print(gh(repo, "pr", "create", "--base", "main", "--head", branch, "--title",
             "Mogu " + args.version, "--body-file", "-", input=description))


def pull_request(repo, number):
    return json.loads(gh(repo, "pr", "view", str(number), "--json", PR_FIELDS))


def check_merge(pr, reviewed):
    if (pr["isCrossRepository"] or pr["baseRefName"] != "main"
            or not re.fullmatch(r"release/" + VERSION, pr["headRefName"])
            or not re.fullmatch("[0-9a-f]{40}", reviewed)):
        raise SystemExit("Review an in-repository release targeting main at its full SHA.")

    if pr["state"] != "OPEN" or pr["isDraft"] or pr["headRefOid"] != reviewed:
        raise SystemExit("Review the current head of an open, non-draft pull request.")
    if pr["mergeStateStatus"] != "CLEAN":
        raise SystemExit("PR merge state is not clean. Check conflicts and pending checks.")
    if (pr["reviewDecision"] not in ("", None, "APPROVED") or pr["reviewRequests"]
            or any(r["state"] == "CHANGES_REQUESTED" for r in pr["latestReviews"])):
        raise SystemExit("Resolve outstanding reviews before merging.")
    passed = set()
    for run in pr["statusCheckRollup"] or []:
        if run.get("__typename") == "CheckRun":
            if run["status"] != "COMPLETED" or run["conclusion"] != "SUCCESS":
                raise SystemExit("All checks must pass.")
            if run["workflowName"] == "Rust CI":
                passed.add(run["name"])
        elif run.get("state") != "SUCCESS":
            raise SystemExit("All commit statuses must pass.")
    if not JOBS.issubset(passed):
        raise SystemExit("Both macOS and Windows CI must pass.")


def merge(repo, pr, reviewed):
    check_merge(pr, reviewed)
    fetch("main", "develop")
    require_ancestor(BASE, reviewed)
    require_ancestor(reviewed, DEVELOP)
    print(gh(repo, "pr", "merge", str(pr["number"]), "--squash",
             "--match-head-commit", reviewed))


def checkout_for(ref, head):
    checkout = None
    names = (ref.casefold(), ref.removeprefix("refs/heads/").casefold())
    for record in git("worktree", "list", "--porcelain", "-z").split("\0\0"):
        fields = record.split("\0")
        path = Path(fields[0].removeprefix("worktree ")).resolve()
        if "detached" in fields and path.is_dir():
            # Rebase and bisect can temporarily detach HEAD from a branch still in use.
            directory = Path(git("-C", str(path), "rev-parse", "--absolute-git-dir"))
            for name in ("rebase-merge/head-name", "rebase-apply/head-name",
                         "rebase-merge/update-refs", "BISECT_START"):
                state = directory / name
                if state.is_file() and any(line.casefold() in names
                                           for line in state.read_text().splitlines()):
                    raise SystemExit("Branch in use by a detached worktree.")
        current = next((field[7:] for field in fields if field.startswith("branch ")), "")
        if current.casefold() != ref.casefold():
            continue
        if (current != ref or checkout or "HEAD " + head not in fields or not path.is_dir()
                or any(f.split(" ", 1)[0] in ("locked", "prunable") for f in fields)):
            raise SystemExit("Expected at most one unlocked worktree at the integrated task head.")
        checkout = path
    return checkout


def finish(name, primary):
    if Path.cwd() != primary and git("branch", "--show-current") != "develop":
        raise SystemExit("Run finish from develop or the primary worktree.")
    branch = task_branch(name)
    ref = "refs/heads/" + branch
    head = git("rev-parse", "--verify", ref)
    fetch("develop")
    require_ancestor(head, "refs/remotes/" + DEVELOP)

    # A case-insensitive filesystem can resolve a renamed branch under its former spelling.
    local = git("for-each-ref", "--ignore-case",
                "--format=%(refname)%09%(objectname)%09%(symref)", ref)
    if local != f"{ref}\t{head}\t":
        raise SystemExit("Local branch spelling or HEAD changed.")
    path = checkout_for(ref, head)
    if path:
        # Both status and worktree remove can overlook edits hidden by index flags.
        entries = git("-C", str(path), "ls-files", "-v", "-z").split("\0")
        if any(e and (e[0].islower() or e[0] == "S") for e in entries):
            raise SystemExit("Preserve the worktree. Check assume-unchanged and skip-worktree entries.")
        if (path == primary or git("-C", str(path), "symbolic-ref", "HEAD") != ref
                or git("-C", str(path), "status", "--porcelain", "--ignored",
                       "--ignore-submodules=none", "--untracked-files=all")):
            raise SystemExit("Preserve the worktree. Check for local or ignored files.")
        subprocess.run(["git", "worktree", "remove", str(path)], check=True)
    if checkout_for(ref, head):
        raise SystemExit("Branch is still checked out.")
    # Compare and delete atomically. An unconditional branch -D could lose a late commit.
    git("update-ref", "--no-deref", "-d", ref, head)
    section = "branch." + branch
    keys = git("config", "--local", "--name-only", "--list", "-z").split("\0")
    if any(key.rpartition(".")[0] == section for key in keys):
        git("config", "--local", "--remove-section", section)


def number(value):
    if not re.fullmatch(r"[1-9][0-9]*", value):
        raise ValueError("Expected a positive number")
    return int(value)


def commands(actions):
    issues = actions.add_parser("issue").add_subparsers(dest="operation", required=True)
    listing = issues.add_parser("list")
    listing.add_argument("--state", choices=["open", "closed", "all"], default="open")
    listing.add_argument("--milestone")
    creation = issues.add_parser("create")
    creation.add_argument("--title", required=True)
    creation.add_argument("--milestone", required=True)
    creation.add_argument("--body-file", type=Path, required=True)
    work = actions.add_parser("start")
    work.add_argument("name")
    work.add_argument("--path", type=Path)
    actions.add_parser("publish")
    prs = actions.add_parser("pr").add_subparsers(dest="operation", required=True)
    create = prs.add_parser("create")
    create.add_argument("version")
    create.add_argument("--body-file", type=Path, required=True)
    prs.add_parser("status").add_argument("pr", type=number)
    integrate = prs.add_parser("merge")
    integrate.add_argument("pr", type=number)
    integrate.add_argument("--reviewed", required=True, help="Full commit SHA reviewed")
    actions.add_parser("finish").add_argument("name")


def run(args, primary, check):
    if args.action == "start":
        start(args.name, args.path, primary)
    elif args.action == "issue":
        issue_command(args)
    elif args.action == "finish":
        finish(args.name, primary)
    elif args.action == "publish":
        publish(check)
    elif args.operation == "create":
        release(args, check)
    else:
        repo = repository()
        pr = pull_request(repo, args.pr)
        if args.operation == "status":
            print(json.dumps(pr, ensure_ascii=False, indent=2))
        else:
            merge(repo, pr, args.reviewed)
