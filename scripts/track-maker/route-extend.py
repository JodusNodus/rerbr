"""Extends a stage route along the OSM road beyond its ends, so the start and finish can sit on the route's own ends.

  python3 -I scripts/track-maker/route-extend.py ROUTE.geojson OUT.geojson [--before 60] [--after 60]

`build` needs 60 m of route before the start and 50 m after the finish; a rally's published line runs from the start
to the finish exactly. Each end is continued along the highway way it lies on (within 15 m), taking the straightest way
on at every junction (no footways or paths; never a turn over 110 degrees), for the metres asked or until the road ends.
Prints the metres added: a stage's `from` is then the metres before (km), its `to` `from` + the old length. OSM through
Overpass (ODbL; the servers `osm.rs` tries, `RBR_OVERPASS` first). OUT is a FeatureCollection with the one LineString.
"""
import json
import math
import os
import sys
import time
import urllib.parse
import urllib.request

SERVERS = [s for s in [os.environ.get("RBR_OVERPASS")] if s] + [
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
]
NO = {"footway", "path", "steps", "cycleway", "bridleway", "pedestrian", "proposed", "construction", "corridor", "platform"}
ON = 15.0  # an end lies on a way within this (m)
TURN = 110.0


def overpass(query):
    last = ""
    for attempt in range(3 * len(SERVERS)):
        server = SERVERS[attempt % len(SERVERS)]
        try:
            req = urllib.request.Request(server + "?data=" + urllib.parse.quote(query, safe=""),
                                         headers={"User-Agent": "rerbr-track-maker"})
            text = urllib.request.urlopen(req, timeout=120).read().decode()
            if text.lstrip().startswith("{"):
                return json.loads(text)
            last = text[:120]
        except Exception as e:  # noqa: BLE001
            last = str(e)
        time.sleep(3 + 4 * (attempt // len(SERVERS)))
    raise SystemExit(f"overpass: no server answered: {last}")


def metres(origin):
    """lon, lat -> local metres around `origin` (good to centimetres over a few hundred metres), and back."""
    k = math.cos(math.radians(origin[1])) * 111320.0
    return (lambda p: ((p[0] - origin[0]) * k, (p[1] - origin[1]) * 110540.0),
            lambda q: [round(origin[0] + q[0] / k, 7), round(origin[1] + q[1] / 110540.0, 7)])


def turn(a, b):
    """Degrees between directions a and b."""
    d = (a[0] * b[0] + a[1] * b[1]) / ((math.hypot(*a) * math.hypot(*b)) or 1.0)
    return math.degrees(math.acos(max(-1.0, min(1.0, d))))


def onward(end, heading, ways, want):
    """Points (local metres) continuing from `end` along `heading` over `ways` (lists of points) for `want` metres."""
    best = None
    for w in ways:
        for i in range(len(w) - 1):
            a, b = w[i], w[i + 1]
            ab = (b[0] - a[0], b[1] - a[1])
            L2 = ab[0] ** 2 + ab[1] ** 2
            if L2 == 0:
                continue
            t = max(0.0, min(1.0, ((end[0] - a[0]) * ab[0] + (end[1] - a[1]) * ab[1]) / L2))
            foot = (a[0] + ab[0] * t, a[1] + ab[1] * t)
            d = math.hypot(foot[0] - end[0], foot[1] - end[1])
            ahead = turn(heading, ab) <= 90.0
            # the heading decides between two ways at a junction as near
            score = d + 0.05 * min(turn(heading, ab), turn(heading, (-ab[0], -ab[1])))
            if d <= ON and (best is None or score < best[0]):
                best = (score, foot, b if ahead else a, a if ahead else b)
    if best is None:
        return []
    key = lambda p: (round(p[0], 2), round(p[1], 2))
    edges = {}
    for w in ways:
        for a, b in zip(w, w[1:]):
            edges.setdefault(key(a), []).append(b)
            edges.setdefault(key(b), []).append(a)
    _, at, nxt, behind = best
    out, done, seen = [], 0.0, {key(behind)}
    while True:
        step = math.hypot(nxt[0] - at[0], nxt[1] - at[1])
        if done + step >= want:
            f = (want - done) / step if step else 0.0
            out.append((at[0] + (nxt[0] - at[0]) * f, at[1] + (nxt[1] - at[1]) * f))
            return out
        out.append(nxt)
        done += step
        seen.add(key(at))
        came = (nxt[0] - at[0], nxt[1] - at[1])
        options = [p for p in edges.get(key(nxt), []) if key(p) not in seen and key(p) != key(nxt)]
        options = [(turn(came, (p[0] - nxt[0], p[1] - nxt[1])), p) for p in options]
        options = [o for o in options if o[0] <= TURN]
        if not options:
            return out
        at, nxt = nxt, min(options)[1]


def length(pts):
    return sum(math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(pts, pts[1:]))


def extend(coords, before, after):
    out = [c[:2] for c in coords]
    added = []
    for which, want in (("start", before), ("finish", after)):
        end = out[0] if which == "start" else out[-1]
        to_m, to_ll = metres(end)
        line = [to_m(c) for c in (out[:40] if which == "start" else out[-40:])]
        if which == "start":
            line.reverse()
        # the heading over the last 15 m of the route
        back = next((p for p in reversed(line[:-1]) if math.hypot(p[0] - line[-1][0], p[1] - line[-1][1]) >= 15.0), line[0])
        heading = (line[-1][0] - back[0], line[-1][1] - back[1])
        data = overpass(f'[out:json][timeout:60];way["highway"](around:{want + 150:.0f},{end[1]},{end[0]});out geom;')
        ways = [[to_m((p["lon"], p["lat"])) for p in el["geometry"]] for el in data["elements"]
                if el.get("type") == "way" and el.get("tags", {}).get("highway") not in NO and len(el.get("geometry", [])) >= 2]
        more = onward(line[-1], heading, ways, want) if want > 0 else []
        got = length([line[-1]] + more) if more else 0.0
        added.append(got)
        more = [to_ll(p) for p in more]
        out = more[::-1] + out if which == "start" else out + more
        print(f"{which}: {got:.1f} of {want:.0f} m added along {len(ways)} ways nearby", file=sys.stderr)
    return out, added


def main(argv):
    opts = {"--before": 60.0, "--after": 60.0}
    args = []
    i = 0
    while i < len(argv):
        if argv[i] in opts:
            opts[argv[i]] = float(argv[i + 1])
            i += 2
        else:
            args.append(argv[i])
            i += 1
    if len(args) != 2:
        raise SystemExit(__doc__)
    d = json.load(open(args[0]))
    line = next(g for f in d.get("features", [d]) for g in [f.get("geometry", f)] if g["type"] == "LineString")
    coords, added = extend(line["coordinates"], opts["--before"], opts["--after"])
    json.dump({"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {"extended": {"before_m": round(added[0], 1), "after_m": round(added[1], 1)}},
         "geometry": {"type": "LineString", "coordinates": coords}}]}, open(args[1], "w"))
    print(f"{added[0]:.1f} {added[1]:.1f}")


if __name__ == "__main__":
    main(sys.argv[1:])
