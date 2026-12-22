"""Generate original ReRBR scenery and a track-maker model index."""

import json
import sys
from pathlib import Path

import numpy as np

import belgium
import farm
import facility
import people
import plants
import stands
import strips
import woodland
from mesh import Model


def pole(m, transformer=False):
    m.tube((0, 0, 0), (0, 0, 8), 0.166, "tar", 12, "end", 0.104)
    m.box((0, -0.15, 7.53), (2.18, 0.12, 0.15), "oak", 0.01)
    for s in (-1, 1):
        m.beam((0, -0.13, 6.84), (0.87 * s, -0.13, 7.51), 0.045, 0.055, "iron")
    for x, z in [(-0.94, 7.59), (0.94, 7.59), (0, 7.99)]:
        m.tube((x, -0.15, z - 0.14), (x, -0.15, z + 0.31), 0.033, "iron", 8)
        for i in range(3):
            p = z + 0.07 * i + 0.05
            m.tube((x, -0.15, p), (x, -0.15, p + 0.065), 0.094, "enamel", 10, r2=0.052)
    for z in (1.85, 2.13, 6.85):
        m.tube((0, 0, z), (0, 0, z + 0.042), 0.164 if z < 3 else 0.126, "zinc")
    m.box((0, -0.161, 2), (0.27, 0.025, 0.32), "ivory")
    m.panel(0, -0.176, 2, 0.26, 0.26, "danger")
    if transformer:
        for x in (-0.32, 0.32):
            m.beam((0, -0.11, 4), (x, -0.69, 4.64), 0.06, 0.08, "iron")
            m.box((x, -0.4, 4.66), (0.07, 0.82, 0.09), "iron")
        m.box((0, -0.47, 5.16), (0.88, 0.61, 0.92), "green", 0.032)
        m.box((0, -0.47, 5.64), (0.98, 0.7, 0.07), "iron", 0.016)
        for i in range(-5, 6):
            m.box((i * 0.074, -0.825, 5.16), (0.03, 0.14, 0.72), "enamel")
        for s in (-1, 1):
            x = 0.32 * s
            m.tube((x, -0.47, 5.67), (x, -0.47, 5.89), 0.06, "ivory")
            m.tube((x, -0.47, 5.89), (0.94 * s, -0.15, 7.72), 0.017, "black", 6)


def pasture(m, gate=False):
    a = 2 if gate else 1.5
    for x in (-a, a):
        m.beam((x, 0, 0), (x, 0, 1.31), 0.16, 0.16, "tar", 0.014)
        m.box((x, 0, 1.32), (0.18, 0.18, 0.04), "zinc")
    if gate:
        for x in (-1.86, 0, 1.86):
            m.tube((x, 0, 0.17), (x, 0, 1.19), 0.032, "zinc", 8)
        for z in (0.19, 0.4, 0.64, 0.9, 1.17):
            m.tube((-1.86, 0, z), (1.86, 0, z), 0.029, "zinc", 8)
        for x in (-1.86, 1.86):
            m.beam((x, -0.041, 0.19), (0, -0.041, 1.17), 0.025, 0.045, "zinc")
        for z in (0.25, 1.07):
            m.box((-1.94, -0.06, z), (0.23, 0.05, 0.09), "iron")
        m.box((1.91, -0.073, 1.08), (0.3, 0.055, 0.055), "rust")
    else:
        for z in (0.48, 1.04):
            m.box((0, -0.108, z), (3.16, 0.06, 0.153), "oak", 0.007)
            for x in (-a, a):
                m.tube((x, -0.15, z), (x, -0.135, z), 0.021, "iron", 6)


def logs(m):
    for y in (-0.84, 0.84):
        m.box((0, y, 0.07), (1.83, 0.17, 0.14), "tar", 0.014)
    for row in range(3):
        for i in range(5 - row):
            x = (i - 2 + row * 0.5) * 0.331
            z = 0.303 + 0.286 * row
            m.tube(
                (x, -1.34 + 0.043 * ((3 * i + row) % 5), z),
                (x, 1.25 + 0.033 * ((i + row) % 4), z),
                0.163,
                "bark",
                12,
                "end",
                0.157,
            )
    for y in (-0.84, 0.84):
        pts = [
            (-0.86, 0.13),
            (-0.81, 0.39),
            (-0.47, 0.98),
            (-0.36, 1.05),
            (0.36, 1.05),
            (0.47, 0.98),
            (0.81, 0.39),
            (0.86, 0.13),
        ]
        for (x, z), (u, v) in zip(pts, pts[1:]):
            m.beam((x, y, z), (u, y, v), 0.076, 0.016, "orange")
        m.box((0.63, y, 0.71), (0.087, 0.096, 0.133), "iron")


def picnic(m):
    for i in range(-2, 3):
        m.box((0, i * 0.15, 0.78), (1.98, 0.14, 0.055), "pine", 0.005)
    for s in (-1, 1):
        for y in (0.575, 0.728):
            m.box((0, y * s, 0.455), (1.98, 0.144, 0.055), "oak", 0.006)
        x = s * 0.703
        m.box((x, 0, 0.369), (0.088, 1.59, 0.12), "tar")
        m.box((x, 0, 0.704), (0.09, 0.74, 0.1), "oak")
        for t in (-1, 1):
            m.beam((x, t * 0.54, 0), (x, t * 0.174, 0.754), 0.09, 0.131, "oak", 0.007)
            m.tube(
                (x, t * 0.36, 0.37), (x + s * 0.065, t * 0.36, 0.37), 0.023, "iron", 6
            )
        m.beam((x, 0, 0.395), (0, 0, 0.75), 0.058, 0.09, "oak")


def postbox(m):
    m.box((0, 0, 0.08), (0.63, 0.54, 0.16), "stone", 0.02)
    m.box((0, 0, 0.68), (0.501, 0.41, 1.06), "lime")
    for i in range(12):
        z = 0.205 + i * 0.088
        edges = [-0.26, 0, 0.26] if i % 2 else [-0.26, -0.127, 0.127, 0.26]
        for x, u in zip(edges, edges[1:]):
            m.box(((x + u) / 2, 0, z), (u - x - 0.009, 0.43, 0.079), "brick", 0.004)
    m.box((0, 0, 1.248), (0.61, 0.53, 0.092), "slate", 0.012)
    m.box((0, -0.231, 0.998), (0.408, 0.041, 0.203), "green", 0.01)
    m.box((0, -0.255, 1.01), (0.335, 0.017, 0.056), "black")
    m.box((0, -0.275, 1.05), (0.36, 0.06, 0.022), "zinc")
    m.panel(0, -0.22, 0.677, 0.202, 0.162, "label")


def cabinet(m):
    m.box((0, 0, 0.114), (1.06, 0.49, 0.228), "stone", 0.016)
    m.box((0, 0, 0.759), (0.96, 0.4, 1.096), "iron", 0.023)
    m.box((0, 0, 1.321), (1.012, 0.446, 0.068), "green", 0.015)
    for s in (-1, 1):
        x = s * 0.236
        m.box((x, -0.202, 0.758), (0.459, 0.033, 1.034), "green", 0.007)
        m.box((s * 0.047, -0.237, 0.78), (0.024, 0.043, 0.15), "zinc")
        for i in range(6):
            m.box((x, -0.224, 0.34 + i * 0.042), (0.322, 0.029, 0.019), "iron")
    m.panel(-0.24, -0.221, 1.027, 0.192, 0.192, "danger")


def marker(m):
    m.box((0, 0, 0.322), (0.41, 0.234, 0.644), "ivory", 0.021)
    m.box((0, 0, 0.056), (0.445, 0.27, 0.112), "slate")
    m.box((0, 0, 0.689), (0.41, 0.234, 0.128), "red", 0.033)
    m.panel(0, -0.119, 0.388, 0.342, 0.289, "distance")


def barrier(m):
    for x in (-0.831, 0.831):
        m.box((x, 0, 0.062), (0.242, 0.81, 0.124), "rubber", 0.027)
        m.box((x, 0, 0.642), (0.078, 0.08, 1.18), "zinc")
        m.tube((x, 0, 1.204), (x, 0, 1.289), 0.087, "iron")
        m.tube((x, 0, 1.289), (x, 0, 1.445), 0.074, "gold", 12, r2=0.056)
    for z in (0.463, 1.003):
        m.box((0, -0.061, z), (2.212, 0.049, 0.245), "ivory", 0.008)
        m.panel(0, -0.087, z, 2.193, 0.226, "stripes")
        for x in (-0.831, 0.831):
            m.tube((x, -0.098, z), (x, -0.085, z), 0.018, "iron", 6)


def crowd(m):
    for x in (-1.15, 1.15):
        m.tube((x, 0, 0.028), (x, 0, 1.12), 0.023, "zinc", 8)
        m.tube((x, -0.345, 0.027), (x, 0.345, 0.027), 0.027, "iron", 8)
        for s in (-1, 1):
            m.tube((x, 0, 0.232), (x, s * 0.268, 0.029), 0.014, "zinc", 6)
    for z in (0.257, 1.11):
        m.tube((-1.15, 0, z), (1.15, 0, z), 0.023, "zinc", 8)
    for i in range(-7, 8):
        m.tube((i * 0.145, 0, 0.257), (i * 0.145, 0, 1.11), 0.011, "zinc", 6)
    m.box((0, -0.026, 0.941), (0.482, 0.038, 0.16), "red")


def tyres(m):
    angles = np.arange(20) * np.pi / 10

    def ring(r, z):
        return np.array([r * np.cos(angles), r * np.sin(angles), np.full(20, z)]).T

    for i in range(4):
        z = i * 0.224
        paint = ["rubber", "red", "ivory", "red"][i]
        profile = [
            (0.192, 0),
            (0.299, 0),
            (0.339, 0.033),
            (0.339, 0.191),
            (0.299, 0.224),
            (0.192, 0.224),
            (0.192, 0),
        ]
        for j, ((r, h), (s, k)) in enumerate(zip(profile, profile[1:])):
            m.sides(
                ring(r, z + h),
                ring(s, z + k),
                "rubber" if j == 5 else "tread" if j == 2 and not i else paint,
            )
    for x in (-0.345, 0.345):
        m.box((x, 0, 0.448), (0.018, 0.056, 0.897), "black")
        m.box((x * 0.762, 0, 0.9), (0.177, 0.056, 0.011), "black")


def shelter(m):
    for x in (-1.16, 1.16):
        for y in (-0.57, 0.57):
            m.beam((x, y, 0), (x, y, 2.12 + y * 0.2), 0.118, 0.118, "tar", 0.008)
            m.box((x, y, 0.11), (0.163, 0.163, 0.22), "stone")
        m.beam((x, -0.803, 1.96), (x, 0.803, 2.28), 0.117, 0.12, "oak")
        m.box((x, 0, 0.402), (0.073, 1.18, 0.116), "oak")
        for i in range(6):
            m.box((x, 0, 0.59 + i * 0.146), (0.049, 1.1, 0.138), "oak")
    for i in range(13):
        m.box(
            (0, 0.622, 0.276 + i * 0.146),
            (2.415, 0.049, 0.137),
            "oak" if i % 3 else "pine",
        )
    for i in range(3):
        m.box((0, 0.41 - i * 0.16, 0.49), (2.2, 0.15, 0.057), "pine")
    for i in range(14):
        x = (i - 6.5) * 0.201
        m.beam((x, -0.857, 2.04), (x, 0.857, 2.382), 0.201, 0.063, "slate")
        m.beam(
            (x + 0.094, -0.857, 2.078), (x + 0.094, 0.857, 2.42), 0.016, 0.036, "iron"
        )
    m.box((0.725, 0.564, 1.454), (0.362, 0.047, 0.542), "green")
    m.panel(0.725, 0.537, 1.454, 0.302, 0.476, "ivory")


def wall(m):
    rng = np.random.default_rng(42)
    m.box((0, 0, 0.4), (2.99, 0.366, 0.8), "iron")
    for i in range(5):
        widths = rng.uniform(0.25, 0.55, 7 + i % 2)
        edges = np.r_[0, np.cumsum(widths) / sum(widths)] * 3 - 1.5
        for a, b in zip(edges, edges[1:]):
            m.box(
                ((a + b) / 2, 0, i * 0.16 + 0.08),
                (b - a - 0.009, rng.uniform(0.384, 0.436), 0.153),
                rng.choice(["slate", "stone", "stone", "stone"]),
                0.015,
            )
    for i in range(6):
        m.box((i * 0.5 - 1.25, 0, 0.845), (0.49, 0.493, 0.097), "slate", 0.012)


def bollard(m):
    m.box((0, 0, 0.49), (0.128, 0.073, 0.98), "ivory", 0.014)
    m.box((0, 0, 0.77), (0.132, 0.077, 0.24), "black", 0.014)
    for s in (-1, 1):
        m.box(
            (0, s * 0.041, 0.772),
            (0.051, 0.012, 0.14),
            "orange" if s == -1 else "ivory",
            0.006,
        )
    m.box((0, 0, 0.052), (0.176, 0.13, 0.104), "rubber", 0.014)


def trough(m):
    m.box((0, 0, 0.065), (1.83, 0.77, 0.13), "stone", 0.02)
    for s in (-1, 1):
        m.box((0, s * 0.339, 0.328), (1.83, 0.096, 0.433), "stone", 0.025)
        m.box((s * 0.867, 0, 0.328), (0.096, 0.59, 0.433), "stone", 0.013)
    m.box((0, 0, 0.352), (1.65, 0.59, 0.016), "green")
    m.beam((-0.62, 0.474, 0), (-0.62, 0.474, 1.235), 0.16, 0.16, "tar", 0.014)
    m.tube((-0.62, 0.426, 1.033), (-0.62, 0.016, 1.033), 0.037, "rust")
    m.tube((-0.62, 0.016, 1.063), (-0.62, 0.016, 0.926), 0.041, "iron")
    m.box((-0.62, 0.474, 1.25), (0.186, 0.186, 0.053), "zinc")


MODELS = [
    ("field_wall", "Fieldstone wall", "farm", wall),
    ("spring_trough", "Spring trough", "farm", trough),
    ("verge_post", "Reflector post", "roadworks", bollard),
    ("forest_stack", "Bound spruce logs", "farm", logs),
    ("pasture_gate", "Five-rail farm gate", "farm", lambda m: pasture(m, True)),
    ("pasture_rails", "Oak pasture fence", "farm", pasture),
    ("forest_table", "Picnic table", "furniture", picnic),
    ("village_stop", "Timber bus shelter", "furniture", shelter),
    ("brick_mailbox", "Brick postbox", "furniture", postbox),
    ("kilometre_12", "Kilometre stone", "roadworks", marker),
    ("power_cabinet", "Distribution cabinet", "furniture", cabinet),
    ("line_pole", "Power pole", "furniture", pole),
    ("line_transformer", "Pole transformer", "furniture", lambda m: pole(m, True)),
    ("works_barrier", "Warning barricade", "roadworks", barrier),
    ("crowd_rail", "Spectator rail", "rally", crowd),
    ("tyre_bundle", "Strapped tyres", "rally", tyres),
]


def write(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def build(root):
    models = []
    counts = {}
    vegetation = [
        (slug, name, "vegetation", (w, h)) for slug, name, w, h in plants.PLANTS
    ]
    sources = root / "strips"
    ribbons = (
        [(slug, name, "vegetation", (w, h)) for slug, name, w, h in strips.STRIPS]
        if sources.is_dir()
        else []
    )
    strip_ids = {row[0] for row in ribbons}
    for slug, name, category, make in (
        facility.MODELS + farm.MODELS + people.PEOPLE + belgium.MODELS + MODELS + vegetation + ribbons + woodland.MODELS + stands.MODELS
    ):
        path = root / "rerbr" / slug / (slug + ".glb")
        path.parent.mkdir(parents=True, exist_ok=True)
        strip = sources / (slug + ".png")
        if category == "facility":
            size, n = facility.export(path, make)
        elif slug in strip_ids:
            size, n = strips.export(path, strip, *make)
        elif slug.startswith(("hedge_", "spruce_")):
            size, n = stands.export(path, *make)
        elif slug.startswith("tree_"):
            size, n = woodland.export(path, *make)
        elif category == "people":
            size, n = people.export(path, *make)
        elif category == "vegetation":
            size, n = plants.export(path, slug, *make)
        else:
            m = Model()
            make(m)
            size, n = m.save(path, smooth=category == "livestock", weathered=category != "livestock")
        key = "rerbr/" + slug
        counts[key] = n
        record = dict(
            id=key,
            name=name,
            category=category,
            path=path.relative_to(root).as_posix(),
            unit=1.0,
            size=size,
            collides=category not in ("vegetation", "people", "livestock", "facility")
            and slug
            not in (
                "crowd_rail",
                "works_barrier",
                "verge_post",
                "be_chevron_left",
                "be_chevron_right",
                "be_bends",
                "be_exclusion",
                "be_closure",
                "be_wire",
                "be_stile",
            ),
            licence="GPL-3.0-or-later",
            credit="ReRBR stage props",
        )
        if category == "people":
            record.update(
                licence="MIT",
                credit="Microsoft Rocketbox · Copyright (c) 2020 Microsoft · posed by ReRBR",
                url="https://github.com/microsoft/Microsoft-Rocketbox",
            )
        if slug in strip_ids:
            record.update(
                credit="ReRBR composites with Poly Haven CC0 vegetation by Rico Cilliers and Rob Tuytel"
            )
        write(path.with_name("SOURCE.json"), record)
        models.append(record)
    write(root / "props-index.json", dict(version=1, models=models))
    write(root / "triangles.json", counts)


if __name__ == "__main__":
    build(Path(sys.argv[1]))
