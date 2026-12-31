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


def held(values, columns):
    """The most of `values` held for 0.1 s. One step's peak moves by a tenth of a g with the last digit of a wheel's
    load, on a car that drives the same."""
    steps = round(0.1 / (columns["time"][1] - columns["time"][0]))
    sums = [0, *itertools.accumulate(values)]
    return max(b - a for a, b in zip(sums, sums[steps:])) / steps


def verdict(directory, rebaseline=False):
    measured = {}
    for course in ("mixed", "tarmac", "smooth", "washboard", "jumps"):
        columns = trace(directory / f"{course}.trace")
        measured[course, "finish_s"] = columns["time"][-1]
        measured[course, "max_off_line_m"] = max(columns["off"])
        measured[course, "max_speed_mps"] = max(columns["speed"])
        if course in ("mixed", "tarmac"):
            braking = [-g if brake > 0.1 else 0 for g, brake in zip(columns["glong"], columns["brk"])]
            measured[course, "braking_g"] = held(braking, columns)
            measured[course, "cornering_g"] = held(map(abs, columns["glat"]), columns)
        if course in ("smooth", "washboard"):
            measured[course, "front_load_sd_n"] = suspension_load(columns)
        if course == "jumps":
            measured[course, "front_unloaded_s"] = front_unloaded_seconds(columns)

    limits = Path(__file__).resolve().parents[1] / "data/playground-gate.csv"
    with limits.open(newline="") as stream:
        rows = list(csv.DictReader(stream))
    passed = True
    moved = 0
    for row in rows:
        course, metric = row["course"], row["metric"]
        low, high, baseline = row["minimum"], row["maximum"], row["baseline"]
        value = measured.pop((course, metric))
        within = float(low) <= value <= float(high)
        change = ""
        if f"{value:.3f}" != baseline:
            moved += 1
            change = f", baseline {baseline} ({value - float(baseline):+.3f})"
        print(f"{course} {metric} {value:.3f} [{low}, {high}] {'ok' if within else 'FAIL'}{change}")
        passed &= within
        row["baseline"] = f"{value:.3f}"
    if measured:
        raise ValueError(f"missing tolerances for {', '.join('/'.join(key) for key in measured)}")
    print(f"{moved} of {len(rows)} metrics moved from the baseline" if moved else "every metric at its baseline")
    if moved and passed and not rebaseline:
        print("FAIL: what drives now is not what drove; if that is meant, write it with scripts/gate.sh --rebaseline")
    if rebaseline and moved and passed:
        with limits.open("w", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=rows[0].keys(), lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        print(f"baseline written to {limits.name}")
    return passed and (rebaseline or not moved)


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3) or sys.argv[2:] not in ([], ["--rebaseline"]):
        sys.exit("usage: playground-verdict.py TRACE_DIR [--rebaseline]")
    try:
        sys.exit(0 if verdict(Path(sys.argv[1]), sys.argv[2:] == ["--rebaseline"]) else 1)
    except (OSError, KeyError, ValueError, IndexError) as error:
        sys.exit(f"Playground trace check failed ({error})")
