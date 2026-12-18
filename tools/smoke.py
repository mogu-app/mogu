"""Run Mogu's offline calendar check twice from fresh working directories."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def smoke(binary, probe_credentials=False):
    executable = binary.resolve(strict=True)
    command = [str(executable), "--smoke-test"]
    if probe_credentials:
        command.append("--probe-credentials")
    for attempt in (1, 2):
        with tempfile.TemporaryDirectory() as folder:
            start = time.monotonic()
            subprocess.run(command, cwd=folder, timeout=45, check=True)
            if not (Path(folder) / "mogu-window-ready").is_file():
                raise SystemExit("Mogu exited before confirming its first frame")
            if not (Path(folder) / "mogu-calendar-ready").is_file():
                raise SystemExit("Mogu did not complete the four calendar checks")
            if probe_credentials and not (Path(folder) / "mogu-vault-ready").is_file():
                raise SystemExit("Temporary system credential check failed")
            elapsed = time.monotonic() - start
            print(f"Mogu launch {attempt} rendered ko/en × light/dark, exited in {elapsed:.2f} s")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    name = "mogu.exe" if sys.platform == "win32" else "mogu"
    parser.add_argument("binary", nargs="?", type=Path, default=Path("target/debug") / name)
    parser.add_argument("--probe-credentials", action="store_true",
                        help="Round-trip a temporary credential on a debug CI runner")
    args = parser.parse_args()
    smoke(args.binary, args.probe_credentials)
