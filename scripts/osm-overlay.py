#!/usr/bin/env python3 -I
"""Overlay of the fitted line, OSM highways and the LiDAR paved strip over the orthophoto tiles.

usage: osm-overlay.py CHECK_DIR ORTHO_DIR OUT.png ROUTE_M [ROUTE_M ...] [--half 40] [--scale 6]
CHECK_DIR holds offsets.csv, ways.csv, fitted.csv (`rbr-track-maker osm-check`); ORTHO_DIR is <cache>/ortho/0.5
(<E0>_<N0>_<side>.png, row 0 north). Yellow: fitted line; cyan: OSM ways (id); magenta: side-road stubs; red/blue: paved right/left edge.
One panel per ROUTE_M, side by side."""
import csv, glob, os, sys
from PIL import Image, ImageDraw

def main():
    a = sys.argv[1:]
    half, scale = 40.0, 6
    for k, d in (("--half", None), ("--scale", None)):
        if k in a:
            i = a.index(k); v = float(a[i + 1]); del a[i:i + 2]
            if k == "--half": half = v
            else: scale = int(v)
    check, ortho, out, stations = a[0], a[1], a[2], [float(v) for v in a[3:]]
    rows = list(csv.DictReader(open(os.path.join(check, "offsets.csv"))))
    fitted = [tuple(map(float, r)) for r in csv.reader(open(os.path.join(check, "fitted.csv")))]
    ways = []
    for r in csv.DictReader(open(os.path.join(check, "ways.csv"))):
        ways.append((r["id"], r["class"], [tuple(map(float, p.split())) for p in r["points"].split(";")]))
    stubs = []
    sp = os.path.join(check, "stubs.csv")
    if os.path.exists(sp):
        for r in csv.reader(open(sp)):
            stubs.append([tuple(map(float, p.split())) for p in r[4].split(";")])
    tiles = []
    for f in glob.glob(os.path.join(ortho, "*.png")):
        e, n, side = os.path.basename(f)[:-4].split("_")
        tiles.append((float(e), float(n), float(side), f))
    size = int(2 * half * scale)
    panels = []
    for s in stations:
        near = min(fitted, key=lambda p: abs(p[0] - s))
        cx, cy = near[1], near[2]
        img = Image.new("RGB", (size, size), (40, 40, 40))
        for e, n, side, f in tiles:
            if e > cx + half or e + side < cx - half or n > cy + half or n + side < cy - half:
                continue
            t = Image.open(f).convert("RGB")
            k = side / t.width  # metres per pixel
            w = int(round(t.width * k * scale)); h = int(round(t.height * k * scale))
            t = t.resize((w, h), Image.BILINEAR)
            img.paste(t, (int(round((e - (cx - half)) * scale)), int(round(((cy + half) - (n + side)) * scale))))
        d = ImageDraw.Draw(img)
        px = lambda x, y: ((x - (cx - half)) * scale, ((cy + half) - y) * scale)
        for wid, cls, pts in ways:
            xy = [px(*p) for p in pts]
            d.line(xy, fill=(0, 230, 255), width=2)
            inside = [q for q in xy if 0 <= q[0] < size and 0 <= q[1] < size]
            if inside:
                d.text((inside[0][0] + 4, inside[0][1] + 4), f"{wid[-5:]} {cls}", fill=(0, 230, 255))
        for r in stubs:
            d.line([px(*p) for p in r], fill=(255, 0, 255), width=3)
        d.line([px(x, y) for _, x, y in fitted if abs(x - cx) < 2 * half and abs(y - cy) < 2 * half], fill=(255, 230, 0), width=2)
        for r in rows:
            x, y, tx, ty = float(r["x"]), float(r["y"]), float(r["tx"]), float(r["ty"])
            if abs(x - cx) > half or abs(y - cy) > half:
                continue
            nx, ny = -ty, tx
            for key, col in (("paved_right", (255, 40, 40)), ("paved_left", (80, 120, 255))):
                if r[key]:
                    o = float(r[key]); q = px(x + nx * o, y + ny * o)
                    d.ellipse([q[0] - 3, q[1] - 3, q[0] + 3, q[1] + 3], fill=col)
        d.text((6, 6), f"route {s:.0f} m  ({cx:.0f},{cy:.0f})  {2*half:.0f} m", fill=(255, 255, 255))
        panels.append(img)
    sheet = Image.new("RGB", (size * len(panels), size))
    for i, p in enumerate(panels):
        sheet.paste(p, (i * size, 0))
    sheet.save(out)

main()
