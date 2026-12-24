"""Record or check fixed-step NGP drives on the four Playground test courses."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "data/playground-ngp.json"
PACK = "VW_Golf_II_GTI_16V_GrpA_ngp6"
CHECKPOINT_FRAMES = 512
FRAME_MAGIC = b"RTF1"
FRAME = struct.Struct("<32sIIQ")  # rbr_recording::realtime::Logged
# Course, tyre, and number of full-throttle frames before braking.
COURSES = {
    "verification": ("tarmac", 0, 7800),
    "smooth": ("gravel", 4, 7800),
    "washboard": ("gravel", 4, 7800),
    "jumps": ("gravel", 4, 10300),
}
OPTIONS = [
    "--boot", "--live", "--physics", "ngp", "--btb", "41",
    "--weather", "0", "--wear", "new", "--wetness", "dry",
    "--rand-seed", "79", "--start-time", "12:00", "--auto-gears", "on",
    "--clutch-help", "on", "--gear-guard", "on", "--neutral-lock", "off",
    "--damage", "safe",
]


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def file_digest(path):
    return sha256(path.read_bytes())


def input_frames(throttle_frames):
    """RTF1 inputs at one period per frame, from a held launch to braking."""
    phases = [(5200, 0.7, 0.0, 1.0), (throttle_frames, 1.0, 0.0, 0.0), (3700, 0.0, 0.7, 0.0)]
    stream = bytearray(FRAME_MAGIC)
    for count, throttle, brake, handbrake in phases:
        # Input::to_bytes (INP2) for the controls before game processing.
        payload = struct.pack("<5fI4x4s", throttle, brake, handbrake, 0.0, 0.0, 0, b"INP2")
        stream += FRAME.pack(payload, 1, 0, 0) * count
    return bytes(stream)


def checkpoints(recorded, inputs):
    """Fingerprint every checked frame in consecutive blocks for useful failure locations."""
    if len(recorded) != len(inputs) or not recorded.startswith(FRAME_MAGIC):
        raise ValueError("the drive did not record every input frame")
    steps = 0
    for expected, actual in zip(
        FRAME.iter_unpack(inputs[len(FRAME_MAGIC):]),
        FRAME.iter_unpack(recorded[len(FRAME_MAGIC):]),
        strict=True,
    ):
        payload, periods, substeps, digest = actual
        if (payload, periods) != expected[:2] or digest == 0:
            raise ValueError("the recorded input or state digest is missing or different")
        steps += substeps
    if steps == 0:
        raise ValueError("the car did not step")
    block = CHECKPOINT_FRAMES * FRAME.size
    return {
        "steps": steps,
        "blocks": [
            sha256(recorded[start:start + block])
            for start in range(len(FRAME_MAGIC), len(recorded), block)
        ],
    }


def run(course, stage, physics, pack, model, directory, expected):
    surface, tyre, throttle_frames = COURSES[course]
    inputs = input_frames(throttle_frames)
    fixture = {
        "input_sha256": sha256(inputs),
        "stage_sha256": {
            ext: file_digest(stage.with_suffix(f".{ext}"))
            for ext in ("col", "trk", "dls", "lbs", "mat", "fnc", "ini")
        },
    }
    if expected is not None and fixture != expected["fixture"]:
        raise ValueError(f"{course} stage or inputs differ from the recording")
    input_path = directory / f"{course}.input"
    output = directory / f"{course}.rtf"
    input_path.write_bytes(inputs)
    command = [
        ROOT / "target/release/rbr-standalone", *OPTIONS,
        "--ngp-physics", physics, "--car-pack", pack, "--car-model", model,
        "--surface", surface, "--tyre", str(tyre), "--stage", stage,
        "--data", directory / "empty", "--frames", input_path, "--frames-out", output,
    ]
    env = os.environ.copy()
    for key in ("RBR_DATA_LAYERS", "RBR_DATA", "RBR_RSF", "RBR_PATCH"):
        env.pop(key, None)
    with (directory / f"{course}.log").open("w") as log:
        subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.DEVNULL, stderr=log, check=True)
    state = checkpoints(output.read_bytes(), inputs)
    if expected is not None and state != expected["state"]:
        for block, (actual, want) in enumerate(zip(state["blocks"], expected["state"]["blocks"])):
            if actual != want:
                first = block * CHECKPOINT_FRAMES
                last = min(first + CHECKPOINT_FRAMES, (len(inputs) - len(FRAME_MAGIC)) // FRAME.size) - 1
                raise ValueError(f"{course} diverged in frames {first}–{last}")
        raise ValueError(f"{course} finished with a different frame or step count")
    print(f"{course}: {state['steps']} steps, {len(state['blocks'])} checkpoints", flush=True)
    return {"fixture": fixture, "state": state}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "pack", type=Path, nargs="?",
        help=f"the {PACK} pack, unpacked or its zip (default: the zip in $RBR_RSF/rsfdata/cars)",
    )
    parser.add_argument("--record", type=Path, help="write a candidate baseline to a new file")
    args = parser.parse_args()
    saved = None if args.record else json.loads(BASELINE.read_text())
    physics = os.environ.get("RBR_NGP_PHYSICS")
    if not physics:
        parser.error("set RBR_NGP_PHYSICS to the NGP 7.4.778 physics.rbz")
    pack = args.pack
    if pack is None:
        if not os.environ.get("RBR_RSF"):
            parser.error("give the pack or set RBR_RSF to a RallySimFans install")
        pack = Path(os.environ["RBR_RSF"]) / f"rsfdata/cars/{PACK}.zip"
    try:
        physics, pack = (Path(path).resolve(strict=True) for path in (physics, pack))
    except OSError as error:
        parser.error(str(error))
    # The pack is physics only: the checks' car lends it our Golf's model.
    car = Path(subprocess.check_output([ROOT / "scripts/checks-car.sh"], text=True).strip())
    model = next((car / "Cars").glob("*/*.sgc"))
    if args.record and args.record.exists():
        parser.error(f"{args.record} already exists")
    cache = ROOT / "target/playground-tests"
    cache.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="ngp-", dir=cache))
    (directory / "empty").mkdir()
    if pack.is_file():
        try:
            with zipfile.ZipFile(pack) as archive:
                archive.extractall(directory / "pack")
        except zipfile.BadZipFile as error:
            parser.error(f"{pack}: {error}")
        pack = directory / "pack" / PACK
        if not pack.is_dir():
            parser.error(f"the zip holds no {PACK} folder")
    fixture = {
        "physics_sha256": file_digest(physics),
        "model_sha256": file_digest(model),
        "pack_sha256": {
            file.relative_to(pack).as_posix().lower(): file_digest(file)
            for file in sorted(pack.rglob("*"))
            if file.is_file() and file.suffix.lower() in (".lsp", ".ini")
        },
        "options": OPTIONS,
    }
    if saved is not None:
        changed = [key for key, value in fixture.items() if saved["fixture"].get(key) != value]
        if changed:
            parser.error(f"{', '.join(changed)} differ from {BASELINE.name}")
    subprocess.run(["cargo", "build", "--release", "--quiet", "-p", "rbr-standalone"], cwd=ROOT, check=True)
    def course_run(course):
        stage = Path(subprocess.check_output(
            [ROOT / "scripts/playground-stage.sh", course], text=True, cwd=ROOT
        ).strip())
        return run(course, stage, physics, pack, model, directory, saved["courses"][course] if saved else None)

    try:
        # The courses side by side; the first failure (in course order) is the one reported.
        with ThreadPoolExecutor(len(COURSES)) as pool:
            cases = dict(zip(COURSES, pool.map(course_run, COURSES)))
        if args.record:
            with args.record.open("x") as stream:
                json.dump({"fixture": fixture, "courses": cases}, stream, indent=2)
                stream.write("\n")
            print(f"Recorded candidate baseline in {args.record}")
        else:
            print("NGP Playground: PASS")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"NGP Playground: FAIL ({error}). See {directory}")
    shutil.rmtree(directory)


if __name__ == "__main__":
    main()
