#!/usr/bin/env python3
"""The ground relief's materials (`crates/rbr-render/assets/relief/`, `rbr_render::relief`): one tile per road surface
from a Poly Haven texture set's displacement map (CC0, `assets/relief/CREDITS.md`).

    scripts/gen-relief-materials.py [--cache DIR] [--out DIR]

Each tile is SIZE texels square over the set's own TILE metres, a JPEG whose red and green hold the surface's unit
normal across x and z (0.5 flat) and whose blue holds its height (0 the lowest, 1 the highest). The height is the
set's displacement between its 1st and 99th percentile; the normal is that height's slope at the material's DEPTH in
metres (`RELIEF_DEPTH` in `terrain_detail.wgsl` holds the same depths for the parallax). Needs numpy and Pillow; the
downloads (2k PNGs, about 7 MB each) are kept in the cache folder.
"""
import argparse, urllib.request
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SIZE = 1024
# The tile's side in metres (each set's own), and per material its Poly Haven set and its depth in metres. The
# renderer lays the gravel at half the side and half the depth (`RELIEF_TILE`): the same slopes.
TILE = 2.0
MATERIALS = {'gravel': ('gravel_road', 0.015), 'tarmac': ('asphalt_track', 0.006), 'snow': ('snow_02', 0.025)}
URL = 'https://dl.polyhaven.org/file/ph-assets/Textures/png/2k/{0}/{0}_disp_2k.png'


def height(path):
    """The displacement map as SIZE x SIZE heights, 0 to 1 between its 1st and 99th percentile."""
    image = Image.open(path)
    h = np.asarray(image, dtype=np.float64)
    if h.ndim == 3:
        h = h[..., 0]
    k = h.shape[0] // SIZE
    h = h[:SIZE * k, :SIZE * k].reshape(SIZE, k, SIZE, k).mean(axis=(1, 3))
    low, high = np.percentile(h, [1, 99])
    return np.clip((h - low) / (high - low), 0.0, 1.0)


def tile(h, depth):
    """Red and green the unit normal's x and z, blue the height; the tile wraps."""
    texel = TILE / SIZE
    dx = (np.roll(h, -1, axis=1) - np.roll(h, 1, axis=1)) * depth / (2 * texel)
    dz = (np.roll(h, -1, axis=0) - np.roll(h, 1, axis=0)) * depth / (2 * texel)
    length = np.sqrt(dx * dx + dz * dz + 1.0)
    rgb = np.stack([0.5 - 0.5 * dx / length, 0.5 - 0.5 * dz / length, h], axis=-1)
    return Image.fromarray(np.round(rgb * 255).astype(np.uint8), 'RGB')


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--cache', type=Path, default=ROOT / 'target/relief-sets')
    ap.add_argument('--out', type=Path, default=ROOT / 'crates/rbr-render/assets/relief')
    args = ap.parse_args()
    args.cache.mkdir(parents=True, exist_ok=True)
    args.out.mkdir(parents=True, exist_ok=True)
    for name, (asset, depth) in MATERIALS.items():
        source = args.cache / f'{asset}_disp_2k.png'
        if not source.exists():
            request = urllib.request.Request(URL.format(asset), headers={'User-Agent': 'relief-materials'})
            source.write_bytes(urllib.request.urlopen(request, timeout=120).read())
        h = height(source)
        tile(h, depth).save(args.out / f'{name}.jpg', quality=92, subsampling=0)
        slope = np.hypot(*np.gradient(h * depth, TILE / SIZE))
        print(f'{name}: {asset}, depth {depth} m, mean slope {slope.mean():.3f}, mean height {h.mean():.3f}')


if __name__ == '__main__':
    main()
