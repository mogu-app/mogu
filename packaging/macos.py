"""Build and inspect the Apple silicon disk image."""
from pathlib import Path
import plistlib
import shutil
import subprocess

from icon import resize


def run(*args):
    subprocess.run(args, check=True)


def info(version):
    return {
        "CFBundleIdentifier": "io.github.mogu-app.mogu",
        "CFBundleName": "Mogu",
        "CFBundleDisplayName": "Mogu",
        "CFBundlePackageType": "APPL",
        "CFBundleExecutable": "mogu",
        "CFBundleIconFile": "Mogu.icns",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "NSHighResolutionCapable": True,
    }


def inspect(app, version):
    contents = app / "Contents"
    allowed = {"Contents/Info.plist", "Contents/MacOS/mogu",
               "Contents/Resources/Mogu.icns", "Contents/_CodeSignature/CodeResources"}
    entries = list(app.rglob("*"))
    if (any(p.is_symlink() for p in entries)
            or {p.relative_to(app).as_posix() for p in entries if not p.is_dir()} != allowed):
        raise ValueError("Unexpected app bundle contents")
    exe = contents / "MacOS/mogu"
    icon = contents / "Resources/Mogu.icns"
    if plistlib.loads((contents / "Info.plist").read_bytes()) != info(version):
        raise ValueError("Unexpected app metadata")
    if icon.read_bytes()[:4] != b"icns" or exe.stat().st_mode & 0o777 != 0o755:
        raise ValueError("Invalid app icon or executable permissions")
    run("lipo", exe, "-verify_arch", "arm64")
    run("codesign", "--verify", "--strict", "--deep", app)
    details = subprocess.check_output(["codesign", "-dv", app], stderr=subprocess.STDOUT)
    if b"Signature=adhoc" not in details:
        raise ValueError("Expected an ad hoc signature")
    return exe


def build(binary, version, image, tmp):
    source = tmp / "volume"
    app = source / "Mogu.app"
    contents = app / "Contents"
    exe = contents / "MacOS/mogu"
    exe.parent.mkdir(parents=True)
    resources = contents / "Resources"
    resources.mkdir()
    shutil.copyfile(binary, exe)
    exe.chmod(0o755)
    (contents / "Info.plist").write_bytes(plistlib.dumps(info(version)))
    icons = tmp / "Mogu.iconset"
    icons.mkdir()
    for size in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            resize(size * scale, icons / f"icon_{size}x{size}{suffix}.png")
    run("iconutil", "-c", "icns", icons, "-o", resources / "Mogu.icns")
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    inspect(app, version)
    (source / "Applications").symlink_to("/Applications")
    run("hdiutil", "create", "-volname", "Mogu", "-srcfolder", source,
        "-fs", "HFS+", "-format", "UDZO", image)


def install(image, version, tmp):
    run("hdiutil", "verify", image)
    mount = tmp / "Mounted Image"
    app = tmp / "Test Applications/Mogu.app"
    app.parent.mkdir()
    run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, image)
    try:
        if (mount / "Applications").readlink() != Path("/Applications"):
            raise ValueError("Invalid Applications shortcut")
        run("ditto", mount / "Mogu.app", app)
    finally:
        run("hdiutil", "detach", mount)
    return inspect(app, version)
