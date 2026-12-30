"""GT86 sensitivity tests on the calibrated car (notes/gt86-replay.md).

    cargo build --release -p rerbr-car-physics --example replay
    scripts/heavy.sh python3 harness/gt86_trials.py suspension tyres weather fill
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import gt86_heat as heat
import gt86_replay as gt


def variants(group):
    """Each entry is a car change, a front mounting model and replay options."""
    if group == "suspension":
        # Derived by holding all five link lengths and differentiating the rear hub pose
        # at design height. These offsets change toe-in by ±0.10 degrees per 25 mm of bump.
        return {
            "current": ({}, False, {}),
            "rigid": ({"toe_stiffness": 0.}, False, {}),
            "lateral": ({}, True, {}),
            "13.1": ({"steering_ratio": 13.1}, False, {}),
            "toe+": ({"rear_rod_dz": .0041150425}, False, {}),
            "toe-": ({"rear_rod_dz": -.0041243155}, False, {}),
        }
    if group == "fill":
        return {"held": ({}, False, {"inflation": "start"}),
                "varying": ({}, False, {"inflation": "carcass"}),
                "both": ({}, False, {"inflation": "carcass", "skin": "trial"})}
    return {"current": ({}, False, {}), "varying": ({}, False, {"inflation": "carcass"}),
            "road": ({}, False, {"skin": "road"}), "skin": ({}, False, {"skin": "trial"}),
            "both": ({}, False, {"inflation": "carcass", "skin": "trial"})}


def temperatures(logs, names, results):
    """Keep the first ten minutes after departure, including simulated losses of control."""
    spans = {}
    cold = set()
    for i, s in enumerate(logs):
        start = int(np.argmax(s["v"] > 9)) + 1
        if start + 30000 <= len(s["v"]):
            spans[i] = slice(start, start + 30000)
            if heat.cold_start(s):
                cold.add(i)
    print(f"{len(spans)} sessions with ten minutes from departure, {len(cold)} cold.")
    if not spans:
        return
    common = [heat.stint(*outputs) for outputs in zip(*results, strict=True)]
    clean = [i for i in cold if common[i] and common[i].start == spans[i].start]
    print(f"Mean absolute error in minutes 5–10. Pressure for cold starts and the {len(clean)} without resets.")
    print("                      skin (K)  pressure (kPa)  clean (kPa)  absolute rise (%)    lower pressure error")

    def rise(source):
        return np.median([heat.pressure_rise(source[i], w, spans[i]) for i in cold for w in heat.WHEELS])

    if cold:
        print(f"{'real':10s} {rise(logs):63.2f}")
    baseline = None
    for name, result in zip(names, results, strict=True):
        skin, pressure = [], {}
        for i, span in spans.items():
            hot = slice(span.start + 15000, span.stop)
            for w in heat.WHEELS:
                skin.append(np.mean(abs(result[i]["skin_" + w][hot] - logs[i]["ir_" + w][hot])))
                if i in cold:
                    measured = 100 * (logs[i]["bar_" + w][hot] - 1)
                    error = np.mean(abs(result[i]["kpa_" + w][hot] - measured))
                    pressure[i] = pressure.get(i, 0.) + error / len(heat.WHEELS)
        row = f"{name:10s} {np.mean(skin):18.2f}"
        if cold:
            if baseline is None:
                baseline = pressure
            improved = sum(pressure[i] < baseline[i] for i in cold)
            uninterrupted = f"{np.mean([pressure[i] for i in clean]):.2f}" if clean else "-"
            row += (f"{np.mean(list(pressure.values())):16.2f}{uninterrupted:>13s}{rise(result):17.2f}"
                    f"    {improved}/{len(cold)} vs {names[0]}")
        print(row)


def trial(group, logs):
    print(group)
    if group == "fill":
        logs = [s | {"conditions": s["conditions"] | s["fill"]} for s in logs]
    setups = variants(group)
    thermal = group in ("weather", "fill")
    results = [gt.prediction(gt.track_drive(logs, gt.calibrated(changes), bushings=lateral, **options), thermal=thermal)
               for changes, lateral, options in setups.values()]
    gt.compare_results(logs, list(setups), results)
    if thermal:
        temperatures(logs, list(setups), results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--logs", type=Path, default=gt.LOGS)
    parser.add_argument("groups", nargs="+", choices=("suspension", "tyres", "weather", "fill"))
    args = parser.parse_args()
    logs = gt.sessions(args.logs, "2025-06-01", "2026-04-05", 1.2)
    gt.calibrate_gyro(logs)
    prepared = None
    for group in args.groups:
        if group in ("weather", "fill"):
            if prepared is None:
                with ThreadPoolExecutor(8) as pool:
                    selected = [s for s in logs if s["id"][:10] >= "2025-07-24"]
                    prepared = [s for s in pool.map(lambda s: heat.prepare(args.logs, s), selected) if s]
            trial(group, prepared)
        else:
            trial(group, logs)


if __name__ == "__main__":
    main()
