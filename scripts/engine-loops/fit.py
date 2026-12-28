#!/usr/bin/env python3
"""Fit an engine's voice to recordings of the real car: `fit.py FOLDER RAW --inside CLIP.json... --outside CLIP.json...`, into
FOLDER's `voice.json`. RAW is `build.py`'s, the clips `measure.py`'s.

Every clip counts at every 1000 rpm on and off load: its half orders' lines against all of them together (the strong ones most), and
the noise between them per octave and its three zones against its whole. Far-off values count little more than near ones, so ours goes among the
clips rather than to one of them, and what a single microphone does is left out."""
import argparse, json, os, re
os.environ.setdefault("OMP_NUM_THREADS", "1")
from concurrent.futures import ProcessPoolExecutor
import numpy as np
from scipy.optimize import least_squares
import engines, voice
from build import raw_loop
from measure import OCTAVES, ORDERS, ZONES

HARMONICS = 8  # of the firing, that a pulse's shape is given at
STEEPS = np.geomspace(0.03, 1.6, 16)  # ms a crest gains, the ones the loops are taken apart at
LINES = np.arange(0.5, 40.01, 0.5)
VIEWS = ("outside", "inside")
SOURCES = ("jet", "draw", "gear")
# dB: the least, the most, and where a value stays that the clips say nothing of.
RANGE = {"jet": (-30, 12, -8), "draw": (-40, 12, -12), "gear": (-45, 6, -22)}


def taken_apart(job):
    """One loop's sources as `look` will need them: per band the products of their spectra, for each steepening and view."""
    car, on, rpm, raw = job
    x = raw_loop(raw, car, on, rpm)
    s = voice.sources(car, on, rpm, x)
    order = s["f"] / rpm * 60
    own = (order + 0.25) % 0.5 - 0.25
    # A line as `measure.look` has it; the noise from what is well between them, for all there is.
    bands = [np.flatnonzero(np.abs(order - o) < 2.5 / 32) for o in LINES if o * rpm / 60 < 9000]
    lines = len(bands)
    share = []
    for c in voice.THIRDS:
        z = (s["f"] >= c * 2 ** (-1 / 6)) & (s["f"] < c * 2 ** (1 / 6))
        clear = z & (np.abs(own) > 3.5 / 32)
        bands.append(np.flatnonzero(clear)), share.append(z.sum() / max(clear.sum(), 1))
    grams = np.zeros((len(STEEPS), 2, len(LINES) + len(voice.THIRDS), 8, 8))
    strength = 0.55 + 0.45 * min(rpm / 6000, 1.2)
    for i, steep in enumerate(STEEPS):
        spectra = voice.parts(car, True, rpm, s, {"steep": steep / strength})
        for j, view in enumerate(VIEWS):
            seen = spectra * (s["room"] if view == "inside" else 1)
            for k, bins in enumerate(bands):
                y = seen[:, bins]
                at, scale = (k, 1) if k < lines else (len(LINES) + k - lines, share[k - lines])
                grams[i, j, at] = (y @ y.conj().T).real * scale
    return grams


def played(f):
    """What the mixer keeps of a loop at `f` Hz while two neighbours share the level: the low tones, in step, all, the rest less
    (read off its output)."""
    return 10 ** (-0.27 / (1 + (600 / f) ** 2))


def among(lines):
    """Lines in dB against all of them together: what a recording has around its lines, echo and blur, is not ours to match."""
    return lines - 10 * np.log10((10 ** (lines / 10)).sum(-1, keepdims=True))


class Fit:
    def __init__(self, car, raw, clips, jobs):
        self.fires = engines.count(car) / 2
        self.rpms = [r for r in car["loops"]["rpms"] if r % 1000 == 0 and r >= 3000]
        self.states = [(on, r) for on in (True, False) for r in self.rpms]
        with ProcessPoolExecutor(jobs) as pool:
            self.grams = np.stack(list(pool.map(taken_apart, [(car, on, r, raw) for on, r in self.states])))
        self.low = len(ORDERS) + np.flatnonzero(OCTAVES < 200)
        self.real = {v: [self.targets(c) for c in clips[v]] for v in VIEWS}

    def targets(self, clip):
        """A clip's lines, noise and zones per state (nan: it has none), and their weights."""
        rows = np.full((len(self.states), len(ORDERS) + len(OCTAVES) + len(ZONES)), np.nan)
        for i, (on, rpm) in enumerate(self.states):
            if at := clip.get(f"{'on' if on else 'off'}-{rpm}"):
                rows[i] = np.concatenate([among(np.array(at["orders"])), at["noise"], at["zones"]])
        a, b = len(ORDERS), len(ORDERS) + len(OCTAVES)
        weight = np.ones_like(rows) * 4
        # The whole starts at 50 Hz, and a little above it the road and the wind are in the lines too.
        f = ORDERS * np.array([[r] for _, r in self.states]) / 60
        weight[:, :a] = np.where(f < 50, 0, np.where(f < 70, 0.4, 1.3))
        weight[:, a:b] = 1.5 * np.clip((rows[:, a:b] + 35) / 25, 0.1, 1)
        seen = ~np.isnan(rows)
        return np.where(seen, rows, 0), np.where(seen, weight, 0)

    def look(self, view, v):
        """Ours, per state, as a clip's."""
        w, out = v[VIEWS[view]], []
        for i, (on, rpm) in enumerate(self.states):
            load = 0 if on else 1
            steep = v["steep"] * (0.55 + 0.45 * min(rpm / 6000, 1.2)) * (1 if on else v["lift"])
            at = np.interp(np.log(steep), np.log(STEEPS), np.arange(len(STEEPS)))
            k = min(int(at), len(STEEPS) - 2)
            grams = self.grams[i, k, view] * (1 - at + k) + self.grams[i, k + 1, view] * (at - k)
            f = np.concatenate([LINES * rpm / 60, voice.THIRDS])
            gains = np.tile([1, *w["uneven"], *(10 ** (w[s][load] / 20) for s in SOURCES)], (len(f), 1))
            gains[:, : voice.PULSED] *= voice.shaped(f / rpm * 60 / self.fires, v["pulse"][load])[:, None]
            power = np.einsum("ki,kij,kj->k", gains, grams, gains) * voice.coloured(f, w["colour"]) ** 2 * played(f) + 1e-12
            lines, noise = power[: len(LINES)], power[len(LINES) :]
            db = lambda p: 10 * np.log10(p / power[(f > 45) & (f < 9000)].sum() + 1e-9)
            octaves = [noise[(voice.THIRDS > c / 1.42) & (voice.THIRDS < c * 1.41)].sum() for c in OCTAVES]
            zones = [power[(f >= a) & (f < b)].sum() for a, b in ZONES]
            out.append(np.concatenate([among(db(lines[: len(ORDERS)])), db(np.concatenate([octaves, zones]))]))
        return np.array(out)

    def values(self, x):
        v, at = {"steep": x[0], "lift": x[1], "pulse": [x[2 : 2 + HARMONICS], x[2 + HARMONICS : 2 + 2 * HARMONICS]]}, 2 + 2 * HARMONICS
        for view in VIEWS:
            load = lambda i: [x[at + 4 + 2 * i], x[at + 5 + 2 * i]]
            v[view] = {"uneven": x[at : at + 4], **{s: load(i) for i, s in enumerate(SOURCES)}, "colour": x[at + 10 : at + 10 + len(voice.THIRDS)]}
            at += 10 + len(voice.THIRDS)
        return v

    def gaps(self, x):
        v, out = self.values(x), [np.concatenate(self.values(x)["pulse"]) * 0.05]
        for i, view in enumerate(VIEWS):
            ours = self.look(i, v)
            for real, weight in self.real[view]:
                gap = (ours - real) * weight / 3 / len(self.real[view]) ** 0.5
                # A line counts as far as it is heard, in the clip or in ours.
                gap[:, : len(ORDERS)] *= np.clip((np.maximum(ours, real)[:, : len(ORDERS)] + 30) / 20, 0.05, 1)
                # The low noise of a recording is the road's and the wind's: ours may have less.
                gap[:, self.low] = np.maximum(gap[:, self.low], 0)
                out.append((np.sign(gap) * np.sqrt(2 * (np.sqrt(1 + gap ** 2) - 1))).ravel())
            c = v[view]["colour"]
            # Smooth, and under 100 Hz no rise that only the road's noise asks for.
            out += [np.diff(c, 2) * 0.12, [c.mean() * 0.1], c * 0.015, np.maximum(c[:3] - c[3], 0) * 0.12, v[view]["uneven"]]
            out += [(np.array(v[view][s]) - RANGE[s][2]) * 0.03 for s in SOURCES]
        return np.concatenate(out)

    def run(self, start):
        n = len(voice.THIRDS)
        of = lambda i: [RANGE[s][i] for s in SOURCES for _ in range(2)]
        shape = 2 * HARMONICS
        low = [0.15, 0.12] + [-12] * shape + ([-0.6] * 4 + of(0) + [-40] * n) * 2
        high = [1.3, 1.0] + [15] * shape + ([0.6] * 4 + of(1) + [22] * n) * 2
        first = [*start] + [0] * shape + ([0] * 4 + of(2) + [0] * n) * 2
        scale = [0.2, 0.2] + [3] * shape + ([0.2] * 4 + [3] * (6 + n)) * 2
        best = least_squares(self.gaps, first, bounds=(low, high), x_scale=scale, max_nfev=60)
        return best.cost, best.x


def main():
    a = argparse.ArgumentParser()
    a.add_argument("folder"), a.add_argument("raw"), a.add_argument("--jobs", type=int, default=12)
    a.add_argument("--inside", nargs="+", required=True), a.add_argument("--outside", nargs="+", required=True)
    a = a.parse_args()
    car = engines.load(a.folder)
    fit = Fit(car, a.raw, {view: [json.load(open(p)) for p in getattr(a, view)] for view in VIEWS}, a.jobs)
    with ProcessPoolExecutor(a.jobs) as pool:
        tries = list(pool.map(fit.run, [(steep, lift) for steep in (0.3, 0.6, 1.0) for lift in (0.25, 0.5, 0.85)]))
    cost, x = min(tries, key=lambda t: t[0])
    whole = lambda d: {k: whole(q) if isinstance(q, dict) else np.round(q, 1 if np.max(np.abs(q)) > 1.5 else 3).tolist() for k, q in d.items()}
    v = whole(fit.values(x))
    print(car["name"], f"{cost:.1f} of", *(f"{t[0]:.1f}" for t in tries))
    with open(os.path.join(a.folder, "voice.json"), "w") as f:
        # A list on its line.
        text = re.sub(r"\[[^\[\]]*\]", lambda m: " ".join(m[0].split()), json.dumps(v, indent=1)) + "\n"
        f.write(text)
    print(text)


if __name__ == "__main__":
    main()
