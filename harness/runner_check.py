"""Compare continuous and intermittent intake demand on the two Revs cars, at fixed linkage.

    cargo build --release -p rerbr-car-physics --example part_load
    scripts/heavy.sh python3 harness/runner_check.py

See notes/part-throttle.md. The sensor is on the linkage. These are comparisons of acceleration
with a full pull on a different run, not pedal angles, flow measurements or crank torque.
"""
import argparse
import io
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
FLOW = ("steady_g", "pulse288_g", "pulse180_g")


def model(bench, p, count, mm):
    car = revs.gt86.car(p)
    car["group"] = "Group 4"
    car["engine"]["inlet_area"] = count * math.pi * (mm / 2000) ** 2
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "car.json"
        path.write_text(json.dumps(car))
        raw = subprocess.check_output([bench, "--runner-map", path], text=True)
    return np.genfromtxt(io.StringIO(raw), delimiter=",", names=True)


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


def predict(table, rpm, link, field, direct):
    # Use the same full-load calibration for every trial. Read torque at the equivalent steady
    # cylinder charge, so only the shape of the charge curve contributes to the difference.
    speeds = np.unique(table["rpm"])
    if rpm.min() < speeds[0] or rpm.max() > speeds[-1]:
        raise ValueError("outside the bench speed range")
    by_speed = []
    for n in speeds:
        row = table[table["rpm"] == n]
        charge = row["steady_g"]
        if not np.all(np.diff(charge) > 0):
            raise ValueError(f"{n} rpm needs a strictly increasing steady charge")
        mass = row[field] * (charge[-1] / row[field][-1])
        travel = row["plate" if direct else "pedal"]
        if not np.all(np.diff(travel) > 0) or link.min() < travel[0] or link.max() > travel[-1]:
            raise ValueError(f"{n} rpm needs an unambiguous travel map covering the observations")
        at = np.interp(link, travel, mass)
        by_speed.append(np.interp(at, charge, row["torque_nm"]) / row["torque_nm"][-1])
    return np.array([np.interp(n, speeds, y) for n, y in zip(rpm, np.array(by_speed).T, strict=True)])


def compare(logs, p, limit, table):
    for lateral, tolerance in [(0.4, 250), (0.25, 250), (0.6, 250), (0.4, 125)]:
        matched = list(match([windows(s, p, limit, lateral) for s in logs], tolerance))
        print(f"{lateral:g} g, ±{tolerance} rpm")
        if not matched:
            print("no matched pulls")
            continue
        run, rpm, link, actual = np.array(matched).T
        selections = {"all": np.ones(len(run), dtype=bool)}
        if (lateral, tolerance) == (0.4, 250):
            selections["20–45%"] = (link >= 0.2) & (link <= 0.45)
            selections["positive pulls"] = actual > 0
        for label, keep in selections.items():
            runs = np.unique(run[keep])
            print(f"{label}, {len(runs)} runs, {keep.sum()} matched centres")
            if not len(runs):
                continue
            for direct in [False, True]:
                print("direct" if direct else "progressive", end="")
                for field in FLOW:
                    error = np.abs(predict(table, rpm, link, field, direct) - actual)
                    means = [error[keep & (run == i)].mean() for i in runs]
                    print(f"  {field} {error[keep].mean():.3f} ({np.mean(means):.3f})", end="")
                print()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--logs", type=Path, default=revs.LOGS)
    parser.add_argument("--bench", type=Path, default=Path("target/release/examples/part_load"))
    args = parser.parse_args()
    print("Mean absolute error in share of full pull, by window (equal weight per run)")
    for name, (count, mm, limit) in BORES.items():
        p = revs.values(name, {})
        table = model(args.bench, p, count, mm)
        paths = sorted(args.logs.glob(f"revs-*/{p['files']}.mat"))
        if len(paths) < 2:
            parser.error(f"{name} needs at least two recordings")
        print(name)
        with ProcessPoolExecutor(3, mp_context=multiprocessing.get_context("fork")) as pool:
            logs = list(pool.map(partial(revs.load, powertrain=True), paths))
        compare(logs, p, limit, table)


if __name__ == "__main__":
    main()
