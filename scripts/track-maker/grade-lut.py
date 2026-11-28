#!/usr/bin/env python3
"""A converted stage's display-referred level curve as a 32 x 256 RGBA look-up
table (`[ReRbrAir] grade`: x green 0..31, y blue * 16 + red, blue/red 0..15),
sampled by the composite as a 32 x 16 x 16 3D table.

    grade-lut.py OUT.png     writes TM_chevron's November-overcast curve

The curve is one smooth global map (a few control points, linear between them),
fit to pooled per-channel percentiles of 27 video-compare sheets, not per frame.
`--air-grade OUT.png` (through `stage.json options.air`) stores it in the
stage's Textures.zip; without it the stage is unchanged.
"""
import sys

import numpy as np
from PIL import Image

# TM_chevron, November overcast (2026-11-28, 27 sweep positions, current viewer
# and stage): the render crushes the shadows and runs its highlights hot against
# the video's flat grey light, so the gain lifts the blacks and compresses the
# top, through matching mids; the overcast deck comes down with the highlights.
POINTS = [(0.00, 0.015), (0.05, 0.07), (0.10, 0.115), (0.20, 0.195),
          (0.35, 0.345), (0.55, 0.47), (0.80, 0.715), (1.00, 0.93)]


def main(path):
    xs = [p[0] for p in POINTS]
    ys = [p[1] for p in POINTS]
    img = np.zeros((256, 32, 4), np.uint8)
    for y in range(256):
        bi, ri = divmod(y, 16)
        for gi in range(32):
            c = np.array([ri / 15.0, gi / 31.0, bi / 15.0])
            img[y, gi, :3] = np.clip(np.round(np.interp(c, xs, ys) * 255), 0, 255)
    img[:, :, 3] = 255
    Image.fromarray(img).save(path)
    print(f"wrote {path}")


main(sys.argv[1])
