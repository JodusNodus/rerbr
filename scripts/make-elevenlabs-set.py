#!/usr/bin/env python3
"""Our sound set (the disc-less fill, `RERBR_OUR_SOUNDS=1`, and the verge for every install) from the user's ElevenLabs takes (`notes/sound.md` "Disc-less ElevenLabs set").

Reads the 48 kHz stereo takes named in `scripts/elevenlabs-set.tsv` from SRC (read-only, outside the repo; run
with `python3 -I`, the folder is downloaded data) and writes one mono 16-bit 44100 Hz WAV per table row to
`crates/rbr-sound/sounds/elevenlabs/`::

    python3 -I scripts/make-elevenlabs-set.py --src ~/Projects/rerbr-sound-sources/elevenlabs \
        [--out crates/rbr-sound/sounds/elevenlabs] [--report /tmp/elevenlabs-set/report.tsv]

The candidates the user has not chosen (not embedded) build the same way to any folder::

    python3 -I scripts/make-elevenlabs-set.py --src ... --table scripts/elevenlabs-candidates.tsv --out DIR

Deterministic (no randomness). Each row: cut `start`-`end` s of the take (mixed to mono), high-pass `hp` / low-pass
`lp` Hz (zero-phase, 2nd-order Butterworth magnitude), a high shelf `shelf` (`Hz:dB`), resample to 44100 Hz at
playback rate `pitch` (above 1 higher and shorter), the tone `tone` (below), then:

- `shot`: fades in/out (`fade_in`, `fade_out` ms, raised cosine);
- `loop`: the level's slow wander divided out over `flatten` ms (limited to +-3 dB; 0 none), and the loop's end
  picked within 40 ms of `end` where the take best matches its head, the tail crossfaded into the head over `xfade`
  ms (equal gain where the two match, equal power where they do not).

Then the level: `level` is `rms` (the whole file's RMS), `win:S` (the loudest S s window's RMS) or `peak`, at
`target` dBFS, reached with a look-ahead peak limiter at -1 dBFS (1 ms attack; 40 ms release on a loop, where it runs
around the seam, 5 ms on a one-shot). The targets are the retail voices' measured levels (`audio.dat`, per file where retail has a
set) or, for our own voices shared with the retail path, the level of the file it stands in for.

`tone` gives the file the tone balance of the voice it stands in for: the share of that voice's energy in each band
from 31.5 Hz to 16 kHz (dB, measured from `audio.dat`; `x` where the voice is too short to tell), ten numbers for
octave bands (the one-shots) or thirty for third octaves (the loops: an octave does not place a whine's partials).
The cut's own shares are moved onto them by a smooth zero-phase equaliser (linear between the band centres over
log frequency, at most +12 dB and -30 dB a band, four passes). Without it a take keeps its own balance, which
level alone does not make sit in the mix: the tarmac roll boomed at the engine's firing note, the wind hissed, the
gravel crackled (user, 2026-12-07).

`clip` is the most dB a file is pushed into a soft clipper (tanh at the ceiling) once the limiter has done its
`limit` and the level is still short: retail's pops, bangs and crashes are clipped bursts a limiter alone leaves 2 to
5 dB under.

`shape` (`hold:fall` s) is a one-shot's decay, measured on the voice it stands in for: how long its level (20 ms
RMS) stays within 6 dB of its loudest, and within 20 dB. After the level step the file is turned down wherever it is
over that line, so a hit brought up to a clipped burst's level still dies away as one.

A one-shot may be two takes laid over each other: `source` `a.wav+b.wav`, `start` `s1+s2` (`end` is the first's),
each at the same peak before the second is turned by `mix` dB, then treated as one cut.

The report prints, per file: length, RMS and its target, peak, the limiter's largest gain reduction, and for loops
the seam checks (`seam`): the sample step at the wrap against its neighbours', and the level step and spectral flux
across the wrap ranked among the same measure inside the loop (a step at the seam ranks at 100 %).
"""

import argparse
import csv
import os
import sys
import wave
from fractions import Fraction

import numpy as np
from scipy.signal import resample_poly

SR = 44100
CEILING_DB = -1.0
MAX_LIMIT_DB = 8.0  # the limiter's default most gain reduction, dB (`limit` per row)
SEARCH_S = 0.040
# The limiter's release, s: slow on loops (no pumping), fast on one-shots (a click's spike shaved, its body kept).
RELEASE_LOOP = 0.040
RELEASE_SHOT = 0.005


def read_take(path):
    with wave.open(path, "rb") as w:
        if w.getsampwidth() != 2:
            raise SystemExit(f"{path}: not 16-bit")
        rate, channels = w.getframerate(), w.getnchannels()
        raw = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").astype(np.float64)
    return rate, raw.reshape(-1, channels).mean(axis=1) / 32768.0


def filt(x, rate, hp, lp, shelf):
    """Zero-phase high/low-pass (2nd-order Butterworth magnitude) and a smooth high shelf, over the FFT."""
    if not (hp or lp or shelf):
        return x
    n = len(x)
    f = np.maximum(np.fft.rfftfreq(n, 1 / rate), 1e-3)
    h = np.ones_like(f)
    if hp:
        h *= 1 / np.sqrt(1 + (hp / f) ** 4)
    if lp:
        h *= 1 / np.sqrt(1 + (f / lp) ** 4)
    if shelf:
        f0, db = (float(v) for v in shelf.split(":"))
        h *= 10 ** (db / 20 * (1 / (1 + (f0 / f) ** 2)))
    return np.fft.irfft(np.fft.rfft(x) * h, n)


TONE_RANGE = (-30.0, 12.0)  # the most a band is cut and raised, dB
TONE_PASSES = 4


def bands(count):
    """`count` band centres from 31.5 Hz up, Hz, and their width in octaves: 10 are octaves, 30 third octaves."""
    width = 10 / count
    return [31.5 * 2 ** (k * width) for k in range(count)], width


def band_shares(x, count):
    """Each of `count` bands' share of `x`'s energy, dB; NaN where the band holds fewer than three FFT bins."""
    centres, width = bands(count)
    spectrum = np.abs(np.fft.rfft(x)) ** 2
    f = np.fft.rfftfreq(len(x), 1 / SR)
    inside = [(f >= c / 2 ** (width / 2)) & (f < c * 2 ** (width / 2)) for c in centres]
    total = sum(spectrum[m].sum() for m in inside) + 1e-30
    return np.array([10 * np.log10(spectrum[m].sum() / total + 1e-12) if m.sum() >= 3 else np.nan for m in inside])


def tone(seg, lead, length, target):
    """`seg` equalised so its cut (`length` samples from `lead`) has the band shares `target` (`x` skips a band)."""
    want = np.array([np.nan if v == "x" else float(v) for v in target.split(",")])
    centres, _ = bands(len(want))
    f = np.maximum(np.fft.rfftfreq(len(seg), 1 / SR), 1.0)
    spectrum = np.fft.rfft(seg)
    gain = np.zeros(len(want))
    y = seg
    for _ in range(TONE_PASSES):
        step = want - band_shares(y[lead:lead + length], len(want))
        known = ~np.isnan(step)
        if not known.any():
            return seg
        # A band neither side can tell takes its nearest neighbour's step.
        step = np.interp(np.arange(len(want)), np.flatnonzero(known), step[known])
        gain = np.clip(gain + step, *TONE_RANGE)
        y = np.fft.irfft(spectrum * 10 ** (np.interp(np.log2(f), np.log2(centres), gain) / 20), len(seg))
    return y


def resample(x, rate, pitch):
    """To SR at playback rate `pitch` (polyphase, Kaiser window)."""
    ratio = Fraction(SR, 1) / (Fraction(rate, 1) * Fraction(pitch).limit_denominator(1000))
    ratio = ratio.limit_denominator(2000)
    return resample_poly(x, ratio.numerator, ratio.denominator)


def fades(x, ms_in, ms_out):
    x = x.copy()
    for ms, sl, up in ((ms_in, slice(None), True), (ms_out, slice(None), False)):
        n = min(len(x), int(ms * SR / 1000))
        if n <= 0:
            continue
        ramp = 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, n))
        if up:
            x[:n] *= ramp
        else:
            x[-n:] *= ramp[::-1]
    return x


def flatten(x, ms):
    """Divide out slow level wander (a moving RMS over `ms`), limited to +-3 dB around the median."""
    w = max(1, int(ms * SR / 1000))
    env = np.sqrt(np.convolve(x ** 2, np.ones(w) / w, mode="same")) + 1e-12
    g = np.clip(np.median(env) / env, 10 ** (-3 / 20), 10 ** (3 / 20))
    return x * g


def make_loop(x, length, xfade):
    """A seamless loop of about `length` samples from `x` (which runs `xfade` samples further): the end within
    SEARCH_S of `length` whose following `xfade` samples best match the head, crossfaded into the head."""
    n = xfade
    head = x[:n]
    lo = max(n, length - int(SEARCH_S * SR))
    hi = min(len(x) - n, length + int(SEARCH_S * SR))
    if hi <= lo:
        raise SystemExit(f"loop needs {length + n} samples, has {len(x)}")
    seg = x[lo:hi + n]
    corr = np.correlate(seg, head, mode="valid")
    energy = np.sqrt(np.convolve(seg ** 2, np.ones(n), mode="valid") * (head ** 2).sum()) + 1e-12
    k = int(np.argmax(corr / energy))
    end, c = lo + k, float(corr[k] / energy[k])
    t = np.linspace(0, np.pi / 2, n)
    fin, fout = (np.sin(t) ** 2, np.cos(t) ** 2) if c > 0.5 else (np.sin(t), np.cos(t))
    y = x[:end].copy()
    y[:n] = x[:n] * fin + x[end:end + n] * fout
    return y, c


def limiter_gain(x, ceiling, release):
    """Look-ahead peak limiter's gain: the gain each sample needs, its minimum over a 1 ms look-ahead, released
    over `release` s."""
    need = np.minimum(1.0, ceiling / np.maximum(np.abs(x), 1e-12))
    a = int(0.001 * SR)
    padded = np.concatenate([need, np.ones(a)])
    g = np.min(np.lib.stride_tricks.sliding_window_view(padded, a + 1), axis=1)
    rel = np.exp(-1 / (release * SR))
    out = np.empty_like(g)
    cur = 1.0
    for i, v in enumerate(g):
        cur = v if v < cur else v + (cur - v) * rel
        out[i] = cur
    return out


def limit(x, loop):
    ceiling = 10 ** (CEILING_DB / 20)
    if np.abs(x).max() <= ceiling:
        return x, 0.0
    if loop:
        g = limiter_gain(np.concatenate([x, x, x]), ceiling, RELEASE_LOOP)[len(x):2 * len(x)]
    else:
        g = limiter_gain(x, ceiling, RELEASE_SHOT)
    y = np.clip(x * g, -ceiling, ceiling)
    return y, -20 * np.log10(g.min())


def measure(x, level):
    if level == "rms":
        return 20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-12)
    if level == "peak":
        return 20 * np.log10(np.abs(x).max() + 1e-12)
    if level.startswith("win:"):
        w = min(len(x), int(float(level[4:]) * SR))
        e = np.convolve(x ** 2, np.ones(w) / w, mode="valid")
        return 10 * np.log10(e.max() + 1e-24)
    raise SystemExit(f"level {level}")


def set_level(x, level, target, loop, max_limit, max_clip):
    """The gain that brings `x` to `target` through the limiter, its peak gain reduction held to `max_limit` dB.
    Where that falls short, up to `max_clip` dB more into a soft clipper (tanh at the ceiling), as retail's short
    effects are clipped; where that falls short too, the file stays under the target."""
    cap = 10 ** ((CEILING_DB + max_limit) / 20) / np.abs(x).max()
    gain = 10 ** ((target - measure(x, level)) / 20)
    for _ in range(12):
        gain = min(gain, cap)
        y, gr = limit(x * gain, loop)
        err = target - measure(y, level)
        if abs(err) < 0.05 or (err > 0 and gain >= cap):
            break
        gain *= 10 ** (err / 20)
    ceiling = 10 ** (CEILING_DB / 20)
    limited = y
    for more in np.arange(0.5, max_clip + 0.01, 0.5):
        if measure(y, level) >= target - 0.05:
            break
        y = ceiling * np.tanh(limited * 10 ** (more / 20) / ceiling)
    return y, gr


def level_db(x, s):
    """`x`'s level over a moving window of `s` seconds, dB under its loudest."""
    w = max(1, int(s * SR))
    e = 10 * np.log10(np.convolve(x ** 2, np.ones(w) / w, mode="same") + 1e-24)
    return e - e.max()


def shape(y, hold_fall):
    """`y` held to a one-shot's decay, `hold:fall` s from its start: full level to `hold`, then falling in a straight
    line (dB) through 20 dB under at `fall`. Only ever turned down, where it is over that line: the limiter and the
    clipper bring a hit's body up to a clipped burst's level and its tail with it."""
    hold, fall = (float(v) for v in hold_fall.split(":"))
    t = np.arange(len(y)) / SR
    line = np.minimum(0.0, -20 * (t - hold) / max(fall - hold, 0.02))
    over = np.maximum(0.0, level_db(y, 0.02) - line)
    w = int(0.01 * SR)
    return y * 10 ** (-np.convolve(over, np.ones(w) / w, mode="same") / 20)


def seam(y):
    """The loop's seam checks: the sample step at the wrap over the median step of the 32 samples around it (a
    click is many times it), and the level step (100 ms RMS each side) and spectral flux (the mean over the 2048-point
    frames that span the wrap) across the wrap, ranked among the same measure at every point inside the loop
    (percent; a step at the seam ranks at 100)."""
    z = np.concatenate([y[-16:], y, y[:16]])
    around = np.abs(np.diff(z[:33])), np.abs(np.diff(z[-33:]))
    jump = abs(y[0] - y[-1]) / (np.median(np.concatenate(around)) + 1e-12)
    z = np.concatenate([y, y[:SR // 2]])
    w = int(0.1 * SR)
    e = 10 * np.log10(np.convolve(z ** 2, np.ones(w) / w, mode="valid") + 1e-24)
    level = np.abs(e[w:] - e[:-w])
    lvl = (level < level[len(y) - w]).mean() * 100
    nfft, hop = 2048, 256
    win = np.hanning(nfft)
    z = np.concatenate([y, y[:2 * nfft]])
    frames = np.array([np.log(np.abs(np.fft.rfft(z[i:i + nfft] * win))[4:700] + 1e-6)
                       for i in range(0, len(z) - nfft, hop)])
    flux = np.sqrt((np.diff(frames, axis=0) ** 2).mean(axis=1))
    span = nfft // hop
    mean = np.convolve(flux, np.ones(span) / span, mode="valid")
    at = (len(y) - nfft) // hop
    ratio = (mean < mean[at]).mean() * 100
    return jump, lvl, ratio


def take(row, src, source, start, end, loop):
    """The row's cut of one take, filtered and resampled, with the padding around it: the samples, and where the cut
    starts in them."""
    rate, x = read_take(os.path.join(src, source))
    pitch = float(row["pitch"] or 1)
    xf = float(row["xfade"] or 0) / 1000
    pad = 0.25
    extra = (xf + SEARCH_S + 0.05) * pitch if loop else 0.0
    a = max(0, int((start - pad) * rate))
    b = min(len(x), int((end + extra + pad) * rate))
    seg = filt(x[a:b], rate, float(row["hp"] or 0), float(row["lp"] or 0), row["shelf"])
    return resample(seg, rate, pitch), int(round((start - a / rate) / pitch * SR))


def build(row, src):
    sources, starts = row["source"].split("+"), [float(v) for v in row["start"].split("+")]
    end = float(row["end"])
    pitch = float(row["pitch"] or 1)
    loop = row["kind"] == "loop"
    xf = float(row["xfade"] or 0) / 1000
    length = int(round((end - starts[0]) / pitch * SR))
    seg, lead = take(row, src, sources[0], starts[0], end, loop)
    if len(sources) == 2 and not loop:
        # The second take under the first: both from their starts, at the first's peak, the second turned by `mix` dB.
        under, at = take(row, src, sources[1], starts[1], starts[1] + end - starts[0], loop)
        pre = min(lead, at)
        seg, under = seg[lead - pre:], under[at - pre:]
        n = min(len(seg), len(under))
        peak = [np.abs(v[pre:pre + length]).max() + 1e-12 for v in (seg, under)]
        seg = seg[:n] + under[:n] * peak[0] / peak[1] * 10 ** (float(row["mix"] or 0) / 20)
        lead = pre
    elif len(sources) != 1:
        raise SystemExit(f"{row['out']}: one take, or two for a one-shot")
    if row["tone"]:
        seg = tone(seg, lead, length, row["tone"])
    if loop:
        seg = seg[lead:lead + length + int((xf + SEARCH_S + 0.05) * SR)]
        if float(row["flatten"] or 0):
            seg = flatten(seg, float(row["flatten"]))
        y, corr = make_loop(seg, length, int(xf * SR))
    else:
        y = fades(seg[lead:lead + length], float(row["fade_in"] or 0), float(row["fade_out"] or 0))
        corr = None
    y, gr = set_level(y, row["level"], float(row["target"]), loop, float(row["limit"] or MAX_LIMIT_DB), float(row["clip"] or 0))
    if row["shape"] and not loop:
        y = shape(y, row["shape"])
    return y, gr, corr


def write(path, y):
    pcm = np.round(np.clip(y, -1, 1) * 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    p = argparse.ArgumentParser()
    p.add_argument("--src", required=True)
    p.add_argument("--table", default=os.path.join(root, "scripts", "elevenlabs-set.tsv"))
    p.add_argument("--out", default=os.path.join(root, "crates", "rbr-sound", "sounds", "elevenlabs"))
    p.add_argument("--report")
    p.add_argument("--only", help="build only the rows whose output starts with this")
    args = p.parse_args()
    os.makedirs(args.out, exist_ok=True)
    with open(args.table, newline="") as f:
        rows = [r for r in csv.DictReader((line for line in f if not line.startswith("#")), delimiter="\t")]
    for row in rows:
        row.update({k: row.get(k) or "" for k in ("tone", "mix", "clip", "shape")})
    report = []
    for row in rows:
        if args.only and not row["out"].startswith(args.only):
            continue
        y, gr, corr = build(row, args.src)
        write(os.path.join(args.out, row["out"]), y)
        r = {
            "out": row["out"], "kind": row["kind"], "len_s": f"{len(y) / SR:.3f}",
            "level": row["level"], "target": row["target"], "measured": f"{measure(y, row['level']):.1f}",
            "rms": f"{measure(y, 'rms'):.1f}", "peak": f"{measure(y, 'peak'):.1f}", "limited_db": f"{gr:.1f}",
        }
        if row["kind"] == "loop":
            jump, lvl, flux = seam(y)
            r.update(match=f"{corr:.2f}", seam_step=f"{jump:.1f}", seam_level_pct=f"{lvl:.0f}", seam_flux_pct=f"{flux:.0f}")
        report.append(r)
        print("  ".join(f"{k}={v}" for k, v in r.items()))
    if args.report:
        keys = list(dict.fromkeys(k for r in report for k in r))
        with open(args.report, "w", newline="") as f:
            w = csv.DictWriter(f, keys, delimiter="\t")
            w.writeheader()
            w.writerows(report)
    size = sum(os.path.getsize(os.path.join(args.out, n)) for n in os.listdir(args.out))
    print(f"{len(report)} files, {size / 1e6:.2f} MB in {args.out}")


if __name__ == "__main__":
    sys.exit(main())
