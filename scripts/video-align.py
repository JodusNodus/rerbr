#!/usr/bin/env python3
"""Align a reference onboard video to a stage by matching the camera's turning to the driveline's heading.

    python3 -I scripts/video-align.py yaw VIDEO CACHE.npy
    python3 -I scripts/video-align.py align REFERENCE_DIR CACHE.npy DRIVELINE.ini ORIGIN_X ORIGIN_Y [--out FILE]
    python3 -I scripts/video-align.py icons VIDEO

yaw:   per-frame horizontal shift (px) of the horizon band (phase correlation, numpy only; ffmpeg decodes).
icons: when the organiser's red icons show in the top left corner (Spa Rally's stage videos: start, finish, anti-cut):
       seconds from and to and the red share (0.42 the start and finish discs, 0.6 the anti-cut square). The start and
       finish times are the anchors of a new stage's alignment-landmarks.json ({"video", "route", "anchors": [{"t", "s":
       route metres, "confidence": "high"}], "map": [[t, route metres], ...]}); --route and --span name its route file
       and the driven part of the video (defaults: Chevron 2024's).
align: Viterbi over (time, driveline distance): the camera's heading change per 0.5 s must equal the driveline's heading
       change over the distance covered; a log-speed prior (and standing in the first 30 s), soft high/medium landmark
       anchors (alignment-landmarks.json, sigma 25/100 m) and a tube around its map (default +-800 m, as v2) bound the
       path. --loo drops each anchor in turn. --hand FILE adds hand-confirmed landmarks (video second, driveline s, sigma:
       alignment-hand.json; --bias M fits them at s + M, see there; --holdout FILE prints the error at landmarks kept out of the fit). Writes the map in route distance: the Lambert 2008 polyline's arc, or with --where BIN STAGE
       as `rbr-track-maker where` has it, which is what segment.sh and `where --alignment` convert back to driveline s (the
       polyline arc falls up to 15 m short of it by 13 km, so a map written in it shows up to 15 m ahead on the sheets).
Local data only: nothing from the video is committed.
"""
import argparse, json, re, subprocess, sys
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter1d
from scipy.spatial import cKDTree

# the central window of the 1280x720 frame (x 400-880, y 320-560: horizon, far trees, no overlays, little of the
# expansion flow of the near roadside, which swamps the yaw at the edges), at half size
W, H = 240, 120


def yaw(video, cache):
    cmd = ["ffmpeg", "-v", "error", "-i", video, "-vf", f"crop=480:240:400:320,scale={W}:{H},format=gray",
           "-f", "rawvideo", "-"]
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, bufsize=10**8)
    win = np.outer(np.hanning(H), np.hanning(W)).astype(np.float32)
    prev, out = None, []
    while len(b := p.stdout.read(W * H)) == W * H:
        f = np.frombuffer(b, np.uint8).reshape(H, W).astype(np.float32)
        F = np.fft.rfft2((f - f.mean()) * win)
        if prev is not None:
            R = prev * np.conj(F)
            R /= np.abs(R) + 1e-3 * np.abs(R).mean() + 1e-9
            c = np.fft.fftshift(np.fft.irfft2(R, s=(H, W)))
            iy, ix = np.unravel_index(np.argmax(c), c.shape)
            dx = ix - W // 2
            if 0 < ix < W - 1:  # parabolic sub-pixel peak
                l, z, r = c[iy, ix - 1], c[iy, ix], c[iy, ix + 1]
                dx += 0.5 * (l - r) / (l + r - 2 * z - 1e-12)
            out.append((dx, iy - H // 2, c[iy, ix]))
        prev = F
    np.save(cache, np.array(out))


def lambert08(lon, lat):
    a, f = 6378137.0, 1 / 298.257222101
    e = np.sqrt(2 * f - f * f)
    p1, p2, p0, l0 = map(np.radians, (49.833333333, 51.166666667, 50.797815, 4.359215833))
    m = lambda p: np.cos(p) / np.sqrt(1 - e * e * np.sin(p) ** 2)
    t = lambda p: np.tan(np.pi / 4 - p / 2) / ((1 - e * np.sin(p)) / (1 + e * np.sin(p))) ** (e / 2)
    n = (np.log(m(p1)) - np.log(m(p2))) / (np.log(t(p1)) - np.log(t(p2)))
    F = m(p1) / (n * t(p1) ** n)
    r0, r = a * F * t(p0) ** n, a * F * t(np.radians(lat)) ** n
    th = n * (np.radians(lon) - l0)
    return 649328 + r * np.sin(th), 665262 + r0 - r * np.cos(th)


_job = None
_anchors = None


def _run(i):
    return _job(_anchors[i])


def where_route(binary, stage, route, ds):
    """Driveline s -> route metres as `rbr-track-maker where` has them, every 10 m. segment.sh and `where --alignment` read an
    alignment.json through this, so writing it this way makes them return the matched driveline s (the polyline arc used for
    the landmark map falls up to 15 m short of it by 13 km)."""
    g = np.arange(0, ds[-1], 10.0)
    r = [json.loads(subprocess.run([binary, "where", "--stage", stage, "--route", route, "--s", str(v), "--json"],
                                   capture_output=True, text=True, check=True).stdout)["route_m"] for v in g]
    return lambda s: np.interp(s, g, np.maximum.accumulate(np.array(r)))


def icons(video):
    side = 90
    cmd = ["ffmpeg", "-v", "error", "-i", video, "-vf", f"fps=5,crop=180:180:0:0,scale={side}:{side}",
           "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    a = np.frombuffer(subprocess.run(cmd, stdout=subprocess.PIPE).stdout, np.uint8).reshape(-1, side, side, 3)
    red = ((a[..., 0] > 170) & (a[..., 1] < 70) & (a[..., 2] < 70)).mean(axis=(1, 2))
    on = np.flatnonzero(np.diff(np.r_[0, red > 0.15, 0]))
    for i, j in zip(on[::2], on[1::2]):
        print(f"{i / 5:7.1f} {j / 5:7.1f} {red[i:j].max():.2f}")


def align(ref, cache, driveline, origin, out, tubes, loo=False, wv=0.5, sig=(25.0, 100.0), fixed=None, hand=None, where=None, holdout=None, bias_m=0.0,
          route=None, span=(9.5, 1012.0), vmax=24.0):
    global _anchors
    ref = Path(ref)
    route = Path(route) if route else ref.parent / "sources/route-rally-maps.geojson"
    old = json.load(open(ref / "alignment-landmarks.json"))
    # driveline
    D = np.array([[float(v) for v in m.group(1).split(",")] for l in open(driveline) if (m := re.match(r"K\d+=(.*)", l))])
    ds = D[:, 6]
    # route polyline (local metres), arc length, and its projection onto the driveline (route s -> driveline s)
    g = json.load(open(route))
    c = np.array(g["features"][0]["geometry"]["coordinates"])
    x, y = lambert08(c[:, 0], c[:, 1])
    P = np.c_[x - origin[0], y - origin[1]]
    rs = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(P, axis=0).T))])
    dist, idx = cKDTree(D[:, :2]).query(P)
    route2dl = np.maximum.accumulate(gaussian_filter1d(ds[idx], 3))
    # dl -> route: invert on the part where the route follows the driveline
    ok = dist < 8
    dl2route = lambda s: np.interp(s, route2dl[ok], rs[ok])
    # heading on a 1 m grid (driveline smoothed over ~5 m), radians, unwrapped
    G = np.arange(0, ds[-1] + 1e-9, 1.0)
    px, py = (gaussian_filter1d(D[:, k], 2) for k in (0, 1))
    psi = np.unwrap(np.arctan2(np.gradient(np.interp(G, ds, py)), np.gradient(np.interp(G, ds, px))))
    # camera heading, 0.5 s grid
    sh = np.load(cache)
    fps, (t0, t1), dt = 30.0, span, 0.5
    T = np.arange(t0, t1 + 1e-9, dt)
    dx = sh[:, 0]
    k, bias = -0.16, 0.0  # deg/px and px/frame, refitted after each pass (first guess from the hairpins at 7.5-8.0 km)

    def theta(k, bias):
        cum = np.concatenate([[0], np.cumsum(dx - bias)]) * k
        return np.interp(T, np.arange(len(cum)) / fps, np.radians(cum))

    # tube: the landmark map, in driveline distance
    mt = np.array(old["map"])
    centre = np.interp(np.interp(T, mt[:, 0], mt[:, 1]), rs, route2dl)

    # soft anchors: (time index, driveline distance, sigma m); high 25 m, medium 60 m, low none
    SIG = {"high": sig[0], "medium": sig[1]}
    anchors = [(int(round((a["t"] - t0) / dt)), float(np.interp(a["s"], rs, route2dl)), SIG[a["confidence"]], a)
               for a in old["anchors"] if a["confidence"] in SIG and t0 < a["t"] <= t1]  # not the start icon: the car may wait
    if hand:  # hand-confirmed landmarks in driveline s: {"anchors": [{"t": video s, "s": driveline s, "sigma": m, "label": ...}]}
        anchors += [(int(round((a["t"] - t0) / dt)), float(a["s"]) + bias_m, float(a["sigma"]), {**a, "confidence": "hand"})
                    for a in json.load(open(hand))["anchors"]]
    _anchors = anchors

    def viterbi(th, tube, v0, wv, skip=None):
        dth = np.diff(th)
        n = len(G)
        cost = np.full(n, np.inf)
        j0 = np.abs(G - centre[0]) < 150  # the car starts near the map's first point (Chevron 2024: route 0, the start line at driveline 50)
        cost[j0] = 0
        back = np.zeros((len(dth), n), np.int16)
        dd = np.arange(0, int(vmax * dt) + 1)  # 0..12 m per 0.5 s = 0..24 m/s; standing only in the first 30 s (waiting at the line)
        prior = np.r_[0.0, wv * np.log(dd[1:] / dt / v0) ** 2]
        for i, d in enumerate(dth):
            new = np.full(n, np.inf)
            arg = np.zeros(n, np.int16)
            for a in dd:
                if a == 0 and i >= 60:
                    continue
                e = d - (psi[a:] - psi[:len(psi) - a])
                step = cost[:len(cost) - a] + np.log1p((e / np.radians(2.5)) ** 2) + prior[a]
                m = step < new[a:]
                new[a:][m] = step[m]
                arg[a:][m] = a
            new[np.abs(G - centre[i + 1]) > tube] = np.inf
            for ai, ad, sg, a in anchors:
                if ai == i + 1 and a is not skip:
                    new += 2 * ((G - ad) / sg) ** 2
            cost, back[i] = new, arg
        j = int(np.argmin(np.where(np.abs(G - centre[-1]) < 150, cost, np.inf)))
        path = [j]
        for i in range(len(dth) - 1, -1, -1):
            j -= int(back[i, j])
            path.append(j)
        return G[np.array(path[::-1])]

    path = None
    for it, tube in enumerate(tubes if fixed is None else []):
        path = viterbi(theta(k, bias), tube, 13.5, wv)
        # refit scale and bias: heading change over 5 s windows vs driveline change along the path
        w = int(5 / dt)
        cumx = np.interp(T, np.arange(len(dx) + 1) / fps, np.concatenate([[0], np.cumsum(dx)]))
        A = np.c_[cumx[w:] - cumx[:-w], np.full(len(T) - w, 5 * fps)]
        b = np.degrees(psi[path.astype(int)][w:] - psi[path.astype(int)][:-w])
        sol = np.linalg.lstsq(A, b, rcond=None)[0]
        k, kb = sol
        bias = -kb / k if k else 0.0
        print(f"pass {it}: k={k:.4f} deg/px (FOV~{abs(k) * W:.0f} deg over {W} px), bias={bias:.3f} px/frame", file=sys.stderr)
    if fixed:
        k, bias = fixed
    path = viterbi(theta(k, bias), tubes[-1], 13.5, wv)
    path = np.maximum.accumulate(gaussian_filter1d(path, 2)) - bias_m  # the hand anchors were fitted at s + bias_m
    if where:
        dl2route = where_route(where[0], where[1], str(route), ds)
    route_s = dl2route(path)
    # heading residual over 5 s windows by km: camera heading change minus driveline heading change on the path
    w = int(5 / dt)
    thv, thd = theta(k, bias), np.interp(path, G, psi)
    r = np.degrees((thv[w:] - thv[:-w]) - (thd[w:] - thd[:-w]))
    c = np.degrees(thd[w:] - thd[:-w])
    km = (path[w:] // 1000).astype(int)
    print("heading residual by km: km rms_residual_deg rms_driveline_change_deg", file=sys.stderr)
    for q in range(km.max() + 1):
        if (km == q).any():
            print(f"  {q:2d} {np.sqrt(np.mean(r[km == q] ** 2)):5.1f} {np.sqrt(np.mean(c[km == q] ** 2)):5.1f}", file=sys.stderr)
    if loo:
        # leave-one-out: drop each high/medium anchor (k and bias stay fixed), read the path at its time
        import multiprocessing as mp
        global _job
        _job = lambda an: float(np.interp(an[3]["t"], T, (lambda p: p - bias_m if an[3]["confidence"] == "hand" else dl2route(p))(
            viterbi(theta(k, bias), tubes[-1], 13.5, wv, an[3]))))
        with mp.get_context("fork").Pool(8) as pool:
            got = pool.map(_run, range(len(anchors)))
        e = np.array([g - an[3]["s"] for g, an in zip(got, anchors)])
        for conf in ("high", "medium", "hand"):
            ee = np.array([x for x, an in zip(e, anchors) if an[3]["confidence"] == conf])
            print(f"LOO {conf}: n={len(ee)} median|err|={np.median(abs(ee)):.0f} m max={abs(ee).max():.0f} m", file=sys.stderr)
        for g, an in zip(got, anchors):
            print(f"  LOO t={an[3]['t']:7.1f} anchor {an[3]['s']:7.0f} predicted {g:7.0f} diff {g - an[3]['s']:+5.0f} ({an[3]['confidence']})", file=sys.stderr)
    res = {"t": T, "dl": path, "route": route_s}
    # leave-one-out style check against the landmark anchors
    rows = []
    for a in old["anchors"]:
        if a["t"] < t0 or a["t"] > t1:
            continue
        r = float(np.interp(a["t"], T, route_s))
        rows.append((a["confidence"], a["t"], a["s"], r - a["s"]))
    for conf in ("high", "medium", "low"):
        e = np.array([r[3] for r in rows if r[0] == conf])
        if len(e):
            print(f"{conf}: n={len(e)} median|err|={np.median(abs(e)):.0f} m max={abs(e).max():.0f} m mean={e.mean():.0f}", file=sys.stderr)
    for r in rows:
        print(f"  t={r[1]:7.1f} anchor {r[2]:7.0f} new {r[2] + r[3]:7.0f} diff {r[3]:+5.0f} ({r[0]})", file=sys.stderr)
    if holdout:  # landmarks kept out of the fit: the path's driveline s at their time against theirs
        for a in json.load(open(holdout))["anchors"]:
            print(f"  HOLDOUT t={a['t']:7.1f} landmark {a['s']:7.0f} path {np.interp(a['t'], T, path):7.0f} diff {np.interp(a['t'], T, path) - a['s']:+5.0f} ({a.get('label', '')[:40]})", file=sys.stderr)
    v = np.diff(route_s) / dt
    print(f"speed m/s: min {v.min():.1f} p5 {np.percentile(v, 5):.1f} median {np.median(v):.1f} p95 {np.percentile(v, 95):.1f} max {v.max():.1f}", file=sys.stderr)
    tt = np.arange(0, int(np.ceil(t1)) + 1)
    m = [[float(t), round(float(np.interp(t, T, route_s)), 1)] for t in tt]
    json.dump({"video": old["video"], "route": old["route"],
               "method": "scripts/video-align.py: camera yaw (phase correlation) matched to driveline heading, Viterbi",
               "map": m}, open(out, "w"), indent=1)
    np.savez(Path(cache).with_suffix(".path.npz"), **res)


ap = argparse.ArgumentParser()
sp = ap.add_subparsers(dest="cmd", required=True)
a = sp.add_parser("yaw"); a.add_argument("video"); a.add_argument("cache")
b = sp.add_parser("align"); b.add_argument("ref"); b.add_argument("cache"); b.add_argument("driveline")
b.add_argument("ox", type=float); b.add_argument("oy", type=float); b.add_argument("--out", default="/tmp/alignment-new.json")
b.add_argument("--wv", type=float, default=0.5, help="weight of the log-speed prior")
b.add_argument("--sig", default="25,100", help="anchor sigma in m: high,medium")
b.add_argument("--fixed", help="K,BIAS: skip the refit (deg/px, px/frame)")
b.add_argument("--loo", action="store_true")
b.add_argument("--hand", help="alignment-hand.json: hand-confirmed landmarks (t, driveline s, sigma) added as soft anchors")
b.add_argument("--holdout", help="alignment-holdout.json: landmarks left out of the fit, their error against the path is printed")
b.add_argument("--bias", type=float, default=0.0, help="m: the matched path runs this far ahead of the hand landmarks everywhere "
               "(an unknown start position carries through the Viterbi); anchors are fitted at s + BIAS and the path written minus it")
b.add_argument("--where", nargs=2, metavar=("BIN", "STAGE"), help="rbr-track-maker binary and built stage: write the route metres "
               "as its `where` has them (what segment.sh converts back)")
b.add_argument("--tubes", default="800,800", help="tube half-widths in m around the landmark map, one per fit pass")
b.add_argument("--route", help="the route file the landmarks' metres are along (default REFERENCE_DIR/../sources/route-rally-maps.geojson)")
b.add_argument("--span", default="9.5,1012", help="T0,T1: the video seconds the stage is driven in")
b.add_argument("--vmax", type=float, default=24.0, help="the fastest the car goes, m/s")
c = sp.add_parser("icons"); c.add_argument("video")
o = ap.parse_args()
if o.cmd == "yaw":
    yaw(o.video, o.cache)
elif o.cmd == "icons":
    icons(o.video)
else:
    align(o.ref, o.cache, o.driveline, (o.ox, o.oy), o.out, [float(v) for v in o.tubes.split(',')], o.loo, o.wv, [float(v) for v in o.sig.split(',')],
          [float(v) for v in o.fixed.split(',')] if o.fixed else None, o.hand, o.where, o.holdout, o.bias,
          o.route, tuple(float(v) for v in o.span.split(',')), o.vmax)
