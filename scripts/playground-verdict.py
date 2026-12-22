"""Check the Golf's Playground traces against the committed tolerances."""
import csv
import itertools
import math
from pathlib import Path
import statistics
import sys


def trace(path):
    with path.open() as stream:
        fields = stream.readline().removeprefix("# ").split()
        columns = {field: [] for field in fields}
        for step, line in enumerate(stream):
            values = [float(value) for value in line.split()]
            row = dict(zip(fields, values, strict=True))
            if row["step"] != step or not all(math.isfinite(value) for value in values):
                raise ValueError(f"{path.name} has an invalid sample at step {step}")
            for field, value in row.items():
                columns[field].append(value)
    if not columns["step"]:
        raise ValueError(f"{path.name} has no samples")
    return columns


def suspension_load(columns):
    # Both lanes cross the same x coordinates. These bounds cover the ribs
    # after the launch transient and before the washboard feathers out.
    return statistics.pstdev(
        load for x, load in zip(columns["x"], columns["fl_fz"]) if 300 <= x <= 365
    )


def front_unloaded_seconds(columns):
    # The big jump crests at x = 423 m. Use its approach and runout window.
    air = (
        400 <= x <= 450 and speed >= 15 and left < 1 and right < 1
        for x, speed, left, right in zip(
            columns["x"], columns["speed"], columns["fl_fz"], columns["fr_fz"]
        )
    )
    longest = max((sum(group) for active, group in itertools.groupby(air) if active), default=0)
    dt = columns["time"][1] - columns["time"][0]
    return longest * dt


def verdict(directory):
    measured = {}
    for course in ("mixed", "smooth", "washboard", "jumps"):
        columns = trace(directory / f"{course}.trace")
        measured[course, "finish_s"] = columns["time"][-1]
        measured[course, "max_off_line_m"] = max(columns["off"])
        measured[course, "max_speed_mps"] = max(columns["speed"])
        if course == "mixed":
            measured[course, "braking_g"] = max(
                -g for g, brake in zip(columns["glong"], columns["brk"]) if brake > 0.1
            )
            measured[course, "cornering_g"] = max(map(abs, columns["glat"]))
        if course in ("smooth", "washboard"):
            measured[course, "front_load_sd_n"] = suspension_load(columns)
        if course == "jumps":
            measured[course, "front_unloaded_s"] = front_unloaded_seconds(columns)

    limits = Path(__file__).resolve().parents[1] / "data/playground-gate.csv"
    passed = True
    with limits.open(newline="") as stream:
        for limit in csv.DictReader(stream):
            course, metric = limit["course"], limit["metric"]
            low, high = limit["minimum"], limit["maximum"]
            value = measured.pop((course, metric))
            within = float(low) <= value <= float(high)
            print(f"{course} {metric} {value:.3f} [{low}, {high}] {'ok' if within else 'FAIL'}")
            passed &= within
    if measured:
        raise ValueError(f"missing tolerances for {', '.join('/'.join(key) for key in measured)}")
    return passed


if __name__ == "__main__":
    try:
        sys.exit(0 if verdict(Path(sys.argv[1])) else 1)
    except (OSError, KeyError, ValueError, IndexError) as error:
        sys.exit(f"Playground trace check failed ({error})")
