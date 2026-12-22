"""Walloon road furniture, farm boundaries and rally equipment."""

import math
from itertools import pairwise

import numpy as np
from PIL import Image, ImageDraw, ImageFont


def artwork(img, key):
    d = ImageDraw.Draw(img)
    red, ink, white = "#cd241e", "#161c21", "#fffdf2"
    if key in ("be_left", "be_right"):
        pts = [(12, 128), (122, 6), (237, 6), (126, 128), (237, 250), (122, 250)]
        d.polygon([(256 - x if key == "be_right" else x, y) for x, y in pts], red)
        d.rectangle((6, 6, 249, 249), outline="#aaa89d", width=2)
    elif key == "be_bends":
        d.polygon([(128, 0), (0, 256), (256, 256)], red)
        d.polygon([(128, 49), (39, 231), (217, 231)], white)
        d.line(
            [(164, 213), (164, 152), (93, 182), (93, 155), (127, 105)],
            ink,
            width=18,
            joint="curve",
        )
    elif key in ("be_c19", "be_c3"):
        d.ellipse((4, 4, 251, 251), fill=white, outline=red, width=24)
        if key == "be_c19":
            d.ellipse((119, 43, 149, 73), ink)
            for chain in [
                [(132, 81), (116, 143), (85, 203)],
                [(119, 139), (150, 157), (160, 204)],
                [(76, 137), (94, 98), (130, 85), (151, 117), (186, 124)],
            ]:
                d.line(chain, ink, width=17, joint="curve")
    elif key == "be_distance":
        d.rounded_rectangle((7, 9, 248, 246), 12, outline=white, width=6)
        plate = Image.new("L", (640, 256))
        ImageDraw.Draw(plate).text(
            (320, 119),
            "40 m",
            font=ImageFont.truetype("DejaVuSans-Bold.ttf", 165),
            anchor="mm",
            fill=255,
        )
        img.paste(
            white, (0, 0, 256, 256), plate.resize(img.size, Image.Resampling.LANCZOS)
        )


def board(m, points, y, key):
    """Thin folded sheet, with artwork mapped to the front outline."""
    xy = np.array(points, float)
    uv = (xy - xy.min(axis=0)) / np.ptp(xy, axis=0)
    uv[:, 1] = 1 - uv[:, 1]
    front = np.array([(x, y, z) for x, z in points])
    back = front + [0, 0.028, 0]
    m.face(front, key, uv)
    m.face(back[::-1], "zinc", uv[::-1])
    m.sides(front, back, "iron")


def chevron(m, direction):
    m.tube((0, 0, 0), (0, 0, 1.52), 0.034, "zinc", 8)
    for z in (1.13, 1.48):
        m.box((0, -0.045, z), (0.46, 0.035, 0.038), "iron")
    board(m, [(-0.3, 1), (0.3, 1), (0.3, 1.6), (-0.3, 1.6)], -0.09, direction)


def bends(m, concrete=False):
    if concrete:
        # Tapered concrete support with recessed tie holes and two steel bands.
        def rim(w, z):
            return np.array(
                [(-w, -0.14, z), (w, -0.14, z), (w, 0.14, z), (-w, 0.14, z)]
            )

        low, high = rim(0.191, 0), rim(0.105, 8.5)
        m.sides(low, high, "stone")
        m.face(high, "stone")
        for i in range(16):
            m.tube(
                (0, -0.141, 0.46 + i * 0.5),
                (0, -0.145, 0.46 + i * 0.5),
                0.016,
                "iron",
                6,
            )
        for z in (1.57, 2.02):
            m.box((0, 0, z), (0.36, 0.3, 0.042), "zinc")
        y = -0.178
    else:
        m.tube((0, 0, 0), (0, 0, 2.07), 0.038, "zinc", 8)
        y = -0.066
    board(m, [(-0.47, 1.46), (0.47, 1.46), (0, 2.274)], y, "be_bends")
    board(
        m,
        [(-0.395, 1.14), (0.395, 1.14), (0.395, 1.44), (-0.395, 1.44)],
        y,
        "be_distance",
    )


def rail(m):
    # Corrugated steel profile, continuous across adjoining four-metre spans.
    for x in (-1, 1):
        m.box((x, 0.145, 0.372), (0.1, 0.092, 0.744), "iron")
        m.box((x, 0.069, 0.6), (0.14, 0.08, 0.2), "zinc")
        m.tube((x, 0.035, 0.6), (x, -0.013, 0.6), 0.022, "iron", 6)
    profile = [
        (0.042, 0.438),
        (-0.05, 0.47),
        (-0.05, 0.516),
        (0.03, 0.589),
        (0.03, 0.611),
        (-0.05, 0.684),
        (-0.05, 0.73),
        (0.042, 0.762),
    ]
    for (y, z), (v, w) in pairwise(profile):
        p = [(-2, y, z), (2, y, z), (2, v, w), (-2, v, w)]
        m.face(p, "zinc")
        m.face([(x, y + 0.004, z) for x, y, z in reversed(p)], "iron")


def blocks(m):
    for x, key in [(-1, "red"), (1, "ivory")]:

        def edge(d, z, x=x):
            return np.array(
                [
                    (x - 0.997, -d, z),
                    (x + 0.997, -d, z),
                    (x + 0.997, d, z),
                    (x - 0.997, d, z),
                ]
            )

        ring = edge(0.32, 0)
        for depth, h in [(0.32, 0.095), (0.176, 0.322), (0.105, 0.786), (0.094, 0.807)]:
            top = edge(depth, h)
            m.sides(ring, top, key)
            ring = top
        m.face(ring, key)
        for u in (-0.64, 0.64):
            m.box((x + u, -0.321, 0.035), (0.158, 0.008, 0.07), "iron")


def rally(m, closed=False):
    if closed:
        for x in (-0.84, 0.84):
            m.box((x, 0, 0.056), (0.22, 0.67, 0.112), "rubber", 0.016)
            m.box((x, 0, 0.59), (0.07, 0.07, 1.05), "zinc")
        for z in (0.38, 0.88):
            m.box((0, -0.06, z), (2.14, 0.055, 0.18), "ivory")
            m.panel(0, -0.089, z, 2.12, 0.17, "stripes")
        m.box((0, 0, 1.134), (0.06, 0.064, 0.74), "iron")
        m.box((0, 0, 0.88), (1.72, 0.05, 0.05), "iron")
        x, z, r, y = 0, 1.39, 0.33, -0.061
    else:
        for x in (-1.98, 1.98):
            m.beam((x, 0, 0), (x, 0, 1.28 if x < 0 else 0.98), 0.052, 0.052, "pine")
        for i in range(4):
            a = i - 2

            def span(t):
                return (t, -0.034, 0.87 - 0.039 * (4 - t * t))

            m.beam(span(a), span(a + 1), 0.012, 0.075, "stripes")
        x, z, r, y = -1.98, 1.125, 0.202, -0.055
    board(
        m,
        [
            (x + r * math.cos(t), z + r * math.sin(t))
            for t in np.arange(24) * math.tau / 24
        ],
        y,
        "be_c3" if closed else "be_c19",
    )


def fence(m):
    for x, lean, h in [(-2, 0.048, 1.17), (0, -0.058, 1.06), (2, 0.024, 1.21)]:
        m.tube((x, 0, 0), (x + lean, 0, h), 0.062, "tar", 7, "end", 0.049)
    for z in (0.34, 0.64, 0.97):
        for i in range(-2, 2):

            def point(x, z=z):
                return (x, -0.052, z - 0.045 * (x % 2) - 0.018 * x)

            m.beam(point(i), point(i + 1), 0.005, 0.005, "iron")
    m.tube((-1.27, 0, 0), (-1.96, 0, 0.91), 0.046, "oak", 7, "end")


def stack(m, seed):
    rng = np.random.default_rng(seed)
    for row, n in enumerate([6, 5, 3] if seed == 7 else [6, 5, 4, 3]):
        for i in range(n):
            x = (i - (n - 1) / 2) * 0.317 + (-0.158 if seed == 7 and row == 2 else 0)
            z = 0.16 + row * 0.268
            r = rng.uniform(0.146, 0.171)
            m.tube(
                (x, rng.uniform(-1.22, -0.87), z),
                (x + rng.uniform(-0.035, 0.035), rng.uniform(0.89, 1.25), z),
                r,
                "bark",
                9,
                "end",
                0.302 - r,
            )
    for s in (-1, 1):
        m.tube((s * 0.997, -0.62, 0), (s * 1.024, -0.62, 0.51), 0.056, "tar", 7, "end")


def stile(m):
    fence(m)
    for x, z in [(0.38, 0.345), (0.76, 0.68)]:
        for y in (-0.41, 0.41):
            m.beam((x, y, 0), (x, y, z), 0.094, 0.088, "tar")
        m.box((x, 0, z), (0.25, 1.12, 0.065), "oak", 0.008)
    m.tube((1.06, 0, 0), (1.06, 0, 1.63), 0.064, "oak", 8, "end")


MODELS = [
    (
        "be_chevron_left",
        "Left bend chevron",
        "roadworks",
        lambda m: chevron(m, "be_left"),
    ),
    (
        "be_chevron_right",
        "Right bend chevron",
        "roadworks",
        lambda m: chevron(m, "be_right"),
    ),
    ("be_bends", "Winding road · 40 m", "roadworks", bends),
    (
        "be_concrete_pole",
        "Pole with bend warning",
        "furniture",
        lambda m: bends(m, True),
    ),
    ("be_rail", "Steel guardrail", "roadworks", rail),
    ("be_blocks", "Painted concrete blocks", "roadworks", blocks),
    ("be_exclusion", "Spectator exclusion tape", "rally", rally),
    ("be_closure", "Closed side road", "rally", lambda m: rally(m, True)),
    ("be_wire", "Pasture wire", "farm", fence),
    ("be_stile", "Pasture stile", "farm", stile),
    ("be_logs_a", "Low spruce pile", "farm", lambda m: stack(m, 7)),
    ("be_logs_b", "Spruce pile · full crown", "farm", lambda m: stack(m, 12)),
]
