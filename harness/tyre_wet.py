"""Spain's wet asphalt against a dry year on the same roads, same driver.

  scripts/heavy.sh cargo run --release -p rerbr-car-physics --example tyre_ideal -- --speeds YARIS_DIR > ideal.csv
  python3 -B harness/tyre_wet.py ~/rerbr-dev/wrc-telemetry ideal.csv --checks checks.csv

YARIS_DIR is the unpacked 2018 Yaris WRC. stdout is kept as data/tyre-spain-driver.csv, the checks as
data/tyre-spain-checks.csv: Latvala at Querol and El Montmell, 2018 SS9/10 on Toyota's full wets against 2019 SS8/9
(assumed dry), and 2019 SS11/12 as a dry control.

Only positions and timestamps enter the estimates. The reference car (Sordo, 2019) picks the corners at its speed
minima, without looking at the measured driver's grip, speed or change between years. Demand is not grip: the median
corner takes 90 % of the car's ideal in the wet and 81 % in the dry, so the wet over the dry demand (0.91 by heading,
0.88 by speed squared) is over the tyres' own ratio. Water depth, banking and tyre condition are unknown.
"""
import argparse
import csv
from pathlib import Path
import sys

import numpy as np

from rally_wot import load_telemetry

RADIUS = 6371000


def trajectory(root, year, ss, driver):
    return track(root / f"espana-{year}", ss, driver, (1.4, 41.4))


def track(folder, ss, driver, origin):
    path = folder / f"df_telemetrymergeddata_SS{ss}_{driver}.csv"
    a = np.array([(r["t"], *r["pos"]) for r in load_telemetry(path)])
    t, lon, lat = a[np.r_[True, np.diff(a[:, 0]) > .02]].T
    # Common local origin for all passes. Work at 10 Hz with half-second smoothing.
    x = np.radians(lon - origin[0]) * RADIUS * np.cos(np.radians(origin[1]))
    y = np.radians(lat - origin[1]) * RADIUS
    grid = np.arange(0, t[-1] - t[0], .1)
    p = np.convolve(np.interp(grid, t - t[0], x + 1j * y), np.ones(5) / 5, "same")
    gap = np.diff(t)[np.clip(np.searchsorted(t - t[0], grid) - 1, 0, len(t) - 2)]
    return p, gap


def motion(path, half):
    p, gap = path
    # Speed along the path and the change in course across the same window.
    distance = np.r_[0, np.cumsum(abs(np.diff(p)))]
    speed = (np.roll(distance, -half) - np.roll(distance, half)) / (.2 * half)
    chord = np.roll(p, -2) - np.roll(p, 2)
    turn = np.angle(np.roll(chord, -half) * np.roll(chord, half).conj())
    g = speed * turn / (.2 * half * 9.81)
    clean = np.convolve((gap > .61).astype(int), np.ones(2 * max(half, 8) + 11), "same") == 0
    clean[:14] = clean[-14:] = False
    return p, speed, g, clean


def bends(reference):
    # The reference pass has to slow into a turn and accelerate out of it.
    _, v, g, clean = reference
    for i in range(35, len(v) - 35):
        if (clean[i] and 40 <= v[i] * 3.6 < 170 and .8 <= abs(g[i]) < 2.2
                and np.argmin(v[i-10:i+11]) == 10
                and min(v[i-30], v[i+30]) > v[i] + 3):
            yield i


def circle(arc, speed):
    # Fit the centre locally. On a changing line a single radius can be
    # misleading, so retain the residual for the consistency check.
    arc = arc - arc.mean()
    design = np.column_stack((2 * arc.real, 2 * arc.imag, np.ones(len(arc))))
    x, y, _ = np.linalg.lstsq(design, abs(arc)**2, rcond=None)[0]
    radii = abs(arc - complex(x, y))
    return speed**2 / (9.81 * radii.mean()), radii.std()


def nearest(p, point):
    return abs(p - point).argmin()


def matched(trace, point, sign, half):
    p, v, g, clean = trace
    i = nearest(p, point)
    if not clean[i] or abs(p[i] - point) > 10 or sign * g[i] <= 0 or v[i] < 8:
        return None
    return abs(g[i]), v[i] * 3.6, *circle(p[i-half:i+half+1], v[i])


def capacity(table, tag, speed):
    if not (table[tag][0, 0] <= np.min(speed) and np.max(speed) <= table[tag][-1, 0]):
        raise ValueError(f"no ideal result for {speed} km/h")
    return np.interp(speed, table[tag][:, 0], table[tag][:, 1])


def stage(root, ss, half, table):
    def read(year, number, name):
        return motion(trajectory(root, year, number, name), half)

    # Pick the same points on a third pass for both windows. Neither of the
    # compared passes sets the admission threshold.
    ref = motion(trajectory(root, 2019, ss - 1, "Sordo"), 5)
    wet = read(2018, ss, "Latvala")
    dry = read(2019, ss - 1, "Latvala")
    repeat = read(2019, ss + 2, "Latvala")
    for i in bends(ref):
        def at(trace):
            return matched(trace, ref[0][i], np.sign(ref[2][i]), half)

        w, d, again = map(at, (wet, dry, repeat))
        if w is None or d is None:
            continue

        def row(group, pass_, tag):
            g, v, arc, scatter = pass_
            dry_g, dry_v, dry_arc, dry_scatter = d
            a, b = capacity(table, tag, v), capacity(table, 37, dry_v)
            metrics = dict(reference_kmh=ref[1][i] * 3.6, pass_kmh=v, dry_kmh=dry_v,
                           pass_g=g, dry_g=dry_g, ideal_pass_g=a, ideal_dry_g=b,
                           heading_ratio=g/dry_g, speed_squared_ratio=(v/dry_v)**2, ideal_ratio=a/b,
                           pass_over_ideal=g/a, dry_over_ideal=dry_g/b,
                           pass_circle_over_ideal=arc/a, dry_circle_over_ideal=dry_arc/b)
            counts = dict(pass_above_ideal_count=g > a, dry_above_ideal_count=dry_g > b,
                          pass_both_above_count=min(g, arc) > a and scatter <= .46,
                          dry_both_above_count=min(dry_g, dry_arc) > b and dry_scatter <= .46)
            return group, (ss, i), metrics, counts

        yield row("wet", w, 39)
        if again is not None:
            yield row("wet with control", w, 39)
            yield row("dry control", again, 37)


def summary(samples, window):
    for group in sorted({s[0] for s in samples}):
        rows = [(m, c) for name, _, m, c in samples if name == group]
        for lo, hi in [(40, 170), (40, 60), (60, 80), (80, 120), (120, 170)]:
            selected = [(m, c) for m, c in rows if lo <= m["reference_kmh"] < hi]
            if not selected:
                continue
            yield dict(window_s=window, comparison=group, from_kmh=lo, below_kmh=hi, bends=len(selected),
                       **{k: round(float(np.median([m[k] for m, _ in selected])), 4) for k in rows[0][0]},
                       **{k: sum(int(c[k]) for _, c in selected) for k in rows[0][1]})


def check_bends(root, table, keys):
    # A pass above the flat-road estimate may reflect the bend itself.
    # Check another Toyota in the rain and another driver on the dry pass
    # at those same locations. Keep the same Yaris model as a yardstick.
    for ss in sorted({s for s, _ in keys}):
        ref = motion(trajectory(root, 2019, ss - 1, "Sordo"), 5)
        for year, driver, tag in [(2018, "Latvala", 39), (2018, "Lappi", 39),
                                  (2019, "Latvala", 37), (2019, "Ogier", 37)]:
            path = trajectory(root, year, ss if year == 2018 else ss - 1, driver)
            for half in (5, 8):
                trace = motion(path, half)
                for index, (_, i) in enumerate(sorted(k for k in keys if k[0] == ss), 1):
                    sample = matched(trace, ref[0][i], np.sign(ref[2][i]), half)
                    if sample is None:
                        continue
                    g, v, arc, scatter = sample
                    peak = capacity(table, tag, v)
                    yield dict(wet_stage=ss, bend=index, year=year, driver=driver, window_s=half/5,
                               kmh=round(v, 2), heading_over_ideal=round(g/peak, 4),
                               circle_over_ideal=round(arc/peak, 4), radial_scatter_m=round(scatter, 4))


def write(rows, f):
    if rows:
        writer = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("telemetry", type=Path)
    parser.add_argument("ideal", type=Path, help="tyre_ideal --speeds output")
    parser.add_argument("--checks", type=Path, help="cross-check bends above the model in both windows")
    args = parser.parse_args()
    with args.ideal.open(newline="") as f:
        rows = list(csv.DictReader(f))
    table = {tag: np.array(sorted((float(r["kmh"]), float(r["ideal_g"])) for r in rows
                                  if int(r["material"]) == tag)) for tag in (37, 39)}
    results, above = [], []
    for half in (5, 8):
        samples = [s for ss in (9, 10) for s in stage(args.telemetry, ss, half, table)]
        above.append({key for group, key, _, counts in samples if group == "wet" and counts["pass_both_above_count"]})
        results.extend(summary(samples, half / 5))
    if not results:
        raise ValueError("no matched bends")
    write(results, sys.stdout)
    if args.checks:
        with args.checks.open("w", newline="") as f:
            write(list(check_bends(args.telemetry, table, set.intersection(*above))), f)


if __name__ == "__main__":
    main()
