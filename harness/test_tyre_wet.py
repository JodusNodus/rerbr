"""Checks on the GPS comparison with synthetic paths, independent of the logs."""
import unittest

import numpy as np

from tyre_conditions import above_both, margin, matrix, peaks
from tyre_wet import matched, motion, summary


class WetApex(unittest.TestCase):
    def test_a_short_spike_or_a_circle_fit_alone_cannot_mark_a_repeatable_excess(self):
        # Heading g, speed, circle g, scatter at the two window lengths.
        fast = [1.1, 60., 1.15, .1]
        runs = np.array([[fast, fast], [fast, fast], [[.9, 60., 1.2, .1], fast]])
        limits = np.array([[1., 1.], [1., 1.2], [1., 1.]])
        self.assertEqual(list(above_both(runs, limits)), [True, False, False])
        # A different car can be strongest in the second window.
        other = np.array([[.9, 1.15], [.9, .9], [1., 1.]])
        np.testing.assert_allclose(margin(runs, [limits, other]), [-.05, -.1, -.1])

    def test_interpolate_each_car_before_taking_the_median(self):
        case = "rally-tarmac-wet:39"
        tables = [{case: np.array([[40., a], [60., b]])} for a, b in ((1., 1.2), (1.2, 1.), (1., 1.))]
        row = dict(model_tyre="rally-tarmac-wet", material="39", arc_deg="90", scenario="base",
                   event="wet", stages="1", bends="3", median_target_kmh="50", median_heading_g="1",
                   median_circle_g="1.2")
        self.assertAlmostEqual(next(matrix([row], tables))["ideal_g"], 1.1)
        with self.assertRaises(ValueError):
            peaks(tables, case, np.array([[50., 61.]]))

    def test_constant_speed_circle_recovers_the_same_g_in_either_direction(self):
        for sign in (-1, 1):
            t = np.arange(-3, 3.01, .1)
            arc = 40 * np.exp(1j * sign * .5 * t)
            for half in (5, 8):
                trace = motion((arc, t * 0 + .1), half)
                g, speed, circle, _ = matched(trace, 40, sign, half)
                self.assertAlmostEqual(g, 400 / (9.81 * 40), places=3)
                self.assertAlmostEqual(circle, g, places=3)
                # The sampled path joins successive positions with chords.
                self.assertAlmostEqual(speed, 72, delta=.01)
                self.assertIsNone(matched(trace, 40, -sign, half))

    def test_a_gps_gap_disqualifies_the_bend_in_both_windows(self):
        t = np.arange(-3, 3.01, .1)
        p = 40 * np.exp(1j * .5 * t)
        gaps = np.where(abs(t - .8) < .01, 1, .1)
        for half in (5, 8):
            self.assertIsNone(matched(motion((p, gaps), half), 40, 1, half))

    def test_a_slower_wet_pass_cannot_move_a_bend_into_a_slower_bin(self):
        metrics = dict(reference_kmh=85, pass_kmh=65)
        rows = list(summary([("wet", (9, 0), metrics, {})], 1))
        self.assertEqual(len(rows), 2)
        self.assertTrue(all(r["from_kmh"] <= 85 < r["below_kmh"] for r in rows))


if __name__ == "__main__":
    unittest.main()
