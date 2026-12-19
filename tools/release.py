"""Publish the verified installers from a main push. Never edit a tag or release."""

import hashlib
import os
from pathlib import Path
import re
import subprocess

import workflow


def verified_assets(folder, version):
    installers = [folder / f"Mogu-{version}-{suffix}"
                  for suffix in ("macos-arm64.dmg", "windows-x64.msi")]
    manifests = [path.with_name(path.name + ".sha256") for path in installers]
    files = installers + manifests
    if set(folder.iterdir()) != set(files) or any(
            path.is_symlink() or not path.is_file() for path in files):
        raise SystemExit("Expected exactly two installers and their SHA-256 files.")
    for installer, manifest in zip(installers, manifests):
        digest = hashlib.sha256(installer.read_bytes()).hexdigest()
        if manifest.read_bytes() != f"{digest}  {installer.name}\n".encode("ascii"):
            raise SystemExit(f"Invalid checksum for {installer.name}.")
    return files


def publish(folder):
    sha = os.environ["GITHUB_SHA"]
    if (os.environ["GITHUB_EVENT_NAME"] != "push" or os.environ["GITHUB_REF"] != "refs/heads/main"
            or not re.fullmatch("[0-9a-f]{40}", sha) or workflow.git("rev-parse", "HEAD") != sha):
        raise SystemExit("Expected the exact main push commit.")
    version = workflow.desktop_version()
    tag = f"v{version}"
    if not re.fullmatch(workflow.VERSION, tag):
        raise SystemExit("Expected a numeric desktop release version.")
    files = verified_assets(folder, version)

    repo = os.environ["GITHUB_REPOSITORY"]
    # Include drafts, which may not have a tag yet.
    releases = workflow.output("gh", "api", f"repos/{repo}/releases?per_page=100",
                               "--paginate", "--jq", ".[].tag_name")
    if tag in releases.splitlines():
        raise SystemExit(f"A release or draft already exists for {tag}.")

    # Create-only reservation. A racing push or pre-existing tag must stop publication.
    created = workflow.output("gh", "api", f"repos/{repo}/git/refs", "--method", "POST",
                              "-f", f"ref=refs/tags/{tag}", "-f", f"sha={sha}", "--jq", ".object.sha")
    if created != sha:
        raise SystemExit(f"Could not confirm {tag} at {sha}. Inspect the tag before retrying.")
    try:
        print(workflow.gh(repo, "release", "create", tag, "--verify-tag", "--target", sha,
                          "--prerelease", "--title", f"Mogu {tag} alpha", "--generate-notes", *files))
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"Inspect {tag} and any draft before recovering the release.") from error


if __name__ == "__main__":
    publish(Path("verified"))
