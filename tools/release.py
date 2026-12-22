"""Sign and publish the verified installers from a main push. Never edit a tag or release."""

import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import workflow


def verified_assets(folder, version, *, signed):
    """Return the installers to sign or, after signing, all six files to publish."""
    installers = [folder / f"Mogu-{version}-{suffix}"
                  for suffix in ("macos-arm64.dmg", "windows-x64.msi")]
    manifests = [path.with_name(path.name + ".sha256") for path in installers]
    signatures = [path.with_name(path.name + ".minisig") for path in installers]
    files = installers + manifests + (signatures if signed else [])
    if set(folder.iterdir()) != set(files) or any(
            path.is_symlink() or not path.is_file() for path in files):
        raise SystemExit("Unexpected or missing installer, checksum or signature.")
    for installer, manifest in zip(installers, manifests):
        digest = hashlib.sha256(installer.read_bytes()).hexdigest()
        if manifest.read_bytes() != f"{digest}  {installer.name}\n".encode("ascii"):
            raise SystemExit(f"Invalid checksum for {installer.name}.")
    if signed:
        public_key = os.environ.get("MOGU_UPDATE_PUBLIC_KEY", "")
        if not re.fullmatch(r"RW[QRST][A-Za-z0-9+/]{53}", public_key):
            raise SystemExit("Expected a minisign Ed25519 public key.")
        for installer, sig in zip(installers, signatures):
            comment = minisign("-V", "-H", "-Q", "-P", public_key, "-x", sig, "-m", installer)
            if comment.rstrip(b"\r\n") != f"version:{version}".encode("ascii"):
                raise SystemExit(f"Wrong signed version for {installer.name}.")
    return files if signed else installers


def minisign(*args):
    try:
        return subprocess.run(["minisign", *args], stdin=subprocess.DEVNULL, capture_output=True,
                              check=True, timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        raise SystemExit("Minisign failed. Check the installer, signature and signing keys.") from None


def release_target():
    sha = os.environ["GITHUB_SHA"]
    if (os.environ["GITHUB_EVENT_NAME"] != "push" or os.environ["GITHUB_REF"] != "refs/heads/main"
            or not re.fullmatch("[0-9a-f]{40}", sha) or workflow.git("rev-parse", "HEAD") != sha):
        raise SystemExit("Expected the exact main push commit.")
    version = workflow.desktop_version()
    if not re.fullmatch(workflow.VERSION, f"v{version}"):
        raise SystemExit("Expected a numeric desktop release version.")
    return sha, version


def sign(folder):
    # Keep signing credentials out of Git, gh and even minisign's environment.
    secret = os.environ.pop("MOGU_UPDATE_SECRET_KEY", "")
    if not secret.strip():
        raise SystemExit("Missing MOGU_UPDATE_SECRET_KEY.")
    _, version = release_target()
    installers = verified_assets(folder, version, signed=False)
    with tempfile.TemporaryDirectory() as tmp:
        key = Path(tmp) / "minisign.key"
        with os.fdopen(os.open(key, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w",
                       encoding="utf-8") as handle:
            handle.write(secret.rstrip() + "\n")
        for installer in installers:
            minisign("-S", "-s", key, "-t", f"version:{version}", "-m", installer)


def publish(folder):
    sha, version = release_target()
    tag = f"v{version}"
    files = verified_assets(folder, version, signed=True)
    repo = os.environ["GITHUB_REPOSITORY"]
    workflow.require_available_release(repo, tag)

    # Create-only reservation. A racing push or pre-existing tag must stop publication.
    created = workflow.output("gh", "api", f"repos/{repo}/git/refs", "--method", "POST",
                              "-f", f"ref=refs/tags/{tag}", "-f", f"sha={sha}", "--jq", ".object.sha")
    if created != sha:
        raise SystemExit(f"Could not confirm {tag} at {sha}. Inspect the tag before retrying.")
    try:
        print(workflow.gh(repo, "release", "create", tag, "--verify-tag", "--target", sha,
                          "--prerelease", "--title", f"Mogu {tag} alpha", "--generate-notes", *files))
        # Mogu checks the GitHub asset digest before installing. Detect missing
        # or incomplete metadata now, without rewriting a published release.
        assets = workflow.output("gh", "api", f"repos/{repo}/releases/tags/{tag}",
                                 "--jq", ".assets[] | [.name, .state, .digest] | @tsv")
        expected = [f"{path.name}\tuploaded\tsha256:{hashlib.sha256(path.read_bytes()).hexdigest()}"
                    for path in files]
        if sorted(assets.splitlines()) != sorted(expected):
            raise SystemExit(f"Check the published assets and SHA-256 digests for {tag}.")
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"Inspect {tag} and any draft before recovering the release.") from error


if __name__ == "__main__":
    if sys.argv[1:] == ["sign"]:
        sign(Path("verified"))
    elif not sys.argv[1:]:
        publish(Path("verified"))
    else:
        raise SystemExit("Expected release.py [sign].")
