"""Check the throttle and intake separately on the Fuji GT86 log: manifold over barometric pressure from the driver's pedal
through the physical car's electronic pedal table, and from the plate's own travel.

The log (`fuji_a_2248.csv`, from https://github.com/m3rlin45/libxrk's test data) has pedal, plate, manifold and barometric
pressure together. At 27.5-42.5 % pedal the mean absolute error is 0.142 from the pedal and 0.008 from the plate at 4500-6000
rpm (14 runs), 0.198 and 0.013 at 6000-7300 (36 runs): the air flow through a known plate holds, a race car's pedal table
reads this road car's pressure too low. The bore is Toda Racing's nominal 65 mm for the FA20, tried from 62 to 68. The plate
sensor's zero is assumed, 15.98 tried from 13 to 19; at 5-25 % pedal that is enough to blur the two apart. It says nothing of
torque.

    cargo build --release -p rerbr-car-physics --example part_load
    python3 harness/gt86_pressure.py [fuji_a_2248.csv]
"""
import argparse
import io
import json
import math
from pathlib import Path
import subprocess
import tempfile

import numpy as np

from gt86_replay import LOGS, ROOT, car, fuji_channels, values


def observations(path, span):
    _, data = fuji_channels(path, "Time", "PPS", "TPS", "RPM", "Gear", "MAP", "Baro", "BrakeSw", "ClutchSw")
    time, pedal, plate, rpm, gear, pressure, baro, brake, clutch = data

    def spread(x):
        return np.ptp(np.lib.stride_tricks.sliding_window_view(x, 11), axis=1)

    # Eleven samples span half a second on this 20 Hz logger.
    stable = np.r_[np.zeros(10, bool), (spread(time) <= 0.501) & (spread(pedal) <= span)
                   & (spread(gear) == 0) & (spread(brake) == 0) & (spread(clutch) == 0)]
    stable &= (brake == 0) & (clutch == 0) & (gear >= 2)
    ratio = pressure / baro
    for lower, upper in [(1500, 3000), (3000, 4000), (4000, 4500), (4500, 6000), (6000, 7300)]:
        for lo, hi in [(5, 25), (27.5, 42.5)]:
            use = stable & (rpm >= lower) & (rpm < upper) & (pedal >= lo) & (pedal < hi)
            samples = np.flatnonzero(use)
            if samples.size:
                runs = np.split(samples, np.flatnonzero(np.diff(samples) > 4) + 1)
                points = [[np.median(x[r]) for x in (rpm, pedal, plate, ratio)] for r in runs]
                yield (lower, upper, lo, hi), np.array(points)


def predict(points, bore, path):
    spec = car(values({}))
    # Group R2 selects the race pedal table for this trial. The actual GT86 is a road car.
    spec.update(group="Group R2", year=2012)
    spec["engine"]["inlet_area"] = math.pi * (bore / 2000) ** 2
    path.write_text(json.dumps(spec))
    # Observed sensor endpoints may miss the mechanical stop. Sweep the assumed zero.
    inputs = []
    for rpm, pedal, tps, _ in points:
        for zero in (13, 15.98, 19):
            plate = np.clip((tps - zero) / (96.35 - zero), 0, 1)
            inputs.append(f"{rpm} {pedal / 100} {plate}")
    cmd = [ROOT / "target/release/examples/part_load", "--pressure", path]
    out = subprocess.check_output(cmd, text=True, input="\n".join(inputs))
    return np.loadtxt(io.StringIO(out)).reshape(len(points), 3, 2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, nargs="?", default=LOGS.parent / "libxrk-toyota-86-fuji-2025/fuji_a_2248.csv")
    parser.add_argument("--span", type=float, default=4.0, help="maximum pedal range in percentage points")
    args = parser.parse_args()
    print("rpm pedal% runs | mean absolute MAP/baro error by pedal and by plate (nominal, min, max), nominal signed errors")
    bins = list(observations(args.log, args.span))
    if not bins:
        parser.error("no qualifying runs")
    points = np.concatenate([runs for _, runs in bins])
    with tempfile.TemporaryDirectory() as folder:
        predictions = np.array([predict(points, d, Path(folder) / "car.json") for d in (62, 65, 68)])
    differences = predictions - points[:, 3][None, :, None, None]
    start = 0
    for (lower, upper, lo, hi), runs in bins:
        window = differences[:, start:start+len(runs)]
        start += len(runs)
        errors = np.abs(window).mean(axis=1)
        estimates = [(v[1, 1], v.min(), v.max()) for v in errors.transpose(2, 0, 1)]
        print(f"{lower}-{upper} {lo}-{hi} {len(runs):3} |", "  ".join(
            " ".join(f"{e:.3f}" for e in triple) for triple in estimates),
            " |", " ".join(f"{e:+.3f}" for e in window[1, :, 1].mean(axis=0)))


if __name__ == "__main__":
    main()
