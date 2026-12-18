"""Issue worktrees and pull requests for the GitHub repository at origin."""

import json
from pathlib import Path
import re
import subprocess
import sys


BASE = "origin/main"
JOBS = {"Rust (macos-latest)", "Rust (windows-latest)"}
PR_FIELDS = (
    "number,url,state,isDraft,headRefName,headRefOid,baseRefName,isCrossRepository,"
    "mergeStateStatus,reviewDecision,reviewRequests,latestReviews,statusCheckRollup,"
    "closingIssuesReferences,mergeCommit"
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


def branch_issue(branch):
    # Orca can prepend a user namespace to a new worktree's branch.
    match = re.fullmatch(r"(?:[\w.-]+/)?issue[/-]([1-9][0-9]*)(?:-[a-z0-9-]+)?", branch)
    if not match:
        raise SystemExit("Use an issue/<number> branch. Publishing main or detached HEAD is disabled.")
    return int(match[1])


def open_issue(repo, number):
    issue = json.loads(output("gh", "api", "--hostname", "github.com",
                              f"repos/{repo}/issues/{number}"))
    if "pull_request" in issue or issue["state"] != "open" or issue["number"] != number:
        raise SystemExit(f"Expected open issue #{number} in {repo}.")
    return issue


def fetch_main():
    subprocess.run(["git", "fetch", "--no-tags", "origin",
                    "refs/heads/main:refs/remotes/origin/main"], check=True)


def start(number, path, primary):
    repo = repository()
    issue = open_issue(repo, number)
    branch = f"issue/{number}"
    if git("ls-remote", "--heads", "origin", f"refs/heads/{branch}"):
        raise SystemExit(f"{branch} already exists on origin. Resume the existing branch.")
    dest = path or primary.with_name(f"{primary.name}-issue-{number}")
    fetch_main()
    subprocess.run(["git", "worktree", "add", "--no-track", "-b", branch,
                    str(dest.resolve()), BASE], check=True)
    print(issue["html_url"], branch, dest.resolve())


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


def existing_pr(repo, branch):
    results = json.loads(gh(repo, "pr", "list", "--head", branch, "--state", "open",
                            "--json", "number,isCrossRepository,headRefName,baseRefName,url"))
    same = [pr for pr in results if not pr["isCrossRepository"] and pr["headRefName"] == branch]
    if len(same) > 1 or (same and same[0]["baseRefName"] != "main"):
        raise SystemExit("Unexpected open pull request for this branch.")
    return same[0] if same else None


def publish(args, check):
    branch = git("branch", "--show-current")
    number = branch_issue(branch)
    repo = repository()
    commit = clean_head()
    issue = open_issue(repo, number)
    fetch_main()
    if not git("diff", "--name-only", BASE + "...HEAD"):
        raise SystemExit("No changes relative to origin/main.")
    current = existing_pr(repo, branch)
    if current:
        linked_issue(pull_request(repo, current["number"]))
    else:
        if not args.body_file:
            raise SystemExit("Pass --body-file for the new pull request.")
        description = body(args.body_file) + f"\n\nCloses #{number}\n"
    check()
    if clean_head() != commit or git("branch", "--show-current") != branch:
        raise SystemExit("Checkout changed during validation.")
    subprocess.run(["git", "push", "--no-follow-tags", "origin",
                    f"{commit}:refs/heads/{branch}"], check=True)
    if current:
        print(current["url"])
        return
    print(gh(repo, "pr", "create", "--base", "main", "--head", branch, "--title",
             args.title or issue["title"], "--body-file", "-", input=description))


def pull_request(repo, number):
    return json.loads(gh(repo, "pr", "view", str(number), "--json", PR_FIELDS))


def linked_issue(pr):
    if pr["isCrossRepository"] or pr["baseRefName"] != "main":
        raise SystemExit("Expected an in-repository pull request targeting main.")
    number = branch_issue(pr["headRefName"])
    issue_url = pr["url"].rsplit("/pull/", 1)[0] + f"/issues/{number}"
    if not any(item.get("url") == issue_url for item in pr["closingIssuesReferences"]):
        raise SystemExit(f"Missing closing link for #{number}.")
    return number


def check_merge(pr, reviewed):
    number = linked_issue(pr)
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
    return number


def merge(repo, pr, reviewed):
    open_issue(repo, check_merge(pr, reviewed))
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
            raise SystemExit("Expected at most one unlocked worktree at the merged PR head.")
        checkout = path
    return checkout


def finish(pr, primary):
    if Path.cwd() != primary or pr["state"] != "MERGED":
        raise SystemExit("Run finish from the primary worktree after the PR is merged.")
    linked_issue(pr)
    branch = pr["headRefName"]
    ref = "refs/heads/" + branch
    head = pr["headRefOid"]
    result = (pr.get("mergeCommit") or {}).get("oid")
    if not all(isinstance(oid, str) and re.fullmatch("[0-9a-f]{40}", oid) for oid in (head, result)):
        raise SystemExit("Expected full PR head and merge commit SHAs.")
    fetch_main()
    # A squash leaves the PR head outside main. Verify the two identities separately.
    if subprocess.run(["git", "merge-base", "--is-ancestor", result,
                       "refs/remotes/" + BASE]).returncode:
        raise SystemExit("PR merge commit is not in origin/main.")
    # A case-insensitive filesystem can resolve a renamed branch under its former spelling.
    local = git("for-each-ref", "--ignore-case",
                "--format=%(refname)%09%(objectname)%09%(symref)", ref)
    if local != f"{ref}\t{head}\t":
        raise SystemExit("Local branch has changed since the merge.")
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
    work.add_argument("issue", type=number)
    work.add_argument("--path", type=Path)
    prs = actions.add_parser("pr").add_subparsers(dest="operation", required=True)
    create = prs.add_parser("create")
    create.add_argument("--title")
    create.add_argument("--body-file", type=Path)
    prs.add_parser("status").add_argument("pr", type=number, nargs="?")
    integrate = prs.add_parser("merge")
    integrate.add_argument("pr", type=number)
    integrate.add_argument("--reviewed", required=True, help="Full commit SHA reviewed")
    actions.add_parser("finish").add_argument("pr", type=number)


def run(args, primary, check):
    if args.action == "start":
        start(args.issue, args.path, primary)
    elif args.action == "issue":
        issue_command(args)
    elif args.action == "finish":
        repo = repository()
        finish(pull_request(repo, args.pr), primary)
    elif args.operation == "create":
        publish(args, check)
    else:
        repo = repository()
        pr = pull_request(repo, args.pr or git("branch", "--show-current"))
        if args.operation == "status":
            print(json.dumps(pr, ensure_ascii=False, indent=2))
        else:
            merge(repo, pr, args.reviewed)
