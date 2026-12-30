"""Pedal comparison checks using synthetic torque maps."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rally_wot


class Pedal(unittest.TestCase):
    def read(self, rows):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "map.csv"
            path.write_text("rpm,pedal_pct,held_nm\n" + rows)
            return rally_wot.pedal_map(path)

    def test_stronger_rpm_bin_does_not_get_extra_weight_or_hide_overrun(self):
        predict = self.read("5500,0,-20\n5500,50,280\n5500,100,380\n"
                            "6000,0,-50\n6000,50,0\n6000,100,150\n")
        self.assertAlmostEqual(predict(5750, 50), 0.5)
        self.assertAlmostEqual(predict(6000, 25), 0.125)
        self.assertIsNone(predict(5400, 50))
        self.assertIsNone(predict(6100, 50))

    def test_direct_plate_keeps_the_same_air_path_at_the_same_plate_angle(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "map.csv"
            path.write_text("rpm,pedal_pct,held_nm,plate\n6000,0,-10,0\n6000,50,90,0.4\n6000,100,190,1\n")
            direct = rally_wot.pedal_map(path, by_plate=True)
            mapped = rally_wot.pedal_map(path)
            self.assertAlmostEqual(direct(6000, 40), mapped(6000, 50))
            self.assertLess(mapped(6000, 40), direct(6000, 40))

    def test_a_gap_in_the_logger_cannot_turn_a_crossing_into_a_hold(self):
        rows = [dict(gear=3, v=90, rpm=6000, brk=0, thr=p) for p in (80, 0, 10, 10, 11)]
        self.assertEqual(rally_wot.pedal_crossings(rows, [0, .1, .2, .3, .4], 0, 4), (1, 1, 0))
        self.assertEqual(rally_wot.pedal_crossings(rows, [0, .1, .2, .3, 1.4], 0, 4), (1, 0, 0))

    def test_a_second_car_cannot_overwrite_the_first(self):
        with self.assertRaises(ValueError):
            self.read("5000,0,-20\n5000,100,180\n5000,100,220\n")


if __name__ == "__main__":
    unittest.main()
