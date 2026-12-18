"""Run from the repository root. Only copy installers into the transfer directory."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def checksum(path):
    digest = hashlib.sha256()
    with path.open("rb") as data:
        for block in iter(lambda: data.read(1024 * 1024), b""):
            digest.update(block)
    return f"{digest.hexdigest()}  {path.name}\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=("build", "verify"))
    parser.add_argument("--debug", action="store_true", help="use a local debug build")
    args = parser.parse_args()
    workspace = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"]))
    version = next(p["version"] for p in workspace["packages"] if p["name"] == "mogu-desktop")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected numeric major.minor.patch for MSI and CFBundleVersion")
    suffix = {"darwin": "macos-arm64.dmg", "win32": "windows-x64.msi"}[sys.platform]
    profile = "debug" if args.debug else "release"
    target = Path(workspace["target_directory"]) / profile
    folder = Path(".scratch", profile).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    installer = folder / f"Mogu-{version}-{suffix}"
    manifest = folder / (installer.name + ".sha256")
    if args.action == "verify" and manifest.read_text(encoding="ascii") != checksum(installer):
        raise ValueError("Installer checksum mismatch")

    with tempfile.TemporaryDirectory(prefix="Mogu package ") as temp:
        tmp = Path(temp)
        if sys.platform == "darwin":
            import macos
            if args.action == "build":
                macos.build(target / "mogu", version, installer, tmp)
            else:
                exe = macos.install(installer, version, tmp)
                subprocess.run([sys.executable, "tools/smoke.py", exe], check=True)
                if os.environ.get("GITHUB_ACTIONS") == "true":
                    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
                        raise RuntimeError("Normal startup requires a fresh GitHub-hosted runner")
                    subprocess.run(["xcrun", "swift", HERE / "launch.swift", exe],
                                   cwd=tmp, timeout=140, check=True)
        else:
            subprocess.run(["pwsh", "-NoProfile", "-File", HERE / "windows.ps1",
                            args.action, version, installer, target / "mogu.exe",
                            sys.executable], cwd=tmp, check=True)

    if args.action == "build":
        manifest.write_bytes(checksum(installer).encode("ascii"))
    elif manifest.read_text(encoding="ascii") != checksum(installer):
        raise ValueError("Installer changed during verification")
    print(installer.name)


if __name__ == "__main__":
    main()
