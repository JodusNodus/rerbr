"""Small scorecard checks without the game installation."""
import csv
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import realism_scorecard as score  # noqa: E402
import vehicle_scorecard as vehicle  # noqa: E402


class Evidence(unittest.TestCase):
    def test_only_complete_measurements_enter_the_comparison(self):
        row = dict(evidence="measurement", low="1", high="2", values=dict(ngp=1, physical=2, experimental=3))
        self.assertTrue(score.assess(row)["comparable"])
        self.assertEqual(score.assess(row)["status"], dict(ngp="inside", physical="inside", experimental="high"))
        for changes in (dict(high=""), dict(low="2"), dict(evidence="proxy"), dict(evidence="inference"),
                        dict(values=dict(ngp=1, physical=2)), dict(values=dict(row["values"], physical=float("nan")))):
            result = score.assess(dict(row, **changes))
            self.assertFalse(result["comparable"])
            json.dumps(result, allow_nan=False)

    def test_no_rescoring_against_moved_bands(self):
        snapshot = {"bands": {"x": [1., 2.]}, "values": {"x": 1.5}}
        with self.assertRaises(ValueError):
            score.checked_values(snapshot, dict(id="x", low="1", high="3"))

    def test_physical_uses_the_right_pair(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "car-tests.csv"
            path.write_text("pairing,car,test,metric,ours,ngp\n"
                            "experimental,car,brake-turn,dr1,10,14\nplain,car,brake-turn,dr1,11,7\n")
            values = vehicle.pad_metrics(path, "car")["brake-turn:dr1"]
            self.assertEqual(values["physical"], 11)
            self.assertEqual(values["physical/experimental"], 10)
            self.assertEqual(values["ngp"], 7)
            self.assertEqual(values["experimental"], 14)

    def test_trial_rejects_bad_entry_missing_time_and_slow_slip(self):
        rows = [dict(t=1.05 + i / 100, kmh=77 - 18 * i / 100, rear_deg=i / 10, locked=int(i < 100))
                for i in range(396)]
        result = vehicle.trial(rows)
        self.assertAlmostEqual(result["decel"], 5 / 9.81)
        self.assertAlmostEqual(result["lock"], 1.)
        self.assertEqual(result["peak"], 30.)
        rows[10]["rear_deg"] = ""
        self.assertIsNone(vehicle.trial(rows)["peak"])
        with self.assertRaises(ValueError):
            vehicle.trial(rows[:100] + rows[130:])
        rows[0]["kmh"] = 70
        with self.assertRaises(ValueError):
            vehicle.trial(rows)

    def test_grid_requires_every_control_pair(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "trail.csv"
            with path.open("w") as f:
                csv.writer(f).writerows([["car", "model", "pairing", "brake_scale", "steer_scale"],
                                         ["car", "physical", "plain", 1, 1]])
            with self.assertRaises(ValueError):
                vehicle.trials(path, "car")

    def test_targets_have_unique_ids_and_known_runs(self):
        rows = vehicle.read(vehicle.ROOT / "data/vehicle-targets.csv")
        self.assertEqual(len({r["id"] for r in rows}), len(rows))
        self.assertEqual({r["run"] for r in rows}, set(vehicle.RUNS))
        for r in rows:
            self.assertTrue(r["source"] and r["conditions"] and r["how"])


if __name__ == "__main__":
    unittest.main()
