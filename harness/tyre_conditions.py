"""Compare WRC corner demand with four tyres at their ideal side peaks.

  python3 -B harness/tyre_conditions.py OUT ~/rerbr-dev/wrc-telemetry \\
      ~/rerbr-dev/references/datasets/wrc-2022-rally1-telemetry/Zealand I20_DIR YARIS_DIR FIESTA_DIR

The cars are the unpacked 2021 i20 Coupe, 2018 Yaris and 2019 Fiesta WRC, in that order, stand-ins for the Rally1 cars
too. It queues itself and writes OUT/tyre-wrc-ideal.csv and OUT/tyre-wrc-repeats.csv; data/ keeps a copy of both. A case
is tyre:material, optionally followed by :wetness and :trial_adhesion_gain.

data/tyre-wrc-corners.csv gives the bends: around local peaks of heading change over 1.6 s, arcs of 140 and 90 degrees
fitted separately within 6 % of the angle, at 35-100 km/h and 15-100 m of radius, without GPS gaps over 0.61 s, radial
scatter over 0.46 m or over 20 % between v²/R and speed times heading rate. One pass per drive, the median per bend. The
tyre family and the weather come from Pirelli's, Toyota's and Michelin's reports of each day (press.pirelli.com,
toyotagazooracing.com, news.motorsport.michelin.com); compound, water depth and the game's material are assumed.

Demand is a lower bound of the grip. The two GPS estimates, the alternative surfaces and the two arcs reuse bends, and
Ogier's 2018 SS9 and SS10 files are one Querol run.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

import numpy as np

from tyre_wet import bends, capacity, matched, motion, track, trajectory, write

ROOT = Path(__file__).resolve().parents[1]
DRY, SOFT, WET, GRAVEL = "rally-tarmac-dry", "rally-tarmac-soft", "rally-tarmac-wet", "rally-gravel-soft"
CARS = ("i20", "yaris", "fiesta")
WINDOWS = (5, 8)  # 1.0 and 1.6 s at 10 Hz
NZ_ORIGIN = (174.5, -36.5)


def cases(row):
    tyre, tag = row["model_tyre"], int(row["material"])
    yield row["scenario"], f"{tyre}:{tag}"
    if row["arc_deg"] != "90" or row["scenario"] != "base":
        return
    if tyre == DRY and tag == 38:
        for w in (.125, .2):
            yield "drying", f"{tyre}:38:{w}"
        for gain in (.02, .04, .06):
            yield "adhesion", f"{tyre}:38:0.25:{gain}"
    elif tyre == SOFT and tag == 39:
        for w in (.5, .75, .875):
            yield "drying", f"{tyre}:38:{w}"
    elif tyre == GRAVEL and tag == 51:
        yield "damp", f"{tyre}:50"


def curves(car, queries):
    result = subprocess.run([ROOT / "target/release/examples/tyre_ideal", "--conditions", car, *queries],
                            check=True, stdout=subprocess.PIPE, text=True)
    table = {q: [] for q in queries}
    for r in csv.DictReader(result.stdout.splitlines()):
        table[r["case"]].append((float(r["kmh"]), float(r["ideal_g"])))
    for key, values in table.items():
        a = np.array(values)
        if (not values or not np.isfinite(a).all() or np.any(a[:, 1] <= 0)
                or not np.array_equal(a[:, 0], np.arange(25, 201))):
            raise ValueError(f"incomplete speed sweep for {car}, {key}")
        table[key] = a
    return table


def peaks(tables, case, speed):
    return [capacity(table, case, speed) for table in tables]


def matrix(rows, tables):
    for row in rows:
        h, c = float(row["median_heading_g"]), float(row["median_circle_g"])
        for scenario, case in cases(row):
            g = peaks(tables, case, float(row["median_target_kmh"]))
            ideal = median(g)
            yield dict(event=row["event"], stages=row["stages"], arc_deg=row["arc_deg"], bends=row["bends"],
                       scenario=scenario, case=case, kmh=row["median_target_kmh"], heading_g=h, circle_g=c,
                       ideal_g=round(ideal, 5), **{f"{name}_g": round(x, 5) for name, x in zip(CARS, g)},
                       ideal_minus_heading_g=round(ideal-h, 5), ideal_minus_circle_g=round(ideal-c, 5))


def paired(reference, first, second):
    # Choose points on a third drive, independently of both measured passes.
    # Require the same bends in both windows and reject poor circle fits.
    ref = motion(reference, 5)
    traces = [[motion(path, half) for half in WINDOWS] for path in (first, second)]
    for i in bends(ref):
        pair = [[matched(t, ref[0][i], np.sign(ref[2][i]), half) for half, t in zip(WINDOWS, run)]
                for run in traces]
        if all(m is not None and m[3] <= .46 and 25 <= m[1] <= 200 for run in pair for m in run):
            yield i, pair


def comparisons():
    # Stage numbers refer to files. Ogier SS10 repeats the SS9 Querol run.
    # Never use the two as independent observations.
    for ss in (15, 16):
        yield ("Loeb", (2018, ss, "Sordo"), (2018, ss), (2018, ss+2),
               [f"{DRY}:38", f"{DRY}:38:0.25:0.04", f"{DRY}:38:0.2", f"{DRY}:38:0.125", f"{DRY}:37"], f"{DRY}:37")
    yield ("Loeb", (2019, 14, "Sordo"), (2018, 15), (2019, 14), [f"{DRY}:38", f"{DRY}:37"], f"{DRY}:37")
    yield ("Ogier", (2019, 8, "Sordo"), (2018, 9), (2019, 8),
           [f"{SOFT}:39", f"{SOFT}:38:0.75", f"{SOFT}:38:0.5", f"{SOFT}:38"], f"{DRY}:37")
    yield ("Ogier", (2019, 8, "Sordo"), (2019, 11), (2019, 8), [f"{DRY}:37"], f"{DRY}:37")
    for driver, ref, a, b in nz_pairs():
        for tag in (51, 50):
            road = f"{GRAVEL}:{tag}"
            yield driver, ref, a, b, [road], road


def nz_pairs():
    for ref in ("Breen", "OSolberg", "Bertelli"):
        for ss, driver in [(8, "Rovanpera"), (9, "Rovanpera"), (9, "Neuville")]:
            yield driver, (2022, ss+3, ref), (2022, ss), (2022, ss+3)


def above_both(run, limits):
    # Both estimates in each window must exceed that window's own ideal.
    return np.all(np.minimum(run[:, :, 0], run[:, :, 2]) > limits, axis=1)


def margin(run, cars):
    # Keep the least excess in either window against the strongest car at
    # that speed. A peak in one channel or one pass cannot carry a bend.
    demand = np.minimum(run[:, :, 0], run[:, :, 2])
    return np.min(demand - np.max(cars, axis=0), axis=1)


def repeats(spain, zealand, tables):
    def load(year, ss, driver):
        if year == 2022:
            return track(zealand, ss, driver, NZ_ORIGIN)
        return trajectory(spain, year, ss, driver)

    def centre(values):
        return round(float(np.median(values)), 4)

    for driver, ref, a, b, trials, control in comparisons():
        samples = list(paired(load(*ref), load(*a, driver), load(*b, driver)))
        if not samples:
            raise ValueError(f"no matched bends for {driver} {a} and {b}")
        indices, pairs = zip(*samples)
        pairs = np.array(pairs)
        first, second = pairs[:, 0], pairs[:, 1]
        controls = peaks(tables, control, second[:, :, 1])
        comparison = np.median(controls, axis=0)
        exceeds = above_both(second, comparison)
        for case in trials:
            cars = peaks(tables, case, first[:, :, 1])
            limit = np.median(cars, axis=0)
            above = above_both(first, limit)
            gap = np.minimum(margin(first, cars), margin(second, controls))
            strongest = int(np.argmax(gap))
            for i, half in enumerate(WINDOWS):
                x, y = first[:, i], second[:, i]
                yield dict(driver=driver, first=f"{a[0]} SS{a[1]}", repeat=f"{b[0]} SS{b[1]}", case=case,
                           reference=f"{ref[2]} {ref[0]} SS{ref[1]}", repeat_case=control,
                           bends=len(pairs), window_s=half/5, heading_g=centre(x[:, 0]),
                           circle_g=centre(x[:, 2]), ideal_g=centre(limit[:, i]),
                           heading_ratio=centre(x[:, 0]/y[:, 0]), circle_ratio=centre(x[:, 2]/y[:, 2]),
                           speed_squared_ratio=centre((x[:, 1]/y[:, 1])**2),
                           ideal_ratio=centre(limit[:, i]/comparison[:, i]),
                           first_above_both_windows=int(above.sum()), repeat_above_both_windows=int(exceeds.sum()),
                           both_passes_above_both_windows=int((above & exceeds).sum()),
                           both_above_all_cars=int(np.sum(gap > 0)), both_above_all_by_005g=int(np.sum(gap > .05)),
                           strongest_reference_sample=indices[strongest], strongest_margin_g=round(gap[strongest], 4),
                           strongest_max_scatter_m=round(pairs[strongest, :, :, 3].max(), 4))


def sweep(cars, queries):
    if not os.environ.get("RBR_HEAVY"):
        os.execv(ROOT / "scripts/heavy.sh", ["heavy.sh", sys.executable, "-B", *sys.argv])
    subprocess.run(["cargo", "build", "--release", "-p", "rerbr-car-physics", "--example", "tyre_ideal"],
                   check=True, cwd=ROOT)
    with ThreadPoolExecutor(max_workers=3) as pool:
        return list(pool.map(lambda car: curves(car, sorted(queries)), cars))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("spain", type=Path)
    parser.add_argument("zealand", type=Path)
    parser.add_argument("cars", nargs=3, type=Path)
    args = parser.parse_args()
    with (ROOT / "data/tyre-wrc-corners.csv").open(newline="") as f:
        rows = list(csv.DictReader(f))
    queries = {case for r in rows for _, case in cases(r)}
    for _, _, _, _, trials, control in comparisons():
        queries.update(trials, [control])
    tables = sweep(args.cars, queries)
    results = [("tyre-wrc-ideal.csv", list(matrix(rows, tables))),
               ("tyre-wrc-repeats.csv", list(repeats(args.spain, args.zealand, tables)))]
    args.out.mkdir(exist_ok=True, parents=True)
    for name, readings in results:
        with (args.out / name).open("w", newline="") as f:
            write(readings, f)


if __name__ == "__main__":
    main()
