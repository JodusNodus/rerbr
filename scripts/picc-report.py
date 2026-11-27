#!/usr/bin/env python3
"""PICC poles against a poles file: matches within R m, offsets, misses, extras.
usage: picc-report.py PICC_DIR POLES.json [R]"""
import json, math, sys
d, pf = sys.argv[1], sys.argv[2]

def to_lambert(lon, lat):
    """EPSG:3812 as crates/rbr-track-maker/src/geo.rs."""
    a, f = 6378137.0, 1/298.257222101; e = math.sqrt(f*(2-f)); r = math.radians
    p1, p2 = r(49+50/60), r(51+10/60); p0 = r(50+47/60+52.134/3600); l0 = r(4+21/60+33.177/3600)
    m = lambda p: math.cos(p)/math.sqrt(1-e*e*math.sin(p)**2)
    t = lambda p: math.tan(math.pi/4-p/2)/((1-e*math.sin(p))/(1+e*math.sin(p)))**(e/2)
    n = (math.log(m(p1))-math.log(m(p2)))/(math.log(t(p1))-math.log(t(p2)))
    F = m(p1)/(n*t(p1)**n); rho0 = a*F*t(p0)**n; rho = a*F*t(r(lat))**n; th = n*(r(lon)-l0)
    return (649328+rho*math.sin(th), 665262+rho0-rho*math.cos(th))
def route3812(path):
    g = json.load(open(path)); out = []
    for f in g["features"]:
        if f["geometry"]["type"] != "LineString": continue
        c = f["geometry"]["coordinates"]; out += [to_lambert(x[0], x[1]) for x in (c if f["geometry"]["type"] == "LineString" else sum(c, []))]
    return out
def route_dist(p, route):
    return min(math.hypot(p[0]-q[0], p[1]-q[1]) for q in route[::3])

R = float(sys.argv[3]) if len(sys.argv) > 3 else 4.0
picc = [(f["geometry"]["x"], f["geometry"]["y"]) for f in json.load(open(f"{d}/layer-4.json"))["features"]
        if f["attributes"]["NATUR_CODE"] == "POT"]
ours = [(p["e"], p["n"]) for p in json.load(open(pf))["poles"]]
def nearest(p, qs):
    best = (1e9, None)
    for q in qs:
        r = math.hypot(p[0]-q[0], p[1]-q[1])
        if r < best[0]: best = (r, q)
    return best
mine = [nearest(p, ours)[0] for p in picc]
theirs = [nearest(p, picc)[0] for p in ours]
print("PICC poles", len(picc), "ours", len(ours))
for r in (1, 2, 4, 8): print(f"PICC pole with ours within {r} m:", sum(m <= r for m in mine), "  ours with PICC within", r, "m:", sum(t <= r for t in theirs))
off = sorted(m for m in mine if m <= R)
if off: print(f"matched within {R} m: n={len(off)} median {off[len(off)//2]:.2f} m, p90 {off[int(len(off)*.9)]:.2f} m")

# ---- against the video inventory (optional 4th argument: inventory.json) ----
if len(sys.argv) > 4:
    inv = json.load(open(sys.argv[4]))["spots"]
    def seg_dist(p, a, b):
        dx, dy = b[0]-a[0], b[1]-a[1]; L = dx*dx+dy*dy
        t = 0 if L == 0 else max(0, min(1, ((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L))
        return math.hypot(p[0]-a[0]-t*dx, p[1]-a[1]-t*dy)
    def line_dist(p, lines):
        return min((seg_dist(p, l[i], l[i+1]) for l in lines for i in range(len(l)-1)), default=1e9)
    def paths(layer, code):
        out = []
        for f in json.load(open(f"{d}/layer-{layer}.json"))["features"]:
            if f["attributes"]["NATUR_CODE"] == code: out += f["geometry"]["paths"]
        return out
    fences = paths(5, "CTR"); hedges = paths(15, "HAI")
    for kind, sub, near in (("prop", "pole", lambda p: min(math.hypot(p[0]-q[0], p[1]-q[1]) for q in picc)),
                            ("fence", "wood_post_wire", lambda p: line_dist(p, fences)),
                            ("fence", None, lambda p: line_dist(p, fences)),
                            ("hedge", None, lambda p: line_dist(p, hedges))):
        rows = {}
        for s in inv:
            for o in s["objects"]:
                if o["type"] == kind and (sub is None or o["subtype"] == sub) and "e" in o:
                    rows.setdefault(o["status"], []).append(near((o["e"], o["n"])))
        print(kind, sub or "all", "- video objects by status, with a PICC feature within 12 m (rough video positions):")
        for st, v in sorted(rows.items()): print(f"   {st:8} {sum(x <= 12 for x in v):4}/{len(v)}")

# ---- isolated trees, bank lines, hedges against our trees file (optional 5th argument: trees.json) ----
if len(sys.argv) > 5:
    t = [x for x in json.load(open(sys.argv[5]))["trees"] if x["kind"] != "shrub"]
    cells = {}
    for x in t: cells.setdefault((int(x["e"]//20), int(x["n"]//20)), []).append(x)
    def near_tree(p, r):
        out = []
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for x in cells.get((int(p[0]//20)+dx, int(p[1]//20)+dy), []):
                    dist = math.hypot(x["e"]-p[0], x["n"]-p[1])
                    if dist <= r: out.append((dist, x))
        return sorted(out, key=lambda a: a[0], reverse=True)
    route = route3812(sys.argv[6])
    ais = [(f["geometry"]["x"], f["geometry"]["y"]) for f in json.load(open(f"{d}/layer-14.json"))["features"]]
    ais = [p for p in ais if route_dist(p, route) <= 140]
    res = [near_tree(p, 6) for p in ais]
    print("PICC isolated trees", len(ais), "with a tree of ours within 3 m:", sum(any(a[0] <= 3 for a in r) for r in res),
          "within 6 m:", sum(bool(r) for r in res))
    # of those that match, our kind / height / crown
    import collections
    k = collections.Counter(min(r, key=lambda a: a[0])[1]["kind"] for r in res if r)
    h = sorted(min(r, key=lambda a: a[0])[1]["height"] for r in res if r)
    print("  nearest ours kind:", dict(k), "height median", h[len(h)//2] if h else None, "p10/p90", h[len(h)//10] if h else None, h[len(h)*9//10] if h else None)
    # ours that are 'solitary' (no other tree within 12 m) against PICC trees
    solo = [x for x in t if len(near_tree((x["e"], x["n"]), 12)) <= 1]
    pc = {}
    for p in ais: pc.setdefault((int(p[0]//20), int(p[1]//20)), []).append(p)
    def has_picc(x, r=6):
        return any(math.hypot(x["e"]-q[0], x["n"]-q[1]) <= r for dx in (-1,0,1) for dy in (-1,0,1) for q in pc.get((int(x["e"]//20)+dx, int(x["n"]//20)+dy), []))
    print("our solitary trees (no tree within 12 m)", len(solo), "with a PICC isolated tree within 6 m:", sum(has_picc(x) for x in solo))
    # banks: PICC bank top lines vs hedges lines not needed here

    # ---- hedges against our shrubs, banks and walls against the video ----
    sh = [x for x in json.load(open(sys.argv[5]))["trees"] if x["kind"] == "shrub"]
    sc = {}
    for x in sh: sc.setdefault((int(x["e"]//10), int(x["n"]//10)), []).append(x)
    def shrub_near(p, r):
        k = int(r//10)+1
        return any(math.hypot(x["e"]-p[0], x["n"]-p[1]) <= r for dx in range(-k, k+1) for dy in range(-k, k+1) for x in sc.get((int(p[0]//10)+dx, int(p[1]//10)+dy), []))
    def sample(paths, step=5):
        for pa in paths:
            for a, b in zip(pa, pa[1:]):
                L = math.hypot(b[0]-a[0], b[1]-a[1])
                for k in range(max(1, int(L//step))):
                    t = k*step/L if L else 0
                    yield (a[0]+t*(b[0]-a[0]), a[1]+t*(b[1]-a[1]))
    hs = [p for p in sample(hedges) if route_dist(p, route) <= 140]
    print("PICC hedge samples (5 m) within 140 m of route:", len(hs), "(%.0f m)" % (5*len(hs)), "with a shrub of ours within 4 m:", sum(shrub_near(p, 4) for p in hs))
    # our hedge-like shrubs: those in lines (>=3 shrubs within 5 m) not in a wood; against PICC hedge within 5 m
    hp = {}
    for p in sample(hedges, 2): hp.setdefault((int(p[0]//10), int(p[1]//10)), []).append(p)
    def hedge_near(x, r=5):
        return any(math.hypot(x["e"]-q[0], x["n"]-q[1]) <= r for dx in (-1,0,1) for dy in (-1,0,1) for q in hp.get((int(x["e"]//10)+dx, int(x["n"]//10)+dy), []))
    near_road = [x for x in sh if route_dist((x["e"], x["n"]), route) <= 30]
    print("our shrubs within 30 m of route:", len(near_road), "with PICC hedge within 5 m:", sum(hedge_near(x) for x in near_road))
    for name, paths in (("bank top/foot", [p for f in json.load(open(f"{d}/layer-32.json"))["features"] if f["attributes"]["NATUR_CODE"] in ("TAH","TAB") for p in f["geometry"]["paths"]]),):
        for st in ("ok", "missing", "wrong", "extra"):
            v = [line_dist((o["e"], o["n"]), paths) for s in inv for o in s["objects"] if o["type"] == "terrain" and o["subtype"] == "bank" and o["status"] == st and "e" in o]
            print(f"video bank '{st}': {sum(x <= 12 for x in v)}/{len(v)} with a PICC {name} line within 12 m")
    for kind in ("wall",):
        for st in ("ok", "missing", "wrong", "extra"):
            v = [line_dist((o["e"], o["n"]), [p for f in json.load(open(f"{d}/layer-5.json"))["features"] if f["attributes"]["NATUR_CODE"] in ("MUA", "MUG") for p in f["geometry"]["paths"]]) for s in inv for o in s["objects"] if o["type"] == kind and o["status"] == st and "e" in o]
            print(f"video wall '{st}': {sum(x <= 12 for x in v)}/{len(v)} with a PICC wall line within 12 m")
