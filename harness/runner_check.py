"""Physical's part throttle against two race cars with a throttle per cylinder, Stanford's Revs logs.

    cargo build --release -p rerbr-car-physics --example part_load
    python3 harness/runner_check.py

See notes/part-throttle.md, "Individual throttles against the race logs". The sensor is on the linkage, taken here as the
shafts' travel. What is compared is a held linkage's acceleration over a full pull's on a different run, not pedal
travel, flow or crank torque.
"""
import argparse
import csv
import json
import math
import multiprocessing
import subprocess
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np

import revs_replay as revs

# Cylinder count, nominal plate diameter in mm, maximum speed used in the comparison.
BORES = {"Corvette Grand Sport": (8, 58, 6500), "Ferrari 250 LM": (12, 38, 7000)}
BANDS = [(0.12, 0.80), (0.12, 0.20), (0.20, 0.30), (0.30, 0.45), (0.45, 0.60), (0.60, 0.80)]


def model(bench, p, count, mm):
    """Held torque over full pedal's, by rpm: (pedal, share)."""
    car = revs.gt86.car(p)
    car["group"] = "Group 4"
    car["engine"]["inlet_area"] = count * math.pi * (mm / 2000) ** 2
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "car.json"
        path.write_text(json.dumps(car))
        raw = subprocess.check_output([bench, "--csv", path], text=True)
    table = {}
    for row in csv.DictReader(raw.splitlines()):
        table.setdefault(float(row["rpm"]), []).append((float(row["pedal_pct"]) / 100, float(row["held_nm"])))
    return {rpm: (x, y / y[-1]) for rpm, rows in table.items() for x, y in [np.array(rows).T]}


def windows(s, p, limit, lateral):
    # 300 ms on the 50 Hz clock. Only the midpoints are used for matching full pulls.
    def span(field):
        return np.lib.stride_tricks.sliding_window_view(s[field], 15)[::5]

    gear, link = span("gear"), span("linkage")
    valid = ((gear.min(1) >= 2) & (np.ptp(gear, axis=1) == 0) & (span("v").min(1) > 10)
             & (np.abs(span("lat")).max(1) <= lateral) & (span("brake").max(1) < 0.03)
             & (span("rpm").min(1) >= 3000) & (span("rpm").max(1) <= limit))
    part = (np.ptp(link, axis=1) < 0.03) & (link.min(1) >= 0.12) & (link.max(1) <= 0.80)
    full = link.min(1) > 0.90
    aero = p["aero"]
    drag = 0.5 * 1.225 * aero["drag_coefficient"] * aero["frontal_area"] / p["mass"]
    pull = span("ax") + 0.015 * revs.G + drag * span("v") ** 2
    rows = np.column_stack((gear[:, 7], span("rpm")[:, 7], link.mean(1), pull.mean(1)))
    return rows[valid & part], rows[valid & full]


def match(runs, tolerance=250):
    # Withhold the entire run from its own reference. Windows from a straight overlap.
    for i, (part, _) in enumerate(runs):
        full = np.vstack([rows for j, (_, rows) in enumerate(runs) if i != j])
        for gear, rpm, link, pull in part:
            ref = full[(full[:, 0] == gear) & (abs(full[:, 1] - rpm) <= tolerance), 3]
            if len(ref) >= 5 and np.median(ref) > 0:
                yield i, rpm, link, pull / np.median(ref)


def predict(table, rpm, link):
    speeds = sorted(table)
    if rpm.min() < speeds[0] or rpm.max() > speeds[-1]:
        raise ValueError("outside the bench speed range")
    shares = np.array([np.interp(link, *table[n]) for n in speeds])
    return np.array([np.interp(n, speeds, y) for n, y in zip(rpm, shares.T, strict=True)])


def compare(logs, p, limit, table):
    for lateral, tolerance in [(0.4, 250), (0.25, 250), (0.6, 250), (0.4, 125)]:
        run, rpm, link, real = np.array(list(match([windows(s, p, limit, lateral) for s in logs], tolerance))).T
        ours = predict(table, rpm, link)
        print(f"{lateral:g} g, ±{tolerance} rpm")
        for low, high in BANDS if (lateral, tolerance) == (0.4, 250) else BANDS[:1]:
            at = (link >= low) & (link <= high)
            if not at.any():
                continue
            error = np.abs(ours - real)
            runs = [error[at & (run == i)].mean() for i in np.unique(run[at])]
            print(f"  linkage {low:.2f}-{high:.2f}, {at.sum():3d} windows of {len(runs)} runs: real {real[at].mean():.2f}, "
                  f"ours {ours[at].mean():.2f}, mean miss {error[at].mean():.3f} (each run alike {np.mean(runs):.3f})")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--logs", type=Path, default=revs.LOGS)
    parser.add_argument("--bench", type=Path, default=Path("target/release/examples/part_load"))
    args = parser.parse_args()
    for name, (count, mm, limit) in BORES.items():
        p = revs.values(name, {})
        table = model(args.bench, p, count, mm)
        paths = sorted(args.logs.glob(f"revs-*/{p['files']}.mat"))
        if len(paths) < 2:
            parser.error(f"{name} needs at least two recordings")
        print(f"{name}, share of a full pull")
        with ProcessPoolExecutor(3, mp_context=multiprocessing.get_context("fork")) as pool:
            logs = list(pool.map(partial(revs.load, powertrain=True), paths))
        compare(logs, p, limit, table)


if __name__ == "__main__":
    main()
