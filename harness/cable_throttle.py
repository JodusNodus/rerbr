"""Write temporary car specs for the part_load bench: the car's own throttle with other linkages.

The linkage shapes are guesses. Change the primary travel at 30% pedal independently
of where the secondary starts to open. Both reach the open stop at full pedal.
"""
import argparse
import json
import math
from pathlib import Path


def plate(mm, points):
    pedal = {"name": "pedal", "unit": "1"}
    shaft = {"name": "shaft travel", "unit": "1"}
    return {"bore": mm / 1000, "travel": {"x": pedal, "y": shaft, "points": points}}


def secondary(q, start):
    """Linear in primary travel after engagement. Invert the primary cam to locate that pedal."""
    pedal = 0.3 * start / q if start <= q else 0.3 + 0.7 * (start - q) / (1 - q)
    points = [(0, 0)]
    if start > 0:
        points.append((pedal, 0))
    if start < q:
        points.append((0.3, (q - start) / (1 - start)))
    return points + [(1, 1)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("car", type=Path)
    parser.add_argument("out", type=Path, help="new directory for the trials")
    parser.add_argument("primary_mm", type=float)
    parser.add_argument("secondary_mm", nargs="?", type=float)
    parser.add_argument("--starts", type=float, nargs="+", help="degrees of primary travel before engagement")
    parser.add_argument("--areas", type=float, nargs="+", default=[100], help="effective area in percent of nominal")
    args = parser.parse_args()
    if bool(args.starts) != (args.secondary_mm is not None):
        parser.error("give a second bore and --starts together")
    # Physical assumes a butterfly closed at 7 degrees and fully open at 90.
    if any(not 0 <= angle < 83 for angle in args.starts or []):
        parser.error("the secondary must engage before 83 degrees of primary travel")
    sizes = [args.primary_mm, args.secondary_mm, *args.areas]
    if any(not (math.isfinite(x) and x > 0) for x in sizes if x is not None):
        parser.error("bores and area percentages must be finite and positive")
    spec = json.loads(args.car.read_text())
    args.out.mkdir()

    def write(name, plates):
        spec["engine"]["cable_throttle"] = plates
        (args.out / f"{name}.json").write_text(json.dumps(spec))

    for area in args.areas:
        scale = math.sqrt(area / 100)
        for pct in (25, 30, 35):
            name = f"area{area:g}-cam{pct}"
            q = pct / 100
            points = [(0, 0), (0.3, q), (1, 1)]
            primary = plate(scale * args.primary_mm, points)
            if not args.starts:
                write(name, [primary])
                continue
            diameter = math.hypot(args.primary_mm, args.secondary_mm)
            write(f"{name}-single", [plate(scale * diameter, points)])
            for angle in args.starts:
                second = plate(scale * args.secondary_mm, secondary(q, angle / 83))
                write(f"{name}-start{angle:g}", [primary, second])


if __name__ == "__main__":
    main()
