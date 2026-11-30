"""Mean luma (Rec.601, 0-255) and chroma (max-min of RGB) per class over a folder of shots.
python3 -I luma-classes.py DIR [DIR ...]
Classes by colour and position in the 1280x720 frame (the horizon sits near y 0.45):
 sky      y<0.40, sat<0.22, luma>120
 road     y>0.62, x 0.28-0.78, sat<0.22, luma 40-200
 verge    y>0.62, green or olive hue (50-170 deg), sat>0.22, outside the road box
 field    y 0.40-0.62, green-yellow hue 45-170 or brown hue 15-45 with sat>0.2 and luma>60 (open ground in the distance)
 crowns   y<0.62, luma<75 (dark crowns, trunks, conifer walls)
 foliage  y<0.62, hue 15-170, sat>0.25, luma>=75, not field rows (lit crowns, hedges, shrubs)
 walls    y 0.35-0.62, sat<0.15, luma>150 (white walls; sky excluded by y)
 hills    y 0.30-0.47, hue 170-270 (hazy blue-green far ridges), sat 0.05-0.45, luma 70-200
 roofs    y 0.35-0.62, red-brown tile hue (<=22 or >=340 deg), sat>0.3, luma>60"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image
import colorsys  # noqa: F401

def classes(a):
    h, w, _ = a.shape
    r, g, b = [a[..., i].astype(float) for i in range(3)]
    luma = 0.299 * r + 0.587 * g + 0.114 * b
    mx, mn = a.max(2).astype(float), a.min(2).astype(float)
    sat = np.where(mx > 0, (mx - mn) / np.maximum(mx, 1), 0)
    # hue in degrees
    d = np.maximum(mx - mn, 1e-6)
    hue = np.where(mx == r, ((g - b) / d) % 6, np.where(mx == g, (b - r) / d + 2, (r - g) / d + 4)) * 60
    yy, xx = np.mgrid[0:h, 0:w]
    y, x = yy / h, xx / w
    greenish = (hue >= 50) & (hue <= 170)
    m = {}
    m["sky"] = (y < 0.40) & (sat < 0.22) & (luma > 120)
    roadbox = (x > 0.28) & (x < 0.78)
    m["road"] = (y > 0.62) & roadbox & (sat < 0.22) & (luma > 40) & (luma < 200)
    m["verge"] = (y > 0.62) & ~roadbox & greenish & (sat > 0.22)
    fieldrows = (y >= 0.40) & (y <= 0.62)
    m["field"] = fieldrows & (((hue >= 45) & (hue <= 170)) | ((hue >= 15) & (hue < 45))) & (sat > 0.2) & (luma > 60)
    m["crowns"] = (y < 0.62) & (luma < 75)
    m["foliage"] = (y < 0.62) & (hue >= 15) & (hue <= 170) & (sat > 0.25) & (luma >= 75) & ~fieldrows
    m["walls"] = fieldrows & (sat < 0.15) & (luma > 150)
    m["hills"] = (y >= 0.30) & (y <= 0.47) & (hue >= 170) & (hue <= 270) & (sat > 0.05) & (sat < 0.45) & (luma > 70) & (luma < 200)
    m["roofs"] = fieldrows & (y >= 0.35) & ((hue <= 22) | (hue >= 340)) & (sat > 0.3) & (luma > 60)
    return luma, mx - mn, m

def table(d):
    acc = {}
    for p in sorted(Path(d).glob("s*.png")):
        a = np.asarray(Image.open(p).convert("RGB"))
        luma, chroma, m = classes(a)
        for k, mk in m.items():
            n = int(mk.sum())
            if n > 400:
                acc.setdefault(k, []).append((luma[mk].mean(), chroma[mk].mean(), n))
    out = {}
    for k, v in acc.items():
        wts = np.array([t[2] for t in v], float)
        out[k] = (np.average([t[0] for t in v], weights=wts), np.average([t[1] for t in v], weights=wts), len(v))
    return out

if __name__ == "__main__":
    tabs = {d: table(d) for d in sys.argv[1:]}
    keys = ["sky", "road", "verge", "field", "crowns", "foliage", "walls", "hills", "roofs"]
    print("class".ljust(9) + "".join(f"{Path(d).name[:18]:>22}" for d in tabs))
    for k in keys:
        row = k.ljust(9)
        for d, t in tabs.items():
            row += f"{t[k][0]:>10.1f} c{t[k][1]:>5.1f} n{t[k][2]:<3}" if k in t else " " * 22
        print(row)
