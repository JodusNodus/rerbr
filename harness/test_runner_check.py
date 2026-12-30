"""Tests for held-load comparisons against the Revs logs."""
from pathlib import Path
import sys
import unittest

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import runner_check as check


class Runner(unittest.TestCase):
    def test_reference_excludes_own_run_wrong_gear_and_wrong_speed(self):
        part = np.array([[3, 5000, .35, 2]])
        own = np.tile([3, 5000, 1, 10], (30, 1))
        others = np.repeat([[2, 5000, 1, 7], [3, 5500, 1, 5], [3, 5050, 1, 4]], [10, 10, 5], axis=0)
        runs = [(part, own), (part[:0], others)]
        self.assertEqual(list(check.match(runs)), [(0, 5000, .35, .5)])
        self.assertFalse(list(check.match(runs, tolerance=10)))

    def test_neither_a_shift_nor_braking_can_be_part_of_a_steady_pull(self):
        p = check.revs.values("Ferrari 250 LM", {})
        log = {k: np.full(15, v) for k, v in dict(gear=3, v=25, rpm=4500, ax=1, brake=0., lat=0, linkage=.25).items()}
        self.assertEqual(len(check.windows(log, p, 7000, .4)[0]), 1)
        for key, value in [("gear", 0), ("gear", 2), ("brake", .1), ("linkage", .4)]:
            changed = {k: v.copy() for k, v in log.items()}
            changed[key][5] = value
            self.assertFalse(len(check.windows(changed, p, 7000, .4)[0]))


if __name__ == "__main__":
    unittest.main()
