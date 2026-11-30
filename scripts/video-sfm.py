#!/usr/bin/env python3
"""Structure from motion of a reference onboard video (alignment v4, step 1).

    PY scripts/video-sfm.py frames VIDEO WORK T0 T1 [--fps 10]
    PY scripts/video-sfm.py sfm WORK [--overlap 20] [--mapper incremental|global]

PY is the align venv's python (~/rerbr-tracks/tools/align-venv: numpy, scipy, opencv-python-headless, pycolmap).
frames: decodes VIDEO from T0 to T1 seconds at --fps into WORK/images/tNNNNNN.jpg (name = video time in ms) and writes
        the mask of the overlays (the banner from row 644 down, the logo bottom left) as WORK/mask.png.
sfm:    SIFT features (one shared RADIAL camera: f, cx, cy, k1, k2, calibrated by the bundle adjustment), sequential
        matching with --overlap neighbours, then COLMAP's incremental mapper or GLOMAP (--mapper global). Writes
        WORK/sparse/N (one folder per model) and WORK/models.txt (images and points per model).
Local data only: nothing from the video is committed.
"""
import argparse, shutil, subprocess, sys
from pathlib import Path

import numpy as np


def frames(a):
    work = Path(a.work)
    img = work / "images"
    img.mkdir(parents=True, exist_ok=True)
    tmp = work / "decode"
    tmp.mkdir(exist_ok=True)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", str(a.t0), "-i", a.video, "-t", str(a.t1 - a.t0),
                    "-vf", f"fps={a.fps}", "-q:v", "2", str(tmp / "%06d.jpg")], check=True)
    for f in sorted(tmp.glob("*.jpg")):
        t = a.t0 + (int(f.stem) - 1) / a.fps
        f.rename(img / f"t{round(t * 1000):07d}.jpg")
    tmp.rmdir()
    import cv2
    mask = np.full((720, 1280), 255, np.uint8)
    mask[644:] = 0
    mask[585:, :185] = 0
    cv2.imwrite(str(work / "mask.png"), mask)


def lightglue(a, p, db, work, names):
    """ALIKED keypoints and LightGlue matches (GPU through torch when present) for the sequential pairs (each frame with
    the next --overlap and then 2^k frames ahead), written into a COLMAP database and verified there."""
    import os
    os.environ.setdefault("TORCH_ROCM_AOTRITON_ENABLE_EXPERIMENTAL", "1")  # flash attention on RDNA4: 15x faster LightGlue
    import cv2, torch
    from collections import deque
    from lightglue import ALIKED, LightGlue
    from lightglue.utils import rbd
    dev = "cuda" if torch.cuda.is_available() else "cpu"
    reader = p.ImageReaderOptions()
    reader.camera_model = "RADIAL"
    reader.camera_params = a.camera or "700,640,360,-0.215,0.04"
    p.Database.open(db).close()
    p.import_images(db, work / "images", camera_mode=p.CameraMode.SINGLE, image_names=names, options=reader)
    d = p.Database.open(db)
    ids = {im.name: im.image_id for im in d.read_all_images()}
    ext = ALIKED(max_num_keypoints=a.features, detection_threshold=0.005).eval().to(dev)
    lg = LightGlue(features="aliked", filter_threshold=0.1, mp=dev == "cuda").eval().to(dev)
    mask = cv2.imread(str(work / "mask.png"), cv2.IMREAD_GRAYSCALE) > 0
    ahead = list(range(1, a.overlap + 1)) + [2 ** k for k in range(10) if 2 ** k > a.overlap]
    keep = deque(maxlen=max(ahead))
    pairs = []
    with torch.inference_mode():
        for n, name in enumerate(names):
            img = cv2.cvtColor(cv2.imread(str(work / "images" / name)), cv2.COLOR_BGR2RGB)
            x = torch.from_numpy(img).permute(2, 0, 1).float().div(255).to(dev)
            f = ext.extract(x)
            kp = f["keypoints"][0].cpu().numpy()
            ok = mask[np.clip(kp[:, 1].round().astype(int), 0, 719), np.clip(kp[:, 0].round().astype(int), 0, 1279)]
            f = {k: v[:, torch.from_numpy(ok).to(dev)] if v.dim() > 1 and v.shape[1] == len(ok) else v for k, v in f.items()}
            d.write_keypoints(ids[name], (f["keypoints"][0].cpu().numpy() + 0.5).astype(np.float32))
            for back, (pname, pf) in enumerate(reversed(keep), 1):
                if back not in ahead:
                    continue
                m = rbd(lg({"image0": pf, "image1": f}))["matches"].cpu().numpy().astype(np.uint32)
                if len(m) >= 15:
                    d.write_matches(ids[pname], ids[name], m)
                    pairs.append(f"{pname} {name}")
            keep.append((name, f))
            if n % 100 == 0:
                print(f"{n}/{len(names)} {name} keypoints {ok.sum()}", flush=True)
    d.close()
    (work / "pairs-lg.txt").write_text("\n".join(pairs) + "\n")
    p.verify_matches(db, work / "pairs-lg.txt")


def sfm(a):
    import pycolmap as p
    work = Path(a.work)
    db = work / ("database.db" if a.matcher == "sift" else "database-lg.db")
    if db.exists() and not a.keep_db:
        sys.exit(f"{db} exists: use a new WORK or --keep-db")
    masks = work / "masks"
    masks.mkdir(exist_ok=True)
    names = sorted(f.name for f in (work / "images").glob("*.jpg"))
    for n in names:
        m = masks / f"{n}.png"
        if not m.exists():
            shutil.copyfile(work / "mask.png", m)
    if not a.keep_db and a.matcher == "lightglue":
        lightglue(a, p, db, work, names)
    elif not a.keep_db:
        reader = p.ImageReaderOptions()
        reader.camera_model = "RADIAL"
        reader.camera_params = "620,640,360,0,0"
        reader.mask_path = str(masks)
        ext = p.FeatureExtractionOptions()
        ext.sift.max_num_features = a.features
        ext.num_threads = a.threads
        p.extract_features(db, work / "images", image_names=names, camera_mode=p.CameraMode.SINGLE,
                           reader_options=reader, extraction_options=ext, device=p.Device.cpu)
        pair = p.SequentialPairingOptions()
        pair.overlap = a.overlap
        pair.quadratic_overlap = True
        match = p.FeatureMatchingOptions()
        match.num_threads = a.threads
        p.match_sequential(db, matching_options=match, pairing_options=pair, device=p.Device.cpu)
    out = work / a.out
    if out.exists():
        sys.exit(f"{out} exists: give a new --out")
    out.mkdir()
    if a.camera or a.model:  # a lens from an earlier run held fixed, or another camera model refined from a start
        d = p.Database.open(db)
        for cam in d.read_all_cameras():
            if a.model:
                cam.model = getattr(p.CameraModelId, a.model)
            cam.params = [float(v) for v in (a.camera or a.model_start).split(",")]
            cam.has_prior_focal_length = True
            d.update_camera(cam)
        d.close()
    if a.mapper == "global":
        opts = p.GlobalPipelineOptions()
        opts.num_threads = a.threads
        if a.camera:
            opts.mapper.bundle_adjustment.refine_focal_length = False
            opts.mapper.bundle_adjustment.refine_extra_params = False
        models = p.global_mapping(db, work / "images", out, opts)
    else:
        opts = p.IncrementalPipelineOptions()
        opts.num_threads = a.threads
        opts.extract_colors = False
        opts.ba_refine_principal_point = False
        opts.ba_global_frames_ratio = opts.ba_global_points_ratio = 1.3
        if a.range:
            t0, t1 = (float(v) for v in a.range.split(","))
            opts.image_names = [n for n in names if t0 <= int(n[1:8]) / 1000 <= t1]
        m = opts.mapper
        if a.camera and not a.model:
            opts.ba_refine_focal_length = opts.ba_refine_extra_params = False
            m.abs_pose_refine_focal_length = m.abs_pose_refine_extra_params = False
        # forward motion along a road: little parallax between neighbours
        m.init_min_tri_angle = 4.0
        m.init_min_num_inliers = 50
        m.init_max_forward_motion = 0.995
        m.abs_pose_min_num_inliers = 15
        m.abs_pose_min_inlier_ratio = 0.15
        m.ba_local_min_tri_angle = 2.0
        m.filter_min_tri_angle = 0.5
        opts.mapper = m
        models = p.incremental_mapping(db, work / "images", out, opts)
    with open(out / "models.txt", "w") as f:
        for i, r in models.items():
            ims = sorted(im.name for im in r.images.values())
            line = f"{i} images {len(ims)} points {len(r.points3D)} {ims[0]}..{ims[-1]} camera {r.cameras[1].params}"
            print(line)
            f.write(line + "\n")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    f = sub.add_parser("frames")
    f.add_argument("video"); f.add_argument("work"); f.add_argument("t0", type=float); f.add_argument("t1", type=float)
    f.add_argument("--fps", type=float, default=10)
    s = sub.add_parser("sfm")
    s.add_argument("work")
    s.add_argument("--overlap", type=int, default=20)
    s.add_argument("--features", type=int, default=4096)
    s.add_argument("--threads", type=int, default=8)
    s.add_argument("--mapper", choices=["incremental", "global"], default="incremental")
    s.add_argument("--keep-db", action="store_true", help="map again from WORK's features and matches")
    s.add_argument("--camera", help="f,cx,cy,k1,k2 held fixed (a lens calibrated on an earlier run)")
    s.add_argument("--out", default="sparse")
    s.add_argument("--model", help="camera model to map with, e.g. OPENCV_FISHEYE (refined; start from --model-start)")
    s.add_argument("--model-start", help="its starting parameters")
    s.add_argument("--range", help="T0,T1: map only the frames of these video seconds (a chunk)")
    s.add_argument("--matcher", choices=["sift", "lightglue"], default="sift")
    a = ap.parse_args()
    {"frames": frames, "sfm": sfm}[a.cmd](a)


if __name__ == "__main__":
    main()
