#!/usr/bin/env python3
"""Compare lateral grip trials without modifying the catalogue or locked outcomes.

    python3 scripts/tyre-calibrate.py OUT CAR.json|PACK_DIR [CAR.json|PACK_DIR ...]

See notes/tyre-realism.md for the evidence and assumptions behind the search.
"""
import argparse
import csv
import itertools
import math
import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from statistics import median
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
AXES = ("dry_on_wet_pct", "wet_on_wet_pct", "gravel_on_wet_pct", "tarmac_on_gravel_pct")
STEPS = (0.5, 0.5, 1, -1)
ZERO = (0, 0, 0, 0)
DRY, SOFT, WET, GRAVEL = "rally-tarmac-dry", "rally-tarmac-soft", "rally-tarmac-wet", "rally-gravel-soft"


def rows(name):
    with (ROOT / "data" / name).open(newline="") as f:
        yield from csv.DictReader(f)


def bounds():
    for r in rows("tyre-ranges.csv"):
        yield (r["tyre"], int(r["material"]), r["metric"]), (float(r["low"]), float(r["high"]))
    for r in rows("physics-outcomes.csv"):
        if r["low"]:
            yield ("-", 0, r["outcome"]), (float(r["low"]), float(r["high"]))


def evidence():
    # Keep the longer arcs out. They repeat some of the same corners.
    pairs = [r for r in rows("tyre-spain-wet-dry.csv") if r["arc_deg"] == "90"]
    for parity, split in [(1, "fit"), (0, "check")]:
        group = [r for r in pairs if int(r["pair"]) % 2 == parity]
        yield f"Spain {split}", tuple(median(float(r[c]) for r in group)
                                      for c in ("wrc_wet_over_dry_g", "wrc_wet_over_dry_heading_g"))
    for r in rows("tyre-wrc-corners.csv"):
        if (r["scenario"], r["arc_deg"], r["model_tyre"], r["material"]) == ("base", "90", GRAVEL, "51"):
            yield r["event"], (float(r["median_circle_g"]), float(r["median_heading_g"]))


def gravel_bands():
    for r in rows("tyre-targets.csv"):
        if r["id"].startswith(("gravel-cw-", "gravel-wet-mu-y-a")):
            yield r["id"], (float(r["low"]), float(r["high"]))


def proxies(m, gravel):
    # At low speed use the Spanish same-apex intervals in tyre-evidence.md.
    # The other crews' compounds are uncertain. At high speed use the bands
    # from the catalogue tests. Measure actual fitted peaks on material 39.
    for kmh, band in [(49, (1.00, 1.08)), (69, (0.99, 1.03)), (98, (1.07, 1.12)), (138, (1.14, 1.20))]:
        key = f"speed/{kmh}"
        yield key, m[WET, 39, key] / m[DRY, 39, key], band
    for tyre in (GRAVEL, "rally-gravel-hard"):
        for key, band in gravel.items():
            yield f"{tyre}/{key}", m[tyre, 51, key], band
    for tyre in (DRY, SOFT, WET):
        for deg, band in [(20, (0.90, 0.99)), (30, (0.82, 0.92)), (90, (0.60, 0.75))]:
            key = f"slide/{deg}"
            yield f"{tyre}/{key}", m[tyre, 39, key], band


def outside(value, band):
    lo, hi = band
    return max(0, lo - value, value - hi)


def compare(m, cars, metric):
    def values(i):
        key = f"car/{i}/{metric}"
        return (m[WET, 39, key] / m[DRY, 37, key], m[GRAVEL, 51, key],
                min(m[ty, 49, key] for ty in (DRY, SOFT)))
    return tuple(map(median, zip(*(values(i) for i in range(cars)))))


def loss(estimate, targets):
    # One relative discrepancy per comparison. Spain compares changes on paired
    # turns. Unpaired speeds only give a lower bound, never a reason to cut grip.
    spain, nz, monza = estimate
    return (outside(spain, sorted(targets["Spain fit"])) / min(targets["Spain fit"])
            + max(0, 1 - nz / min(targets["New Zealand 2022"]))
            + max(0, 1 - monza / 0.74))  # fastest of 11 passes, notes/tyre-realism.md


def measure(binary, cars, p):
    run = subprocess.run([binary, *map(str, p), *cars], capture_output=True, text=True)
    if run.returncode:
        raise RuntimeError(f"measurement failed for {p}\n{run.stderr}")
    data = {}
    for line in run.stdout.splitlines():
        tyre, tag, metric, value = line.split("\t")
        key = tyre, int(tag), metric
        if key in data or not math.isfinite(float(value)):
            raise ValueError(f"duplicate or nonfinite result {p} {line}")
        data[key] = float(value)
    return data


def differences(base, trial):
    # Each changed tyre/material pair must have a complete new set of results.
    pairs = {key[:2] for key in trial}
    if trial.keys() != {key for key in base if key[:2] in pairs}:
        raise ValueError("trial and baseline have different metrics")
    return {k: v for k, v in trial.items() if v != base[k]}


def effects(base, delta):
    # Report actual movement even when the underlying parameters are frozen.
    maxima = dict.fromkeys(("straight_mu", "stop_m", "mixed_mu", "initial_mu", "post_mu", "moment_nm"), 0)
    for k, value in delta.items():
        name = k[2]
        if name in ("brake", "locked", "drive") or name.startswith(("fx/", "shape/braking", "shape/locked")):
            group = "straight_mu"
        elif name.endswith("/stop_m"):
            group = "stop_m"
        elif name.startswith("mixed/"):
            group = "mixed_mu"
        elif name.startswith("mz/"):
            group = "moment_nm"
        elif name.startswith("fy/") and float(name[3:]) <= 2:
            group = "initial_mu"
        elif name.startswith("fy/") and float(name[3:]) >= 15:
            group = "post_mu"
        else:
            continue
        maxima[group] = max(maxima[group], abs(value - base[k]))
    # A pure scale change leaves this zero even though measured forces move.
    maxima["shape_fraction"] = 0
    for key, v in base.items():
        if key[2].startswith("fy/"):
            peak = (*key[:2], "side")
            movement = delta.get(key, v) / delta.get(peak, base[peak]) - v / base[peak]
            maxima["shape_fraction"] = max(maxima["shape_fraction"], abs(movement))
    return maxima


def search(base, trials, cars, targets):
    limits = dict(bounds())
    classic = [k for k in base if k[2].startswith("classic/")]
    gravel = dict(gravel_bands())
    initial = {name: outside(v, band) for name, v, band in proxies(base, gravel)}
    fixed = {k: v for k, v in base.items() if k in limits or
             k[2].startswith(("car/", "speed/", "slide/", "classic/", "gravel-")) or k[2] == "side"}
    axes = [dict.fromkeys([i * step for i in range(7)]) for step in STEPS]
    seen = set()
    for i, levels in enumerate(axes):
        keys = set()
        for level in levels:
            p = tuple(level if j == i else 0 for j in range(len(axes)))
            delta = trials[p]
            keys.update(delta)
            levels[level] = {k: v for k, v in delta.items() if k in fixed}, effects(base, delta)
        if seen & keys:
            raise ValueError(f"axes interact on {seen & keys}")
        seen.update(keys)

    # A flat pad cell depends on just one of these four fields. Combine only
    # independent observations. Ratios across tyres must be recomputed here.
    for p in itertools.product(*axes):
        m = fixed.copy()
        changes = {}
        for levels, level in zip(axes, p):
            delta, maxima = levels[level]
            m.update(delta)
            for k, v in maxima.items():
                changes[k] = max(changes.get(k, 0), v)
        hard = ["/".join(map(str, k)) for k, band in limits.items() if outside(m[k], band)]
        hard.extend(f"{k[2]}/{k[1]}" for k in classic if m[k] >= 1)
        if changes["straight_mu"]:
            hard.append("straight force")
        soft = []
        ratios = {}
        for name, v, band in proxies(m, gravel):
            ratios[name] = v
            if outside(v, band) > initial[name]:
                soft.append(name)
        ideal = compare(m, cars, "ideal_g")
        pad = compare(m, cars, "lateral_g")
        yield p, dict(score=loss(ideal, targets), hard="|".join(hard), proxy="|".join(soft),
                      spain_ratio=ideal[0], nz_g=ideal[1], monza_g=ideal[2],
                      pad_ratio=pad[0], pad_nz_g=pad[1], pad_monza_g=pad[2], **changes, **ratios)


def choose(grid, protect_proxies=True):
    def rank(p):
        return grid[p]["score"], sum(map(abs, p)), p
    allowed = (p for p, r in grid.items() if not r["hard"] and not (protect_proxies and r["proxy"]))
    return min(allowed, key=rank)


def combined(trials, p):
    return {k: v for point, delta in trials.items() if all(not x or x == y for x, y in zip(point, p))
            for k, v in delta.items()}


def report(out, base, trials, grid, targets, best, relaxed):
    with (out / "grid.csv").open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow((*AXES, *grid[ZERO]))
        for p, row in grid.items():
            writer.writerow((*p, *row.values()))
    with (out / "summary.csv").open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        keys = ("spain_ratio", "pad_ratio", "nz_g", "monza_g", "speed/49", "speed/69", "speed/98", "speed/138",
                f"{DRY}/slide/90", "straight_mu", "stop_m", "mixed_mu", "shape_fraction", "hard", "proxy")
        writer.writerow((*AXES, *keys))
        for p in dict.fromkeys([*trials, relaxed, best]):
            writer.writerow((*p, *(round(x, 6) if isinstance(x, float) else x for x in (grid[p][k] for k in keys))))
    with (out / "effects.tsv").open("w", newline="") as f:
        writer = csv.writer(f, delimiter="\t")
        writer.writerow((*AXES, "tyre", "material", "metric", "baseline", "trial", "delta"))
        for p, values in trials.items():
            for k, v in sorted((values if p != ZERO else base).items()):
                writer.writerow((*p, *k, base[k], v, v - base[k]))
    print(len(grid), "trials,", sum(not r["hard"] for r in grid.values()), "within hard constraints,",
          sum(not r["hard"] and not r["proxy"] for r in grid.values()), "also preserving proxy bands")
    for title, p in [("baseline", ZERO), ("hard only", relaxed), ("protected", best)]:
        row = grid[p]
        print(title, p, "score %.5f, Spain %.5f, NZ %.5f g, Monza %.5f g" %
              tuple(row[k] for k in ("score", "spain_ratio", "nz_g", "monza_g")), row["proxy"])
    for name, (circle, heading) in targets.items():
        key = "spain_ratio" if name.startswith("Spain ") else "nz_g"
        print(f"{name} circle {circle:.5f}, heading {heading:.5f}, baseline {grid[ZERO][key]:.5f}, "
              f"hard only {grid[relaxed][key]:.5f}, protected {grid[best][key]:.5f}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("cars", nargs="+", type=Path)
    args = parser.parse_args()
    if not os.environ.get("RBR_HEAVY"):
        os.execv(ROOT / "scripts/heavy.sh", ["heavy.sh", sys.executable, *sys.argv])
    args.out.mkdir(exist_ok=True, parents=True)
    os.environ["RBR_ENGINE_CACHE"] = str(args.out.resolve() / "engines")
    subprocess.run(["cargo", "build", "--release", "-p", "rerbr-car-physics", "--example", "tyre_score"],
                   check=True, cwd=ROOT)
    binary = ROOT / "target/release/examples/tyre_score"

    def run(p):
        return measure(binary, args.cars, p)

    base = run(ZERO)
    cells = {(r["tyre"], int(r["material"])) for r in rows("tyre-corners.csv")}
    if {k for k in base if k[0] == "-" and k[1] == 0} != {k for k, _ in bounds() if k[0] == "-"}:
        raise ValueError("the measured decisions and their bounds disagree")
    if {k[:2] for k in base if k[2] == "side"} != cells:
        raise ValueError("baseline does not cover the tyre survey")
    print(len(cells), "tyre/material pairs,", len(dict(bounds())), "bounded results", flush=True)
    points = [tuple(n * step if j == i else 0 for j in range(len(AXES)))
              for i, step in enumerate(STEPS) for n in range(1, 7)]
    trials = {ZERO: {}}
    with ThreadPoolExecutor(max_workers=os.cpu_count()) as pool:
        for p, trial in zip(points, pool.map(run, points)):
            trials[p] = differences(base, trial)
    targets = dict(evidence())
    grid = dict(search(base, trials, len(args.cars), targets))
    best, relaxed = choose(grid), choose(grid, False)
    # Verify the selected combinations in a single model run before reporting.
    verify = {best, relaxed} - set(trials)
    with ThreadPoolExecutor() as pool:
        for p, trial in zip(verify, pool.map(run, verify)):
            if differences(base, trial) != combined(trials, p):
                raise ValueError(f"combined measurement disagrees with search at {p}")
    report(args.out, base, trials, grid, targets, best, relaxed)


if __name__ == "__main__":
    main()
