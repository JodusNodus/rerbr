"""Generate two views and a tapered woody skeleton from one seeded crown in Z-up metres."""

import itertools
from math import cos, sin, tau
from random import Random

import numpy as np
from mesh import Model, axes
from PIL import Image, ImageDraw

# Height, width/height, first fork, stem radius/height, summer leaf colour, bark.
SPECIES = {
    "oak": (15, 1.15, 0.235, 0.027, (88, 105, 47), (100, 82, 63)),
    "beech": (18, 0.86, 0.27, 0.019, (76, 104, 48), (129, 126, 112)),
    "birch": (14, 0.63, 0.32, 0.012, (114, 134, 59), (201, 195, 179)),
    "alder": (12, 0.79, 0.17, 0.018, (68, 93, 52), (99, 89, 75)),
    "hornbeam": (10, 0.71, 0.12, 0.021, (87, 111, 42), (119, 114, 92)),
    "snag": (6, 0.78, 0.28, 0.036, None, (139, 125, 104)),
}
MODELS = [
    (
        f"tree_{key}_{i + 1}",
        f"{key.title() if key != 'snag' else 'Broken trunk'} · {i + 1}",
        "vegetation",
        (key, i),
    )
    for key in SPECIES
    for i in range(3)
]
W = 640
H = 736
BARK = 64


def bark(key, colour):
    rng = np.random.default_rng(list(SPECIES).index(key))

    def noise(u, v):
        return np.asarray(
            Image.fromarray(rng.standard_normal((v, u)).astype("f")).resize(
                (W * 2, BARK)
            )
        )

    grain = 0.075 * noise(1280, 64) + 0.09 * noise(28, 18) + 0.06 * noise(8, 5)
    if key == "birch":
        grain -= 0.65 * (noise(340, 22) > 1.42)
    else:
        grain -= 0.24 * (noise(32, 58) > 1.18)
    return Image.fromarray(
        np.clip(np.array(colour) * (1 + grain[:, :, None]), 0, 255).astype("uint8")
    )


def limb(model, a, b, ra, rb, sides, height, cap=False):
    u, v = axes(a, b)
    # Share horizontal rings along the upright stem.
    if sides == 6:
        u, v = np.eye(3)[:2]
    ring = [cos(i * tau / sides) * u + sin(i * tau / sides) * v for i in range(sides)]
    y = 1 - BARK / height

    def end(p):
        # A diagonal fracture on the crown of the dead stem.
        tip = b + p * rb
        if cap and sides == 6:
            tip[2] += rb * (1.9 * p[0] - 0.7 * p[1])
        return tip

    for i, p in enumerate(ring):
        q = ring[(i + 1) % sides]
        top = y + BARK / height * (0.06 + 0.88 * i / sides)
        bottom = top + BARK / height * 0.88 / sides
        model.face(
            [a + p * ra, a + q * ra, end(q), end(p)],
            "bark",
            [(0.03, top), (0.03, bottom), (0.97, bottom), (0.97, top)],
        )
    if cap:
        model.face(
            [end(p) for p in ring],
            "bark",
            [
                (
                    0.55 + 0.04 * cos(i * tau / sides),
                    y + BARK / height * (0.5 + 0.42 * sin(i * tau / sides)),
                )
                for i in range(sides)
            ],
        )


def crown(key, variant, width, tips):
    """Branch endpoints follow a rounded envelope, with a different leader per tree."""
    rng = Random(key + str(variant))
    fork, stem = SPECIES[key][2:4]
    lean = np.array([rng.uniform(-1, 1), rng.uniform(-1, 1), 0]) * 0.076

    def axis(z):
        return np.array([0, 0, z]) + lean * max(0, z - fork)

    levels = [(0, 1.52), (0.075, 1), (fork, 0.8), (0.69, 0.45), (0.88, 0.08)]
    wood = [
        (axis(a), axis(b), stem * r, stem * s)
        for (a, r), (b, s) in itertools.pairwise(levels)
    ]
    limbs = []
    for i in range(22):
        t = i / 22
        angle = 2.4 * i + rng.uniform(-0.42, 0.42) + variant
        radial = np.array([cos(angle), sin(angle), 0])
        rise = 0.22 if key in ("hornbeam", "alder") else 0.14
        z = fork + (0.856 - fork) * (t * (1 - rise) + rise)
        reach = (
            width
            * (0.32 if key == "birch" else 0.35)
            * rng.uniform(0.72, 1.09)
            * (1 - (t * 1.03 - 0.28) ** 2) ** 0.64
        )
        if key == "oak":
            reach *= 1.02
            z -= 0.046
        elif key == "birch":
            reach *= 1.08 - 0.52 * t
            z += 0.018
        elif key == "hornbeam":
            reach *= 0.93 - 0.21 * t
        elif key == "beech":
            reach *= 1.1 - 0.36 * t
        else:
            reach *= 0.9 + 0.08 * sin(i)
        reach *= 0.91 + 0.1 * sin(angle * 3 + variant)
        a = axis(fork + t * (0.74 - fork))
        b = axis(z) + radial * reach
        b[2] += rng.uniform(-0.076, 0.05)
        elbow = 0.55 * a + 0.45 * b + np.array([0, 0, rng.uniform(-0.04, 0.04)])
        wood.extend(
            [(a, elbow, stem * 0.49, stem * 0.3), (elbow, b, stem * 0.3, 0.0013)]
        )
        if i < 5:
            limbs.append((a, elbow, b))
        for j in range(4):
            phi = angle + rng.uniform(-1.35, 1.35)
            tip = b if not j else elbow * 0.42 + b * 0.58
            tip = tip + np.array(
                [
                    width * cos(phi) * 0.046,
                    width * sin(phi) * 0.046,
                    rng.uniform(0.012, 0.087),
                ]
            )
            tip[2] = min(0.87, tip[2])
            wood.append((elbow, tip, 0.004, 0.001))
            tips.append(tip)
    for i in range(7):
        tip = axis(0.867 + rng.uniform(-0.026, 0.018)) + np.array(
            [width * cos(i), width * sin(i), 0]
        ) * (0.11 if key == "oak" else 0.053)
        tips.append(tip)
        wood.append((axis(0.755), tip, 0.006, 0.001))
    return wood, limbs


def paint(img, key, variant, width, tips, wood, view):
    rng = Random(key + str((variant, view)))
    leaf, colour = SPECIES[key][4:]
    draw = ImageDraw.Draw(img)

    def project(p):
        return int(W * (0.5 + p[view] / width)), int(H * (1 - p[2]))

    for a, b, ra, rb in wood:
        x, y = project(a)
        u, v = project(b)
        scale = 1.48 * W / width
        for k in range(7):
            t = k / 7
            draw.line(
                (
                    x + (u - x) * t,
                    y + (v - y) * t,
                    x + (u - x) * (t + 1 / 7),
                    y + (v - y) * (t + 1 / 7),
                ),
                tuple(int(c * 0.78) for c in colour),
                max(1, int(scale * (ra + t * (rb - ra)))),
            )
    # Draw far sprays first. Light the individual sprays and leaflets separately,
    # leaving holes between twigs even inside the crown.
    for p in sorted(tips, key=lambda p: p[1 - view]):
        x, y = project(p)
        shade = (
            0.48 + 0.55 * p[2] + 0.36 * p[1 - view] / width + rng.uniform(-0.16, 0.13)
        )
        for _ in range(20):
            dx = rng.gauss(0, 30 if key == "oak" else 23)
            dy = rng.gauss(0, 16 if key == "oak" else 22)
            if key == "birch":
                dy += abs(dx) * 0.73
            u, v = x + dx, y + dy
            draw.line((x, y, u, v), (55, 50, 32), 1)
            light = shade - dy * 0.006 + dx * 0.001 + rng.uniform(-0.18, 0.21)
            for _ in range(54):
                xx = u + rng.gauss(0, 8.4)
                yy = v + rng.gauss(0, 10 if key == "birch" else 6.8)
                s = rng.uniform(0.69, 1.33) * max(0.31, light + (v - yy) * 0.012)
                r = rng.uniform(1, 2.7 if key == "birch" else 3.2)
                tint = tuple(min(255, int(c * s)) for c in leaf)
                draw.line(
                    (xx, yy, xx + r * dx / 24, yy + r * rng.uniform(-1, 1.6)),
                    tint,
                    int(r) + 1,
                )
    # Leave transparent guard pixels around each view.
    alpha = np.asarray(img.getchannel("A"))
    border = mask()
    img.putalpha(Image.fromarray(np.minimum(alpha, border)))


def mask():
    y, x = np.ogrid[:H, :W]
    border = np.minimum(np.minimum(x, W - 1 - x), y)
    return np.clip((border - 3) * 20, 0, 255).astype("uint8")


def export(path, key, variant):
    height, width, _fork, radius, leaf, colour = SPECIES[key]
    height *= (0.88, 1, 1.13)[variant]
    width *= (1.09, 0.94, 1)[variant]
    h = H + BARK if leaf else BARK
    atlas = Image.new("RGBA", (2 * W, h))
    atlas.paste(bark(key, colour), (0, h - BARK))
    model = Model()
    tips = []
    wood, limbs = crown(key, variant, width, tips)
    if leaf:
        for i in range(2):
            img = Image.new("RGBA", (W, H))
            paint(img, key, variant, width, tips, wood, i)
            atlas.paste(img, (i * W, 0))
            half = np.eye(3)[i] * width * 0.5
            top = np.array([0, 0, 1.0])
            model.face(
                [-half, half, half + top, -half + top],
                "canopy",
                [(i / 2, H / h), ((i + 1) / 2, H / h), ((i + 1) / 2, 0), (i / 2, 0)],
            )
        # Keep the solid leader below the foliage. Higher wood is already
        # painted inside the crown, where a solid shaft would stand out.
        for a, b, ra, rb in wood[:2]:
            limb(model, a, b, ra, rb, 6, h)
        a, b, ra, _ = wood[2]
        centre = a + 0.32 * (b - a)
        limb(model, a, centre, ra, radius * 0.48, 6, h)
        limb(model, centre, a + 0.61 * (b - a), radius * 0.48, 0.001, 6, h)
        for a, b, c in limbs:
            limb(model, a, b, radius * 0.53, radius * 0.34, 4, h)
            limb(model, b, c, radius * 0.34, 0.002, 4, h)
    else:
        rng = Random(variant + 77)
        top = np.array([(0.09, -0.04, 0.16)[variant], 0.07, 1])
        mid = top * 0.58 + np.array([0.04, 0, 0])
        foot = mid * 0.16
        limb(model, np.zeros(3), foot, radius * 1.76, radius * 1.04, 6, h)
        limb(model, foot, mid, radius * 1.04, radius * 0.83, 6, h)
        limb(model, mid, top, radius * 0.83, radius * 0.52, 6, h, True)
        for i in range(6):
            a = mid * rng.uniform(0.42, 1)
            phi = i * 2.4 + variant
            reach = rng.uniform(0.06, 0.245)
            b = a + np.array(
                [cos(phi) * reach, sin(phi) * reach, rng.uniform(-0.05, 0.26)]
            )
            limb(model, a, b, radius * 0.47, radius * 0.22, 4, h, True)
            if i % 2 == variant % 2:
                limb(
                    model,
                    b,
                    b
                    + np.array(
                        [
                            0.14 * cos(phi + 0.76),
                            0.14 * sin(phi + 0.76),
                            rng.uniform(0.04, 0.21),
                        ]
                    ),
                    radius * 0.22,
                    0.003,
                    4,
                    h,
                    True,
                )
    for points, _, _ in model.faces:
        points *= height
    return model.save(path, atlas, smooth=True)
