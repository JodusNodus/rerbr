"""SPW's 2021-2022 LiDAR tiles (500 m .laz, EPSG:3812, CC BY 4.0) for track-maker stages, from the province zip.

  python3 -I scripts/lidar-fetch.py tiles BUF ROUTE.geojson...         print the tiles (E N, 100 m units) within BUF m of the routes
  python3 -I scripts/lidar-fetch.py fetch STORE BUF ROUTE.geojson...   stream the zip once, keep the missing tiles in STORE
  python3 -I scripts/lidar-fetch.py link STORE STAGE_DIR [BUF]         symlink STORE's tiles within BUF m (1000) of the stage's
                                                                       sources/route.geojson into STAGE_DIR/sources/lidar

SPW serves the point cloud only as province zips (Liège 222 GB, no byte ranges): `fetch` reads the zip from the start
and keeps the wanted members, stopping once it has them all (15 MB/s; Chevron's tiles came after 65 GB, Theux's, Wanne's
and Spa's further on). The zip's URL is a geoportal download result (`RBR_LIDAR_ZIP` overrides it; it worked from
26 Nov to 3 Dec 2026). A tile's box is its name's N/E (100 m units) to 500 m beyond. Each route's box is fetched too.
"""
import json
import math
import os
import re
import struct
import sys
import time
import urllib.request
import zlib
from pathlib import Path

ZIP = os.environ.get("RBR_LIDAR_ZIP", "https://geoservices.wallonie.be/geotraitement/spwdatadownload/results/"
                     "ab14b035-c9b0-4c79-a2b6-36811fca96a1/LIDAR_2021_2022_LAZ_3812_PROV_LIEGE.zip")
NAME = re.compile(r"500mN(\d+)E(\d+)")

# EPSG:4326 -> EPSG:3812 (Belgian Lambert 2008): Lambert conformal conic on GRS80.
_A = 6378137.0
_E = math.sqrt(2 / 298.257222101 - (1 / 298.257222101) ** 2)
_P1, _P2, _P0, _L0 = map(math.radians, (49.8333333333, 51.1666666667, 50.797815, 4.35921583333))
_m = lambda p: math.cos(p) / math.sqrt(1 - (_E * math.sin(p)) ** 2)
_t = lambda p: math.tan(math.pi / 4 - p / 2) / ((1 - _E * math.sin(p)) / (1 + _E * math.sin(p))) ** (_E / 2)
_N = (math.log(_m(_P1)) - math.log(_m(_P2))) / (math.log(_t(_P1)) - math.log(_t(_P2)))
_F = _m(_P1) / (_N * _t(_P1) ** _N)
_R0 = _A * _F * _t(_P0) ** _N


def lb08(lon, lat):
    r = _A * _F * _t(math.radians(lat)) ** _N
    th = _N * (math.radians(lon) - _L0)
    return 649328.0 + r * math.sin(th), 665262.0 + _R0 - r * math.cos(th)


def route_line(path):
    d = json.load(open(path))
    for f in d.get("features", [d]):
        g = f.get("geometry", f)
        if g["type"] == "LineString":
            return [lb08(c[0], c[1]) for c in g["coordinates"]]
    raise SystemExit(f"{path}: no LineString")


def tiles(buf, routes):
    out = set()
    for path in routes:
        pts = route_line(path)
        for x, y in pts:
            for dx in range(-buf, buf + 1, 100):
                for dy in range(-buf, buf + 1, 100):
                    if dx * dx + dy * dy <= buf * buf:
                        out.add((int((x + dx) // 500) * 5, int((y + dy) // 500) * 5))
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        out |= {(e * 5, n * 5) for e in range(int(min(xs) // 500), int(max(xs) // 500) + 1)
                for n in range(int(min(ys) // 500), int(max(ys) // 500) + 1)}
    return out


def held(store):
    return {(int(m[2]), int(m[1])) for f in Path(store).glob("*.laz") for m in [NAME.search(f.name)] if m}


def fetch(store, want):
    store = Path(store)
    store.mkdir(parents=True, exist_ok=True)
    have = held(store)
    if want <= have:
        print(f"all {len(want)} tiles already in {store}")
        return
    print(f"{len(want - have)} of {len(want)} tiles to fetch", flush=True)
    r = urllib.request.urlopen(urllib.request.Request(ZIP, headers={"User-Agent": "rerbr-track-maker"}), timeout=120)
    done, last, start = 0, 0, time.time()

    def read(n):
        nonlocal done
        parts = []
        while n:
            c = r.read(min(n, 1 << 20))
            if not c:
                raise EOFError
            parts.append(c)
            n -= len(c)
            done += len(c)
        return b"".join(parts)

    def skip(n):
        nonlocal done
        while n:
            c = r.read(min(n, 1 << 22))
            if not c:
                raise EOFError
            n -= len(c)
            done += len(c)

    while True:
        sig, _, flag, meth, _, _, crc, cs, _, nl, el = struct.unpack("<IHHHHHIIIHH", read(30))
        if sig != 0x04034B50:
            break
        name = read(nl).decode()
        extra = read(el)
        if flag & 8:
            raise SystemExit(f"{name}: a data-descriptor entry, its size is unknown here")
        if cs == 0xFFFFFFFF:
            q = 0
            while q < len(extra):
                hid, sz = struct.unpack("<HH", extra[q:q + 4])
                if hid == 1:
                    _, cs = struct.unpack("<QQ", extra[q + 4:q + 20])
                q += 4 + sz
        m = NAME.search(name)
        key = (int(m[2]), int(m[1])) if m else None
        if key in want and key not in have:
            data = read(cs)
            raw = zlib.decompress(data, -15) if meth == 8 else data
            if zlib.crc32(raw) != crc:
                raise SystemExit(f"{name}: CRC mismatch")
            tmp = store / (Path(name).name + ".part")
            tmp.write_bytes(raw)
            tmp.rename(store / Path(name).name)
            have.add(key)
            print(f"kept {Path(name).name} ({len(raw) / 1e6:.1f} MB), {len(have & want)}/{len(want)}", flush=True)
            if want <= have:
                break
        else:
            skip(cs)
        if done - last > 5e9:
            last = done
            el_ = time.time() - start
            print(f"{done / 1e9:.0f} GB in {el_ / 60:.1f} min ({done / el_ / 1e6:.0f} MB/s), at {name}", flush=True)
    print(f"done: {done / 1e9:.1f} GB read, {len(have & want)}/{len(want)} tiles", flush=True)


def link(store, stage, buf):
    want = tiles(buf, [Path(stage) / "sources/route.geojson"])
    dst = Path(stage) / "sources/lidar"
    dst.mkdir(parents=True, exist_ok=True)
    n = 0
    for e, nn in sorted(want):
        f = Path(store) / f"LIDAR_2021_2022_500mN{nn}E{e}.laz"
        if f.exists():
            t = dst / f.name
            if not t.exists():
                t.symlink_to(f.resolve())
            n += 1
    print(f"{Path(stage).name}: {n} / {len(want)} tiles linked")


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[:1] == ["tiles"] and len(a) >= 3:
        for e, n in sorted(tiles(int(a[1]), a[2:])):
            print(e, n)
    elif a[:1] == ["fetch"] and len(a) >= 4:
        fetch(a[1], tiles(int(a[2]), a[3:]))
    elif a[:1] == ["link"] and len(a) in (3, 4):
        link(a[1], a[2], int(a[3]) if len(a) == 4 else 1000)
    else:
        raise SystemExit(__doc__)
