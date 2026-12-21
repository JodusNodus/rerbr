#!/usr/bin/env python3
"""Fits the airs' reach scales for the linear stage (ours, `render/linear-stage`).

The stage's haze was `mix(ground, haze, cover)` on display colours; it is `ground * transmittance + in-scatter` in
linear light, which veils dark ground more at the same density. Per air this finds the scale `s` on the haze's
extinction (the reach / s) at which the linear mix over a grey ground of linear 0.08 comes nearest, in display values,
to the display mix at the current reach, along a horizontal ray toward and away from the sun, at 100 m, 300 m, 1 km
and 3 km, from the tables' own in-scatter and transmittance (`skylight/fit.rs` writes the CSV).

    RBR_AIR_FIT=/tmp/air-fit.csv cargo test -p rbr-render --release air_fit -- --ignored
    python3 -I scripts/air-fit.py /tmp/air-fit.csv [--sun 35] [--table]
"""
import argparse, csv, collections

FIT_DISTANCES = (100, 300, 1000, 3000)
TABLE_DISTANCES = (30, 300, 1000, 3000)
TABLE_GROUNDS = (0.03, 0.08, 0.5)
FIT_GROUND = 0.08
# The air's current reach, km, and what the probe's `scale` multiplies (the haze's extinction).
REACH = {'clean': 7.7, 'maritime': 6.0, 'continental': 6.5, 'arid': 5.5, 'hazy': 2.3, 'grey': 8.0, 'wet': 2.8}
FITTED = ('clean', 'maritime', 'continental', 'arid', 'hazy', 'grey')


def load(path):
    """rows[(air, sun)][(side, distance)] = sorted [(scale, rgb, t)]"""
    rows = collections.defaultdict(lambda: collections.defaultdict(list))
    for r in csv.DictReader(open(path)):
        key = (r['air'], float(r['sun']))
        rows[key][(r['side'], float(r['distance']))].append(
            (float(r['scale']), (float(r['r']), float(r['g']), float(r['b'])), float(r['t'])))
    for table in rows.values():
        for v in table.values():
            v.sort()
    return rows


def at(points, s):
    """The probe's values at scale `s`, linear between the scales it ran."""
    for (s0, c0, t0), (s1, c1, t1) in zip(points, points[1:]):
        if s0 <= s <= s1:
            f = (s - s0) / (s1 - s0)
            return tuple(a + (b - a) * f for a, b in zip(c0, c1)), t0 + (t1 - t0) * f
    raise ValueError(s)


CLAMP = 255.0


def disp(x):
    return min(max(x, 0.0) ** (1 / 2.2) * 255, CLAMP)


def old_mix(ground, point):
    """The display mix at the current density: ground and haze as display colours, by the cover."""
    (rgb, t) = at(point, 1.0)
    cover = max(1 - t, 1e-3)
    return [disp(ground) * t + disp(c / cover) * cover for c in rgb]


def new_mix(ground, point, s):
    rgb, t = at(point, s)
    return [disp(ground * t + c) for c in rgb]


def error(table, s, sides=('sun', 'anti')):
    total = 0.0
    for side in sides:
        for d in FIT_DISTANCES:
            o, n = old_mix(FIT_GROUND, table[(side, d)]), new_mix(FIT_GROUND, table[(side, d)], s)
            total += sum((a - b) ** 2 for a, b in zip(o, n))
    return total


def fit(tables):
    grid = [x / 1000 for x in range(200, 1501)]
    return min(grid, key=lambda s: sum(error(t, s) for t in tables))


# The mist's constants (`height_fog.rs`): visibility at the base in metres (cover 95 %), by the sun the light is taken at.
MISTS = {'MIST (dawn and dusk)': (900.0, (5.0, 10.0)), 'DAY_HAZE': (33000.0, (35.0, 60.0)),
         'OUR_NO_FOG': (12000.0, (35.0, 60.0))}
MIST_SKY = 0.55


def mist_fit(rows, visibility, suns):
    """The scale on the mist's density that brings the linear mix to the display mix, over the clean air's haze light
    (the table's in-scatter over its cover at 1 km, times `MIST_SKY`), both sides of the sun, grey ground 0.08."""
    import math
    def covers(d, k):
        return 1 - math.exp(-3.0 / visibility * k * d)
    def error(k):
        total = 0.0
        for sun in suns:
            for side in ('sun', 'anti'):
                rgb, t = at(rows[('clean', sun)][(side, 1000.0)], 1.0)
                light = [c / (1 - t) * MIST_SKY for c in rgb]
                for d in FIT_DISTANCES:
                    c0, c1 = covers(d, 1.0), covers(d, k)
                    old = [disp(FIT_GROUND) * (1 - c0) + disp(l) * c0 for l in light]
                    new = [disp(FIT_GROUND * (1 - c1) + l * c1) for l in light]
                    total += sum((a - b) ** 2 for a, b in zip(old, new))
        return total
    grid = [x / 1000 for x in range(50, 1501)]
    best = min(grid, key=error)
    n = len(suns) * 2 * len(FIT_DISTANCES) * 3
    return best, (error(1.0) / n) ** 0.5, (error(best) / n) ** 0.5


def main():
    global CLAMP
    ap = argparse.ArgumentParser()
    ap.add_argument('csv')
    ap.add_argument('--suns', type=float, nargs='+', default=[60.0, 35.0, 20.0, 10.0], help='the elevations fitted together')
    ap.add_argument('--clamp', type=float, default=255.0, help='display values are held at this (the tone curve compresses what is brighter)')
    ap.add_argument('--table', type=float, help='print the residual table (old / new / new at s=1, /255) at this sun')
    args = ap.parse_args()
    CLAMP = args.clamp
    rows = load(args.csv)
    print(f'joint over suns {args.suns}; s: scale on the haze extinction; reach = old reach / s; visibility = 2.5 x reach (km)')
    for air in REACH:
        joint = fit([rows[(air, sun)] for sun in args.suns])
        per = {sun: fit([rows[(air, sun)]]) for sun in sorted({s for _, s in rows})}
        s = joint
        reach = REACH[air] / s
        n = 2 * len(FIT_DISTANCES) * 3
        rms = lambda sun, k: (error(rows[(air, sun)], k) / n) ** 0.5
        note = '' if air in FITTED else '  (not refitted: stated visibility)'
        print(f'{air:12} s {s:.3f}  reach {REACH[air]:.2f} -> {reach:.2f}  visibility {2.5 * REACH[air]:.1f} -> {2.5 * reach:.1f}  T(1 km, 35 deg) {at(rows[(air, 35.0)][("sun", 1000.0)], 1.0)[1]:.3f} -> {at(rows[(air, 35.0)][("sun", 1000.0)], s)[1]:.3f}{note}')
        print('    per sun (s alone / rms at 1 / rms at joint s): ' + '  '.join(f'{sun:g}: {per[sun]:.2f}/{rms(sun, 1.0):.0f}/{rms(sun, s):.0f}' for sun in sorted(per, reverse=True)))
        if args.table is not None:
            table = rows[(air, args.table)]
            for side in ('sun', 'anti'):
                for g in TABLE_GROUNDS:
                    cells = []
                    for d in TABLE_DISTANCES:
                        o = old_mix(g, table[(side, float(d))])
                        n_ = new_mix(g, table[(side, float(d))], s)
                        n1 = new_mix(g, table[(side, float(d))], 1.0)
                        cells.append(f'{d}m {sum(o) / 3:5.1f} / {sum(n_) / 3:5.1f} ({sum(n1) / 3:5.1f})')
                    print(f'    {side:4} ground {g:4}: ' + '   '.join(cells))


    for name, (visibility, suns) in MISTS.items():
        k, before, after = mist_fit(rows, visibility, suns)
        print(f'{name:22} s {k:.3f}  visibility {visibility / 1000:.1f} km -> {visibility / k / 1000:.1f} km  rms/255 at s=1 {before:.1f}, fitted {after:.1f}  (suns {suns})')


main()
