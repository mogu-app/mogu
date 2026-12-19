"""Mogu development workflow. Python 3.9+, Git and gh for GitHub operations."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
import workflow
from workflow import git


def main_root():
    # Git lists the primary worktree first, even when run in a linked one.
    entries = subprocess.check_output(["git", "worktree", "list", "--porcelain", "-z"])
    first = os.fsdecode(entries.split(b"\0", 1)[0])
    if not first.startswith("worktree "):
        raise SystemExit("Cannot identify the primary worktree.")
    return Path(first[len("worktree "):]).resolve()


def check():
    protected = [":(icase)docs/local", ":(icase).scratch", ":(icase,glob)**/.env",
                 ":(icase,glob)**/.env.*", ":(exclude,icase,glob)**/.env.example"]
    private = git("ls-files", "--", *protected)
    if private:
        raise SystemExit("Private paths in Git index:\n" + private)
    for path in ("docs/local/PRD.md", ".scratch/report.md"):
        subprocess.run(["git", "check-ignore", "-q", "--", path], check=True)
    commands = [["git", "diff", "--check"], ["git", "diff", "--cached", "--check"]]
    for ref in ["refs/remotes/origin/main", "refs/heads/main"]:
        if subprocess.run(["git", "show-ref", "--verify", "--quiet", ref]).returncode == 0:
            # A local root rewrite can temporarily precede its publication.
            # Compare the complete trees when no shared base exists.
            shared = subprocess.run(["git", "merge-base", ref, "HEAD"],
                                    stdout=subprocess.DEVNULL, check=False)
            if shared.returncode not in (0, 1):
                raise SystemExit("Could not verify the history baseline.")
            commands.append(["git", "diff", "--check",
                             ref + ("...HEAD" if shared.returncode == 0 else "..HEAD")])
            if git("rev-list", "-1", ref + "..HEAD", "--", *protected):
                raise SystemExit("Private paths found in branch history.")
            break
    commands.append([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tools"])
    if Path("Cargo.toml").is_file():
        # A standalone rustup install may not expose the Cargo and Clippy proxies.
        if not shutil.which("cargo") and shutil.which("rustup"):
            cargo = subprocess.check_output(["rustup", "which", "cargo"], text=True).strip()
            os.environ["PATH"] = str(Path(cargo).parent) + os.pathsep + os.environ.get("PATH", "")
        commands.extend([
            ["cargo", "fmt", "--all", "--", "--check"],
            ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ["cargo", "test", "--locked", "--workspace"],
        ])
    else:
        print("SKIP Cargo: no root Cargo.toml", flush=True)
    for command in commands:
        print("+", " ".join(command), flush=True)
        subprocess.run(command, check=True)
    print("Common checks passed. Review untracked files and run task-specific checks.")


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("context")
    actions.add_parser("read").add_argument("document", choices=["PRD", "ROADMAP"])
    actions.add_parser("check").add_argument("--offline", action="store_true",
                                            help=argparse.SUPPRESS)
    workflow.commands(actions)
    args = parser.parse_args()
    if getattr(args, "body_file", None) and str(args.body_file) != "-":
        args.body_file = args.body_file.resolve()
    if getattr(args, "path", None):
        args.path = args.path.resolve()

    root = Path(git("rev-parse", "--show-toplevel")).resolve()
    os.chdir(root)
    if args.action == "check":
        check()
        return
    primary = main_root()
    if args.action not in ("context", "read"):
        workflow.run(args, primary, check)
        return
    local = primary / "docs" / "local"
    if args.action == "context":
        print("Worktree:", root, "(primary)" if root == primary else "(linked)")
        print("Branch:", git("branch", "--show-current") or "(detached)")
        print("HEAD:", git("rev-parse", "HEAD"))
        print("Primary:", primary)
        print("Planning:", local if local.is_dir() else "unavailable (optional)")
        return

    path = local / (args.document + ".md")
    if not path.is_file() or path.resolve() != path:
        raise SystemExit("Missing or linked private document. Use the assigned spec.")
    sys.stdout.write(path.read_text(encoding="utf-8"))


if __name__ == "__main__":
    try:
        run()
    except (OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
