"""Two independent silhouettes per tuft, painted at 4x for a 512 × 256 cutout."""

from math import cos, sin, pi
from random import Random
from PIL import Image, ImageDraw
import numpy as np
from mesh import Model

# Asset ID, display name, width and height in metres.
PLANTS = [
    ("red_fescue", "Red fescue", 0.50, 0.36),
    ("dry_bent", "Late summer bentgrass", 0.58, 0.48),
    ("oxeye", "Oxeye daisies", 0.55, 0.47),
    ("cocksfoot", "Cock’s-foot grass", 0.71, 0.76),
    ("hairgrass", "Tufted hairgrass", 0.72, 0.66),
    ("rush", "Soft rush", 0.56, 0.74),
    ("yarrow", "Common yarrow", 0.60, 0.58),
    ("nettle", "Stinging nettles", 0.68, 0.78),
    ("bracken", "Bracken", 1.14, 0.84),
    ("foxglove", "Woodland foxglove", 0.67, 1.08),
    ("buttercup", "Meadow buttercups", 0.48, 0.37),
    ("dock", "Broad-leaved dock", 0.80, 0.64),
]


def tint(rgb, gain):
    return tuple(min(255, int(c * gain)) for c in rgb) + (255,)


class Plant:
    def __init__(self, slug, view):
        self.r = Random(slug + str(view))
        self.u = self.r.uniform
        self.img = Image.new("RGBA", (1024, 1024))
        self.d = ImageDraw.Draw(self.img)

    def line(self, a, b, width, rgb):
        self.d.line([a, b], rgb, width=max(1, round(width)))

    def dot(self, x, y, w, h, rgb):
        self.d.ellipse((x - w, y - h, x + w, y + h), rgb)

    def leaf(self, x, y, dx, dy, half, col, arch=0, teeth=0):
        # A curved midrib, two differently lit faces, and tapering margins.
        n = teeth * 2 if teeth else 10
        length = max(1, (dx * dx + dy * dy) ** 0.5)
        for i in range(n + 1):
            t = i / n
            mid = (x + dx * t, y + dy * t - arch * 4 * t * (1 - t))
            w = half * sin(pi * t) ** 0.75 * (0.72 if teeth and i % 2 else 1)
            lo = (mid[0] - dy * w / length, mid[1] + dx * w / length)
            hi = (mid[0] + dy * w / length, mid[1] - dx * w / length)
            if i:
                a, b, c = last
                g = 0.68 + 0.48 * t
                self.d.polygon([a, b, lo, mid], tint(col, g * 0.84))
                self.d.polygon([a, c, hi, mid], tint(col, g * 1.14))
                if half > 9:
                    self.line(a, mid, 1.7, tint(col, 1.31))
                    if i % 2 == 0:
                        for edge in [lo, hi]:
                            self.line(a, edge, 1, tint(col, g * 1.2))
            last = (mid, lo, hi)

    def grass(self, slug, count, scale):
        u = self.u
        dry = slug == "dry_bent"
        rush = slug == "rush"
        spread = 0.46 if rush else 1
        for i in range(count):
            root = self.r.choice([303, 468, 555, 707]) + u(-82, 82)
            lean = (root - 500) * 0.65 + u(-266, 266)
            lean = max(48 - root, min(972 - root, lean * spread))
            height = u(275, 965) * scale * (1 - abs(lean) * 0.00082)
            drop = u(0.22, 0.91) if not rush else 0.08
            col = self.r.choice(
                [(130, 145, 67), (116, 138, 69), (90, 119, 56), (156, 162, 69)]
            )
            if u(0, 1) < (0.69 if dry else 0.09):
                col = (201, 164, 94)
            if rush:
                col = (109, 136, 68)
            gain = u(0.64, 1.15)
            half = u(4.5, 12) if not rush else u(3, 6)
            for k in range(14):
                t = k / 13
                x = root + lean * (0.35 * t + 0.65 * t * t)
                y = 1032 - height * t * (1 + drop * (1 - t) * 1.6)
                w = half * (1 - t**1.55)
                if k:
                    a, b, h = prev
                    shade = gain * (0.45 + 0.7 * t**0.56)
                    self.d.polygon(
                        [(a - h, b), (a, b), (x, y), (x - w, y)],
                        tint(col, shade * 0.82),
                    )
                    self.d.polygon(
                        [(a, b), (a + h, b), (x + w, y), (x, y)],
                        tint(col, shade * 1.13),
                    )
                prev = (x, y, w)

    def seeds(self, slug):
        u = self.u
        for i in range({"red_fescue": 3, "rush": 4, "hairgrass": 8}.get(slug, 6)):
            x = u(230, 794)
            root = 510 + (x - 510) * 0.55
            y = u(53, 420)
            stem = (174, 157, 87) if slug == "dry_bent" else (151, 155, 82)
            self.line((root, 1024), (x, y), 4.6, tint(stem, 0.85))
            for j in range(14):
                t = j / 14
                a = x + (root - x) * t * 166 / (1024 - y)
                b = y + t * 166
                if slug == "rush":
                    b = y + 145 + t * 54
                    a = x + (root - x) * (b - y) / (1024 - y)
                spread = (
                    16
                    if slug in ("cocksfoot", "rush")
                    else 47 if slug == "hairgrass" else 8
                )
                tip = (a + (-1) ** j * spread * (t + 0.3) * u(0.45, 1.2), b - u(9, 34))
                self.line((a, b), tip, 2, tint(stem, 1.1))
                for _ in range(5 if slug == "cocksfoot" else 2):
                    grain = (
                        (154, 110, 55)
                        if slug == "rush"
                        else ((189, 154, 96) if slug == "dry_bent" else (160, 147, 87))
                    )
                    self.dot(
                        tip[0] + u(-5, 5),
                        tip[1] + u(-6, 6),
                        u(3, 6),
                        u(4, 10),
                        tint(grain, u(0.62, 1.15)),
                    )

    def flowers(self, slug):
        u = self.u
        for i in range(5 if slug == "yarrow" else 7):
            x = u(128, 898)
            y = u(76, 528)
            root = 510 + (x - 510) * 0.48
            self.line((root, 1026), (x, y), 6, tint((90, 122, 50), 0.9))
            for j in range(7):
                t = u(0.24, 0.94)
                self.leaf(
                    root * t + x * (1 - t),
                    1026 * t + y * (1 - t),
                    (-1) ** j * u(30, 83),
                    -u(14, 86),
                    u(5, 15),
                    (112, 142, 54),
                    14,
                )
            if slug == "yarrow":
                for k in range(8):
                    dx = u(-65, 65)
                    b = y + u(-17, 15) + abs(dx) * 0.24
                    self.line(
                        (x + (root - x) * 0.12, y + (1026 - y) * 0.12),
                        (x + dx, b),
                        3,
                        tint((143, 149, 67), 0.9),
                    )
                    for _ in range(14):
                        self.dot(
                            x + dx + u(-18, 18),
                            b + u(-9, 9),
                            u(3, 7),
                            u(3, 7),
                            tint((240, 231, 201), u(0.69, 1.08)),
                        )
            else:
                white = slug == "oxeye"
                petals = 14 if white else 5
                size = u(24, 46) if white else u(15, 26)
                tilt = u(0.37, 1.0)
                for k in range(petals):
                    a = 2 * pi * k / petals + i
                    colour = (248, 241, 222) if white else (255, 190, 20)
                    self.leaf(
                        x,
                        y,
                        size * cos(a),
                        size * sin(a) * tilt,
                        size * (0.2 if white else 0.43),
                        tint(colour, u(0.76, 1.1))[:3],
                    )
                self.dot(x, y, size * 0.33, size * 0.32 * tilt, tint((249, 164, 23), 1))

    def herb(self, slug):
        u = self.u
        for i in range(4 if slug == "foxglove" else 7):
            x = 171 + 668 * (i / (3 if slug == "foxglove" else 6)) + u(-38, 38)
            root = 515 + (x - 515) * 0.43
            y = u(58, 410)
            self.line((root, 1027), (x, y), 8, tint((86, 109, 48), 1))
            for j in range(10):
                t = 0.062 + j * 0.095 + u(-0.026, 0.026)
                a = x + (root - x) * t
                b = y + (1027 - y) * t
                if slug == "foxglove" and t < 0.52:
                    for side in (-1, 1):
                        l = side * u(27, 65)
                        self.line(
                            (a, b), (a + l * 0.7, b + 2), 5, tint((92, 108, 52), 1)
                        )
                        col = tint((191, 77, 145), u(0.68, 1.28))
                        self.d.polygon(
                            [
                                (a + l * 0.61 - 8, b),
                                (a + l * 0.61 + 8, b),
                                (a + l + 16, b + 44),
                                (a + l - 16, b + 44),
                            ],
                            col,
                        )
                        self.line(
                            (a + l * 0.61, b),
                            (a + l - 6, b + 39),
                            6,
                            tint((229, 124, 187), 0.98),
                        )
                        self.dot(a + l, b + 43, 14, 7, tint((104, 32, 88), 1))
                    continue
                for sign in (-1, 1):
                    gain = u(0.65, 1.1)
                    size = (0.45 + 0.62 * t) * u(0.64, 1.2)
                    rgb = (98, 139, 49) if slug == "nettle" else (103, 130, 61)
                    self.leaf(
                        a,
                        b,
                        sign * 142 * size,
                        (u(-67, 15) + t * 104) * size,
                        46 * size,
                        tint(rgb, gain)[:3],
                        u(24, 68) * size,
                        8 if slug == "nettle" else 0,
                    )

    def fern(self):
        for i in range(11):
            dx = (i - 5) * 72 + self.u(-30, 30)
            h = self.u(520, 990) * (1 - 0.00086 * abs(dx))
            root = self.u(444, 585)
            for j in range(33):
                t = j / 32
                p = (root + dx * t**1.62, 1024 - h * t * (1 + 0.87 * (1 - t)))
                if j:
                    self.line(last, p, 6 - 4 * t, tint((124, 143, 58), 1))
                last = p
                if j < 7:
                    continue
                for sign in (-1, 1):
                    length = (1 - t) ** 0.64 * self.u(122, 198)
                    colour = tint((117, 155, 57), self.u(0.59, 1.03))[:3]
                    self.leaf(
                        *p,
                        sign * length + dx * 0.056,
                        -length * 0.34,
                        5 + length * 0.06,
                        colour,
                        12,
                        8
                    )

    def paint(self, slug):
        if slug in ("nettle", "dock", "foxglove"):
            self.herb(slug)
        elif slug == "bracken":
            self.fern()
        elif slug in ("oxeye", "yarrow", "buttercup"):
            self.flowers(slug)
        else:
            self.seeds(slug)
        low = slug in ("nettle", "dock", "foxglove", "bracken")
        height = {
            "rush": 1,
            "hairgrass": 0.72,
            "cocksfoot": 0.85,
            "red_fescue": 0.88,
        }.get(slug, 0.35 if low else 0.58)
        self.grass(slug, 59 if low else 155, height)
        # Loose basal leaves drape outwards from small, separate crowns.
        for i in range(63):
            root = self.u(356, 660)
            side = 1 if root > 512 else -1
            self.leaf(
                root,
                1025,
                side * self.u(76, 304),
                -self.u(24, 240),
                self.u(3, 10),
                tint((137, 136, 68), self.u(0.52, 1.05))[:3],
                self.u(40, 147),
            )

        img = self.img.resize((256, 256), Image.Resampling.LANCZOS)
        p = np.array(img)
        # Keep fine stem coverage at the renderer's half-alpha threshold.
        p[:, :, 3] = np.clip(p[:, :, 3].astype(float) * 1.24, 0, 255)
        # Break up the contact edge so the two planes do not leave a cross
        # on bare soil. Compress only the lowest fifth of each silhouette.
        y, x = np.mgrid[:256, :256]
        t = np.clip((y - 195) / 60, 0, 1)
        source = np.rint(128 + (x - 128) / (1 - 0.73 * t * t)).astype(int)
        p = p[y, np.clip(source, 0, 255)]
        p[(source < 0) | (source > 255)] = 0
        mask = (y > 215) & (
            y > 260 - 0.42 * np.abs(x - 128) - 9 * np.sin(x * 0.5) - 4 * np.cos(x * 1.3)
        )
        p[mask] = 0
        return Image.fromarray(p)


def export(path, slug, width, height):
    m = Model()
    texture = Image.new("RGBA", (512, 256))
    for view in range(2):
        texture.paste(Plant(slug, view).paint(slug), (view * 256, 0))
        points = []
        for x, z in [(-1, 0), (1, 0), (1, 1), (-1, 1)]:
            p = x * width / 2
            d = (z - 0.5) * width * 0.15
            points.append((p, d, z * height) if view == 0 else (-d, p, z * height))
        left = view * 0.5
        m.face(points, slug, [(left, 1), (left + 0.5, 1), (left + 0.5, 0), (left, 0)])
    return m.save(path, texture)
