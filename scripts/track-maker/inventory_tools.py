#!/usr/bin/env python3
"""Helpers for the Chevron video inventory (local data only).

    python3 -I scripts/track-maker/inventory_tools.py dense [--step 25] [--radius 70]
        driveline distances (s) where OSM buildings within RADIUS of the line are dense: candidates for 25 m frames
    python3 -I scripts/track-maker/inventory_tools.py pos S AHEAD LATERAL   (lateral > 0 = right)
        map e, n (EPSG:3812) of a point AHEAD m along the driveline from s, LATERAL m to the right
    python3 -I scripts/track-maker/inventory_tools.py fill INVENTORY.json
        fill e, n of every object from the spot's route_m, ahead_m, lateral_m (pos "est")

Stage frame: tm-build.json origin (e0, n0); driveline.ini K lines are x, y, z, dir, s in stage metres, e = e0 + x, n = n0 + y.
Stage distance d = s - 50. Lateral: right of the travel direction; in inventory.json lateral_m is a magnitude with side left/right,
and signed (+ right) when side is ahead.
"""
import glob, json, math, re, sys
from pathlib import Path
import numpy as np

STAGE = Path.home() / ".local/share/rerbr/tracks/TM_chevron"
OSM = Path.home() / "rerbr-tracks/spa-chevron/cache/osm"


def driveline():
    rows = [[float(v) for v in m.group(1).split(",")] for l in open(STAGE / "driveline.ini") if (m := re.match(r"K\d+=(.*)", l))]
    return np.array(rows)


def origin():
    return json.load(open(STAGE / "tm-build.json"))["origin"]


def frame_at(D, s):
    """x, y, unit forward (x, y) at driveline s."""
    x, y = (np.interp(s, D[:, 6], D[:, i]) for i in (0, 1))
    a = np.array([np.interp(s - 5, D[:, 6], D[:, i]) for i in (0, 1)])
    b = np.array([np.interp(s + 5, D[:, 6], D[:, i]) for i in (0, 1)])
    f = (b - a) / (np.linalg.norm(b - a) + 1e-9)
    return x, y, f


def locate(D, o, s, ahead, lateral):
    """e, n of the point `ahead` m along the line from s (stepping along the line, not straight) and `lateral` right."""
    x, y, f = frame_at(D, s + ahead)
    right = np.array([f[1], -f[0]])
    return round(o[0] + x + right[0] * lateral, 1), round(o[1] + y + right[1] * lateral, 1)


def lcc2008(lat, lon):
    """Belgian Lambert 2008 (EPSG:3812), GRS80."""
    a, f = 6378137.0, 1 / 298.257222101
    e = math.sqrt(2 * f - f * f)
    p1, p2, p0, l0 = (math.radians(v) for v in (49.833333333333336, 51.166666666666664, 50.797815, 4.359215))
    m = lambda p: math.cos(p) / math.sqrt(1 - e * e * math.sin(p) ** 2)
    t = lambda p: math.tan(math.pi / 4 - p / 2) / ((1 - e * math.sin(p)) / (1 + e * math.sin(p))) ** (e / 2)
    n = (math.log(m(p1)) - math.log(m(p2))) / (math.log(t(p1)) - math.log(t(p2)))
    F = m(p1) / (n * t(p1) ** n)
    r = a * F * t(math.radians(lat)) ** n
    r0 = a * F * t(p0) ** n
    th = n * (math.radians(lon) - l0)
    return 649328.0 + r * math.sin(th), 665262.0 + r0 - r * math.cos(th)


def buildings():
    pts = []
    for f in glob.glob(str(OSM / "buildings_*.json")):
        for el in json.load(open(f)).get("elements", []):
            b = el.get("bounds")
            if b:
                pts.append(lcc2008((b["minlat"] + b["maxlat"]) / 2, (b["minlon"] + b["maxlon"]) / 2))
    return np.unique(np.round(np.array(pts), 1), axis=0)


def dense(step, radius):
    D, o = driveline(), origin()
    B = buildings() - np.array(o)
    out = []
    for s in np.arange(0, D[-1, 6], step):
        x, y, _ = frame_at(D, s)
        c = int((np.hypot(B[:, 0] - x, B[:, 1] - y) < radius).sum())
        out.append((float(s), c))
    return out


def main():
    cmd = sys.argv[1]
    if cmd == "dense":
        step = float(sys.argv[sys.argv.index("--step") + 1]) if "--step" in sys.argv else 25
        radius = float(sys.argv[sys.argv.index("--radius") + 1]) if "--radius" in sys.argv else 70
        for s, c in dense(step, radius):
            if c >= 3:
                print(f"{s:.0f} {c}")
    elif cmd == "pos":
        s, ah, lat = map(float, sys.argv[2:5])
        print(locate(driveline(), origin(), s, ah, lat))
    elif cmd == "fill":
        D, o = driveline(), origin()
        p = Path(sys.argv[2])
        inv = json.load(open(p))
        for sp in inv["spots"]:
            for ob in sp["objects"]:
                ob["e"], ob["n"] = locate(D, o, sp["route_m"], ob["ahead_m"], ob["lateral_m"] * (1 if ob["side"] == "right" else -1 if ob["side"] == "left" else 1))
                ob["pos"] = "est"
        json.dump(inv, open(p, "w"), indent=1)


if __name__ == "__main__":
    main()
