#!/usr/bin/env python3
"""A built-in car's engine loops: `build.py CAR OUT ESIM_REPO [--jobs N] [--mix-only] [--ship DIR]`.

Renders the exhaust at each rpm on and off load with engine-sim's exporter (our engine script, our pipes), makes the
induction noise and the valve gear's, and mixes them as heard outside and in the car: `OUT/{ext,int}_{on,off}_RPM.wav`. `--ship` also
encodes them into DIR, the car's `Engine/` folder.
"""
import argparse, glob, json, os, subprocess, warnings
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
import numpy as np
from scipy.io import wavfile
import engines, pipes, voice

warnings.filterwarnings("ignore", category=wavfile.WavFileWarning)
RATE = 44100
RPMS = list(range(1000, 8501, 500))
def render(car, load, rpm, out, repo):
    d = f"{out}/raw/{load}-{rpm}"
    subprocess.run(
        [f"{repo}/build/engine-sim-export", "--script", f"{out}/{car}.mr", "--es-dir", f"{repo}/es", "--out", d, "--clips", load,
         "--formats", "wav", "--wav-bits", "16", "--rpm-min", str(rpm), "--rpm-max", str(rpm + 500), "--rpm-step", "500",
         "--jobs", "1", "--loop-length", "3", "--settle", "1.0", "--seed", str(rpm)],
        check=True, capture_output=True, text=True)


def raw_loop(folder, on, rpm):
    """The exporter's pressure loop."""
    load = "onload" if on else "offload"
    base = rpm if (rpm - 1000) % 1000 == 0 else rpm - 500
    return wavfile.read(glob.glob(f"{folder}/{load}-{base}/*/wav/{load}_{rpm:05d}rpm.wav")[0])[1].astype(float)


def mix(car, on, rpm, out, values):
    ext, inside = voice.heard(car, on, rpm, voice.sources(car, on, rpm, raw_loop(f"{out}/raw", on, rpm)), values)
    # Louder with the revs, 5 dB a doubling; 6 dB under off load.
    level = 0.11 * (rpm / 4000) ** 0.8 * (1.0 if on else 0.5)
    for name, x in (("ext", ext), ("int", inside)):
        x = pipes.wander(x * level, voice.FIXED[car]["wander"], np.random.default_rng(rpm + on))
        wavfile.write(f"{out}/{name}_{'on' if on else 'off'}_{rpm}.wav", RATE, (np.tanh(x * 1.1) / 1.1 * 32767).astype(np.int16))


def ship(wav, folder):
    name = os.path.splitext(os.path.basename(wav))[0]
    # Bit-exact, so the same loops give the same files.
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
                    "-c:a", "libvorbis", "-q:a", "5", f"{folder}/{name}.ogg"], check=True)


def main():
    a = argparse.ArgumentParser()
    a.add_argument("car"), a.add_argument("out"), a.add_argument("repo")
    a.add_argument("--jobs", type=int, default=12), a.add_argument("--mix-only", action="store_true")
    a.add_argument("--voices", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "voices.json"))
    a.add_argument("--ship")
    a = a.parse_args()
    os.makedirs(a.out, exist_ok=True)
    if not a.mix_only:
        # A single sample: the exporter gives the pressure in the pipe, and the pipe is ours (`pipes.py`).
        wavfile.write(f"{a.out}/ir.wav", RATE, np.array([32767, 0, 0, 0], dtype=np.int16))
        open(f"{a.out}/{a.car}.mr", "w").write(engines.script(a.car, f"{a.out}/ir.wav", 0.01))
        jobs = [(load, rpm) for load in ("onload", "offload") for rpm in RPMS[::2]]
        with ThreadPoolExecutor(a.jobs) as pool:
            list(pool.map(lambda j: render(a.car, *j, a.out, a.repo), jobs))
    values = json.load(open(a.voices))[a.car]
    with ProcessPoolExecutor(a.jobs) as pool:
        list(pool.map(mix, *zip(*[(a.car, on, rpm, a.out, values) for on in (True, False) for rpm in RPMS])))
    if a.ship:
        os.makedirs(a.ship, exist_ok=True)
        with ThreadPoolExecutor(a.jobs) as pool:
            list(pool.map(lambda wav: ship(wav, a.ship), sorted(glob.glob(f"{a.out}/*_*_*.wav"))))
    print(a.car, "done")


if __name__ == "__main__":
    main()
