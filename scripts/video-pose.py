#!/usr/bin/env python3
"""Per-frame camera poses of a reference onboard video on the stage (alignment v4, steps 2-4).

    PY scripts/video-pose.py lidar WORK STAGE_DIR S0 S1
    PY scripts/video-pose.py register WORK STAGE_DIR [--model N] [--prior alignment-dl.json]

PY is the align venv's python (numpy, scipy, opencv-python-headless, pycolmap, laspy[lazrs]). WORK is a
`video-sfm.py` folder; STAGE_DIR the installed stage (driveline.ini, tm-build.json `origin`); frames: driveline x east,
y north, z up (local metres; map e = origin e + x, n = origin n + y).
lidar:    the LiDAR returns (every class) within 45 m of the driveline from S0 to S1 into WORK/lidar.npz (local metres).
register: the SfM path onto the driveline (windowed similarity, monotone in s), refined against the LiDAR, into
          WORK/poses.json.
Local data only: nothing from the video is committed.
"""
import argparse, json, re
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

LIDAR = Path.home() / "rerbr-tracks/spa-chevron/sources/lidar"


def driveline(stage):
    D = np.array([[float(v) for v in m.group(1).split(",")]
                  for l in open(Path(stage) / "driveline.ini") if (m := re.match(r"K\d+=(.*)", l))])
    return D[:, :3], D[:, 6]


def origin(stage):
    return np.array(json.load(open(Path(stage) / "tm-build.json"))["origin"], float)


def lidar(a):
    import laspy
    P, s = driveline(a.stage)
    o = origin(a.stage)
    keep = (s >= a.s0 - 50) & (s <= a.s1 + 50)
    line = P[keep, :2] + o
    tree = cKDTree(line)
    tiles = {(int(e // 500) * 5, int(n // 500) * 5) for e, n in line}
    tiles |= {(e + de, n + dn) for e, n in tiles for de in (-5, 0, 5) for dn in (-5, 0, 5)}
    out = []
    for e, n in sorted(tiles):
        f = LIDAR / f"LIDAR_2021_2022_500mN{n:04d}E{e:04d}.laz"
        if not f.exists():
            continue
        las = laspy.read(f)
        xyz = np.c_[las.x, las.y, las.z]
        d, _ = tree.query(xyz[:, :2], distance_upper_bound=45)
        m = np.isfinite(d)
        if m.any():
            out.append(np.c_[xyz[m, 0] - o[0], xyz[m, 1] - o[1], xyz[m, 2], np.asarray(las.classification)[m],
                             np.asarray(las.intensity)[m]])
            print(f.name, m.sum())
    c = np.concatenate(out)
    np.savez_compressed(Path(a.work) / "lidar.npz", xyz=c[:, :3].astype(np.float64), cls=c[:, 3].astype(np.uint8),
                        intensity=c[:, 4].astype(np.uint16))


class Line:
    """The driveline as a dense 3D polyline (0.25 m), with the road's frame at each point."""

    def __init__(self, stage):
        P, s = driveline(stage)
        self.s = np.arange(s[0], s[-1], 0.25)
        self.P = np.c_[[np.interp(self.s, s, P[:, k]) for k in range(3)]].T
        T = np.gradient(self.P, axis=0)
        from scipy.ndimage import gaussian_filter1d
        T = gaussian_filter1d(T, 8, axis=0)
        self.T = T / np.linalg.norm(T, axis=1)[:, None]
        R = np.cross(self.T, [0, 0, 1.0])
        self.R = R / np.linalg.norm(R, axis=1)[:, None]
        self.U = np.cross(self.R, self.T)
        self.tree = cKDTree(self.P)

    def at(self, s):
        i = np.clip(np.round((np.asarray(s) - self.s[0]) / 0.25).astype(int), 0, len(self.s) - 1)
        return i

    def foot(self, X, s_near=None, reach=150.0):
        """Closest driveline index to each X (near s_near when given)."""
        if s_near is None:
            return self.tree.query(X)[1]
        out = np.empty(len(X), int)
        for k, (x, sn) in enumerate(zip(X, s_near)):
            lo, hi = self.at(sn - reach), self.at(sn + reach) + 1
            out[k] = lo + np.argmin(((self.P[lo:hi] - x) ** 2).sum(1))
        return out

    def basis(self, i):
        """World-from-car rotations in the camera's axis order (x right, y down, z forward)."""
        return np.stack([self.R[i], -self.U[i], self.T[i]], axis=-1)


def umeyama(X, Y, w):
    """Similarity (c, R, t) minimising sum w |c R X + t - Y|^2."""
    w = w / w.sum()
    mx, my = w @ X, w @ Y
    Xc, Yc = X - mx, Y - my
    S = (Yc * w[:, None]).T @ Xc
    U, D, Vt = np.linalg.svd(S)
    E = np.eye(3)
    E[2, 2] = np.sign(np.linalg.det(U @ Vt))
    R = U @ E @ Vt
    c = np.trace(np.diag(D) @ E) / (w @ (Xc ** 2).sum(1))
    return c, R, my - c * R @ mx


def load_model(work, n, sparse="sparse"):
    import pycolmap
    r = pycolmap.Reconstruction(str(Path(work) / sparse / str(n)))
    ims = []
    for im in r.images.values():
        if not im.has_pose:
            continue
        cfw = im.cam_from_world() if callable(im.cam_from_world) else im.cam_from_world
        Rcw = cfw.rotation.matrix()
        ims.append((int(im.name[1:8]) / 1000.0, -Rcw.T @ cfw.translation, Rcw.T, im.image_id))
    ims.sort(key=lambda x: x[0])
    t = np.array([x[0] for x in ims])
    C = np.array([x[1] for x in ims])
    Rwc = np.array([x[2] for x in ims])
    index = {x[3]: k for k, x in enumerate(ims)}
    pts, obs = [], []
    for p in r.points3D.values():
        ks = [index[e.image_id] for e in p.track.elements if e.image_id in index]
        if len(ks) >= 3 and p.error < 2.0:
            pts.append(p.xyz)
            obs.append(np.median(ks))
    cam = r.cameras[next(iter(r.cameras))]
    return t, C, Rwc, np.array(pts), np.array(obs), np.asarray(cam.params, float)


def blend(t, centres, sims, width):
    """Per-time similarity as a Gaussian-weighted blend over window similarities (scale, rotation, translation)."""
    out = []
    for ti in t:
        w = np.exp(-0.5 * ((ti - centres) / width) ** 2)
        w /= w.sum()
        c = w @ np.array([s[0] for s in sims])
        M = np.einsum("k,kij->ij", w, np.array([s[1] for s in sims]))
        U, _, Vt = np.linalg.svd(M)
        R = U @ np.diag([1, 1, np.linalg.det(U @ Vt)]) @ Vt
        tr = w @ np.array([s[2] for s in sims])
        out.append((c, R, tr))
    return out


def apply(sim, X):
    c, R, t = sim
    return c * X @ R.T + t


def heading_match(line, t, C, Rwc, s_prior, pitch_deg, reach, window):
    """s per frame by matching the SfM path's heading against distance to the driveline's: the car's up and forward
    from the cameras through the mount's pitch, arc length up to scale; a global search over start (s_prior +- reach)
    and scale, then per window (window s) a local search (+-25 m, scale +-12 %). Robust to the prior being tens of
    metres off, where a closest-point fit is not."""
    th = np.radians(pitch_deg)
    up = (Rwc @ np.array([0, -np.cos(th), np.sin(th)])).mean(0)
    up /= np.linalg.norm(up)
    fw = Rwc @ np.array([0, np.sin(th), np.cos(th)])
    e1 = np.cross(up, [1.0, 0, 0]) if abs(up[0]) < 0.9 else np.cross(up, [0, 1.0, 0])
    e1 /= np.linalg.norm(e1)
    e2 = np.cross(up, e1)
    psi = np.unwrap(np.arctan2(fw @ e2, fw @ e1))
    arc = np.r_[0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1))]
    # driveline heading (horizontal), unwrapped, 0.25 m grid; sign: SfM angle grows anticlockwise about up, compass
    # heading clockwise, so compare -psi with the heading in radians
    head = np.unwrap(np.arctan2(line.T[:, 0], line.T[:, 1]))

    def search(t_mask, starts, scales):
        best = (np.inf, None, None)
        a_ = arc[t_mask] - arc[t_mask][0]
        p_ = -psi[t_mask]
        for sc in scales:
            S = starts[:, None] + sc * a_[None, :]
            hl = np.interp(S, line.s, head)
            r = p_[None, :] - hl
            r -= np.median(r, axis=1, keepdims=True)
            c = np.median(np.abs(r), axis=1)
            j = int(np.argmin(c))
            if c[j] < best[0]:
                best = (c[j], starts[j], sc)
        return best

    total = s_prior[-1] - s_prior[0]
    sc0 = total / max(arc[-1], 1e-9)
    m = np.ones(len(t), bool)
    c, st, sc = search(m, np.arange(s_prior[0] - reach, s_prior[0] + reach, 1.0), sc0 * np.linspace(0.75, 1.3, 111))
    s_glob = st + sc * arc
    print(f"heading match: whole model start {st:.0f} (prior {s_prior[0]:.0f}), scale {sc:.4g}, median residual "
          f"{np.degrees(c):.2f} deg")
    out = np.zeros(len(t))
    wsum = np.zeros(len(t))
    for tc in np.arange(t[0], t[-1] + 1e-9, window / 3):
        mk = np.abs(t - tc) <= window / 2
        if mk.sum() < 20:
            continue
        k0 = np.argmax(mk)
        c, st, scw = search(mk, np.arange(s_glob[k0] - 25, s_glob[k0] + 25, 0.5), sc * np.linspace(0.88, 1.12, 49))
        w = np.exp(-0.5 * ((t[mk] - tc) / (window / 4)) ** 2)
        out[mk] += w * (st + scw * (arc[mk] - arc[k0]))
        wsum[mk] += w
    s_loc = np.where(wsum > 0, out / np.maximum(wsum, 1e-9), s_glob)
    return np.maximum.accumulate(s_loc)


DEPTH_MODEL = "depth-anything/Depth-Anything-V2-Metric-Outdoor-Small-hf"  # Small: Apache-2.0 (never the NC sizes)


def undistort_maps(cam):
    import cv2
    f, cx, cy, k1, k2 = cam[:5]
    K = np.array([[f, 0, cx], [0, f, cy], [0, 0, 1]])
    Kn = np.array([[f, 0, 640], [0, f, 360], [0, 0, 1]])
    return cv2.initUndistortRectifyMap(K, np.array([k1, k2, 0, 0]), None, Kn, (1280, 720), cv2.CV_32FC1)


def net_depth(work, times, cam):
    """Metric depth (m, Depth Anything V2 metric outdoor Small) of the undistorted frames at `times`, half size
    (360 x 640), cached in WORK/depth/tNNNNNNN.npy (float16)."""
    import os, cv2
    os.environ.setdefault("TORCH_ROCM_AOTRITON_ENABLE_EXPERIMENTAL", "1")
    out_dir = Path(work) / "depth"
    out_dir.mkdir(exist_ok=True)
    todo = [t for t in times if not (out_dir / f"t{round(t * 1000):07d}.npy").exists()]
    if todo:
        import torch
        from transformers import AutoImageProcessor, AutoModelForDepthEstimation
        dev = "cuda" if torch.cuda.is_available() else "cpu"
        proc = AutoImageProcessor.from_pretrained(DEPTH_MODEL)
        net = AutoModelForDepthEstimation.from_pretrained(DEPTH_MODEL).eval().to(dev)
        m1, m2 = undistort_maps(cam)
        for t in todo:
            name = f"t{round(t * 1000):07d}"
            img = cv2.cvtColor(cv2.remap(cv2.imread(str(Path(work) / "images" / f"{name}.jpg")), m1, m2, cv2.INTER_LINEAR),
                               cv2.COLOR_BGR2RGB)
            with torch.no_grad():
                d = net(**proc(images=img, return_tensors="pt").to(dev)).predicted_depth
                d = torch.nn.functional.interpolate(d[None], size=(360, 640), mode="bilinear", align_corners=False)[0, 0]
            np.save(out_dir / f"{name}.npy", d.cpu().numpy().astype(np.float16))
    return {t: np.load(out_dir / f"t{round(t * 1000):07d}.npy").astype(np.float32) for t in times}


def depth_check(a):
    """The network's depth against the LiDAR through the solved poses: LiDAR ground returns (and the road's: within
    3 m of the driveline) projected into each frame (nearest return per half-size pixel), network depth over LiDAR
    depth per distance band; median ratio and the spread (p25-p75)."""
    work = Path(a.work)
    reg = dict(np.load(work / a.poses))
    lid = np.load(work / "lidar.npz")
    line = Line(a.stage)
    g = lid["xyz"][lid["cls"] == 2]
    d, i = line.tree.query(g)
    road = np.abs(((g - line.P[i]) * line.R[i]).sum(1)) < 3
    t = reg["t"]
    times = [float(v) for v in np.arange(np.ceil(t[0]) + 0.5, t[-1], a.every)]
    depth = net_depth(work, times, reg["cam"])
    f = reg["cam"][0]
    bands = [(5, 10), (10, 20), (20, 40)]
    acc = {(kind, b): [] for kind in ("ground", "road") for b in bands}
    for tt in times:
        k = int(np.argmin(np.abs(t - tt)))
        Xc = (g - reg["X"][k]) @ reg["Rw"][k]
        z = Xc[:, 2]
        m = (z > 3) & (z < 45)
        u = np.round((f * Xc[m, 0] / z[m] + 640) / 2).astype(int)
        v = np.round((f * Xc[m, 1] / z[m] + 360) / 2).astype(int)
        ok = (u >= 0) & (u < 640) & (v >= 0) & (v < 318)  # above the banner
        zz, uu, vv, rr = z[m][ok], u[ok], v[ok], road[m][ok]
        order = np.argsort(zz)  # nearest return per pixel
        key = vv[order] * 640 + uu[order]
        _, first = np.unique(key, return_index=True)
        sel = order[first]
        ratio = depth[tt][vv[sel], uu[sel]] / zz[sel]
        for b in bands:
            inb = (zz[sel] >= b[0]) & (zz[sel] < b[1])
            acc[("ground", b)].append(ratio[inb & ~rr[sel]])
            acc[("road", b)].append(ratio[inb & rr[sel]])
    print(f"{len(times)} frames, network depth / LiDAR depth: median (p25-p75), pixels")
    for (kind, b), v in acc.items():
        x = np.concatenate(v)
        per = np.array([np.median(y) for y in v if len(y) > 20])
        if len(x) and len(per):
            print(f"  {kind:6s} {b[0]:2d}-{b[1]:2d} m: {np.median(x):.3f} ({np.percentile(x, 25):.3f}-{np.percentile(x, 75):.3f}), "
                  f"n {len(x)}; per-frame median spread p10-p90 {np.percentile(per, 10):.3f}-{np.percentile(per, 90):.3f}")


def plane_flow(work, t, C, Rwc, cam, pitch_deg, eye):
    """Metric speed from the road ahead, independent of the driveline: LK tracks in the road window of the undistorted
    frame (rows 470-625, columns 380-900) between consecutive frames; with the frames' rotation from the SfM and the
    road's normal from the mount, the plane-induced motion gives t / eye height (linear least squares, Cauchy weights).
    Returns metres per SfM unit per frame (NaN where the road gives too few tracks)."""
    import cv2
    f, cx, cy, k1, k2 = cam[:5]
    K = np.array([[f, 0, cx], [0, f, cy], [0, 0, 1]])
    Kn = np.array([[f, 0, 640], [0, f, 360], [0, 0, 1]])
    m1, m2 = cv2.initUndistortRectifyMap(K, np.array([k1, k2, 0, 0]), None, Kn, (1280, 720), cv2.CV_32FC1)
    th = np.radians(pitch_deg)
    n = np.array([0, np.cos(th), -np.sin(th)])
    roi = np.zeros((720, 1280), np.uint8)
    roi[470:625, 380:900] = 255

    def load(k):
        return cv2.cvtColor(cv2.remap(cv2.imread(str(Path(work) / "images" / f"t{round(t[k] * 1000):07d}.jpg")), m1, m2,
                                      cv2.INTER_LINEAR), cv2.COLOR_BGR2GRAY)

    out = np.full(len(t), np.nan)
    b = load(0)
    for k in range(len(t) - 1):
        a_, b = b, load(k + 1)
        p0 = cv2.goodFeaturesToTrack(a_, 400, 0.005, 6, mask=roi)
        if p0 is None or len(p0) < 20:
            continue
        p1, st, _ = cv2.calcOpticalFlowPyrLK(a_, b, p0, None, winSize=(31, 31), maxLevel=4)
        pb, stb, _ = cv2.calcOpticalFlowPyrLK(b, a_, p1, None, winSize=(31, 31), maxLevel=4)
        good = (st[:, 0] == 1) & (stb[:, 0] == 1) & (np.linalg.norm(pb - p0, axis=2)[:, 0] < 1.0)
        x1 = np.c_[(p0[good, 0] - [640, 360]) / f, np.ones(good.sum())]
        x2 = np.c_[(p1[good, 0] - [640, 360]) / f, np.ones(good.sum())]
        bb = x1 @ n
        keep = bb > 0.02
        if keep.sum() < 15:
            continue
        x1, x2, bb = x1[keep], x2[keep], bb[keep]
        R21 = Rwc[k + 1].T @ Rwc[k]
        Xs = np.zeros((len(x2), 3, 3))
        Xs[:, 0, 1], Xs[:, 0, 2], Xs[:, 1, 0] = -x2[:, 2], x2[:, 1], x2[:, 2]
        Xs[:, 1, 2], Xs[:, 2, 0], Xs[:, 2, 1] = -x2[:, 0], -x2[:, 1], x2[:, 0]
        A = (Xs[:, :2] * bb[:, None, None]).reshape(-1, 3)
        B = -np.einsum("kij,kj->ki", Xs[:, :2], x1 @ R21.T).reshape(-1)
        w = np.ones(len(B))
        for it in range(10):
            u = np.linalg.lstsq(A * w[:, None], B * w, rcond=None)[0]
            rr = np.linalg.norm((A @ u - B).reshape(-1, 2), axis=1)
            w = np.repeat(1 / (1 + (rr / (1.5 * np.median(rr) + 1e-9)) ** 2), 2)
        sfm = np.linalg.norm(C[k + 1] - C[k])
        d = Rwc[k + 1].T @ (C[k + 1] - C[k])
        if sfm > 0 and abs(u @ d) > 0.98 * np.linalg.norm(u) * np.linalg.norm(d):
            out[k] = np.linalg.norm(u) * eye / sfm
    return out


def register(a):
    work = Path(a.work)
    line = Line(a.stage)
    t, C, Rwc, pts, obs, cam = load_model(work, a.model, a.sparse)
    prior = np.array(json.load(open(a.prior))["map"])
    s0 = np.interp(t, prior[:, 0], prior[:, 1])
    if a.flow_scale:  # the SfM path made metric frame by frame from the road's motion (no driveline)
        cache = work / f"planeflow-{a.sparse}-{a.model}.npy"
        if cache.exists():
            r = np.load(cache)
        else:
            r = plane_flow(work, t, C, Rwc, cam, a.mount_pitch, 1.0)
            np.save(cache, r)
        from scipy.ndimage import median_filter
        ok = np.isfinite(r)
        rr = np.interp(np.arange(len(t)), np.where(ok)[0], r[ok])
        rr = median_filter(rr, int(a.flow_smooth * 10) | 1, mode="nearest")
        print(f"road-flow scale: {ok.mean() * 100:.0f} % of frames, metres per SfM unit (eye 1) from {rr.min():.1f} to {rr.max():.1f}")
        k_obs = np.clip(np.round(obs).astype(int), 0, len(t) - 1)
        Cn = np.r_[[C[0]], C[0] + np.cumsum(rr[:-1, None] * np.diff(C, axis=0), axis=0)]
        pts = Cn[k_obs] + rr[k_obs, None] * (pts - C[k_obs])
        C = Cn
    if a.heading_match:
        s0 = heading_match(line, t, C, Rwc, s0, a.mount_pitch, a.reach, a.match_window)
    print(f"model {a.model}: {len(t)} frames {t[0]:.1f}-{t[-1]:.1f} s, {len(pts)} points, camera {np.round(cam, 4)}")
    H = a.height
    width = a.window / 2
    centres = np.arange(t[0], t[-1] + 1e-9, a.step)
    L = a.axis_len

    def fit(tc, sim_w, feet, mount):
        """One window: positions to the curve (closest points, searched near the last feet), and with a mount the
        cameras' axes to the road's frame times the mount."""
        w = np.exp(-0.5 * ((t - tc) / width) ** 2)
        k = w > 0.01
        ik = feet[k]
        for it in range(25):
            X = apply(sim_w, C[k])
            ik = line.foot(X, line.s[ik], reach=40)
            src, dst, ww = [C[k]], [line.P[ik] + H * line.U[ik]], [w[k]]
            if mount is not None:
                axes = line.basis(ik) @ mount
                src += [C[k] + L / sim_w[0] * Rwc[k][:, :, j] for j in (1, 2)]
                dst += [line.P[ik] + H * line.U[ik] + L * axes[:, :, j] for j in (1, 2)]
                ww += [a.axis_weight * w[k]] * 2
            sim_w = umeyama(np.concatenate(src), np.concatenate(dst), np.concatenate(ww))
        out = feet.copy()
        out[k] = ik
        return sim_w, out, w

    # 1. each window from the prior's s, positions only
    feet0 = line.at(s0)
    pass1 = []
    for tc in centres:
        w = np.exp(-0.5 * ((t - tc) / width) ** 2)
        k = w > 0.01
        init = umeyama(C[k], line.P[feet0[k]] + H * line.U[feet0[k]], w[k])
        pass1.append(fit(tc, init, feet0, None))
    # 2. the camera mount in the car's frame (one for the whole model)
    acc = np.zeros((3, 3))
    for sim_w, feet, w in pass1:
        k = w > 0.3
        B = line.basis(feet[k])
        acc += np.einsum("k,kji,kjl->il", w[k], B, np.einsum("ij,kjl->kil", sim_w[1], Rwc[k]))
    U_, _, Vt = np.linalg.svd(acc)
    mount = U_ @ Vt
    # 3. windows again with the axes
    sims = []
    for tc, (sim_w, feet, w) in zip(centres, pass1):
        sims.append(fit(tc, sim_w, feet, mount)[0])
    i = feet0
    per = blend(t, centres, sims, width / 2)
    X = np.array([apply(p, c[None])[0] for p, c in zip(per, C)])
    Rw = np.array([p[1] @ r for p, r in zip(per, Rwc)])
    i = line.foot(X, line.s[i], reach=60)
    np.savez(work / f"register-{a.sparse}-{a.model}.npz", t=t, X=X, Rw=Rw, s=line.s[i], C=C, Rwc=Rwc, pts=pts, obs=obs,
             pc=np.array([p[0] for p in per]), pR=np.array([p[1] for p in per]), pt=np.array([p[2] for p in per]),
             mount=mount, cam=cam)
    report(work, line, t, X, Rw, i, mount, a)


def normals(L, tree, q, k=12):
    """Unit normals of the LiDAR at points q (PCA of k neighbours) and the planarity (0 line/volume .. 1 plane)."""
    _, nb = tree.query(q, k)
    P = L[nb] - L[nb].mean(1, keepdims=True)
    ev, evec = np.linalg.eigh(np.einsum("kni,knj->kij", P, P))
    n = evec[:, :, 0]
    plan = (ev[:, 1] - ev[:, 0]) / np.maximum(ev[:, 2], 1e-9)
    return n, plan


def refine(a):
    """Windowed point-to-plane ICP of the registered SfM points to the LiDAR (similarity per window, blended)."""
    work = Path(a.work)
    reg = dict(np.load(work / f"register-{a.sparse}-{a.model}.npz"))
    lid = np.load(work / "lidar.npz")
    cls = lid["cls"]
    L = lid["xyz"][np.isin(cls, [int(c) for c in a.classes.split(",")]) if a.classes else cls != 9]
    line = Line(a.stage)
    if a.exclude_road:  # independent of our road: no LiDAR within this many metres of the driveline
        d, i = line.tree.query(L)
        lat = np.abs(((L - line.P[i]) * line.R[i]).sum(1))
        L = L[lat > a.exclude_road]
    tree = cKDTree(L)
    t, pts, obs = reg["t"], reg["pts"], reg["obs"]
    k_obs = np.clip(np.round(obs).astype(int), 0, len(t) - 1)
    per = list(zip(reg["pc"], reg["pR"], reg["pt"]))
    Y = np.array([apply(per[k], p[None])[0] for k, p in zip(k_obs, pts)])
    dist = np.linalg.norm(Y - reg["X"][k_obs], axis=1)
    use = (dist > 2.5) & (dist < a.max_range)
    if a.below is not None:  # only points below the eye + below (road, verges, banks, trunks' feet)
        use &= (Y[:, 2] - reg["X"][k_obs][:, 2]) < a.below
    centres = np.arange(t[0], t[-1] + 1e-9, a.step)
    width = a.window / 2
    deltas = []
    # the eye's height over the LiDAR ground under the car (the asphalt in the LiDAR, not our road): one constant
    gnd = lid["xyz"][lid["cls"] == 2]
    gtree = cKDTree(gnd[:, :2])

    def ground_z(P):
        nb = gtree.query_ball_point(P[:, :2], 1.0)
        return np.array([np.median(gnd[b, 2]) if len(b) else np.nan for b in nb])

    for tc in centres:
        wf = np.exp(-0.5 * ((t - tc) / width) ** 2)
        fk = np.where(wf > 0.05)[0][::5]
        w = np.exp(-0.5 * ((t[k_obs] - tc) / width) ** 2)
        m = use & (w > 0.05)
        P0 = Y[m]
        wp = w[m]
        cen = reg["X"][np.argmin(np.abs(t - tc))]
        D = (1.0, np.eye(3), np.zeros(3))
        thr = a.thr0
        for it in range(a.iters):
            Q = apply(D, P0 - cen) + cen
            d, nb = tree.query(Q, distance_upper_bound=thr)
            ok = np.isfinite(d)
            if ok.sum() < 30:
                break
            n, plan = normals(L, tree, L[nb[ok]])
            q, p = L[nb[ok]], Q[ok]
            r = ((p - q) * n).sum(1)
            # weights: Huber on the plane distance, planarity (ground, trunks' faces, walls), the window
            # Cauchy weights: points off the surface by more than the scale (bushes over the ground, branches)
            # barely pull, so they cannot drag the camera down onto the terrain
            hub = 1 / (1 + (r / a.robust) ** 2)
            ww = wp[ok] * hub * (0.2 + plan)
            pc = p - cen
            J = np.c_[np.cross(pc, n), n, (pc * n).sum(1)]  # rotation, translation, scale
            if a.eye_height:
                E = apply(D, reg["X"][fk] - cen) + cen
                gz = ground_z(E)
                okh = np.isfinite(gz)
                ez = np.array([0, 0, 1.0])
                pe = E[okh] - cen
                Jh = np.c_[np.cross(pe, ez), np.tile(ez, (okh.sum(), 1)), pe[:, 2]]
                rh = E[okh, 2] - gz[okh] - a.eye_height
                # each frame's height row weighs as much as a.height_weight of the window's plane weight / frames
                wh = np.full(okh.sum(), a.height_weight * ww.sum() / max(okh.sum(), 1) * (a.robust / a.height_sigma) ** 2)
                J = np.r_[J, Jh]
                r = np.r_[r, rh]
                ww = np.r_[ww, wh]
            A = (J * ww[:, None]).T @ J + a.damp * np.diag([1, 1, 1, 0, 0, 0, a.scale_damp]) * ww.sum()
            x = np.linalg.solve(A, -(J * ww[:, None]).T @ r)
            r = r[:ok.sum()]
            w_, tau, ds = x[:3], x[3:6], x[6]
            th = np.linalg.norm(w_)
            Rx = np.eye(3) if th < 1e-12 else cv2_rodrigues(w_)
            # compose: new = (1+ds) Rx (D(p - cen)) + tau
            c0, R0, t0 = D
            D = ((1 + ds) * c0, Rx @ R0, (1 + ds) * Rx @ t0 + tau)
            thr = max(a.thr1, thr * 0.8)
        res = np.median(np.abs(r)) if ok.sum() >= 30 else np.nan
        deltas.append((D, cen, res, int(ok.sum())))
        print(f"window {tc:6.1f}: {m.sum():5d} points, {ok.sum():5d} matched, median plane distance {res:.3f} m, "
              f"shift {np.round(D[2], 2)} scale {D[0]:.4f} rot {np.degrees(np.linalg.norm(cv2_log(D[1]))):.2f} deg")
    # per frame: blend the window corrections (each about its centre) and apply to the camera
    X, Rw = reg["X"].copy(), reg["Rw"].copy()
    for k, tk in enumerate(t):
        w = np.array([np.exp(-0.5 * ((tk - tc) / (width / 2)) ** 2) * (np.isfinite(dl[2])) for tc, dl in zip(centres, deltas)])
        if w.sum() == 0:
            continue
        w /= w.sum()
        Xs = [apply(dl[0], reg["X"][k] - dl[1]) + dl[1] for dl in deltas]
        X[k] = w @ np.array(Xs)
        M = np.einsum("k,kij->ij", w, np.array([dl[0][1] for dl in deltas]))
        U, _, Vt = np.linalg.svd(M)
        Rw[k] = U @ Vt @ reg["Rw"][k]
    i = line.foot(X, reg["s"], reach=30)
    reg.update(X=X, Rw=Rw, s=line.s[i], res=np.array([d[2] for d in deltas]), matched=np.array([d[3] for d in deltas]),
               wcentres=centres)
    np.savez(work / (a.out or f"refine-{a.sparse}-{a.model}.npz"), **reg)
    report(work, line, t, X, Rw, i, reg["mount"], a)


def cv2_rodrigues(w):
    th = np.linalg.norm(w)
    k = w / th
    K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + np.sin(th) * K + (1 - np.cos(th)) * K @ K


def cv2_log(R):
    th = np.arccos(np.clip((np.trace(R) - 1) / 2, -1, 1))
    if th < 1e-9:
        return np.zeros(3)
    return th / (2 * np.sin(th)) * np.array([R[2, 1] - R[1, 2], R[0, 2] - R[2, 0], R[1, 0] - R[0, 1]])


def report(work, line, t, X, Rw, i, mount, a):
    lat = ((X - line.P[i]) * line.R[i]).sum(1)
    hgt = ((X - line.P[i]) * line.U[i]).sum(1)
    s = line.s[i]
    f, r = mount[:, 2], mount[:, 0]
    print(f"mount: camera yaw {np.degrees(np.arctan2(f[0], f[2])):+.2f} pitch {np.degrees(np.arcsin(-f[1])):+.2f} "
          f"roll {np.degrees(np.arcsin(r[1])):+.2f} deg in the road's frame")
    for path in (a.hand, a.holdout):
        if not path:
            continue
        for an in json.load(open(path))["anchors"]:
            if t[0] <= an["t"] <= t[-1]:
                print(f"  landmark t {an['t']:.2f} s {an['s']}: path s {np.interp(an['t'], t, s):.1f} "
                      f"({np.interp(an['t'], t, s) - an['s']:+.1f} m) {Path(path).name}")
    prior = np.array(json.load(open(a.prior))["map"])
    for k in range(0, len(t), 50):
        print(f"t {t[k]:7.1f} s {s[k]:8.1f} (prior {np.interp(t[k], prior[:, 0], prior[:, 1]) - s[k]:+6.1f}) "
              f"lat {lat[k]:+5.2f} h {hgt[k]:5.2f}")
    v = np.gradient(s, t)
    print(f"speed m/s median {np.median(v):.1f} min {v.min():.1f} max {v.max():.1f}; non-monotone steps {(np.diff(s) < 0).sum()}")


PICC = Path.home() / "rerbr-tracks/spa-chevron/sources/picc"


def picc_features(stage, lid_xyz, lid_cls, near):
    """PICC road edges ('Voirie - Bord', sampled every 0.5 m) and poles as 3D polylines in local metres, z from the
    LiDAR ground (nearest ground return); only those within 60 m of the points `near`."""
    o = origin(stage)
    g = lid_xyz[lid_cls == 2]
    gt = cKDTree(g[:, :2])
    nt = cKDTree(near[:, :2])
    lines = []
    for x in json.load(open(PICC / "layer-20.json"))["features"]:
        if x["attributes"]["NATUR_DESC"] != "Voirie - Bord":
            continue
        for path in x["geometry"]["paths"]:
            P = np.array(path)[:, :2] - o
            seg = [np.linspace(P[k], P[k + 1], max(2, int(np.linalg.norm(P[k + 1] - P[k]) / 0.5) + 1)) for k in range(len(P) - 1)]
            Q = np.concatenate(seg)
            if nt.query(Q)[0].min() > 60:
                continue
            Q = np.c_[Q, g[gt.query(Q)[1], 2]]
            lines.append(("edge", Q))
    for x in json.load(open(PICC / "layer-4.json"))["features"]:
        q = np.array([x["geometry"]["x"], x["geometry"]["y"]]) - o
        if nt.query(q)[0] > 60:
            continue
        z = g[gt.query(q)[1], 2]
        lines.append(("pole", np.array([[q[0], q[1], z], [q[0], q[1], z + 8]])))
    return lines


def asphalt_edges(line, lid, s0, s1, thr=800.0):
    """The asphalt's edges from the LiDAR ground returns' intensity (asphalt ~620, verge ~950 here): per metre of
    driveline, the first lateral 0.25 m bin out from the line whose median intensity exceeds thr (two bins running),
    median-filtered over 7 m; two 3D polylines (left, right), z from the ground returns."""
    from scipy.ndimage import median_filter
    g = lid["cls"] == 2
    P, I = lid["xyz"][g], lid["intensity"][g].astype(float)
    d, i = line.tree.query(P, distance_upper_bound=12)
    ok = np.isfinite(d)
    i = i[ok]; P = P[ok]; I = I[ok]
    s = line.s[i]
    lat = ((P - line.P[i]) * line.R[i]).sum(1)
    m = (s >= s0) & (s <= s1) & (np.abs(lat) < 10)
    sb = np.floor(s[m] - s0).astype(int)
    lb = np.floor((lat[m] + 10) / 0.25).astype(int)
    ns, nl = int(s1 - s0) + 1, 80
    key = sb * nl + lb
    med = np.full(ns * nl, np.nan)
    order = np.argsort(key)
    ks, starts = np.unique(key[order], return_index=True)
    vals = np.split(I[m][order], starts[1:])
    med[ks] = [np.median(v) for v in vals]
    med = med.reshape(ns, nl)
    lats = (np.arange(nl) + 0.5) * 0.25 - 10
    centre = nl // 2
    out = []
    for side in (-1, 1):
        e = np.full(ns, np.nan)
        for k in range(ns):
            row = med[k]
            rng = range(centre, nl - 1) if side > 0 else range(centre - 1, 0, -1)
            for j in rng:
                if row[j] > thr and row[j + side] > thr:
                    e[k] = lats[j] - side * 0.125
                    break
        e = median_filter(np.where(np.isfinite(e), e, np.nanmedian(e)), 7)
        ss = s0 + np.arange(ns) + 0.5
        ii = line.at(ss)
        Q = line.P[ii] + e[:, None] * line.R[ii]
        out.append(("edge", Q))
    return out


def draw_lines(img, lines, X, Rw, f):
    import cv2
    col = {"edge": (0, 255, 255), "pole": (255, 0, 255)}
    for kind, Q in lines:
        Xc = (Q - X) @ Rw
        ok = Xc[:, 2] > 1.5
        uv = np.c_[f * Xc[:, 0] / np.maximum(Xc[:, 2], 1e-6) + 640, f * Xc[:, 1] / np.maximum(Xc[:, 2], 1e-6) + 360]
        for k in range(len(Q) - 1):
            if ok[k] and ok[k + 1] and Xc[k, 2] < 150 and np.abs(uv[k]).max() < 5000:
                cv2.line(img, tuple(np.round(uv[k]).astype(int)), tuple(np.round(uv[k + 1]).astype(int)), col[kind], 1, cv2.LINE_AA)


def angles(line, X, Rw, i):
    """Compass yaw (deg clockwise from north), pitch (deg up) and roll (deg, + = right side down) of the camera, and yaw
    and pitch against the driveline's heading and slope at index i."""
    f = Rw[:, :, 2]
    yaw = np.degrees(np.arctan2(f[:, 0], f[:, 1]))
    pitch = np.degrees(np.arcsin(np.clip(f[:, 2], -1, 1)))
    roll = np.array([roll_of(r) for r in Rw])
    T = line.T[i]
    head = np.degrees(np.arctan2(T[:, 0], T[:, 1]))
    slope = np.degrees(np.arcsin(np.clip(T[:, 2], -1, 1)))
    return yaw, pitch, roll, (yaw - head + 180) % 360 - 180, pitch - slope


def export(a):
    """Merge refined pieces into reference/alignment-v4.json (per-frame poses) and the map files."""
    import subprocess
    line = Line(a.stage)
    parts = [dict(np.load(f)) for f in a.parts]
    t = np.concatenate([p["t"] for p in parts])
    X = np.concatenate([p["X"] for p in parts])
    Rw = np.concatenate([p["Rw"] for p in parts])
    # per-frame LiDAR fit quality, from each piece's windows
    q = np.concatenate([np.interp(p["t"], p["wcentres"], np.nan_to_num(p["res"], nan=9)) for p in parts])
    n = np.concatenate([np.interp(p["t"], p["wcentres"], p["matched"]) for p in parts])
    cam = parts[0]["cam"]
    order = np.argsort(t, kind="stable")
    t, X, Rw, q, n = t[order], X[order], Rw[order], q[order], n[order]
    # duplicates (overlapping pieces): average positions, keep the better-fitted rotation
    keys = np.round(t * 1000).astype(int)
    uk, first, counts = np.unique(keys, return_index=True, return_counts=True)
    Xm = np.array([X[f:f + c].mean(0) for f, c in zip(first, counts)])
    best = [f + int(np.argmin(q[f:f + c])) for f, c in zip(first, counts)]
    t, X, Rw, q, n = uk / 1000, Xm, Rw[best], q[best], n[best]
    i = line.foot(X, None) if a.global_foot else line.foot(X, np.interp(t, *np.array(json.load(open(a.prior))["map"]).T), 200)
    s = line.s[i]
    s = np.maximum.accumulate(s)  # monotone
    lat = ((X - line.P[i]) * line.R[i]).sum(1)
    lid = np.load(a.lidar) if a.lidar else None
    if lid is not None:
        g = lid["xyz"][lid["cls"] == 2]
        gt = cKDTree(g[:, :2])
        nb = gt.query_ball_point(X[:, :2], 0.75)
        ground = np.array([np.median(g[b, 2]) if len(b) else np.nan for b in nb])
    else:
        ground = np.full(len(t), np.nan)
    hgt = X[:, 2] - np.where(np.isfinite(ground), ground, line.P[i, 2])
    yaw, pitch, roll, yaw_rel, pitch_rel = angles(line, X, Rw, i)
    conf = np.clip(n / 400, 0, 1) * np.exp(-((q / 0.35) ** 2))
    gap = np.r_[0, np.diff(t)] > 0.25
    frames = []
    for k in range(len(t)):
        f = Rw[k][:, 2]
        frames.append({"t": round(t[k], 3), "s": round(s[k], 2), "lateral": round(lat[k], 3), "height": round(hgt[k], 3),
                       "yaw": round(yaw[k], 3), "pitch": round(pitch[k], 3), "roll": round(roll[k], 3),
                       "yaw_rel": round(yaw_rel[k], 3), "pitch_rel": round(pitch_rel[k], 3),
                       "eye": [round(v, 3) for v in X[k]], "dir": [round(v, 5) for v in f],
                       "confidence": round(float(conf[k]), 3), "lidar_median_m": round(float(q[k]), 3),
                       "lidar_points": int(n[k])})
    # the map (video second -> driveline s) at 1 s steps as alignment-dl.json, outside the solved span from the prior
    prior = np.array(json.load(open(a.prior))["map"])
    T = prior[:, 0]
    S = np.interp(T, t, s)
    off0, off1 = s[0] - np.interp(t[0], T, prior[:, 1]), s[-1] - np.interp(t[-1], T, prior[:, 1])
    S = np.where(T < t[0], prior[:, 1] + off0 * np.clip(1 - (t[0] - T) / 30, 0, 1), S)
    S = np.where(T > t[-1], prior[:, 1] + off1 * np.clip(1 - (T - t[-1]) / 30, 0, 1), S)
    S = np.maximum.accumulate(S)
    f_, cx, cy, k1, k2 = cam[:5]
    out = {
        "note": "alignment v4 (scripts/video-sfm.py, video-pose.py): per-frame camera pose from structure from motion of the "
                "video registered to the driveline and refined on the LiDAR. eye: local metres (x east, y north, z up; map "
                "e = origin e + x); dir: the optical axis; viewer world = (x, z, y). yaw compass deg, pitch deg up, roll deg "
                "+ = right side down; yaw_rel/pitch_rel against the driveline's heading/slope; lateral m right of the "
                "driveline; height m over the LiDAR ground. confidence 0-1 from the LiDAR fit (points matched, median "
                "plane distance). Outside the solved span the map is the prior's, shifted to meet it.",
        "video": "chevron-2024-onboard-720p.mp4",
        "distance": "driveline s of the full stage",
        "origin": origin(a.stage).tolist(),
        "lens": {"model": "RADIAL (COLMAP; = OpenCV k1, k2, p1=p2=0)", "size": [1280, 720], "f": f_, "cx": cx, "cy": cy,
                 "k1": k1, "k2": k2, "hfov_pinhole_deg": float(np.degrees(2 * np.arctan(640 / f_))),
                 "render": "undistort the frame to a pinhole with f and centre (640, 360), render at hfov_pinhole_deg, "
                           "then rotate the render by roll about the centre"},
        "solved": [round(t[0], 2), round(t[-1], 2)],
        "frames": frames,
        "map": [[float(a_), round(float(b_), 2)] for a_, b_ in zip(T, S)],
    }
    Path(a.out).write_text(json.dumps(out, indent=None, separators=(",", ":")))
    dl = {"distance": "driveline s of the full stage", "video": out["video"], "map": out["map"]}
    Path(a.out).with_name(Path(a.out).stem + "-dl.json").write_text(json.dumps(dl))
    print(f"{len(frames)} frames {t[0]:.1f}-{t[-1]:.1f} s, s {s[0]:.0f}-{s[-1]:.0f}, gaps over 0.25 s: {gap.sum()}, "
          f"confidence median {np.median(conf):.2f}, p10 {np.percentile(conf, 10):.2f}")


def edge_samples(lines, X, Rw, f, near, far):
    """PICC road edges (0.5 m samples) seen from the pose at near..far m depth: pixels and the line's unit normal there."""
    pos, nor = [], []
    for kind, Q in lines:
        if kind != "edge":
            continue
        Xc = (Q - X) @ Rw
        z = Xc[:, 2]
        uv = np.c_[f * Xc[:, 0] / np.maximum(z, 1e-6) + 640, f * Xc[:, 1] / np.maximum(z, 1e-6) + 360]
        d = np.gradient(uv, axis=0)
        m = (z > near) & (z < far) & (np.linalg.norm(d, axis=1) > 1e-6)
        n = np.c_[-d[:, 1], d[:, 0]] / np.maximum(np.linalg.norm(d, axis=1), 1e-9)[:, None]
        pos.append(uv[m]); nor.append(n[m])
    uv = np.concatenate(pos) if pos else np.zeros((0, 2))
    n = np.concatenate(nor) if nor else np.zeros((0, 2))
    ok = (uv[:, 0] >= 0) & (uv[:, 0] < 1280) & (uv[:, 1] >= 0) & (uv[:, 1] < 720)
    return uv[ok], n[ok]


def edge_offsets(gx, gy, uv, n, reach=40, step=1.0, min_mag=20.0, nearest=False):
    """For each projected edge sample, the distance (px) along its normal to an image edge running along the line
    (gradient within ~25 deg of the normal, magnitude over min_mag): the strongest within reach, or with nearest the
    closest such edge; NaN when none within reach."""
    ts = np.arange(-reach, reach + step, step)
    P = uv[:, None, :] + ts[None, :, None] * n[:, None, :]
    x = np.clip(np.round(P[..., 0]).astype(int), 0, 1279)
    y = np.clip(np.round(P[..., 1]).astype(int), 0, 719)
    g = np.stack([gx[y, x], gy[y, x]], -1)
    along = np.abs((g * n[:, None, :]).sum(-1))
    mag = np.linalg.norm(g, axis=-1)
    good = (along > 0.9 * mag) & (mag > min_mag)
    if nearest:
        score = np.where(good, reach + 1 - np.abs(ts)[None, :], 0)
    else:
        score = np.where(good, along, 0)
    k = np.argmax(score, axis=1)
    off = np.abs(ts[k])
    return np.where(score.max(1) > 0, off, np.nan)


def R_apply(x, X, cen):
    R = cv2_rodrigues(x[:3]) if np.linalg.norm(x[:3]) > 1e-12 else np.eye(3)
    return R @ (X - cen) + cen + x[3:]


def edge_refine(a):
    """Windowed rigid correction of the poses so the asphalt edges (LiDAR intensity) at 8-45 m land on the frame's
    gradients: per window (--window s, every --step s) six parameters (rotation, translation about the window's centre
    camera), Powell on the summed clipped normal offsets of frames every 0.5 s, coarse (blur 4, reach 80 px) then fine
    (blur 1.5, reach 30 px), with a penalty pulling to no change (1 m, 1 deg); then blended per frame."""
    import cv2
    from scipy.optimize import minimize
    work = Path(a.work)
    reg = dict(np.load(work / a.poses))
    lid = np.load(work / "lidar.npz")
    line = Line(a.stage)
    lines = asphalt_edges(line, lid, reg["s"].min() - 60, reg["s"].max() + 60)
    f, cx, cy, k1, k2 = reg["cam"][:5]
    K = np.array([[f, 0, cx], [0, f, cy], [0, 0, 1]])
    Kn = np.array([[f, 0, 640], [0, f, 360], [0, 0, 1]])
    m1, m2 = cv2.initUndistortRectifyMap(K, np.array([k1, k2, 0, 0]), None, Kn, (1280, 720), cv2.CV_32FC1)
    valid = cv2.remap(cv2.imread(str(work / "mask.png"), cv2.IMREAD_GRAYSCALE), m1, m2, cv2.INTER_NEAREST) > 0
    valid = cv2.erode(valid.astype(np.uint8), np.ones((9, 9), np.uint8)) > 0
    t = reg["t"]
    sub = [k for k in range(len(t)) if abs(t[k] * 2 - round(t[k] * 2)) < 0.01]
    grads = {}
    for k in sub:
        g = cv2.cvtColor(cv2.remap(cv2.imread(str(work / "images" / f"t{round(t[k] * 1000):07d}.jpg")), m1, m2,
                                   cv2.INTER_LINEAR), cv2.COLOR_BGR2GRAY).astype(np.float32)
        grads[k] = []
        for blur in (4.0, 1.5):
            b = cv2.GaussianBlur(g, (0, 0), blur)
            grads[k].append((cv2.Sobel(b, cv2.CV_32F, 1, 0), cv2.Sobel(b, cv2.CV_32F, 0, 1)))

    foot = line.foot(reg["X"], reg["s"], reach=30)

    def cost(x, ks, cen, level, reach):
        R = cv2_rodrigues(x[:3]) if np.linalg.norm(x[:3]) > 1e-12 else np.eye(3)
        tot, n, hp = 0.0, 0, 0.0
        for k in ks:
            X = R @ (reg["X"][k] - cen) + cen + x[3:]
            hp += (((X - line.P[foot[k]]) @ line.U[foot[k]] - a.height) / a.height_sigma) ** 2
            uv, nv = edge_samples(lines, X, R @ reg["Rw"][k], f, 8, 45)
            keep = valid[uv[:, 1].astype(int), uv[:, 0].astype(int)]
            if keep.sum() < 10:
                continue
            gx, gy = grads[k][level]
            off = edge_offsets(gx, gy, uv[keep], nv[keep], reach=reach, min_mag=8.0 if level == 0 else 20.0)
            tot += np.sum(np.where(np.isfinite(off), np.minimum(off, reach), reach))
            n += keep.sum()
        pen = (np.linalg.norm(x[3:]) / 1.0) ** 2 + (np.degrees(np.linalg.norm(x[:3])) / 1.0) ** 2
        return tot / max(n, 1) + a.prior_weight * (pen + hp / max(len(ks), 1)), tot / max(n, 1)

    centres = np.arange(t[0] + a.window / 2, t[-1] - a.window / 2 + 1e-9, a.step)
    if len(centres) == 0:
        centres = np.array([(t[0] + t[-1]) / 2])
    corr = []
    for tc in centres:
        ks = [k for k in sub if abs(t[k] - tc) <= a.window / 2]
        cen = reg["X"][int(np.argmin(np.abs(t - tc)))]
        x = np.zeros(6)
        before = cost(x, ks, cen, 1, 30)[1]
        for level, reach in ((0, 80), (1, 30)):
            r = minimize(lambda v: cost(v, ks, cen, level, reach)[0], x, method="Powell",
                         options={"xtol": 1e-4, "ftol": 1e-3, "maxfev": 600})
            x = r.x
        after = cost(x, ks, cen, 1, 30)[1]
        corr.append((x, cen, before, after))
        hk = [(R_apply(x, reg["X"][k], cen) - line.P[foot[k]]) @ line.U[foot[k]] for k in ks]
        print(f"window {tc:6.1f}: mean offset {before:5.1f} -> {after:5.1f} px, height {np.mean(hk):.2f} m, rot {np.degrees(np.linalg.norm(x[:3])):.2f} deg, "
              f"shift {np.round(x[3:], 2)}", flush=True)
    X, Rw = reg["X"].copy(), reg["Rw"].copy()
    for k, tk in enumerate(t):
        w = np.exp(-0.5 * ((tk - centres) / (a.step)) ** 2)
        w /= w.sum()
        Xs = np.array([cv2_rodrigues(c[0][:3]) @ (reg["X"][k] - c[1]) + c[1] + c[0][3:] if np.linalg.norm(c[0][:3]) > 1e-12
                       else reg["X"][k] + c[0][3:] for c in corr])
        X[k] = w @ Xs
        M = np.einsum("k,kij->ij", w, np.array([cv2_rodrigues(c[0][:3]) if np.linalg.norm(c[0][:3]) > 1e-12 else np.eye(3)
                                               for c in corr]))
        U, _, Vt = np.linalg.svd(M)
        Rw[k] = U @ Vt @ reg["Rw"][k]
    i = line.foot(X, reg["s"], reach=30)
    reg.update(X=X, Rw=Rw, s=line.s[i], edge_before=np.array([c[2] for c in corr]), edge_after=np.array([c[3] for c in corr]),
               ecentres=centres)
    np.savez(work / a.out, **reg)


def cloud_score(a):
    """The SfM points through the solved poses against the LiDAR off the road corridor (independent of our road):
    median distance to the LiDAR surface (point-to-plane, within 1 m) of points 3-40 m from their camera, per 10 s, for
    the pose and for it moved 1 m sideways, 2 m along, 0.3 m up and turned 1 deg: a pose that is right scores lower than
    every move."""
    work = Path(a.work)
    reg = dict(np.load(work / a.poses))
    lid = np.load(work / "lidar.npz")
    line = Line(a.stage)
    L = lid["xyz"][lid["cls"] != 9]
    d, i = line.tree.query(L)
    L = L[np.abs(((L - line.P[i]) * line.R[i]).sum(1)) > a.exclude_road]
    tree = cKDTree(L)
    t, pts, obs = reg["t"], reg["pts"], reg["obs"]
    k_obs = np.clip(np.round(obs).astype(int), 0, len(t) - 1)
    # each point through the final pose of its middle camera: world = Rw_final Rwc^T (p - C) scaled + X_final
    scale = np.array([reg["pc"][k] for k in k_obs])
    Y = np.array([reg["X"][k] + sc * reg["Rw"][k] @ reg["Rwc"][k].T @ (p - reg["C"][k]) for k, p, sc in zip(k_obs, pts, scale)])
    cam = reg["X"][k_obs]
    dist = np.linalg.norm(Y - cam, axis=1)
    use = (dist > 3) & (dist < 40)
    fi = line.foot(reg["X"], reg["s"], reach=30)
    moves = {"pose": None, "1 m right": ("R", 1.0), "1 m left": ("R", -1.0), "2 m ahead": ("T", 2.0), "2 m back": ("T", -2.0),
             "0.3 m up": ("U", 0.3), "0.3 m down": ("U", -0.3), "yaw +1 deg": ("yaw", 1.0), "yaw -1 deg": ("yaw", -1.0)}
    rows = {m: [] for m in moves}
    for t0 in np.arange(np.floor(t[0]), t[-1], a.block):
        m = use & (t[k_obs] >= t0) & (t[k_obs] < t0 + a.block)
        if m.sum() < 100:
            continue
        kk = k_obs[m]
        for name, mv in moves.items():
            P = Y[m].copy()
            if mv:
                kind, v = mv
                if kind == "yaw":
                    c, s_ = np.cos(np.radians(v)), np.sin(np.radians(v))
                    Rz = np.array([[c, s_, 0], [-s_, c, 0], [0, 0, 1.0]])
                    P = (Rz @ (P - cam[m]).T).T + cam[m]
                else:
                    P = P + v * {"R": line.R, "T": line.T, "U": line.U}[kind][fi[kk]]
            dd, nb = tree.query(P, distance_upper_bound=1.0)
            ok = np.isfinite(dd)
            n, _ = normals(L, tree, L[nb[ok]])
            r = np.abs(((P[ok] - L[nb[ok]]) * n).sum(1))
            rows[name].append((t0, np.median(r), ok.mean()))
    print("block   " + " ".join(f"{m:>11s}" for m in moves))
    for j in range(len(rows["pose"])):
        print(f"{rows['pose'][j][0]:6.0f}  " + " ".join(f"{rows[m][j][1]:6.3f}/{rows[m][j][2]:.2f}" for m in moves))
    allm = {m: np.median([x[1] for x in v]) for m, v in rows.items()}
    print("median  " + " ".join(f"{allm[m]:11.3f}" for m in moves))


def score(a):
    """Measured overlay error: PICC road edges at 10-40 m through each pose against the undistorted frame (per 0.5 m
    sample, the distance along the projected line's normal to the strongest image gradient running along it, within
    40 px), median and p90 px per pose file, and the same for the pose moved +-5 m along the
    metric's floor: what a pose 1 m off scores; along the road the edges barely move, poles measure that)."""
    import cv2
    work = Path(a.work)
    lid = np.load(work / "lidar.npz")
    poses = {n: dict(np.load(work / n)) for n in a.poses}
    any_ = next(iter(poses.values()))
    line = Line(a.stage)
    s_all = np.concatenate([p["s"] for p in poses.values()])
    lines = (asphalt_edges(line, lid, s_all.min() - 50, s_all.max() + 50) if a.edges == "lidar"
             else picc_features(a.stage, lid["xyz"], lid["cls"], any_["X"]))
    f, cx, cy, k1, k2 = any_["cam"][:5]
    K = np.array([[f, 0, cx], [0, f, cy], [0, 0, 1]])
    Kn = np.array([[f, 0, 640], [0, f, 360], [0, 0, 1]])
    m1, m2 = cv2.initUndistortRectifyMap(K, np.array([k1, k2, 0, 0]), None, Kn, (1280, 720), cv2.CV_32FC1)
    valid = cv2.remap(cv2.imread(str(work / "mask.png"), cv2.IMREAD_GRAYSCALE), m1, m2, cv2.INTER_NEAREST) > 0
    valid = cv2.erode(valid.astype(np.uint8), np.ones((9, 9), np.uint8)) > 0
    line = Line(a.stage)
    lo, hi = max(p["t"][0] for p in poses.values()), min(p["t"][-1] for p in poses.values())
    times = np.arange(np.ceil(lo) + a.offset, hi, a.every)
    rows = {n: [] for n in poses}
    rows.update({n + " +-1m lateral": [] for n in poses})
    for tt in times:
        name = f"t{round(tt * 1000):07d}.jpg"
        if not (work / "images" / name).exists():
            continue
        g = cv2.cvtColor(cv2.remap(cv2.imread(str(work / "images" / name)), m1, m2, cv2.INTER_LINEAR), cv2.COLOR_BGR2GRAY)
        g = cv2.GaussianBlur(g, (5, 5), 1.5).astype(np.float32)
        gx, gy = cv2.Sobel(g, cv2.CV_32F, 1, 0), cv2.Sobel(g, cv2.CV_32F, 0, 1)
        mag = np.hypot(gx, gy)[360:640]
        thr_mag = np.percentile(mag, a.strong)  # only the frame's strong edges (lower half)
        for n, p in poses.items():
            k = int(np.argmin(np.abs(p["t"] - tt)))
            for label, shifts in ((n, [0.0]), (n + " +-1m lateral", [-1.0, 1.0])):
                for sh in shifts:
                    i = line.foot(p["X"][k:k + 1], None)[0]
                    X = p["X"][k] + sh * line.R[i]
                    uv, nv = edge_samples(lines, X, p["Rw"][k], f, a.near, a.far)
                    keep = valid[uv[:, 1].astype(int), uv[:, 0].astype(int)]
                    if keep.sum() >= 20:
                        off = edge_offsets(gx, gy, uv[keep], nv[keep], min_mag=thr_mag, nearest=True)
                        rows[label].append(off[np.isfinite(off)])
    for n, r in rows.items():
        if r:
            d = np.concatenate(r)
            per = np.array([np.median(x) for x in r])
            print(f"{n:40s} frames {len(r):4d} samples {len(d):6d}: median {np.median(d):5.2f} px, p90 {np.percentile(d, 90):5.2f} px; "
                  f"per-frame median of medians {np.median(per):5.2f}")


class Viewer:
    """The staging viewer headless with --serve (its `camera` and `shot` commands), in its own capped scope."""

    def __init__(self, viewer, stage, sock, extra):
        import socket, subprocess, time
        heavy = Path.home() / "rerbr-tracks/night-tools/heavy"
        self.proc = subprocess.Popen([str(heavy), "6G", viewer, f"{stage}/track-1_M", "--serve", sock, "--headless",
                                      "--no-hud", "--no-sound", "--size", "1280x720", *extra],
                                     stdout=subprocess.DEVNULL, stderr=open(Path(sock).with_suffix(".log"), "w"))
        for _ in range(600):
            if Path(sock).exists():
                try:
                    self.s = socket.socket(socket.AF_UNIX)
                    self.s.connect(sock)
                    break
                except OSError:
                    pass
            time.sleep(1)
        else:
            raise SystemExit("viewer did not start")
        self.f = self.s.makefile("rw")

    def __call__(self, **cmd):
        self.f.write(json.dumps(cmd) + "\n")
        self.f.flush()
        r = json.loads(self.f.readline())
        if not r.get("ok"):
            raise SystemExit(f"viewer: {r}")
        return r

    def close(self):
        try:
            self(cmd="quit")
        except Exception:
            pass
        self.proc.wait(timeout=60)


def pose_at(reg, t):
    """The registered pose at video time t (nearest frame): eye (local x, y, z), world-from-camera rotation."""
    k = int(np.argmin(np.abs(reg["t"] - t)))
    return reg["t"][k], reg["X"][k], reg["Rw"][k]


def roll_of(Rw):
    """Camera roll, degrees, + = the picture turned clockwise (the camera's right side down)."""
    r, f = Rw[:, 0], Rw[:, 2]
    level = np.cross(f, [0, 0, 1.0])
    level /= np.linalg.norm(level)
    up = np.cross(level, f)
    return np.degrees(np.arctan2(-(r @ up), r @ level))


def overlay(a):
    import cv2, subprocess
    work, out = Path(a.work), Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    reg = np.load(work / (a.poses or "register.npz"))
    f, cx, cy, k1, k2 = reg["cam"][:5]
    K = np.array([[f, 0, cx], [0, f, cy], [0, 0, 1]])
    Kn = np.array([[f, 0, 640], [0, f, 360], [0, 0, 1]])
    fov = np.degrees(2 * np.arctan(640 / f))
    m1, m2 = cv2.initUndistortRectifyMap(K, np.array([k1, k2, 0, 0]), None, Kn, (1280, 720), cv2.CV_32FC1)
    times = [float(v) for v in a.at.split(",")]
    lid = None
    if (work / "lidar.npz").exists():
        z = np.load(work / "lidar.npz")
        keep = z["cls"] != 9
        lid = (z["xyz"][keep][::a.lidar_every], z["cls"][keep][::a.lidar_every])
    lines = picc_features(a.stage, z["xyz"], z["cls"], reg["X"]) if lid is not None else None
    v = Viewer(a.viewer, a.stage, str(out / "viewer.sock"), a.viewer_arg)
    sheets = []
    try:
        for t in times:
            tk, X, Rw = pose_at(reg, t)
            name = f"t{round(tk * 1000):07d}"
            img = work / "images" / f"{name}.jpg"
            if not img.exists():
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", a.video, "-ss", f"{tk:.3f}", "-frames:v", "1",
                                "-q:v", "2", str(out / f"{name}-v.jpg")], check=True)
                img = out / f"{name}-v.jpg"
            vid = cv2.remap(cv2.imread(str(img)), m1, m2, cv2.INTER_LINEAR)
            fw = Rw[:, 2]
            v(cmd="camera", eye=[X[0], X[2], X[1]], dir=[fw[0], fw[2], fw[1]], fov=float(fov))
            png = out / f"{name}-r.png"
            v(cmd="shot", path=str(png), settle=a.settle, size=[1280, 720])
            ren = cv2.imread(str(png))
            rot = cv2.getRotationMatrix2D((640, 360), -roll_of(Rw) * a.roll_sign, 1.0)
            ren = cv2.warpAffine(ren, rot, (1280, 720))
            over = vid.copy()
            if lid is not None:  # the LiDAR through the solved pose: ground by distance (blue near, red far), the rest green
                Xc = (lid[0] - X) @ Rw
                z = Xc[:, 2]
                m = (z > 2) & (z < 120)
                u = (f * Xc[m, 0] / z[m] + 640).astype(int)
                vv = (f * Xc[m, 1] / z[m] + 360).astype(int)
                ok = (u >= 0) & (u < 1280) & (vv >= 0) & (vv < 720)
                zz, cl = z[m][ok], lid[1][m][ok]
                order = np.argsort(-zz)
                for uu, v2, d, c in zip(u[ok][order], vv[ok][order], zz[order], cl[order]):
                    col = (int(255 * (1 - min(d, 60) / 60)), 0, int(255 * min(d, 60) / 60)) if c == 2 else (0, 255, 0)
                    over[max(0, v2 - 1):v2 + 1, max(0, uu - 1):uu + 1] = col
            else:
                edges = cv2.Canny(cv2.GaussianBlur(cv2.cvtColor(ren, cv2.COLOR_BGR2GRAY), (5, 5), 0), 40, 100)
                over[edges > 0] = (0, 0, 255)
            blend = cv2.addWeighted(vid, 0.5, ren, 0.5, 0)
            cv2.imwrite(str(out / f"{name}-lidar.jpg"), over, [cv2.IMWRITE_JPEG_QUALITY, 88])
            if lines is not None:
                pv = vid.copy()
                draw_lines(pv, lines, X, Rw, f)
                pr = ren.copy()
                draw_lines(pr, lines, X, Rw, f)
                cv2.imwrite(str(out / f"{name}-picc.jpg"), np.concatenate([pv, pr], 0), [cv2.IMWRITE_JPEG_QUALITY, 88])
            row = np.concatenate([np.concatenate([vid, ren], 1), np.concatenate([over, blend], 1)], 0)
            row = cv2.resize(row, (1280, 720))
            cv2.putText(row, f"t {tk:.1f} s {a.label_s and np.interp(tk, reg['t'], reg['s']) or 0:.1f}",
                        (10, 30), cv2.FONT_HERSHEY_SIMPLEX, 0.9, (255, 255, 255), 2)
            cv2.imwrite(str(out / f"{name}.jpg"), row, [cv2.IMWRITE_JPEG_QUALITY, 88])
            sheets.append(name)
            print(name, flush=True)
    finally:
        v.close()


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    l = sub.add_parser("lidar")
    l.add_argument("work"); l.add_argument("stage"); l.add_argument("s0", type=float); l.add_argument("s1", type=float)
    r = sub.add_parser("register")
    r.add_argument("work"); r.add_argument("stage")
    r.add_argument("--model", type=int, default=0)
    r.add_argument("--sparse", default="sparse")
    r.add_argument("--prior", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-dl.json"))
    r.add_argument("--hand", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-hand.json"))
    r.add_argument("--holdout", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-holdout.json"))
    r.add_argument("--height", type=float, default=1.3)
    r.add_argument("--flow-scale", action="store_true", help="rescale the SfM path frame by frame from the road's motion")
    r.add_argument("--flow-smooth", type=float, default=5.0, help="seconds, median filter of the road-flow scale")
    r.add_argument("--heading-match", action="store_true", help="start from a heading-vs-distance match, not the prior")
    r.add_argument("--mount-pitch", type=float, default=15.8)
    r.add_argument("--reach", type=float, default=150.0)
    r.add_argument("--match-window", type=float, default=20.0)
    r.add_argument("--window", type=float, default=30.0, help="window length, video seconds")
    r.add_argument("--step", type=float, default=5.0)
    r.add_argument("--axis-len", type=float, default=10.0)
    r.add_argument("--axis-weight", type=float, default=0.3)
    f = sub.add_parser("refine")
    f.add_argument("work"); f.add_argument("stage")
    f.add_argument("--model", type=int, default=0)
    f.add_argument("--sparse", default="sparse")
    f.add_argument("--prior", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-dl.json"))
    f.add_argument("--hand", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-hand.json"))
    f.add_argument("--holdout", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-holdout.json"))
    f.add_argument("--window", type=float, default=10.0)
    f.add_argument("--step", type=float, default=2.5)
    f.add_argument("--max-range", type=float, default=40.0)
    f.add_argument("--thr0", type=float, default=3.0)
    f.add_argument("--thr1", type=float, default=0.6)
    f.add_argument("--iters", type=int, default=30)
    f.add_argument("--damp", type=float, default=1e-3)
    f.add_argument("--scale-damp", type=float, default=100.0, help="x damp on the scale step (1e6 holds the scale)")
    f.add_argument("--classes", help="LiDAR classes to fit to, e.g. 2 (ground); default all but water")
    f.add_argument("--below", type=float, help="only SfM points lower than eye + this, m")
    f.add_argument("--out")
    f.add_argument("--robust", type=float, default=0.15, help="Cauchy scale, m")
    f.add_argument("--eye-height", type=float, help="eye over the LiDAR ground under the car, m (a constraint row per frame)")
    f.add_argument("--height-sigma", type=float, default=0.1)
    f.add_argument("--height-weight", type=float, default=1.0)
    f.add_argument("--exclude-road", type=float, default=0.0, help="drop LiDAR within M of the driveline (independence)")
    e = sub.add_parser("export")
    e.add_argument("stage"); e.add_argument("out"); e.add_argument("parts", nargs="+")
    e.add_argument("--lidar")
    e.add_argument("--global-foot", action="store_true")
    e.add_argument("--prior", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/alignment-dl.json"))
    g = sub.add_parser("edges")
    g.add_argument("work"); g.add_argument("stage"); g.add_argument("poses"); g.add_argument("out")
    g.add_argument("--window", type=float, default=4.0)
    g.add_argument("--step", type=float, default=2.0)
    g.add_argument("--prior-weight", type=float, default=0.5)
    g.add_argument("--height", type=float, default=1.3, help="eye over the driveline's road surface, m (prior)")
    g.add_argument("--height-sigma", type=float, default=0.25)
    dc = sub.add_parser("depth-check")
    dc.add_argument("work"); dc.add_argument("stage"); dc.add_argument("poses")
    dc.add_argument("--every", type=float, default=2.0)
    cs = sub.add_parser("cloud-score")
    cs.add_argument("work"); cs.add_argument("stage"); cs.add_argument("poses")
    cs.add_argument("--block", type=float, default=10.0)
    cs.add_argument("--exclude-road", type=float, default=4.0)
    c = sub.add_parser("score")
    c.add_argument("work"); c.add_argument("stage"); c.add_argument("poses", nargs="+")
    c.add_argument("--every", type=float, default=1.0)
    c.add_argument("--strong", type=float, default=85.0, help="edge strength percentile counted as an edge")
    c.add_argument("--offset", type=float, default=0.3, help="seconds after each whole second: 0.3 scores frames the edge fit did not use")
    c.add_argument("--edges", choices=["lidar", "picc"], default="lidar")
    c.add_argument("--near", type=float, default=10.0)
    c.add_argument("--far", type=float, default=40.0)
    o = sub.add_parser("overlay")
    o.add_argument("work"); o.add_argument("stage"); o.add_argument("out"); o.add_argument("--at", required=True)
    o.add_argument("--poses")
    o.add_argument("--video", default=str(Path.home() / "rerbr-tracks/spa-chevron/reference/chevron-2024-onboard-720p.mp4"))
    o.add_argument("--viewer", default=str(Path.home() / "worktrees/rerbr/staging-track-maker/target/release/viewer"))
    o.add_argument("--viewer-arg", action="append", default=["--clouds", "heavy", "--clock", "14:00", "--enhance", "all,grass"])
    o.add_argument("--settle", type=int, default=2)
    o.add_argument("--lidar-every", type=int, default=3)
    o.add_argument("--roll-sign", type=float, default=1.0)
    o.add_argument("--label-s", action="store_true", default=True)
    a = ap.parse_args()
    {"lidar": lidar, "register": register, "refine": refine, "export": export, "edges": edge_refine, "score": score, "cloud-score": cloud_score, "depth-check": depth_check, "overlay": overlay}[a.cmd](a)


if __name__ == "__main__":
    main()
