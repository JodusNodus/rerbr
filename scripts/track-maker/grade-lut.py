#!/usr/bin/env python3
"""A converted stage's colour grade as a 32 x 256 RGBA look-up table (`[ReRbrAir] grade`: x green 0..31, y blue * 16 +
red, blue/red 0..15, display-coded), the composite's last step.

    grade-lut.py OUT.png     writes the Spa Rally 2026 stages' sunlit autumn grade (sky partly, 09:30, day 290)

Three steps on each node's colour:
1. yellow-greens (hue 58-140) 10 degrees toward green, saturation x0.95, value x0.97 (20 degrees under the overcast
   November grade: under sun it turned the verges mint);
2. chroma around the luma: lit greens (hue 70-170, luma over 0.2) keep 0.75, yellows, olives and straw (hue 35-65) 0.9; dark
   olives (luma under 0.25, hue 40-85: crowns and hedges in shade) turn 20 degrees toward green with 1.25 their chroma;
   the saturated blue of the sky (hue 190-260, saturation over 0.2, luma over 0.5) x1.5, pale blue highlights (white
   walls in the sky's light, saturation under 0.12) keep 0.6;
3. luma through a monotone curve (POINTS): shadows down about 15 % (crowns, conifers), mids up about 15 %, highlights
   (sky, white walls) held under 0.82.
Measured on 57 pairs against the onboard video (Chevron and Theux, the stages' sky and air): notes/track-maker.md
"Lighting, grade and brightness". The overcast November grade before it is this file at commit 9e2d846c.
"""
import sys

import numpy as np
from PIL import Image

POINTS = [(0.0, 0.0), (0.06, 0.04), (0.11, 0.08), (0.2, 0.16), (0.3, 0.355), (0.42, 0.515), (0.5, 0.58), (0.62, 0.65),
          (0.75, 0.7), (0.85, 0.75), (0.95, 0.82), (1.0, 1.0)]
GREEN_TURN, GREEN_KEEP, YELLOW_KEEP, DARK_TURN, DARK_CHROMA = 10.0, 0.75, 0.9, 20.0, 1.25
SKY_CHROMA, PALE_KEEP = 1.5, 0.6
LUMA = np.array([0.299, 0.587, 0.114])


def ss(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def hsv(c):
    mx, mn = c.max(-1), c.min(-1)
    d = np.maximum(mx - mn, 1e-9)
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    h = np.where(mx == r, ((g - b) / d) % 6, np.where(mx == g, (b - r) / d + 2, (r - g) / d + 4)) * 60
    return np.where(mx - mn < 1e-9, 0, h), np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-9), 0), mx


def from_hsv(h, s, v):
    h = (h % 360) / 60
    i, f = np.floor(h).astype(int) % 6, h - np.floor(h)
    p, q, t = v * (1 - s), v * (1 - s * f), v * (1 - s * (1 - f))
    return np.stack([np.choose(i, [v, q, p, p, t, v]), np.choose(i, [t, v, v, q, p, p]), np.choose(i, [p, p, t, v, v, q])], -1)


def monotone(xs, ys, x):
    """Fritsch-Carlson monotone cubic through (xs, ys) at x."""
    xs, ys = np.asarray(xs, float), np.asarray(ys, float)
    h, d = np.diff(xs), np.diff(ys) / np.diff(xs)
    m = np.zeros_like(ys)
    m[0], m[-1] = d[0], d[-1]
    for i in range(1, len(xs) - 1):
        m[i] = 0 if d[i - 1] * d[i] <= 0 else 3 * (h[i - 1] + h[i]) / ((2 * h[i] + h[i - 1]) / d[i - 1] + (h[i] + 2 * h[i - 1]) / d[i])
    i = np.clip(np.searchsorted(xs, x) - 1, 0, len(xs) - 2)
    t = (x - xs[i]) / h[i]
    return ((2 * t**3 - 3 * t**2 + 1) * ys[i] + (t**3 - 2 * t**2 + t) * h[i] * m[i] + (-2 * t**3 + 3 * t**2) * ys[i + 1]
            + (t**3 - t**2) * h[i] * m[i + 1])


def grade(c):
    h, s, v = hsv(c)
    w = ss(58, 72, h) * (1 - ss(115, 140, h)) * ss(0.06, 0.2, s)
    c = from_hsv(h + GREEN_TURN * w, np.minimum(s * (1 - 0.05 * w), 1.0), v * (1 - 0.03 * w))
    y = c @ LUMA
    h, s, v = hsv(c)
    k = 1 + (GREEN_KEEP - 1) * ss(62, 72, h) * (1 - ss(165, 180, h)) * ss(0.16, 0.28, y)
    k = k + (YELLOW_KEEP - 1) * ss(30, 40, h) * (1 - ss(62, 72, h))
    k = 1 + (k - 1) * ss(0.04, 0.15, s)
    blue = ss(190, 205, h) * (1 - ss(245, 260, h)) * ss(0.45, 0.6, y)
    k = k * (1 + (SKY_CHROMA - 1) * blue * ss(0.2, 0.3, s)) * (1 + (PALE_KEEP - 1) * blue * (1 - ss(0.12, 0.2, s)))
    dark = (1 - ss(0.18, 0.35, y)) * ss(30, 45, h) * (1 - ss(75, 95, h)) * ss(0.04, 0.12, s)
    turned = from_hsv(h + DARK_TURN * dark, s, v)
    c = turned * (y / np.maximum(turned @ LUMA, 1e-6))[..., None]
    k = k * (1 + (DARK_CHROMA - 1) * dark)
    f = monotone([p[0] for p in POINTS], [p[1] for p in POINTS], y)
    return np.clip((y[..., None] + (c - y[..., None]) * k[..., None]) * (f / np.maximum(y, 1e-6))[..., None], 0, 1)


def main(path):
    b, r, g = np.meshgrid(np.arange(16) / 15, np.arange(16) / 15, np.arange(32) / 31, indexing="ij")
    rgb = np.round(grade(np.stack([r, g, b], -1).reshape(256, 32, 3)) * 255).astype(np.uint8)
    Image.fromarray(rgb, "RGB").convert("RGBA").save(path)  # the build wants 8-bit RGBA
    print(f"wrote {path}")


main(sys.argv[1])
