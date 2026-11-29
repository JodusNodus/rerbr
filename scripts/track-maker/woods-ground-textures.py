#!/usr/bin/env python3 -I
"""Composes the woods ground photos of the `surf-woods-2` pack from Poly Haven CC0 2k diffuse maps.

usage: woods-ground-textures.py SRC OUT   (SRC: folder of NAME/NAME_diff_2k.jpg; OUT: a new folder)
  leaf_litter  forest_leaves_03 (dark brown, green flecks) patched with leaves_forest_ground (orange, pale leaves)
  bank_soil    forest_ground_06 (brown soil) with dry_decay_leaves drifts and moss patches (aerial_rocks_02's relief)
  rock_schist  rock_wall_02 (mossy grey rock) over lichen_rock (dark schist)
Masks are sums of sines over whole turns, so every output tiles. Each photo keeps its own mean; the build turns them into
per-channel gains about it (detail::chroma_gain)."""
import json, math, os, sys
import numpy as np
from PIL import Image

N = 2048


def load(src, name):
    im = Image.open(os.path.join(src, name, f"{name}_diff_2k.jpg")).convert("RGB").resize((N, N), Image.LANCZOS)
    return np.asarray(im, dtype=np.float32) / 255.0


def mask(seed, turns, lo=0.0, hi=1.0, sharp=1.0):
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:N, 0:N] / N
    m = np.zeros((N, N), np.float32)
    for k in turns:
        for _ in range(3):
            a, b = rng.integers(-k, k + 1, 2)
            if a == 0 and b == 0:
                a = k
            m += np.sin(2 * math.pi * (a * x + b * y) + rng.uniform(0, 2 * math.pi)) / len(turns)
    m = (m - m.min()) / (m.max() - m.min())
    m = np.clip((m - 0.5) * sharp + 0.5, 0, 1)
    return (lo + (hi - lo) * m)[..., None]


def luma(a):
    return (0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2])[..., None]


def norm(a, mean):
    return a * (mean / luma(a).mean())


def save(a, out, name, sources):
    d = os.path.join(out, name)
    os.makedirs(d, exist_ok=True)
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(d, f"{name}_diff_2k.jpg"), quality=93)
    json.dump({"source": "Poly Haven", "licence": "CC0", "composed_from": sources}, open(os.path.join(d, "SOURCE.json"), "w"))


def main(src, out):
    leaves3, forest_ground = load(src, "forest_leaves_03"), load(src, "leaves_forest_ground")
    decay, soil6, rocks, wall, lichen = (load(src, n) for n in ("dry_decay_leaves", "forest_ground_06", "aerial_rocks_02", "rock_wall_02", "lichen_rock"))
    os.makedirs(out, exist_ok=True)
    # Litter: dark brown with green flecks, orange-brown patches of beech and oak leaves (3-8 turns over the tile).
    patch = mask(1, [2, 3, 5], sharp=3.0)
    save(norm(leaves3, 0.3) * (1 - 0.55 * patch) + norm(forest_ground, 0.3) * 0.55 * patch + 0.0, out, "leaf_litter",
         ["forest_leaves_03", "leaves_forest_ground"])
    # Bank soil: brown soil, leaf drifts, moss where a second mask is high (moss colour on the rock photo's relief).
    relief = luma(rocks) / luma(rocks).mean()
    moss = relief * np.array([0.22, 0.27, 0.11], np.float32)
    m_moss = mask(2, [3, 6, 10], sharp=3.0)
    m_leaf = mask(3, [3, 5, 8], sharp=4.0) * 0.8
    base = norm(soil6, 0.2) * (1 - m_leaf) + norm(decay, 0.22) * m_leaf
    save(base * (1 - 0.5 * m_moss) + moss * 0.5 * m_moss, out, "bank_soil", ["forest_ground_06", "dry_decay_leaves", "aerial_rocks_02"])
    # Schist: dark lichen_rock under the mossy grey wall's patches.
    m_rock = mask(4, [2, 3, 5], sharp=3.0)
    save(norm(lichen, 0.2) * (1 - 0.5 * m_rock) + norm(wall, 0.2) * 0.5 * m_rock, out, "rock_schist", ["lichen_rock", "rock_wall_02"])
    # SOURCE for the pack itself.
    json.dump({"source": "Poly Haven", "licence": "CC0", "photos": ["forest_leaves_03", "leaves_forest_ground", "forest_ground_06", "dry_decay_leaves", "aerial_rocks_02", "lichen_rock", "rock_wall_02"]}, open(os.path.join(out, "SOURCE.json"), "w"))


if __name__ == "__main__":
    main(*sys.argv[1:3])
