#!/usr/bin/env python3
"""Phase 4c: the disc-less world's sounds.

Superseded by `scripts/make-elevenlabs-set.py` (the ElevenLabs set) for every voice but the siren and the fire,
which this script still builds; it writes only those two (`KEEP`), the other voices are still made so the seeded
ones keep their numbers.

Builds every non-contact, non-engine voice `CarBank::without_audio_dat` left
silent, from Freesound HQ previews (CC0 1.0, no login needed) and from
procedural synthesis where that sounds as good (tonal/mechanical voices),
into mono 16-bit PCM WAV 44100 Hz in `crates/rbr-sound/sounds/`.

Sources (downloads go in a fresh dir under /tmp, never the repo)::

    SRC=/tmp/discless-src/dl SND=crates/rbr-sound/sounds ./scripts/make-discless-world.py

The script is deterministic (seeded); it prints each file's length, RMS and
peak beside the retail voice's measured RMS (zz_tmp_levels, dBFS), so the
levels can be checked to sit within ~3 dB. Re-run to rebuild everything.

Retail RMS targets (dBFS, from audio.dat car 0):
  wind -17.8 (3.33s loop)  birds -23.8..-12.9  siren -12.4 (1.19s loop)
  heli -18.8 (2.86s loop)  bird_hit -12.5 (0.25s)  go -12.2 (0.42s)
  ignition -22.4 (1.28s)  gear -13.6..-5.6  transmission -6.3 (1.18s loop)
  turbo -19.3 (0.89s loop)  blow_off -21.4 (0.15s)
  driveshaft -8.7..-6.6 (0.03-0.05s)  dogring -14.2..-10.4 (0.01-0.03s)
  epop -12.3..-10.2  pop -12.6..-8.0  bang -11.5..-9.9 (0.42-0.63s)
  fire -10.4 (3.04s)  cooler -11.3 (1.09s loop)
  grus -22.4..-12.5 (0.03-0.55s)  squeak -24.4..-11.1 (0.06-0.19s)
"""

import os
import subprocess
import sys

import numpy as np

SR = 44100
RNG = np.random.default_rng(0x4C44)
SRC = os.environ.get("SRC", "/tmp/discless-src/dl")
SND = os.environ.get("SND", "crates/rbr-sound/sounds")
DBFS = 20 * np.log10(32768)  # measured retail RMS values are in raw-sample dB
KEEP = {"siren.wav", "fire.wav"}  # the files still embedded from this script


def read_seg(name, t0, t1):
    p = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", os.path.join(SRC, name),
         "-ac", "1", "-ar", str(SR), "-ss", str(t0), "-t", str(t1 - t0),
         "-f", "f32le", "-"], capture_output=True)
    assert p.returncode == 0, (name, p.stderr[-200:])
    return np.frombuffer(p.stdout, dtype=np.float32).copy()


def rms_dbfs(x):
    """dBFS RMS of -1..1 floats."""
    return 20 * np.log10(max(1e-12, np.sqrt((x ** 2).mean())))


def norm(x, target_dbfs):
    """Scale to `target_dbfs` RMS in -1..1 floats, taming transients to -1.2 dBFS (retail one-shots
    peak near 0 dBFS)."""
    m = max(1e-12, np.sqrt((x ** 2).mean()))
    x = x / m * 10 ** (target_dbfs / 20)
    return np.clip(x, -10 ** (-1.2 / 20), 10 ** (-1.2 / 20))


def peak_dbfs(x):
    return 20 * np.log10(max(1e-12, np.abs(x).max()))


def softlimit(x, db=-1.0):
    t = 10 ** (db / 20)
    over = np.abs(x) > t
    x = x.copy()
    x[over] = np.sign(x[over]) * (t + (1 - t) * np.tanh((np.abs(x[over]) - t) / (1 - t)))
    return x


def fade(x, ms_in, ms_out):
    x = x.copy()
    ni, no = int(ms_in * SR / 1000), int(ms_out * SR / 1000)
    if ni > 0:
        x[:ni] *= np.linspace(0, 1, ni) ** 2
    if no > 0:
        x[-no:] *= np.linspace(1, 0, no) ** 2
    return x


def xfade_loop(x, ms=150):
    """Crossfade the tail into the head so the file loops seamlessly."""
    x = x.copy()
    n = int(ms * SR / 1000)
    tail = x[-n:].copy()
    x = np.concatenate([x, x[:n]])
    w = np.linspace(0, 1, n)
    x[-n:] = x[-n:] * (1 - w) + tail * w
    return x[:len(x) - n]


def tame(x, crest_db):
    """Clip transients to `crest_db` above the RMS (retail-like crest factors)."""
    m = max(1e-12, np.sqrt((x ** 2).mean()))
    return np.clip(x, -m * 10 ** (crest_db / 20), m * 10 ** (crest_db / 20))


def flatten(x, ms=150, floor_db=-40):
    """Even out the slow level drift (the prior files' 'level flattened')."""
    w = max(1, int(ms * SR / 1000))
    e = np.sqrt(np.convolve(x ** 2, np.ones(w) / w, mode="same"))
    tgt = np.sqrt((x ** 2).mean())
    fl = max(tgt * 10 ** (floor_db / 20), 1e-6)
    return x * (tgt / np.maximum(e, fl))


def fft_filter(x, low=None, high=None, order=2.0):
    """Smooth low/high-pass (raised-cosine edges, one octave wide)."""
    n = len(x)
    f = np.fft.rfft(x)
    fr = np.fft.rfftfreq(n, 1 / SR)
    h = np.ones_like(fr)
    if low is not None:
        h *= 1 / (1 + (fr / max(low, 1)) ** (2 * order))
    if high is not None:
        h *= 1 / (1 + (max(high, 1) / np.maximum(fr, 1)) ** (2 * order))
    return np.fft.irfft(f * h, n).astype(np.float64)


def write(name, x, target):
    if name not in KEEP:
        return
    x = np.asarray(x, dtype=np.float64)
    r = rms_dbfs(x)
    p = peak_dbfs(x)
    x = softlimit(x)
    x = (np.clip(x, -1, 1) * 32767).astype(np.int16)
    import wave
    with wave.open(os.path.join(SND, name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(x.tobytes())
    print(f"{name:16} len={len(x) / SR:5.2f}s rms={r:6.1f} "
          f"(retail {target:6.1f}) peak={p:6.1f} "
          f"size={os.path.getsize(os.path.join(SND, name)) // 1024}k")


# --- tonal/mechanical synthesis -------------------------------------------

def harmonic_loop(dur, f0, amps, noise_db=None, wobble=None):
    """A seamless loop: integer-cycle harmonics of f0 over dur seconds."""
    n = int(dur * SR)
    t = np.arange(n) / SR
    k = max(1, round(f0 * dur))
    f0 = k / dur
    x = np.zeros(n)
    for i, a in enumerate(amps, 1):
        x += a * np.sin(2 * np.pi * f0 * i * t + RNG.uniform(0, 2 * np.pi))
    if wobble is not None:
        x *= 1 + wobble * np.sin(2 * np.pi * 2 * t / dur)
    if noise_db is not None:
        x += 10 ** (noise_db / 20) * RNG.standard_normal(n)
    return x / max(1e-9, np.abs(x).max()) * 0.9


def metallic(dur, partials, decay, click_ms=2.0, noise_gain=0.4):
    """A struck-metal hit: inharmonic partials with exponential decay + click."""
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.zeros(n)
    for f, a in partials:
        ph = RNG.uniform(0, 2 * np.pi)
        x += a * np.sin(2 * np.pi * f * t + ph) * np.exp(-t / decay)
    nc = int(click_ms * SR / 1000)
    x[:nc] += noise_gain * RNG.standard_normal(nc) * np.exp(-np.arange(nc) / (nc / 3))
    return x


def thump(dur, freq, decay, snap=0.5, snap_ms=4.0):
    """A low boom with a noise snap (exhaust pops/bangs, bird hit)."""
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.sin(2 * np.pi * freq * t) * np.exp(-t / decay)
    ns = int(snap_ms * SR / 1000)
    x[:ns] += snap * RNG.standard_normal(ns) * np.exp(-np.arange(ns) / (ns / 2.5))
    return x


def gravel_tick(dur, bright=1.0, n=None):
    n = int(dur * SR) if n is None else n
    t = np.arange(n) / SR
    nb = fft_filter(RNG.standard_normal(n), low=1800 * bright, high=7000 * bright)
    return nb * np.exp(-t / (max(dur, 1e-3) / 3))


# --- main -----------------------------------------------------------------

def main():
    os.makedirs(SND, exist_ok=True)

    # Wind: light outdoor wind, darkened to the retail wind's low roar.
    wind = read_seg("438886.mp3", 4.0, 7.33)
    wind = fft_filter(wind, low=650)
    wind = flatten(wind, 200)
    wind = xfade_loop(wind, 250)
    write("wind.wav", norm(wind, -17.8), -17.8)

    # Birds: blackbird phrases and sparrow chirps.
    birds = [
        ("850223.mp3", 2.95, 4.45, -18.0),   # blackbird phrase
        ("850223.mp3", 8.70, 10.30, -16.5),  # blackbird answer
        ("850223.mp3", 46.20, 47.60, -17.0),  # blackbird near
        ("850223.mp3", 61.20, 61.65, -19.0),  # short call
        ("850223.mp3", 74.65, 75.65, -20.0),  # distant phrase
        ("628949.mp3", 7.55, 8.00, -22.0),   # sparrow chirp
        ("451766.mp3", 0.30, 0.75, -21.0),   # sparrow in warehouse
    ]
    for i, (f, a, b, tgt) in enumerate(birds, 1):
        x = read_seg(f, a, b)
        x = fft_filter(x, high=500)
        write(f"bird{i}.wav", fade(norm(tame(x, 14), tgt), 10, 60), tgt)

    # Siren: one stretch of the alternating electronic siren, looped.
    siren = read_seg("723542.mp3", 5.0, 6.19)
    siren = flatten(siren, 100)
    siren = xfade_loop(siren, 100)
    write("siren.wav", norm(siren, -12.4), -12.4)

    # Helicopter: the hover loop as recorded, hum kept.
    heli = read_seg("854493.mp3", 0.0, 2.61)
    heli = fft_filter(heli, high=40)
    heli = flatten(heli, 200)
    heli = xfade_loop(heli, 150)
    write("helicopter.wav", norm(heli, -18.8), -18.8)

    # Fire: bonfire sizzle darkened toward the retail fire's low crackle.
    fire = tame(read_seg("563764.mp3", 10.0, 12.30), 12)
    fire = fft_filter(fire, low=1400)
    fire = flatten(fire, 100)
    fire = xfade_loop(fire, 250)
    write("fire.wav", norm(fire, -10.4), -10.4)

    # Ignition: the VW's cranking.
    ign = read_seg("579213.mp3", 0.10, 1.38)
    ign = fft_filter(ign, high=60)
    write("ignition.wav", fade(norm(tame(ign, 14), -22.4), 15, 200), -22.4)

    # Screams: two effort grunts.
    s1 = read_seg("464676.mp3", 0.05, 0.91)
    write("scream1.wav", fade(norm(tame(fft_filter(s1, high=80), 12), -13.3), 10, 150), -13.3)
    s2 = read_seg("464679.mp3", 0.0, 0.60)
    write("scream2.wav", fade(norm(tame(fft_filter(s2, high=80), 12), -10.0), 10, 120), -10.0)

    # Bird hit: a soft low thump with feathers.
    hit = thump(0.25, 150, 0.030, snap=0.35, snap_ms=25.0)
    hit += 0.15 * fft_filter(RNG.standard_normal(len(hit)), low=900, high=4000) * np.exp(
        -np.arange(len(hit)) / (SR * 0.05))
    write("bird_hit.wav", fade(norm(tame(hit, 12), -12.5), 3, 60), -12.5)

    # Go: the start beep.
    n = int(0.42 * SR)
    t = np.arange(n) / SR
    go = (np.sin(2 * np.pi * 880 * t) + 0.30 * np.sin(2 * np.pi * 1760 * t)
          + 0.12 * np.sin(2 * np.pi * 2640 * t))
    write("go.wav", fade(norm(go, -12.2), 5, 30), -12.2)

    # Gear changes: three selector clunks, light to heavy.
    for i, (dur, tgt, base) in enumerate(
            [(0.26, -13.5, 300), (0.15, -10.0, 220), (0.11, -6.5, 170)], 1):
        x = metallic(dur, [(base, 1.0), (base * 2.76, 0.5), (base * 5.4, 0.3),
                           (base * 8.9, 0.15)], decay=dur / 4, noise_gain=0.6)
        write(f"gear{i}.wav", fade(norm(tame(x, 14), tgt), 2, 40), tgt)

    # Transmission: the gear whine loop (resampled by shaft speed in the mixer).
    trans = harmonic_loop(1.18, 186.0,
                          [1.0, 0.55, 0.4, 0.3, 0.22, 0.16, 0.12, 0.09, 0.07, 0.05],
                          noise_db=-24, wobble=0.08)
    write("transmission.wav", norm(trans, -6.3), -6.3)

    # Turbo: a whistle over breath noise.
    n = int(0.89 * SR)
    t = np.arange(n) / SR
    k = round(2350 * 0.89)
    turbo = (np.sin(2 * np.pi * k * t / 0.89)
             + 0.25 * fft_filter(RNG.standard_normal(n), low=2000, high=5000))
    turbo *= 1 + 0.1 * np.sin(2 * np.pi * 3 * t / 0.89)
    write("turbo.wav", norm(turbo, -19.3), -19.3)

    # Blow-off: a short pressure whoosh.
    n = int(0.15 * SR)
    t = np.arange(n) / SR
    bo = fft_filter(RNG.standard_normal(n), low=1200, high=8000) * np.exp(-t / 0.045)
    write("blow_off.wav", fade(norm(bo, -21.4), 2, 20), -21.4)

    # Driveshafts: thirteen loud metallic clunks.
    for i in range(1, 14):
        f0 = float(RNG.uniform(110, 190))
        x = metallic(0.045, [(f0, 1.0), (f0 * 2.71, 0.55), (f0 * 4.95, 0.3),
                             (f0 * 7.8, 0.15)], decay=0.012, noise_gain=0.8)
        write(f"driveshaft{i}.wav", fade(norm(tame(x, 8), float(RNG.uniform(-8.5, -6.5))), 1, 12), -7.5)

    # Dog rings: eight short rings.
    for i in range(1, 9):
        f0 = float(RNG.uniform(900, 1600))
        x = metallic(0.025, [(f0, 1.0), (f0 * 2.32, 0.4), (f0 * 4.1, 0.2)],
                     decay=0.006, noise_gain=0.5)
        write(f"dogring{i}.wav", fade(norm(tame(x, 11), float(RNG.uniform(-14.0, -10.5))), 1, 8), -12.0)

    # Exhaust pops (misfire) and pop runs: thump + snap.
    for i in range(1, 12):
        x = thump(float(RNG.uniform(0.02, 0.08)), float(RNG.uniform(90, 140)),
                  0.012, snap=0.5, snap_ms=4.0)
        write(f"epop{i}.wav", fade(norm(tame(x, 11), float(RNG.uniform(-12.3, -10.2))), 1, 15), -11.0)
    for i in range(1, 12):
        x = thump(float(RNG.uniform(0.02, 0.09)), float(RNG.uniform(70, 110)),
                  0.016, snap=0.55, snap_ms=5.0)
        write(f"pop{i}.wav", fade(norm(tame(x, 11), float(RNG.uniform(-12.6, -8.0))), 1, 15), -10.0)

    # Bangs: longer booms with a rattle tail.
    for i in range(1, 7):
        dur = float(RNG.uniform(0.38, 0.50))
        x = thump(dur, float(RNG.uniform(55, 80)), 0.09, snap=0.45, snap_ms=20.0)
        x += 0.2 * fft_filter(RNG.standard_normal(len(x)), low=300, high=2500) * np.exp(
            -np.arange(len(x)) / (SR * 0.12))
        write(f"bang{i}.wav", fade(norm(tame(x, 10), float(RNG.uniform(-11.5, -9.9))), 3, 80), -10.5)

    # Cooler: a fan-hum loop.
    cool = harmonic_loop(1.09, 90.0, [1.0, 0.4, 0.22, 0.12, 0.07],
                         noise_db=-20, wobble=0.05)
    write("cooler.wav", norm(cool, -11.3), -11.3)

    # Gravel hits: not written (the contact voices' recorded `grus01..14.wav`, `make-contact-sounds.py`, are the
    # embedded ones); still drawn so the seeded voices after them stay the same.
    grus_lens = [0.06, 0.03, 0.04, 0.04, 0.05, 0.06, 0.12, 0.07, 0.07, 0.07,
                 0.11, 0.12, 0.22, 0.23, 0.28, 0.21, 0.28, 0.32, 0.28, 0.24]
    for i, dur in enumerate(grus_lens, 1):
        tgt = float(RNG.uniform(-22.0, -13.0))
        if dur > 0.2:
            n = int(dur * SR)
            x = np.zeros(n)
            nt = max(2, int(dur / 0.09))
            for _ in range(nt):
                at = int(RNG.uniform(0, dur * 0.8) * SR)
                m = min(n - at, int(RNG.uniform(0.01, 0.05) * SR))
                x[at:at + m] += gravel_tick(m / SR, float(RNG.uniform(0.7, 1.4)), n=m)
        else:
            x = gravel_tick(dur, float(RNG.uniform(0.7, 1.4)))

    # Squeaks: eighteen short FM creak chirps.
    for i in range(1, 19):
        dur = float(RNG.uniform(0.06, 0.19))
        n = int(dur * SR)
        t = np.arange(n) / SR
        fc = float(RNG.uniform(700, 1800))
        fm = float(RNG.uniform(25, 80))
        x = np.sin(2 * np.pi * fc * t + 2.5 * np.sin(2 * np.pi * fm * t))
        x *= np.exp(-t / (dur / 2.5)) * (0.5 + 0.5 * np.sin(np.pi * t / dur))
        write(f"squeak{i}.wav", fade(norm(tame(x, 14), float(RNG.uniform(-24.0, -11.5))), 3, 20),
              -17.0)


if __name__ == "__main__":
    sys.exit(main())
