"""Regenerate the checked-in Windows ICO on macOS with sips."""
from pathlib import Path
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent / "logo/png/mogu-app-icon-light-1024.png"


def resize(size, dest):
    subprocess.run(["sips", "-z", str(size), str(size), SOURCE, "--out", dest],
                   check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    sizes = (16, 24, 32, 48, 64, 128, 256)
    directory = bytearray(struct.pack("<HHH", 0, 1, len(sizes)))
    data = bytearray()
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / "icon.png"
        for size in sizes:
            resize(size, png)
            image = png.read_bytes()
            offset = 6 + 16 * len(sizes) + len(data)
            directory.extend(struct.pack("<BBBBHHII", size % 256, size % 256,
                                         0, 0, 1, 32, len(image), offset))
            data.extend(image)
    (HERE / "Mogu.ico").write_bytes(directory + data)
