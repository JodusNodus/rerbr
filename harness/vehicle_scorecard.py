"""Measure the three cars on common pads. Run via scripts/heavy.sh, or read a completed batch with --read."""
import argparse
import concurrent.futures
import csv
import json
import math
import os
from pathlib import Path
import subprocess
import sys
from collections import defaultdict
from itertools import product

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dev_env  # noqa: E402,F401
import engine_scorecard as engine  # noqa: E402

ROOT = Path(engine.REPO)
PROFILES = ("ngp", "experimental", "physical")
# Approximate readings of Velenis, Tsiotras & Lu (MED 2007), Fig 3c,d.
# The same times are sampled for each control pair. None of these enter the controller.
FIGURE = [(1.05, 77, 0), (2., 65, 3), (2.5, 54, 6), (3., 43, 14), (3.5, 32, 34), (4.05, 23, 42), (5., 19, 0)]
RUNS = {
    "fiesta-gravel": ("Ford_Fiesta_Rally2_ngp7", "circle,brake,coast,step,lift,brake-turn"),
    "fiesta-tarmac": ("Ford_Fiesta_Rally2_ngp7", "circle,brake,coast"),
    "lancer-gravel": ("Mitsubishi_Lancer_Evo_II_GrpA_ngp6", "circle,brake,step,brake-turn,trail"),
    "impreza-gravel": ("Subaru_Impreza_GC8_555_GrpA_ngp6", "trail"),
    "polo-tarmac": ("VW_Polo_R_WRC_2016_ngp6", "accel"),
}


def read(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f))


def run(work, name):
    car, tests = RUNS[name]
    out = work / name
    out.mkdir(parents=True, exist_ok=True)
    for filename in ("car-tests.csv", "trail.csv"):
        (out / filename).unlink(missing_ok=True)
    cmd = [ROOT / "target/release/rbr-standalone", "--boot", "--car-tests", "--data", os.environ["RBR_DATA"],
           "--ngp-physics", os.environ["RBR_NGP_PHYSICS"], "--ct-tyre", "catalogue", "--ct-engine", "realistic",
           "--ct-noise", "0", "--ct-step", "0.0013888889", "--ct-world", "flat", "--ct-pairing", "paired",
           "--stage", "pad-" + name.split("-")[-1], "--ct-cars", car, "--ct-tests", tests, "--out", out]
    with (work / f"{name}.log").open("w") as log:
        subprocess.run(cmd, check=True, stdout=log, stderr=subprocess.STDOUT)


def number(s):
    if s is not None and s != "" and math.isfinite(float(s)):
        return float(s)
    return None


def trial(rows):
    """Read the same instants for each profile. Reject truncated trials and a missed approach."""
    times = [float(r["t"]) for r in rows]
    if not times or abs(times[0] - 1.05) > .005 or times[-1] < 5 or any(
            not 0 < b - a < .025 for a, b in zip(times, times[1:])):
        raise ValueError("incomplete trail trace")
    start = float(rows[0]["kmh"])
    if not abs(start - 77) < 1:
        raise ValueError(f"trail entry {start} km/h")

    def at(t, key):
        return number(min(rows, key=lambda r: abs(float(r["t"]) - t))[key])

    apex = at(4.05, "kmh")
    exit_slip = at(5, "rear_deg")
    peak = [number(r["rear_deg"]) for r in rows if float(r["t"]) <= 4.052]
    lock = sum(min(b, 4.05) - a for a, b, r in zip(times, times[1:], rows) if a < 4.05 and int(r["locked"]))
    return {"trace": [[t, at(t, "kmh"), at(t, "rear_deg")] for t, _, _ in FIGURE],
            "decel": (start - apex) / (3.6 * 3 * 9.81) if apex is not None else None,
            "entry": at(3, "kmh"), "apex": apex, "exit": abs(exit_slip) if exit_slip is not None else None,
            "peak": max(peak) if None not in peak else None, "lock": lock}


def trials(path, car):
    groups = defaultdict(list)
    for row in read(path):
        # Paired mode repeats Physical with identical settings and open-loop inputs.
        if row["model"] == "physical" and row["pairing"] != "plain":
            continue
        if row["car"] != car:
            raise ValueError(f"unexpected car in {path}")
        groups[row["model"], float(row["brake_scale"]), float(row["steer_scale"])].append(row)
    scales = (.5, .75, 1.)
    if set(groups) != set(product(PROFILES, scales, scales)):
        raise ValueError(f"incomplete grid in {path}")
    return {p: {f"{b:g}/{s:g}": trial(groups[p, b, s]) for b, s in product(scales, scales)} for p in PROFILES}


def pad_metrics(path, car):
    # The reference column changes meaning with pairing. Keep both Physical results for matched trials.
    metrics = defaultdict(dict)
    for row in read(path):
        if row["car"] != car:
            raise ValueError(f"unexpected car in {path}")
        ref = {"plain": "ngp", "experimental": "experimental"}[row["pairing"]]
        values = metrics[row["test"] + ":" + row["metric"]]
        values[ref] = number(row["ngp"])
        values["physical/" + ref] = number(row["ours"])
    for key, values in metrics.items():
        values["physical"] = values.get("physical/ngp")
    if "brake100:decel_flat" in metrics:
        for p in PROFILES:
            full = metrics["brake100:decel_flat"].get(p)
            threshold = metrics["brake-threshold:decel_flat"].get(p)
            if full is not None:
                metrics["derived:brake_g"][p] = full / 9.81
                if threshold:
                    metrics["derived:ratio"][p] = full / threshold
    return metrics


def collect(work):
    pads, grids, rows = {}, {}, []
    for name, (car, tests) in RUNS.items():
        if "trail" in tests:
            grids[name] = trials(work / name / "trail.csv", car)
        if tests != "trail":
            pads[name] = pad_metrics(work / name / "car-tests.csv", car)
    for row in read(ROOT / "data/vehicle-targets.csv"):
        name, how = row["run"], row["how"]
        if how.startswith("trail:"):
            # Never fit controls to a model. The centre trial is shown beside the entire range.
            key = how.split(":")[1]
            grid = grids[name]
            row["values"] = {p: grid[p]["0.75/0.75"][key] for p in PROFILES}
            row["ranges"] = {}
            for p in PROFILES:
                valid = [t[key] for t in grid[p].values() if t[key] is not None]
                if valid:
                    row["ranges"][p] = [min(valid), max(valid), len(valid)]
        else:
            values = pads[name].get(how, {})
            row["values"] = {p: values.get(p) for p in PROFILES}
            if row["evidence"] == "paired":
                row["values"]["physical/experimental"] = values.get("physical/experimental")
        rows.append(row)
    return {"commit": engine.commit(), "runs": RUNS, "rows": rows, "trials": grids, "figure": FIGURE}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--read", action="store_true", help="reuse the car-test CSVs in --work")
    args = parser.parse_args()
    if not args.read:
        with concurrent.futures.ThreadPoolExecutor(len(RUNS)) as pool:
            list(pool.map(lambda name: run(args.work, name), RUNS))
    result = collect(args.work)
    (args.work / "vehicle.json").write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
    for row in result["rows"]:
        print(row["id"], " ".join(f"{p}={v:.4g}" if v is not None else f"{p}=n/a" for p, v in row["values"].items()))


if __name__ == "__main__":
    main()
