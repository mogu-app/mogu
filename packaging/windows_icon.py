"""Check executable resources against the source ICO without running the EXE."""
import ctypes as c
from pathlib import Path
import struct
import sys

ICON_ID = 1
RT_ICON, RT_GROUP_ICON = 3, 14
IMAGE_ICON = 1
LOAD_LIBRARY_AS_DATAFILE = 0x2
LOAD_LIBRARY_AS_IMAGE_RESOURCE = 0x20


def compare_resources(ico, resource):
    group = resource(RT_GROUP_ICON, ICON_ID)
    reserved, kind, count = struct.unpack_from("<HHH", ico)
    if (reserved, kind) != (0, 1) or not count or group[:6] != ico[:6]:
        raise ValueError("Invalid Mogu icon group")
    if len(group) != 6 + count * 14:
        raise ValueError("Unexpected icon directory size")
    for i in range(count):
        width, height, _, _, _, _, length, offset = struct.unpack_from(
            "<BBBBHHII", ico, 6 + i * 16)
        w, h, _, _, _, _, size, icon_id = struct.unpack_from(
            "<BBBBHHIH", group, 6 + i * 14)
        if (width, height, length) != (w, h, size) or not length:
            raise ValueError(f"Invalid icon entry {i}")
        data = resource(RT_ICON, icon_id)
        if len(data) != length or data != ico[offset:offset + length]:
            raise ValueError(f"Icon differs from Mogu.ico at {width or 256}px")
    return count


def verify(path):
    kernel = c.WinDLL("kernel32", use_last_error=True)
    user = c.WinDLL("user32", use_last_error=True)

    def checked(value, fn, args):
        if not value:
            raise OSError(f"{fn.__name__} failed with Windows error {c.get_last_error()}")
        return value

    def bind(fn, result, *args):
        fn.restype, fn.argtypes, fn.errcheck = result, args, checked
        return fn

    ptr, uint = c.c_void_p, c.c_uint
    load = bind(kernel.LoadLibraryExW, ptr, c.c_wchar_p, ptr, uint)
    free = bind(kernel.FreeLibrary, c.c_int, ptr)
    find = bind(kernel.FindResourceW, ptr, ptr, ptr, ptr)
    size = bind(kernel.SizeofResource, uint, ptr, ptr)
    read = bind(kernel.LoadResource, ptr, ptr, ptr)
    lock = bind(kernel.LockResource, ptr, ptr)
    image = bind(user.LoadImageW, ptr, ptr, ptr, uint, c.c_int, c.c_int, uint)
    destroy = bind(user.DestroyIcon, c.c_int, ptr)

    def resource(kind, number):
        entry = find(module, number, kind)
        return c.string_at(lock(read(module, entry)), size(module, entry))

    ico = Path(__file__).with_name("Mogu.ico").read_bytes()
    module = load(str(path.resolve(strict=True)), None,
                  LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE)
    try:
        count = compare_resources(ico, resource)
        for pixels in (16, 32):
            destroy(image(module, ICON_ID, IMAGE_ICON, pixels, pixels, 0))
        print(f"Mogu icon group {ICON_ID}: {count} matching images, loaded small and large")
    finally:
        free(module)


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
