"""Check the flat-road assumption in the New Zealand WRC repeats.

  python3 -B harness/tyre_bank.py OUT ZEALAND DEM I20_DIR YARIS_DIR FIESTA_DIR

ZEALAND and the cars as in tyre_conditions.py. It needs SciPy and Rasterio, queues itself and writes
OUT/tyre-wrc-bank.csv; data/ keeps a copy. DEM/COLLECTION/ holds 1 m terrain tiles of the LINZ public bucket,
s3://nz-elevation/auckland/COLLECTION/dem_1m/2193/, for the collections auckland-north_2016-2018, auckland-part-1_2024
and auckland-part-2_2024: AZ30_10000_0305 and AZ31_10000_ with 0202 0301 0302 0402 0403 0404 0501 0503 where present.

Terrain: Toitū Te Whenua Land Information New Zealand, CC BY 4.0. Auckland North 2016-18 by Aerial Surveys for Auckland
Council; Auckland 2024 Parts 1 and 2 by Woolpert, Regional Software Holdings Limited and Auckland Council. Both state
0.2 m of vertical accuracy at 95 %, absolute, which bounds no local crossfall.

The ideal, the GPS estimates and the selected bends stay tyre_conditions.py's. The inward slope across a 3 m strip about
each pass turns the flat ideal f into (f + b) / (1 - f b). This is a steady-turn sensitivity check. Neither survey
measured the road during the rally, and it holds load sensitivity, downforce direction and grade fixed.

At Puhoi (SS9/12, Breen's sample 5329) the wet-gravel excess of 0.12 g that two drivers repeat needs a slope of 6.4 %;
both surveys show 10-14 %. Seven of the eleven bends over by 0.05 g have no usable profile.
"""
import argparse
from contextlib import ExitStack
from pathlib import Path

import numpy as np
import rasterio
from rasterio.merge import merge
from rasterio.warp import transform
from scipy.ndimage import map_coordinates

from tyre_conditions import GRAVEL, NZ_ORIGIN, WINDOWS, margin, nz_pairs, paired, peaks, sweep
from tyre_wet import RADIUS, motion, nearest, track, write

WET, DAMP = (f"{GRAVEL}:{tag}" for tag in (51, 50))
# A guessed screen for sampling ditches or walls. Keep the steepest step
# even where we withhold the estimate so the screen can be challenged.
STEP_LIMIT = .25


def nztm(p):
    # Undo the common plane used by track before looking up survey heights.
    lon, lat = NZ_ORIGIN
    x, y = transform("EPSG:4326", "EPSG:2193",
                     lon + np.degrees(p.real / (RADIUS * np.cos(np.radians(lat)))),
                     lat + np.degrees(p.imag / RADIUS))
    return np.array(x) + 1j * np.array(y)


def tiles(stack, folder, pattern):
    sources = []
    for path in sorted(folder.glob(f"{pattern}/*.tif*")):
        if path.suffix not in (".tif", ".tiff"):
            continue
        tile = stack.enter_context(rasterio.open(path))
        if tile.crs != "EPSG:2193" or tile.res != (1., 1.) or tile.nodata is None:
            raise ValueError(f"expected a 1 m NZTM terrain tile with nodata in {path}")
        sources.append(tile)
    if not sources:
        raise ValueError(f"missing LINZ terrain under {folder}/{pattern}")
    return sources


def heights(sources, points):
    # Read just the bend, including adjacent tiles and a pixel for interpolation.
    left, bottom = np.floor([points.real.min(), points.imag.min()]) - 1
    right, top = np.ceil([points.real.max(), points.imag.max()]) + 1
    grid, affine = merge(sources, bounds=(left, bottom, right, top), masked=True)
    col, row = ~affine @ (points.real, points.imag)
    z = map_coordinates(grid[0].astype(float).filled(np.nan), [row - .5, col - .5],
                        order=1, cval=np.nan)
    if not np.isfinite(z).all():
        raise ValueError(f"incomplete terrain near {left}, {bottom} in {sources[0].name}")
    return z


def sections(path, point, sign):
    # Same station and 0.4 s chord as the GPS heading, rotated into the bend.
    i = nearest(path, point)
    half = max(WINDOWS)
    p = nztm(path[i-half-2:i+half+3])
    chord = p[4:] - p[:-4]
    inside = sign * 1j * chord / abs(chord)
    return p[2:-2, None] + inside[:, None] * np.arange(-8, 9) * .5


def profiles(z):
    # z is survey x pass x station x cross-section, outside to inside.
    # Change width and offset together on both passes and in both surveys.
    centre = z.shape[-1] // 2
    for offset in (0, -2, 2, -4, 4):
        for width in (3, 2, 4):
            strip = z[..., centre+offset-width:centre+offset+width+1]
            step = np.max(abs(strip[..., 2:] - strip[..., :-2]))
            fall = (strip[..., 0] - strip[..., -1]) / width
            mid = fall.shape[-1] // 2
            bank = np.stack([fall[..., mid-h:mid+h+1].mean(axis=-1) for h in WINDOWS], axis=-1)
            yield step, bank


def banked(flat, bank):
    # Rotate normal and lateral force together, holding the effective ratio
    # at its flat-road value. Positive crossfall lowers the inside wheel.
    return (flat + bank) / (1 - flat * bank)


def comparison(pair, tables, terrain):
    cars = peaks(tables, WET, pair[:, :, 1])
    flat = np.max(cars, axis=0)
    demand = np.minimum(pair[:, :, 0], pair[:, :, 2])
    needed = np.min((demand - flat) / (1 + demand * flat))
    result = dict(flat_wet_g=min(margin(pair, cars)),
                  flat_damp_g=min(margin(pair, peaks(tables, DAMP, pair[:, :, 1]))),
                  break_even_pct=100 * needed)
    gaps = []
    for j, (step, bank) in enumerate(profiles(terrain)):
        if j == 0:
            result.update(max_step_m=step, bank_min_pct=None, bank_max_pct=None,
                          early_g=None, late_g=None, largest_single_g=None)
        if step > STEP_LIMIT:
            continue
        limit = banked(flat, bank)
        # One excess must survive every pass, window and GPS method.
        gap = (demand - limit).min(axis=(1, 2))
        gaps.extend(gap)
        if j == 0:
            result.update(bank_min_pct=100 * bank.min(), bank_max_pct=100 * bank.max(),
                          early_g=gap[0], late_g=gap[1],
                          largest_single_g=np.max(np.maximum(pair[:, :, 0], pair[:, :, 2]) - limit))
    result.update(valid_profiles=len(gaps)//2, margin_min_g=min(gaps, default=None),
                  margin_max_g=max(gaps, default=None))
    return {k: round(float(v), 4) if isinstance(v, np.floating) else v for k, v in result.items()}


def rows(folder, surveys, tables):
    for driver, (_, _, ref), (_, first), (_, repeat) in nz_pairs():
        reference = track(folder, repeat, ref, NZ_ORIGIN)
        p, _, g, _ = motion(reference, 5)
        runs = [track(folder, ss, driver, NZ_ORIGIN) for ss in (first, repeat)]
        for i, pair in paired(reference, *runs):
            points = np.stack([sections(run[0], p[i], np.sign(g[i])) for run in runs])
            terrain = np.stack([heights(source, points) for source in surveys])
            yield dict(driver=driver, stages=f"{first}/{repeat}", reference=ref, sample=i,
                       **comparison(np.array(pair), tables, terrain))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("zealand", type=Path)
    parser.add_argument("terrain", type=Path)
    parser.add_argument("cars", nargs=3, type=Path)
    args = parser.parse_args()
    tables = sweep(args.cars, [WET, DAMP])
    with ExitStack() as stack:
        surveys = [tiles(stack, args.terrain, pattern)
                   for pattern in ("auckland-north_2016-2018", "auckland-part-?_2024")]
        results = list(rows(args.zealand, surveys, tables))
    args.out.mkdir(exist_ok=True, parents=True)
    with (args.out / "tyre-wrc-bank.csv").open("w", newline="") as f:
        write(results, f)


if __name__ == "__main__":
    main()
