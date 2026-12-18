"""Start Mogu twice with no credentials and verify GPUI's first frame and exit."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def smoke(binary):
    executable = binary.resolve(strict=True)
    for attempt in (1, 2):
        with tempfile.TemporaryDirectory() as folder:
            start = time.monotonic()
            subprocess.run([str(executable), "--smoke-test"], cwd=folder,
                           timeout=45, check=True)
            if not (Path(folder) / "mogu-window-ready").is_file():
                raise SystemExit("Mogu exited before confirming its first frame")
            elapsed = time.monotonic() - start
            print(f"Mogu launch {attempt} rendered and exited in {elapsed:.2f} s")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    name = "mogu.exe" if sys.platform == "win32" else "mogu"
    parser.add_argument("binary", nargs="?", type=Path, default=Path("target/debug") / name)
    smoke(parser.parse_args().binary)
