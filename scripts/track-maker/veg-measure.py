#!/usr/bin/env python3
# Mean luma and HSV saturation of the video and render halves of video-compare
# sheets, for grading vegetation: the sky (top 35 % of each half) is cropped,
# the road and verges keep their weight. Usage: veg-measure.py SEGMENT_DIR...
import colorsys
import sys
from PIL import Image


def stats(px, w, y0, y1):
    n = 0
    luma = 0.0
    sat = 0.0
    for y in range(y0, y1, 3):
        for x in range(0, w, 3):
            r, g, b = [c / 255 for c in px[x, y]]
            luma += 0.2126 * r + 0.7152 * g + 0.0722 * b
            sat += colorsys.rgb_to_hsv(r, g, b)[1]
            n += 1
    return luma / n * 255, sat / n


for folder in sys.argv[1:]:
    import glob
    import os
    sheets = sorted(glob.glob(os.path.join(folder, "r*.png")))
    sheets = [s for s in sheets if "labels" not in s]
    vl = vs = rl = rs = 0.0
    print(f"# {folder}")
    for s in sheets:
        im = Image.open(s).convert("RGB")
        w, h = im.size
        px = im.load()
        half = h // 2
        cut = int(half * 0.35)
        v = stats(px, w, cut, half - 10)
        r = stats(px, w, half + cut, h - 10)
        vl += v[0]
        vs += v[1]
        rl += r[0]
        rs += r[1]
        print(f"{os.path.basename(s)} video {v[0]:.0f}/{v[1]:.2f} render {r[0]:.0f}/{r[1]:.2f}")
    n = len(sheets)
    print(f"mean video {vl / n:.0f}/{vs / n:.2f} render {rl / n:.0f}/{rs / n:.2f}\n")
