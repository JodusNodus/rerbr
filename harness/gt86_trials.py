"""GT86 sensitivity tests on `gt86_replay.py`'s calibrated car, one change at a time. What each group shows:

- `suspension`: the front hubs' yaw spring helps gentle and medium turns, rigid mounts win outside slides on five of the
  seven validation days. Rear toe-in of ±0.10 deg per 25 mm of bump helps one kind of turn and hurts another; the real toe
  curve is not known.
- `tyres`, `weather`, `fill`: the measured fill with the gas law brings the pressure's error from 21.2 to 5.7 kPa, and the yaw
  error outside slides rises on every validation day.
- `weather`, `fill`: a tenth of the road's heat conduction brings the skin's error from 37.8 to 24.3 K. A shorter way through
  the rubber as well brings it to 18.6 K and more than doubles the spins.
- `targets`: which gas temperature a setup's pressure stands for cannot be read here, the best one differs between the days
  the car was fitted on and the others.

    cargo build --release -p rerbr-car-physics --example replay
    scripts/heavy.sh python3 harness/gt86_trials.py suspension tyres weather targets fill
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import gt86_heat as heat
import gt86_replay as gt

THERMAL = ("weather", "targets", "fill")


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
    if group == "targets":
        # Keep the same tread reference, only vary the temperature assigned to the 2 bar setting.
        gas = {"inflation": "carcass"}
        return {"fixed": ({}, False, {}),
                **{f"gas{c}": ({}, False, gas | {"gas_ref": c}) for c in (75, 60, 55, 45)},
                **{f"road{c}": ({}, False, gas | {"gas_ref": c, "skin": "road"}) for c in (55, 45)}}
    if group == "fill":
        return {"held": ({}, False, {"inflation": "start"}),
                "varying": ({}, False, {"inflation": "carcass"}),
                "road": ({}, False, {"inflation": "carcass", "skin": "road"}),
                "both": ({}, False, {"inflation": "carcass", "skin": "trial"})}
    return {"current": ({}, False, {}), "varying": ({}, False, {"inflation": "carcass"}),
            "road": ({}, False, {"skin": "road"}), "skin": ({}, False, {"skin": "trial"}),
            "both": ({}, False, {"inflation": "carcass", "skin": "trial"})}


def exits(s):
    """First four seconds on a fast, unbraked straight after cornering, at 50 Hz."""
    straight = (abs(s["lat"]) < .25) & (s["v"] > 20) & (s["brake"] < .02)
    for a, b in gt.spans(straight):
        if a >= 150 and b - a >= 200 and np.max(abs(s["lat"][a-150:a])) >= .9:
            yield slice(a, a+200)


def cooling(logs, names, results):
    """Compare the undriven axle's temperature changes independently of its absolute offset."""
    def drop(record, channel, span):
        front = np.mean([record[channel + w][span] for w in ("fl", "fr")], axis=0)
        return front[:20].mean() - front[-20:].mean()

    drops, days = [], []
    for i, s in enumerate(logs):
        for span in exits(s):
            if any(r[i]["stopped"][span.start-150:span.stop].any() for r in results):
                continue
            days.append(s["id"][:10])
            drops.append([drop(s, "ir_", span), *(drop(r[i], "skin_", span) for r in results)])
    if drops:
        real, *trials = np.asarray(drops).T
        print(f"Front surface cooling on {len(real)} matched exits, recorded median {np.median(real):.2f} K")
        by_day = [np.asarray(days) == day for day in set(days)]
        control = abs(trials[0] - real)
        for name, trial in zip(names, trials, strict=True):
            error = abs(trial - real)
            wins = sum(error[m].mean() < control[m].mean() for m in by_day)
            print(f"{name:10s} median {np.median(trial):6.2f} K   MAE {error.mean():6.2f} K"
                  f"   lower on {wins}/{len(by_day)} days vs {names[0]}")


def temperatures(logs, names, results):
    """Keep the first ten minutes after departure, including simulated losses of control."""
    spans = {}
    starts = {}
    for i, s in enumerate(logs):
        start = heat.departure(s) + 1
        if heat.cold_start(s):
            starts[i] = start
        if start + 30000 <= len(s["v"]):
            spans[i] = slice(start, start + 30000)
    cold = starts.keys() & spans.keys()
    print(f"{len(spans)} sessions with ten minutes from departure, {len(cold)} cold.")
    # Short outings can still test the setup conversion, e.g. the annotated Fuji run.
    if starts:
        print(f"Departure pressure MAE (kPa), {len(starts)} cold starts including short outings")
        for name, result in zip(names, results, strict=True):
            errors = [abs(result[i]["kpa_" + w][start] - logs[i]["fill"]["fill_" + w])
                      for i, start in starts.items() for w in heat.WHEELS]
            print(f"{name:10s} {np.mean(errors):6.2f}")
    if not spans:
        return
    common = [heat.stint(*outputs) for outputs in zip(*results, strict=True)]
    clean = [i for i in cold if common[i] and common[i].start == spans[i].start]
    # Check sensitivity without using pressure from later in the drive to initialise the model.
    fresh = [i for i in cold if logs[i]["all_refreshed"] < logs[i]["t"][starts[i]-1] + 5]
    development = [i for i in cold if logs[i]["id"][:10] in gt.DEVELOPMENT]
    validation = [i for i in cold if logs[i]["id"][:10] in gt.VALIDATION]
    print(f"All four sensors refreshed before the middle of the fill window on {len(fresh)} cold starts.")
    print(f"Mean absolute error in minutes 5–10. Pressure for cold starts and the {len(clean)} without resets.")
    print("                      skin (K)  pressure (kPa)  clean (kPa)  absolute rise (%)"
          "    lower pressure error     dev / validation / refreshed (kPa)")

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
            for indices in (development, validation, fresh):
                subset = [pressure[i] for i in indices]
                row += f"  {np.mean(subset):6.2f} ({len(subset)})" if subset else "       -"
        print(row)


def trial(group, logs):
    print(group)
    if group == "fill":
        logs = [s | {"conditions": s["conditions"] | s["fill"]} for s in logs]
    setups = variants(group)
    thermal = group in THERMAL
    results = [gt.prediction(gt.track_drive(logs, gt.calibrated(changes), bushings=lateral, **options), thermal=thermal)
               for changes, lateral, options in setups.values()]
    gt.compare_results(logs, list(setups), results)
    if thermal:
        temperatures(logs, list(setups), results)
        cooling(logs, list(setups), results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--logs", type=Path, default=gt.LOGS)
    parser.add_argument("groups", nargs="+", choices=("suspension", "tyres", *THERMAL))
    args = parser.parse_args()
    logs = gt.sessions(args.logs, "2025-06-01", "2026-04-05", 1.2)
    gt.calibrate_gyro(logs)
    prepared = None
    for group in args.groups:
        if group in THERMAL:
            if prepared is None:
                with ThreadPoolExecutor(8) as pool:
                    selected = [s for s in logs if s["id"][:10] >= "2025-07-24"]
                    prepared = [s for s in pool.map(lambda s: heat.prepare(args.logs, s), selected) if s]
            trial(group, prepared)
        else:
            trial(group, logs)


if __name__ == "__main__":
    main()
