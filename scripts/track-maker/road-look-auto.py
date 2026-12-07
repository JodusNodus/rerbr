#!/usr/bin/env python3
"""A stage's road look (`build --road-look`) from its trees: the starting layer for stretches nobody has set by hand.

  python3 -I scripts/track-maker/road-look-auto.py ROUTE.geojson TREES.json OUT.json [--keep HAND.json] [--osm DIR] [--step 125]

Without a road look the road is one pale colour in full light. This writes sections over the whole route (route
metres, every --step m): the light the road takes (`gain`) and the leaves on it (`litter`) from the trees of 6 m and
more within 15 m of the line (TREES: the `trees` command's file), and the asphalt's
detail (wheel tracks, wear, grain, normal map, dirt at the side roads' mouths). The rule is fitted on Chevron 2024's
60 sections read off the onboard video (r = -0.76 between log gain and the tree count): 0.45 in open country down to
0.13 in a closed wood, in seven steps so the road keeps few materials; leaves from 5 trees a station on.
--osm DIR (the stage cache's osm folder, there after a first build) paints the main roads: edge lines and a centre line
(dashed, solid on bends tighter than 150 m that turn 65 degrees or more) where the route runs 100 m or more on a primary or secondary way (Chevron's N645 is painted, its tertiary roads are not).
It also makes the unpaved stretches: 100 m or more on a way whose `surface` is loose (compacted, gravel, ground, dirt...) or
a `track` without one that is not grade 1 become sections with `grip` gravel or dirt (the surface id), a brown tint and
the rough condition; and the main roads' sections: `condition` new, few leaves, a darker tint (Theux 2026: 0.35-1.27 km and 2.47-2.96 km are forest tracks in the onboard).
A kept file's `character` list is the road read off the video in stretches: {from, to, and any of tint, condition, dirt,
litter, gain, grip, crown}, laid over the sections there (hand and generated). A village street's concrete gutter strips are
the build's `--gutters` list, not the look's. Its other hand lists (`verges`, `widths`, `rails`, `gutters`) are kept as they are.
--keep HAND.json keeps that file's own sections, markings and settings: only the stretches it leaves open are filled in
(what an earlier run generated there, marked `_trees`, is made again; OUT may be HAND). The paint is left off only where
HAND has markings of its own, not under every hand section (a section sets the asphalt, not the lines).
"""
import glob
import importlib.util
import json
import math
import sys
from pathlib import Path

GAINS = [0.13, 0.16, 0.20, 0.25, 0.31, 0.38, 0.45]
LOOK = {  # damp November asphalt; `albedo` fixes the colour the gains are measured against. Tint and contrast are from the
    # Spa 2026 onboards (road crops against shots, 29 spots on Chevron): untinted the road rendered pale and mottled (luma
    # 113-178 whatever the gain) where the real lanes are an even mid grey, a touch cool; mouths 0.8 browned whole junctions.
    "tint": [0.66, 0.68, 0.72], "albedo": [0.72, 0.655, 0.59], "mouths": 0.3,
    "surface": {"tracks": 0.9, "leaves": 0.35, "grain": 0.5, "contrast": 0.15, "wear": 1.0},
    "finish": {"normal": 1.0, "paint": 0.7, "paint_fresh": 1.0},
}
# A painted main road is a resurfaced one: dark, even, no repairs or cracks, swept clean by traffic, whole white lines.
MAIN = {"condition": "new", "litter": 0.1, "tint": [0.82, 0.82, 0.84], "dirt": None}  # swept by its traffic


def stations(route):
    """The route every 2 m: (e, n, route metres)."""
    spec = importlib.util.spec_from_file_location("lidar_fetch", Path(__file__).resolve().parents[1] / "lidar-fetch.py")
    lidar = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(lidar)
    sys.modules["lidar_fetch"] = lidar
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
        if n >= 2.5:  # a lane under trees: wet soil and leaf mould along its edges, down its middle in a wood
            out[-1]["dirt"] = {"kind": "soil", "amount": 0.55 if n >= 5 else 0.35, "side": "both"}
    return out


GRAVEL = {"compacted", "gravel", "fine_gravel", "pebblestone", "unpaved"}
DIRT = {"ground", "dirt", "earth", "mud", "grass", "sand", "woodchips"}
# what a `character` entry sets on its sections (`crown` only where named: its default is the build's)
CHARACTER = ("tint", "condition", "dirt", "litter", "gain", "grip", "crown")
UNPAVED = {"tint": [0.85, 0.72, 0.56], "condition": "rough", "dirt": None}  # no mud coat: it is a pale dry film on tarmac, and drew a sand road


def main_road(tags):
    return tags.get("highway") in ("primary", "secondary")


def loose(tags):
    """The grip of a way's loose surface (gravel or dirt), None where it is paved."""
    surface = tags.get("surface")
    if surface in GRAVEL:
        return "gravel"
    if surface in DIRT or (surface is None and tags.get("highway") == "track" and tags.get("tracktype") != "grade1"):
        return "dirt"
    return False


def on_ways(points, osm, pick):
    """Route ranges of 100 m and more on a way `pick` (of its tags) is true for (the nearest within 13 m and 30 degrees of
    the route's heading: a published line runs up to 12 m beside its road, and at 9 m Chevron's main road lost its paint
    over 183 m), each with the values `pick` gave along it. A range runs on over up to 150 m without any way (a
    coarse route strays from a narrow track) and ends at a way `pick` is false for."""
    lidar = sys.modules["lidar_fetch"]
    segments, seen, cell, grid = [], set(), 40.0, {}
    for f in glob.glob(str(Path(osm) / "highways_*.json")):
        for w in json.load(open(f)).get("elements", []):
            if w["id"] not in seen and "geometry" in w:
                seen.add(w["id"])
                line = [lidar.lb08(n["lon"], n["lat"]) for n in w["geometry"]]
                segments += [(a, b, pick(w.get("tags", {}))) for a, b in zip(line, line[1:])]
    for i, (a, b, _) in enumerate(segments):
        for gx in range(int(min(a[0], b[0]) // cell), int(max(a[0], b[0]) // cell) + 1):
            for gy in range(int(min(a[1], b[1]) // cell), int(max(a[1], b[1]) // cell) + 1):
                grid.setdefault((gx, gy), []).append(i)
    runs, open_run = [], False
    for (x, y, s), (x1, y1, _) in zip(points[::5], points[5::5]):
        heading, best = math.atan2(y1 - y, x1 - x), (13.0, None)
        for gx in (-1, 0, 1):
            for gy in (-1, 0, 1):
                for i in grid.get((int(x // cell) + gx, int(y // cell) + gy), []):
                    a, b, main = segments[i]
                    dx, dy = b[0] - a[0], b[1] - a[1]
                    if not dx * dx + dy * dy:
                        continue
                    u = max(0, min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)))
                    d = math.hypot(x - a[0] - u * dx, y - a[1] - u * dy)
                    if d < best[0] and abs((math.atan2(dy, dx) - heading + math.pi / 2) % math.pi - math.pi / 2) < math.radians(30):
                        best = (d, main)
        if best[1] is not None and not best[1]:
            open_run = False
        elif best[1]:
            if open_run and s - runs[-1][1] <= 150:
                runs[-1][1] = s
                runs[-1][2].append(best[1])
            else:
                runs.append([s, s, [best[1]]])
            open_run = True
    return [[round(a), round(b), values] for a, b, values in runs if b - a >= 100]


def dressed(fill, runs, look):
    """The generated sections cut at the runs' ends, the parts inside a run with `look(values along the run)` over them:
    every run over a part, a later one's keys over an earlier one's (a `character` entry added later refines the list)."""
    out = []
    for s in fill:
        cuts = sorted({s["from"], s["to"], *(x for a, b, _ in runs for x in (a, b) if s["from"] < x < s["to"])})
        for lo, hi in zip(cuts, cuts[1:]):
            over = [look(v) for a, b, v in runs if a <= lo and hi <= b]
            out.append(dict(s, **{"from": lo, "to": hi}, **{k: v for o in over for k, v in o.items()}))
    return out


def bends(points, a, b, reach=20.0, radius=150.0, least=65.0):
    """The stretches of route a..b on a bend tighter than `radius` m (the heading's change between the chords `reach` m
    back and ahead), 20 m more at each end, 50 m and more long, bends under 40 m apart as one, that turn `least` degrees
    or more in all: where the centre line is solid. (Chevron 2026's N-road against its onboard every 125 m: the bends
    painted solid turn 49-141 degrees, the dashed ones 13-62; at 65 four of the six solid ones are found and no other.)"""
    k, on = int(reach / 2), []
    for i in range(k, len(points) - k):
        (x0, y0, _), (x1, y1, s), (x2, y2, _) = points[i - k], points[i], points[i + k]
        t = (math.atan2(y2 - y1, x2 - x1) - math.atan2(y1 - y0, x1 - x0) + math.pi) % (2 * math.pi) - math.pi
        if a <= s <= b and abs(t) > reach / radius:
            on.append([s - 40, s + 40])
    heading = [math.atan2(q[1] - p[1], q[0] - p[0]) for p, q in zip(points, points[1:])]
    turn = [(p[2], (h1 - h0 + math.pi) % (2 * math.pi) - math.pi) for p, h0, h1 in zip(points[1:], heading, heading[1:])]
    runs = [[max(a, lo + 20), min(b, hi - 20)] for lo, hi in merged(on)]
    return [[round(lo), round(hi)] for lo, hi in runs
            if hi - lo >= 50 and abs(sum(t for s, t in turn if lo <= s <= hi)) >= math.radians(least)]


def merged(ranges):
    out = []
    for lo, hi in sorted(ranges):
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out


def main(argv):
    args, keep, osm, step = [], None, None, 125.0
    while argv:
        a = argv.pop(0)
        if a == "--keep":
            keep = json.load(open(argv.pop(0)))
            keep.update({k: [v for v in keep.get(k, []) if "_trees" not in v and "_osm" not in v] for k in ("sections", "damp", "markings")})
        elif a == "--osm":
            osm = argv.pop(0)
        elif a == "--step":
            step = float(argv.pop(0))
        else:
            args.append(a)
    if len(args) != 3:
        sys.exit(__doc__)
    points, length = stations(args[0])
    auto = sections(points, tree_counts(points, json.load(open(args[1]))["trees"]), length, step)
    look = dict(LOOK, **{k: v for k, v in (keep or {}).items() if k not in ("sections", "damp", "markings")})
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
    tracks = on_ways(points, osm, loose) if osm else []
    fill = dressed(fill, tracks, lambda v: dict(UNPAVED, grip=max(set(v), key=v.count), _osm="unpaved"))
    mains = on_ways(points, osm, main_road) if osm else []
    marked = merged([m["from"], m["to"]] for m in (keep or {}).get("markings", []))
    centred = merged([m["from"], m["to"]] for m in (keep or {}).get("markings", []) if m["kind"] == "centre")
    # a stretch with a hand centre line is a main road too (an edge line alone is not: lanes have them at a house or a bend)
    fill = dressed(fill, mains + [[a, b, [True]] for a, b in centred], lambda _: dict(MAIN, _osm="main"))
    fill = [{k: v for k, v in s.items() if v is not None} for s in fill]
    # The road's character read off the video, over hand and generated sections alike (a generated one stays generated).
    read = [c for c in (keep or {}).get("character", []) if "_off" not in c]
    look["sections"] = dressed(sorted((keep or {}).get("sections", []) + fill, key=lambda s: s["from"]),
                               [[c["from"], c["to"], c] for c in read], lambda c: {k: c[k] for k in CHARACTER if k in c})
    # No damp patches are made (user, 4 Dec 2026: damp is the weather setting's, not baked in; dirt may be): a kept file's own stay.
    look["damp"] = sorted((keep or {}).get("damp", []), key=lambda d: d["from"])
    paint = []
    for a, b, _ in mains:  # only where no hand marking lies: a marked stretch has its own paint
        for h0, h1 in marked + [[math.inf, math.inf]]:
            if min(h0, b) - a >= 100:
                paint.append((a, min(h0, b)))
            a = max(a, h1)
            if a >= b:
                break
    centre = []  # dashed, solid on the bends (Chevron 2026's N-road: solid at 7.96, 8.71, 10.96, 12.21 km, dashes between)
    for a, b in paint:
        cuts = [a, *(x for run in bends(points, a, b) for x in run), b]
        centre += [{"kind": "centre", "from": lo, "to": hi, "style": "solid" if i % 2 else "dashed", "_osm": True}
                   for i, (lo, hi) in enumerate(zip(cuts, cuts[1:])) if hi - lo >= 10]
    look["markings"] = sorted((keep or {}).get("markings", []) + centre
        + [{"kind": "edge", "from": a, "to": b, "side": "both", "_osm": True} for a, b in paint], key=lambda m: m["from"])
    look["_generated"] = "road-look-auto.py: entries with _trees or _osm are generated, the others set by hand"
    json.dump(look, open(args[2], "w"), indent=1)
    by = {g: sum(s["to"] - s["from"] for s in fill if s["gain"] == g) for g in GAINS}
    print(f"{args[2]}: {len(fill)} generated sections over {sum(by.values())} m of {length:.0f} m"
          f" ({len(look['sections']) - len(fill)} kept), metres by gain {by}, {len(look['damp'])} kept damp stretches,"
          f" paint on {sum(b - a for a, b in paint)} m of main road,"
          f" unpaved {[(a, b, max(set(v), key=v.count)) for a, b, v in tracks]}")


main(sys.argv[1:])
