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
    """Continuous rump-to-neck loft and a turned, independently pitched head."""
    coat = "pied_red" if brown else "pied"
    if calf:
        coat = "pied_calf"
    elif grazing and not brown:
        coat = "pied_grazer"
    dark = "chestnut" if brown else "hide"

    def profile(rows, key, n, blaze=False):
        # Clockwise from the belly as seen from the tail. The back is halfway around.
        angles = np.arange(n) * math.tau / n
        rings = [
            [(x, w * math.sin(t), z - h * math.cos(t)) for t in angles]
            for x, z, w, h in rows
        ]
        for i in range(len(rings) - 1):
            a, b = rings[i : i + 2]
            u, v = [(r[0][0] - rows[0][0]) / (rows[-1][0] - rows[0][0]) for r in (a, b)]
            for j in range(n):
                k = (j + 1) % n
                pts = [a[j], a[k], b[k], b[j]]
                if blaze and j in (n // 2 - 1, n // 2) and i > 0:
                    # Inset a tapered forehead marking flush with the face.
                    edge, mid = (j, k) if k == n // 2 else (k, j)
                    widths = [0, 0.24, 0.68, 0.39, 0.27, 0.15]

                    def stripe(ring, width, edge=edge, mid=mid):
                        return (
                            np.array(ring[mid]) * (1 - width)
                            + np.array(ring[edge]) * width
                        )

                    left, right = stripe(a, widths[i]), stripe(b, widths[i + 1])
                    order = 1 if mid == k else -1
                    m.face([a[edge], left, right, b[edge]][::order], key)
                    m.face([left, a[mid], b[mid], right][::order], "ivory")
                else:
                    m.face(
                        pts,
                        key,
                        [(u, j / n), (u, (j + 1) / n), (v, (j + 1) / n), (v, j / n)],
                    )
        uv = [(0.5 + 0.45 * math.sin(t), 0.5 + 0.45 * math.cos(t)) for t in angles]
        m.face(rings[0][::-1], key, uv[::-1])
        m.face(rings[-1], key, uv)

    trunk = [
        (-1.105, 1.135, 0.098, 0.14),
        (-1.029, 1.079, 0.268, 0.335),
        (-0.83, 1.045, 0.361, 0.442),
        (-0.565, 1.037, 0.349, 0.415),
        (-0.262, 0.977, 0.376, 0.459),
        (0.082, 0.974, 0.401, 0.469),
        (0.355, 1.04, 0.351, 0.444),
        (0.518, 1.07, 0.31, 0.392),
    ]
    if grazing:
        neck = [
            (0.673, 0.976, 0.24, 0.34),
            (0.836, 0.777, 0.197, 0.297),
            (0.958, 0.612, 0.165, 0.247),
            (1.074, 0.527, 0.127, 0.158),
        ]
    else:
        neck = [
            (0.672, 1.124, 0.225, 0.309),
            (0.837, 1.236, 0.176, 0.24),
            (0.985, 1.347, 0.151, 0.193),
            (1.059, 1.407, 0.121, 0.137),
        ]
    profile(trunk + neck, coat, 12)
    start = len(m.faces)
    profile(
        [
            (-0.146, 0.017, 0.101, 0.121),
            (-0.061, 0.012, 0.159, 0.178),
            (0.059, 0.004, 0.177, 0.176),
            (0.182, -0.014, 0.143, 0.133),
            (0.302, -0.019, 0.103, 0.096),
            (0.379, -0.015, 0.096, 0.082),
        ],
        dark,
        12,
        True,
    )
    profile(
        [
            (0.319, -0.022, 0.092, 0.078),
            (0.382, -0.018, 0.126, 0.097),
            (0.448, -0.007, 0.115, 0.076),
            (0.468, -0.003, 0.082, 0.046),
        ],
        "muzzle",
        10,
    )
    for s in (-1, 1):
        m.tube(
            (0.084, s * 0.152, 0.043),
            (0.092, s * 0.179, 0.047),
            0.03,
            "black",
            8,
            r2=0.021,
        )
        m.tube((0.098, s * 0.179, 0.052), (0.099, s * 0.182, 0.052), 0.005, "ivory", 5)
        m.tube(
            (0.439, s * 0.066, 0.019),
            (0.463, s * 0.069, 0.028),
            0.023,
            "hide",
            7,
            r2=0.016,
        )
        # Ears splay out from the poll with a recessed inner fold and yellow tag.
        rim = [
            (-0.044, 0.111, 0.072),
            (-0.111, 0.222, 0.153),
            (-0.052, 0.373, 0.096),
            (-0.034, 0.313, 0.035),
            (-0.046, 0.208, 0.034),
        ]
        rim = [(x, s * y, z + s * 0.025 * (y - 0.12) / 0.25) for x, y, z in rim]
        for j in range(len(rim)):
            a, b = rim[j - 1], rim[j]
            m.face([a, b, (-0.052, s * 0.241, 0.103)][::-s], "muzzle")
            m.face([a, b, (-0.144, s * 0.241, 0.101)][::s], dark)
        m.box((-0.033, s * 0.273, 0.021), (0.016, 0.052, 0.082), "gold")
    pitch = math.radians(69 if grazing else 38 if calf else 43)
    yaw = math.radians(
        13 if grazing and brown else -8 if grazing else -32 if calf else -19
    )
    c, d = math.cos(pitch), math.sin(pitch)
    f, g = math.cos(yaw), math.sin(yaw)
    rotation = np.array([[f * c, -g, f * d], [g * c, f, g * d], [-d, 0, c]])
    origin = (neck[-1][0], 0, neck[-1][1] - 0.035)
    for points, _, _ in m.faces[start:]:
        points[:] = points @ rotation.T * (1.12 if calf else 1) + origin
    for s in (-1, 1):
        for rear in (False, True):
            # Hock angles back on the rear legs. Stagger the near and far feet.
            a = -0.783 if rear else 0.431
            foot = (
                a
                + s
                * (0.076 if rear else 0.121 if grazing else 0.084)
                * (-1 if brown else 1)
                + (-0.051 if rear else 0)
            )
            knee = a + (-0.078 if rear else 0.024) + s * 0.039 * (-1 if brown else 1)
            y = s * (0.216 if rear else 0.201)

            def section(cx, height, rx, ry, y=y):
                return [
                    (cx + rx * math.cos(t), y + ry * math.sin(t), height)
                    for t in np.arange(7) * math.tau / 7
                ]

            limb = [
                section(foot + 0.023, 0, 0.083, 0.056),
                section(foot + 0.021, 0.042, 0.08, 0.056),
                section(foot, 0.086, 0.061, 0.051),
                section(foot - 0.027, 0.142, 0.046, 0.039),
                section(0.32 * foot + 0.68 * knee, 0.321, 0.047, 0.044),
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
                material = "rubber" if j < 2 else "ivory" if j < 5 else dark
                m.sides(limb[j], limb[j + 1], material)
            m.face(limb[0][::-1], "rubber", [(0.5, 0.5)] * 7)
    if not calf:
        profile(
            [
                (-0.816, 0.61, 0.09, 0.089),
                (-0.686, 0.593, 0.18, 0.146),
                (-0.556, 0.582, 0.165, 0.129),
                (-0.404, 0.597, 0.068, 0.071),
            ],
            "muzzle",
            8,
        )
    # A bent tail ending in a tapered brush.
    sweep = -0.185 if brown else 0.11 if grazing else -0.046
    last = None
    for x, z, w, swing in [
        (-1.18, 0.346, 0.006, 1.12),
        (-1.164, 0.454, 0.047, 1),
        (-1.148, 0.624, 0.021, 0.78),
        (-1.137, 0.881, 0.024, 0.34),
        (-1.11, 1.243, 0.032, 0.08),
        (-0.988, 1.389, 0.044, 0),
    ]:
        ring = [
            (x + w * math.cos(t), swing * sweep + w * math.sin(t), z)
            for t in np.arange(6) * math.tau / 6
        ]
        if last is not None:
            m.sides(last, ring, dark)
        last = ring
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
