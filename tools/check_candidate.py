"""Read-only checks on the proposed main merge, before building a release."""
import json
import os
from pathlib import Path
import re

import workflow as wf


def version_tuple(tag):
    if not re.fullmatch(wf.VERSION, tag):
        raise SystemExit("Expected a numeric vX.Y.Z release tag.")
    return tuple(map(int, tag[1:].split(".")))


def validate(pr, candidate, previous, tags):
    base, head = pr["base"], pr["head"]
    if (base["ref"] != "main" or not head.get("repo")
            or head["repo"]["id"] != base["repo"]["id"]
            or head["ref"] not in ("develop", f"hotfix/{candidate}")):
        raise SystemExit("Only develop or a matching hotfix/vX.Y.Z in this repo may release to main.")
    if pr["title"] != f"Mogu {candidate}":
        raise SystemExit("PR title must match the desktop version: Mogu " + candidate)
    version = version_tuple(candidate)
    if any(n > limit for n, limit in zip(version, (255, 255, 65535))):
        raise SystemExit("Version exceeds MSI limits.")
    if version <= version_tuple(previous) or any(
        version <= version_tuple(tag) for tag in tags if re.fullmatch(wf.VERSION, tag)
    ):
        raise SystemExit("Increase the version beyond main and all published versions.")


def check(pr):
    base, head = pr["base"]["sha"], pr["head"]["sha"]
    wf.require_ancestor(base, head)
    candidate = "v" + wf.desktop_version()
    previous = "v" + wf.desktop_version_at(base)
    validate(pr, candidate, previous, wf.git("tag", "--list", "v*").splitlines())
    if pr["head"]["ref"].startswith("hotfix/"):
        # Sharing unpublished ancestry with develop would ship unrelated work.
        common = wf.git("merge-base", "--all", wf.DEVELOP, head)
        for ref in common.splitlines():
            wf.require_ancestor(ref, base)


if __name__ == "__main__":
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    check(event["pull_request"])
