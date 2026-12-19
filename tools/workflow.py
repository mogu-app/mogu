"""Local worktrees, develop pushes and release-only pull requests."""

from io import BytesIO
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile


BASE = "origin/main"
DEVELOP = "origin/develop"
VERSION = r"v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"
HOTFIX = "hotfix/" + VERSION
REQUIRED_CHECKS = {
    ("Rust CI", "Rust (macos-latest)"),
    ("Rust CI", "Rust (windows-latest)"),
    ("Release policy", "Release candidate"),
}
PR_FIELDS = (
    "number,title,url,state,isDraft,headRefName,headRefOid,baseRefName,isCrossRepository,"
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


def require_version(version):
    if not re.fullmatch(VERSION, version):
        raise SystemExit("Expected a release version such as v0.1.0.")


def start(name, path, primary, hotfix=False):
    if hotfix:
        require_version(name)
        branch = "hotfix/" + name
        fetch("main")
        base = "refs/remotes/" + BASE
    else:
        branch = task_branch(name)
        base = "refs/heads/develop"
        if subprocess.run(["git", "show-ref", "--verify", "--quiet", base]).returncode:
            fetch("develop")
            base = "refs/remotes/" + DEVELOP
    dest = path or primary.with_name(f"{primary.name}-{branch.replace('/', '-')}")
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


def validate_checkout(branch, commit, check):
    check()
    if git("branch", "--show-current") != branch or clean_head() != commit:
        raise SystemExit("Checkout changed during validation.")


def push(commit, branch):
    subprocess.run(["git", "push", "--no-follow-tags", "origin",
                    f"{commit}:refs/heads/{branch}"], check=True)


def publish(check):
    if git("branch", "--show-current") != "develop":
        raise SystemExit("Run from develop. Keep task branches local.")
    commit = clean_head()
    repository()
    validate_checkout("develop", commit, check)
    fetch("main")
    require_ancestor(BASE, commit)
    push(commit, "develop")


def desktop_version(root=Path(".")):
    # Resolve the same inherited package version as packaging/package.py.
    if not (root / "Cargo.toml").is_file():
        raise SystemExit("Missing workspace Cargo.toml.")
    cargo = shutil.which("cargo") or output("rustup", "which", "cargo")
    metadata = output(cargo, "metadata", "--locked", "--no-deps", "--format-version=1", cwd=root)
    try:
        packages = json.loads(metadata)["packages"]
        version, = (p["version"] for p in packages if p["name"] == "mogu-desktop")
    except (TypeError, KeyError, ValueError) as error:
        raise SystemExit("Expected exactly one mogu-desktop package in Cargo metadata.") from error
    return version


def desktop_version_at(commit):
    # The operator's current worktree may contain a different version.
    if not re.fullmatch("[0-9a-f]{40}", commit):
        raise SystemExit("Expected a full commit SHA.")
    archive = subprocess.check_output(["git", "archive", "--format=zip", commit])
    with tempfile.TemporaryDirectory() as directory, ZipFile(BytesIO(archive)) as snapshot:
        snapshot.extractall(directory)
        return desktop_version(Path(directory))


def require_desktop_version(version, actual):
    if version != f"v{actual}":
        raise SystemExit(f"Release {version} does not match mogu-desktop v{actual}.")


def require_isolated_hotfix(base, head):
    # CI sees origin/develop. The publisher may also have unpublished local work.
    refs = git("for-each-ref", "--format=%(refname)", "refs/heads/develop",
               "refs/remotes/" + DEVELOP)
    for ref in refs.splitlines():
        for common in git("merge-base", "--all", ref, head).splitlines():
            require_ancestor(common, base)


def check_release_source(branch, commit, version, *, publishing_hotfix=False):
    if publishing_hotfix:
        fetch("main")
    else:
        fetch("main", branch)
        if commit != git("rev-parse", "refs/remotes/origin/" + branch):
            raise SystemExit(f"Expected the current published head of {branch}.")
    require_ancestor(BASE, commit)
    if branch != "develop":
        require_isolated_hotfix(BASE, commit)
    if not git("diff", "--name-only", BASE, commit):
        raise SystemExit("No changes relative to origin/main.")
    if git("ls-remote", "--tags", "origin", "refs/tags/" + version):
        raise SystemExit("This version already has a tag.")


def open_release(repo, branch, version):
    results = json.loads(gh(repo, "pr", "list", "--state", "open", "--base", "main",
                            "--limit", "100", "--json", "number,title,isCrossRepository,headRefName,url"))
    if len(results) >= 100:
        raise SystemExit("Cannot verify all open pull requests targeting main.")
    existing = None
    for pr in results:
        head = pr["headRefName"]
        if pr["isCrossRepository"] or (head != "develop" and not head.startswith(("hotfix/", "release/"))):
            continue
        # A pending regular release can wait while a different version ships urgently.
        if branch != "develop" and head == "develop" and pr["title"] != "Mogu " + version:
            continue
        if existing or head != branch or pr["title"] != "Mogu " + version:
            raise SystemExit("Resolve the existing release pull request first.")
        existing = pr
    return existing


def release(args, check):
    branch = git("branch", "--show-current")
    if branch != "develop" and not re.fullmatch(HOTFIX, branch):
        raise SystemExit("Run from develop or a hotfix/vX.Y.Z branch.")
    require_version(args.version)
    if branch != "develop" and branch != "hotfix/" + args.version:
        raise SystemExit("Hotfix branch must match the release version.")
    commit = clean_head()
    require_desktop_version(args.version, desktop_version())
    repo = repository()
    validate_checkout(branch, commit, check)
    check_release_source(branch, commit, args.version, publishing_hotfix=branch != "develop")
    existing = open_release(repo, branch, args.version)
    description = None if existing else body(args.body_file)
    if branch != "develop":
        push(commit, branch)
    if existing:
        print(existing["url"])
        return
    print(gh(repo, "pr", "create", "--base", "main", "--head", branch, "--title",
             "Mogu " + args.version, "--body-file", "-", input=description))


def pull_request(repo, number):
    return json.loads(gh(repo, "pr", "view", str(number), "--json", PR_FIELDS))


def check_merge(pr, reviewed):
    version = pr["title"].removeprefix("Mogu ")
    if (pr["isCrossRepository"] or pr["baseRefName"] != "main"
            or pr["title"] != "Mogu " + version or not re.fullmatch(VERSION, version)
            or pr["headRefName"] not in ("develop", "hotfix/" + version)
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
            passed.add((run.get("workflowName"), run["name"]))
        elif run.get("state") != "SUCCESS":
            raise SystemExit("All commit statuses must pass.")
    if not REQUIRED_CHECKS.issubset(passed):
        raise SystemExit("Both macOS and Windows CI and the release policy check must pass.")
    return version


def require_develop_retention(repo):
    auto_delete = output("gh", "api", "--hostname", "github.com", "repos/" + repo,
                         "--jq", ".delete_branch_on_merge")
    if auto_delete != "false":
        raise SystemExit("Disable 'Automatically delete head branches' in GitHub repository "
                         "settings before merging to preserve develop.")


def require_available_release(repo, tag):
    # Include drafts, which may not have a tag yet.
    releases = output("gh", "api", f"repos/{repo}/releases?per_page=100",
                      "--paginate", "--jq", ".[].tag_name")
    if tag in releases.splitlines():
        raise SystemExit(f"A release or draft already exists for {tag}.")


def merge(repo, pr, reviewed):
    version = check_merge(pr, reviewed)
    branch = pr["headRefName"]
    check_release_source(branch, reviewed, version)
    require_desktop_version(version, desktop_version_at(reviewed))
    existing = open_release(repo, branch, version)
    if not existing or existing["number"] != pr["number"]:
        raise SystemExit("Expected the same open release pull request.")
    if branch == "develop":
        require_develop_retention(repo)
    require_available_release(repo, version)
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


def finish(name, primary, *, local_only=False):
    if Path.cwd() != primary and git("branch", "--show-current") != "develop":
        raise SystemExit("Run finish from develop or the primary worktree.")
    branch = task_branch(name)
    ref = "refs/heads/" + branch
    head = git("rev-parse", "--verify", ref)
    if local_only:
        require_ancestor(head, "refs/heads/develop")
    else:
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
    if local_only:
        # Keep the branch until the integration has also reached the remote.
        return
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
    work.add_argument("--hotfix", action="store_true", help="Start hotfix/vX.Y.Z from origin/main")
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
    cleanup = actions.add_parser("finish")
    cleanup.add_argument("name")
    cleanup.add_argument("--local", action="store_true",
                         help="Remove a clean worktree after local develop integration, keeping its branch")


def run(args, primary, check):
    if args.action == "start":
        start(args.name, args.path, primary, args.hotfix)
    elif args.action == "issue":
        issue_command(args)
    elif args.action == "finish":
        finish(args.name, primary, local_only=args.local)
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
