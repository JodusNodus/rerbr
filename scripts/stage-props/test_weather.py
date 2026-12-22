"""Regression checks for baked catalogue textures. Run with Python 3."""
from pathlib import Path
import tempfile
import unittest

from PIL import Image

import facility
from people import pack
from weather import age


class WeatherTests(unittest.TestCase):
    def test_repeatable_per_model_and_finish(self):
        tile = Image.new("RGB", (128, 128), (74, 103, 70))
        paint = age(tile, "paint", "farm_tractor")
        self.assertEqual(paint, age(tile, "paint", "farm_tractor"))
        self.assertNotEqual(paint, age(tile, "paint", "farm_trailer"))
        self.assertNotEqual(paint, age(tile, "rubber", "farm_tractor"))
        self.assertGreater(len(paint.getcolors(128 * 128)), 100)

    def test_signs_share_embedded_textures(self):
        pages = {}
        with tempfile.TemporaryDirectory() as folder:
            for slug, _, _, index in facility.MODELS:
                path = Path(folder) / (slug + ".glb")
                facility.export(path, index)
                doc, blob = pack.read(path)
                image, = doc["images"]
                view = doc["bufferViews"][image["bufferView"]]
                start = view.get("byteOffset", 0)
                data = blob[start:start + view["byteLength"]]
                group = "map" if slug == "park_map" else index // 3
                self.assertEqual(pages.setdefault(group, data), data)
        self.assertEqual(len(set(pages.values())), len(pages))


if __name__ == "__main__":
    unittest.main()
