#!/usr/bin/env python3
"""The trial's loops for one car: `build.py CAR OUT ESIM_REPO [--jobs N] [--mix-only]`.

Renders the exhaust at each rpm on and off load with engine-sim's exporter (our engine script, our pipes), makes the
induction noise and the valve gear's, and mixes them as heard outside and in the car: `OUT/{ext,int}_{on,off}_RPM.wav`.
"""
import argparse, glob, os, subprocess, warnings
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from scipy.io import wavfile
import engines, intake, pipes

warnings.filterwarnings("ignore", category=wavfile.WavFileWarning)
RATE = 44100
RPMS = list(range(1000, 8501, 500))
# Steepening: the time a full-load crest gains in the pipe, s. Hiss: the exhaust jet's noise against its tone. Outside: the
# intake against the exhaust. Bright: `pipes.line`; wander: `pipes.wander`. In the car: exhaust, intake and valve gear, the shell's shelf (Hz), its boom (Hz).
MIX = {
    "golf": dict(steep=0.60e-3, hiss=1.0, bright=2200, wander=0.0035, ext=0.30, exhaust=1.0, intake=0.45, gear=0.08, shell=3400, boom=115),
    "a110": dict(steep=0.45e-3, hiss=0.80, bright=1300, wander=0.0045, ext=0.50, exhaust=0.8, intake=0.75, gear=0.06, shell=2600, boom=135),
}


def render(car, load, rpm, out, repo):
    d = f"{out}/raw/{load}-{rpm}"
    subprocess.run(
        [f"{repo}/build/engine-sim-export", "--script", f"{out}/{car}.mr", "--es-dir", f"{repo}/es", "--out", d, "--clips", load,
         "--formats", "wav", "--wav-bits", "16", "--rpm-min", str(rpm), "--rpm-max", str(rpm + 500), "--rpm-step", "500",
         "--jobs", "1", "--loop-length", "3", "--settle", "1.0", "--seed", str(rpm)],
        check=True, capture_output=True, text=True)


def rms(x):
    return np.sqrt(np.mean(x ** 2)) + 1e-9


def shape(x, curve):
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    return np.fft.irfft(np.fft.rfft(x) * curve(f), len(x))


def cabin(m, seed):
    """The shell and the bare cabin: a shelf above `shell`, the air's first mode, and a short dense room."""
    rng = np.random.default_rng(seed)
    taps = [(0, 1.0)] + [(rng.uniform(0.002, 0.022), 0.5 * rng.choice((-1, 1)) * 0.75 ** k) for k in range(9)]

    def curve(f):
        shelf = 0.12 + 0.88 / (1 + (f / m["shell"]) ** 2)
        boom = 1 + 1.1 / (1 + ((f - m["boom"]) / 35) ** 2)
        room = sum(g * np.exp(-2j * np.pi * f * t) for t, g in taps)
        return shelf * boom * room
    return curve


def gear_noise(rpm, n, cycles, car, rng):
    """The valve gear and timing drive: ticks at each valve's closing over a steady rustle."""
    f = np.fft.rfftfreq(n, 1 / RATE)
    phase = np.arange(n) / n * cycles
    env = 0.35 + sum(np.exp(-(((phase * 8 + k * 0.5) % 8) / 0.10)) * rng.uniform(0.6, 1.1) for k in range(16)) * 0.5
    body = np.fft.irfft(np.fft.rfft(rng.standard_normal(n)) * (f / 1800) ** 2 / (1 + (f / 1800) ** 2) / (1 + (f / 5200) ** 4), n)
    return env * body


def mix(car, load, rpm, out):
    m, on = MIX[car], load == "onload"
    path = glob.glob(f"{out}/raw/{load}-{rpm}/*/wav/{load}_{rpm:05d}rpm.wav")[0]
    raw = wavfile.read(path)[1].astype(float)
    cycles = int(round(len(raw) / RATE * rpm / 120))
    n = len(raw)
    f = np.fft.rfftfreq(n, 1 / RATE)
    rng = np.random.default_rng(rpm)
    raw /= np.percentile(np.abs(raw), 99.5)
    # A crest's height: with the charge, so with the load and somewhat with the revs.
    strength = (0.55 + 0.45 * min(rpm / 6000, 1.2)) * (1.0 if on else 0.35)
    x = pipes.steepen(raw, m["steep"] * strength)
    jet = np.fft.irfft(np.fft.rfft(rng.standard_normal(n)) * (f / 500) / (1 + (f / 500) ** 2) ** 0.5 / (1 + (f / 2600) ** 2), n)
    flow = np.abs(np.fft.irfft(np.fft.rfft(x) / (1 + 1j * f / 400), n)) ** 1.3
    x += m["hiss"] * (1.0 if on else 0.8) * jet / rms(jet) * (0.25 + flow / flow.mean()) / 1.25 * rms(x) * 0.6
    ex = np.fft.irfft(np.fft.rfft(x) * pipes.line(f, pipes.LINES[car], m["bright"]), n)
    ex /= rms(ex)
    take = intake.loop(car, rpm, cycles, rpm)
    take = np.interp(np.arange(n) / n, np.arange(len(take)) / len(take), take)
    # Off the throttle the plates are shut: the draw all but stops.
    take *= (1.0 if on else 0.12) / rms(take)
    ticks = gear_noise(rpm, n, cycles, car, rng)
    ticks /= rms(ticks)
    # Louder with the revs, 5 dB a doubling; off load under on by what the banks measured show (5 to 7 dB).
    level = 0.11 * (rpm / 4000) ** 0.8 * (1.0 if on else 0.5)
    ext = ex + m["ext"] * take + 0.02 * ticks
    curve = cabin(m, 7)
    inside = shape(m["exhaust"] * ex + m["intake"] * take, curve)
    inside = inside / rms(inside) + m["gear"] * ticks * (1 if on else 1.6)
    for name, x in (("ext", ext), ("int", inside)):
        x = pipes.wander(x / rms(x) * level, m["wander"], np.random.default_rng(rpm + on))
        wavfile.write(f"{out}/{name}_{'on' if on else 'off'}_{rpm}.wav", RATE, (np.tanh(x * 1.1) / 1.1 * 32767).astype(np.int16))


def main():
    a = argparse.ArgumentParser()
    a.add_argument("car"), a.add_argument("out"), a.add_argument("repo")
    a.add_argument("--jobs", type=int, default=12), a.add_argument("--mix-only", action="store_true")
    a = a.parse_args()
    os.makedirs(a.out, exist_ok=True)
    if not a.mix_only:
        # A single sample: the exporter gives the pressure in the pipe, and the pipe is ours (`pipes.py`).
        wavfile.write(f"{a.out}/ir.wav", RATE, np.array([32767, 0, 0, 0], dtype=np.int16))
        open(f"{a.out}/{a.car}.mr", "w").write(engines.script(a.car, f"{a.out}/ir.wav", 0.01))
        jobs = [(load, rpm) for load in ("onload", "offload") for rpm in RPMS[::2]]
        with ThreadPoolExecutor(a.jobs) as pool:
            list(pool.map(lambda j: render(a.car, *j, a.out, a.repo), jobs))
    for load in ("onload", "offload"):
        for rpm in RPMS:
            src = rpm if (rpm - 1000) % 1000 == 0 else rpm - 500
            if src != rpm:
                os.makedirs(f"{a.out}/raw/{load}-{rpm}", exist_ok=True)
                target = f"{a.out}/raw/{load}-{rpm}/x"
                if not os.path.lexists(target):
                    os.symlink(glob.glob(f"{a.out}/raw/{load}-{src}/*/")[0], target)
            mix(a.car, load, rpm, a.out)
    print(a.car, "done")


main()
