#!/usr/bin/env python3
"""Build the disc-less tyre/contact voices for rbr-sound from CC0/CC BY 4.0 sources.

Superseded by `scripts/make-elevenlabs-set.py` (the ElevenLabs set) for the rolling and skid loops and the gravel
hits; this script still builds the rumble, the wetness and the off-road rattles and writes only those (`KEEP`).

Reads the Freesound HQ preview MP3s from --src (a throwaway download dir, never the
repo; see the SOURCES table) and writes mono 16-bit 44100 Hz WAVs to --out
(crates/rbr-sound/sounds). Deterministic: no randomness, fixed cut ranges.

Loops (rolling/skid by surface, rumble, wetness) are steady stretches with the level
flattened and an equal-power loop crossfade. One-shots (offroad rattles, gravel hits)
are cut around detected transients with short fades. Target RMS levels sit beside the
retail voices measured from Root/audio.dat (see the table in the worker report and
notes/sound.md): surfaces -10..-15, rumble -10, wetness -9.5, offroad ~-14, grus ~-18
dBFS, each within ~3 dB of its retail counterpart.

Usage: python3 scripts/make-contact-sounds.py --src /tmp/dl-src
"""
import argparse
import os
import struct
import subprocess
import wave

import numpy as np

SR = 44100
KEEP = {"rumble", "wetness"} | {f"offroad{k}" for k in range(1, 8)}  # the files still embedded from this script

# Retail RMS targets (dBFS), measured from audio.dat (contact_rms example, 2026-12-02):
# NormalGravel -11.6, SkidGravel -9.7, NormalTarmac -14.9, SkidTarmac -7.9 (kept as
# is: skid_tarmac.wav is also the with-install loop, so it must not change),
# NormalSnow -12.6, SkidSnow -9.9, SkidWater -9.1, Rumble -9.5, Offroad -12.3..-17.8
# (mean -14.2), GRUS mean -17.9 (range -22.4..-12.5).

SOURCES = {
    # id: (file, title, author, url, licence)
    "251661": ("Tires on Gravel Road 1", "OBXJohn",
               "https://freesound.org/people/OBXJohn/sounds/251661/", "CC0 1.0"),
    "251662": ("Tires on Gravel Road 2", "OBXJohn",
               "https://freesound.org/people/OBXJohn/sounds/251662/", "CC0 1.0"),
    "520999": ("191115_SkodaRoomster_Autobahn_ST", "blaukreuz",
               "https://freesound.org/people/blaukreuz/sounds/520999/", "CC0 1.0"),
    "190997": ("Cars_driving_slush_road", "Zabuhailo",
               "https://freesound.org/people/Zabuhailo/sounds/190997/", "CC BY 4.0"),
    "648786": ("Cars and trucks passing by on a wet road", "klau78",
               "https://freesound.org/people/klau78/sounds/648786/", "CC0 1.0"),
    "668552": ("Car driving in exterior, Toyota Landcruiser 4x4, motor, dirt road, gravel, "
               "puddle mud, offroad, microphone outside the window", "felix.blume",
               "https://freesound.org/people/felix.blume/sounds/668552/", "CC0 1.0"),
    "705741": ("Footsteps with sneakers going down on rocks gravel and pebbles in the desert",
               "felix.blume", "https://freesound.org/people/felix.blume/sounds/705741/",
               "CC0 1.0"),
    "275727": ("throwing_pebbles_onto_metal11", "wjoojoo",
               "https://freesound.org/people/wjoojoo/sounds/275727/", "CC BY 4.0"),
    "588590": ("Stirring dry snack mix OR gravel", "thisusernameis",
               "https://freesound.org/people/thisusernameis/sounds/588590/", "CC0 1.0"),
    "169556": ("Gravel impact 2", "jorickhoofd",
               "https://freesound.org/people/jorickhoofd/sounds/169556/", "CC BY 4.0"),
    "51762": ("auto rattly bumpy road 50k F", "kyles",
              "https://freesound.org/people/kyles/sounds/51762/", "CC0 1.0"),
}


def load(src, name, t0=None, t1=None):
    path = os.path.join(src, name + ".mp3")
    cmd = ["ffmpeg", "-v", "error"]
    if t0 is not None:
        cmd += ["-ss", str(t0), "-t", str(t1 - t0)]
    cmd += ["-i", path, "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"]
    p = subprocess.run(cmd, capture_output=True)
    if p.returncode != 0:
        raise SystemExit(f"ffmpeg failed on {path}: {p.stderr.decode()[:200]}")
    return np.frombuffer(p.stdout, dtype=np.float32).copy()


def hp(x, fc):
    """High-pass with a raised-cosine ramp from 0.7*fc to fc (FFT, zero-phase)."""
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / SR)
    return np.fft.irfft(X * np.clip((f - fc * 0.7) / (fc * 0.3), 0, 1), len(x))


def presence(x, f0=800.0, db=6.0):
    """Gentle HF lift above f0 (ramps to +db at 4*f0), for dull in-car recordings."""
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / SR)
    with np.errstate(divide="ignore"):
        lift = np.clip(np.log2(np.maximum(f, 1) / f0), 0, 2) / 2
    return np.fft.irfft(X * 10 ** ((db * lift) / 20), len(x))


def speedup(x, factor):
    """Resample to `factor` times the speed (shortens, brightens)."""
    n = int(len(x) / factor)
    old = np.linspace(0, 1, len(x))
    return np.interp(np.linspace(0, 1, n), old, x).astype(np.float32)


def to_rms(x, dbfs):
    rms = np.sqrt((x ** 2).mean()) + 1e-12
    return (x / rms * 10 ** (dbfs / 20)).astype(np.float32)


def flatten(x, window_s=0.5, limit_db=3.0):
    """Divide out slow level wander (loops stay even), limited to +-limit_db."""
    w = max(1, int(window_s * SR))
    env = np.sqrt(np.convolve(x ** 2, np.ones(w) / w, mode="same")) + 1e-9
    med = np.median(env)
    g = np.clip(med / env, 10 ** (-limit_db / 20), 10 ** (limit_db / 20))
    return (x * g).astype(np.float32)


def make_loop(x, xf_s=0.15):
    """Equal-power crossfade of the tail into the head for a seamless loop."""
    n = int(xf_s * SR)
    fade_out = np.cos(np.linspace(0, np.pi / 2, n)) ** 2
    fade_in = np.sin(np.linspace(0, np.pi / 2, n)) ** 2
    y = x.copy()
    y[:n] = x[:n] * fade_in + x[-n:] * fade_out
    return y[:-n] if n else y


def softlimit(x, peak_db=-1.0):
    """Tame sparse peaks with tanh, renormalising to the incoming RMS (3 passes max)."""
    target = 10 ** (peak_db / 20)
    rms = np.sqrt((x ** 2).mean()) + 1e-12
    y = x
    for _ in range(3):
        if np.abs(y).max() <= target:
            break
        y = (np.tanh(y / target) * target).astype(np.float32)
        y *= rms / (np.sqrt((y ** 2).mean()) + 1e-12)
    return y.astype(np.float32)


def fade(x, ms_in, ms_out):
    n, m = int(ms_in * SR / 1000), int(ms_out * SR / 1000)
    y = x.copy()
    if n:
        y[:n] *= np.linspace(0, 1, n) ** 2
    if m:
        y[-m:] *= np.linspace(1, 0, m) ** 2
    return y


def write_wav(path, x):
    x = np.clip(x, -1, 1)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes((x * 32767).astype(np.int16).tobytes())


def synth_rumble(dur_s=4.0):
    """Underbody rumble: shaped noise with slow road-undulation wobble (licence-clean).

    The retail Rumble peaks around 600 Hz: flat down low (no sub-bass rise), a hump at
    500-700 Hz, cut above ~900 Hz, plus a slow amplitude wander like road undulation.
    """
    rng = np.random.default_rng(7)
    n = int(dur_s * SR)
    x = rng.standard_normal(n).astype(np.float32)
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(n, 1 / SR)
    low = f / (f + 80)  # kills the sub-bass, flat above ~300 Hz
    hump = 1 + 1.5 * np.exp(-0.5 * ((f - 580) / 240) ** 2)
    top = 1 / (1 + (f / 850) ** 4)
    y = np.fft.irfft(X * low * hump * top, n).astype(np.float32)
    t = np.arange(n) / SR
    wobble = 1 + 0.15 * np.sin(2 * np.pi * 0.35 * t) + 0.08 * np.sin(2 * np.pi * 0.9 * t + 1.3)
    return (y * wobble).astype(np.float32)


def air(x, f_lo=700.0, f_hi=4500.0, rel_db=-8.0, seed=3):
    """Mix shaped-noise top end under a dull in-car recording (flat f_lo-f_hi at rel_db
    under the recording's RMS), then the caller renormalises. Licence-clean."""
    rng = np.random.default_rng(seed)
    nz = rng.standard_normal(len(x)).astype(np.float32)
    X = np.fft.rfft(nz)
    f = np.fft.rfftfreq(len(x), 1 / SR)
    band = np.clip((f - f_lo * 0.7) / (f_lo * 0.3), 0, 1) / (1 + (f / f_hi) ** 4)
    nz = np.fft.irfft(X * band, len(x)).astype(np.float32)
    rec_rms = 20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-12)
    return (x + to_rms(nz, rec_rms + rel_db)).astype(np.float32)


def spectral_peak(x):
    n = 32768
    xw = x[: len(x) // n * n].reshape(-1, n)
    m = np.abs(np.fft.rfft(xw * np.hanning(n), axis=1)).mean(axis=0)
    f = np.fft.rfftfreq(n, 1 / SR)
    return f[m.argmax()]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True, help="dir with the HQ preview MP3s (<id>.mp3)")
    ap.add_argument("--out", required=True, help="sounds dir to write the WAVs to")
    args = ap.parse_args()

    for sid in SOURCES:
        if not os.path.exists(os.path.join(args.src, sid + ".mp3")):
            raise SystemExit(f"missing {sid}.mp3 in --src (downloads go in a fresh /tmp dir)")

    files = {}
    loops = [
        # (wav, src id, t0, t1, hp Hz, extra, target dBFS, xf s)
        ("roll_gravel", "251661", 3.0, 6.5, 60, {"presence": (900, -4.0)}, -12.0, 0.15),
        ("skid_gravel", "251662", 8.0, 11.0, 60,
         {"speed": 1.08, "presence": (2000, 5.0)}, -10.0, 0.15),
        ("roll_tarmac", "520999", 151.0, 154.5, 150,
         {"presence": (800, 6.0), "air": (700.0, 4500.0, -8.0)}, -15.0, 0.15),
        ("roll_snow", "190997", 96.0, 99.5, 120, {"presence": (600, -5.0)}, -13.0, 0.20),
        ("skid_snow", "190997", 96.0, 99.5, 120,
         {"speed": 1.15, "presence": (900, 5.0)}, -10.0, 0.20),
        ("wetness", "648786", 78.0, 80.0, 200, {"presence": (600, -6.0)}, -9.5, 0.20),
    ]
    for name, sid, t0, t1, hpfc, extra, target, xf in loops:
        x = load(args.src, sid, t0, t1)
        x = hp(x, hpfc)
        if "speed" in extra:
            x = speedup(x, extra["speed"])
        if "presence" in extra:
            x = presence(x, *extra["presence"])
        if "air" in extra:
            x = air(x, *extra["air"])
        x = to_rms(flatten(x), target)
        x = softlimit(make_loop(x, xf))
        files[name] = (x, target)

    x = to_rms(flatten(synth_rumble(3.2)), -10.0)
    files["rumble"] = (softlimit(make_loop(x, 0.30)), -10.0)

    # One-shots: (wav, src id, hit time, pre s, post s, hp Hz, fade-out ms, target dBFS).
    shots = [
        ("offroad1", "668552", 468.64, 0.03, 0.42, 150, 150, -14.0),
        ("offroad2", "668552", 630.35, 0.03, 0.40, 150, 150, -14.0),
        ("offroad3", "668552", 144.54, 0.03, 0.35, 150, 120, -14.0),
        ("offroad4", "705741", 54.75, 0.02, 0.30, 300, 120, -14.0),
        ("offroad5", "705741", 45.86, 0.02, 0.30, 300, 120, -14.0),
        ("offroad6", "169556", 0.05, 0.05, 0.45, 150, 150, -14.0),
        ("offroad7", "51762", 79.59, 0.03, 0.40, 150, 150, -14.0),
        ("grus01", "275727", 2.47, 0.01, 0.20, 800, 100, -18.0),
        ("grus02", "275727", 0.48, 0.01, 0.20, 800, 100, -18.0),
        ("grus03", "275727", 2.22, 0.01, 0.20, 800, 100, -18.0),
        ("grus04", "275727", 1.97, 0.01, 0.20, 800, 100, -18.0),
        ("grus05", "275727", 0.23, 0.01, 0.20, 800, 100, -18.0),
        ("grus06", "588590", 8.54, 0.01, 0.20, 800, 100, -18.0),
        ("grus07", "588590", 15.07, 0.01, 0.20, 800, 100, -18.0),
        ("grus08", "588590", 1.88, 0.01, 0.20, 800, 100, -18.0),
        ("grus09", "588590", 7.67, 0.01, 0.20, 800, 100, -18.0),
        ("grus10", "588590", 12.19, 0.01, 0.20, 800, 100, -18.0),
        ("grus11", "705741", 210.51, 0.01, 0.25, 500, 120, -18.0),
        ("grus12", "705741", 140.27, 0.01, 0.25, 500, 120, -18.0),
        ("grus13", "668552", 11.76, 0.01, 0.20, 800, 100, -18.0),
        ("grus14", "668552", 5.52, 0.01, 0.20, 800, 100, -18.0),
    ]
    for name, sid, t, pre, post, hpfc, fms, target in shots:
        x = load(args.src, sid, t - pre, t + post)
        x = fade(hp(x, hpfc), 3, fms)
        x = softlimit(to_rms(x, target))
        files[name] = (x, target)

    total = 0
    print(f"{'file':<14} {'dur':>6} {'RMS':>7} {'peak':>6} {'specpk':>7} {'bytes':>8}")
    for name, (x, target) in files.items():
        if name not in KEEP:
            continue
        path = os.path.join(args.out, name + ".wav")
        write_wav(path, x)
        size = os.path.getsize(path)
        total += size
        rms = 20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-12)
        assert abs(rms - target) < 0.6, (name, rms, target)
        print(f"{name:<14} {len(x)/SR:6.2f}s {rms:6.1f}d {np.abs(x).max():5.2f} "
              f"{spectral_peak(x):6.0f}Hz {size:8d}")
    print(f"total {total/1048576:.2f} MB in {len(files)} files")
    assert total < 3 * 1048576, total


if __name__ == "__main__":
    main()
