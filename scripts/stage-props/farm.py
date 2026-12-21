"""Static Ardennes pasture and farmyard scenery. Units are metres."""

import math

import numpy as np


def wheel(m, x, y, r, width, drive=True):
    s = np.sign(x)
    n = 16 if drive else 14

    def point(dx, angle, radius):
        return (x + dx, y + radius * math.sin(angle), r - radius * math.cos(angle))

    def ring(dx, radius):
        return [point(dx, i * math.tau / n, radius * r) for i in range(n)]

    half = width / 2
    for a, b in zip(
        [(-half, 0.84), (-half * 0.73, 0.973), (half * 0.73, 0.973)],
        [(-half * 0.73, 0.973), (half * 0.73, 0.973), (half, 0.84)],
    ):
        m.sides(ring(*a), ring(*b), "tread" if not drive and a[1] == b[1] else "rubber")
    for side in (-1, 1):
        m.sides(
            ring(side * half, 0.84)[::side], ring(side * half, 0.54)[::side], "rubber"
        )
    m.tube(
        (x - half - 0.006, y, r),
        (x + half + 0.006, y, r),
        0.55 * r,
        "red" if drive else "ivory",
        n,
    )
    m.tube((x + s * half, y, r), (x + s * (half + 0.062), y, r), 0.23 * r, "iron", 10)
    if not drive:
        return
    # Raised pairs of angled lugs across the shoulders.
    for i in range(n):
        angle = i * math.tau / n
        for sign in (-1, 1):

            def tread(radius, offset, sign=sign, angle=angle):
                return [
                    point(sign * w * half, angle + delta + offset, r * radius)
                    for w, delta in [(0, 0), (0.89, 0.124)]
                ]

            a, b = tread(1, 0)
            c, d = tread(1, 0.083)
            e, f = tread(0.94, 0)
            g, h = tread(0.94, 0.083)
            for quad in [(a, b, d, c), (e, f, b, a), (c, d, h, g), (b, f, h, d)]:
                m.face(quad[::-sign], "tread")


def tractor(m):
    m.box((0, -0.08, 0.88), (0.86, 3.8, 0.56), "iron", 0.08)
    for y, r, width in [(1.13, 0.91, 0.56), (-1.37, 0.615, 0.406)]:
        m.tube((-1, y, r), (1, y, r), 0.132, "iron", 8)
        for s in (-1, 1):
            wheel(m, s * 0.929, y, r, width)
    m.box((0, -1.19, 1.473), (0.982, 1.94, 0.85), "green", 0.102)
    m.box((0, -2.16, 1.45), (0.85, 0.08, 0.656), "rubber", 0.028)
    for i in range(7):
        m.box((0, -2.207, 1.29 + i * 0.069), (0.78, 0.02, 0.018), "iron")
    m.box((0, -2.28, 0.661), (1.05, 0.51, 0.419), "iron", 0.046)
    for i in range(-4, 5):
        m.box((i * 0.109, -2.482, 0.676), (0.09, 0.166, 0.428), "slate", 0.02)
    # Tinted cab, with angled front pillars and an overhanging cream roof.
    m.box((0, 0.537, 1.398), (1.42, 1.758, 0.603), "green", 0.07)
    m.box((0, 0.568, 2.218), (1.379, 1.645, 1.237), "cab", 0.044)
    m.box((0, 0.56, 2.892), (1.74, 2, 0.157), "ivory", 0.052)
    m.box((0, 0.56, 2.801), (1.56, 1.836, 0.068), "black")
    for s in (-1, 1):
        for y in (-0.258, 0.597, 1.382):
            m.box((s * 0.69, y, 2.194), (0.068, 0.065, 1.247), "rubber")
        m.box((s * 0.71, 0.559, 1.712), (0.054, 1.719, 0.064), "black")
        m.box((s * 0.746, 0.438, 1.925), (0.049, 0.176, 0.045), "iron")
        m.box((s * 0.492, -1.183, 1.674), (0.015, 1.81, 0.06), "gold")
        m.box((s * 0.305, -2.211, 1.184), (0.199, 0.035, 0.109), "ivory", 0.01)
        m.box((s * 0.58, -0.38, 2.875), (0.246, 0.149, 0.124), "iron")
        m.box((s * 0.58, -0.459, 2.875), (0.21, 0.02, 0.09), "ivory")
        m.beam(
            (s * 0.67, -0.265, 2.58), (s * 1.109, -0.344, 2.688), 0.041, 0.04, "iron"
        )
        m.box((s * 1.109, -0.344, 2.499), (0.163, 0.088, 0.334), "black", 0.02)
        m.box((s * 0.974, 1.132, 1.887), (0.605, 1.017, 0.1), "green", 0.025)
        for dy in (-1, 1):
            m.beam(
                (s * 0.971, 1.13 + dy * 0.48, 1.884),
                (s * 0.971, 1.13 + dy * 0.84, 1.569),
                0.599,
                0.083,
                "green",
            )
        m.box((s * 1.067, 1.707, 1.808), (0.216, 0.096, 0.098), "red")
        for i in range(3):
            m.box((s * 0.826, -0.051, 0.502 + i * 0.227), (0.363, 0.401, 0.049), "iron")
        m.box((s * 0.94, -0.051, 0.825), (0.046, 0.065, 0.69), "iron")
    m.tube((0.5, -0.51, 1.49), (0.5, -0.51, 2.74), 0.079, "rubber", 8)
    m.tube((0.5, -0.51, 2.71), (0.5, -0.627, 2.906), 0.064, "iron", 8)
    m.tube((-0.602, 0.984, 2.95), (-0.602, 0.984, 3.054), 0.101, "black", 8)
    m.tube(
        (-0.602, 0.984, 3.054), (-0.602, 0.984, 3.219), 0.088, "orange", 10, r2=0.067
    )
    m.beam((0, -0.29, 1.797), (0.508, -0.29, 2.602), 0.024, 0.018, "black")


def trailer(m, tank=False):
    m.box((0, 0, 0.925), (1.712, 4.35, 0.206), "iron")
    for s in (-1, 1):
        m.beam((s * 0.804, -2.071, 0.87), (0, -3.66, 0.541), 0.138, 0.118, "green")
        wheel(m, s * 0.947, 0.415, 0.543, 0.389, False)
        m.box((s * 0.968, 0.415, 1.149), (0.462, 1.29, 0.096), "iron")
        m.box((s * 0.737, 2.182, 0.94), (0.271, 0.05, 0.106), "red")
    m.tube((-1, 0.415, 0.543), (1, 0.415, 0.543), 0.096, "iron", 8)
    m.box((0, -3.048, 0.337), (0.106, 0.092, 0.674), "zinc")
    m.box((0, -3.048, 0.03), (0.24, 0.23, 0.06), "iron")
    if tank:
        m.tube((0, -1.908, 1.918), (0, 1.908, 1.918), 0.898, "zinc", 20)
        for s in (-1, 1):
            m.tube(
                (0, s * 1.9, 1.918), (0, s * 2.087, 1.918), 0.898, "zinc", 20, r2=0.68
            )
            m.tube((0, s * 1.24, 1.918), (0, s * 1.331, 1.918), 0.911, "iron", 20)
        m.tube((0, 0.9, 2.722), (0, 0.9, 2.934), 0.259, "iron", 12)
        m.tube((0, 0.9, 2.933), (0, 0.9, 2.993), 0.306, "green", 12)
        m.tube((0, 2.003, 1.398), (0, 2.368, 1.398), 0.117, "rust", 8)
    else:
        m.box((0, 0, 1.198), (2.382, 4.5, 0.115), "red")
        for s in (-1, 1):
            m.box((s * 1.139, 0, 1.89), (0.085, 4.48, 1.36), "green")
            m.box((0, s * 2.199, 1.89), (2.291, 0.092, 1.36), "green")
            for z in (1.281, 2.526):
                m.box((s * 1.172, 0, z), (0.096, 4.568, 0.098), "red")
                m.box((0, s * 2.243, z), (2.387, 0.098, 0.098), "red")
            for i in range(-2, 3):
                m.box((s * 1.2, i * 1.1, 1.9), (0.072, 0.088, 1.298), "green")
            for x in (-0.571, 0.571):
                m.box((x, s * 2.26, 1.9), (0.088, 0.064, 1.298), "green")


def feeder(m):
    m.tube((0, 0, 0), (0, 0, 0.374), 1.122, "zinc", 16)
    m.tube((0.028, 0.051, 0.365), (0.028, 0.051, 1.343), 0.798, "straw", 14, r2=0.718)
    for i in range(16):
        a, b = i * math.pi / 8, (i + 1) * math.pi / 8

        def rail(t, z):
            return (1.103 * math.cos(t), 1.103 * math.sin(t), z)

        m.beam(rail(a, 0.354), rail(b, 1.22), 0.046, 0.049, "zinc")
        m.beam(rail(a, 1.22), rail(b, 1.22), 0.055, 0.052, "iron")


MODELS = [
    ("farm_tractor", "Pasture tractor", "farm", tractor),
    ("farm_trailer", "High-sided tipper", "farm", trailer),
    ("farm_tank", "Water bowser", "farm", lambda m: trailer(m, True)),
    ("farm_feeder", "Ring feeder with hay", "farm", feeder),
]


def cattle(m, grazing=False, brown=False, calf=False):
    """Body and head profiles run from rump to muzzle. Feet rest on z=0."""
    coat = "pied_red" if brown else "pied"
    dark = "chestnut" if brown else "hide"

    def profile(rows, key, n=10):
        rings = []
        for x, z, w, h in rows:
            rings.append(
                [
                    (x, w * math.cos(t), z + h * math.sin(t))
                    for t in np.arange(n) * math.tau / n
                ]
            )
        for i in range(len(rings) - 1):
            a, b = rings[i : i + 2]
            u = i / (len(rings) - 1)
            v = (i + 1) / (len(rings) - 1)
            for j in range(n):
                k = (j + 1) % n
                m.face(
                    [a[j], a[k], b[k], b[j]],
                    key,
                    [(u, j / n), (u, (j + 1) / n), (v, (j + 1) / n), (v, j / n)],
                )
        uv = [
            (0.5 + 0.45 * math.cos(t), 0.5 + 0.45 * math.sin(t))
            for t in np.arange(n) * math.tau / n
        ]
        m.face(rings[0][::-1], dark, uv[::-1])
        m.face(rings[-1], dark, uv)

    profile(
        [
            (-1.07, 1.116, 0.176, 0.242),
            (-0.926, 1.073, 0.316, 0.399),
            (-0.679, 1.024, 0.355, 0.458),
            (-0.329, 0.992, 0.363, 0.469),
            (0.064, 1.013, 0.405, 0.441),
            (0.395, 1.047, 0.36, 0.435),
            (0.588, 1.077, 0.283, 0.384),
            (0.733, 1.15, 0.202, 0.24),
        ],
        coat,
        12,
    )
    if grazing:
        profile(
            [
                (0.416, 1.091, 0.262, 0.312),
                (0.677, 0.948, 0.218, 0.348),
                (0.884, 0.701, 0.183, 0.327),
                (1.091, 0.521, 0.152, 0.213),
            ],
            dark,
        )
        x, z = 1.109, 0.448
    else:
        profile(
            [
                (0.483, 1.164, 0.267, 0.265),
                (0.724, 1.244, 0.202, 0.233),
                (0.935, 1.313, 0.156, 0.208),
                (1.104, 1.376, 0.132, 0.173),
            ],
            dark,
        )
        x, z = 1.063, 1.395
    # Tapered forehead, jaw, soft nose, white blaze and ear tags.
    profile(
        [
            (x - 0.125, z, 0.123, 0.155),
            (x + 0.025, z, 0.18, 0.219),
            (x + 0.139, z - 0.1, 0.149, 0.202),
            (x + 0.244, z - 0.238, 0.115, 0.138),
            (x + 0.274, z - 0.284, 0.081, 0.061),
        ],
        dark,
    )
    m.tube(
        (x + 0.225, 0, z - 0.235),
        (x + 0.342, 0, z - 0.345),
        0.128,
        "muzzle",
        10,
        r2=0.093,
    )
    m.beam((x + 0.068, 0, z + 0.184), (x + 0.311, 0, z - 0.206), 0.058, 0.026, "ivory")
    for s in (-1, 1):
        m.tube(
            (x + 0.102, s * 0.147, z + 0.006),
            (x + 0.126, s * 0.169, z + 0.008),
            0.027,
            "black",
            7,
        )
        m.tube(
            (x - 0.037, s * 0.13, z + 0.096),
            (x - 0.109, s * 0.323, z + 0.145),
            0.068,
            dark,
            6,
            r2=0.026,
        )
        m.box((x - 0.033, s * 0.267, z + 0.086), (0.016, 0.052, 0.079), "gold")
        m.tube(
            (x + 0.359, s * 0.052, z - 0.286),
            (x + 0.37, s * 0.052, z - 0.291),
            0.018,
            "hide",
            6,
        )
        for rear in (False, True):
            # Hock angles back on the rear legs. Stagger the near and far feet.
            a = -0.783 if rear else 0.431
            foot = a + s * (0.094 if rear else 0.117) + (-0.051 if rear else 0)
            knee = a + (-0.078 if rear else 0.024) + s * 0.039
            y = s * (0.216 if rear else 0.201)

            def section(cx, height, rx, ry, y=y):
                return [
                    (cx + rx * math.cos(t), y + ry * math.sin(t), height)
                    for t in np.arange(7) * math.tau / 7
                ]

            limb = [
                section(foot, 0.069, 0.069, 0.053),
                section(foot - 0.027, 0.142, 0.046, 0.039),
                section(knee, 0.411, 0.069, 0.061),
                section(
                    a + (0.045 if rear else -0.04),
                    0.686,
                    0.163 if rear else 0.107,
                    0.108 if rear else 0.081,
                ),
                section(a, 0.916, 0.196 if rear else 0.152, 0.162 if rear else 0.131),
                section(a, 1.22, 0.131, 0.086),
            ]
            for j in range(len(limb) - 1):
                m.sides(limb[j], limb[j + 1], "ivory" if j < 2 else dark)
            m.box((foot + 0.022, y, 0.047), (0.154, 0.104, 0.094), "rubber", 0.023)
    if not calf:
        m.tube((-0.767, 0, 0.648), (-0.478, 0, 0.618), 0.172, "muzzle", 9, r2=0.098)
    m.tube((-1.026, 0, 1.311), (-1.146, 0.029, 0.663), 0.036, dark, 6, r2=0.017)
    m.tube((-1.146, 0.029, 0.684), (-1.157, 0.068, 0.407), 0.021, dark, 7, r2=0.049)
    if calf:
        for points, _, _ in m.faces:
            points[:, 2] = 0.57 * points[:, 2] + 0.135 * np.minimum(
                points[:, 2] / 0.49, 1
            )
            points[:, :2] *= [0.55, 0.52]


MODELS += [
    ("farm_cow", "Holstein · standing", "livestock", cattle),
    ("farm_grazer", "Holstein · grazing", "livestock", lambda m: cattle(m, True)),
    ("farm_red", "Red pied · grazing", "livestock", lambda m: cattle(m, True, True)),
    (
        "farm_calf",
        "Red pied calf",
        "livestock",
        lambda m: cattle(m, brown=True, calf=True),
    ),
]
