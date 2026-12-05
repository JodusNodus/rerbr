#!/usr/bin/env python3
"""Adds the road's edge trees to a stage's baked trees without re-detecting the rest.

  edge-trees.py STAGE_DIR OUT.json [FROM_KM TO_KM]

Until 5 Dec the bake (`rbr-track-maker trees`, `trees::off_road`) dropped every tree within the road half width + 1 m
(5.5 m) of the route line; it now drops trees, as shrubs, within 3 m. A full rebake could move trees the stage's hand edits
were placed against, so this writes OUT = the stage's bake/trees.json unchanged plus only the trees the new rule keeps and
the old one dropped: the trees of a bake at road half 4.5 (the default) that a bake at road half 7 (beyond 5.5 m, the old
rule) lacks. Both bakes run over the stage's route, from, to and margin (FROM_KM TO_KM narrow it), on the stage's LiDAR,
with the release binary (build it first: cargo build --release -p rbr-track-maker). Detection is deterministic: the
road-half-7 bake reproduces the stage's trees (Chevron 9.35-10.15 km: 4005 of 4005, none new). Prints the trees added per
route km. Writes nothing into STAGE_DIR (the bakes go to a temporary folder beside OUT).
"""
import json, math, os, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if len(sys.argv) not in (3, 5):
    sys.exit(__doc__)
stage, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
if stage in out.parents:
    sys.exit("edge-trees.py: OUT must not be inside the stage folder")


def get(key):
    return subprocess.run([sys.executable, "-I", ROOT / "scripts/track-maker/stage.py", stage, "get", key],
                          check=True, capture_output=True, text=True).stdout.strip()


route, lidar, margin = get("route"), get("lidar"), get("margin") or "0"
lo, hi = (sys.argv[3], sys.argv[4]) if len(sys.argv) == 5 else (get("from"), get("to"))
cfg = json.load(open(stage / "stage.json"))
existing = json.load(open(stage / cfg["bake"]["trees"]))
binary = ROOT / "target/release/rbr-track-maker"


def bake(half, folder):
    f = Path(folder) / f"trees-{half}.json"
    subprocess.run([binary, "trees", "--route", route, "--from", lo, "--to", hi, "--margin", margin, "--lidar", lidar,
                    "--road-half-width", str(half), "--out", f], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return json.load(open(f))["trees"]


with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
    new, old = bake(4.5, tmp), bake(7, tmp)
seen = {(t["e"], t["n"]) for t in old} | {(t["e"], t["n"]) for t in existing["trees"]}
added = [t for t in new if t["kind"] != "shrub" and (t["e"], t["n"]) not in seen]
existing["trees"] = existing["trees"] + added
out.write_text(json.dumps(existing))


def lambert(lon, lat):
    """EPSG:3812 (Belgian Lambert 2008) of a WGS84 point (GRS80; the build's `geo::to_lambert`)."""
    a, f = 6378137., 1 / 298.257222101
    e = math.sqrt(2 * f - f * f)
    p1, p2, p0, l0 = (math.radians(v) for v in (49.833333333333333, 51.166666666666667, 50.797815, 4.359215833333333))
    m = lambda p: math.cos(p) / math.sqrt(1 - (e * math.sin(p)) ** 2)
    t = lambda p: math.tan(math.pi / 4 - p / 2) / ((1 - e * math.sin(p)) / (1 + e * math.sin(p))) ** (e / 2)
    n = (math.log(m(p1)) - math.log(m(p2))) / (math.log(t(p1)) - math.log(t(p2)))
    F = m(p1) / (n * t(p1) ** n)
    r, r0 = a * F * t(math.radians(lat)) ** n, a * F * t(p0) ** n
    th = n * (math.radians(lon) - l0)
    return 649328. + r * math.sin(th), 665262. + r0 - r * math.cos(th)


line = [lambert(*c[:2]) for c in json.load(open(route))["features"][0]["geometry"]["coordinates"]]
arcs = [0.]
for a, b in zip(line, line[1:]):
    arcs.append(arcs[-1] + math.dist(a, b))


def km(e, n):
    best = (math.inf, 0.)
    for i, (a, b) in enumerate(zip(line, line[1:])):
        dx, dy = b[0] - a[0], b[1] - a[1]
        u = max(0., min(1., ((e - a[0]) * dx + (n - a[1]) * dy) / (dx * dx + dy * dy or 1.)))
        d = math.hypot(e - a[0] - u * dx, n - a[1] - u * dy)
        best = min(best, (d, arcs[i] + u * (arcs[i + 1] - arcs[i])))
    return int(best[1] // 1000)


per = {}
for t in added:
    k = km(t["e"], t["n"])
    per[k] = per.get(k, 0) + 1
print(f"{out}: {len(existing['trees']) - len(added)} trees kept as baked, {len(added)} edge trees added")
print("added per route km: " + ", ".join(f"{k}-{k + 1}: {v}" for k, v in sorted(per.items())))
