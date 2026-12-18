"""Local worktree context and common checks for Mogu. Python 3.9+, Git."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys


def git(*args):
    return subprocess.check_output(["git", *args], text=True).rstrip("\n")


def main_root():
    # Git lists the primary worktree first, even when run in a linked one.
    entries = subprocess.check_output(["git", "worktree", "list", "--porcelain", "-z"])
    first = os.fsdecode(entries.split(b"\0", 1)[0])
    if not first.startswith("worktree "):
        raise SystemExit("Cannot identify the primary worktree.")
    return Path(first[len("worktree "):]).resolve()


def check():
    private = git("ls-files", "--", "docs/local", ".scratch")
    if private:
        raise SystemExit("Private paths in Git index:\n" + private)
    for path in ("docs/local/PRD.md", ".scratch/report.md"):
        subprocess.run(["git", "check-ignore", "-q", "--", path], check=True)
    commands = [["git", "diff", "--check"], ["git", "diff", "--cached", "--check"]]
    if subprocess.run(["git", "show-ref", "--verify", "--quiet", "refs/heads/main"]).returncode == 0:
        commands.append(["git", "diff", "--check", "refs/heads/main...HEAD"])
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
    actions.add_parser("check")
    args = parser.parse_args()

    root = Path(git("rev-parse", "--show-toplevel")).resolve()
    os.chdir(root)
    if args.action == "check":
        check()
        return
    primary = main_root()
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
