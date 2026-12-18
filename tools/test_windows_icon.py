"""Exercise the resource comparison on any OS without loading an EXE."""
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import struct
import unittest

SOURCE = Path(__file__).resolve().parents[1] / "packaging"
spec = spec_from_file_location("windows_icon", SOURCE / "windows_icon.py")
icons = module_from_spec(spec)
spec.loader.exec_module(icons)


class IconTests(unittest.TestCase):
    def setUp(self):
        self.ico = (SOURCE / "Mogu.ico").read_bytes()
        group = bytearray(self.ico[:6])
        self.resources = {(14, 1): group}
        for i in range(7):
            pos = 6 + i * 16
            size, start = struct.unpack_from("<II", self.ico, pos + 8)
            image_id = 100 - i
            group.extend(self.ico[pos:pos + 12] + struct.pack("<H", image_id))
            self.resources[3, image_id] = self.ico[start:start + size]

    def compare(self):
        return icons.compare_resources(self.ico, lambda kind, i: self.resources[kind, i])

    def test_loads_all_seven_images_by_resource_id(self):
        self.assertEqual(self.compare(), 7)

    def test_rejects_changed_image_of_equal_length(self):
        raw = self.resources[3, 94]
        self.resources[3, 94] = bytes([raw[0] ^ 1]) + raw[1:]
        with self.assertRaisesRegex(ValueError, "256px"):
            self.compare()

    def test_rejects_wrong_dimension_or_count(self):
        for pos in (4, 6):
            with self.subTest(pos=pos):
                self.resources[14, 1][pos] ^= 1
                with self.assertRaises(ValueError):
                    self.compare()
                self.resources[14, 1][pos] ^= 1
