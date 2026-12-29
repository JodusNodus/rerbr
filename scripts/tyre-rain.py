#!/usr/bin/env python3
"""Summarise the tyre_rain example's rig and water-map CSVs. See notes/tyre-realism.md."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
from statistics import median

DRY, WET = "rally-tarmac-dry", "rally-tarmac-wet"
SPEEDS = (49, 69, 98, 138)
METRICS = ("side", "brake", "locked", "side_30", "side_6_braking_10pct")


def read(path):
    with path.open(newline="") as f:
        yield from csv.DictReader(f)


def write(path, fields, rows):
    with path.open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(fields)
        for row in rows:
            writer.writerow(round(value, 6) if isinstance(value, float) else value for value in row)


def load(curves, maps):
    rig = {}
    for r in read(curves):
        key = (r["tyre"], int(r["kmh"]), int(r["load_n"]), float(r["wetness"]), float(r["extra_mm"]), r["trial"])
        if key in rig:
            raise ValueError(f"duplicate result {key}")
        rig[key] = tuple(float(r[k]) for k in METRICS)
    groups = defaultdict(list)
    for r in read(maps):
        groups[r["stage"], r["weather"]].append((float(r["wetness"]), float(r["extra_mm"]), float(r["wheel_path_m"])))
    return rig, groups


def level(rig, bins, speed, tyre, trial, standing, minimum=0.0):
    # Average forces at equal load over distance, then divide. A mean of
    # ratios would attach more weight to points with a small denominator.
    def peak(w, h):
        side = rig[tyre, speed, 4000, w, h if standing else 0, trial][0]
        return max(side, minimum) if h == 0 else side

    return sum(length * peak(w, h) for w, h, length in bins) / sum(length for _, _, length in bins)


def stage_rows(rig, groups):
    for (stage, weather), bins in sorted(groups.items()):
        for v in SPEEDS:
            ref = rig[DRY, v, 4000, 0, 0, "current"][0]
            dry, wet = [level(rig, bins, v, t, "current", True) for t in (DRY, WET)]
            original = level(rig, bins, v, WET, "uncorrected", True)
            # Smallest uplift if only dips below saturation with no extra water are filled.
            saturated = rig[WET, v, 4000, 1, 0, "uncorrected"][0]
            floor = level(rig, bins, v, WET, "uncorrected", True, minimum=saturated)
            raised = level(rig, bins, v, WET, "wet+1", True)
            film = level(rig, bins, v, WET, "current", False)
            yield (stage, weather, v, dry/ref, wet/ref, wet/dry, (wet-film)/ref, raised/ref, raised/dry,
                   original/ref, original/dry, floor/dry)


def damp_rows(rig, groups):
    # Compare trials at the same wetness with no standing water. Isolate
    # the material interpolation from the existing deep-water model.
    for ty in (DRY, WET, "classic-tarmac", "classic-wet"):
        for trial in sorted({k[-1] for k in rig if k[0] == ty}):
            d, m, w = [rig[ty, 50, 4000, x, 0, trial] for x in (0, .25, 1)]
            changes = [0.0] * len(METRICS)
            for key, values in rig.items():
                if key[0] != ty or key[-1] != trial:
                    continue
                before = rig[(*key[:-1], "uncorrected")]
                if trial != "wet+1" and key[3] in (0, 1) and before != values:
                    raise ValueError(f"damp trial moved an endpoint {key}")
                if trial == "current" and values[1:3] != before[1:3]:
                    raise ValueError(f"side correction moved braking or locked grip {key}")
                if key[2] != 4000 or key[4] != 0:
                    continue
                for i, value in enumerate(values):
                    changes[i] = max(changes[i], abs(value / before[i] - 1))
            ref = rig[DRY if ty.startswith("rally") else "classic-tarmac", 69, 4000, 0, 0, "current"][0]
            typical = median(level(rig, bins, 69, ty, trial, False) for (_, weather), bins in groups.items()
                             if weather == "wet")
            yield (ty, trial, m[0]/d[0], m[0]/w[0], m[1]/d[1], m[1]/w[1], typical/ref, *changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("curves", type=Path)
    parser.add_argument("maps", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    rig, groups = load(args.curves, args.maps)
    args.out.mkdir(exist_ok=True, parents=True)
    write(args.out / "tyre-rain.csv", ("stage", "weather", "kmh", "dry_over_dry", "wet_over_dry", "wet_over_other",
          "extra_water_delta", "raised_over_dry", "raised_over_other", "uncorrected_over_dry", "uncorrected_over_other",
          "floor_over_other"), stage_rows(rig, groups))
    write(args.out / "tyre-damp.csv", ("tyre", "trial", "side_damp_dry", "side_damp_wet", "brake_damp_dry",
          "brake_damp_wet", "wet_maps_over_dry_69", *("max_shift_" + k for k in METRICS)), damp_rows(rig, groups))


if __name__ == "__main__":
    main()
