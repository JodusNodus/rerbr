"""rally_wot.py: real rally cars' telemetry against the game's traces: full throttle on straights, standing starts,
lifts, sideslip, wheel slip, the pedal map.

  python3 -I -B harness/rally_wot.py fetch YEAR EVENT OUT_DIR
  python3 -I -B harness/rally_wot.py table DIR [TRACE...] [--cars NAME=MODEL,...]
  python3 -I -B harness/rally_wot.py fit DIR|TRACE... [--cars NAME=MODEL,...] [--mass KG] [--crr C] [--rho R]
  python3 -I -B harness/rally_wot.py launch DIR|TRACE...
  python3 -I -B harness/rally_wot.py lift DIR|TRACE...
  python3 -I -B harness/rally_wot.py sideslip DIR|REPLAY_TRACE...
  python3 -I -B harness/rally_wot.py slip DIR|TRACE... --cda M2 [--mass KG] [--rho R]
  python3 -I -B harness/rally_wot.py pedal DIR... [--model CAR.csv]

`pedal --model`: compare with one part_load --csv car at the observed rpm and throttle. Restrict the
comparison to the interval between a drive's first and last sustained pulls to reduce road-section contamination.
The reference bins and the full-file table stay the same.

`fetch` asks the WRC's archive (webappsdata.wrc.com, the source of RallyDataJunkie's files) for the YEAR season's
event whose name contains EVENT and writes every stage's merged telemetry to OUT_DIR as
`df_telemetrymergeddata_<stage>_<driver>.csv` (`rally_gg.py`'s format; the data has no stated licence and stays
outside the repository). Seasons 2017 to 2021 carry it with a gear, a throttle, the rpm and the altitude; 2016's has
no altitude.

Samples, both sources: the middle of a window (telemetry 1.5 s, traces 0.5 s) spent in one gear from 3rd up, above
MIN_KMH, at full throttle (98 % up) with no brake, the window's median lateral under LAT g and, with GPS, the course
turning under COURSE deg/s. The acceleration is the speed's change over the window, on the level: plus g times the
grade from the altitude over 3 s (whole metres). The telemetry's speed is the drivetrain's (rpm over speed holds to 1 %
per gear), so a wheel flaring over a crest reads as acceleration: medians, and Huber weights in the fit.

`table`: the median acceleration, g, per gear and 10 km/h bin (10 samples up), the real cars per model (`--cars`, the
drivers' cars: not in the data) and together, then each trace (`rbr-standalone --trace-speed` of a flat-out run on a
flat pad).

`fit`: least squares of `k m a = p (Pw(rpm) / v - rho CdA v^2 / 2) - Crr m g` for the wheel power Pw at each 500 rpm
from 6000 to 8500 and the drag area CdA: the same rpm comes at different speeds in different gears, which is what
separates the two. Both are at sea level: `p` is the air's pressure at the sample's height over sea level's (standard
atmosphere), which a choked restrictor's air, and with it the power, follows. `k` is the rotating parts' share (K: the
wheels' 3.2 % and 0.10 kg m^2 of engine through each gear, assumed); the mass (crew and fuel in), Crr and rho at sea level
are given. The 5-95 % range is a bootstrap over the files. A trace of the game checks the method: it reads the file's
`Cd * A / 1.204` within about 10 % and the power within 3 %.

`launch`: the standing start of each stage or trace, from the last standstill before the car first passes 60 km/h:
the time to MARKS m of path (the telemetry's from its GPS positions, whose first seconds come 0.3 to 1 s apart; a
trace's from the car's speed) and the drivetrain's speed there (the telemetry's `speed`; a trace's mean of the wheels'
`wfl`..`wrr`), the medians over a directory's drives. Stage starts turn after 100 m or so. The telemetry's positions
run about 0.2 s behind its accelerometer (`sideslip`) and by an unknown part of that behind its speed, from which the
start is taken: its times may read up to 0.25 s long.

`lift`: the throttle lifted in gear on a straight: 1 s windows above 60 km/h with the throttle under 3 %, no brake,
one gear and the median lateral under 0.2 g; the median level deceleration, g, per gear and 20 km/h bin (8 windows up
for telemetry), with the rpm. For the game, a pad run that lifts in gear (`--brake-from M/S --brake-pedal 0.001`
without `--brake-declutch`: the pedal rounds to no brake, the autopilot shifts down as the revs fall).

`sideslip`: the car's sideslip in corners, from the accelerometer's direction against the path's. Over 2 s windows
(every 0.5 s, 13 samples up) the GPS positions give the path's lateral acceleration (the speed times the course's
turn between the window's halves) and the acceleration along it (plus g times the grade over 3 s); the means of the
two accelerometer channels give the same vector on the body's axes, and the angle between the two is the sideslip
(+ = nose into the corner), whatever the channels' gain. The accelerometer's window is taken ahead of the positions'
by the drive's lag: the shift that best lines up the size of the two vectors (free of sideslip), about 0.2 s in this
telemetry; unshifted, a corner's braking-to-power sequence reads as 3 to 8 deg of sideslip. Per speed band, over the
windows with CORNER g or more on both lateral figures: their count, the path's g and the sideslip's quartiles; then,
over the windows with TURNING g on both, the p90 of the whole g (the path's vector and the accelerometer's, which the
estimate's noise pulls opposite ways) by sideslip from each of SLIPS deg up, at 60-100 and 100-160 km/h. A
`--replay-trace` of a drive in the game (`replay_gg.py`) goes the same way, from its positions and the specific force
on the body's axes (no lag), with the true sideslip (the heading against the velocity) beside it: the check of the
method. Not known: where the sensor sits; a metre ahead of or behind the centre of gravity moves the figure by 3 deg
at 50 km/h and 1 g, 0.7 at 100 km/h.

`slip`: the wheels' slip against the force they carry, on straights. Over 1 s windows (every 0.2 s, the path's lateral
under LAT g, 43 km/h up) the path gives the car's speed and, from the speeds at the two ends (0.4 s of path each), its
acceleration; the force over the weight is that acceleration plus the grade plus the drag at `--cda` (a real car's from
`fit`, the game's from its file), and the slip is the drivetrain's speed over the car's (the telemetry's `speed`, read
ahead of the positions by the drive's lag as the accelerometer is; a trace's mean of the wheels) against that ratio at
no force: the intercept of a trimmed line through the braking windows under 0.5 g, whose slope is printed as the slip
per g. Braking windows have the throttle shut, driving ones no brake. The table is the median slip, %, per force bin
(FORCES g) and speed band (BANDS km/h; 25 windows up, 3 for traces). A slip that holds across the speed bands at one
force says the speed channel's timing is the accelerometer's: an error of 0.1 s would add 3 % per g at 100 km/h and half
that at 200. The last line is the braking force with the wheels 22 % or more under the car's speed: on a surface that
holds its force to lock (gravel) the tyres are saturated there, as far as the brake balance loads both axles. The traces
given (pad runs: flat out, then `--brake-from` with `--brake-pedal` or `--brake-slip` at several levels) make one table.
Driving bins under 100 km/h are not the tyre's curve: with thrust to spare, a window shows a small force there when the
grip was missing. Not known: which shafts the telemetry's speed reads; braking loads the front wheels more, in the game
as well.

What the World Rally Cars of 2017-21 give. Flat out in Spain in 2021: 0.50, 0.38, 0.30, 0.21 and 0.14 g at 90-100, 110-120,
130-140, 150-160 and 170-180 km/h, and 1.39, 2.22, 3.26 and 4.90 s to 10, 25, 50 and 100 m (94 starts). Lifted there: 0.145
and 0.101 g in 6th at 100-120 and 80-100 km/h, 0.085 and 0.089 in 5th and 4th at 60-80; 0.085-0.115 on gravel. An upshift
costs 0.05-0.11 s of drive. At the wheels 230-247 kW from 6500 to 7500 rpm in sea level's air, at 1390 kg, on eight tarmac
rallies: Spain 2018, 2019 and 2021, Corsica and Germany 2019, Croatia, Ypres and Monza 2021. Each one's mean is 231-241 kW,
239 in the middle. They were driven at 240-540 m (Monza 180, Ypres 50), where a restrictor has 0.94-0.97 of that air.
"""
import argparse
import base64
import bisect
import csv
import glob
import gzip
import json
import math
import os
import random
import re
import statistics
import sys
import time
import urllib.request

import numpy as np

API = "https://webappsdata.wrc.com/srv/wrc/json/api/wrcsrv/"
PULL = "https://webappsdata.wrc.com/srv/fs/pull"
G = 9.80665
MIN_KMH = 90.0
LAT = 0.15
COURSE = 1.5
NODES = list(range(6000, 8501, 500))
K = {3: 1.083, 4: 1.068, 5: 1.058, 6: 1.051}
MARKS = (10, 25, 50, 100)
CORNER = 0.6
TURNING = 0.3
SLIPS = (-5, 5, 10, 15, 20, 30, 40)
BANDS = (40, 60, 80, 100, 130, 160, 200)
FORCES = (-1.5, -1.3, -1.1, -0.9, -0.7, -0.5, -0.3, -0.1, 0.1, 0.3, 0.5, 0.7, 0.9)


def get(url):
    time.sleep(0.5)
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "curl/8"}), timeout=120) as r:
        return r.read()


def by_id(node, depth):
    return json.loads(get(f"{API}byId?id=%22{node}%22&maxdepth={depth}"))


def meta(node):
    return {m["n"]: m["v"] for m in node.get("_meta", [])}


def fetch(args):
    query = "queryMeta?t=%22Season%22&p=%7B%22n%22%3A%22category%22%2C%22v%22%3A%22WRC%22%7D&maxdepth=1"
    season = next(s for s in json.loads(get(API + query)) if s.get("name") == args.year)
    events = [e for e in by_id(season["_id"], 2)["_dchildren"] if args.event.lower() in e.get("name", "").lower()]
    if len(events) != 1:
        raise SystemExit(f"{args.event}: {[e.get('name') for e in events] or 'no event'} in {args.year}")
    os.makedirs(args.out, exist_ok=True)
    for stage in by_id(events[0]["_id"], 2)["_dchildren"]:
        if stage.get("type") != "Session":
            continue
        for entry in by_id(stage["_id"], 50).get("_dchildren", []):
            merged = meta(entry).get("telemetry_merged")
            driver = "".join(c for c in entry.get("name", "") if c.isalnum())
            path = os.path.join(args.out, f"df_telemetrymergeddata_{stage['name'].upper()}_{driver}.csv")
            if not merged or os.path.exists(path):
                continue
            rows = json.loads(gzip.decompress(base64.b64decode(get(PULL + merged))))["_entries"]
            with open(path, "w", newline="") as handle:
                writer = csv.DictWriter(handle, sorted({k for r in rows for k in r}))
                writer.writeheader()
                writer.writerows(rows)
            print(stage["name"], driver, len(rows), flush=True)


def load_telemetry(path):
    rows = []
    with open(path, newline="") as handle:
        for r in csv.DictReader(handle):
            try:
                rows.append(dict(t=int(r["utx"]) / 1000.0, v=float(r["speed"]), gear=int(float(r["gear"])),
                                 thr=float(r["throttle"]), brk=float(r["brk"]), rpm=float(r["rpm"]),
                                 lat=float(r["accx"]) / 100.0, long=-float(r["accy"]) / 100.0,
                                 alt=float(r["altitude"]),
                                 pos=(float(r["lon"]), float(r["lat"]))))
            except ValueError:
                continue
    return sorted((r for r in rows if r["t"] > 1e9), key=lambda r: r["t"])


def load_trace(path):
    rows, last = [], -1.0
    with open(path) as handle:
        col = {name: i for i, name in enumerate(handle.readline().split()[1:])}
        for line in handle:
            f = line.split()
            t = float(f[col["time"]])
            if t - last >= 0.0999:
                last = t
                rows.append(dict(t=t, v=float(f[col["speed"]]) * 3.6, gear=int(f[col["gear"]]) - 1,
                                 thr=float(f[col["thr"]]) * 100.0, brk=float(f[col["brk"]]),
                                 rpm=float(f[col["engine"]]) * 30.0 / math.pi, lat=float(f[col["glat"]]),
                                 wheels=sum(float(f[col[w]]) for w in ("wfl", "wfr", "wrl", "wrr")) * 0.9))
    return rows


def load_replay(path):
    """10 Hz rows of a `--replay-trace` once the time card runs: the position (m), the specific force on the body's
    forward (-Y) and left (+X) axes (g) and the true sideslip (rad, + = nose left of the velocity)."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import replay_gg
    a, c = replay_gg.columns(path)
    a = a[np.diff(np.floor(a[:, c["time"]] * 10), prepend=-1) > 0]
    t, v, q = a[:, c["time"]], a[:, [c["vx"], c["vy"], c["vz"]]], a[:, [c["qx"], c["qy"], c["qz"], c["qw"]]]
    forward, left = replay_gg.rotate(q, [0, -1, 0]), replay_gg.rotate(q, [1, 0, 0])
    force = (np.gradient(v, t, axis=0) + [0, 0, replay_gg.GRAVITY]) / replay_gg.GRAVITY
    slip = np.arctan2(forward[:, 1], forward[:, 0]) - np.arctan2(v[:, 1], v[:, 0])
    return [dict(t=t[i], xy=(a[i, c["x"]], a[i, c["y"]]), alt=a[i, c["z"]], long=force[i] @ forward[i],
                 lat=force[i] @ left[i], true=(slip[i] + math.pi) % (2 * math.pi) - math.pi)
            for i in range(len(t)) if a[i, c["started"]]]


def course(p, q):
    return math.atan2((q[0] - p[0]) * math.cos(math.radians(p[1])), q[1] - p[1])


def samples(rows, half):
    """(speed m/s, gear, level acceleration m/s^2, rpm, air pressure over sea level's) per sample."""
    t = [r["t"] for r in rows]
    out = []

    def window(r, h):
        return rows[bisect.bisect_left(t, r["t"] - h - 0.01):bisect.bisect_right(t, r["t"] + h + 0.01)]

    for r in rows:
        win = window(r, half)
        span = win[-1]["t"] - win[0]["t"]
        if (not 2 * half - 0.21 <= span <= 2 * half + 0.21 or r["gear"] not in K or r["v"] < MIN_KMH
                or any(w["thr"] < 98 or w["brk"] > 0 or w["gear"] != r["gear"] for w in win)
                or abs(statistics.median(w["lat"] for w in win)) > LAT):
            continue
        acc = (win[-1]["v"] - win[0]["v"]) / 3.6 / span
        if "pos" in r:
            mid = win[len(win) // 2]
            turn = math.degrees(course(mid["pos"], win[-1]["pos"]) - course(win[0]["pos"], mid["pos"]))
            long = window(r, 1.5)
            run = sum((a["v"] + b["v"]) / 7.2 * (b["t"] - a["t"]) for a, b in zip(long, long[1:]))
            if abs((turn + 180) % 360 - 180) / (span / 2) > COURSE or long[-1]["t"] - long[0]["t"] < 2.7 or run < 20:
                continue
            acc += G * (long[-1]["alt"] - long[0]["alt"]) / run
        out.append((r["v"] / 3.6, r["gear"], acc, r["rpm"], (1 - 2.25577e-5 * r.get("alt", 0.0)) ** 5.25588))
    return out


def sources(args):
    """{model: {file: samples}} of a telemetry directory (and "all"), or {trace name: {"run": samples}}."""
    if not os.path.isdir(args.paths[0]):
        return {os.path.basename(p): {"run": samples(load_trace(p), 0.25)} for p in args.paths}
    cars = dict(kv.split("=") for kv in args.cars.split(",")) if args.cars else {}
    per = {}
    for path in sorted(glob.glob(os.path.join(args.paths[0], "df_telemetrymergeddata_*.csv"))):
        name = re.search(r"data_(.*)\.csv", path).group(1)
        s = samples(load_telemetry(path), 0.75)
        per.setdefault("all", {})[name] = s
        if name.split("_", 1)[1] in cars:
            per.setdefault(cars[name.split("_", 1)[1]], {})[name] = s
    return per


def table(args):
    real = sources(argparse.Namespace(paths=args.paths[:1], cars=args.cars))
    game = sources(argparse.Namespace(paths=args.paths[1:], cars=None)) if args.paths[1:] else {}
    cells = {name: {} for name in list(real) + list(game)}
    for name, files in list(real.items()) + list(game.items()):
        for v, gear, acc, *_ in (s for f in files.values() for s in f):
            cells[name].setdefault((gear, int(v * 3.6 // 10) * 10), []).append(acc / G)
    need = {name: 10 if name in real else 1 for name in cells}
    print("gear km/h   " + "  ".join(f"{name[:22]:>22}" for name in cells))
    for key in sorted({k for name in real for k, v in cells[name].items() if len(v) >= 10}):
        row = [f"{statistics.median(c[key]):.3f} ({len(c[key])})" if len(c.get(key, [])) >= need[n] else "-"
               for n, c in cells.items()]
        print(f"{key[0]}    {key[1]:3d}-{key[1] + 10:3d} " + "  ".join(f"{x:>22}" for x in row))


def solve(s, args):
    a = np.zeros((len(s), len(NODES) + 1))
    y = np.zeros(len(s))
    for i, (v, gear, acc, rpm, air) in enumerate(s):
        k = min(int((rpm - NODES[0]) // 500), len(NODES) - 2)
        f = (rpm - NODES[k]) / 500.0
        a[i, k], a[i, k + 1], a[i, -1] = air * (1 - f) / v, air * f / v, -0.5 * air * args.rho * v * v
        y[i] = K[gear] * args.mass * acc + args.crr * args.mass * G
    w = np.ones(len(s))
    for _ in range(5):
        x = np.linalg.lstsq(a * w[:, None], y * w, rcond=None)[0]
        res = np.abs(y - a @ x)
        w = np.sqrt(np.minimum(1.0, (1.345 * 1.4826 * np.median(res) + 1e-9) / np.maximum(res, 1e-9)))
    return x, float(np.median(res)) / args.mass / G


def fit(args):
    random.seed(1)
    for name, files in sources(args).items():
        files = {f: [q for q in s if NODES[0] <= q[3] <= NODES[-1]] for f, s in files.items()}
        s = [q for f in files.values() for q in f]
        if len(s) < 100:
            print(f"{name}: {len(s)} samples, too few")
            continue
        x, res = solve(s, args)
        boots = [solve([q for f in random.choices(list(files), k=len(files)) for q in files[f]], args)[0]
                 for _ in range(200 if len(files) > 1 else 0)]
        lo, hi = np.percentile(boots, (5, 95), axis=0) if boots else (x, x)

        def cell(i, scale, digits):
            spread = f" ({lo[i] / scale:.{digits}f}-{hi[i] / scale:.{digits}f})" if boots else ""
            return f"{x[i] / scale:.{digits}f}{spread}"

        gears = {g: sum(q[1] == g for q in s) for g in K}
        print(f"{name}: {len(files)} files, {len(s)} samples (per gear {gears}), median residual {res:.3f} g")
        print(f"  CdA {cell(-1, 1, 2)} m2; wheel power, kW: "
              + "  ".join(f"{n}: {cell(i, 1e3, 0)}" for i, n in enumerate(NODES)))


def launch_marks(rows):
    """[(time s, drivetrain speed km/h)] at each of MARKS, or None without a whole standing start."""
    fast = next((i for i, r in enumerate(rows) if r["v"] > 60), 0)
    start = max((i for i in range(fast) if rows[i]["v"] < 0.5), default=None)
    if start is None:
        return None
    out, path = [], 0.0
    for a, b in zip(rows[start:], rows[start + 1:]):
        if "pos" in a:
            east = (b["pos"][0] - a["pos"][0]) * math.cos(math.radians(a["pos"][1]))
            step = math.hypot(east, b["pos"][1] - a["pos"][1]) * 111320.0
        else:
            step = (a["v"] + b["v"]) / 7.2 * (b["t"] - a["t"])
        while len(out) < len(MARKS) and path + step >= MARKS[len(out)]:
            f = (MARKS[len(out)] - path) / step
            wheel = [r.get("wheels", r["v"]) for r in (a, b)]
            out.append((a["t"] + f * (b["t"] - a["t"]) - rows[start]["t"], wheel[0] + f * (wheel[1] - wheel[0])))
        path += step
        if b["t"] - a["t"] > 1.2 or len(out) == len(MARKS):
            break
    return out if len(out) == len(MARKS) else None


def launch(args):
    print("time s / drivetrain km/h at " + ", ".join(f"{m} m" for m in MARKS))
    if os.path.isdir(args.paths[0]):
        files = sorted(glob.glob(os.path.join(args.paths[0], "df_telemetrymergeddata_*.csv")))
        runs = [m for m in (launch_marks(load_telemetry(p)) for p in files) if m]
        marks = [tuple(statistics.median(r[i][j] for r in runs) for j in (0, 1)) for i in range(len(MARKS))]
        print(f"{len(runs)} starts, medians: " + "  ".join(f"{t:.2f} / {v:.0f}" for t, v in marks))
    else:
        for path in args.paths:
            marks = launch_marks(load_trace(path)) or []
            print(os.path.basename(path) + ": " + "  ".join(f"{t:.2f} / {v:.0f}" for t, v in marks))


def lift(args):
    real = os.path.isdir(args.paths[0])
    paths = sorted(glob.glob(os.path.join(args.paths[0], "df_telemetrymergeddata_*.csv"))) if real else args.paths
    for name, group in (("all", paths),) if real else ((os.path.basename(p), [p]) for p in paths):
        cells = {}
        for path in group:
            rows = (load_telemetry if real else load_trace)(path)
            t = [r["t"] for r in rows]
            for i in range(0, len(rows), 3):
                win = rows[i:bisect.bisect_right(t, t[i] + 1.0)]
                span = win[-1]["t"] - win[0]["t"]
                if (span < 0.85 or len(win) < 8 or win[-1]["v"] < 60
                        or abs(statistics.median(w["lat"] for w in win)) > 0.2
                        or any(w["thr"] > 3 or w["brk"] > 0 or w["gear"] != win[0]["gear"] for w in win)):
                    continue
                run = sum((a["v"] + b["v"]) / 7.2 * (b["t"] - a["t"]) for a, b in zip(win, win[1:]))
                rise = win[-1]["alt"] - win[0]["alt"] if real else 0.0
                key = (win[0]["gear"], int(statistics.fmean(w["v"] for w in win) // 20) * 20)
                cells.setdefault(key, []).append(((win[0]["v"] - win[-1]["v"]) / 3.6 / span / G - rise / run,
                                                  statistics.fmean(w["rpm"] for w in win)))
        print(f"{name}: " + "; ".join(
            f"gear {gear} {kmh}-{kmh + 20} km/h {statistics.median(c[0] for c in v):.3f} g at "
            f"{statistics.median(c[1] for c in v):.0f} rpm ({len(v)})"
            for (gear, kmh), v in sorted(cells.items(), reverse=True) if len(v) >= (8 if real else 1)))


def metres(rows):
    if "xy" in rows[0]:
        return [r["xy"] for r in rows]
    k, c = math.radians(6371000.0), math.cos(math.radians(rows[0]["pos"][1]))
    return [(r["pos"][0] * k * c, r["pos"][1] * k) for r in rows]


def gps_lag(rows):
    """How far the positions run behind the car's own channels, s: the shift that best lines up the size of the
    horizontal acceleration from the positions with the accelerometer's (the size is free of sideslip), on a 10 Hz
    grid from 30 s after the start; None for a short drive or a correlation under 0.4. Zero for a replay trace."""
    if "xy" in rows[0]:
        return 0.0
    t = np.array([r["t"] for r in rows])
    grid = np.arange(t[0] + 30, t[-1] - 5, 0.1)
    if len(grid) < 600:
        return None

    def smooth(values):
        return np.convolve(np.interp(grid, t, values), np.ones(3) / 3, mode="same")

    x, y = (smooth(axis) for axis in zip(*metres(rows)))
    vx, vy = np.gradient(x, 0.1), np.gradient(y, 0.1)
    path = np.hypot(np.gradient(vx, 0.1), np.gradient(vy, 0.1))
    path = np.convolve(path, np.ones(3) / 3, mode="same")[10:-10]
    body = np.hypot(smooth([r["long"] for r in rows]), smooth([r["lat"] for r in rows]))
    moving = (np.hypot(vx, vy) > 8)[10:-10]
    if moving.sum() < 100:
        return None
    c = [np.corrcoef(path[moving], body[10 - k:len(body) - 10 - k][moving])[0, 1] for k in range(-10, 11)]
    k = int(np.argmax(c))
    if c[k] < 0.4 or k in (0, 20):
        return None
    return (k - 10 + 0.5 * (c[k - 1] - c[k + 1]) / (c[k - 1] - 2 * c[k] + c[k + 1])) * 0.1


def sideslip_windows(rows, lag):
    """(speed km/h, the path's lateral g, sideslip deg, true sideslip deg or None, the path's whole g, the
    accelerometer's, its lateral g, the path's g along it) per window with TURNING g or more on both laterals; the
    accelerometer's window `lag` s ahead of the positions'."""
    t, xy = [r["t"] for r in rows], metres(rows)
    out = []
    for i in range(0, len(rows), 5):
        a, b = bisect.bisect_left(t, t[i] - 1.01), bisect.bisect_right(t, t[i] + 1.01) - 1
        ga, gb = bisect.bisect_left(t, t[i] - 1.51), bisect.bisect_right(t, t[i] + 1.51) - 1
        if (b - a < 12 or abs(t[b] - t[a] - 2) > 0.45 or t[gb] - t[ga] < 2.7
                or max(t[j + 1] - t[j] for j in range(a, b)) > 0.45):
            continue
        d1, d2 = (xy[i][0] - xy[a][0], xy[i][1] - xy[a][1]), (xy[b][0] - xy[i][0], xy[b][1] - xy[i][1])
        v1, v2 = math.hypot(*d1) / (t[i] - t[a]), math.hypot(*d2) / (t[b] - t[i])
        run = sum(math.dist(xy[j], xy[j + 1]) for j in range(ga, gb))
        if min(v1, v2) < 5 or run < 15:
            continue
        turn = math.atan2(d1[0] * d2[1] - d1[1] * d2[0], d1[0] * d2[0] + d1[1] * d2[1])
        normal = (v1 + v2) / 2 * turn / ((t[b] - t[a]) / 2) / G
        along = (v2 - v1) / ((t[b] - t[a]) / 2) / G + (rows[gb]["alt"] - rows[ga]["alt"]) / run
        win = rows[bisect.bisect_left(t, t[a] - lag - 0.001):bisect.bisect_right(t, t[b] - lag + 0.001)]
        if len(win) < 13:
            continue
        long, lat = statistics.fmean(w["long"] for w in win), statistics.fmean(w["lat"] for w in win)
        if min(abs(normal), abs(lat)) < TURNING or normal * lat < 0:
            continue
        true = math.copysign(1, turn) * statistics.fmean(w["true"] for w in win) if "true" in win[0] else None
        slip = math.atan2(long, abs(lat)) - math.atan2(along, abs(normal))
        out.append(((v1 + v2) * 1.8, abs(normal), math.degrees(slip), true and math.degrees(true),
                    math.hypot(normal, along), math.hypot(lat, long), abs(lat), along))
    return out


def pct(windows, column):
    return f"{sorted(w[column] for w in windows)[int(0.9 * len(windows))]:.2f}"


def sideslip(args):
    real = os.path.isdir(args.paths[0])
    paths = sorted(glob.glob(os.path.join(args.paths[0], "df_telemetrymergeddata_*.csv"))) if real else args.paths
    for name, group in ((args.paths[0], paths),) if real else ((os.path.basename(p), [p]) for p in paths):
        drives = [(rows, gps_lag(rows)) for rows in map(load_telemetry if real else load_replay, group)]
        lags = [lag for _, lag in drives if lag is not None]
        win = [w for rows, lag in drives if lag is not None for w in sideslip_windows(rows, lag)]
        print(f"{name}: {len(lags)} drives, positions {statistics.median(lags):.2f} s behind (median); "
              "km/h, windows, path g, sideslip p25 / p50 / p75 deg" + ("" if real else ", the true one's"))
        for lo, hi in zip(BANDS, BANDS[1:]):
            band = [w for w in win if lo <= w[0] < hi and min(w[1], w[6]) >= CORNER]
            if len(band) < 15:
                continue
            quartiles = ["  " + " / ".join(f"{q:+.1f}" for q in statistics.quantiles([w[k] for w in band], n=4))
                         for k in ((2,) if real else (2, 3))]
            print(f"  {lo:3d}-{hi:3d} {len(band):5d}  {statistics.median(w[1] for w in band):.2f}" + "".join(quartiles))
        print(f"  whole g p90, the path's / the accelerometer's (windows), by sideslip from {SLIPS} deg")
        for lo, hi in ((60, 100), (100, 160)):
            cells = [[w for w in win if lo <= w[0] < hi and a <= w[2] < b] for a, b in zip(SLIPS, SLIPS[1:] + (90,))]
            print(f"  {lo:3d}-{hi:3d}  " + "  ".join(
                f"{pct(c, 4)} / {pct(c, 5)} ({len(c)})" if len(c) >= 30 else "-" for c in cells))


def slip_windows(rows, lag, drag):
    """(km/h, the wheels' force over the weight, the drivetrain's speed over the car's) per window; the car's
    channels `lag` s ahead of the positions; `drag` the drag over the weight per (m/s)^2."""
    t, xy = [r["t"] for r in rows], metres(rows)
    path = [0.0]
    for p, q in zip(xy, xy[1:]):
        path.append(path[-1] + math.dist(p, q))
    out = []
    for i in range(0, len(rows), 2):
        a, b = bisect.bisect_left(t, t[i] - 0.51), bisect.bisect_right(t, t[i] + 0.51) - 1
        ga, gb = bisect.bisect_left(t, t[i] - 1.51), bisect.bisect_right(t, t[i] + 1.51) - 1
        if (not 2 <= a < i < b < len(rows) - 2 or b - a < 6 or abs(t[b] - t[a] - 1) > 0.25 or t[gb] - t[ga] < 2.7
                or max(t[j + 1] - t[j] for j in range(a - 2, b + 2)) > 0.35):
            continue
        v1, v2 = ((path[j + 2] - path[j - 2]) / (t[j + 2] - t[j - 2]) for j in (a, b))
        v = (path[b] - path[a]) / (t[b] - t[a])
        d1, d2 = (xy[i][0] - xy[a][0], xy[i][1] - xy[a][1]), (xy[b][0] - xy[i][0], xy[b][1] - xy[i][1])
        turn = math.atan2(d1[0] * d2[1] - d1[1] * d2[0], d1[0] * d2[0] + d1[1] * d2[1])
        if min(v1, v2) < 12 or abs(v * turn / ((t[b] - t[a]) / 2) / G) > LAT:
            continue
        force = ((v2 - v1) / (t[b] - t[a]) / G + (rows[gb]["alt"] - rows[ga]["alt"]) / (path[gb] - path[ga])
                 + drag * v * v)
        win = rows[bisect.bisect_left(t, t[a] - lag - 0.001):bisect.bisect_right(t, t[b] - lag + 0.001)]
        if len(win) < 7 or statistics.fmean(w["thr" if force < 0 else "brk"] for w in win) > (3 if force < 0 else 0.5):
            continue
        out.append((v * 3.6, force, statistics.fmean(w.get("wheels", w["v"]) for w in win) / 3.6 / v))
    return out


def slip(args):
    real = os.path.isdir(args.paths[0])
    paths = sorted(glob.glob(os.path.join(args.paths[0], "df_telemetrymergeddata_*.csv"))) if real else args.paths
    drives = [(load_telemetry if real else load_trace)(path) for path in paths]
    for rows in () if real else drives:
        run = 0.0
        for r, q in zip(rows, rows[:1] + rows):
            run += (r["v"] + q["v"]) / 7.2 * (r["t"] - q["t"])
            r.update(xy=(run, 0.0), alt=0.0)
    lags = [gps_lag(rows) for rows in drives]
    usual = statistics.median(lag for lag in lags if lag is not None)
    drag = args.rho * args.cda / 2 / args.mass / G
    win = [x for rows, lag in zip(drives, lags) for x in slip_windows(rows, usual if lag is None else lag, drag)]
    w = np.array(win)
    near = w[(w[:, 1] > -0.5) & (w[:, 1] < -0.02)]
    for _ in range(4):
        k, r0 = np.polyfit(near[:, 1], near[:, 2], 1)
        off = near[:, 2] - r0 - k * near[:, 1]
        near = near[np.abs(off) < 2.5 * off.std()]
    print(f"{args.paths[0]} ({len(paths)} files): {len(w)} windows, positions {usual:.2f} s behind; the drivetrain's"
          f" speed {r0:.3f} of the car's at no force, {k / r0 * 100:.1f} % per g braking under 0.5 g; median slip %"
          f" (windows) per force bin, g, and band from {BANDS} km/h")
    for lo, hi in zip(FORCES, FORCES[1:]):
        cells = [w[(w[:, 1] >= lo) & (w[:, 1] < hi) & (w[:, 0] >= a) & (w[:, 0] < b), 2]
                 for a, b in zip(BANDS, BANDS[1:])]
        print(f"  {lo:+.1f}..{hi:+.1f}  " + "  ".join(
            f"{(np.median(c) / r0 - 1) * 100:+5.1f} ({len(c):4d})" if len(c) >= (25 if real else 3) else f"{'-':>12}"
            for c in cells))
    deep = w[(w[:, 1] < 0) & (w[:, 2] < 0.78 * r0)]
    print("  braking with the wheels 22 % or more under the car, the force's median, g (windows), per band: "
          + "  ".join(
              f"{-np.median(c):.2f} ({len(c)})" if len(c) >= (25 if real else 3) else "-"
              for c in (deep[(deep[:, 0] >= a) & (deep[:, 0] < b), 1] for a, b in zip(BANDS, BANDS[1:]))))


def pedal_map(path, *, by_plate=False):
    """Interpolate the torque share between overrun and full power, each at the observed rpm."""
    grid = {}
    with open(path, newline="") as handle:
        for row in csv.DictReader(handle):
            rpm, pedal = float(row["rpm"]), float(row["pedal_pct"])
            if by_plate:
                pedal = 100 * float(row["plate"])
            if pedal in grid.setdefault(rpm, {}):
                raise ValueError(f"{path}: supply one car with distinct pedal and plate positions")
            grid[rpm][pedal] = float(row["held_nm"])
    speeds = sorted(grid)
    if not speeds:
        raise ValueError(f"{path}: empty torque map")
    ratios = {}
    for rpm, torques in grid.items():
        if 0 not in torques or 100 not in torques or torques[100] <= torques[0]:
            raise ValueError(f"{path}: missing or reversed endpoints at {rpm} rpm")
        span = torques[100] - torques[0]
        pedals = sorted(torques)
        ratios[rpm] = (pedals, [(torques[p] - torques[0]) / span for p in pedals])

    def prediction(rpm, pedal):
        i = bisect.bisect_left(speeds, rpm)
        if i == len(speeds) or rpm < speeds[0]:
            return None
        bounds = speeds[i:i+1] if speeds[i] == rpm else speeds[i-1:i+1]
        return np.interp(rpm, bounds, [np.interp(pedal, *ratios[n]) for n in bounds])

    return prediction


def compare_pedal(path, points):
    """Match each observation before averaging. A file is one driver on one stage."""
    prediction = pedal_map(path)
    # At steady load above the idle band, the electronic boost aim also follows the plate target.
    # Looking up by plate approximates a 1:1 table while keeping the same boost control.
    direct = pedal_map(path, by_plate=True)
    print("Between sustained pulls, 5500–7499 rpm. Sample means, 90% bootstrap over drives, endpoints fixed.")
    for lo, hi in [(5, 25), (25, 45), (45, 65), (65, 75), (75, 95), (25, 75)]:
        drives = {}
        for file, rpm, pct, observed in points:
            if not (5500 <= rpm < 7500 and lo <= pct < hi):
                continue
            model = prediction(rpm, pct)
            if model is not None:
                drives.setdefault(file, []).append((observed, model, pct / 100, direct(rpm, pct)))
        if not drives:
            print(f"  [{lo:2},{hi:2})% no matched samples")
            continue
        sums = np.array([np.sum(v, axis=0) for v in drives.values()])
        counts = np.array([len(v) for v in drives.values()])
        real, model, linear, one_to_one = sums.sum(axis=0) / counts.sum()
        obs, pred, raw, plate = np.concatenate(list(drives.values())).T
        mae = np.mean(abs(obs - pred))
        linear_mae = np.mean(abs(obs - raw))
        rng = np.random.default_rng(1)
        draws = rng.integers(len(counts), size=(2000, len(counts)))

        def interval(totals):
            values = totals[draws].sum(axis=1) / counts[draws].sum(axis=1)
            low, high = np.percentile(values, (5, 95))
            return f"({low:+.3f} to {high:+.3f})"

        bias = interval(sums[:, 0] - sums[:, 1])
        def paired(other):
            delta = abs(obs - pred) - abs(obs - other)
            return interval(np.add.reduceat(delta, np.r_[0, counts.cumsum()[:-1]]))

        print(f"  [{lo:2},{hi:2})% {len(drives):3} drives {counts.sum():4} samples: "
              f"observed {real:.3f}, model {model:.3f}, linear {linear:.3f}, 1:1 plate {one_to_one:.3f}, "
              f"observed minus model {real-model:+.3f} {bias}, "
              f"MAE model {mae:.3f}, linear {linear_mae:.3f}, 1:1 plate {np.mean(abs(obs-plate)):.3f}, "
              f"MAE model minus linear {mae-linear_mae:+.3f} {paired(raw)}, "
              f"minus 1:1 plate {mae-np.mean(abs(obs-plate)):+.3f} {paired(plate)}")


def pedal_crossings(rows, t, first, last):
    """Does the log resolve a hold near the simulated anti-lag exit? Count crossings, not drivers."""
    total = brief = long = 0
    for i in range(max(first, 1), last):
        prev, r = rows[i-1:i+1]
        if not (2 <= r["gear"] <= 5 and r["v"] >= 50 and 4500 <= r["rpm"] < 7500 and not r["brk"]):
            continue
        if not (prev["thr"] < 10 <= r["thr"] and t[i] - t[i-1] <= 0.21 and prev["gear"] == r["gear"]):
            continue
        if not any(w["thr"] >= 30 for w in rows[bisect.bisect_left(t, t[i] - 3):i]):
            continue
        total += 1
        if r["thr"] > 11:
            continue
        j = i + 1
        while (j <= last and rows[j]["gear"] == r["gear"] and not rows[j]["brk"]
               and 9 <= rows[j]["thr"] <= 11 and t[j] - t[j-1] <= 0.21):
            j += 1
        duration = t[j-1] - t[i]
        brief += duration >= 0.195
        long += duration >= 0.995
    return total, brief, long


def pedal(args):
    shut, wide, part = {}, {}, []
    stages = {}
    low_rpm = low_in_stage = low_after = 0
    crossings = np.zeros(3, dtype=int)
    files = [p for d in args.paths for p in sorted(glob.glob(os.path.join(d, "df_telemetrymergeddata_*.csv")))]
    for n, path in enumerate(files):
        rows = load_telemetry(path)
        t = [r["t"] for r in rows]
        pulls, low = [], []
        for i, r in enumerate(rows):
            if not 2 <= r["gear"] <= 5 or r["v"] < 30 or abs(r["lat"]) > 1:
                continue
            win = rows[bisect.bisect_left(t, r["t"] - 0.62):i + 1]
            thr = [w["thr"] for w in win]
            if (r["t"] - win[0]["t"] < 0.45 or max(b["t"] - a["t"] for a, b in zip(win, win[1:])) > 0.35
                    or max(thr) - min(thr) > 6 or any(w["gear"] != r["gear"] or w["brk"] > 0 for w in win)):
                continue
            if r["thr"] >= 97 and r["v"] > 80 and 1800 < r["rpm"] < 8700:
                pulls.append(i)
            if abs(r["lat"]) > 0.5:
                continue
            if 2000 <= r["rpm"] < 4000 and 5 <= r["thr"] < 95:
                low.append(i)
            if r["gear"] < 3 or r["v"] < 70 or r["rpm"] < 4000:
                continue
            if r["thr"] < 3:
                shut.setdefault(r["gear"], []).append(r["long"])
            elif r["thr"] >= 97:
                wide.setdefault((r["gear"], r["rpm"] // 250), []).append(r["long"])
            elif 5 <= r["thr"] < 95:
                part.append((n, i, r["thr"], r["gear"], r["rpm"], r["long"]))
        low_rpm += len(low)
        if pulls:
            stages[n] = (pulls[0], pulls[-1])
            if args.model:
                crossings += pedal_crossings(rows, t, *stages[n])
            low_after += sum(i > pulls[-1] for i in low)
            low_in_stage += sum(pulls[0] <= i <= pulls[-1] for i in low)
    shut = {k: statistics.fmean(v) for k, v in shut.items() if len(v) >= 40}
    wide = {k: statistics.fmean(v) for k, v in wide.items() if len(v) >= 40}
    runs, last = {}, {}
    matched = []
    for n, i, pct, gear, rpm, g in part:
        band = int(pct + 5) // 10 * 10
        if gear not in shut or (gear, rpm // 250) not in wide:
            continue
        if wide[gear, rpm // 250] <= shut[gear]:
            continue
        if band not in last or last[band][0] != n or i - last[band][1] > 3:
            runs.setdefault(band, []).append([])
        last[band] = (n, i)
        share = (g - shut[gear]) / (wide[gear, rpm // 250] - shut[gear])
        runs[band][-1].append(share)
        if n in stages and stages[n][0] <= i <= stages[n][1]:
            matched.append((n, rpm, pct, share))
    print(f"{len(files)} drives; throttle shut, g: " + ", ".join(f"gear {k} {v:+.3f}" for k, v in sorted(shut.items())))
    print("throttle %: share of the range from shut to open, +- its standard error (runs, samples)")
    for band, r in sorted(runs.items()):
        if len(r) >= 8:
            means = [statistics.fmean(x) for x in r]
            print(f"  {band:2d}: {sum(map(sum, r)) / sum(map(len, r)):.2f} +- "
                  f"{statistics.stdev(means) / len(means) ** 0.5:.2f} ({len(r)}, {sum(map(len, r))})")

    if args.model:
        print(f"2000–3999 rpm, gears 2–5, >=30 km/h, 5–94%: {low_in_stage}/{low_rpm} samples between pulls, {low_after} after")
        total, brief, long = crossings
        print(f"4500–7499 rpm, {total} rises across 10%, held at 9–11% for 0.2 s: {brief}, for 1 s: {long}")
        compare_pedal(args.model, matched)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    f = sub.add_parser("fetch")
    f.add_argument("year")
    f.add_argument("event")
    f.add_argument("out")
    for name in ("launch", "lift", "sideslip", "table", "slip", "pedal", "fit"):
        p = sub.add_parser(name)
        p.add_argument("paths", nargs="+")
        p.add_argument("--cars")
        p.add_argument("--mass", type=float, default=1390.0)
        p.add_argument("--rho", type=float, default=1.204 if name == "fit" else 1.17)
    p.add_argument("--crr", type=float, default=0.015)
    sub.choices["pedal"].add_argument("--model")
    sub.choices["slip"].add_argument("--cda", type=float, required=True)
    args = parser.parse_args()
    {"fetch": fetch, "launch": launch, "lift": lift, "sideslip": sideslip, "table": table, "slip": slip,
     "pedal": pedal, "fit": fit}[args.command](args)


if __name__ == "__main__":
    main()
