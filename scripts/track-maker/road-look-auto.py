#!/usr/bin/env python3
"""A stage's road look (`build --road-look`) from its trees: the starting layer for stretches nobody has set by hand.

  python3 -I scripts/track-maker/road-look-auto.py ROUTE.geojson TREES.json OUT.json [--keep HAND.json] [--step 125]

Without a road look the road is one pale colour in full light. This writes sections over the whole route (route
metres, every --step m): the light the road takes (`gain`) and the leaves on it (`litter`) from the trees of 6 m and
more within 15 m of the line (TREES: the `trees` command's file), damp patches where woods close in, and the asphalt's
detail (wheel tracks, wear, grain, normal map, dirt at the side roads' mouths). The rule is fitted on Chevron 2024's
60 sections read off the onboard video (r = -0.76 between log gain and the tree count): 0.45 in open country down to
0.13 in a closed wood, in seven steps so the road keeps few materials; leaves from 5 trees a station on.
--keep HAND.json keeps that file's own sections, markings and settings: only the stretches it leaves open are filled in
(what an earlier run generated there, marked `_trees`, is made again; OUT may be HAND).
"""
import importlib.util
import json
import math
import sys
from pathlib import Path

GAINS = [0.13, 0.16, 0.20, 0.25, 0.31, 0.38, 0.45]
LOOK = {  # Chevron 2024's settings (damp November asphalt); `albedo` fixes the colour the gains are measured against
    "tint": [1, 1, 1], "albedo": [0.72, 0.655, 0.59], "mouths": 0.8,
    "surface": {"tracks": 0.9, "leaves": 0.35, "grain": 0.5, "contrast": 0.3, "wear": 1.0},
    "finish": {"normal": 1.0, "paint": 0.3},
}


def stations(route):
    """The route every 2 m: (e, n, route metres)."""
    spec = importlib.util.spec_from_file_location("lidar_fetch", Path(__file__).resolve().parents[1] / "lidar-fetch.py")
    lidar = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(lidar)
    line, out, s = lidar.route_line(route), [], 0.0
    for a, b in zip(line, line[1:]):
        length = math.hypot(b[0] - a[0], b[1] - a[1])
        for i in range(max(1, int(length / 2)) if length else 0):
            t = i / max(1, int(length / 2))
            out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, s + length * t))
        s += length
    return out, s


def tree_counts(points, trees, reach=15.0, cell=15.0):
    grid = {}
    for t in trees:
        if t["height"] >= 6:
            grid.setdefault((int(t["e"] // cell), int(t["n"] // cell)), []).append((t["e"], t["n"]))
    out = []
    for x, y, _ in points:
        cx, cy = int(x // cell), int(y // cell)
        out.append(sum(math.hypot(e - x, n - y) <= reach
                       for gx in (-1, 0, 1) for gy in (-1, 0, 1) for e, n in grid.get((cx + gx, cy + gy), [])))
    return out


def sections(points, counts, length, step):
    """One section per `step` m: the mean tree count over the section and half a step either side."""
    out = []
    for k in range(math.ceil(length / step)):
        lo, hi = k * step, min((k + 1) * step, length)
        near = [c for (_, _, s), c in zip(points, counts) if lo - step / 2 <= s < hi + step / 2]
        n = sum(near) / max(1, len(near))
        gain = min(GAINS, key=lambda g: abs(math.log(g) - math.log(0.446) + 0.078 * n))
        out.append({"from": round(lo), "to": round(hi), "gain": gain, "litter": 0.9 if n >= 5 else 0.5 if n >= 2.5 else 0.1,
                    "_trees": round(n, 1)})
    return out


def merged(ranges):
    out = []
    for lo, hi in sorted(ranges):
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out


def main(argv):
    args, keep, step = [], None, 125.0
    while argv:
        a = argv.pop(0)
        if a == "--keep":
            keep = json.load(open(argv.pop(0)))
            keep.update({k: [v for v in keep.get(k, []) if "_trees" not in v] for k in ("sections", "damp")})
        elif a == "--step":
            step = float(argv.pop(0))
        else:
            args.append(a)
    if len(args) != 3:
        sys.exit(__doc__)
    points, length = stations(args[0])
    auto = sections(points, tree_counts(points, json.load(open(args[1]))["trees"]), length, step)
    look = dict(LOOK, **{k: v for k, v in (keep or {}).items() if k not in ("sections", "damp")})
    held = merged([s["from"], s["to"]] for s in (keep or {}).get("sections", []))
    fill = []
    for s in auto:  # what the hand sections leave open of each
        lo = s["from"]
        for a, b in held + [[math.inf, math.inf]]:
            if a > lo and min(a, s["to"]) - lo >= 10:
                fill.append(dict(s, **{"from": lo, "to": min(a, s["to"])}))
            lo = max(lo, b)
            if lo >= s["to"]:
                break
    look["sections"] = sorted((keep or {}).get("sections", []) + fill, key=lambda s: s["from"])
    damp = merged([s["from"], s["to"]] for s in fill if s["_trees"] >= 7)
    look["damp"] = sorted((keep or {}).get("damp", []) + [{"from": a, "to": b, "strength": 0.4, "_trees": True} for a, b in damp if b - a >= 200],
                          key=lambda d: d["from"])
    look["_generated"] = "road-look-auto.py: sections with _trees are generated, the others set by hand"
    json.dump(look, open(args[2], "w"), indent=1)
    by = {g: sum(s["to"] - s["from"] for s in fill if s["gain"] == g) for g in GAINS}
    print(f"{args[2]}: {len(fill)} generated sections over {sum(by.values())} m of {length:.0f} m"
          f" ({len(look['sections']) - len(fill)} kept), metres by gain {by}, {len(damp)} damp stretches")


main(sys.argv[1:])
