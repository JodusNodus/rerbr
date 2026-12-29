#!/usr/bin/env python3
"""The H-shifter's missed shift (`crates/rbr-sound/src/grind.rs`) from recordings of a real gearbox (`CREDITS.md`).

    python3 -I scripts/make-grind-set.py --src ~/rerbr-dev/sound-sources/gearbox-by-hand [--out DIR]

SRC holds the Freesound previews as `<id>.mp3` (read with ffmpeg): six times a car's gearbox, spun by hand and jammed into
gear. Every tooth that strikes is heard, 9 ms apart while it spins fast and 50 as it slows. A held grind is runs of these
strikes in the order and at the spacing they were recorded, each run joined to the last just before a tooth lands. Neither the
tone nor the strikes' own levels are touched, as that is what makes a grind sound made. Deterministic.
"""

import argparse
import os
import subprocess
import wave

import numpy as np

SR = 44100
WHINE = 7870  # The phone's own, Hz.
# Where the gears grind: (source, from, to), s. Around them are the hand's own noises and the shaft coasting.
GRINDING = [
    (880977, 0.405, 0.74), (880978, 0.33, 0.70), (880979, 0.155, 0.29), (880979, 0.395, 0.53),
    (880980, 0.135, 0.86), (880981, 0.245, 0.96), (880982, 0.62, 0.97),
]
SECONDS = 6.0
# The strikes' spacing a held grind keeps near, s, and the playback rate. A dog box has few and heavy teeth, a synchro's are
# many and fine (guesses).
DOG = {"spacing": 0.026, "pitch": 0.82, "seed": 3}
SYNCHRO = {"spacing": 0.0135, "pitch": 1.0, "seed": 5}
# The first contact and the last strikes as the lever lets go: (file, source, from, to, playback rate, peak dBFS).
SHOTS = [
    ("bite_dog1", 880982, 0.142, 0.30, 0.82, -2), ("bite_dog2", 880979, 0.155, 0.30, 0.82, -2),
    ("bite_synchro1", 880977, 0.405, 0.52, 1.0, -2), ("bite_synchro2", 880978, 0.33, 0.45, 1.0, -2),
    ("bite_synchro3", 880981, 0.243, 0.36, 1.0, -2), ("bite_synchro4", 880980, 0.133, 0.25, 1.0, -2),
    ("ease_dog", 880981, 0.80, 1.06, 0.82, -5), ("ease_synchro", 880977, 0.60, 0.77, 1.0, -5),
]


def read(src, number):
    """A recording in mono, without the rumble under a gearbox and the phone's whine."""
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", os.path.join(src, f"{number}.mp3"), "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"],
        check=True, capture_output=True).stdout
    x = np.frombuffer(raw, "<f4").astype(np.float64)
    f = np.maximum(np.fft.rfftfreq(len(x), 1 / SR), 1.0)
    notch = 1 - np.exp(-(((f - WHINE) / 60) ** 2))
    return np.fft.irfft(np.fft.rfft(x) * notch / np.sqrt(1 + (70 / f) ** 4), len(x))


def strikes(x):
    """Just before each tooth lands, samples: where the sound over 900 Hz jumps within 4 ms, 9 ms apart at least."""
    f = np.fft.rfftfreq(len(x), 1 / SR)
    w, lag = int(0.0015 * SR), int(0.004 * SR)
    level = np.sqrt(np.convolve(np.fft.irfft(np.fft.rfft(x) * (f > 900), len(x)) ** 2, np.ones(w) / w, "same"))
    level = np.log(level + 3e-3)
    jump = level - np.concatenate([np.full(lag, level[0]), level[:-lag]])
    found = []
    for k in np.argsort(-jump):
        if jump[k] < 0.5:
            break
        if all(abs(k - other) > 0.009 * SR for other in found):
            found.append(k)
    return np.maximum(np.sort(found) - lag, 0)


def stretch(x, pitch):
    at = np.arange(0, len(x) - 1, pitch)
    return np.interp(at, np.arange(len(x)), x) if pitch != 1.0 else x


def held(takes, spacing, pitch, seed):
    """A held grind: runs of 4 to 9 strikes. The next run starts where the teeth pass about as fast as asked and hit about as
    hard as the last one's did, and comes from the strikes not heard for longest."""
    rng = np.random.default_rng(seed)
    runs = []
    for number, start, end in GRINDING:
        at = [k for k in strikes(takes[number]) if start * SR <= k < end * SR]
        for i in range(len(at) - 4):
            for n in range(4, min(9, len(at) - 1 - i) + 1):
                gap = np.median(np.diff(at[i:i + n + 1])) / SR / pitch
                x = takes[number][at[i]:at[i + n]]
                runs.append((number, at[i], at[i + n], gap, 20 * np.log10(np.sqrt((x ** 2).mean()))))
    heard = {}
    fade = int(0.0025 * SR)
    up = np.sin(np.linspace(0, np.pi / 2, fade)) ** 2
    out, last, push = np.zeros(fade), None, 0.0
    while len(out) < (SECONDS + 0.1) * SR * pitch:
        # How hard the hand pushes wanders, and with it how fast the teeth pass.
        push = np.clip(0.7 * push + rng.normal(0, 0.18), -0.4, 0.4)

        def cost(run):
            number, a, b, gap, level = run
            ago = min((len(out) - when for (n, k), when in heard.items() if n == number and a <= k < b), default=9 * SR)
            return (2.2 * abs(np.log(gap / (spacing * np.exp(push)))) + 0.08 * abs(level - (last if last is not None else level))
                    + 2.5 * np.exp(-ago / (0.7 * SR)) + rng.uniform(0, 0.3))

        number, a, b, _, level = min(runs, key=cost)
        for k in range(a, b, int(0.005 * SR)):
            heard[(number, k)] = len(out)
        x = takes[number][a - fade:b].copy()
        # Runs from a slowing shaft are quiet; they come up part of the way.
        x *= 10 ** (np.clip(0.6 * (-17 - level), -3, 7) / 20)
        x[:fade] *= up
        out[-fade:] *= up[::-1]
        out[-fade:] += x[:fade]
        out = np.concatenate([out, x[fade:]])
        last = level
    # The end runs into the start, joined as any two runs are.
    out[:fade] += out[-fade:] * up[::-1]
    return stretch(out[:-fade], pitch)


def shot(takes, number, start, end, pitch):
    x = takes[number][int(start * SR):int(end * SR)].copy()
    rise, fall = int(0.002 * SR), int(0.55 * len(x))
    x[:rise] *= np.linspace(0, 1, rise)
    x[-fall:] *= np.cos(np.linspace(0, np.pi / 2, fall)) ** 2
    return stretch(x, pitch)


def write(out, name, x):
    with wave.open(os.path.join(out, name + ".wav"), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(SR)
        f.writeframes(np.round(np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())
    rms = 20 * np.log10(np.sqrt((x ** 2).mean()))
    print(f"{name}: {len(x) / SR:.2f} s, peak {20 * np.log10(np.abs(x).max()):.1f} dBFS, RMS {rms:.1f} dBFS")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--src", required=True)
    parser.add_argument("--out", default="crates/rbr-sound/sounds/extras")
    args = parser.parse_args()
    takes = {number: read(args.src, number) for number in range(880977, 880983)}
    # The takes at one loudness, by the hardest 100 ms of each.
    for number, x in takes.items():
        w = int(0.1 * SR)
        takes[number] = x * 0.14 / np.sqrt(np.convolve(x ** 2, np.ones(w) / w, "valid").max())
    for name, box in (("grind_dog", DOG), ("grind_synchro", SYNCHRO)):
        x = held(takes, **box)
        write(args.out, name, x * 10 ** (-2 / 20) / np.abs(x).max())
    for name, number, start, end, pitch, peak in SHOTS:
        x = shot(takes, number, start, end, pitch)
        write(args.out, name, x * 10 ** (peak / 20) / np.abs(x).max())


if __name__ == "__main__":
    main()
