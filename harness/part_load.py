"""Summarise the part_load --csv and --sensitivity tables together. See notes/part-throttle.md.

    python3 -IB harness/part_load.py OUT/*.csv
"""
import csv
from collections import defaultdict
import sys

import numpy as np


def spread(numbers):
    return "/".join(f"{n:.1f}" for n in np.percentile(numbers, (10, 50, 90)))


def main(paths):
    holds, trials = defaultdict(dict), {}
    for path in paths:
        with open(path, newline="") as stream:
            for row in csv.DictReader(stream):
                key = row["car"], int(row["rpm"])
                if "pedal_pct" in row:
                    pedal = int(row["pedal_pct"])
                    if pedal in holds[key]:
                        raise ValueError(f"{path}: repeated {key} at {pedal}%")
                    holds[key][pedal] = row
                else:
                    if key in trials:
                        raise ValueError(f"{path}: repeated sensitivity trial for {key}")
                    trials[key] = row
    if not holds or holds.keys() != trials.keys():
        raise ValueError("need matching --csv and --sensitivity results for each car and rpm")

    classes, steps = defaultdict(list), defaultdict(list)
    history, cuts, changed = {}, set(), defaultdict(dict)
    active_cars, extra_zeros = set(), set()
    drops = defaultdict(list)
    for (name, rpm), data in holds.items():
        row, trial = data[30], trials[name, rpm]
        kind = (row["turbo"], row["actuation"], row["intake"])
        pedals = sorted(data)
        held = np.array([float(data[p]["held_nm"]) for p in pedals])
        span = held[-1] - held[0]
        if (pedals[0], pedals[-1]) != (0, 100) or held[-1] <= 0 or span <= 0:
            raise ValueError(f"{name} {rpm}: invalid torque range")
        if float(trial["part30_nm"]) != float(row["held_nm"]) or float(trial["full_nm"]) != held[-1]:
            raise ValueError(f"{name} {rpm}: baseline changed between trials")
        for p in [25, 30, 50]:
            classes[kind, rpm, p].append(100 * float(data[p]["held_nm"]) / held[-1])
        for column in ["held_nm", "first_200ms_nm", "first_second_nm"]:
            if np.any(np.diff([float(data[p][column]) for p in pedals]) < 0):
                drops[column].append((name, rpm))
        history[name, rpm] = 100 * max(abs(float(r["after_lift_nm"]) - float(r["held_nm"]))
                                       for r in data.values()) / span
        if int(trial["zeros_removed"]):
            cuts.add(name)
        if int(trial["zeros_removed"]) > 1:
            extra_zeros.add(name)
        if trial["als_at_pickup"] == "true":
            active_cars.add(name)
        for fit in ("refit", "keep_first"):
            changed[fit, 30][name, rpm] = abs(float(trial[fit + "30_nm"]) - float(row["held_nm"]))
            changed[fit, 100][name, rpm] = abs(float(trial[fit + "_full_nm"]) - held[-1])
        for prefix in ("", "off_"):
            delta = float(trial[prefix + "above_nm"]) - float(trial[prefix + "below_nm"])
            steps[trial["als_at_pickup"], prefix].append(100 * delta / span)

    print(len({name for name, _ in holds}), "cars,", sum(map(len, holds.values())), "points")
    print("Turbo, actuation, intake, rpm, pedal %, cars, net % of full torque (p10/50/90)")
    for (kind, rpm, pedal), values in sorted(classes.items()):
        if (pedal == 30 and rpm in (2000, 3000, 4000, 6000)) or (rpm, pedal) in ((2500, 50), (3000, 25)):
            print(*kind, rpm, pedal, len(values), spread(values))
    print("Reversals as pedal rises, by car and rpm", dict(drops))
    print("Anti-lag active before pickup on", len(active_cars), "cars")
    print("Above-limit zeros in", len(cuts), "cars, more than one in", len(extra_zeros))
    print("Maximum effect of history in points", max(history, key=history.get), round(max(history.values()), 3))
    for (fit, pedal), values in changed.items():
        title = f"{fit} at {pedal}%, Nm"
        if pedal == 30:
            isolated = {name for (name, rpm), v in values.items()
                        if v > 10 and changed[fit, 100][name, rpm] < 1}
            print(fit, "cars changing over 10 Nm at 30% while full changes under 1 Nm", len(isolated))
        peak = max(values, key=values.get)
        print(title, "max", peak, round(values[peak], 3), "cars above 1 / 10",
              *(len({name for (name, _), v in values.items() if v > limit}) for limit in [1, 10]))
    for (active, prefix), values in sorted(steps.items()):
        print("Anti-lag active", active, "trial", prefix or "stock", len(values), "9.99 to 10.01%, points", spread(values))


if __name__ == "__main__":
    main(sys.argv[1:])
