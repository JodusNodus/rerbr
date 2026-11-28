#!/usr/bin/env python3
"""Per-spot video-vs-render scores for a sweep (or segment) folder. numpy + PIL only.

    python3 -I scripts/track-maker/sweep-score.py SWEEP [SWEEP...] [--against OLD] [--threshold T]

Scores every spot of each sweep folder (sheets dNNNNN.png = full-stage driveline s, or segment
folders' dNNNNN.png) into scores.csv, and writes/prints a short summary (summary.txt). With --against,
the first sweep is also differenced spot-by-spot against OLD (a per-spot delta table; regressions with
(new - old) overall over T, default 0.05, are flagged).

Inputs per spot: work/vNNNNN.jpg (video) and work/rNNNNN+0.png (render) when present, else the sheet
dNNNNN.png split into video (top) and render (bottom). All panels are cropped to rows 0-647 (the video's
bottom 72 rows are the organiser's banner).

Metrics (video V vs render R):
  non-sky luma medians + ratio (sky = luma>105 and near-grey, MaxFilter-cleaned; non-sky excludes
    pixels sky in either image);
  non-sky saturation medians (sat = (max-min)/max);
  sky luma medians + ratio (over pixels sky in either image);
  hue histogram distance (total variation, 12 bins) in the vegetation band (rows 60-440, non-sky,
    sat > 0.10);
  edge/structure: gradient-magnitude histogram distance (TV, 16 bins, on luma downscaled to 160x81)
    + mean-gradient ratio;
  road-region colour: median RGB over the projected +-2.8 m road corridor 2-90 m ahead (the same
    geometry the d*.json label sheets draw; the camera is the sheets': position, heading over +-10 m,
    height 1.2, pitch 16.5, fov 100), as mean-abs channel difference (0-255) + luma ratio;
  overall = mean of six 0..1-ish terms (lower is better): |log luma ratio|, |sat diff|x2, |log sky
    ratio|, hue TV, gradient TV, road diff/64 (each clipped to 1).

scores.csv columns: s, n (non-sky pixels), v_luma, r_luma, luma_ratio, v_sat, r_sat, v_sky, r_sky,
sky_ratio, hue_tv, grad_tv, grad_ratio, road_d, road_ratio, overall.
"""
import argparse, csv, json, math, os, sys
from bisect import bisect_left
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

W, CROP = 1280, 648  # sheets show rows 0-647 only
ROOT = Path(__file__).resolve().parent.parent.parent
TRACKS = Path.home() / ".local/share/rerbr/tracks"


def luma(a):
    return 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]


def sat(a):
    mx = a.max(-1)
    with np.errstate(divide="ignore", invalid="ignore"):
        s = np.where(mx > 0, (mx - a.min(-1)) / np.maximum(mx, 1e-9), 0.0)
    return s


def hue_deg(a):
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    mx, mn = np.maximum(np.maximum(r, g), b), np.minimum(np.minimum(r, g), b)
    d = mx - mn
    h = np.zeros_like(mx)
    m = d > 1e-9
    r3 = (mx == r) & m
    h[r3] = ((g[r3] - b[r3]) / d[r3]) % 6.0
    g3 = (mx == g) & m
    h[g3] = (b[g3] - r[g3]) / d[g3] + 2.0
    b3 = (mx == b) & m
    h[b3] = (r[b3] - g[b3]) / d[b3] + 4.0
    return (h * 60.0) % 360.0


def sky_mask(a):
    mx, mn, l = a.max(-1), a.min(-1), luma(a)
    s = (l > 105) & ((mx - mn) < 0.16 * mx + 8)
    return np.asarray(Image.fromarray((s * 255).astype("uint8")).filter(ImageFilter.MaxFilter(9))) > 0


def tv(a, b):
    a = np.asarray(a, float) / max(a.sum(), 1e-9)
    b = np.asarray(b, float) / max(b.sum(), 1e-9)
    return 0.5 * float(np.abs(a - b).sum())


def driveline(path):
    import re
    rows = [[float(v) for v in m.group(1).split(",")] for l in open(path) if (m := re.match(r"K\d+=(.*)", l))]
    return np.array(rows)


def camera(D, s, height=1.2, pitch=16.5, fov=100.0):
    x, y, z = (np.interp(s, D[:, 6], D[:, i]) for i in range(3))
    a, b = (np.array([np.interp(t, D[:, 6], D[:, i]) for i in range(3)]) for t in (s - 10, s + 10))
    d = b - a
    yaw = math.atan2(d[0], d[1])
    el = math.atan2(d[2], math.hypot(d[0], d[1])) + math.radians(pitch)
    f = np.array([math.sin(yaw) * math.cos(el), math.sin(el), math.cos(yaw) * math.cos(el)])
    fh = math.hypot(f[0], f[2]) or 1.0
    r = np.array([f[2] / fh, 0.0, -f[0] / fh])
    u = np.cross(r, f)
    if u[1] < 0:
        u = -u
    fx = (W / 2) / math.tan(math.radians(fov) / 2)
    return np.array([x, z + height, y]), f, r, u, fx


def road_mask(D, s, shape, half=2.8):
    """Projected +-half m road corridor 2-90 m ahead, in the 1280x648 panel."""
    e, f, r, u, fx = camera(D, s)
    pts = []
    for t in np.arange(2.0, 90.0, 1.5):
        x, y, z = (np.interp(s + t, D[:, 6], D[:, i]) for i in range(3))
        dx = np.interp(s + t, D[:, 6], D[:, 3])
        dy = np.interp(s + t, D[:, 6], D[:, 4])
        n = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / n, dx / n
        for sg, lst in ((1, "L"), (-1, "R")):
            p = np.array([x + sg * half * nx, z, y + sg * half * ny]) - e
            fc = p @ f
            if fc < 0.5:
                continue
            pts.append((sg, t, 640 + fx * (p @ r) / fc, 360 - fx * (p @ u) / fc))
    L = [(px, py) for sg, t, px, py in pts if sg == 1]
    R = [(px, py) for sg, t, px, py in pts if sg == -1]
    m = Image.new("L", (W, CROP), 0)
    if len(L) > 2 and len(R) > 2:
        ImageDraw.Draw(m).polygon(L + R[::-1], fill=255)
    return np.asarray(m) > 0


def load_pair(folder, s):
    """Video, render float arrays cropped to rows 0-647."""
    w = folder / "work"
    vf = w / f"v{s:05d}.jpg"
    rf = None
    if w.is_dir():
        cands = sorted(w.glob(f"r{s:05d}+*.png")) or sorted(w.glob(f"r{s:05d}*.png"))
        rf = cands[0] if cands else None
    if vf.exists() and rf is not None:
        v = np.asarray(Image.open(vf).convert("RGB")).astype(float)
        r = np.asarray(Image.open(rf).convert("RGB")).astype(float)
    else:
        sh = folder / f"d{s:05d}.png"
        if not sh.exists():  # pre-dNNNNN piece folders named sheets rNNNNN
            sh = folder / f"r{s:05d}.png"
        if not sh.exists():
            return None, None
        sheet = Image.open(sh).convert("RGB")
        vw, vh = sheet.size
        cut = vh // 2
        v = np.asarray(sheet.crop((0, 0, vw, cut)).resize((W, CROP), Image.BILINEAR)).astype(float)
        r = np.asarray(sheet.crop((0, vh - cut, vw, vh)).resize((W, CROP), Image.BILINEAR)).astype(float)
    return v[:CROP], r[:CROP]


def score_spot(v, r, D, s):
    sky = sky_mask(v) | sky_mask(r)
    ns = ~sky
    n = int(ns.sum())
    if n < 2500:
        return None
    lv, lr = np.median(luma(v)[ns]), np.median(luma(r)[ns])
    sv, sr = np.median(sat(v)[ns]), np.median(sat(r)[ns])
    nsky = int(sky.sum())
    if nsky >= 1000:
        skyv, skyr = np.median(luma(v)[sky]), np.median(luma(r)[sky])
    else:
        skyv, skyr = float("nan"), float("nan")
    rows = np.arange(CROP)[:, None] * np.ones((1, W), int)
    veg = ns & (rows >= 60) & (rows < 440) & (sat(v) > 0.10) & (sat(r) > 0.10)
    if int(veg.sum()) >= 1000:
        hv, _ = np.histogram(hue_deg(v)[veg], bins=12, range=(0, 360))
        hr, _ = np.histogram(hue_deg(r)[veg], bins=12, range=(0, 360))
        hue = tv(hv, hr)
    else:
        hue = float("nan")
    gv = Image.fromarray(luma(v).astype("uint8")).resize((160, 81), Image.BILINEAR)
    gr = Image.fromarray(luma(r).astype("uint8")).resize((160, 81), Image.BILINEAR)
    mv = np.hypot(*np.gradient(np.asarray(gv, float)))
    mr = np.hypot(*np.gradient(np.asarray(gr, float)))
    bv, _ = np.histogram(mv, bins=16, range=(0, 25))
    br, _ = np.histogram(mr, bins=16, range=(0, 25))
    grad = tv(bv, br)
    grad_ratio = float(mr.mean() / max(mv.mean(), 1e-9))
    road = road_mask(D, s, v.shape) & ns
    if int(road.sum()) >= 200:
        mv_rgb = np.median(v[road].reshape(-1, 3), 0)
        mr_rgb = np.median(r[road].reshape(-1, 3), 0)
        road_d = float(np.abs(mv_rgb - mr_rgb).mean())
        road_ratio = float(luma(mr_rgb) / max(luma(mv_rgb), 1e-9))
    else:
        road_d, road_ratio = float("nan"), float("nan")
    terms = [
        min(abs(math.log(max(lr, 1) / max(lv, 1))), 1.0),
        min(abs(sr - sv) * 2, 1.0),
        min(abs(math.log(max(skyr, 1) / max(skyv, 1))) if nsky >= 1000 else 0.0, 1.0),
        min(hue if hue == hue else 0.5, 1.0),
        min(grad, 1.0),
        min(road_d / 64.0 if road_d == road_d else 0.5, 1.0),
    ]
    return {
        "s": s, "n": n, "v_luma": lv, "r_luma": lr, "luma_ratio": lr / max(lv, 1e-9),
        "v_sat": sv, "r_sat": sr, "v_sky": skyv, "r_sky": skyr,
        "sky_ratio": skyr / max(skyv, 1e-9) if nsky >= 1000 else float("nan"),
        "hue_tv": hue, "grad_tv": grad, "grad_ratio": grad_ratio,
        "road_d": road_d, "road_ratio": road_ratio, "overall": sum(terms) / len(terms),
    }


COLS = ["s", "n", "v_luma", "r_luma", "luma_ratio", "v_sat", "r_sat", "v_sky", "r_sky",
        "sky_ratio", "hue_tv", "grad_tv", "grad_ratio", "road_d", "road_ratio", "overall"]


def spot_list(folder, compare):
    if compare.get("frames"):
        return [int(f["distance"]) for f in compare["frames"]]
    out = set()
    for p in list(folder.glob("d*.png")) + list(folder.glob("r*.png")):
        try:
            out.add(int(p.stem[1:6]))
        except ValueError:
            pass
    return sorted(out)


def stage_driveline(folder, compare):
    for key in ("camera_stage", "stage"):
        p = Path(str(compare.get(key, "")))
        if not p.is_dir():
            p = TRACKS / str(compare.get(key, ""))
        dl = p / "driveline.ini"
        if dl.exists():
            return driveline(dl)
    raise SystemExit(f"{folder}: no stage driveline found (compare.json stage/camera_stage)")


def score_folder(folder):
    folder = Path(folder)
    compare = json.load(open(folder / "compare.json"))
    D = stage_driveline(folder, compare)
    rows = []
    for s in spot_list(folder, compare):
        v, r = load_pair(folder, s)
        if v is None:
            print(f"  s {s}: no panels, skipped")
            continue
        row = score_spot(v, r, D, float(s))
        if row is None:
            print(f"  s {s}: too few non-sky pixels, skipped")
            continue
        rows.append(row)
        print(f"  s {s}: overall {row['overall']:.3f} luma {row['luma_ratio']:.2f}"
              f" hue {row['hue_tv']:.2f} grad {row['grad_tv']:.2f} road {row['road_d']:.1f}")
    with open(folder / "scores.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=COLS)
        w.writeheader()
        for row in rows:
            w.writerow({k: (round(row[k], 4) if isinstance(row[k], float) else row[k]) for k in COLS})
    return rows


def summarize(folder, rows):
    import datetime
    o = np.array([r["overall"] for r in rows])
    lr = np.array([r["luma_ratio"] for r in rows])
    hu = np.array([r["hue_tv"] for r in rows if r["hue_tv"] == r["hue_tv"]])
    rd = np.array([r["road_d"] for r in rows if r["road_d"] == r["road_d"]])
    worst = sorted(rows, key=lambda r: -r["overall"])[:5]
    lines = [
        f"sweep-score {datetime.date.today().isoformat()} {folder}",
        f"spots: {len(rows)}",
        f"overall: median {np.median(o):.3f} mean {o.mean():.3f} p90 {np.quantile(o, 0.9):.3f}",
        f"luma ratio R/V: median {np.median(lr):.2f}",
        f"hue TV: median {np.median(hu):.2f}" if len(hu) else "hue TV: n/a",
        f"road |dRGB|: median {np.median(rd):.1f}" if len(rd) else "road: n/a",
        "worst: " + ", ".join(f"{r['s']} ({r['overall']:.2f})" for r in worst),
    ]
    text = "\n".join(lines) + "\n"
    open(Path(folder) / "summary.txt", "w").write(text)
    return text


def against(new_folder, old_folder, threshold):
    new = {int(float(r["s"])): r for r in csv.DictReader(open(Path(new_folder) / "scores.csv"))}
    old = {int(float(r["s"])): r for r in csv.DictReader(open(Path(old_folder) / "scores.csv"))}
    common = sorted(set(new) & set(old))
    if not common:
        print(f"no common spots between {new_folder} and {old_folder}")
        return
    def num(x, spec):
        try:
            v = float(x)
        except (ValueError, TypeError):
            return "n/a"
        return ("%" + spec) % v if v == v else "n/a"

    print(f"{'s':>6} {'old':>6} {'new':>6} {'delta':>7}  d_luma d_hue d_road")
    regs = 0
    for s in common:
        a, b = old[s], new[s]
        try:
            do = float(b["overall"]) - float(a["overall"])
            dl = float(b["luma_ratio"]) - float(a["luma_ratio"])
            dh = float(b["hue_tv"]) - float(a["hue_tv"])
            dr = float(b["road_d"]) - float(a["road_d"])
        except ValueError:
            continue
        flag = " REGRESSION" if do > threshold else ""
        if flag:
            regs += 1
        print(f"{s:>6} {num(a['overall'], '.3f'):>6} {num(b['overall'], '.3f'):>6} {num(do, '+.3f'):>7}  "
              f"{num(dl, '+.2f')} {num(dh, '+.2f')} {num(dr, '+.1f')}{flag}")
    print(f"{len(common)} common spots, {regs} regressions over +{threshold}")
    with open(Path(new_folder) / "deltas.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["s", "old_overall", "new_overall", "delta", "d_luma_ratio", "d_hue_tv", "d_road_d", "regression"])
        for s in common:
            a, b = old[s], new[s]
            try:
                do = float(b["overall"]) - float(a["overall"])
                w.writerow([s, a["overall"], b["overall"], round(do, 4),
                            round(float(b["luma_ratio"]) - float(a["luma_ratio"]), 4),
                            round(float(b["hue_tv"]) - float(a["hue_tv"]), 4),
                            round(float(b["road_d"]) - float(a["road_d"]), 4), do > threshold])
            except ValueError:
                pass


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("sweeps", nargs="+", help="sweep folders (each with compare.json + work/ or d*.png)")
    ap.add_argument("--against", default=None, help="older sweep folder: print a per-spot delta table")
    ap.add_argument("--threshold", type=float, default=0.05, help="overall-delta regression flag (default 0.05)")
    a = ap.parse_args()
    for sw in a.sweeps:
        print(f"scoring {sw}")
        rows = score_folder(sw)
        if not rows:
            print("no spots scored")
            continue
        print(summarize(sw, rows))
    if a.against:
        if not a.sweeps:
            sys.exit("--against needs a sweep to compare")
        against(a.sweeps[0], a.against, a.threshold)


main()
