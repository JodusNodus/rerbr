"""rally_replay.py: real rally drives beside our car on the same path, at the same speed and in the same gears.

  cargo build --release -p rerbr-car-physics --example rally_replay
  OMP_NUM_THREADS=1 python3 -B harness/rally_replay.py run OUT NAME=DIR:SURFACE[:flip] ... --car PACK [--every N] [--option KEY=VALUE]
  python3 -B harness/rally_replay.py read OUT/NAME.npz ...

DIR: a rally's merged WRC telemetry (`rally_wot.py fetch`): 10 Hz positions, accelerometer, pedals, engine and drivetrain speed, no steering and
no yaw rate. SURFACE: tarmac, gravel or snow. `flip` for the six rallies of 2022 whose accelerometer is reversed (said in the library beside them).
PACK: an installed car's folder or its car.json. RALLY_REPLAY names another build of the example. `--option` goes to the example (`grip=0.9`, `c_alpha=0.7`, `bank=0` here: a level road).

What is compared:
- The nose's angle into the turn. The car's acceleration is known on the body's axes (accelerometer) and on the path's (positions, and the
  altitude's slope); the angle between the two is the sideslip. Ours is steered along the same path by a driver of the example's and its drive
  written down as the archive writes one (its moments, steps, noise and delay), so both are read by the same instrument.
- The drivetrain's speed against the car's on straights, by the pedals: the tyres' slip. The same moments hold the same g in both cars.

How it is read, and why so. A moment's angle is off by 5 deg and more, mostly by the slope (altitude in whole metres). So nothing is chosen by an
acceleration along the car: picking moments of hard braking by a noisy reading picks its errors too, and turned Spain 2021's gap on the brakes from
0 into +1.3 deg (by the path's g, moment by moment) or -4 (by the accelerometer's). The pedals choose, and a drive's angle is that between sums. Each
driver's accelerometer has its own zeros (up to 0.07 g along, the same from rally to rally): read on his straights, over the rally's drives.

What it can judge: the angle the car needs at a side g, so the tyres' stiffness, to about 1 deg for a rally; slip under braking, which no crew
chooses. What it cannot: the grip crews leave unused, the front axle and the steering, jumps, the handbrake. On gravel crews
stand further in than they must, so there the angle is an upper bound. The real cars' mass, balance and differentials are not known;
one car of ours stands for all.
"""
import argparse
import csv
import functools
import glob
import math
import multiprocessing
import os
import subprocess
import tempfile
from concurrent.futures import ProcessPoolExecutor

import numpy as np

G, H = 9.80665, 0.05  # m/s2; s, the clock all channels are brought onto
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRAM = os.environ.get("RALLY_REPLAY", os.path.join(ROOT, "target/release/examples/rally_replay"))
OUT = ("stopped", "left", "error", "v", "beta", "yaw", "long", "lat", "rim", "steer", "slip_front", "slip_rear", "thr", "brk", "engine", "gear",
       "side_front", "side_rear", "load_front", "load_rear", "drive_front", "drive_rear", "rim_front", "rim_rear", "help_left", "help_ahead",
       "heading", "x", "y")  # the example's row
# Tyre, the game's material, and the example's driver: how far ahead it looks (s), its gains, its most slip angle in front (rad).
DRIVER = dict(kr=.6, ki=3, ke=2)
SURFACE = {"tarmac": ("rally-tarmac-dry", 37, DRIVER | dict(ahead=.25, kc=4, most=.2)),
           "gravel": ("rally-gravel-soft", 49, DRIVER | dict(ahead=.4, kc=5, most=.35)),
           "snow": ("rally-snow", 101, DRIVER | dict(ahead=.4, kc=5, most=.35))}
LATE, NOISE = .19, (.006, .05)  # s the positions run behind; their noise (m) and the accelerometer's (g), read on standing cars
LEAN, PITCH = .974, 1.03  # our car's accelerometer leans and dips with the body: the path's side g over its own, its own along over the path's
PHASES = ("off the brakes", "braking lightly", "braking hard", "on the throttle")
KEEP = ("v", "across", "along", "lat", "long", "beta", "brk", "thr", "wheels")


def gauss(x, sigma):
    n = int(4 * sigma / H)
    k = np.exp(-0.5 * (np.arange(-n, n + 1) * H / sigma) ** 2)
    return np.convolve(np.pad(x, n, mode="edge"), k / k.sum(), "valid")


def shift(x, lag):
    t = np.arange(len(x)) * H
    return np.interp(t - lag, t, x)


def load(path, flip):
    """A drive on the common clock: + left, + forward, SI, g."""
    rows = []
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            try:
                rows.append([float(r["utx"]) / 1000] + [float(r[k] or 0) for k in ("speed", "accx", "accy", "brk", "throttle", "rpm", "gear")]
                            + [float(r["altitude"] or "nan"), float(r["lon"]), float(r["lat"])])
            except (ValueError, KeyError):
                continue
    a = np.array(sorted(r for r in rows if r[0] > 1e9))
    if len(a) < 500:
        return None
    a = a[np.diff(a[:, 0], prepend=0) > .01]
    raw = a[:, 0] - a[0, 0]
    t = np.arange(0, raw[-1], H)
    on = lambda x: np.interp(t, raw, x)
    calm = lambda x: np.r_[x[0], np.median(np.c_[x[:-2], x[1:-1], x[2:]], axis=1), x[-1]]
    next_, sign = np.clip(np.searchsorted(raw, t), 1, len(raw) - 1), -.01 if flip else .01
    metre = math.radians(6371000)
    return dict(t=t, raw=raw, gap=raw[next_] - raw[next_ - 1], v=on(a[:, 1]) / 3.6, lat=on(calm(a[:, 2])) * sign, long=-on(calm(a[:, 3])) * sign,
                brk=on(a[:, 4]), thr=on(a[:, 5]), rpm=on(a[:, 6]), gear=a[np.searchsorted(raw, t, "right") - 1, 7], alt=on(a[:, 8]),
                x=on((a[:, 9] - a[0, 9]) * metre * math.cos(math.radians(a[0, 10]))), y=on((a[:, 10] - a[0, 10]) * metre))


def motion(d, sigma):
    """From the positions: speed, course, g along and across the path."""
    vx, vy = np.gradient(gauss(d["x"], sigma), H), np.gradient(gauss(d["y"], sigma), H)
    v, course = np.hypot(vx, vy), np.unwrap(np.arctan2(vy, vx))
    return dict(v=v, course=course, along=np.gradient(v, H) / G, across=v * np.gradient(course, H) / G)


def grade(d):
    """The slope along the path, from an altitude in whole metres: 1 s of smoothing."""
    if np.isnan(d["alt"]).all():
        return np.zeros(len(d["t"]))
    z, run = (gauss(x, 1.0) for x in (np.nan_to_num(d["alt"], nan=np.nanmedian(d["alt"])), np.cumsum(motion(d, .15)["v"]) * H))
    return np.clip(np.gradient(z) / np.maximum(np.gradient(run), .2), -.25, .25)


def turned(path, body, sigma):
    c = path * np.conj(body)
    return np.angle(gauss(c.real, sigma) + 1j * gauss(c.imag, sigma))


def delay(d, slope, least=1200):
    """How far the positions run behind the accelerometer, s: where the two agree best once the turn between them is taken out."""
    m = motion(d, .15)
    go = (m["v"] > 12) & (gauss((d["gap"] > .25).astype(float), .3) < .2)
    if go.sum() < least:
        return None
    path, body, lags, score = m["along"] + slope + 1j * m["across"], gauss(d["long"], .15) + 1j * gauss(d["lat"], .15), np.arange(-.1, .5, .02), []
    for lag in lags:
        b = shift(body.real, lag) + 1j * shift(body.imag, lag)
        c = path * np.conj(b)
        score.append(np.abs(gauss(c.real, .4) + 1j * gauss(c.imag, .4))[go].sum() / math.sqrt((np.abs(path[go]) ** 2).sum() * (np.abs(b[go]) ** 2).sum()))
    k = int(np.argmax(score))
    if k in (0, len(lags) - 1) or score[k] < .5:
        return None
    a, b, c = score[k - 1:k + 2]
    return lags[k] + .01 * (a - c) / (a - 2 * b + c)


def sensor(job):
    """The driver, and his accelerometer's gain and zero along and zero across on this drive's straights, braking against driving by the pedals."""
    path, flip, *_ = job
    d = load(path, flip)
    lag = d and delay(d, grade(d))
    if lag is None:
        return None
    m, a = motion(d, .25), motion(d, .25)["along"] + grade(d)
    gain, ahead, side = 1, 0, 0
    for _ in range(2):
        lag = delay(d | dict(long=(d["long"] - ahead) / gain, lat=d["lat"] - side), grade(d)) or lag
        long, lat = (gauss(shift(d[k], lag), .25) for k in ("long", "lat"))
        k = (np.abs(m["across"]) < .12) & (np.abs(lat - side) < .15) & (m["v"] > 12) & (gauss((d["gap"] > .45).astype(float), .3) < .02)
        brake, drive = (k & (gauss(shift(d[c], lag), .1) > x) for c, x in (("brk", 20), ("thr", 60)))
        if min(brake.sum(), drive.sum()) < 60:
            return None
        gain = float(np.clip((long[drive].mean() - long[brake].mean()) / (a[drive].mean() - a[brake].mean()), .7, 1.25))
        ahead = float((long[drive].mean() + long[brake].mean() - gain * (a[drive].mean() + a[brake].mean())) / 2)
        side = float(np.median(lat[k] - 1.05 * m["across"][k]))
    return os.path.basename(path)[:-4].split("_", 3)[3], (gain, ahead, side)


def channels(d, lag):
    m, slope = motion(d, .25), grade(d)
    lat, long = (gauss(shift(d[k], lag), .25) for k in ("lat", "long"))
    along = m["along"] + slope
    return dict(v=m["v"], across=m["across"], along=along, lat=lat, long=long, beta=turned(along + 1j * m["across"], long + 1j * lat, .3),
                brk=gauss(shift(d["brk"], lag), .1), thr=gauss(shift(d["thr"], lag), .1), wheels=gauss(shift(d["v"], lag), .2) / np.maximum(m["v"], 1))


def ours(d, lag, car, surface, options):
    """Our car on the drive `d`. The road's side slope is what the path's side g leaves over the accelerometer's."""
    tyre, tag, driver = SURFACE[surface]
    options = driver | options
    tyre, tag, bank = options.pop("tyre", tyre), options.pop("tag", tag), float(options.pop("bank", 1))
    m, w, slope = motion(d, .2), motion(d, .25), grade(d)
    long, lat = (gauss(shift(d[k], lag), .25) for k in ("long", "lat"))
    beta = turned(w["along"] + slope + 1j * w["across"], long + 1j * lat, .3)
    down = np.clip(gauss(w["across"] - (np.cos(beta) * lat + np.sin(beta) * long) * LEAN, .5), -.15, .15) * bank
    at = np.clip(np.arange(len(lat)) - round(lag / H), 0, None)
    rows = np.c_[d["t"], np.where(gauss((d["gap"] > .45).astype(float), .2) > .05, -1, 1) * m["v"], m["course"], np.clip(shift(d["thr"], lag) / 100, 0, 1),
                 np.clip(shift(d["brk"], lag) / 100, 0, 1), d["gear"][at], shift(d["rpm"], lag) * math.pi / 30, slope, down]
    with tempfile.TemporaryDirectory() as f:
        rows.astype("<f4").tofile(f + "/in")
        subprocess.run([PROGRAM, car, surface, tyre, str(tag), f + "/in", f + "/out", *(f"{k}={x}" for k, x in options.items())], check=True)
        a = np.fromfile(f + "/out", "<f4").astype(float).reshape(-1, len(OUT))
    a[:-1, 1:-3] = (a[:-1, 1:-3] + a[1:, 1:-3]) / 2  # a row is the mean over the step before it, its place the step's end
    return dict(zip(OUT, a.T))


def logged(d, o):
    """Our car's drive as the archive would hold it. Where it was set down anew it goes on from the real car's place."""
    on, x, y = o["stopped"] != 1, d["x"].copy(), d["y"].copy()
    new = np.flatnonzero(on & (~np.r_[False, on[:-1]] | np.r_[False, np.isin(o["stopped"][:-1], (2, 3, 4))]))
    for a, b in zip(new, np.r_[new[1:], len(x)]):
        k = np.arange(a, b)[on[a:b]]
        x[k], y[k] = o["x"][k] - o["x"][a] + d["x"][a], o["y"][k] - o["y"][a] + d["y"][a]
    rng, raw = np.random.default_rng(1), d["raw"]
    back = lambda z, late=0, noise=0, digits=9: np.interp(d["t"], raw, np.round(np.interp(raw - late, d["t"], z) + rng.normal(0, noise, len(raw)), digits))
    helped = (np.abs(o["help_ahead"]) > .05) | (np.abs(o["help_left"]) > .02) | ~on
    return d | dict(gap=np.where(gauss(helped.astype(float), .2) > .05, 1.0, d["gap"]), x=back(x, LATE, NOISE[0]), y=back(y, LATE, NOISE[0]), alt=back(d["alt"], LATE),
                    lat=back(o["lat"], 0, NOISE[1], 2), long=back(o["long"], 0, NOISE[1], 2) / PITCH, v=back(o["rim"]), brk=back(100 * o["brk"]), thr=back(100 * o["thr"]))


def pair(job, zeros=None):
    path, flip, surface, car, options = job
    d = load(path, flip)
    cal = d and zeros.get(os.path.basename(path)[:-4].split("_", 3)[3])
    if cal is None:
        return None
    d |= dict(long=(d["long"] - cal[1]) / cal[0], lat=d["lat"] - cal[2])
    lag = delay(d, grade(d))
    if lag is None:
        return None
    o = ours(d, lag, car, surface, dict(options))
    s = logged(d, o)
    calm = lambda x, w=.25: gauss(x.astype(float), w) < .02
    drives = (motion(d, .2)["v"] > 8) & calm(d["gap"] > .45) & calm(o["stopped"] != 0, .4)
    good = (drives & calm(np.abs(o["help_left"]) > .02) & calm(np.abs(o["help_ahead"]) > .1) & (np.abs(o["left"]) < 1.5)
            & (np.abs(o["v"] - motion(d, .15)["v"]) < 2))
    real, mine = channels(d, lag), channels(s, LATE)
    both = [real[k] for k in KEEP] + [shift(mine[k], -LATE) for k in KEEP]  # our log's positions run late by LATE against the real car's clock
    return os.path.basename(path)[21:-4], delay(s, grade(s), 500) or np.nan, np.array(both + [gauss(o["beta"], .25), good, drives]).T[::2].astype(np.float32)


def run(args):
    os.makedirs(args.out, exist_ok=True)
    os.environ.setdefault("RBR_ENGINE_CACHE", args.out)
    options = tuple(x.split("=", 1) for x in args.option)
    for spec in args.rally:
        name, rest = spec.split("=", 1)
        folder, surface, *flip = rest.split(":")
        jobs = [(p, bool(flip), surface, args.car, options) for p in sorted(glob.glob(os.path.join(folder, "df_telemetrymergeddata_*.csv")))]
        with ProcessPoolExecutor(args.jobs, mp_context=multiprocessing.get_context("fork")) as pool:
            drivers = {}
            for driver, cal in filter(None, pool.map(sensor, jobs, chunksize=2)):
                drivers.setdefault(driver, []).append(cal)
            zeros = {k: np.median(v, 0) for k, v in drivers.items() if len(v) > 2}
            rows = list(filter(None, pool.map(functools.partial(pair, zeros=zeros), jobs[::args.every], chunksize=2)))
        if not rows:
            print(f"{name}: no drive with a known sensor and delay of {len(jobs)}")
            continue
        np.savez(os.path.join(args.out, name + ".npz"), surface=surface, names=[r[0] for r in rows], drive=np.repeat(np.arange(len(rows)), [len(r[2]) for r in rows]),
                 a=np.concatenate([r[2] for r in rows]))
        back = np.array([r[1] for r in rows])
        print(f"{name}: {len(rows)} drives of {len(jobs)}; our own log's delay read back {np.nanmean(back):.3f} s (put in: {LATE})")


def spread(d):
    d = d[np.isfinite(d)]
    return f"{np.median(d):+6.1f} (sd {d.std():.1f}, se {d.std() / len(d) ** .5:.1f}, {(d > 0).sum():2d} of {len(d):2d} above)" if len(d) > 4 else "   -"


def table(path):
    """A drive's figures, nan where it has too little: the nose's angle per phase (real, ours, ours' true), the drivetrain's slip per pedal (real, ours,
    and the path's g there). A drive's own rolling is the slip's zero, so an axle's and the tyres' own size drop out."""
    z = np.load(path)
    a, n, drive, surface = z["a"].T.astype(float), len(KEEP), z["drive"], str(z["surface"])
    r, o, true, good, drives = dict(zip(KEEP, a)), dict(zip(KEEP, a[n:])), a[2 * n], a[2 * n + 1] > .5, a[2 * n + 2] > .5
    v, side, s, b, t = r["v"] * 3.6, np.abs(r["across"]), np.sign(r["across"]), r["brk"], r["thr"]
    lo, hi = (.6, 1.5) if surface == "tarmac" else (.45, 1.1)
    turn = good & (side >= lo) & (side < hi) & (v >= 70) & (v < 150)
    phases = [(b < 3) & (t < 60), (b >= 10) & (b < 35) & (t < 15), (b >= 35) & (t < 15), (b < 3) & (t > 60)]
    line = good & (side < .25) & (v > 43)
    roll = line & (b < 2) & (t > 15) & (np.abs(r["along"] + r["long"]) < .2) & (v > 72)
    pedals = [line & (b > 15) & (b < 40) & (t < 10), line & (b >= 40) & (b < 70) & (t < 10), line & (b >= 70) & (t < 10), line & (b < 2) & (t > 90) & (v < 100)]

    def nose(c, m):
        q = (c["along"] + 1j * s * c["across"])[m] * np.conj((c["long"] + 1j * s * c["lat"])[m])
        return math.degrees(np.angle(q.sum()))

    angle, slip = np.full((3, len(z["names"]), 4), np.nan), np.full((3, len(z["names"]), 4), np.nan)
    for i in range(len(z["names"])):
        mine = drive == i
        for j, p in enumerate(phases):
            m = turn & p & mine
            if m.sum() >= 20:
                angle[:, i, j] = nose(r, m), nose(o, m), math.degrees(np.average((s * true)[m], weights=side[m] ** 2))
        for j, p in enumerate(pedals):
            m, zero = p & mine, roll & mine
            if min(m.sum(), zero.sum()) >= 20:
                slip[:, i, j] = [100 * (np.median(c["wheels"][m]) / np.median(c["wheels"][zero]) - 1) for c in (r, o)] + [np.mean(r["along"][m])]
    return surface, angle, slip, good.sum() / drives.sum()


def read(args):
    for path in args.pairs:
        surface, angle, slip, share = table(path)
        print(f"{os.path.basename(path)[:-4]} ({surface}, {angle.shape[1]} drives, our car follows unaided {share:.2f} of the time): real, ours, real less ours")
        for j, name in enumerate(PHASES):
            print(f"  nose into the turn, {name:16s} {np.nanmedian(angle[0, :, j]):6.1f} {np.nanmedian(angle[1, :, j]):6.1f} deg {spread(angle[0, :, j] - angle[1, :, j])}")
        for j, name in enumerate(("brake pedal 15-40 %", "brake pedal 40-70 %", "brake pedal 70 % up", "full throttle <100 km/h")):
            print(f"  wheels over the car, {name:23s} at {np.nanmedian(slip[2, :, j]):+.2f} g {np.nanmedian(slip[0, :, j]):6.1f} {np.nanmedian(slip[1, :, j]):6.1f} %   {spread(slip[0, :, j] - slip[1, :, j])}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("out")
    r.add_argument("rally", nargs="+")
    r.add_argument("--car", required=True)
    r.add_argument("--every", type=int, default=3)
    r.add_argument("--jobs", type=int, default=8)
    r.add_argument("--option", action="append", default=[])
    sub.add_parser("read").add_argument("pairs", nargs="+")
    args = ap.parse_args()
    {"run": run, "read": read}[args.cmd](args)


if __name__ == "__main__":
    np.seterr(invalid="ignore", divide="ignore")
    main()
