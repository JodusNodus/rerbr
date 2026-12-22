"""Compose reusable grass, understory and distant woodland cards from local CC0 bakes."""

import math
import random
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from mesh import Model
from PIL import Image
from plants import Plant

# The green layer in the Playground bends each strip over the actual terrain.
STRIPS = [
    ("sward_fine", "Fine fescue edge", 3.1, 0.44),
    ("sward_hay", "Dry meadow edge", 3.4, 0.62),
    ("sward_bloom", "Flowering verge", 3.2, 0.56),
    ("sward_rush", "Drainage grass", 3.2, 0.68),
    ("scrub_fern", "Bracken bank", 4.4, 1.14),
    ("scrub_nettle", "Nettles and dock", 4.2, 1.04),
    ("scrub_thorn", "Thorn and briar", 4.6, 1.48),
    ("scrub_fir", "Fir seedlings", 4.6, 1.75),
    ("stand_fir", "Fir stand", 39, 15),
    ("stand_mixed", "Mixed woodland", 42, 14),
    ("stand_leaf", "Broadleaf stand", 37, 12),
    ("stand_pine", "Pine ridge", 43, 16),
]


def bake(out, library):
    cards = library / "assets/catalogue/tufts/cards-v1"
    trees = library / "spa-chevron/cache/trees"
    out.mkdir(parents=True, exist_ok=True)

    @lru_cache(None)
    def source(key, view):
        if "__" in key:
            with Image.open(trees / (key + ".png")) as atlas:
                w = atlas.width // 4
                image = atlas.crop((w * view, 0, w * (view + 1), atlas.height)).convert(
                    "RGBA"
                )
            if "#bush" in key:
                arr = np.array(image)
                arr[:, :, :3] = np.clip(arr[:, :, :3] * [3.35, 3.8, 3.2], 0, 255)
                image = Image.fromarray(arr)
        elif key.startswith(("g2_", "n_tall_")):
            image = Image.open(cards / (key + ".png")).convert("RGBA")
        else:
            image = Plant(key, view).paint(key)
        return image.crop(image.getchannel("A").getbbox())

    def compose(index, slug):
        rng = random.Random(slug)
        far = index >= 8
        h = 512 if far else 256
        w = h * 4
        field = Image.new("RGBA", (w, h))

        def layer(keys, count, lo, hi, gain):
            phase = rng.random() * math.tau
            for i in range(count):
                x = (i + rng.uniform(0.05, 0.95)) / count
                key = rng.choice(keys)
                img = source(key, rng.randrange(4))
                wave = (
                    0.5
                    + 0.3 * math.sin(11 * x + phase)
                    + 0.2 * math.cos(19 * x - phase)
                )
                height = int(
                    h
                    * (lo + (hi - lo) * (0.52 * wave + 0.48 * rng.random()))
                    * min(1, 0.52 + 5 * min(x, 1 - x))
                )
                width = round(height * img.width / img.height * rng.uniform(0.78, 1.14))
                img = img.resize((width, height), Image.Resampling.LANCZOS)
                if rng.random() < 0.5:
                    img = img.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
                pix = np.array(img)
                shade = np.linspace(1.05, 0.60, height)[:, None, None] * rng.uniform(
                    0.83, 1.18
                )
                pix[:, :, :3] = np.clip(pix[:, :, :3] * shade * gain, 0, 255)
                field.alpha_composite(
                    Image.fromarray(pix),
                    (
                        int(w * x - width / 2),
                        int(h - height + rng.uniform(0, 0.06 * h)),
                    ),
                )

        fir = [f"fir_tree_01__fir_tree_01_{k}_LOD0" for k in "abc"]
        pine = [f"pine_tree_01__pine_tree_01_{k}_LOD0" for k in "abc"]
        leaf = [
            "tree_small_02__tree_small_02_LOD0",
            "jacaranda_tree__jacaranda_tree_LOD0",
        ]
        bushes = [f"shrub_02__shrub_02_{k}#bush" for k in "ad"]
        low = ["g2_b", "g2_c", "g2_d", "g2_e"]
        if far:
            canopy = [fir, leaf + fir, leaf, pine][index - 8]
            layer(canopy, 18, 0.59, 1, (0.74, 0.81, 0.82))
            layer(canopy + leaf, 13, 0.4, 0.83, (0.94, 1, 0.92))
            layer(bushes, 26, 0.1, 0.31, (0.75, 0.86, 0.86))
        elif index >= 4:
            layer(bushes, 12, 0.31, 0.89 if index == 6 else 0.62, (0.74, 0.88, 0.79))
            layer(
                [
                    ["bracken"],
                    ["n_tall_a", "nettle", "dock"],
                    bushes,
                    ["fir_sapling__fir_sapling_a", "fir_sapling__fir_sapling_b"],
                ][index - 4],
                12,
                0.44,
                1,
                (0.89, 0.99, 0.9),
            )
            layer(["bracken", "dock", "n_tall_b"], 20, 0.23, 0.55, (0.91, 0.96, 0.8))
            layer(low, 28, 0.15, 0.34, (0.82, 0.9, 0.79))
        else:
            layer(low, 24, 0.34, 0.72, (0.97, 0.99, 0.84))
            layer(
                [
                    ["red_fescue", "hairgrass"],
                    ["dry_bent", "cocksfoot"],
                    ["oxeye", "yarrow", "buttercup"],
                    ["rush", "cocksfoot"],
                ][index],
                16,
                0.43,
                1,
                (1, 1, 0.95),
            )
            layer(
                low,
                36,
                0.19,
                0.52,
                (1.13, 1.04, 0.91) if index == 1 else (0.95, 0.99, 0.88),
            )
        p = np.array(field)
        # Feather both ends and keep thin stems through the alpha test.
        p[:, :, 3] = np.clip(
            p[:, :, 3]
            * 1.3
            * np.minimum(1, np.minimum(np.arange(w), np.arange(w)[::-1]) / (0.045 * w)),
            0,
            255,
        )
        Image.fromarray(p).save(out / (slug + ".png"))

    for index, (slug, _, _, _) in enumerate(STRIPS):
        compose(index, slug)


def export(path, texture, width, height):
    mesh = Model()

    def point(u, v):
        return (
            (u - 0.5) * width,
            width * 0.036 * math.sin(math.tau * u) + height * (v - 0.5) * 0.09,
            v * height,
        )

    for i in range(4):
        a, b = i / 4, (i + 1) / 4
        mesh.face(
            [point(a, 0), point(b, 0), point(b, 1), point(a, 1)],
            "strip",
            [(a, 1), (b, 1), (b, 0), (a, 0)],
        )
    return mesh.save(path, Image.open(texture).convert("RGBA"))


if __name__ == "__main__":
    bake(Path(sys.argv[1]) / "strips", Path.home() / "rerbr-tracks")
