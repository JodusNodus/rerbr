#!/usr/bin/env python3
"""Measure an engine's sound against its rpm: `measure.py WAV OUT.json [--rpm LO HI] [--fires N] [--part FROM TO]... [--blower R]
[--trace CSV]`.

The rpm is tracked from the firing order (`--fires` a turn: 2 for a four-cylinder four-stroke) in the seconds given by `--part`, or
all. The sound is then read by the crank's angle, 32 turns at a time, so a line stays a line while the revs move. Per 1000 rpm, on
load (rpm rising) and off (falling), the medians in dB against the whole from 50 Hz to 9 kHz: the lines at the half orders 0.5 to 16,
the noise between them per octave, and three zones, low, middle and high. `--blower`: a Roots blower's turns per crank turn; its lines
come too. A recording and our own loops played by the game are read alike; ours has its rpm in `trace.py`'s CSV, which only spares the
search for it. Measuring only: nothing of the recording is kept.
"""
import argparse, json
import numpy as np
from scipy.io import wavfile
from scipy.ndimage import median_filter
from scipy.signal import resample_poly

N, HOP = 8192, 2048
ORDERS = np.arange(0.5, 16.01, 0.5)
OCTAVES = 62.5 * 2.0 ** np.arange(8)  # their middles, 62.5 Hz to 8 kHz
ZONES = ((50, 300), (300, 1200), (1200, 5000))
TURNS, POINTS = 32, 512  # a reading's length, and its points a turn


def tones(x, rate):
    """The spectra `track` reads, up to 3 kHz, every 46 ms."""
    top, w = int(3000 / rate * N), np.hanning(N)
    return np.stack([np.abs(np.fft.rfft(x[i : i + N] * w)[:top]) ** 2 for i in range(0, len(x) - N, HOP)])


def smoothest(score, span, price):
    """The path of best score through the rows that moves at most `span` columns a row, at `price` a column."""
    cost, back = score[0].copy(), np.zeros(score.shape, dtype=int)
    for t in range(1, len(score)):
        pad = np.pad(cost, span, constant_values=-1e9)
        options = np.stack([pad[span + d : span + d + len(cost)] - price * abs(d) for d in range(-span, span + 1)])
        best = options.argmax(0)
        back[t] = np.clip(np.arange(len(cost)) + best - span, 0, len(cost) - 1)
        cost = options.max(0) + score[t]
    path = [int(cost.argmax())]
    for t in range(len(score) - 1, 0, -1):
        path.append(back[t][path[-1]])
    return np.array(path[::-1])


def track(p, rate, lo, hi, fires, known=None):
    """The rpm per spectrum: a comb over the firing order's harmonics and what must be missing between them, then the same finer
    (all there is to do where the rpm is roughly `known`)."""
    lp = np.log10(p + 1e-12)
    lp -= median_filter(lp, size=(1, 61))
    rows = np.arange(len(p))

    def at(k):
        i = np.minimum(k.astype(int), p.shape[1] - 2)
        return np.where(k < p.shape[1] - 2, lp[rows, i] * (1 - k + i) + lp[rows, i + 1] * (k - i), 0)

    rpms = np.exp(np.linspace(np.log(lo), np.log(hi), 160))
    score = np.zeros((len(p), len(rpms)))
    for j, r in enumerate(rpms if known is None else ()):
        base = np.full(len(p), r / 60 * fires / (rate / N))
        for order, weight in ((1, 2.0), (2, 1.0), (3, 0.8), (4, 0.5), (5, 0.3)):
            score[:, j] += weight * np.maximum(at(base * order), -0.5)
        # Half the true speed scores the same harmonics.
        for order, weight in ((0.75, 0.4), (1.25, 0.6), (1.5, 0.3), (1.75, 0.3), (2.5, 0.3), (3.5, 0.3)):
            score[:, j] -= weight * np.clip(at(base * order), -0.3, 0.6)
    coarse = rpms[smoothest(score, 5, 0.05)] if known is None else known
    near = np.linspace(-0.03, 0.03, 61)
    fine = np.stack([sum(at(coarse * (1 + c) / 60 * fires * k / (rate / N)) for k in range(1, 7)) for c in near], 1)
    return coarse * (1 + near[smoothest(fine, 8, 0.02)])


def readings(x, rate, at, rpm):
    """The sound by the crank's angle, reading by reading: the rpm, its rise a second and the power by order."""
    x, rate = resample_poly(x, 2, 1), rate * 2
    t = np.arange(len(x)) / rate
    angle = np.concatenate([[0], np.cumsum(np.interp(t, at, rpm)[:-1] / 60 / rate)])
    grid = np.arange(0, angle[-1], 1 / POINTS)
    when = np.interp(grid, angle, t)
    y = np.interp(when, t, x)
    n, w = TURNS * POINTS, np.hanning(TURNS * POINTS)
    for s in range(0, len(y) - n, n // 4):
        a, b = when[s], when[s + n - 1]
        lo, hi = np.interp([a, b], at, rpm)
        yield (lo + hi) / 2, (hi - lo) / (b - a), np.abs(np.fft.rfft(y[s : s + n] * w)) ** 2


def look(power, order, rpm, blower=None):
    """What a spectrum (`power` at each `order`) holds: its whole, and in dB against that the half orders' lines, the noise between
    them per octave, the zones, and the blower's lines."""
    f = order * rpm / 60
    whole = power[(f > 50) & (f < 9000)].sum()
    db = lambda v: 10 * np.log10(v / whole + 1e-9)
    # A line's foot is two steps of a reading wide.
    near = lambda o: power[np.abs(order - o) < 2.5 / TURNS].sum()
    between = np.abs((order + 0.25) % 0.5 - 0.25) > 3.5 / TURNS
    # A noise's median is 1.6 dB under its mean, which a whine would lift.
    noise = []
    for c in OCTAVES:
        z = (f >= c / 2 ** 0.5) & (f < c * 2 ** 0.5)
        noise.append(db(np.median(power[z & between]) * 1.44 * z.sum()) if (z & between).sum() > 5 else np.nan)
    zones = [db(power[(f >= a) & (f < b)].sum()) for a, b in ZONES]
    whine = [db(near(2 * blower * k)) for k in range(1, 9)] if blower else []
    return whole, np.array([db(near(o)) for o in ORDERS]), np.array(noise), np.array(zones), np.array(whine)


def locked(power, fires):
    """How far the firing order's first harmonics stand over what surrounds them, dB: whether the rpm was read right. A path at 4/5
    or 2/3 of the speed has lines between the half orders, one at half of it only every other harmonic."""
    def stands(order):
        i = round(order * TURNS)
        around = np.r_[i - 14 : i - 4, i + 5 : i + 15]
        return 10 * np.log10(power[i - 1 : i + 2].max() / (np.median(power[around]) + 1e-20) + 1e-9)

    wrong = max(np.mean([stands(k + d) for k in (1, 2, 3) for d in odd]) for odd in ((0.2, 0.6, 0.4, 0.8), (1 / 3, 2 / 3)))
    firing = [stands(k * fires) for k in range(1, 6)]
    if (firing[1] + firing[3]) / 2 - (firing[0] + firing[2] + firing[4]) / 3 > 8:
        return -np.inf
    return np.mean(sorted(firing)[1:]) - 2 * max(wrong - 4, 0)


def measure(x, rate, rpm=(2500, 9000), fires=2.0, parts=None, blower=None, known=None):
    """`x`'s medians per load and 1000 rpm, `{"on-6000": {...}}`, with how many readings each rests on. `known`: times and rpm."""
    found = []
    for lo, hi in parts or [(0, len(x) / rate)]:
        y = x[int(lo * rate) : int(hi * rate)]
        p = tones(y, rate)
        at = (np.arange(len(p)) * HOP + N / 2) / rate
        speed = track(p, rate, *rpm, fires, None if known is None else np.interp(at + lo, *known))
        for r, rise, power in readings(y, rate, at, speed):
            if (150 < rise < 4000 or -5000 < rise < -400) and locked(power, fires) > 9:
                found.append((r, rise > 0, look(power, np.arange(len(power)) / TURNS, r, blower)))
    out = {}
    for on in (True, False):
        for band in range(2000, 10001, 1000):
            here = [l for r, load, l in found if load == on and abs(r - band) < 500]
            if len(here) >= 8:
                mid = lambda i: np.nanmedian([l[i] for l in here], 0).round(1).tolist()
                out[f"{'on' if on else 'off'}-{band}"] = {
                    "readings": len(here), "level": round(float(10 * np.log10(np.median([l[0] for l in here]))), 1),
                    "orders": mid(1), "noise": mid(2), "zones": mid(3), "whine": mid(4)}
    return out


def read(path):
    rate, x = wavfile.read(path)
    x = x.astype(np.float64) / 32768
    return rate, x.mean(1) if x.ndim > 1 else x


def main():
    a = argparse.ArgumentParser()
    a.add_argument("wav"), a.add_argument("out")
    a.add_argument("--rpm", nargs=2, type=float, default=(2500, 9000))
    a.add_argument("--fires", type=float, default=2.0)
    a.add_argument("--part", nargs=2, type=float, action="append")
    a.add_argument("--blower", type=float), a.add_argument("--trace")
    a = a.parse_args()
    rate, x = read(a.wav)
    known = np.loadtxt(a.trace, delimiter=",", skiprows=1).T[:2] if a.trace else None
    out = measure(x, rate, a.rpm, a.fires, a.part, a.blower, known)
    with open(a.out, "w") as f:
        json.dump(out, f)
    print(a.wav)
    for k, v in out.items():
        t = dict(zip(ORDERS, v["orders"]))
        fires = [o for o in ORDERS if (o / a.fires) % 1 == 0]
        print(f"  {k:9}{v['readings']:5}  zones {v['zones']}  firing", *(t[o] for o in fires[:5]),
              " strongest other:", max((x, float(o)) for o, x in t.items() if o not in fires), " noise", *v["noise"], " whine", *v["whine"][:4])


if __name__ == "__main__":
    main()
