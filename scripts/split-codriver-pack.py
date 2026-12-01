#!/usr/bin/env python3
"""Split the SentientMattress co-driver source take into clips.

Source: "Rally Co-Driver Pacenote Cues" by SentientMattress (Freesound 833028,
CC BY 4.0). The original WAV needs a logged-in download; this script takes the
public HQ OGG preview (no login) or the original WAV and cuts the same clips.

Usage:
    python3 -I scripts/split-codriver-pack.py --src preview-hq.ogg --out /tmp/pack-build

The script decodes the source, finds speech segments by silence detection
(-25 dB, 0.25 s minimum, the same operating point the timeline was surveyed
with), and assigns them in order to the call list below: the order and the
timestamp windows come from the task (the uploader's own timestamp comments on
the Freesound page). Each clip is trimmed, given a 5 ms fade-in and an 80 ms
fade-out, loudness-normalised (whole-clip RMS to -10 dBFS, peak capped at
-1 dBFS), and written as 48 kHz mono OGG.

Checks: every group must yield exactly its call count, every clip's centre
must fall in its timestamp window and its duration in 0.2-1.2 s, and every
kept clip must be speech-like (RMS above -15 dB; the one click at ~8.1 s is
dropped). Anything unexpected fails loudly.

Listening is not possible here, so the names are by position and duration and
are UNVERIFIED BY EAR. The assumptions are marked ASSUMPTION below:
- the countdown is five..one plus go (ASSUMPTION: six segments, decreasing
  length, before the 8.1 s click);
- each "*" call is its base take followed by its into and and takes in that
  order (the durations fit: base shortest, into longest);
- the numbers from 1:46 are forty to two hundred in tens, in order
  (ASSUMPTION: 17 even clips; the words themselves are unverified);
- the onto surfaces run mud, dirt, snow, asphalt, tarmac (the Freesound list
  order; ASSUMPTION);
- the crest block holds crest/into/and plus two over-crest takes, then
  jump/into/and plus over-jump (the extra clip is a second over-crest take:
  its duration fits over-crest, not a crest variant);
- the 2:22 jump repeat is jump, jump, into, and (two base takes: three
  ~0.3 s clips), then hairpin left/into/and.
"""

import argparse
import subprocess
import sys

import numpy as np

SR = 48000
# Silence detection operating point (dBFS RMS, 10 ms frames; minimum seconds).
SIL_DB = -25.0
SIL_MIN = 0.25
# A kept clip must be louder than this (the ~8.1 s click measures -22 dB).
SPEECH_MIN_DB = -15.0
# Duration sanity range for one call.
MIN_DUR, MAX_DUR = 0.2, 1.2
# Fades and loudness.
FADE_IN, FADE_OUT = 0.005, 0.080
TARGET_RMS_DB = -10.0
PEAK_CAP_DB = -1.0

# (clip name, window start, window end) in source seconds. Windows are loose:
# the survey's silence-bounded segments with ~1 s of slack each side.
CALLS: list[tuple[str, float, float]] = [
    # 0:00 countdown and go (ASSUMPTION: five..one, go).
    ("count_5", 0.0, 8.5), ("count_4", 0.0, 8.5), ("count_3", 0.0, 8.5),
    ("count_2", 0.0, 8.5), ("count_1", 0.0, 8.5), ("go", 0.0, 8.5),
    # 0:11-1:00 grades 1-5 left and right (base, into, and each).
    *[(f"{p}{n}_{s}", 10.5, 65.5) for n in ("one", "two", "three", "four", "five")
      for s in ("left", "right") for p in ("", "into_", "and_")],
    # 1:06 opens, tightens, and opens, and tightens.
    ("opens", 66.0, 75.5), ("tightens", 66.0, 75.5),
    ("and_opens", 66.0, 75.5), ("and_tightens", 66.0, 75.5),
    # 1:17 crest/over-crest/jump/over-jump (extra: a second and-crest take, by Whisper transcription).
    ("crest", 77.0, 92.5), ("into_crest", 77.0, 92.5), ("and_crest", 77.0, 92.5),
    ("and_crest_2", 77.0, 92.5), ("over_crest", 77.0, 92.5),
    ("jump", 77.0, 92.5), ("into_jump", 77.0, 92.5), ("and_jump", 77.0, 92.5),
    ("over_jump", 77.0, 92.5),
    # 1:36 care, caution, double/triple caution, don't cut.
    ("care", 95.5, 104.5), ("caution", 95.5, 104.5),
    ("double_caution", 95.5, 104.5), ("triple_caution", 95.5, 104.5),
    ("dont_cut", 95.5, 104.5),
    # 1:46 numbers forty to two hundred (ASSUMPTION: tens in order).
    ("forty", 106.0, 124.5), ("fifty", 106.0, 124.5), ("sixty", 106.0, 124.5),
    ("seventy", 106.0, 124.5), ("eighty", 106.0, 124.5), ("ninety", 106.0, 124.5),
    ("one_hundred", 106.0, 124.5), ("one_hundred_ten", 106.0, 124.5),
    ("one_hundred_twenty", 106.0, 124.5), ("one_hundred_thirty", 106.0, 124.5),
    ("one_hundred_forty", 106.0, 124.5), ("one_hundred_fifty", 106.0, 124.5),
    ("one_hundred_sixty", 106.0, 124.5), ("one_hundred_seventy", 106.0, 124.5),
    ("one_hundred_eighty", 106.0, 124.5), ("one_hundred_ninety", 106.0, 124.5),
    ("two_hundred", 106.0, 124.5),
    # 2:06 onto surfaces (ASSUMPTION: mud, dirt, snow, asphalt, tarmac).
    ("onto_mud", 126.5, 134.5), ("onto_dirt", 126.5, 134.5),
    ("onto_snow", 126.5, 134.5), ("onto_asphalt", 126.5, 134.5),
    ("onto_tarmac", 126.5, 134.5),
    # 2:22 jump repeat (two base takes) then hairpin left trio.
    ("jump_2", 142.5, 155.0), ("jump_3", 142.5, 155.0),
    ("into_jump_2", 142.5, 155.0), ("and_jump_2", 142.5, 155.0),
    ("hairpin_left", 142.5, 155.0),
    ("into_hairpin_left", 142.5, 155.0), ("and_hairpin_left", 142.5, 155.0),
    # 2:38 hairpin right trio.
    ("hairpin_right", 157.5, 163.5),
    ("into_hairpin_right", 157.5, 163.5), ("and_hairpin_right", 157.5, 163.5),
    # 2:45 square left trio.
    ("square_left", 165.0, 170.0),
    ("into_square_left", 165.0, 170.0), ("and_square_left", 165.0, 170.0),
    # 2:51 square right trio.
    ("square_right", 171.0, 176.0),
    ("into_square_right", 171.0, 176.0), ("and_square_right", 171.0, 176.0),
    # 2:56 to finish.
    ("to_finish", 176.5, 178.0),
]


def decode(src: str) -> np.ndarray:
    raw = subprocess.run(
        ["ffmpeg", "-hide_banner", "-v", "error", "-i", src,
         "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"],
        capture_output=True, check=True).stdout
    return np.frombuffer(raw, dtype=np.float32).copy()


def segments(x: np.ndarray) -> list[tuple[float, float]]:
    frame = SR // 100  # 10 ms
    n = len(x) // frame
    rms = np.sqrt((x[: n * frame].reshape(n, frame) ** 2).mean(axis=1))
    silent = rms < 10.0 ** (SIL_DB / 20.0)
    # Silence runs of at least SIL_MIN.
    min_frames = round(SIL_MIN * 100)
    runs: list[tuple[int, int]] = []
    i = 0
    while i < n:
        if silent[i]:
            j = i
            while j < n and silent[j]:
                j += 1
            if j - i >= min_frames:
                runs.append((i, j))
            i = j
        else:
            i += 1
    # Speech = the gaps between silence runs (plus the ends).
    bounds = [0] + [b for r in runs for b in (r[0], r[1])] + [n]
    return [(bounds[k] / 100.0, bounds[k + 1] / 100.0)
            for k in range(0, len(bounds) - 1, 2)
            if bounds[k + 1] > bounds[k]]


def db(v: float) -> float:
    return 20.0 * np.log10(max(v, 1e-9))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    x = decode(args.src)
    segs = segments(x)
    print(f"source {args.src}: {len(x) / SR:.2f} s, {len(segs)} speech segments")

    # Drop non-speech (the click at ~8.1 s): too quiet or too short to speak.
    kept = []
    for a, b in segs:
        clip = x[int(a * SR): int(b * SR)]
        if len(clip) == 0:
            continue
        rms = float(np.sqrt((clip ** 2).mean()))
        if b - a < 0.1 or db(rms) < SPEECH_MIN_DB:
            print(f"drop non-speech {a:.2f}-{b:.2f} "
                  f"(dur={b - a:.2f} s, RMS {db(rms):.1f} dB)")
            continue
        kept.append((a, b))

    if len(kept) != len(CALLS):
        print(f"FAIL: {len(kept)} speech clips for {len(CALLS)} calls")
        for i, (a, b) in enumerate(kept):
            print(f"  {i:3d} {a:7.2f}-{b:7.2f} dur={b - a:.2f}")
        return 1

    import os
    os.makedirs(args.out, exist_ok=True)
    print(f"{'clip':22s} {'start':>7s} {'end':>7s} {'dur':>5s} "
          f"{'rms':>7s} {'peak':>7s} {'gain':>6s}")
    for (name, lo, hi), (a, b) in zip(CALLS, kept):
        dur = b - a
        centre = (a + b) / 2.0
        ok = lo <= centre <= hi and MIN_DUR <= dur <= MAX_DUR
        clip = x[int(a * SR): int(b * SR)].copy()
        # Trim sub-threshold edges (-45 dB).
        edge = int(0.005 * SR)
        mag = np.abs(clip)
        loud = np.nonzero(mag > 10.0 ** (-45.0 / 20.0))[0]
        if len(loud) > 0:
            clip = clip[max(0, loud[0] - edge): loud[-1] + edge + 1]
        # Fades.
        fi, fo = int(FADE_IN * SR), int(FADE_OUT * SR)
        if len(clip) > fi + fo:
            clip[:fi] *= np.linspace(0.0, 1.0, fi)
            clip[-fo:] *= np.linspace(1.0, 0.0, fo)
        rms = float(np.sqrt((clip ** 2).mean()))
        peak = float(np.abs(clip).max())
        gain_db = TARGET_RMS_DB - db(rms)
        if db(peak) + gain_db > PEAK_CAP_DB:
            gain_db = PEAK_CAP_DB - db(peak)
        clip *= 10.0 ** (gain_db / 20.0)
        status = "" if ok else "  <-- CHECK"
        print(f"{name:22s} {a:7.2f} {b:7.2f} {dur:5.2f} "
              f"{db(rms):6.1f}dB {db(peak):6.1f}dB {gain_db:+5.1f}dB{status}")
        if not ok:
            print(f"FAIL: {name} outside its window/duration range")
            return 1
        out = os.path.join(args.out, f"{name}.ogg")
        p = subprocess.run(
            ["ffmpeg", "-hide_banner", "-v", "error", "-y",
             "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-",
             "-c:a", "libvorbis", "-q:a", "4", out],
            input=clip.astype(np.float32).tobytes(), capture_output=True)
        if p.returncode != 0:
            print(f"FAIL: encoding {name}: {p.stderr.decode()[-500:]}")
            return 1
    print(f"wrote {len(CALLS)} clips to {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
