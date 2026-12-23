#!/usr/bin/env python3
"""Measure an engine's sound against its rpm: `measure.py WAV OUT.json [--rpm LO HI] [--fires N] [--trace CSV]`.

The rpm is tracked from the firing order (`--fires` a turn: 2 for a four-cylinder four-stroke) unless a trace
(`t,rpm,throttle`) gives it. Per 500 rpm band, on (rpm rising, or throttle over half) and off: the third-octave spectrum and the levels of the
half orders 0.5 to 12, in dB against the whole. Measuring only: nothing of the recording is kept.
"""
import argparse, json
import numpy as np
from scipy.io import wavfile
from scipy.ndimage import median_filter

N, HOP = 8192, 2048
BANDS = 1000 * 2.0 ** (np.arange(-15, 10) / 3)  # 31 Hz to 8 kHz


def frames(x):
    n = (len(x) - N) // HOP
    w = np.hanning(N)
    idx = np.arange(N)[None, :] + HOP * np.arange(n)[:, None]
    return np.abs(np.fft.rfft(x[idx] * w, axis=1)) ** 2


def track(p, rate, lo, hi, fires=2.0):
    """The rpm per frame: a comb over the firing order's harmonics and the half orders, then a smooth path."""
    f = np.fft.rfftfreq(N, 1 / rate)
    lp = np.log10(p + 1e-12)
    lp -= median_filter(lp, size=(1, 61))
    rpms = np.exp(np.linspace(np.log(lo), np.log(hi), 160))
    score = np.zeros((len(p), len(rpms)))
    for j, r in enumerate(rpms):
        base = r / 60
        for order, weight in ((1, 2.0), (2, 1.0), (3, 0.8), (4, 0.5), (5, 0.3)):
            k = base * fires * order / (rate / N)
            if k < len(f) - 2:
                i = int(k)
                score[:, j] += weight * np.maximum(lp[:, i] * (1 - k + i) + lp[:, i + 1] * (k - i), -0.5)
        # Half the true speed scores the same harmonics: what lies between them must be missing.
        for order, weight in ((0.75, 0.4), (1.25, 0.6), (1.5, 0.3), (1.75, 0.3), (2.5, 0.3), (3.5, 0.3)):
            k = base * fires * order / (rate / N)
            if k < len(f) - 2:
                score[:, j] -= weight * np.clip(lp[:, int(round(k))], -0.3, 0.6)
    # Viterbi: up to 4 steps of 0.9 % a frame (46 ms).
    cost = score[0].copy()
    back = np.zeros(score.shape, dtype=int)
    span = 5
    for t in range(1, len(score)):
        pad = np.pad(cost, span, constant_values=-1e9)
        options = np.stack([pad[span + d : span + d + len(cost)] - 0.05 * abs(d) for d in range(-span, span + 1)])
        best = options.argmax(0)
        back[t] = np.clip(np.arange(len(cost)) + best - span, 0, len(cost) - 1)
        cost = options.max(0) + score[t]
    path = [int(cost.argmax())]
    for t in range(len(score) - 1, 0, -1):
        path.append(back[t][path[-1]])
    path = np.array(path[::-1])
    return rpms[path], score[np.arange(len(path)), path]


def main():
    a = argparse.ArgumentParser()
    a.add_argument("wav"), a.add_argument("out")
    a.add_argument("--rpm", nargs=2, type=float, default=(2500, 8500))
    a.add_argument("--fires", type=float, default=2.0)
    a.add_argument("--trace"), a.add_argument("--part", nargs=2, type=float, help="the seconds to read")
    a = a.parse_args()
    rate, x = wavfile.read(a.wav)
    x = x.astype(np.float64) / 32768
    if x.ndim > 1:
        x = x.mean(1)
    if a.part:
        x = x[int(a.part[0] * rate) : int(a.part[1] * rate)]
    p = frames(x)
    f = np.fft.rfftfreq(N, 1 / rate)
    at = (np.arange(len(p)) * HOP + N / 2) / rate
    if a.trace:
        t = np.loadtxt(a.trace, delimiter=",", skiprows=1)
        rpm = np.interp(at, t[:, 0], t[:, 1])
        on = np.interp(at, t[:, 0], t[:, 2]) > 0.5
        good = np.abs(np.gradient(rpm)) < 400
    else:
        rpm, score = track(p, rate, *a.rpm, a.fires)
        rate_of = np.gradient(np.convolve(rpm, np.ones(5) / 5, "same"))
        on, off = rate_of > 8, rate_of < -25
        good = (score > np.percentile(score, 40)) & (on | off)
    edges = BANDS * 2 ** (-1 / 6)
    third = np.stack([p[:, (f >= e) & (f < e * 2 ** (1 / 3))].sum(1) for e in edges], 1)
    orders = np.arange(0.5, 12.01, 0.5)
    lines = np.zeros((len(p), len(orders)))
    for i, r in enumerate(rpm):
        k = np.round(orders * r / 60 / (rate / N)).astype(int)
        lines[i] = [p[i, max(j - 1, 0) : j + 2].sum() for j in k]
    whole = p[:, (f > 40) & (f < 9000)].sum(1)
    out = {}
    for name, state in (("on", on), ("off", ~on)):
        for band in range(2000, 9001, 1000):
            pick = good & state & (np.abs(rpm - band) < 500) & (whole > 0)
            if pick.sum() < 8:
                continue
            db = lambda v: (10 * np.log10(np.median(v[pick] / whole[pick, None], 0) + 1e-9)).round(1).tolist()
            harmonic = lines[pick].sum(1) / whole[pick]
            out[f"{name}-{band}"] = {
                "frames": int(pick.sum()), "third": db(third), "orders": db(lines),
                "tonal": round(float(np.median(harmonic)), 2),
                "level": round(float(10 * np.log10(np.median(whole[pick]))), 1),
            }
    json.dump({"bands": BANDS.round().tolist(), "orders": orders.tolist(), "at": out}, open(a.out, "w"))
    for k, v in out.items():
        t = dict(zip(orders, v["orders"]))
        fires = [o for o in orders if (o / a.fires) % 1 == 0]
        print(k, v["frames"], "level", v["level"], "tonal", v["tonal"], "| firing:", *(t[o] for o in fires[:4]),
              "| strongest other:", max((v, float(o)) for o, v in t.items() if o not in fires))


if __name__ == "__main__":
    main()
