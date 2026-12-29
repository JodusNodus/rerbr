#!/usr/bin/env python3
"""The crash sounds (`crates/rbr-sound/sounds/crash/`, `notes/sound.md` "Impacts") from free recordings (`CREDITS.md`).

    python3 -I scripts/make-crash-set.py --src ~/rerbr-dev/sound-sources/crashes [--out DIR]

SRC holds the Freesound previews as `<id>.mp3` (read with ffmpeg). Deterministic. Each file is a few cuts laid over each
other, at the tone and the course measured on real crashes in the car (notes): the hits are knocks (light) and blows
(hard); after a hard one the bodywork crumples for more than a second, and broken plastic and glass land.
"""

import argparse
import os
import subprocess
import wave

import numpy as np

SR = 44100
OCTAVES = [63, 125, 250, 500, 1000, 2000, 4000, 8000]
# The tone, each octave's share of the whole, dB: a real crash raises every octave of the driving before it alike, so
# this is halfway from the clips' own octaves to the game's cabin raised by as much; what follows a hit is brighter.
HIT = [-16, -10, -7, -6, -8, -10, -15, -25]
AFTER = [-20, -14, -9, -7, -7, -8, -12, -20]
BITS = [-40, -30, -20, -12, -7, -5, -6, -12]
# How a real crash goes on after its hit, dB under it at so many seconds: from the end of the hit on.
COURSE = [(0.0, -14), (0.03, -7), (0.06, -9), (0.1, -7), (0.16, -7), (0.27, -8), (0.45, -5), (0.7, -5), (0.9, -7), (1.1, -11), (1.5, -22)]

# A recording that starts with its maker saying what it is, and the second they are done: no cut from before it.
SPOKEN = {504585: 3.6}

# (source, second of the hit or the stretch's start, dB) laid over each other, then the seconds kept.
KNOCKS = [
    ([(273515, 4.41, 0), (504585, 9.29, -6)], 0.16),
    ([(273515, 9.12, 0), (805921, 253.85, -5)], 0.16),
    ([(273515, 6.15, 0), (504585, 27.06, -4)], 0.18),
    ([(273515, 7.20, 0), (805921, 254.21, -6)], 0.16),
    ([(805921, 44.62, 0), (504585, 34.11, -4)], 0.18),
    ([(805921, 258.10, 0), (273515, 4.41, -2)], 0.2),
    ([(805921, 182.51, 0), (273515, 9.12, -2)], 0.2),
    ([(805921, 61.09, 0), (504585, 8.55, -6)], 0.18),
]
BLOWS = [
    ([(273515, 1.19, 0), (805921, 258.54, 0), (587443, 3.33, -9)], 0.3),
    ([(273515, 2.11, 0), (805921, 255.02, 0), (592388, 1.89, -8)], 0.3),
    ([(273515, 3.26, 0), (805921, 53.59, 0), (587443, 11.69, -9)], 0.3),
    ([(273515, 0.23, 0), (805921, 256.20, 0), (504585, 4.17, -9)], 0.3),
    ([(273515, 1.19, 0), (805921, 66.80, 0), (504585, 9.11, -8)], 0.3),
    ([(273515, 3.26, 0), (805921, 170.56, 0), (587443, 10.83, -8)], 0.3),
    ([(273515, 2.11, 0), (805921, 101.56, 0), (587443, 4.78, -10)], 0.3),
    ([(273515, 0.23, 0), (805921, 169.00, 0), (592388, 0.01, -9)], 0.3),
]
# The crumpling: scrap falling, over the metal of a scrap yard, and knocks at the seconds given.
CRUMPLES = [
    ([(587443, 4.80, 0), (805921, 169.06, 0)], [(0.11, 273515, 6.15), (0.39, 805921, 258.10), (0.66, 273515, 4.41)]),
    ([(587443, 8.05, 0), (805921, 101.25, 0)], [(0.17, 805921, 254.21), (0.31, 273515, 7.20), (0.74, 805921, 44.62)]),
    ([(587443, 10.90, 0), (805921, 53.62, 0)], [(0.09, 273515, 9.12), (0.45, 805921, 61.09), (0.58, 504585, 27.06)]),
    ([(587443, 12.13, 0), (805921, 170.60, 0)], [(0.21, 805921, 253.85), (0.33, 273515, 4.41), (0.79, 273515, 6.15)]),
    ([(587443, 15.36, 0), (805921, 66.86, 0)], [(0.13, 805921, 182.51), (0.52, 273515, 7.20), (0.63, 805921, 253.85)]),
    ([(587443, 2.62, 0), (805921, 172.0, 0)], [(0.07, 504585, 9.29), (0.28, 805921, 258.10), (0.7, 273515, 9.12)]),
]
# What lands after: plastic, glass and small scrap, (source, second, seconds long, when, dB).
DEBRIS = [
    [(504585, 4.02, 0.4, 0.12, 0), (504585, 6.75, 0.3, 0.41, -4), (521340, 0.84, 0.3, 0.7, -8)],
    [(521340, 0.10, 0.6, 0.08, -4), (504585, 9.11, 0.3, 0.5, 0), (504585, 11.0, 0.3, 0.86, -7)],
    [(504585, 5.15, 0.4, 0.15, 0), (504585, 8.55, 0.4, 0.33, -3), (521340, 1.65, 0.3, 0.8, -9)],
    [(378670, 1.25, 0.4, 0.1, -3), (504585, 6.10, 0.4, 0.44, -2), (504585, 13.5, 0.3, 0.75, -6)],
    [(806423, 0.04, 0.4, 0.09, -2), (504585, 15.13, 0.4, 0.37, 0), (521340, 2.61, 0.3, 0.66, -8)],
]


def db(x):
    return 10 ** (x / 20)


class Source:
    """The recordings, mixed to mono."""

    def __init__(self, folder):
        self.folder, self.kept = folder, {}

    def cut(self, name, start, seconds):
        if start < SPOKEN.get(name, 0):
            raise SystemExit(f"{name} at {start:.2f} s: its maker still speaks there")
        if name not in self.kept:
            path = os.path.join(self.folder, f"{name}.mp3")
            command = ["ffmpeg", "-v", "error", "-nostdin", "-i", path, "-t", "300", "-f", "f32le", "-ac", "1"]
            raw = subprocess.run([*command, "-ar", str(SR), "-"], capture_output=True, check=True).stdout
            self.kept[name] = np.frombuffer(raw, "<f4").astype(float)
        a = int(start * SR)
        return np.pad(self.kept[name], (0, SR * 3))[a : a + int(seconds * SR)].copy()

    def hit(self, name, near, seconds):
        """The hit within 60 ms of `near`, from 2 ms before its loudest rise, its loudest 45 ms at an RMS of 1."""
        x = self.cut(name, max(near - 0.06, 0), seconds + 0.13)
        step = SR // 1000
        level = np.sqrt((x[: len(x) // step * step].reshape(-1, step) ** 2).mean(1) + 1e-12)
        head = level[:120]
        rise = int(np.argmax(np.diff(np.maximum.accumulate(head)) / head.max()))
        x = x[max(rise - 1, 0) * step :][: int(seconds * SR)]
        return x / loudest(x)


def loudest(x, seconds=0.045):
    n = int(seconds * SR)
    power = np.convolve(x**2, np.ones(n) / n, "valid") if len(x) > n else np.array([(x**2).mean()])
    return np.sqrt(power.max())


def tone(x, want):
    """`x` with its octaves' shares at `want`, by at most 18 dB up and 30 down, smooth between the octaves."""
    f = np.maximum(np.fft.rfftfreq(len(x) + SR // 4, 1 / SR), 1.0)
    spectrum, gain = np.fft.rfft(x, len(x) + SR // 4), np.zeros(8)
    want = np.array(want, float)
    want -= 10 * np.log10((10 ** (want / 10)).sum())
    for _ in range(6):
        power = np.abs(spectrum * db(np.interp(np.log2(f), np.log2(OCTAVES), gain))) ** 2
        now = np.array([power[(f >= o / 2**0.5) & (f < o * 2**0.5)].sum() for o in OCTAVES])
        gain = np.clip(gain + want - 10 * np.log10(now / now.sum() + 1e-12), -30, 18)
    shape = db(np.interp(np.log2(f), np.log2(OCTAVES), gain)) / np.sqrt(1 + (45 / f) ** 4)
    return np.fft.irfft(spectrum * shape)[: len(x)]


def faded(x, rise, fall):
    a, b = int(rise * SR), int(fall * SR)
    x[:a] *= 0.5 - 0.5 * np.cos(np.pi * np.arange(a) / a)
    x[-b:] *= 0.5 + 0.5 * np.cos(np.pi * np.arange(b) / b)
    return x


def smooth(x, seconds=0.04):
    n = int(seconds * SR)
    return np.sqrt(np.convolve(x**2, np.ones(n) / n, "same") + 1e-12)


def add(out, x, at, gain):
    a = int(at * SR)
    part = x[: max(len(out) - a, 0)]
    out[a : a + len(part)] += part * gain


def hits(source, rows, want):
    for parts, seconds in rows:
        x = sum(source.hit(name, near, seconds) * db(level) for name, near, level in parts)
        # A hit is 10 dB down in 70 ms, in its middle: what rings longer is turned down to that.
        x = tone(x, want)
        t, level = np.arange(len(x)) / SR, 20 * np.log10(smooth(x, 0.01) / smooth(x, 0.01).max())
        x *= db(np.minimum(0, 2 - t / 0.07 * 10 - level).clip(-40))
        yield faded(x, 0.0005, seconds / 2), 0.0


def crumples(source):
    for stretches, knocks in CRUMPLES:
        n = int(1.5 * SR)
        beds = [source.cut(name, start, 1.5) for name, start, _ in stretches]
        # Scrap for the top, the yard's metal for the middle, each of an even course.
        beds = [b / smooth(b, 0.12) for b in beds]
        x = tone(beds[0], [-60, -50, -40, -20, -8, -5, -6, -12]) + tone(beds[1], [-14, -10, -5, -5, -8, -14, -25, -40])
        x = x / np.sqrt((x**2).mean())
        for at, name, near in knocks:
            add(x, source.hit(name, near, 0.15), at, 2.0)
        t = np.arange(n) / SR
        course = np.interp(t, [a for a, _ in COURSE], [b for _, b in COURSE])
        x = tone(x, AFTER)
        # Three quarters of the way to the course: its own ups and downs stay.
        x = x / smooth(x, 0.1) ** 0.75 * db(course)
        yield faded(tone(x, AFTER), 0.002, 0.3), max(level for _, level in COURSE)


def debris(source):
    for pieces in DEBRIS:
        x = np.zeros(int(1.3 * SR))
        for name, start, seconds, at, level in pieces:
            y = faded(source.cut(name, start - 0.01, seconds), 0.002, seconds / 2)
            add(x, y / loudest(y), at, db(level))
        yield faded(tone(x, BITS), 0.002, 0.1), -16.0


def write(path, x, target, ceiling=0.89):
    """At `target` dB against a hit, its loudest 45 ms -11 dBFS, the peaks over the ceiling rounded off."""
    y = x / loudest(x) * db(target - 11)
    over = np.abs(y).max()
    y = np.tanh(y / ceiling) * ceiling if over > ceiling else y
    with wave.open(path, "wb") as w:
        w.setparams((1, 2, SR, 0, "NONE", ""))
        w.writeframes((np.clip(y, -1, 1) * 32767).round().astype("<i2").tobytes())
    print(f"{os.path.basename(path)} {len(y) / SR:.2f} s, peak {20 * np.log10(over):.1f} dBFS before the ceiling")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--src", required=True)
    parser.add_argument("--out", default="crates/rbr-sound/sounds/crash")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    source = Source(os.path.expanduser(args.src))
    kinds = {
        "knock": hits(source, KNOCKS, HIT),
        "blow": hits(source, BLOWS, HIT),
        "crumple": crumples(source),
        "debris": debris(source),
    }
    for kind, files in kinds.items():
        for k, (x, target) in enumerate(files, 1):
            write(os.path.join(args.out, f"{kind}{k}.wav"), x, target)


if __name__ == "__main__":
    main()
