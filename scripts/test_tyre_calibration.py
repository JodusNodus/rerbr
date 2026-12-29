"""Small checks on the calibration decisions. No car data or compiler needed."""
from pathlib import Path
import runpy
import unittest

cal = runpy.run_path(str(Path(__file__).with_name("tyre-calibrate.py")))
rain = runpy.run_path(str(Path(__file__).with_name("tyre-rain.py")))


class Rain(unittest.TestCase):
    def test_short_puddle_does_not_count_as_much_as_the_rest_of_the_road(self):
        bins = [(1, 0, 90), (1, 4, 10)]
        rig = {("wet", 98, 4000, 1, 0, "current"): (1.0,),
               ("wet", 98, 4000, 1, 4, "current"): (.5,)}
        self.assertAlmostEqual(rain["level"](rig, bins, 98, "wet", "current", True), .95)
        self.assertEqual(rain["level"](rig, bins, 98, "wet", "current", False), 1)

    def test_braking_trial_may_change_combined_force_but_must_preserve_the_side_curve_and_slide(self):
        case = (rain["WET"], 50, 4000, .25, 2)
        key = (*case, "current")
        rig = {(*case, "uncorrected"): (.95, .96, .7, .85, .6),
               (*case, "lateral"): (1.0, .96, .7, .87, .62),
               key: (1.0, 1.02, .70001, .87, .66)}
        rain["check_damp"](rig, key)
        for i in (0, 2, 3):
            moved = list(rig[key])
            moved[i] += .01
            with self.assertRaises(ValueError):
                rain["check_damp"]({**rig, key: tuple(moved)}, key)


class Calibration(unittest.TestCase):
    def test_unused_grip_is_not_evidence_for_a_cut(self):
        targets = dict(cal["evidence"]())
        loss = cal["loss"]
        at = min(targets["New Zealand 2022"])
        spain = min(targets["Spain fit"])
        self.assertEqual(loss((spain, at, .74), targets), loss((spain, at + .15, .95), targets))
        self.assertGreater(loss((spain, at - .1, .95), targets), 0)

    def test_the_check_bends_cannot_steer_the_fit(self):
        targets = dict(cal["evidence"]())
        case = (.81, .78, .82)
        score = cal["loss"](case, targets)
        for key in ("Spain check", "Sardinia 2023", "Estonia 2022"):
            targets[key] = (1.3, 1.4)
        self.assertEqual(cal["loss"](case, targets), score)

    def test_a_better_score_cannot_buy_a_broken_fit(self):
        grid = {
            (0, 0): dict(score=.07, hard="", proxy=""),
            (1, 0): dict(score=.06, hard="", proxy=""),
            (2, 0): dict(score=.06, hard="", proxy=""),
            (0, 1): dict(score=.05, hard="", proxy="slide"),
            (0, 2): dict(score=.04, hard="classic", proxy=""),
        }
        self.assertEqual(cal["choose"](grid), (1, 0))
        self.assertEqual(cal["choose"](grid, protect_proxies=False), (0, 1))

    def test_a_missing_wheel_cannot_inherit_the_baseline_reading(self):
        key = ("tyre", 39, "car/0/fl_pct")
        other = ("tyre", 39, "car/0/fr_pct")
        with self.assertRaises(ValueError):
            cal["differences"]({key: 90, other: 80}, {key: 95})

    def test_a_higher_peak_can_change_shape_even_if_the_tail_stays_put(self):
        peak, tail = ("tyre", 39, "side"), ("tyre", 39, "fy/30")
        base = {peak: 1.0, tail: .75}
        self.assertGreater(cal["effects"](base, {peak: 1.125})["shape_fraction"], 0)
        self.assertEqual(cal["effects"](base, {peak: 1.125, tail: .84375})["shape_fraction"], 0)

    def test_wet_advantage_uses_both_measured_peaks(self):
        m = {}
        for ty in (cal["DRY"], cal["SOFT"], cal["WET"]):
            for key in ("speed/49", "speed/69", "speed/98", "speed/138", "slide/20", "slide/30", "slide/90"):
                m[ty, 39, key] = 1
        m[cal["WET"], 39, "speed/98"] = 1.12
        m[cal["DRY"], 39, "speed/98"] = .96
        gaps = {name: cal["outside"](v, band) for name, v, band in cal["proxies"](m, {})}
        self.assertGreater(gaps["speed/98"], 0)


if __name__ == "__main__":
    unittest.main()
