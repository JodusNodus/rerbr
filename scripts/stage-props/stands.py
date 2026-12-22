"""Norway spruce growth forms and field boundaries for the Ardennes summer set."""

from math import cos, pi, sin
from random import Random

from mesh import Model
from PIL import Image, ImageDraw

# Width, height and fraction of the trunk below the first green whorl.
SPRUCE = [
    ("spruce_young", "Young spruce", 3.9, 7.5, 0.07),
    ("spruce_edge", "Open-grown spruce", 6.4, 15, 0.14),
    ("spruce_stand", "Plantation spruce", 5.2, 19, 0.32),
    ("spruce_old", "Old spruce", 7.0, 23, 0.46),
]
HEDGES = [
    ("hedge_hawthorn", "Flowering hawthorn", 5.4, 1.8, (85, 106, 43)),
    ("hedge_hazel", "Loose hazel", 5.8, 2.4, (98, 119, 51)),
    ("hedge_beech", "Cut beech", 4.8, 1.42, (85, 111, 42)),
    ("hedge_blackthorn", "Blackthorn thicket", 5.3, 1.9, (65, 89, 48)),
]
MODELS = [
    (key, name, "vegetation", (key, w, h, arg))
    for key, name, w, h, arg in SPRUCE + HEDGES
]


def tint(colour, light):
    return tuple(int(c * light) for c in colour)


def spruce(key, base, view):
    rng = Random(key + str(view))
    img = Image.new("RGBA", (256, 704))
    draw = ImageDraw.Draw(img)
    radius = 6 if key == "spruce_young" else 8
    for i in range(-radius, radius + 1):
        draw.line(
            (128 + i, 703, 128 + i * 0.16, 15),
            tint((103, 82, 63), 0.96 - 0.3 * i / radius),
        )
    for _ in range(120):
        x = rng.randint(122, 134)
        y = rng.randint(330, 703)
        if abs(x - 128) < radius * y / 704:
            draw.line((x, y, x, y - rng.randrange(2, 15)), (68, 58, 50))
    # Whorls seen in projection. Back boughs are darker, and older lateral
    # branches hang down before turning up at their tips.
    boughs = []
    for i in range(39):
        t = (i + rng.random()) / 39
        y = 39 + 618 * t * (1 - base)
        for j in range(5):
            phi = i * 2.39 + j * 1.257 + view * 0.785 + rng.uniform(-0.22, 0.22)
            width = (0.032 + 0.96 * t**0.8) * rng.uniform(0.72, 1.09)
            boughs.append((sin(phi) * width, cos(phi) * width, y, t))
    for depth, x, y, t in sorted(boughs):
        dx = x * 98
        drop = (t**1.5 * 56 - 9) * rng.uniform(0.6, 1.3) + depth * 10
        light = 0.94 + 0.28 * depth - 0.18 * t + rng.uniform(-0.21, 0.19)
        tone = (72, 99, 59) if base < 0.2 else (65, 88, 60)
        prev = (128, y)
        for j in range(31):
            s = j / 30
            u = 128 + dx * s
            v = y + drop * s * (1.9 - s) - 8 * s**4
            if j:
                draw.line((prev, (u, v)), (62, 55, 40), 1 if s > 0.5 else 2)
            prev = (u, v)
            length = (0.32 + 0.68 * t) * (1.12 - 0.72 * s) * rng.uniform(11, 39)
            for _ in range(4):
                a = u + rng.uniform(-0.65, 0.65) * length
                b = v + length * rng.uniform(-0.45, 1.04)
                green = tint(tone, light * (0.74 + 0.59 * s) * rng.uniform(0.64, 1.28))
                draw.line((u, v, a, b), green, 2)
                for k in range(4):
                    f = k * 0.25
                    px, py = a + f * (u - a), b + f * (v - b)
                    draw.line(
                        (px, py, px + rng.uniform(-4, 4), py + rng.uniform(-4, 4)),
                        green,
                        1,
                    )
    if base > 0.2:
        for i in range(16):
            y = rng.uniform(706 - 620 * base, 655)
            draw.line(
                (128, y, 128 + rng.uniform(-24, 24), y + rng.uniform(-14, 18)),
                (74, 61, 44),
                2,
            )
    return img


def hedge(key, colour):
    rng = Random(key)
    img = Image.new("RGBA", (1024, 256))
    draw = ImageDraw.Draw(img)
    trimmed = key == "hedge_beech"
    gaps = [rng.uniform(100, 920) for _ in range(2)]
    clusters = []
    for i in range(32):
        root = 32 + i * 31
        top = (
            42 + rng.uniform(-7, 7)
            if trimmed
            else 60 + 21 * sin(i * 0.81) + rng.uniform(-20, 20)
        )
        if not trimmed and min(abs(root - g) for g in gaps) < 46:
            top += 73
        for j in range(5):
            u, v = root, 256
            dx = rng.uniform(-11, 11)
            for k in range(6):
                a = u + dx + rng.uniform(-10, 10)
                b = v - (256 - top) / 6 + rng.uniform(-3, 3)
                draw.line((u, v, a, b), (61, 48, 31), max(1, 5 - k))
                if k >= 1 or rng.random() < 0.54:
                    clusters.append((a, b, k))
                u, v = a, b
    rng.shuffle(clusters)
    for x, y, k in clusters:
        light = 0.49 + 0.45 * k / 5 + rng.uniform(-0.28, 0.25)
        for _ in range(104):
            u, v = x + rng.gauss(0, 14), y + rng.gauss(0, 11)
            if not (0 < u < 1024 and 0 < v < 256):
                continue
            if v < 13 + (16 if trimmed else 0) + max(
                0, 34 - min(u, 1024 - u)
            ) * 0.8 + rng.uniform(-7, 7):
                continue
            shade = light + (y - v) * 0.012 + rng.uniform(-0.1, 0.21)
            draw.line(
                (u, v, u + rng.uniform(-6, 6), v + rng.uniform(-5, 5)),
                tint(colour, max(0.18, shade)),
                rng.randint(2, 6),
            )
        if key == "hedge_hawthorn" and k > 2 and rng.random() < 0.31:
            for _ in range(10):
                u, v = x + rng.gauss(0, 6), y + rng.gauss(0, 5)
                draw.ellipse(
                    (u, v, u + 2, v + 2), tint((191, 182, 147), rng.uniform(0.7, 1.2))
                )
    return img


def export(path, key, width, height, arg):
    model = Model()
    if key.startswith("spruce_"):
        atlas = Image.new("RGBA", (1024, 704))
        for i in range(4):
            atlas.paste(spruce(key, arg, i), (256 * i, 0))
            x, y = width * 0.5 * cos(pi * i / 4), width * 0.5 * sin(pi * i / 4)
            model.face(
                [(-x, -y, 0), (x, y, 0), (x, y, height), (-x, -y, height)],
                "spruce",
                [(i / 4, 1), ((i + 1) / 4, 1), ((i + 1) / 4, 0), (i / 4, 0)],
            )
    else:
        atlas = hedge(key, arg)
        for side in (-1, 1):

            def point(u, v, side=side):
                return (
                    (u - 0.5) * width,
                    side * (0.42 - 0.27 * v) + 0.14 * sin(2 * pi * u),
                    v * height,
                )

            for i in range(4):
                a, b = i / 4, (i + 1) / 4
                u, v = (a, b) if side == 1 else (1 - a, 1 - b)
                model.face(
                    [point(a, 0), point(b, 0), point(b, 1), point(a, 1)],
                    "hedge",
                    [(u, 1), (v, 1), (v, 0), (u, 0)],
                )
    return model.save(path, atlas)
