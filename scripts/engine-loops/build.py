#!/usr/bin/env python3
"""An engine's loops: `build.py FOLDER OUT ESIM_REPO [--jobs N] [--raw-only | --mix-only] [--ship DIR]`.

FOLDER has the engine's `engine.toml` and `voice.json` (`engines.py`). Renders the exhaust at each rpm on and off load with engine-sim's
exporter (our engine script, our pipes), makes the induction noise and the valve gear's, and mixes them as heard outside and in the
car: `OUT/{ext,int}_{on,off}_RPM.wav`. `--ship` also encodes them into DIR, the car's `Engine/` folder.
"""
import argparse, glob, os, subprocess, warnings
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
import numpy as np
from scipy.io import wavfile
import engines, pipes, voice

warnings.filterwarnings("ignore", category=wavfile.WavFileWarning)
RATE = 44100
TURN = 720  # points a cycle the loops are compared at


def render(car, load, rpm, out, repo):
    d = f"{out}/raw/{load}-{rpm}"
    subprocess.run(
        [f"{repo}/build/engine-sim-export", "--script", f"{out}/engine.mr", "--es-dir", f"{repo}/es", "--out", d, "--clips", load,
         "--formats", "wav", "--wav-bits", "16", "--rpm-min", str(rpm), "--rpm-max", str(rpm + 500), "--rpm-step", "500",
         "--jobs", "1", "--loop-length", str(car["loops"]["seconds"] + 0.4),
         "--settle", "3.0" if "turbo" in car["engine"] else "1.0", "--seed", str(rpm)],
        check=True, capture_output=True, text=True)


def raw_loop(folder, car, on, rpm):
    """The exporter's pressure as a loop of whole engine cycles (its own may end between two cylinders' firings)."""
    load = "onload" if on else "offload"
    base = rpm if (rpm - 1000) % 1000 == 0 else rpm - 500
    x = wavfile.read(glob.glob(f"{folder}/{load}-{base}/*/wav/{load}_{rpm:05d}rpm.wav")[0])[1].astype(float)
    n, fade = round(car["loops"]["seconds"] * RATE), round(0.04 * RATE)
    # Past the exporter's own seam, and its end over what comes before its start.
    start = fade
    w = 0.5 - 0.5 * np.cos(np.pi * (np.arange(fade) + 0.5) / fade)
    loop = x[start : start + n].copy()
    loop[-fade:] = loop[-fade:] * (1 - w) + x[start - fade : start] * w
    return loop


def mix(car, on, rpm, raw):
    """The loop outside and in the car, level."""
    return voice.heard(car, on, rpm, voice.sources(car, on, rpm, raw_loop(raw, car, on, rpm)), car["voice"])


def cycle(x, rpm):
    """The loop's mean engine cycle, `TURN` points."""
    cycles = len(x) * rpm / 120 / RATE
    assert abs(cycles - round(cycles)) < 1e-6, f"{rpm}: {cycles} cycles"
    at = np.arange(round(cycles) * TURN) / TURN / round(cycles) * len(x)
    y = np.interp(at, np.arange(len(x) + 1), np.append(x, x[0])).reshape(-1, TURN).mean(0)
    return y - y.mean()


def turned(x, rpm, like):
    """`x` started where its cycle best follows `like`'s, and how alike they are then (1: the same)."""
    y = cycle(x, rpm)
    match = np.fft.irfft(np.fft.rfft(y) * np.conj(np.fft.rfft(like)), TURN)
    k = int(match.argmax())
    late = k / TURN * 120 / rpm * RATE
    f = np.arange(len(x) // 2 + 1) / len(x)
    return np.fft.irfft(np.fft.rfft(x) * np.exp(2j * np.pi * f * late), len(x)), match[k] / np.sqrt((y @ y) * (like @ like))


def aligned(loops, rpms):
    """The loops of one view, `loops[on, rpm]`, all starting at the same crank angle as the ear has it: each as its
    neighbour below, the off-load ones as the on-load. Neighbours cross over in step then, and keep their level."""
    out, likeness = {}, []
    for on in (True, False):
        for i, rpm in enumerate(rpms):
            like = out[on, rpms[i - 1]] if on and i else out[True, rpm] if not on else loops[on, rpm]
            near = rpms[i - 1] if on and i else rpm
            out[on, rpm], alike = turned(loops[on, rpm], rpm, cycle(like, near))
            likeness.append(alike)
    n = len(rpms)
    print("  alike: neighbours", *(f"{x:.2f}" for x in likeness[1:n]), "| loads", *(f"{x:.2f}" for x in likeness[n:]))
    return out


def write(car, on, rpm, out, name, x):
    # Louder with the revs, 5 dB a doubling; 6 dB under off load.
    level = 0.11 * (rpm / 4000) ** 0.8 * (1.0 if on else 0.5)
    x = pipes.wander(x * level, car["cabin"]["wander"], np.random.default_rng(rpm + on), car["cabin"].get("wander_hz", 0))
    wavfile.write(f"{out}/{name}_{'on' if on else 'off'}_{rpm}.wav", RATE, (np.tanh(x * 1.1) / 1.1 * 32767).astype(np.int16))


def ship(wav, folder):
    name = os.path.splitext(os.path.basename(wav))[0]
    # Bit-exact, so the same loops give the same files.
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
                    "-c:a", "libvorbis", "-q:a", "5", f"{folder}/{name}.ogg"], check=True)


def main():
    a = argparse.ArgumentParser()
    a.add_argument("folder"), a.add_argument("out"), a.add_argument("repo")
    a.add_argument("--jobs", type=int, default=12), a.add_argument("--mix-only", action="store_true")
    a.add_argument("--ship"), a.add_argument("--raw-only", action="store_true")
    a = a.parse_args()
    car = engines.load(a.folder)
    rpms = car["loops"]["rpms"]
    os.makedirs(a.out, exist_ok=True)
    if not a.mix_only:
        # A single sample: the exporter gives the pressure in the pipe, and the pipe is ours (`pipes.py`).
        wavfile.write(f"{a.out}/ir.wav", RATE, np.array([32767, 0, 0, 0], dtype=np.int16))
        open(f"{a.out}/engine.mr", "w").write(engines.script(car, f"{a.out}/ir.wav", 0.01))
        jobs = [(load, rpm) for load in ("onload", "offload") for rpm in sorted({rpm // 1000 * 1000 for rpm in rpms})]
        with ThreadPoolExecutor(a.jobs) as pool:
            list(pool.map(lambda j: render(car, *j, a.out, a.repo), jobs))
    if a.raw_only:
        return
    with ProcessPoolExecutor(a.jobs) as pool:
        states = [(on, rpm) for on in (True, False) for rpm in rpms]
        heard = list(pool.map(mix, *zip(*[(car, on, rpm, f"{a.out}/raw") for on, rpm in states])))
        for i, name in enumerate(("ext", "int")):
            loops = aligned({state: x[i] for state, x in zip(states, heard)}, rpms)
            list(pool.map(write, *zip(*[(car, on, rpm, a.out, name, x) for (on, rpm), x in loops.items()])))
    if a.ship:
        os.makedirs(a.ship, exist_ok=True)
        for old in glob.glob(f"{a.ship}/*_*_*.ogg"):
            os.remove(old)
        with ThreadPoolExecutor(a.jobs) as pool:
            list(pool.map(lambda wav: ship(wav, a.ship), sorted(glob.glob(f"{a.out}/*_*_*.wav"))))
    print(car["name"], "done")


if __name__ == "__main__":
    main()
