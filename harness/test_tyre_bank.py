"""Geometry checks with synthetic roads. No telemetry or survey files needed."""
from importlib.util import find_spec
import unittest

import numpy as np

if find_spec("rasterio") and find_spec("scipy"):
    import rasterio
    from tyre_bank import DAMP, WET, banked, comparison, heights, nztm, profiles, sections
else:
    raise unittest.SkipTest("the terrain comparison needs rasterio and scipy")


class BankTest(unittest.TestCase):
    def test_uphill_grade_does_not_change_the_side_slope_or_reverse_its_sign(self):
        path = np.arange(-12, 13) * (1.2 + 1.6j)
        start, end = nztm(path[[0, -1]])
        direction = (end - start) / abs(end - start)
        for turn in (1, -1):
            aligned = (sections(path, 0, turn) - start) / direction
            z = .15 * aligned.real - .08 * aligned.imag
            for _, bank in profiles(z[None, None]):
                np.testing.assert_allclose(bank, turn * .08, atol=1e-5)

    def test_inward_bank_can_hold_a_frictionless_turn(self):
        self.assertAlmostEqual(banked(0, .1), .1)
        self.assertAlmostEqual(banked(.1, -.1), 0)

    def test_pixel_centres_and_voids_are_not_mistaken_for_road_heights(self):
        with rasterio.io.MemoryFile() as f, f.open(
            driver="GTiff", width=6, height=6, count=1, dtype="float32", nodata=-999.,
            crs="EPSG:2193", transform=rasterio.transform.from_origin(100, 206, 1, 1),
        ) as tile:
            tile.write(np.arange(36, dtype="float32").reshape(6, 6), 1)
            points = np.array([102.5+203.5j, 103+203j])
            np.testing.assert_allclose(heights([tile], points), [14, 17.5])
            with self.assertRaises(ValueError):
                heights([tile], points + 10)

    def test_one_pass_on_a_steep_verge_disqualifies_the_centred_comparison(self):
        pair = np.tile([1.1, 60., 1.13, .1], (2, 2, 1))
        tables = [{case: np.array([[40., 1.], [80., 1.]]) for case in (WET, DAMP)}]
        z = np.zeros((2, 2, 17, 17))
        z[1, 1, 0, 11:] = 1.
        result = comparison(pair, tables, z)
        self.assertIsNone(result["early_g"])
        self.assertIsNone(result["late_g"])
        self.assertGreater(result["valid_profiles"], 0)
        self.assertAlmostEqual(result["margin_min_g"], .1)

    def test_one_estimate_below_the_banked_limit_breaks_the_repeat_claim(self):
        pair = np.tile([1.2, 60., 1.3, .1], (2, 2, 1))
        pair[1, 1, 2] = 1.
        tables = [{case: np.array([[40., 1.], [80., 1.]]) for case in (WET, DAMP)}]
        z = np.zeros((2, 2, 17, 17))
        z[1, 1] = -.02 * np.arange(17)
        result = comparison(pair, tables, z)
        self.assertAlmostEqual(result["early_g"], 0.)
        self.assertLess(result["late_g"], 0.)
        self.assertGreater(result["largest_single_g"], 0.)


if __name__ == "__main__":
    unittest.main()
