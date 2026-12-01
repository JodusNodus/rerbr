#!/usr/bin/env python3
"""Pose-matched pairs of the reference onboard video and a build, with per-region numbers.

    PY scripts/video-match.py pair TRACK S... [--out DIR] [--refine]
    PY scripts/video-match.py sheet TRACK FROM TO [--every M] [--out FILE.jpg] [--refine]
    PY scripts/video-match.py score TRACK [--every M] [--from S --to S] [--out FILE.json] [--refine]
    PY scripts/video-match.py diff SCORE_A.json SCORE_B.json
    PY scripts/video-match.py ground          (once: the LiDAR ground grid along the stage, for the bank band)

PY is the align venv's python (~/rerbr-tracks/tools/align-venv: numpy, opencv); source scripts/dev-env.sh first (the
viewer needs RBR_DATA). TRACK is an installed track (a name under ~/.local/share/rerbr/tracks or a path): the full
TM_chevron or a piece (its tm-build.json `s_offset` and `origin` are applied; S is always the full stage's driveline s).

Pose: the video second for S comes from reference/alignment-dl.json (v3). The frame is undistorted with the lens
calibrated by alignment v4 (RADIAL f 679.3, k1 -0.2052, k2 0.0357; a pinhole of 86.6 deg horizontal FOV). The start
pose is the full stage's driveline at S, the eye 1.24 m over it, turned by the camera mount (MOUNT). It is refined by
analysis by synthesis against the build through the headless viewer's serve `camera` command (see refine()), scored
by the sky IoU, the road IoU (the video's road against ours) and the chamfer distance of the other edges. Refined
poses are kept per video second in reference/match-poses.json (map metres, so every build and piece reuses them); a
spot whose second has none takes the cached pose within SNAP metres and its second and s (so a change of the s frame,
v42's road line, reuses them); --refine searches again, `pair --unrefined` shows the start pose.

Regions (our geometry projected through the pose, the same masks on both pictures): road (the paved edges the PICC
road fit gives, analysis/road-fit/full-route-picc/road-fit.csv), verge 0-2 m and 2-6 m outside them, bank (ground from
2 to 15 m out that stands 0.75 m or more over the paved edge, from the LiDAR ground grid of `ground`), sky (the
video's sky mask) and canopy (the rest above the horizon). Per region and picture: mean luma, rel (luma over the
frame's), R/G, B/G, saturation; score and diff compare rel, never absolute luma (darker is not closer).
Local data only: no video frame, pose or score is committed.
"""
import argparse, functools, json, math, os, re, socket, subprocess, time
from pathlib import Path

import numpy as np

HOME = Path.home()
REF = HOME / "rerbr-tracks/spa-chevron/reference"
VIDEO = REF / "chevron-2024-onboard-720p.mp4"
ALIGN = REF / "alignment-dl.json"
POSES = REF / "match-poses.json"
GROUND = REF / "match-ground.npz"
ROADFIT = HOME / "rerbr-tracks/spa-chevron/analysis/road-fit/full-route-picc/road-fit.csv"
LIDAR = HOME / "rerbr-tracks/spa-chevron/sources/lidar"
TRACKS = HOME / ".local/share/rerbr/tracks"
FULL = TRACKS / "TM_chevron"
VIEWER = HOME / "worktrees/rerbr/staging-track-maker/target/release/viewer"
HEAVY = HOME / "rerbr-tracks/night-tools/heavy"
LOOK = ["--clouds", "heavy", "--clock", "14:00", "--enhance", "all,grass"]
LENS = dict(f=679.327, cx=640.0, cy=360.0, k1=-0.20516, k2=0.035733)
FOV = math.degrees(2 * math.atan(640 / LENS["f"]))
MOUNT = dict(eye=1.24, yaw=1.8, pitch=15.0, roll=0.7)  # pitch: SfM 15.4-16.5, the refinement 1 lower
W, H = 1280, 720
SW, SH = 640, 360  # search size
BANNER = 640  # undistorted rows from here down are the organiser's banner
REGIONS = ["road", "verge0-2", "verge2-6", "bank", "sky", "canopy"]


# ---------------------------------------------------------------- stage geometry

def driveline(folder):
    D = np.array([[float(v) for v in m.group(1).split(",")]
                  for l in open(Path(folder) / "driveline.ini") if (m := re.match(r"K\d+=(.*)", l))])
    return D[:, :3], D[:, 6]


class Track:
    """An installed track: its folder, map origin and s offset (a piece's driveline starts at 0)."""

    def __init__(self, name):
        self.dir = Path(name) if "/" in name else TRACKS / name
        tb = json.load(open(self.dir / "tm-build.json"))
        self.origin = np.array(tb["origin"], float)
        self.offset = float(tb.get("s_offset", 0.0))
        P, s = driveline(self.dir)
        self.range = (s[0] + self.offset + 10, s[-1] + self.offset - 10)
        self.name = self.dir.name


class Line:
    """The full stage's driveline in map metres (e, n, z) at 0.5 m, with the road's frame."""

    def __init__(self):
        P, s = driveline(FULL)
        o = np.array(json.load(open(FULL / "tm-build.json"))["origin"], float)
        self.s = np.arange(s[0], s[-1], 0.5)
        self.P = np.c_[[np.interp(self.s, s, P[:, k]) for k in range(3)]].T + [o[0], o[1], 0]

    def at(self, s):
        return np.array([np.interp(s, self.s, self.P[:, k]) for k in range(3)])

    def frame(self, s):
        """Point, unit tangent (3D, over +-8 m), unit right (flat), heading (rad, compass) and slope (rad) at s."""
        a, b = self.at(s - 8), self.at(s + 8)
        d = b - a
        head = math.atan2(d[0], d[1])
        slope = math.atan2(d[2], math.hypot(d[0], d[1]))
        right = np.array([math.cos(head), -math.sin(head), 0.0])
        return self.at(s), d / np.linalg.norm(d), right, head, slope


# ---------------------------------------------------------------- poses

def rot(yaw, pitch, roll):
    """World-from-camera rotation (columns: right, down, forward; world e, n, up) for a compass yaw, pitch up and
    roll (+ = right side down), radians."""
    f = np.array([math.sin(yaw) * math.cos(pitch), math.cos(yaw) * math.cos(pitch), math.sin(pitch)])
    r0 = np.array([math.cos(yaw), -math.sin(yaw), 0.0])
    d0 = np.cross(f, r0)
    r = math.cos(roll) * r0 + math.sin(roll) * d0
    d = np.cross(f, r)
    return np.c_[r, d, f]


def start_pose(line, s, d_along=0.0, d_lat=0.0, d_yaw=0.0, d_pitch=0.0):
    P, T, R, head, slope = line.frame(s + d_along)
    eye = P + d_lat * R + [0, 0, MOUNT["eye"]]
    return {"eye": eye.tolist(), "yaw": math.degrees(head) + MOUNT["yaw"] + d_yaw,
            "pitch": math.degrees(slope) + MOUNT["pitch"] + d_pitch, "roll": MOUNT["roll"]}


def pose_rot(p):
    return rot(math.radians(p["yaw"]), math.radians(p["pitch"]), math.radians(p["roll"]))


@functools.lru_cache(maxsize=1)
def alignment():
    return np.array(json.load(open(ALIGN))["map"])


def align_s(t):
    m = alignment()
    return float(np.interp(t, m[:, 0], m[:, 1]))


# A spot without a pose of its own takes a cached one this near (metres; half the sheets' 50 m step).
SNAP = 25.0


def video_time(s):
    m = alignment()
    i = int(np.searchsorted(m[:, 1], s))
    i = min(max(i, 1), len(m) - 1)
    (t0, s0), (t1, s1) = m[i - 1], m[i]
    return float(t0 if s1 == s0 else t0 + (t1 - t0) * (s - s0) / (s1 - s0))


def load_poses():
    return json.load(open(POSES)) if POSES.exists() else {}


def save_poses(p):
    tmp = POSES.with_suffix(".tmp")
    tmp.write_text(json.dumps(p, indent=0))
    tmp.replace(POSES)


# ---------------------------------------------------------------- pictures

_maps = None


def undistort(img):
    import cv2
    global _maps
    if _maps is None:
        K = np.array([[LENS["f"], 0, LENS["cx"]], [0, LENS["f"], LENS["cy"]], [0, 0, 1]])
        Kn = np.array([[LENS["f"], 0, 640], [0, LENS["f"], 360], [0, 0, 1]])
        _maps = cv2.initUndistortRectifyMap(K, np.array([LENS["k1"], LENS["k2"], 0, 0]), None, Kn, (W, H), cv2.CV_32FC1)
    return cv2.remap(img, _maps[0], _maps[1], cv2.INTER_LINEAR)


def valid_mask():
    """Undistorted pixels that are picture (not the banner, the logo or the black corners)."""
    import cv2
    m = np.full((H, W), 255, np.uint8)
    m[644:] = 0
    m[585:, :185] = 0
    m = undistort(m) > 128
    m[BANNER:] = False
    return cv2.erode(m.astype(np.uint8), np.ones((5, 5), np.uint8)) > 0


def video_frame(t, cache_dir):
    import cv2
    f = Path(cache_dir) / f"t{round(t * 1000):07d}.png"
    if not f.exists():
        f.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(VIDEO), "-ss", f"{t:.3f}", "-frames:v", "1", str(f)],
                       check=True)
    return undistort(cv2.imread(str(f)))


def sky_mask(img, valid):
    """Sky: pixels connected to the top of the picture that are smooth, unsaturated and at least 0.62 of the top
    rows' median luma (relative, so a dull video sky and a bright render sky both pass)."""
    import cv2
    hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV)
    g = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY).astype(np.float32)
    tex = cv2.blur(np.abs(cv2.Laplacian(cv2.GaussianBlur(g, (3, 3), 0), cv2.CV_32F)), (5, 5))
    h = img.shape[0] // 8
    top = np.median(g[:h][valid[:h]]) if valid[:h].any() else 255
    cand = ((g > 0.62 * top) & (hsv[..., 1] < 70) & (tex < 8) & valid).astype(np.uint8)
    cand = cv2.morphologyEx(cand, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    n, lab = cv2.connectedComponents(cand)
    h = max(3, img.shape[0] // 60)
    ids = np.unique(lab[:h][cand[:h] > 0])
    return np.isin(lab, ids[ids > 0])


def road_seg(img, valid):
    """The video's road: pixels near the colour (Lab) of a patch just above the banner in the middle (the car is on
    the road), connected to it. None when it leaks (into fields or walls of the same grey)."""
    import cv2
    h, w = img.shape[:2]
    k = h / H
    lab = cv2.cvtColor(cv2.GaussianBlur(img, (0, 0), 2 * k), cv2.COLOR_BGR2Lab).astype(np.float32)
    y0, y1, x0, x1 = int(595 * k), int(632 * k), int(540 * k), int(740 * k)
    seed = lab[y0:y1, x0:x1].reshape(-1, 3)
    mu = np.median(seed, 0)
    sd = np.percentile(np.abs(seed - mu), 80, axis=0) + [4, 2, 2]
    cand = ((np.sqrt((((lab - mu) / sd) ** 2).sum(-1)) < 2.2) & valid).astype(np.uint8)
    cand = cv2.morphologyEx(cand, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    n, l = cv2.connectedComponents(cand)
    ids = np.unique(l[y0:y1, x0:x1])
    r = np.isin(l, ids[ids > 0])
    r = cv2.morphologyEx(r.astype(np.uint8), cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8)) > 0
    if r[:int(400 * k)].mean() > 0.01 or r.mean() > 0.2:
        return None
    return r


def struct_edges(img, keep):
    import cv2
    g = cv2.GaussianBlur(cv2.cvtColor(img, cv2.COLOR_BGR2GRAY), (5, 5), 1.2)
    e = cv2.Canny(g, 40, 110) > 0
    return e & keep


def match_score(vid, ren, keep, vsky, vroad, rroad):
    """Sky IoU (video against render) + road IoU (the video's road against our road projected; 0 when the video's
    road leaks) - half the mean two-way chamfer distance of the edges off sky and road (truncated at 15 px, over 15).
    Returns (score, sky IoU, road IoU, chamfer px)."""
    import cv2
    rsky = sky_mask(ren, keep)
    union = (vsky | rsky).sum()
    iou = (vsky & rsky).sum() / union if union else 0.0
    riou = 0.0
    if vroad is not None:
        u = (vroad | rroad).sum()
        riou = (vroad & rroad).sum() / u if u else 0.0
    ev, er = struct_edges(vid, keep & ~vsky & ~rroad), struct_edges(ren, keep & ~rsky & ~rroad)
    ch = 15.0
    if ev.sum() >= 50 and er.sum() >= 50:
        dv = cv2.distanceTransform((~ev).astype(np.uint8), cv2.DIST_L2, 3)
        dr = cv2.distanceTransform((~er).astype(np.uint8), cv2.DIST_L2, 3)
        ch = 0.5 * (np.minimum(dv[er], 15).mean() + np.minimum(dr[ev], 15).mean())
    return float(iou + riou - 0.5 * ch / 15), float(iou), float(riou), float(ch)


# ---------------------------------------------------------------- the viewer

class Viewer:
    """The staging viewer headless with --serve, in its own capped scope (night-tools/heavy)."""

    def __init__(self, track, sock, extra=()):
        Path(sock).unlink(missing_ok=True)
        log = open(Path(sock).with_suffix(".log"), "w")
        self.proc = subprocess.Popen([str(HEAVY), os.environ.get("MATCH_MEM", "6G"), str(VIEWER), f"{track.dir}/track-1_M",
                                      "--serve", sock, "--headless", "--no-hud", "--no-sound", "--size", f"{W}x{H}",
                                      *LOOK, *extra], stdout=subprocess.DEVNULL, stderr=log)
        for _ in range(900):
            if self.proc.poll() is not None:
                raise SystemExit(f"viewer exited: see {Path(sock).with_suffix('.log')}")
            if Path(sock).exists():
                try:
                    self.s = socket.socket(socket.AF_UNIX)
                    self.s.connect(sock)
                    break
                except OSError:
                    pass
            time.sleep(0.5)
        else:
            raise SystemExit("viewer did not start")
        self.f = self.s.makefile("rw")
        self.track = track

    def __call__(self, **cmd):
        self.f.write(json.dumps(cmd) + "\n")
        self.f.flush()
        r = json.loads(self.f.readline())
        if not r.get("ok"):
            raise SystemExit(f"viewer: {r}")
        return r

    def render(self, pose, path, size, settle):
        """The build through a pose (map metres): camera in the track's frame, the roll applied to the picture."""
        import cv2
        e = np.array(pose["eye"])
        R = pose_rot(pose)
        f = R[:, 2]
        self(cmd="camera", eye=[e[0] - self.track.origin[0], e[2], e[1] - self.track.origin[1]],
             dir=[f[0], f[2], f[1]], fov=FOV)
        self(cmd="shot", path=str(path), settle=settle, size=list(size))
        img = cv2.imread(str(path))
        M = cv2.getRotationMatrix2D((size[0] / 2, size[1] / 2), pose["roll"], 1.0)
        return cv2.warpAffine(img, M, tuple(size), borderMode=cv2.BORDER_REPLICATE)

    def close(self):
        try:
            self(cmd="quit")
        except Exception:
            pass
        try:
            self.proc.wait(timeout=60)
        except subprocess.TimeoutExpired:
            self.proc.terminate()


# ---------------------------------------------------------------- refinement

BOUNDS = {"a": 12.0, "l": 2.0, "y": 3.0, "p": 1.5}
WIDE = 25.0  # along bound of the wide search
MARGIN = 0.03  # a wide result is kept only when it beats the +-12 m pose by this much
FINE = [("l", [-0.5, 0.5]), ("y", [-0.75, 0.75]), ("a", [-0.5, 0.5]), ("y", [-0.4, 0.4]), ("p", [-0.25, 0.25])]
NARROW = [("a", [-12, -8, -4, 4, 8, 12]), ("l", [-2, -1, 1, 2]), ("y", [-3, -1.5, 1.5, 3]), ("p", [-1, -0.5, 0.5, 1]),
          ("a", [-2, -1, 1, 2])] + FINE


def quality(x, score, along=BOUNDS["a"]):
    """`road`: the video's road was found and our road covers it (IoU 0.6+); `sky`: no road, but the skylines agree
    (sky IoU 0.6+); `weak` otherwise. `+bound` when an offset stopped at its bound."""
    q = "road" if score[2] >= 0.6 else "sky" if score[1] >= 0.6 else "weak"
    bounds = {**BOUNDS, "a": along}
    return q + ("+bound" if any(abs(x[c]) >= bounds[c] - 1e-6 for c in "alyp") else "")


def refine(view, line, s, vid, keep, vsky, vroad, tmp):
    """Coordinate search of the start pose's along, lateral, yaw and pitch offsets against the build, at the search
    size. First within BOUNDS (+-12 m along). A weak result keeps the start's along (the others searched again with
    along 0); otherwise a wide search (along +-24 m in 6 m steps, then fine) replaces it when it is not weak, beats it
    by MARGIN and did not stop at the wide bound (there it is a slope, not a match: s 2829 went to +24.5 m on the
    woods' silhouette with the road worse). Returns the pose record: offsets, scores (start, result, the +-12 m one), quality, along range."""
    import cv2
    small = lambda a: cv2.resize(a.astype(np.uint8), (SW, SH), interpolation=cv2.INTER_NEAREST) > 0
    vid_s = cv2.resize(vid, (SW, SH), interpolation=cv2.INTER_AREA)
    keep_s, vsky_s = small(keep), small(vsky)
    vroad_s = None if vroad is None else small(vroad)
    seen = {}

    def key(x):
        return tuple(round(x[c], 3) for c in "alyp")

    def score(x):
        if key(x) not in seen:
            pose = start_pose(line, s, x["a"], x["l"], x["y"], x["p"])
            ren = view.render(pose, tmp, (SW, SH), 1)
            seen[key(x)] = match_score(vid_s, ren, keep_s, vsky_s, vroad_s, road_mask(pose, (SW, SH)) & keep_s)
        return seen[key(x)][0]

    def search(x, plan, along):
        bounds = {**BOUNDS, "a": along}
        for c, steps in plan:
            best, bx = score(x), dict(x)
            for d in steps:
                y = {**x, c: x[c] + d}
                if abs(y[c]) <= bounds[c] and score(y) > best:
                    best, bx = score(y), y
            x = bx
        return x

    zero = {"a": 0.0, "l": 0.0, "y": 0.0, "p": 0.0}
    view.render(start_pose(line, s), tmp, (SW, SH), 4)  # stream the place in
    score(zero)
    x = narrow = search(zero, NARROW, BOUNDS["a"])
    q, rng = quality(x, seen[key(x)]), BOUNDS["a"]
    if q.startswith("weak"):
        x = search(zero, [(c, st) for c, st in NARROW if c != "a"], 0.0)
        q, rng = quality(x, seen[key(x)], 0.0), 0.0
    else:
        coarse = max(({**narrow, "a": float(a)} for a in range(-24, 25, 6)), key=score)
        wide = search(coarse, [("a", [-3, -1.5, 1.5, 3]), ("l", [-1, 1]), ("y", [-1.5, 1.5]), ("p", [-0.5, 0.5])] + FINE, WIDE)
        qw = quality(wide, seen[key(wide)], WIDE)
        if not qw.startswith("weak") and abs(wide["a"]) < WIDE - 1 and seen[key(wide)][0] >= seen[key(narrow)][0] + MARGIN:
            x, q, rng = wide, qw, WIDE
    r = lambda v: [round(float(u), 4) for u in v]
    return {"offsets": {k: float(v) for k, v in x.items()}, "along": float(x["a"]), "along_range": rng,
            "score_start": r(seen[key(zero)]), "score": r(seen[key(x)]), "quality": q,
            "narrow": {"offsets": {k: float(v) for k, v in narrow.items()}, "score": r(seen[key(narrow)])},
            "renders": len(seen)}


# ---------------------------------------------------------------- regions

_ground = None


def ground_grid():
    global _ground
    if _ground is None:
        if not GROUND.exists():
            raise SystemExit(f"{GROUND} missing: run `video-match.py ground` once")
        z = np.load(GROUND)
        _ground = (z["e0"].item(), z["n0"].item(), z["z"])
    return _ground


def ground_z(e, n):
    e0, n0, Z = ground_grid()
    i = np.clip(((np.asarray(e) - e0) / 0.5).astype(int), 0, Z.shape[0] - 1)
    j = np.clip(((np.asarray(n) - n0) / 0.5).astype(int), 0, Z.shape[1] - 1)
    return Z[i, j]


_road = None


def road_edges():
    """Stations of the PICC road fit: map point, left normal, and the paved edges' offsets along it (m; road-fit.csv's
    offsets are left of travel positive, so lo is the right edge)."""
    global _road
    if _road is None:
        rows = np.genfromtxt(ROADFIT, delimiter=",", names=True)
        P = np.c_[rows["x"], rows["y"]]
        T = np.c_[rows["tx"], rows["ty"]]
        N = np.c_[-T[:, 1], T[:, 0]]
        _road = (P, N, rows["fit_new_lo"], rows["fit_new_hi"])
    return _road


def stations(e):
    """The road fit's stations (2 m apart) from 10 m behind the nearest to the eye to 100 m ahead of it: one pass of
    the road, not another that comes near."""
    P = road_edges()[0]
    i = int(np.argmin(np.linalg.norm(P - e[:2], axis=1)))
    return np.arange(max(i - 5, 0), min(i + 51, len(P)))


def project(Q, e, R, scale=1.0):
    """Map points (n x 3) to pixels at scale x the full size; None for points less than 1 m ahead."""
    Xc = (np.asarray(Q, float) - e) @ R
    uv = np.c_[LENS["f"] * Xc[:, 0] / Xc[:, 2] + 640, LENS["f"] * Xc[:, 1] / Xc[:, 2] + 360] * scale
    return uv, Xc[:, 2]


def road_mask(pose, size):
    """Our road (the PICC fit's paved extents on the LiDAR ground) through the pose, at size."""
    import cv2
    P, N, lo, hi = road_edges()
    e, R = np.array(pose["eye"]), pose_rot(pose)
    ks = stations(e)
    L, Rr = P[ks] + lo[ks, None] * N[ks], P[ks] + hi[ks, None] * N[ks]
    uvl, zl = project(np.c_[L, ground_z(L[:, 0], L[:, 1])], e, R, size[0] / W)
    uvr, zr = project(np.c_[Rr, ground_z(Rr[:, 0], Rr[:, 1])], e, R, size[0] / W)
    m = np.zeros((size[1], size[0]), np.uint8)
    for k in range(len(ks) - 1):
        if min(zl[k], zl[k + 1], zr[k], zr[k + 1]) > 1:
            q = np.array([uvl[k], uvl[k + 1], uvr[k + 1], uvr[k]])
            cv2.fillConvexPoly(m, np.round(q * 4).astype(np.int32), 1, shift=2)
    return m > 0


def region_labels(pose, line, s):
    """Label picture (H x W, uint8 index into REGIONS + 1, 0 = none) of our geometry through the pose: ground cells
    0.5 m wide along stations every metre from 2 to 90 m ahead, painted far to near."""
    import cv2
    P, N, lo, hi = road_edges()
    e = np.array(pose["eye"])
    R = pose_rot(pose)
    ks = stations(e)
    lat_out = np.arange(0, 15.01, 0.5)
    lab = np.zeros((H, W), np.uint8)
    cells = []
    for side in (-1, 1):
        edge = np.where(side < 0, lo[ks], hi[ks])
        base = P[ks] + edge[:, None] * N[ks]
        zb = ground_z(base[:, 0], base[:, 1])
        for j in range(len(lat_out) - 1):
            a, b = lat_out[j], lat_out[j + 1]
            pa = base + side * a * N[ks]
            pb = base + side * b * N[ks]
            za, zbb = ground_z(pa[:, 0], pa[:, 1]), ground_z(pb[:, 0], pb[:, 1])
            if b <= 2:
                kind = np.full(len(ks), 2)
            elif b <= 6:
                kind = np.full(len(ks), 3)
            else:
                kind = np.zeros(len(ks), int)
            climb = (0.5 * (za + zbb) - zb) > 0.75
            kind = np.where((a >= 2) & climb, 4, kind)
            for k in range(len(ks) - 1):
                if kind[k]:
                    cells.append((kind[k], [[*pa[k], za[k]], [*pa[k + 1], za[k + 1]], [*pb[k + 1], zbb[k + 1]], [*pb[k], zbb[k]]]))
    left, right = P[ks] + lo[ks, None] * N[ks], P[ks] + hi[ks, None] * N[ks]
    zl, zr = ground_z(left[:, 0], left[:, 1]), ground_z(right[:, 0], right[:, 1])
    for k in range(len(ks) - 1):
        cells.append((1, [[*left[k], zl[k]], [*left[k + 1], zl[k + 1]], [*right[k + 1], zr[k + 1]], [*right[k], zr[k]]]))
    # project, far first
    proj = []
    for kind, Q in cells:
        Q = np.array(Q, float)
        Xc = (Q - e) @ R
        if (Xc[:, 2] < 1.0).any() or Xc[:, 2].mean() > 90:
            continue
        uv = np.c_[LENS["f"] * Xc[:, 0] / Xc[:, 2] + 640, LENS["f"] * Xc[:, 1] / Xc[:, 2] + 360]
        proj.append((Xc[:, 2].mean(), kind, uv))
    proj.sort(key=lambda x: -x[0])
    for _, kind, uv in proj:
        cv2.fillConvexPoly(lab, np.round(uv * 4).astype(np.int32), int(kind), lineType=cv2.LINE_8, shift=2)
    return lab


def horizon_mask(pose):
    """Pixels above the level horizon."""
    R = pose_rot(pose)
    v, u = np.mgrid[0:H, 0:W]
    rays = np.stack([(u - 640) / LENS["f"], (v - 360) / LENS["f"], np.ones_like(u, float)], -1)
    up = rays @ R.T[:, 2]  # world z of each ray
    return up > 0


def region_masks(pose, line, s, vsky, valid):
    lab = region_labels(pose, line, s)
    above = horizon_mask(pose)
    out = {}
    for i, r in enumerate(REGIONS[:4], 1):
        out[r] = (lab == i) & valid & ~vsky
    out["sky"] = vsky & valid
    out["canopy"] = above & valid & ~vsky & (lab == 0)
    return out


def stats(img, m, valid):
    """Mean luma, luma over the whole picture's (`rel`: brightness against the rest of the frame, which a global
    darkening does not change), R/G, B/G and HSV saturation of the region."""
    import cv2
    if m.sum() < 200:
        return None
    px = img[m].astype(np.float64)
    b, g, r = px[:, 0].mean(), px[:, 1].mean(), px[:, 2].mean()
    hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV)
    luma = 0.299 * r + 0.587 * g + 0.114 * b
    whole = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)[valid].mean()
    return {"luma": round(luma, 2), "rel": round(luma / max(whole, 1e-6), 4), "r_g": round(r / max(g, 1e-6), 4),
            "b_g": round(b / max(g, 1e-6), 4), "sat": round(hsv[..., 1][m].mean() / 255, 4), "px": int(m.sum())}


# ---------------------------------------------------------------- one spot

class Session:
    def __init__(self, track, work, refine_all=False, unrefined=False):
        self.track = Track(track)
        self.line = Line()
        self.work = Path(work)
        self.work.mkdir(parents=True, exist_ok=True)
        self.poses = load_poses()
        self.refine_all = refine_all
        self.unrefined = unrefined
        self.view = None
        self.valid = valid_mask()

    def viewer(self):
        if self.view is None:
            self.view = Viewer(self.track, str(self.work / f"viewer-{os.getpid()}.sock"))
        return self.view

    def spot(self, s, size=(W, H)):
        """Video frame, render, pose and region table at full-stage s."""
        import cv2
        t = video_time(s)
        if not self.refine_all and f"{t:.2f}" not in self.poses:
            d, k = min(((abs(align_s(float(k)) - s), float(k)) for k in self.poses), default=(math.inf, t))
            if d <= SNAP:
                t, s = k, align_s(k)
        key = f"{t:.2f}"
        vid = video_frame(t, REF / "match-frames")
        keep = self.valid
        vsky = sky_mask(vid, keep)
        vroad = road_seg(vid, keep)
        info = {"s": s, "t": round(t, 2), "track": self.track.name}
        if self.refine_all or key not in self.poses:
            started = time.time()
            rec = refine(self.viewer(), self.line, s, vid, keep, vsky, vroad, self.work / "search.png")
            x = rec["offsets"]
            self.poses[key] = {**start_pose(self.line, s, x["a"], x["l"], x["y"], x["p"]), "s": s, **rec,
                               "track": self.track.name}
            save_poses(self.poses)
            info["refine_s"] = round(time.time() - started, 1)
        p = self.poses[key]
        if self.unrefined:
            p = {**start_pose(self.line, s), "offsets": None, "score_start": p["score_start"], "score": p["score_start"]}
        ren = self.viewer().render(p, self.work / "render.png", size, 2)
        info.update({"quality": p.get("quality"), "along_range": p.get("along_range"), "offsets": p.get("offsets"), "score_start": p.get("score_start"), "score": p.get("score")})
        masks = region_masks(p, self.line, s, vsky, self.valid)
        info["regions"] = {r: {"video": stats(vid, m, self.valid), "render": stats(ren, m, self.valid)} for r, m in masks.items()}
        return vid, ren, masks, info

    def close(self):
        if self.view:
            self.view.close()


def outline(img, masks):
    import cv2
    col = {"road": (128, 128, 128), "verge0-2": (0, 255, 255), "verge2-6": (0, 160, 255), "bank": (255, 0, 255),
           "sky": (255, 200, 0), "canopy": (0, 200, 0)}
    out = img.copy()
    for r, m in masks.items():
        cs, _ = cv2.findContours(m.astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
        cv2.drawContours(out, cs, -1, col[r], 1)
    return out


def table(info):
    lines = [f"s {info['s']:.0f}  t {info['t']:.2f}  pose {info.get('quality')}  offsets {info.get('offsets')}  score start {info.get('score_start')} "
             f"refined {info.get('score')}"]
    lines.append(f"{'region':9s} {'luma v/r':>13s} {'rel v/r':>13s} {'R/G v/r':>13s} {'B/G v/r':>13s} {'sat v/r':>13s}")
    for r, d in info["regions"].items():
        v, x = d["video"], d["render"]
        if not v or not x:
            continue
        lines.append(f"{r:9s} {v['luma']:6.1f}/{x['luma']:6.1f} {v['rel']:6.3f}/{x['rel']:6.3f} {v['r_g']:6.3f}/{x['r_g']:6.3f} "
                     f"{v['b_g']:6.3f}/{x['b_g']:6.3f} {v['sat']:6.3f}/{x['sat']:6.3f}")
    return "\n".join(lines)


# ---------------------------------------------------------------- commands

def cmd_pair(a):
    import cv2
    out = Path(a.out or HOME / f"rerbr-tracks/spa-chevron/analysis/match/{Track(a.track).name}")
    out.mkdir(parents=True, exist_ok=True)
    ses = Session(a.track, out / ".work", a.refine, a.unrefined)
    try:
        for s in a.s:
            if not ses.track.range[0] <= s <= ses.track.range[1]:
                print(f"s {s:.0f}: off {ses.track.name} ({ses.track.range[0]:.0f}-{ses.track.range[1]:.0f})")
                continue
            t0 = time.time()
            vid, ren, masks, info = ses.spot(s)
            name = f"s{int(round(s)):05d}"
            crop = slice(0, BANNER)
            pair = np.concatenate([outline(vid, masks)[crop], ren[crop]], 1)
            cv2.putText(pair, f"video t {info['t']:.1f}", (10, 30), cv2.FONT_HERSHEY_SIMPLEX, 0.9, (255, 255, 255), 2)
            cv2.putText(pair, f"{ses.track.name} s {s:.0f}", (W + 10, 30), cv2.FONT_HERSHEY_SIMPLEX, 0.9, (255, 255, 255), 2)
            cv2.imwrite(str(out / f"{name}.jpg"), pair, [cv2.IMWRITE_JPEG_QUALITY, 88])
            blend = cv2.addWeighted(vid, 0.5, ren, 0.5, 0)[crop]
            cv2.imwrite(str(out / f"{name}-blend.jpg"), blend, [cv2.IMWRITE_JPEG_QUALITY, 88])
            from PIL import Image
            fr = [Image.fromarray(cv2.cvtColor(x[crop], cv2.COLOR_BGR2RGB)).resize((640, 324)) for x in (vid, ren)]
            fr[0].save(out / f"{name}-blink.gif", save_all=True, append_images=fr[1:], duration=600, loop=0)
            (out / f"{name}.json").write_text(json.dumps(info, indent=1))
            print(table(info))
            print(f"  {name}: {time.time() - t0:.1f} s -> {out / name}.jpg", flush=True)
    finally:
        ses.close()


def spots(a, track):
    lo = max(a.__dict__.get("from") or track.range[0], track.range[0])
    hi = min(a.to or track.range[1], track.range[1])
    first = math.ceil(lo / a.every) * a.every
    return [float(s) for s in np.arange(first, hi + 1e-9, a.every)]


def cmd_sheet(a):
    import cv2
    tr = Track(a.track)
    a.__dict__["from"] = a.frm
    out = Path(a.out or HOME / f"rerbr-tracks/spa-chevron/analysis/match/{tr.name}-sheet-{int(a.frm)}-{int(a.to)}.jpg")
    ses = Session(a.track, out.parent / ".work", a.refine)
    rows = []
    try:
        for s in spots(a, tr):
            vid, ren, masks, info = ses.spot(s, (W, H))
            row = np.concatenate([vid[:BANNER], ren[:BANNER]], 1)
            row = cv2.resize(row, (a.width, a.width // 4))
            cv2.putText(row, f"s {info['s']:.0f} t {info['t']:.1f} score {info['score'][0] if info['score'] else 0:.2f}",
                        (6, 20), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (255, 255, 0), 1)
            rows.append(row)
            print(f"s {info['s']:.0f}", flush=True)
    finally:
        ses.close()
    for p in range(0, len(rows), a.rows):
        dst = out if len(rows) <= a.rows else out.with_name(f"{out.stem}-{p // a.rows}{out.suffix}")
        cv2.imwrite(str(dst), np.concatenate(rows[p:p + a.rows], 0), [cv2.IMWRITE_JPEG_QUALITY, 85])
        print(dst)


def cmd_score(a):
    tr = Track(a.track)
    out = Path(a.out or HOME / f"rerbr-tracks/spa-chevron/analysis/match/score-{tr.name}.json")
    out.parent.mkdir(parents=True, exist_ok=True)
    ses = Session(a.track, out.parent / ".work", a.refine)
    res = {"track": tr.name, "dir": str(tr.dir), "every": a.every, "look": LOOK, "spots": []}
    t0 = time.time()
    try:
        for s in spots(a, tr):
            _, _, _, info = ses.spot(s)
            res["spots"].append(info)
            print(f"s {s:.0f} ({time.time() - t0:.0f} s)", flush=True)
            out.write_text(json.dumps(res))
    finally:
        ses.close()
    res["summary"] = summary(res)
    out.write_text(json.dumps(res))
    print_summary(res["summary"])
    print(out)


def gaps(spot):
    """Per region: |video - render| for luma (/255), R/G, B/G, saturation."""
    g = {}
    for r, d in spot["regions"].items():
        v, x = d["video"], d["render"]
        if v and x:
            g[r] = {"rel": abs(v["rel"] - x["rel"]), "r_g": abs(v["r_g"] - x["r_g"]),
                    "b_g": abs(v["b_g"] - x["b_g"]), "sat": abs(v["sat"] - x["sat"])}
    return g


def summary(res):
    acc = {}
    for sp in res["spots"]:
        for r, g in gaps(sp).items():
            for k, v in g.items():
                acc.setdefault(r, {}).setdefault(k, []).append(v)
    return {r: {k: round(float(np.median(v)), 4) for k, v in d.items()} | {"n": len(next(iter(d.values())))}
            for r, d in acc.items()}


def print_summary(sm):
    print(f"{'region':9s} {'|drel|':>8s} {'|dR/G|':>8s} {'|dB/G|':>8s} {'|dsat|':>8s}   (median over spots; rel = luma / frame luma)")
    for r in REGIONS:
        if r in sm:
            d = sm[r]
            print(f"{r:9s} {d['rel']:8.4f} {d['r_g']:8.4f} {d['b_g']:8.4f} {d['sat']:8.4f}   n {d['n']}")


def cmd_diff(a):
    A, B = json.load(open(a.a)), json.load(open(a.b))
    ok = lambda sp: not (a.confident and (sp.get("quality") or "weak").startswith("weak"))
    ga = {round(sp["s"]): gaps(sp) for sp in A["spots"] if ok(sp)}
    gb = {round(sp["s"]): gaps(sp) for sp in B["spots"] if ok(sp)}
    common = sorted(set(ga) & set(gb))
    print(f"{A['track']} -> {B['track']}: {len(common)} spots{' (road/sky poses only)' if a.confident else ''}; "
          f"gap to the video (- = B closer)")
    print(f"{'region':9s} {'stat':5s} {'median A':>9s} {'median B':>9s} {'closer':>7s} {'further':>8s}")
    moved = []
    for r in REGIONS:
        for k in ("rel", "r_g", "b_g", "sat"):
            pa = [ga[s][r][k] for s in common if r in ga[s] and r in gb[s]]
            pb = [gb[s][r][k] for s in common if r in ga[s] and r in gb[s]]
            if not pa:
                continue
            d = np.array(pb) - np.array(pa)
            tol = 0.01
            print(f"{r:9s} {k:5s} {np.median(pa):9.4f} {np.median(pb):9.4f} {(d < -tol).sum():7d} {(d > tol).sum():8d}")
            for s in common:
                if r in ga[s] and r in gb[s]:
                    moved.append((gb[s][r][k] - ga[s][r][k], s, r, k))
    moved.sort()
    print("most closer:  " + ", ".join(f"s{s} {r} {k} {v:+.3f}" for v, s, r, k in moved[:8]))
    print("most further: " + ", ".join(f"s{s} {r} {k} {v:+.3f}" for v, s, r, k in moved[::-1][:8]))


def cmd_ground(a):
    """The LiDAR ground returns within 25 m of the full driveline as a 0.5 m grid of their mean height (holes filled
    from the nearest cell)."""
    import laspy
    from scipy.ndimage import distance_transform_edt
    from scipy.spatial import cKDTree
    line = Line()
    tree = cKDTree(line.P[::4, :2])
    e0, n0 = math.floor(line.P[:, 0].min() - 30), math.floor(line.P[:, 1].min() - 30)  # whole metres: no cell straddles a tile
    ne, nn = int((line.P[:, 0].max() + 30 - e0) / 0.5) + 1, int((line.P[:, 1].max() + 30 - n0) / 0.5) + 1
    zs = np.full((ne, nn), np.nan, np.float32)
    tiles = {(int(e // 500) * 5, int(n // 500) * 5) for e, n in line.P[::20, :2]}
    tiles |= {(e + de, n + dn) for e, n in tiles for de in (-5, 0, 5) for dn in (-5, 0, 5)}
    for e, n in sorted(tiles):
        f = LIDAR / f"LIDAR_2021_2022_500mN{n:04d}E{e:04d}.laz"
        if not f.exists():
            continue
        las = laspy.read(f)
        g = np.asarray(las.classification) == 2
        xyz = np.c_[las.x, las.y, las.z][g]
        d, _ = tree.query(xyz[:, :2], distance_upper_bound=25)
        xyz = xyz[np.isfinite(d)]
        if not len(xyz):
            continue
        key = ((xyz[:, 0] - e0) / 0.5).astype(np.int64) * nn + ((xyz[:, 1] - n0) / 0.5).astype(np.int64)
        k, inv = np.unique(key, return_inverse=True)
        zs.ravel()[k] = np.bincount(inv, xyz[:, 2]) / np.bincount(inv)
        print(f.name, len(xyz), flush=True)
    hole = np.isnan(zs)
    idx = distance_transform_edt(hole, return_distances=False, return_indices=True)
    zs = zs[tuple(idx)]
    np.savez_compressed(GROUND, e0=float(e0), n0=float(n0), z=zs)
    print(GROUND, zs.shape, f"holes filled {hole.mean():.2f}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("pair")
    p.add_argument("track"); p.add_argument("s", nargs="+", type=float)
    p.add_argument("--out"); p.add_argument("--refine", action="store_true")
    p.add_argument("--unrefined", action="store_true", help="show the start pose (the comparison of the refinement)")
    h = sub.add_parser("sheet")
    h.add_argument("track"); h.add_argument("frm", type=float); h.add_argument("to", type=float)
    h.add_argument("--every", type=float, default=50); h.add_argument("--rows", type=int, default=8)
    h.add_argument("--width", type=int, default=960, help="row width (video and render side by side)")
    h.add_argument("--out"); h.add_argument("--refine", action="store_true")
    c = sub.add_parser("score")
    c.add_argument("track"); c.add_argument("--every", type=float, default=50)
    c.add_argument("--from", type=float); c.add_argument("--to", type=float)
    c.add_argument("--out"); c.add_argument("--refine", action="store_true")
    d = sub.add_parser("diff")
    d.add_argument("a"); d.add_argument("b")
    d.add_argument("--confident", action="store_true", help="only spots whose pose is road or sky, not weak")
    sub.add_parser("ground")
    a = ap.parse_args()
    {"pair": cmd_pair, "sheet": cmd_sheet, "score": cmd_score, "diff": cmd_diff, "ground": cmd_ground}[a.cmd](a)


if __name__ == "__main__":
    main()
