#!/usr/bin/env python3
"""Ardennes species trees and hedge sections for track-maker, as glTF models (our own generator, numpy + Pillow).

    species-trees.py --sources DIR --out DIR [--only oak,beech] [--hedges] [--leaves DIR]

`--sources` holds the CC0 bark colour maps (Poly Haven, `SOURCES.json` lists asset, url, licence and authors; the
script copies that into each model's SOURCE.json). Nothing here is read from game files. Output per model, the layout
the track-maker loader reads (like the Poly Haven trees):

    OUT/<model>/<model>_1k.gltf  <model>.bin  SOURCE.json  textures/<model>_{bark,twig,leaves}_diff_1k.jpg
                                                          textures/<model>_leaves_alpha_1k.png

One node `<model>_LOD0`, Y up, metres, trunk axis at the origin, base at y = 0. Materials: `_bark` (trunk, limbs and
branches, tubes), `_twig` (the fine twigs, tubes, flat dark), `_leaves` (cut-out cards: leaf sprays and bare twig
sprays in one atlas, 4 x 4 tiles: rows 0-1 leaf sprays lit and shaded, rows 2-3 twig sprays lit and shaded).

Method: a parametric branch generator (a trunk or several stems, limbs on a golden-angle spiral, three more levels of
branches with a length ratio, an angle, a tropism and a wobble each), the crown's outline set by an envelope of the
limb length over height (conical, ovoid, dome, columnar). Branches are tapered tubes down to twigs of 2 cm; foliage is
clustered alpha cards (a spray of leaves on a stem, drawn per species with Pillow) at the twig tips, 2 triangles each,
brighter outside and darker inside. A state (full, half, bare) sets which anchors carry leaves, which twig sprays.
Everything comes from `numpy.random.default_rng(crc32(model name))`: the same arguments give the same files.
"""
import argparse
import json
import math
import os
import struct
import zlib

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

UP = np.array([0.0, 1.0, 0.0])
GOLDEN = math.pi * (3.0 - math.sqrt(5.0))


def unit(v):
    n = np.linalg.norm(v)
    return v / n if n > 1e-12 else UP.copy()


def perp(d):
    a = np.array([1.0, 0.0, 0.0]) if abs(d[0]) < 0.9 else np.array([0.0, 0.0, 1.0])
    return unit(np.cross(d, a))


def rotate(v, axis, angle):
    axis = unit(axis)
    c, s = math.cos(angle), math.sin(angle)
    return v * c + np.cross(axis, v) * s + axis * np.dot(axis, v) * (1 - c)


# ---------------------------------------------------------------------------------------------------------------
# Species. Heights and crowns after the Ardennes' stands: a `field` form (solitary and hedgerow trees, broad, low
# bole) and a `forest` form (tall, narrow, clear bole). Leaf colours are November's, in natural terms (the stage
# grades them to its overcast in the loader).
# ---------------------------------------------------------------------------------------------------------------
ENVELOPES = {
    "conical": lambda t: max(0.06, 1.0 - 0.96 * t),
    "ovoid": lambda t: 0.28 + 0.72 * math.sin(math.pi * (0.1 + 0.85 * t)) ** 0.8,
    "dome": lambda t: 0.3 + 0.7 * math.sin(math.pi * (0.06 + 0.8 * t)) ** 0.6,
    "columnar": lambda t: 0.4 + 0.6 * math.sin(math.pi * (0.2 + 0.75 * t)),
    "spire": lambda t: 0.22 + 0.78 * math.sin(math.pi * (0.08 + 0.9 * t)) ** 1.2,
}

# level 1 = limbs, 2 = branches, 3 = twigs, 4 = fine twigs: (children per branch, length ratio, angle deg (lo, hi),
# wobble, tropism (+ up, - down), radius ratio)
def levels(n, ratio, angle, wobble, tropism, rr):
    return {"n": n, "ratio": ratio, "angle": angle, "wobble": wobble, "tropism": tropism, "rr": rr}


SPECIES = {
    "oak": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=17.0, R=8.2, bole=0.2, env="dome", limbs=11, limb_angle=(80, 40), trunk=0.55, r0=0.46,
                          leaders=3, stems=1, wobble0=0.10),
            "forest": dict(H=26.0, R=4.6, bole=0.55, env="columnar", limbs=12, limb_angle=(65, 30), trunk=0.75,
                           r0=0.34, leaders=2, stems=1, wobble0=0.05),
        },
        "lev": {1: levels(0, 0, (0, 0), 0.30, 0.10, 0.0),
                2: levels(5, 0.55, (45, 80), 0.26, 0.08, 0.6),
                3: levels(5, 0.5, (40, 75), 0.30, 0.06, 0.55),
                4: levels(4, 0.45, (40, 70), 0.30, 0.0, 0.5)},
        "bark": ("jolcham_oak_bark_01", (0.62, 0.58, 0.55), 0.8),
        "twig": (58, 50, 44),
        "leaf": "oak",
        "palette": [(104, 96, 48), (118, 106, 52), (92, 86, 46), (116, 100, 46)],
        "spray": (0.95, 0.95),
        "full": 0.6,
    },
    "beech": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=21.0, R=9.0, bole=0.14, env="dome", limbs=14, limb_angle=(75, 30), trunk=0.6, r0=0.42,
                          leaders=3, stems=1, wobble0=0.05),
            "forest": dict(H=31.0, R=4.8, bole=0.6, env="columnar", limbs=14, limb_angle=(60, 25), trunk=0.85,
                           r0=0.33, leaders=2, stems=1, wobble0=0.03),
        },
        "lev": {2: levels(5, 0.55, (50, 80), 0.18, 0.04, 0.6),
                3: levels(5, 0.5, (40, 75), 0.22, 0.04, 0.55),
                4: levels(4, 0.45, (40, 70), 0.24, 0.0, 0.5)},
        "bark": ("bark_platanus", (0.78, 0.76, 0.74), 0.9),
        "twig": (66, 58, 50),
        "leaf": "beech",
        "palette": [(128, 112, 52), (142, 122, 56), (114, 102, 48), (136, 116, 52)],
        "spray": (0.85, 0.85),
        "full": 0.65,
    },
    "ash": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=20.0, R=7.0, bole=0.28, env="ovoid", limbs=10, limb_angle=(70, 25), trunk=0.6, r0=0.38,
                          leaders=3, stems=1, wobble0=0.07),
            "forest": dict(H=28.0, R=4.2, bole=0.55, env="columnar", limbs=10, limb_angle=(55, 22), trunk=0.8,
                           r0=0.3, leaders=2, stems=1, wobble0=0.04),
        },
        "lev": {2: levels(4, 0.55, (40, 70), 0.14, 0.12, 0.6),
                3: levels(4, 0.5, (40, 65), 0.16, 0.10, 0.55),
                4: levels(3, 0.45, (40, 65), 0.2, 0.05, 0.5)},
        "bark": ("bark_brown_02", (0.7, 0.68, 0.64), 0.85),
        "twig": (74, 70, 62),
        "leaf": "ash",
        "palette": [(126, 136, 66), (140, 142, 70), (112, 124, 60)],
        "spray": (0.95, 0.95),
        "full": 0.5,
    },
    "birch": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=15.0, R=3.8, bole=0.2, env="ovoid", limbs=9, limb_angle=(55, 20), trunk=0.9, r0=0.17,
                          leaders=1, stems=1, wobble0=0.06),
            "forest": dict(H=22.0, R=2.4, bole=0.5, env="spire", limbs=9, limb_angle=(45, 18), trunk=0.95, r0=0.15,
                           leaders=1, stems=1, wobble0=0.03),
        },
        "lev": {2: levels(5, 0.5, (45, 75), 0.2, -0.04, 0.55),
                3: levels(5, 0.5, (40, 70), 0.2, -0.16, 0.5),
                4: levels(4, 0.5, (40, 70), 0.22, -0.28, 0.5)},
        "bark": ("bark_platanus", (1.25, 1.22, 1.18), 0.95),
        "birch_bark": True,
        "twig": (70, 60, 54),
        "leaf": "birch",
        "palette": [(168, 156, 62), (156, 148, 60), (176, 164, 70)],
        "spray": (0.6, 0.65),
        "full": 0.82,
    },
    "hawthorn": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=6.0, R=3.1, bole=0.12, env="dome", limbs=8, limb_angle=(80, 40), trunk=0.5, r0=0.17,
                          leaders=3, stems=1, wobble0=0.14),
            "forest": dict(H=8.0, R=2.1, bole=0.25, env="ovoid", limbs=7, limb_angle=(65, 30), trunk=0.6, r0=0.13,
                           leaders=2, stems=1, wobble0=0.1),
        },
        "lev": {2: levels(5, 0.55, (50, 85), 0.34, 0.04, 0.6),
                3: levels(5, 0.5, (45, 80), 0.36, 0.02, 0.55),
                4: levels(4, 0.5, (45, 75), 0.34, 0.0, 0.5)},
        "bark": ("bark_brown_01", (0.62, 0.58, 0.55), 0.8),
        "twig": (54, 48, 42),
        "leaf": "hawthorn",
        "palette": [(106, 100, 48), (122, 112, 52), (96, 90, 46)],
        "spray": (0.5, 0.5),
        "full": 0.5,
    },
    "hazel": {
        "kind": "broadleaf",
        "forms": {
            "field": dict(H=5.5, R=2.7, bole=0.0, env="ovoid", limbs=5, limb_angle=(45, 20), trunk=1.0, r0=0.06,
                          leaders=0, stems=7, wobble0=0.1),
            "forest": dict(H=8.0, R=2.2, bole=0.0, env="ovoid", limbs=5, limb_angle=(40, 18), trunk=1.0, r0=0.06,
                           leaders=0, stems=6, wobble0=0.08),
        },
        "lev": {2: levels(4, 0.5, (30, 60), 0.2, 0.1, 0.6),
                3: levels(5, 0.5, (40, 70), 0.24, 0.06, 0.55),
                4: levels(4, 0.5, (40, 70), 0.24, 0.0, 0.5)},
        "bark": ("bark_willow_02", (0.78, 0.7, 0.62), 0.8),
        "twig": (76, 64, 52),
        "leaf": "hazel",
        "palette": [(136, 130, 58), (126, 122, 54), (148, 140, 64)],
        "spray": (0.7, 0.7),
        "full": 0.6,
    },
    "spruce": {
        "kind": "conifer",
        "forms": {
            "field": dict(H=20.0, R=4.2, bole=0.04, env="conical", limbs=40, limb_angle=(95, 55), trunk=1.0, r0=0.24,
                          leaders=0, stems=1, wobble0=0.02),
            "forest": dict(H=29.0, R=3.5, bole=0.28, env="conical", limbs=44, limb_angle=(92, 58), trunk=1.0, r0=0.22,
                           leaders=0, stems=1, wobble0=0.02),
        },
        "lev": {2: levels(6, 0.5, (55, 85), 0.1, -0.1, 0.5),
                3: levels(4, 0.45, (50, 80), 0.14, -0.14, 0.5),
                4: levels(0, 0.4, (50, 80), 0.14, -0.2, 0.5)},
        "bark": ("pine_bark", (0.5, 0.46, 0.44), 0.75),
        "twig": (46, 40, 34),
        "leaf": "spruce",
        "palette": [(48, 78, 46), (40, 68, 42), (60, 88, 50), (52, 74, 44)],
        "spray": (1.0, 1.2),
        "full": 1.0,
    },
}

# ---------------------------------------------------------------------------------------------------------------
# Mesh and glTF
# ---------------------------------------------------------------------------------------------------------------


class Mesh:
    def __init__(self):
        self.p, self.n, self.uv, self.i = [], [], [], []
        self.count = 0

    def add(self, p, n, uv, tris):
        self.p.append(np.asarray(p, np.float32))
        self.n.append(np.asarray(n, np.float32))
        self.uv.append(np.asarray(uv, np.float32))
        self.i.append(np.asarray(tris, np.uint32) + self.count)
        self.count += len(p)

    def arrays(self):
        if not self.p:
            return None
        return (np.concatenate(self.p), np.concatenate(self.n), np.concatenate(self.uv),
                np.concatenate(self.i).reshape(-1))

    def triangles(self):
        return sum(len(i) for i in self.i) // 3 if self.i else 0


def tube(mesh, pts, radii, tile=1.0, circ_tiles=None):
    """A tapered tube along `pts` with ring radii `radii`; sides by size. UV: u around, v along (tile metres)."""
    pts = np.asarray(pts)
    radii = np.maximum(np.asarray(radii), 0.0015)
    r = float(radii.max())
    sides = 8 if r > 0.12 else 6 if r > 0.05 else 4 if r > 0.015 else 3
    k = len(pts)
    if k < 2:
        return
    tang = np.zeros_like(pts)
    tang[1:-1] = pts[2:] - pts[:-2]
    tang[0] = pts[1] - pts[0]
    tang[-1] = pts[-1] - pts[-2]
    tang /= np.maximum(np.linalg.norm(tang, axis=1, keepdims=True), 1e-9)
    nrm = np.zeros_like(pts)
    nrm[0] = perp(tang[0])
    for a in range(1, k):
        v = nrm[a - 1] - tang[a] * np.dot(nrm[a - 1], tang[a])
        nrm[a] = unit(v) if np.linalg.norm(v) > 1e-9 else perp(tang[a])
    bin_ = np.cross(tang, nrm)
    theta = np.linspace(0, 2 * math.pi, sides + 1)
    ring = (np.cos(theta)[None, :, None] * nrm[:, None, :] + np.sin(theta)[None, :, None] * bin_[:, None, :])
    pos = pts[:, None, :] + ring * radii[:, None, None]
    seg = np.linalg.norm(np.diff(pts, axis=0), axis=1)
    along = np.concatenate([[0.0], np.cumsum(seg)])
    repeats = circ_tiles if circ_tiles else max(1, round(2 * math.pi * r / tile))
    u = np.broadcast_to(theta[None, :] / (2 * math.pi) * repeats, (k, sides + 1))
    v = np.broadcast_to((along / tile)[:, None], (k, sides + 1))
    tris = []
    for a in range(k - 1):
        for s in range(sides):
            q = a * (sides + 1) + s
            tris += [q, q + 1, q + sides + 1, q + 1, q + sides + 2, q + sides + 1]
    mesh.add(pos.reshape(-1, 3), ring.reshape(-1, 3), np.stack([u, v], -1).reshape(-1, 2), tris)


# ---------------------------------------------------------------------------------------------------------------
# Growth
# ---------------------------------------------------------------------------------------------------------------


class Branch:
    def __init__(self, pts, radii, level, direction):
        self.pts, self.radii, self.level, self.dir = pts, radii, level, direction


def path(rng, p0, d0, length, nseg, wobble, tropism, droop_from=0.0):
    pts, d = [np.array(p0, float)], unit(np.array(d0, float))
    step = length / nseg
    for a in range(nseg):
        bend = rng.normal(0, wobble, 3)
        d = unit(d + bend + UP * tropism * (1.0 + 0.0 * a))
        pts.append(pts[-1] + d * step)
    return np.array(pts)


def grow(rng, sp, form):
    f = SPECIES[sp]["forms"][form]
    lev = SPECIES[sp]["lev"]
    H, R = f["H"] * rng.uniform(0.94, 1.06), f["R"] * rng.uniform(0.9, 1.1)
    env = ENVELOPES[f["env"]]
    branches = []

    def child(parent, level, t_lo, t_hi, count, jitter, base_az):
        spec = lev[level]
        out = []
        for a in range(count):
            s = t_lo + (t_hi - t_lo) * ((a + rng.uniform(0, 0.8)) / max(count, 1))
            k = min(int(s * (len(parent.pts) - 1)), len(parent.pts) - 2)
            frac = s * (len(parent.pts) - 1) - k
            p = parent.pts[k] * (1 - frac) + parent.pts[k + 1] * frac
            tangent = unit(parent.pts[k + 1] - parent.pts[k])
            az = base_az + a * GOLDEN + rng.normal(0, jitter)
            ang = math.radians(rng.uniform(*spec["angle"]))
            side = perp(tangent)
            d = rotate(tangent, side, ang)
            d = rotate(d, tangent, az)
            plen = float(np.linalg.norm(np.diff(parent.pts, axis=0), axis=1).sum())
            length = plen * spec["ratio"] * (1.0 - 0.55 * s) * rng.uniform(0.8, 1.15)
            rp = float(np.interp(s * (len(parent.pts) - 1), np.arange(len(parent.pts)), parent.radii))
            r0 = max(rp * spec["rr"] * rng.uniform(0.85, 1.0), 0.004)
            nseg = {2: 6, 3: 4, 4: 3}[level]
            pts = path(rng, p, d, length, nseg, spec["wobble"], spec["tropism"] / nseg * 2)
            radii = r0 * np.linspace(1.0, 0.2, len(pts)) ** 1.1
            out.append(Branch(pts, radii, level, d))
        return out

    # Stems: one trunk, or several (hazel).
    stems = []
    for s in range(f["stems"]):
        if f["stems"] == 1:
            az, lean = 0.0, 0.0
        else:
            az, lean = s * GOLDEN + rng.normal(0, 0.2), math.radians(rng.uniform(8, 26))
        d = rotate(UP, np.array([math.cos(az), 0, math.sin(az)]) if lean else perp(UP), lean)
        sh = H * rng.uniform(0.8, 1.0) if f["stems"] > 1 else H * f["trunk"]
        base = np.array([rng.normal(0, 0.05) if f["stems"] > 1 else 0.0, 0.0, rng.normal(0, 0.05) if f["stems"] > 1 else 0.0])
        nseg = 14 if f["stems"] == 1 else 8
        pts = path(rng, base, d, sh, nseg, f["wobble0"], 0.02)
        r0 = f["r0"] * rng.uniform(0.9, 1.1)
        radii = r0 * (1.0 - 0.78 * np.linspace(0, 1, len(pts)) ** 0.9)
        if f["trunk"] >= 1.0:
            radii[-1] = 0.006
        # A flared foot.
        radii[0] *= 1.35
        b = Branch(pts, radii, 0, d)
        stems.append(b)
        branches.append(b)
    # Limbs (level 1) along the stem above the bole, spiral, length from the envelope.
    for stem in stems:
        top = H if f["stems"] > 1 else float(stem.pts[-1][1])
        bole_h = f["bole"] * H
        n = f["limbs"] if f["stems"] == 1 else f["limbs"]
        for a in range(n):
            t = (a + rng.uniform(0, 0.8)) / n
            y = bole_h + (stem.pts[-1][1] - bole_h) * t
            # A point on the stem at height y.
            k = int(np.searchsorted(stem.pts[:, 1], y)) - 1
            k = max(0, min(k, len(stem.pts) - 2))
            seg = stem.pts[k + 1] - stem.pts[k]
            fr = (y - stem.pts[k][1]) / seg[1] if abs(seg[1]) > 1e-6 else 0.0
            p = stem.pts[k] + seg * fr
            hrel = (y - bole_h) / max(H - bole_h, 1e-6)
            e = env(min(max(hrel, 0), 1))
            ang0, ang1 = f["limb_angle"]
            ang = math.radians(ang0 + (ang1 - ang0) * min(max(hrel, 0), 1) + rng.normal(0, 6))
            az = a * GOLDEN + rng.normal(0, 0.25) + (stems.index(stem) * 1.7)
            d = unit(np.array([math.sin(ang) * math.cos(az), math.cos(ang), math.sin(ang) * math.sin(az)]))
            length = R * e * 1.18 * rng.uniform(0.85, 1.12) / max(math.sin(ang), 0.4)
            length = min(length, R * 1.5)
            rp = float(np.interp(k + fr, np.arange(len(stem.pts)), stem.radii))
            r0 = max(rp * 0.42 * (0.6 + 0.4 * e), 0.012)
            nseg = 8
            pts = path(rng, p, d, length, nseg, lev[2]["wobble"] * 0.8, lev[2]["tropism"] / nseg * 2 + 0.03)
            radii = r0 * np.linspace(1.0, 0.18, len(pts)) ** 1.05
            limb = Branch(pts, radii, 1, d)
            branches.append(limb)
    limbs = [b for b in branches if b.level == 1]
    # Leaders on top of a decurrent trunk.
    for stem in [b for b in branches if b.level == 0 and f["trunk"] < 1.0]:
        for a in range(f["leaders"]):
            az = a * 2.1 + rng.uniform(0, 1)
            ang = math.radians(rng.uniform(12, 30))
            d = unit(np.array([math.sin(ang) * math.cos(az), math.cos(ang), math.sin(ang) * math.sin(az)]))
            length = (H - stem.pts[-1][1]) * rng.uniform(1.0, 1.25)
            pts = path(rng, stem.pts[-1] - (stem.pts[-1] - stem.pts[-2]) * 0.3, d, length, 8, lev[2]["wobble"] * 0.7, 0.05)
            r0 = float(stem.radii[-1]) * 0.9 + 0.01
            radii = r0 * np.linspace(1.0, 0.15, len(pts))
            limbs.append(Branch(pts, radii, 1, d))
            branches.append(limbs[-1])
    # Branch levels 2..4.
    parents = limbs
    for level in (2, 3, 4):
        spec = lev[level]
        made = []
        for pb in parents:
            n = spec["n"] if level > 2 or sp != "spruce" else spec["n"]
            if level == 2:
                n = max(2, int(spec["n"] * (0.9 + 0.2 * rng.random()) * (float(np.linalg.norm(np.diff(pb.pts, axis=0), axis=1).sum()) / (R * 0.9)) ** 0.7 + 2))
            if n <= 0:
                continue
            kids = child(pb, level, 0.12 if level == 2 else 0.18, 0.98, n, 0.25, rng.uniform(0, 6.28))
            made += kids
        branches += made
        parents = made
    return branches, H, R, f


# ---------------------------------------------------------------------------------------------------------------
# Textures
# ---------------------------------------------------------------------------------------------------------------

TILE = 256
COLUMN_LIGHT = (1.0, 0.82, 1.14, 0.94)
SPRAY_SCALE = 0.9  # broadleaf clusters: smaller sprays leave gaps (a mass of 1 m cards read as one flat shape at 40 m)
SS = 3


def leaf_outline(kind, n=28):
    """Outline of one leaf, unit length along y from the stem (0) to the tip (1): a list of (x, y)."""
    t = np.linspace(0, 1, n)
    if kind == "oak":
        w = 0.36 * np.sin(np.pi * t ** 0.75) ** 0.8 * (0.66 + 0.34 * np.cos(2 * np.pi * 3.5 * t + 0.3))
    elif kind == "beech":
        w = 0.34 * np.sin(np.pi * t ** 0.85) ** 0.9 * (1 + 0.06 * np.cos(2 * np.pi * 8 * t))
    elif kind == "birch":
        w = 0.5 * (t ** 0.65) * (1 - t) ** 0.8 * 1.5 * (1 + 0.1 * np.cos(2 * np.pi * 9 * t))
    elif kind == "ash":
        w = 0.17 * np.sin(np.pi * t ** 0.9) ** 0.85
    elif kind == "hawthorn":
        w = 0.4 * np.sin(np.pi * t ** 0.8) ** 0.8 * (0.62 + 0.38 * np.cos(2 * np.pi * 2.5 * t + 0.4))
    elif kind == "blackthorn":
        w = 0.3 * np.sin(np.pi * t ** 0.8) ** 0.9 * (1 + 0.07 * np.cos(2 * np.pi * 9 * t))
    elif kind == "hazel":
        w = 0.5 * np.sin(np.pi * t ** 0.65) ** 0.85 * (1 + 0.08 * np.cos(2 * np.pi * 7 * t))
    elif kind == "privet":  # a small, glossy, pointed oval: privet, box, laurel of a village's clipped hedge
        w = 0.27 * np.sin(np.pi * t ** 0.85) ** 0.8
    else:
        w = 0.3 * np.sin(np.pi * t)
    return [(float(a), float(b)) for a, b in zip(-w, t)] + [(float(a), float(b)) for a, b in zip(w[::-1], t[::-1])]


def shade(c, k):
    return tuple(int(max(0, min(255, v * k))) for v in c)


def draw_leaf(d, kind, base, x, y, length, ang, rng, size):
    out = leaf_outline(kind)
    ca, sa = math.cos(ang), math.sin(ang)
    col = tuple(int(max(0, min(255, v * rng.uniform(0.86, 1.12) + rng.normal(0, 4)))) for v in base)
    pts = []
    for px, py in out:
        lx, ly = px * length, py * length
        pts.append((x + lx * ca + ly * sa, y - (-lx * sa + ly * ca) * 1.0))
    d.polygon(pts, fill=col)
    # Midrib and a darker rim.
    tip = (x + length * sa, y - length * ca)
    d.line([(x, y), tip], fill=shade(col, 1.18), width=max(1, int(length / 28)))
    d.line(pts + [pts[0]], fill=shade(col, 0.72), width=max(1, int(length / 60)))


# ---------------------------------------------------------------------------------------------------------------
# Photo leaves (`--leaves DIR`): ambientCG LeafSet scans (CC0, local only), cut into single leaves by the connected
# components of their opacity, toned to November and laid along the same sprays instead of the drawn outlines.
# ---------------------------------------------------------------------------------------------------------------

# species -> state -> the LeafSet of each of the atlas' four columns (a cluster in the crown reads as its own tone).
LEAF_SETS = {
    "beech": {"full": ("001", "008", "001", "011"), "half": ("008", "011", "008", "001"), "bare": ("011",) * 4},
    "oak": {"full": ("016", "016", "012", "016"), "half": ("012", "016", "012", "012"), "bare": ("012",) * 4},
    "hazel": {"full": ("009", "024", "009", "024"), "half": ("024", "009", "024", "009"), "bare": ("024",) * 4},
    "hawthorn": {"full": ("014", "024", "014", "024"), "half": ("024", "014", "024", "014"), "bare": ("024",) * 4},
    "birch": {"full": ("014", "024", "014", "024"), "half": ("024", "014", "024", "014"), "bare": ("024",) * 4},
    "ash": {"full": ("005",) * 4, "half": ("005",) * 4, "bare": ("005",) * 4},
    "spruce": {"full": ("019",) * 4, "half": ("019",) * 4, "bare": ("019",) * 4},
}
PHOTO_LUMA = {"broadleaf": 100.0, "conifer": 60.0}  # mean luma of a toned leaf: the loader's grade is set for these
PHOTO = {"dir": None, "cache": {}}


def leaves_of(set_id, target):
    """The single leaves of ambientCG `LeafSet<set_id>` as RGBA images, stem at the bottom centre, tip up, toned to
    November (saturation 60 %, pulled to green, mean luma `target`)."""
    key = (set_id, target)
    if key in PHOTO["cache"]:
        return PHOTO["cache"][key]
    from scipy import ndimage
    name = f"LeafSet{set_id}"
    folder = os.path.join(PHOTO["dir"], name)
    rgb = np.asarray(Image.open(os.path.join(folder, f"{name}_2K-PNG_Color.png")).convert("RGB")).astype(np.float32)
    alpha = np.asarray(Image.open(os.path.join(folder, f"{name}_2K-PNG_Opacity.png")).convert("L"))
    labels, n = ndimage.label(alpha > 127)
    areas = ndimage.sum(np.ones_like(alpha), labels, range(1, n + 1))
    keep = [i + 1 for i, a in enumerate(areas) if a >= max(1500, 0.25 * np.median(areas))]
    grey = rgb.mean(axis=2, keepdims=True)
    rgb = (grey + (rgb - grey) * 0.6) * np.array([0.93, 1.0, 1.06], np.float32)
    out = []
    boxes = ndimage.find_objects(labels)
    for i in keep:
        box = boxes[i - 1]
        # Only this component's own opacity (a neighbour's edge in the box is cut away).
        mask = (labels[box] == i)
        a = np.where(mask, alpha[box], 0).astype(np.uint8)
        leaf = np.dstack([rgb[box], a.astype(np.float32)])
        luma = leaf[..., :3].mean(axis=2)[a > 127].mean()
        leaf[..., :3] *= target / max(luma, 1.0)
        im = Image.fromarray(np.clip(leaf, 0, 255).astype(np.uint8), "RGBA")
        # Principal axis vertical, then the end that is lighter in mass (the pointed tip) up.
        ys, xs = np.nonzero(a > 127)
        c = np.cov(np.stack([xs - xs.mean(), ys - ys.mean()]))
        w, v = np.linalg.eigh(c)
        ax = v[:, 1]
        tilt = math.degrees(math.atan2(ax[0], ax[1]))
        im = im.rotate(-tilt, resample=Image.BICUBIC, expand=True)
        bb = im.getchannel("A").point(lambda x: 255 if x > 127 else 0).getbbox()
        if bb is None:
            continue
        im = im.crop(bb)
        al = np.asarray(im.getchannel("A")).astype(np.float32)
        h = al.shape[0]
        top, bottom = al[: max(2, h // 5)].sum(), al[-max(2, h // 5):].sum()
        if top > bottom:  # the heavy end is the stem end here (a petiole is thin): flip so the light end is up
            im = im.rotate(180)
        out.append(im)
    PHOTO["cache"][key] = out
    return out


def paste_leaf(img, leaf, x, y, length, ang, flip=False, wide=1.0):
    """`leaf` (stem at the bottom centre, tip up) scaled to `length`, turned clockwise by `ang` about its stem at (x, y)."""
    if flip:
        leaf = leaf.transpose(Image.FLIP_LEFT_RIGHT)
    k = length / leaf.size[1]
    leaf = leaf.resize((max(2, int(leaf.size[0] * k * wide)), max(2, int(length))), Image.LANCZOS)
    r = int(length) + 2
    canvas = Image.new("RGBA", (2 * r, 2 * r), (0, 0, 0, 0))
    canvas.paste(leaf, (r - leaf.size[0] // 2, r - leaf.size[1]))
    canvas = canvas.rotate(-math.degrees(ang), resample=Image.BICUBIC, center=(r, r))
    box = (int(x) - r, int(y) - r)
    S = img.size[0]
    x0, y0, x1, y1 = max(box[0], 0), max(box[1], 0), min(box[0] + 2 * r, S), min(box[1] + 2 * r, S)
    if x1 <= x0 or y1 <= y0:
        return
    region = img.crop((x0, y0, x1, y1))
    part = canvas.crop((x0 - box[0], y0 - box[1], x1 - box[0], y1 - box[1]))
    img.paste(Image.alpha_composite(region, part), (x0, y0))


def photo_spray(kind, leaves, rng, S):
    """One spray tile drawn with photo leaves: the same stem and layout as the drawn sprays."""
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    cx = S / 2
    def lit(leaf):  # a leaf's own brightness
        k = rng.uniform(0.86, 1.12)
        a = np.asarray(leaf).astype(np.float32)
        a[..., :3] *= k
        return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), "RGBA")
    if kind in ("spruce", "ash"):
        # Fronds (a spruce's) or compound leaves (an ash's): three copies fanned from the base.
        for a, f in ((-0.5, 0.8), (0.5, 0.8), (0.0, 1.0)):
            leaf = lit(leaves[rng.integers(len(leaves))])
            ang = a * rng.uniform(0.6, 1.0) + rng.normal(0, 0.08)
            paste_leaf(img, leaf, cx + rng.normal(0, S * 0.02), S * 0.98, S * 0.92 * f, ang, flip=bool(rng.integers(2)))
        return img
    stem_c = {"oak": (74, 56, 40), "beech": (80, 62, 46), "birch": (86, 62, 60), "hawthorn": (70, 56, 44), "hazel": (88, 68, 50)}[kind]
    L = {"oak": 0.44, "beech": 0.4, "birch": 0.34, "hawthorn": 0.3, "hazel": 0.4}[kind] * S
    n = {"oak": 9, "beech": 11, "birch": 14, "hawthorn": 12, "hazel": 8}[kind]
    x, y = cx, S * 0.99
    pts = [(x, y)]
    for k in range(6):
        x += rng.normal(0, S * 0.02)
        y -= S * 0.1
        pts.append((x, y))
    d.line(pts, fill=stem_c, width=max(3, int(S * 0.009)))
    for k in range(n + 1):
        f = (k + 0.5) / n
        i = min(int(f * 6), 5)
        px = pts[i][0] + (pts[i + 1][0] - pts[i][0]) * (f * 6 - i)
        py = pts[i][1] + (pts[i + 1][1] - pts[i][1]) * (f * 6 - i)
        side = -1 if k % 2 else 1
        leaf = lit(leaves[rng.integers(len(leaves))])
        if k == n:  # the terminal leaf
            px, py, ang, size = pts[-1][0], pts[-1][1], rng.normal(0, 0.2), 0.8
        else:
            ang, size = side * math.radians(rng.uniform(32, 72)), rng.uniform(0.7, 1.05) * (1.05 - 0.4 * f)
        paste_leaf(img, leaf, px, py, L * size, ang, flip=bool(rng.integers(2)))
    return img


def spray(kind, palette, rng, row_dark, photo=None):
    """One spray tile (TILE*SS square RGBA): a stem rising from the bottom centre with leaves on it."""
    S = TILE * SS
    if photo:
        img = photo_spray(kind, photo, rng, S)
        if row_dark:
            px = np.asarray(img).astype(np.float32)
            px[..., :3] *= 0.6
            img = Image.fromarray(px.astype(np.uint8), "RGBA")
        return img
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    base = palette[rng.integers(len(palette))]
    cx = S / 2
    if kind == "spruce":
        stem = (60, 46, 36)
        # A drooping frond: a central stem with side branchlets each carrying needles.
        top = S * 0.06
        d.line([(cx, S * 0.98), (cx + rng.normal(0, S * 0.02), top)], fill=stem, width=int(S * 0.012))
        for k in range(13):
            y = S * (0.92 - 0.8 * k / 13)
            reach = S * 0.46 * (0.4 + 0.6 * math.sin(math.pi * (0.1 + 0.8 * k / 13)))
            for side in (-1, 1):
                x1 = cx + side * reach
                y1 = y + S * 0.06 + rng.normal(0, S * 0.01)
                d.line([(cx, y), (x1, y1)], fill=shade(base, 0.7), width=int(S * 0.02))
                for j in range(13):
                    f = (j + 0.5) / 13
                    px, py = cx + (x1 - cx) * f, y + (y1 - y) * f
                    nl = S * 0.07 * rng.uniform(0.8, 1.1) * (1.1 - 0.5 * f)
                    for sgn in (-1, 1):
                        a = math.radians(50 + rng.normal(0, 10)) * sgn
                        c = shade(base, rng.uniform(0.85, 1.2))
                        d.line([(px, py), (px + nl * math.sin(a) * 0.6 + side * nl * 0.3, py + nl * math.cos(a) * 0.9)],
                               fill=c, width=max(3, int(S * 0.009)))
    elif kind == "ash":
        # A compound leaf: a rachis with 4-5 pairs of leaflets and a terminal one.
        rach = (92, 84, 52)
        d.line([(cx, S * 0.98), (cx, S * 0.04)], fill=rach, width=int(S * 0.012))
        for k in range(5):
            y = S * (0.82 - 0.7 * k / 5)
            for side in (-1, 1):
                draw_leaf(d, "ash", base, cx, y, S * 0.3 * (1 - 0.1 * k), side * math.radians(62) + rng.normal(0, 0.15), rng, S)
        draw_leaf(d, "ash", base, cx, S * 0.2, S * 0.2, 0.0, rng, S)
    else:
        stem_c = {"oak": (74, 56, 40), "beech": (80, 62, 46), "birch": (86, 62, 60), "hawthorn": (70, 56, 44), "hazel": (88, 68, 50),
                  "blackthorn": (50, 42, 40), "privet": (58, 62, 40)}[kind]
        L = {"oak": 0.44, "beech": 0.4, "birch": 0.34, "hawthorn": 0.3, "hazel": 0.4, "blackthorn": 0.26, "privet": 0.17}[kind] * S
        n = {"oak": 9, "beech": 11, "birch": 14, "hawthorn": 12, "hazel": 8, "blackthorn": 14, "privet": 26}[kind]
        # The stem wanders up; leaves alternate along it.
        x, y = cx, S * 0.99
        pts = [(x, y)]
        for k in range(6):
            x += rng.normal(0, S * 0.02)
            y -= S * 0.1
            pts.append((x, y))
        d.line(pts, fill=stem_c, width=max(3, int(S * 0.009)))
        for k in range(n):
            f = (k + 0.5) / n
            i = min(int(f * 6), 5)
            px = pts[i][0] + (pts[i + 1][0] - pts[i][0]) * (f * 6 - i)
            py = pts[i][1] + (pts[i + 1][1] - pts[i][1]) * (f * 6 - i)
            side = -1 if k % 2 else 1
            ang = side * math.radians(rng.uniform(32, 72))
            draw_leaf(d, kind, base, px, py, L * rng.uniform(0.7, 1.05) * (1.05 - 0.4 * f), ang, rng, S)
        draw_leaf(d, kind, base, pts[-1][0], pts[-1][1], L * 0.8, rng.normal(0, 0.2), rng, S)
        if kind == "blackthorn":
            for k in range(5):  # sloes
                hx, hy = cx + rng.normal(0, S * 0.14), S * rng.uniform(0.2, 0.7)
                r = S * 0.016
                d.ellipse([hx - r, hy - r, hx + r, hy + r], fill=(38, 40, 58))
        if kind == "hawthorn":
            for k in range(4):  # a few red haws on the spray
                hx, hy = cx + rng.normal(0, S * 0.14), S * rng.uniform(0.2, 0.7)
                r = S * 0.018
                d.ellipse([hx - r, hy - r, hx + r, hy + r], fill=(122, 28, 22))
    if row_dark:
        px = np.asarray(img).astype(np.float32)
        px[..., :3] *= 0.6
        img = Image.fromarray(px.astype(np.uint8), "RGBA")
    return img


def twig_spray(tw, rng, row_dark, kind):
    """A bare twig spray: a stem forking in 3 levels, dark, with buds."""
    S = TILE * SS
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    col = tw if not row_dark else shade(tw, 0.62)

    def fork(x, y, ang, length, depth, width):
        if depth == 0 or length < S * 0.02:
            return
        n = 4
        px, py = x, y
        for k in range(n):
            a = ang + rng.normal(0, 0.12) + (0.12 if kind in ("oak", "hawthorn") else 0.0) * rng.choice([-1, 1])
            nx, ny = px + math.sin(a) * length / n, py - math.cos(a) * length / n
            d.line([(px, py), (nx, ny)], fill=col, width=max(1, int(width)))
            if k >= 1 and depth > 1:
                for side in (-1, 1):
                    if rng.random() < 0.7:
                        fork(nx, ny, a + side * math.radians(rng.uniform(28, 55)), length * 0.52, depth - 1, width * 0.7)
            px, py = nx, ny
        d.ellipse([px - width, py - width, px + width, py + width], fill=shade(col, 1.2))

    fork(S / 2, S * 0.99, 0.0, S * 0.55, 4, S * 0.02)
    if kind == "hazel" and not row_dark:  # catkins
        for k in range(3):
            cx = S * rng.uniform(0.3, 0.7)
            cy = S * rng.uniform(0.15, 0.5)
            d.line([(cx, cy), (cx + S * 0.01, cy + S * 0.06)], fill=(176, 160, 96), width=int(S * 0.012))
    return img


def atlas(species, palette_pick, rng, jitter, state="full", photo=False):
    """The 4 x 4 foliage atlas: rows 0-1 leaf sprays lit and shaded, rows 2-3 twig sprays lit and shaded."""
    sp = SPECIES.get(species) or HEDGE_SPECIES[species]
    # One colour a column (a cluster in the crown reads as its own tone): the palette's entries, lit and shaded to differ.
    # Desaturated to 60 % and pulled to green: November foliage in the video is olive and grey-green, not leaf-chart colours (tan and yellow read as autumn lollipops at 100 m).
    grey = lambda col: sum(col) / 3.0
    mute = lambda col: tuple((grey(col) + (c - grey(col)) * 0.6) * g for c, g in zip(col, (0.93, 1.0, 1.06)))
    pals = [[tuple(int(max(0, min(255, c * jitter[k] * COLUMN_LIGHT[col]))) for k, c in enumerate(mute(
        sp["palette"][(palette_pick + col) % len(sp["palette"])])))] for col in range(4)]
    A = Image.new("RGBA", (TILE * 4, TILE * 4), (0, 0, 0, 0))
    seeds = [int(rng.integers(1 << 30)) for _ in range(4)]
    for row in range(4):
        for col in range(4):
            r = np.random.default_rng(seeds[col])  # a shaded tile is the lit one darkened
            if row < 2:
                leaves = None
                if photo:
                    kind = "conifer" if sp.get("kind") == "conifer" else "broadleaf"
                    leaves = leaves_of(LEAF_SETS[species][state][col], PHOTO_LUMA[kind] * COLUMN_LIGHT[col]) or None
                tile = spray(sp["leaf"], pals[col], r, row == 1, leaves)
            else:
                tile = twig_spray(sp["twig"], r, row == 3, sp["leaf"])
            tile = tile.resize((TILE, TILE), Image.LANCZOS)
            A.paste(tile, (col * TILE, row * TILE))
    return A


def bleed(rgba):
    """Colours under the clear texels: the mean of the covered ones, so a mip does not darken the edge."""
    a = np.asarray(rgba).astype(np.float32)
    cov = a[..., 3] > 8
    mean = a[cov][:, :3].mean(axis=0) if cov.any() else np.array([80, 80, 60.0])
    rgb = a[..., :3].copy()
    # Spread colours outwards a few texels with a blur of the covered colour.
    pm = a[..., :3] * (a[..., 3:4] / 255.0)
    w = (a[..., 3:4] / 255.0)
    blur = lambda x: np.asarray(Image.fromarray(np.clip(x, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(4))).astype(np.float32)
    num = np.stack([blur(np.broadcast_to(pm[..., k:k + 1], w.shape)[..., 0] * 1) for k in range(3)], -1)
    den = blur(w[..., 0] * 255.0)[..., None] / 255.0
    near = num / np.maximum(den, 1e-3)
    out = np.where(cov[..., None], rgb, np.where(den > 0.02, near, mean))
    return np.clip(out, 0, 255).astype(np.uint8)


def bark_texture(sources, name, tint, gain, birch, rng):
    path = os.path.join(sources, name + "_diff_1k.jpg")
    im = Image.open(path).convert("RGB")
    if im.size[1] > im.size[0]:
        im = im.crop((0, 0, im.size[0], im.size[0]))
    a = np.asarray(im.resize((1024, 1024))).astype(np.float32)
    if birch:
        luma = a.mean(axis=2, keepdims=True)
        a = np.clip(luma * 1.15 + 38, 0, 235)
        a = np.repeat(a, 3, axis=2)
        # Dark horizontal lenticel marks and a darker rough foot.
        im2 = Image.fromarray(a.astype(np.uint8))
        dr = ImageDraw.Draw(im2)
        for _ in range(240):
            x, y = int(rng.integers(0, 1024)), int(rng.integers(0, 1024))
            w, h = int(rng.integers(30, 160)), int(rng.integers(3, 9))
            dr.rectangle([x, y, x + w, y + h], fill=(34, 30, 30))
        a = np.asarray(im2.filter(ImageFilter.GaussianBlur(0.8))).astype(np.float32)
    a = a * np.array(tint)[None, None, :] * gain
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8))


# ---------------------------------------------------------------------------------------------------------------
# A tree model
# ---------------------------------------------------------------------------------------------------------------


def cellnoise(p, size, seed):
    c = np.floor(np.asarray(p) / size).astype(int)
    h = np.sin(c[0] * 12.9898 + c[1] * 78.233 + c[2] * 37.719 + seed * 4.1) * 43758.5453
    return h - math.floor(h)


def anchors(branches, rng):
    """Leaf anchors: (point, direction, radial) at the tips and along the last levels' branches."""
    out = []
    for b in branches:
        if b.level < 3:
            continue
        pts = b.pts
        picks = list(range(1, len(pts))) if b.level == 3 else [len(pts) - 1, max(1, len(pts) // 2)]
        for k in picks:
            d = unit(pts[k] - pts[max(k - 1, 0)])
            out.append((pts[k], d))
    return out


def card(mesh, p, axis, roll, w, l, uvbox, centre, rng, up_bias=0.35):
    axis = unit(axis)
    s = perp(axis)
    s = rotate(s, axis, roll)
    c = np.array(centre)
    out = unit(p - c + np.array([0, 0.0, 0]))
    nrm = unit(out + UP * up_bias)
    v = np.array([p - s * w / 2, p + s * w / 2, p + axis * l + s * w / 2, p + axis * l - s * w / 2])
    u0, v0, u1, v1 = uvbox
    uv = [(u0, v1), (u1, v1), (u1, v0), (u0, v0)]
    mesh.add(v, [nrm] * 4, uv, [0, 1, 2, 0, 2, 3])


def build_tree(species, form, state, seed_name, sources, out_dir, source_info):
    rng = np.random.default_rng(zlib.crc32(seed_name.encode()))
    sp = SPECIES[species]
    branches, H, R, f = grow(rng, species, form)
    bark, twig, leaves = Mesh(), Mesh(), Mesh()
    for b in branches:
        thin = b.level >= 3 or float(b.radii[0]) < 0.022
        tube(twig if thin else bark, b.pts, b.radii, tile=1.0 if not thin else 0.5)
    centre = (0.0, H * (0.5 + 0.5 * f["bole"]), 0.0)
    spray_w, spray_l = sp["spray"]
    if sp["kind"] == "broadleaf":
        spray_w, spray_l = spray_w * SPRAY_SCALE, spray_l * SPRAY_SCALE
    sc = H / 20.0 ** 0.5 / 4.5  # crowns of small trees take smaller sprays
    anc = anchors(branches, rng)
    conifer = sp["kind"] == "conifer"
    full = sp["full"]
    if conifer:
        # Spruce: drooping fronds along the level 2 and 3 branches, thicker at the bottom.
        anc = []
        for b in branches:
            if b.level in (2, 3):
                for k in range(1, len(b.pts)):
                    d = unit(b.pts[k] - b.pts[k - 1])
                    anc.append((b.pts[k], d))
    leaf_share = {"full": full, "half": full * 0.45, "bare": 0.0 if species != "beech" else 0.04}[state]
    twig_share = {"full": 0.25, "half": 0.45, "bare": 0.75}[state]
    if conifer:
        leaf_share, twig_share = 1.0, 0.0
    cells = 1.4
    for p, d in anc:
        dist = float(np.linalg.norm(np.array(p) - np.array(centre)))
        radial = min(1.0, dist / max(R, 1.0))
        if p[1] < f["bole"] * H * 0.9:
            continue
        patch = cellnoise(p, cells, hash_seed(seed_name))
        r = rng.random()
        row = 0 if (radial > 0.62 or rng.random() < 0.25) else 1
        col = int(rng.integers(4))
        if conifer and rng.random() > 0.7:
            continue
        if conifer:
            row = 0 if radial > 0.55 or p[1] > H * 0.55 else 1
            axis = unit(d * np.array([1, 0.3, 1]) + np.array([0, -0.85, 0]))
            ww, ll = spray_w * rng.uniform(0.8, 1.1), spray_l * rng.uniform(0.8, 1.1)
            for roll in (rng.uniform(0, 3.14),):
                card(leaves, p, axis, roll, ww, ll, (col / 4, row / 4, (col + 1) / 4, (row + 1) / 4), centre, rng)
            continue
        if state == "half":
            has_leaf = patch < 0.5 and rng.random() < 0.85
        else:
            has_leaf = r < leaf_share * 0.7
        if has_leaf:
            ww = spray_w * rng.uniform(0.8, 1.15)
            ll = spray_l * rng.uniform(0.8, 1.15)
            card(leaves, p, d + rng.normal(0, 0.25, 3) * np.array([1, 0.5, 1]), rng.uniform(0, 6.28), ww, ll,
                 (col / 4, row / 4, (col + 1) / 4, (row + 1) / 4), centre, rng)
        elif rng.random() < twig_share:
            row = 2 if (radial > 0.62 or rng.random() < 0.3) else 3
            ww = spray_w * rng.uniform(0.7, 1.0)
            ll = spray_l * rng.uniform(0.7, 1.0)
            card(leaves, p, d + rng.normal(0, 0.2, 3), rng.uniform(0, 6.28), ww, ll,
                 (col / 4, row / 4, (col + 1) / 4, (row + 1) / 4), centre, rng)
    # Textures.
    tex = os.path.join(out_dir, "textures")
    os.makedirs(tex, exist_ok=True)
    name = seed_name
    bname, btint, bgain = sp["bark"]
    bark_texture(sources, bname, btint, bgain, sp.get("birch_bark", False), rng).save(
        os.path.join(tex, f"{name}_bark_diff_1k.jpg"), quality=90)
    t = Image.new("RGB", (32, 32))
    tw = np.asarray(sp["twig"], np.float32)
    t.putdata([tuple(int(max(0, min(255, c + rng.normal(0, 4)))) for c in tw) for _ in range(32 * 32)])
    t.save(os.path.join(tex, f"{name}_twig_diff_1k.jpg"), quality=92)
    jitter = [rng.uniform(0.94, 1.06) for _ in range(3)]
    at = atlas(species, int(rng.integers(len(sp["palette"]))), rng, jitter, state, PHOTO["dir"] is not None)
    rgb = bleed(at)
    Image.fromarray(rgb).save(os.path.join(tex, f"{name}_leaves_diff_1k.jpg"), quality=92)
    Image.fromarray(np.asarray(at)[..., 3]).save(os.path.join(tex, f"{name}_leaves_alpha_1k.png"))
    write_gltf(out_dir, name, [(f"{name}_bark", bark), (f"{name}_twig", twig), (f"{name}_leaves", leaves)],
               [f"{name}_bark", f"{name}_twig", f"{name}_leaves"])
    info = dict(model=name, species=species, form=form, state=state, height_m=round(H, 1), crown_radius_m=round(R, 1),
                triangles=bark.triangles() + twig.triangles() + leaves.triangles(), cards=leaves.triangles() // 2,
                generator="scripts/track-maker/species-trees.py", sources=source_info)
    json.dump(info, open(os.path.join(out_dir, "SOURCE.json"), "w"), indent=1)
    return info


def hash_seed(name):
    return zlib.crc32(name.encode()) % 1000


def write_gltf(out_dir, model, parts, material_names, node=None):
    node = node or f"{model}_LOD0"
    buf = bytearray()
    views, accessors, prims, mats, textures, images = [], [], [], [], [], []

    def push(arr, target, typ, comp, minmax=False):
        while len(buf) % 4:
            buf.append(0)
        off = len(buf)
        buf.extend(arr.tobytes())
        views.append({"buffer": 0, "byteOffset": off, "byteLength": arr.nbytes, "target": target})
        a = {"bufferView": len(views) - 1, "componentType": comp, "count": len(arr) if arr.ndim == 1 else arr.shape[0],
             "type": typ}
        if minmax:
            a["min"] = [float(x) for x in arr.min(axis=0)]
            a["max"] = [float(x) for x in arr.max(axis=0)]
        accessors.append(a)
        return len(accessors) - 1

    for mat_i, (mname, mesh) in enumerate(parts):
        arr = mesh.arrays()
        stem = mname
        kind = mname.rsplit("_", 1)[1]
        images.append({"uri": f"textures/{stem}_diff_1k.jpg", "name": stem})
        textures.append({"source": len(images) - 1})
        m = {"name": mname, "doubleSided": True,
             "pbrMetallicRoughness": {"baseColorTexture": {"index": len(textures) - 1}, "metallicFactor": 0,
                                      "roughnessFactor": 1}}
        if kind == "leaves":
            m["alphaMode"] = "MASK"
            m["alphaCutoff"] = 0.5
        mats.append(m)
        if arr is None:
            continue
        p, n, uv, idx = arr
        attrs = {"POSITION": push(p, 34962, "VEC3", 5126, True), "NORMAL": push(n, 34962, "VEC3", 5126),
                 "TEXCOORD_0": push(uv, 34962, "VEC2", 5126)}
        prims.append({"attributes": attrs, "indices": push(idx, 34963, "SCALAR", 5125), "material": mat_i})
    g = {"asset": {"version": "2.0", "generator": "rerbr species-trees.py"}, "scene": 0,
         "scenes": [{"nodes": [0]}], "nodes": [{"name": node, "mesh": 0}], "meshes": [{"name": node, "primitives": prims}],
         "materials": mats, "textures": textures, "images": images, "accessors": accessors, "bufferViews": views,
         "buffers": [{"byteLength": len(buf), "uri": f"{model}.bin"}]}
    open(os.path.join(out_dir, f"{model}.bin"), "wb").write(bytes(buf))
    json.dump(g, open(os.path.join(out_dir, f"{model}_1k.gltf"), "w"), indent=1)



# ---------------------------------------------------------------------------------------------------------------
# Hedge sections: a row of stems along x (length L), twigs and leaf clusters like a tree's, trimmed to a box with
# rounded top (a farm hedge cut each year) or left to grow (taller, wider, uneven, a few stems standing out).
# ---------------------------------------------------------------------------------------------------------------
HEDGE_SPECIES = {
    "hawthorn": {"leaf": "hawthorn", "palette": SPECIES["hawthorn"]["palette"], "twig": (54, 48, 42),
                 "bark": ("bark_brown_01", (0.62, 0.58, 0.55), 0.8), "spray": (0.3, 0.3), "full": 0.7},
    "blackthorn": {"leaf": "blackthorn", "palette": [(96, 92, 46), (112, 100, 48), (84, 80, 44)], "twig": (36, 32, 32),
                   "bark": ("bark_brown_02", (0.4, 0.38, 0.37), 0.7), "spray": (0.28, 0.28), "full": 0.6},
    "hazel": {"leaf": "hazel", "palette": SPECIES["hazel"]["palette"], "twig": (76, 64, 52),
              "bark": ("bark_willow_02", (0.78, 0.7, 0.62), 0.8), "spray": (0.36, 0.36), "full": 0.7},
    "beech": {"leaf": "beech", "palette": SPECIES["beech"]["palette"], "twig": (66, 58, 50),
              "bark": ("bark_platanus", (0.78, 0.76, 0.74), 0.9), "spray": (0.3, 0.3), "full": 1.0},
    # A village's clipped evergreen hedge (privet, laurel): dense small dark leaves, kept all winter.
    "privet": {"leaf": "privet", "palette": [(70, 98, 46), (62, 90, 44), (78, 104, 50)], "twig": (56, 54, 40),
               "bark": ("bark_brown_01", (0.55, 0.52, 0.48), 0.8), "spray": (0.2, 0.2), "full": 1.0},
}


def build_hedge(sp_name, maint, state, length, height, name, sources, out_dir, source_info):
    rng = np.random.default_rng(zlib.crc32(name.encode()))
    sp = HEDGE_SPECIES[sp_name]
    trimmed = maint == "trimmed"
    depth = (0.9 + 0.25 * height) if trimmed else (1.6 + 0.5 * height)
    n = int(length / (0.15 if sp_name == "privet" else 0.26 if trimmed else 0.34)) + 1
    bark, twig, leaves = Mesh(), Mesh(), Mesh()
    branches = []
    # Height along the section: even when trimmed, uneven when not.
    ph = rng.uniform(0, 6.28)
    def top_at(x):
        return height * (1.0 if trimmed else 1.0 + 0.2 * math.sin(x * 0.9 + ph) + 0.1 * math.sin(x * 2.3 + 2 * ph))
    def clip(pts):
        out = np.array(pts)
        if trimmed:
            out[:, 1] = np.minimum(out[:, 1], [top_at(x) for x in out[:, 0]])
            half = depth / 2
            out[:, 2] = np.clip(out[:, 2], -half, half)
            # a rounded top: points near the top are pulled in
            k = np.clip((out[:, 1] - (height - 0.3)) / 0.3, 0, 1)
            out[:, 2] *= (1 - 0.4 * k)
        return out
    for i in range(n):
        x = -length / 2 + length * (i + rng.uniform(0.1, 0.9)) / n
        z = rng.normal(0, depth * 0.18)
        h = top_at(x) * rng.uniform(0.82, 1.08) * (1.0 if trimmed or rng.random() > 0.08 else 1.35)
        lean = math.radians(rng.uniform(4, 22 if trimmed else 30))
        az = rng.uniform(0, 6.28)
        d = unit(np.array([math.sin(lean) * math.cos(az), math.cos(lean), math.sin(lean) * math.sin(az)]))
        pts = path(rng, [x, 0.0, z], d, h, 6, 0.1, 0.03)
        r0 = (0.016 if trimmed else 0.024) * rng.uniform(0.8, 1.4)
        stem = Branch(clip(pts), r0 * np.linspace(1.0, 0.25, len(pts)), 1, d)
        branches.append(stem)
        for b in range(9 if trimmed else 8):
            s = 0.08 + 0.88 * (b + rng.random() * 0.8) / 9
            k = min(int(s * 6), 5)
            p0 = stem.pts[k]
            ang = math.radians(rng.uniform(28, 60))
            tang = unit(stem.pts[k + 1] - stem.pts[k])
            dd = rotate(rotate(tang, perp(tang), ang), tang, rng.uniform(0, 6.28))
            ln = h * rng.uniform(0.28, 0.5) * (1.1 - 0.5 * s)
            pb = path(rng, p0, dd, ln, 4, 0.22, 0.02)
            br = Branch(clip(pb), r0 * 0.5 * np.linspace(1.0, 0.2, len(pb)), 2, dd)
            branches.append(br)
            for c in range(4):
                kk = 1 + c % 3
                t0 = br.pts[min(kk, len(br.pts) - 1)]
                tg = unit(br.pts[min(kk + 1, len(br.pts) - 1)] - br.pts[kk])
                d3 = rotate(rotate(tg, perp(tg), math.radians(rng.uniform(30, 60))), tg, rng.uniform(0, 6.28))
                p3 = path(rng, t0, d3, ln * 0.45, 3, 0.26, 0.0)
                branches.append(Branch(clip(p3), r0 * 0.25 * np.linspace(1.0, 0.3, len(p3)), 3, d3))
    for b in branches:
        thin = b.level >= 2 or float(b.radii[0]) < 0.02
        tube(twig if thin else bark, b.pts, b.radii, tile=0.5)
    centre = (0.0, height * 0.55, 0.0)
    ww, ll = sp["spray"]
    leaf_share = {"full": sp["full"], "half": sp["full"] * 0.4, "bare": 0.0 if sp_name != "beech" else 0.1}[state]
    if trimmed and sp_name == "beech":  # a trimmed beech hedge holds its copper leaves all winter
        leaf_share = {"full": 0.95, "half": 0.7, "bare": 0.45}[state]
    if sp_name == "privet":  # evergreen
        leaf_share = {"full": 1.2, "half": 0.9, "bare": 0.6}[state]
    twig_share = {"full": 0.2, "half": 0.4, "bare": 0.7}[state]
    for b in branches:
        if b.level < 2:
            continue
        for k in range(1 if b.level == 3 else len(b.pts) - 1, len(b.pts)):
            p, d = b.pts[k], unit(b.pts[k] - b.pts[k - 1])
            dist = abs(p[2]) / (depth / 2)
            row = 0 if dist > 0.55 or rng.random() < 0.2 else 1
            col = int(rng.integers(4))
            box = (col / 4, row / 4, (col + 1) / 4, (row + 1) / 4)
            patch = cellnoise(p, 1.0, hash_seed(name))
            has_leaf = (patch < 0.5 and rng.random() < 0.9) if state == "half" else rng.random() < leaf_share * 0.8
            if has_leaf:
                card(leaves, p, d + rng.normal(0, 0.3, 3), rng.uniform(0, 6.28), ww * rng.uniform(0.8, 1.2),
                     ll * rng.uniform(0.8, 1.2), box, centre, rng)
            elif rng.random() < twig_share:
                row = 2 if dist > 0.55 else 3
                card(leaves, p, d + rng.normal(0, 0.3, 3), rng.uniform(0, 6.28), ww, ll,
                     (col / 4, row / 4, (col + 1) / 4, (row + 1) / 4), centre, rng)
    tex = os.path.join(out_dir, "textures")
    os.makedirs(tex, exist_ok=True)
    bname, btint, bgain = sp["bark"]
    bark_texture(sources, bname, btint, bgain, False, rng).save(os.path.join(tex, f"{name}_bark_diff_1k.jpg"), quality=90)
    t = Image.new("RGB", (32, 32))
    t.putdata([tuple(int(max(0, min(255, c + rng.normal(0, 4)))) for c in sp["twig"]) for _ in range(32 * 32)])
    t.save(os.path.join(tex, f"{name}_twig_diff_1k.jpg"), quality=92)
    at = atlas(sp_name, int(rng.integers(len(sp["palette"]))), rng, [rng.uniform(0.94, 1.06) for _ in range(3)])
    Image.fromarray(bleed(at)).save(os.path.join(tex, f"{name}_leaves_diff_1k.jpg"), quality=92)
    Image.fromarray(np.asarray(at)[..., 3]).save(os.path.join(tex, f"{name}_leaves_alpha_1k.png"))
    write_gltf(out_dir, name, [(f"{name}_bark", bark), (f"{name}_twig", twig), (f"{name}_leaves", leaves)], [])
    info = dict(model=name, species=sp_name, maintenance=maint, state=state, length_m=length, height_m=height,
                depth_m=round(depth, 2), triangles=bark.triangles() + twig.triangles() + leaves.triangles(),
                cards=leaves.triangles() // 2, generator="scripts/track-maker/species-trees.py", sources=source_info)
    json.dump(info, open(os.path.join(out_dir, "SOURCE.json"), "w"), indent=1)
    return info


# (species, maintenance, states, heights by form): a farm's hawthorn and blackthorn hedges, hazel boundaries, beech
# in the villages.
HEDGES = [
    ("hawthorn", "trimmed", ("full", "half", "bare"), 1.6),
    ("hawthorn", "overgrown", ("full", "half", "bare"), 2.6),
    ("blackthorn", "trimmed", ("half", "bare"), 1.5),
    ("blackthorn", "overgrown", ("half", "bare"), 2.4),
    ("hazel", "overgrown", ("full", "half", "bare"), 2.8),
    ("beech", "trimmed", ("full", "half"), 1.9),
    ("privet", "trimmed", ("full", "half"), 1.6),
]
HEDGE_LENGTHS = (3.0, 5.0)


def make_hedges(out, sources, src, only=None):
    infos = []
    for sp, maint, states, height in HEDGES:
        if only and sp not in only:
            continue
        for state in states:
            for length in HEDGE_LENGTHS:
                name = f"hedge_{sp}_{maint}_{state}_{int(length)}m"
                d = os.path.join(out, name)
                os.makedirs(d, exist_ok=True)
                info = build_hedge(sp, maint, state, length, height, name, sources, d, src.get(HEDGE_SPECIES[sp]["bark"][0]))
                infos.append(info)
                print(name, info["triangles"], "triangles", info["cards"], "cards", flush=True)
    path = os.path.join(out, "hedges.json")
    # --hedge-species adds to the list rather than replacing it.
    old = json.load(open(path)) if only and os.path.exists(path) else []
    names = {i["model"] for i in infos}
    json.dump([i for i in old if i["model"] not in names] + infos, open(path, "w"), indent=1)
    return infos

# ---------------------------------------------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------------------------------------------

# Models: species -> (form, state, copies). Copies are different seeds.
def plan(only):
    out = []
    for sp, spec in SPECIES.items():
        if only and sp not in only:
            continue
        for form in spec["forms"]:
            if spec["kind"] == "conifer":
                for c in range(2):
                    out.append((sp, form, "full", c))
                continue
            for state, copies in (("full", 2), ("half", 1), ("bare", 1)):
                for c in range(copies):
                    out.append((sp, form, state, c))
    return out


def model_name(sp, form, state, c):
    return f"{sp}_{form}_{state}{c + 1}"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sources", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--only")
    ap.add_argument("--hedges", action="store_true")
    ap.add_argument("--hedge-species", help="with --hedges: only these hedge species (comma list), added to hedges.json")
    ap.add_argument("--leaves", help="ambientCG LeafSet folder: photo leaves in the sprays (trees only; the default draws them)")
    a = ap.parse_args()
    only = set(a.only.split(",")) if a.only else None
    PHOTO["dir"] = a.leaves
    if a.hedges and not a.only:
        only = {"none"}
    src = {s["asset"]: s for s in json.load(open(os.path.join(a.sources, "SOURCES.json")))}
    infos = []
    for sp, form, state, c in plan(only):
        name = model_name(sp, form, state, c)
        d = os.path.join(a.out, name)
        os.makedirs(d, exist_ok=True)
        info = build_tree(sp, form, state, name, a.sources, d, src.get(SPECIES[sp]["bark"][0]))
        infos.append(info)
        print(name, info["triangles"], "triangles", info["cards"], "cards", flush=True)
    if infos:
        # --only adds to the list rather than replacing it.
        path = os.path.join(a.out, "species.json")
        old = json.load(open(path)) if os.path.exists(path) else []
        names = {i["model"] for i in infos}
        json.dump([i for i in old if i["model"] not in names] + infos, open(path, "w"), indent=1)
    if a.hedges:
        make_hedges(a.out, a.sources, src, set(a.hedge_species.split(",")) if a.hedge_species else None)


if __name__ == "__main__":
    main()
