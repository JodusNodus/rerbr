#!/usr/bin/env python3
"""Fit a car's voice to real cars: `fit.py CAR RAW_DIR CLIP.json...` (`measure.py`'s), into `voices.json`.

Compares the loops in the car with every clip, on and off load per rpm: the third octaves (160 Hz to 5 kHz, each spectrum's
own level out), and how much is tone. What only one clip shows in every state is its microphone, and most of it is taken out."""
import json, os, sys, time
from concurrent.futures import ProcessPoolExecutor
os.environ.setdefault("OMP_NUM_THREADS", "1")
import numpy as np
from scipy.optimize import differential_evolution
from measure import BANDS, HOP, N, frames
from build import raw_loop
import voice

RATE = 44100
USE = np.flatnonzero((BANDS > 150) & (BANDS < 5200))
# The speeds each engine is compared at.
SPEEDS = {"i3t": (4000, 5000, 6000), "i4": (5000, 6000, 7000, 8000), "v8": (3000, 4000, 5000, 6000)}
STATES = []
NAMES = list(voice.VALUES)
SOURCES, CLIPS, CAR = [], [], None


def values(x):
    out = {}
    for name, u in zip(NAMES, x):
        lo, hi, log, _ = voice.VALUES[name]
        out[name] = float(lo * (hi / lo) ** u if log else lo + (hi - lo) * u)
    return out


def look(x, rpm):
    """The third octaves (dB, mean out) and the tonal share, as `measure.py` has them."""
    p = frames(x).mean(0)
    f = np.fft.rfftfreq(N, 1 / RATE)
    third = np.array([p[(f >= b * 2 ** (-1 / 6)) & (f < b * 2 ** (1 / 6))].sum() for b in BANDS[USE]])
    k = np.round(np.arange(0.5, 12.01, 0.5) * rpm / 60 / (RATE / N)).astype(int)
    whole = p[(f > 40) & (f < 9000)].sum()
    db = 10 * np.log10(third / whole + 1e-9)
    return db - db.mean(), sum(p[max(j - 1, 0) : j + 2].sum() for j in k) / whole


def compare(x):
    v = values(x)
    ours = [look(voice.heard(CAR, on, rpm, s, v)[1], rpm) for (on, rpm), s in zip(STATES, SOURCES)]
    gaps = np.full((len(CLIPS), len(STATES), len(USE)), np.nan)
    tonal = []
    for i, clip in enumerate(CLIPS):
        for j, (on, rpm) in enumerate(STATES):
            real = clip.get(f"{'on' if on else 'off'}-{rpm}")
            if real and real["frames"] >= 20:
                r = np.array(real["third"])[USE]
                gaps[i, j] = ours[j][0] - (r - r.mean())
                # A clip's speed moves within a frame, which blurs its lines: steady loops read about this much purer.
                tonal.append(ours[j][1] - min(real["tonal"] + 0.06, 0.95))
    own = np.nanmean(gaps, 1)
    gaps -= 0.75 * (own - own.mean(0))[:, None]
    return gaps, np.array(tonal)


def loss(x):
    gaps, tonal = compare(x)
    return float(np.nanmean(np.minimum(np.abs(gaps), 15) ** 1.5) ** (1 / 1.5) + 6 * np.mean(np.abs(tonal)))


def main():
    global CAR
    CAR = sys.argv[1]
    STATES.extend((on, rpm) for on in (True, False) for rpm in SPEEDS.get(CAR, (4000, 5000, 6000, 7000)))
    CLIPS.extend(json.load(open(p))["at"] for p in sys.argv[3:])
    for on, rpm in STATES:
        raw = raw_loop(sys.argv[2], CAR, on, rpm)
        SOURCES.append(voice.sources(CAR, on, rpm, raw[: int(round(round(rpm / 240) * 120 / rpm * RATE))]))
    start = time.time()
    # From the last fit when there is one.
    START, saved = None, os.path.join(os.path.dirname(os.path.abspath(__file__)), "voices.json")
    voices = json.load(open(saved))
    if old := voices.get(CAR):
        START = [np.clip(np.log(old[n] / lo) / np.log(hi / lo) if log else (old[n] - lo) / (hi - lo), 0, 1)
                 for n, (lo, hi, log, _) in voice.VALUES.items()]
    # Forked, so the workers have the sources.
    import multiprocessing
    with ProcessPoolExecutor(12, mp_context=multiprocessing.get_context("fork")) as pool:
        best = differential_evolution(loss, [(0, 1)] * len(NAMES), popsize=6, maxiter=400, tol=1e-4, seed=int(os.environ.get("SEED", 1)), x0=START, polish=False,
                                      updating="deferred", workers=lambda f, xs: pool.map(f, xs, chunksize=4),
                                      callback=lambda *_a, **_k: time.time() - start > 50)
    v = values(best.x)
    gaps, tonal = compare(best.x)
    print(f"{CAR}: loss {best.fun:.2f} in {best.nfev} tries, {time.time() - start:.0f} s; tone {np.mean(tonal):+.2f}")
    print("  gap by band:", *(f"{b:.0f}:{g:+.0f}" for b, g in zip(BANDS[USE], np.nanmean(gaps, (0, 1)))))
    for (on, rpm), g in zip(STATES, np.nanmean(gaps, 0)):
        print(f"  {'on ' if on else 'off'} {rpm}: worst {g[np.abs(g).argmax()]:+.0f} at {BANDS[USE][np.abs(g).argmax()]:.0f} Hz, typical {np.abs(g).mean():.1f} dB")
    print("  ", {k: round(x, 4) for k, x in v.items()})
    print("   at its limit:", [n for n, u in zip(NAMES, best.x) if u < 0.03 or u > 0.97])
    # Read again: another engine's fit may have written since.
    voices = json.load(open(saved))
    voices[CAR] = {k: round(x, 4) for k, x in v.items()}
    with open(saved, "w") as f:
        json.dump(voices, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main()
