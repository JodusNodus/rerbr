#!/usr/bin/env python3
"""Side-by-side sheets of a reference onboard video against a built stage, rendered from the same place.

    python3 -I scripts/video-compare.py STAGE ALIGNMENT-dl.json [--out DIR] [--at M... | --step M --to M]
                                       [--search M [--search-step M]] [--jobs N] [--height M --pitch DEG --fov DEG]
                                       [--camera-stage FULL_STAGE]

STAGE      an installed track folder (path, or a name under the launcher's tracks/ folder, e.g. TM_chevron).
ALIGNMENT  reference/alignment-dl.json (video second -> driveline s of the full stage); the video sits
           next to it, and frames/sNNNNN.jpg (scripts/video-frames.py) are reused when present, else
           ffmpeg extracts them. alignment.json (route metres) must NOT be passed here: the route falls
           up to ~37 m short of s late in the stage, so plain mode would put the camera ~22 m ahead of
           the video frame at 6.5 km. The dl file is `rbr-track-maker where --alignment` with --shift 0.
           A piece build is rendered with STAGE=the piece and --camera-stage=the full stage at the same s.
Each distance (--at, --step/--to) is a driveline s of the full stage; sheet names are dNNNNN = s, and the
label reads `NNNNN m (driveline s, stage NNNNN)`. The render is one `viewer --camera --screenshot`: the eye is on
the driveline point, HEIGHT above it, looking along its heading (and slope) tilted up by PITCH; the viewer's axes are
x, up, north = the driveline's x, z, y. The onboard camera sits tilted up about 16 deg (road vanishing point at y about
555 of 720 on the straights) with a horizontal FOV of about 100 deg (video-align.py); its bottom 72 rows are the
organiser's banner, so the sheets show rows 0-647 only. The video frame comes from `ffmpeg -i VIDEO -ss T`
(accurate seek after -i: -ss before -i seeks no differently with our ffmpeg, tested byte-identical,
so the old "+-50 m keyframe slop" was the route-vs-s mismatch above, not ffmpeg).
--search M renders the offsets -M..M (step --search-step) and keeps the one whose picture best matches the video frame
(normalised correlation of blurred gradient magnitude at 160x81); the offset chosen is reported in the label and
`compare.json`. The search is weak: the real trees and hedges are not where ours are, so peaks are flat (scores 0.1-0.25,
the chosen offset moves with the metric); trust it only where the peak stands well over its neighbours. Output (default ~/rerbr-tracks/spa-chevron/bake/compare/): dNNNNN.png sheets (video above, render
below), contact-NN.jpg pages, compare.json. Needs RBR_DATA (the viewer's; dev.env) and the release viewer. Local data
only: nothing here is committed.
"""
import argparse, json, math, os, re, subprocess, sys
from bisect import bisect_left
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
TRACKS = Path.home() / ".local/share/rerbr/tracks"
W, H, CROP = 1280, 720, 648  # render size; the banner starts at row 648 of the video


def driveline(path):
    rows = [[float(v) for v in m.group(1).split(",")] for l in open(path) if (m := re.match(r"K\d+=(.*)", l))]
    return np.array(rows)  # x, y, z(up), dx, dy, dz, s, 0


def camera(D, s, height, pitch):
    """viewer --camera value at driveline distance s: eye, forward (x, up, north)."""
    x, y, z = (np.interp(s, D[:, 6], D[:, i]) for i in range(3))
    # heading over +-10 m, from the points themselves (the stored direction is smoother than it needs to be)
    a, b = (np.array([np.interp(t, D[:, 6], D[:, i]) for i in range(3)]) for t in (s - 10, s + 10))
    d = b - a
    h = math.hypot(d[0], d[1])
    slope = math.atan2(d[2], h)
    yaw = math.atan2(d[0], d[1])
    el = slope + math.radians(pitch)
    f = (math.sin(yaw) * math.cos(el), math.sin(el), math.cos(yaw) * math.cos(el))
    return [x, z + height, y, *f]


def render(viewer, stage, cam, fov, out, clock, extra=()):
    if out.exists():
        return
    cmd = [str(viewer), f"{stage}/track-1_M", "--camera", ",".join(f"{v:.3f}" for v in cam), "--size", f"{W}x{H}",
           "--fov", f"{fov:g}", "--clock", clock, "--no-hud", "--screenshot", str(out), *extra]
    r = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, timeout=900)
    if r.returncode or not out.exists():
        sys.exit(f"viewer failed for {out.name}: {r.stderr[-400:]}")


def time_at(m, s):
    i = max(1, min(bisect_left([p[1] for p in m], s), len(m) - 1))
    (t0, s0), (t1, s1) = m[i - 1], m[i]
    return t0 if s1 == s0 else t0 + (t1 - t0) * (s - s0) / (s1 - s0)


def video_frame(al_path, al, s, out):
    if out.exists():
        return
    frames = al_path.parent / "frames" / f"s{int(s):05d}.jpg"
    if s == int(s) and frames.exists():
        out.write_bytes(frames.read_bytes())
        return
    # Accurate seek: -ss after -i decodes forward to the exact frame. (-ss before -i gives the same
    # bytes with this ffmpeg, but after -i is exact by construction.)
    subprocess.run(["ffmpeg", "-v", "error", "-i",
                    str(al_path.with_name(al["video"])), "-ss", f"{time_at(al['map'], s):.2f}",
                    "-frames:v", "1", "-q:v", "3", "-y", str(out)], check=True)


def signature(path):
    """Blurred gradient magnitude of the picture above the banner, 160x81, zero mean and unit norm."""
    g = Image.open(path).convert("L").crop((0, 0, W, CROP)).resize((160, 81), Image.BILINEAR).filter(ImageFilter.GaussianBlur(1))
    a = np.asarray(g, np.float32)
    m = np.hypot(*np.gradient(a))
    m -= m.mean()
    return m / (np.linalg.norm(m) + 1e-9)


def label(img, text):
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, 8 * len(text) + 12, 20), fill=(0, 0, 0))
    d.text((6, 4), text, fill=(255, 255, 255))


def sheet(video, rend, text, out):
    a = Image.open(video).convert("RGB").crop((0, 0, W, CROP))
    b = Image.open(rend).convert("RGB").crop((0, 0, W, CROP))
    label(a, f"video  {text}")
    label(b, f"render {text}")
    s = Image.new("RGB", (W, 2 * CROP + 4), (255, 255, 255))
    s.paste(a, (0, 0))
    s.paste(b, (0, CROP + 4))
    s.save(out)
    return s


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("stage"); ap.add_argument("alignment")
    ap.add_argument("--out", type=Path, default=Path.home() / "rerbr-tracks/spa-chevron/bake/compare")
    ap.add_argument("--at", type=float, nargs="*", default=[])
    ap.add_argument("--step", type=float, default=250); ap.add_argument("--to", type=float, default=13620)
    ap.add_argument("--search", type=float, default=0, help="offsets -M..M tried (m)")
    ap.add_argument("--search-step", type=float, default=10)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--height", type=float, default=1.2, help="eye above the road (m)")
    ap.add_argument("--pitch", type=float, default=16.5, help="camera tilt up from the road's slope (deg)")
    ap.add_argument("--fov", type=float, default=100, help="horizontal FOV (deg)")
    ap.add_argument("--clock", default="14:00")
    ap.add_argument("--enhance", default="all", help="the viewer's --enhance (lighting); the sky, clouds and weather\n"
                    "only draw under it (default all; '' for none)")
    ap.add_argument("--viewer-arg", action="append", default=[],
                    help="passed to the viewer, repeatable (e.g. --viewer-arg=--clouds --viewer-arg=heavy); renders are\n"
                    "cached by name in --out, so use a fresh --out when changing it")
    ap.add_argument("--viewer", type=Path, default=ROOT / "target/release/viewer")
    ap.add_argument("--camera-stage", default=None,
                    help="track folder whose driveline.ini gives the camera pose (default: STAGE); a piece build"
                    " is rendered with STAGE=the piece and --camera-stage=the full stage, so the pose (map"
                    " position, heading over +-10 m, slope) is the full stage's at the same s, translated into"
                    " the piece's frame by the two tm-build.json origins (the forward vector needs none). This"
                    " also fixes the piece ends, where the piece's own +-10 m heading window is clamped")
    ap.add_argument("--no-contact", action="store_true")
    a = ap.parse_args()

    stage = Path(a.stage)
    if not stage.is_dir():
        stage = TRACKS / a.stage
    if not (stage / "driveline.ini").exists():
        sys.exit(f"{a.stage}: no driveline.ini (give an installed track folder or its name under {TRACKS})")
    if not a.viewer.exists():
        sys.exit(f"{a.viewer}: no viewer (cargo build --release -p rbr-render, or --viewer)")
    if not os.environ.get("RBR_DATA"):
        sys.exit("RBR_DATA is not set (bash -c 'source scripts/dev-env.sh; python3 -I scripts/video-compare.py ...')")
    D = driveline(stage / "driveline.ini")
    cstage = Path(a.camera_stage) if a.camera_stage else stage
    if not cstage.is_dir():
        cstage = TRACKS / str(a.camera_stage)
    if cstage != stage and not (cstage / "driveline.ini").exists():
        sys.exit(f"{a.camera_stage}: no driveline.ini for --camera-stage")
    Dc = driveline(cstage / "driveline.ini") if cstage != stage else D
    # The camera is passed to the viewer in the RENDER stage's frame (its driveline's x, y). The two frames
    # differ only by their tm-build.json origins, so translate the full stage's eye into the piece's frame.
    def origin(p):
        return json.load(open(Path(p) / "tm-build.json"))["origin"]
    deye = [0.0, 0.0] if cstage == stage else [origin(cstage)[0] - origin(stage)[0],
                                               origin(cstage)[1] - origin(stage)[1]]
    al_path = Path(a.alignment)
    al = json.load(open(al_path))
    if "route" in str(al.get("distance", "")).lower() and "driveline" not in str(al.get("distance", "")).lower():
        print(f"warning: {al_path.name} looks like route metres, not driveline s; pass alignment-dl.json",
              file=sys.stderr)
    ds = a.at or [float(d) for d in range(0, int(a.to) + 1, int(a.step))]
    offs = [0.0]
    if a.search:
        k = int(a.search // a.search_step)
        offs = [i * a.search_step for i in range(-k, k + 1)]
    a.out.mkdir(parents=True, exist_ok=True)
    (a.out / "work").mkdir(exist_ok=True)
    smax = Dc[-1, 6]

    def one(d):
        name = f"{int(d):05d}"
        vf = a.out / "work" / f"v{name}.jpg"
        video_frame(al_path, al, d, vf)
        sv = signature(vf)
        scores = {}
        for o in offs:
            s = min(max(d + o, 0), smax)
            rf = a.out / "work" / f"r{name}{o:+.0f}.png"
            cam = camera(Dc, s, a.height, a.pitch)
            cam = [cam[0] + deye[0], cam[1], cam[2] + deye[1], *cam[3:]]
            render(a.viewer, stage, cam, a.fov, rf, a.clock, (["--enhance", a.enhance] if a.enhance else []) + a.viewer_arg)
            scores[o] = float((sv * signature(rf)).sum())
        best = max(scores, key=scores.get)
        rf = a.out / "work" / f"r{name}{best:+.0f}.png"
        text = f"{d:.0f} m (driveline s, stage {d - 50:.0f})" + (f"  offset {best:+.0f} m, score {scores[best]:.2f} (0 m: {scores[0.0]:.2f})" if a.search else "")
        thumb = sheet(vf, rf, text, a.out / f"d{name}.png")
        print(text, flush=True)
        return {"distance": d, "offset": best, "scores": {f"{o:+.0f}": round(v, 3) for o, v in scores.items()}}, thumb

    with ThreadPoolExecutor(a.jobs) as ex:
        results = list(ex.map(one, ds))
    json.dump({"stage": str(stage), "camera_stage": str(cstage), "alignment": str(al_path), "height": a.height, "pitch": a.pitch, "fov": a.fov, "clock": a.clock, "enhance": a.enhance, "viewer_args": a.viewer_arg,
               "frames": [r for r, _ in results]}, open(a.out / "compare.json", "w"), indent=1)
    if not a.no_contact:
        per, cols, cw = 16, 4, 400
        ch = round(cw * (2 * CROP + 4) / W)
        for p in range(0, len(results), per):
            chunk = results[p:p + per]
            page = Image.new("RGB", (cols * cw, ((len(chunk) + cols - 1) // cols) * ch), (255, 255, 255))
            for i, (r, t) in enumerate(chunk):
                page.paste(t.resize((cw - 2, ch - 2), Image.LANCZOS), ((i % cols) * cw, (i // cols) * ch))
            page.save(a.out / f"contact-{p // per + 1:02d}.jpg", quality=88)


main()
