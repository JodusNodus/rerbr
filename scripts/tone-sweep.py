#!/usr/bin/env python3
"""Tone operator sweep, offline: the post pass's tone curve on its own, per channel (`viewer --tone channel`) against
the hue-held shoulder the game draws with (`viewer --tone hue`, `post.wgsl` `tone_curve`), for the ColorChecker's
patches and the sRGB primaries and secondaries swept from -4 to +6 stops about the exposure that puts an 18% grey card
at `KEY`.

    python3 -I scripts/tone-sweep.py [--stops FROM TO] [--patches NAME ...] [--chroma MIN]

Prints, per patch and operator, the Oklab hue (degrees) against exposure relative to the patch's hue at 0 stops, in the
steps where its Oklab chroma is over MIN (0.05: a colour, not a near white), then each operator's largest rotation from
0 to +3 and to +5 stops (past +3 the hue-held operator whitens its brightest colours, `HUE_FADE`), and a red lamp
(R 1, G 0.03, B 0.01) at 1 to 64 times white. Oklab's hue is exactly exposure-invariant (scaling LMS scales its cube
roots), so a pure exposure change shows 0. The operators mirror post.wgsl's constants by hand (`TONE_*`,
`VIBRANCE`, `HUE_*`, `post::SATURATION`): change both together.
"""
import argparse
import re
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
TONE_M, TONE_L, TONE_A, TONE_C, TONE_SCALE, KEY = 0.1, 0.15, 1.1, 1.2, 0.552218, 0.3681
VIBRANCE, VIBRANCE_MAX, DESATURATE, SATURATION = 0.25, 0.35, 0.2, 1.15
HUE_BLEND, HUE_FADE = (1.0, 2.0), (4.0, 32.0)
GT7_PEAK = 2.5  # the SDR white in GT's frame buffer units (250 cd/m2, 100 cd/m2 a unit)

M709_2020 = np.array([[0.6274039, 0.3292830, 0.0433131], [0.0690973, 0.9195404, 0.0113623], [0.0163914, 0.0880133, 0.8955953]])
M2020_709 = np.array([[1.6604910, -0.5876411, -0.0728499], [-0.1245505, 1.1328999, -0.0083494], [-0.0181508, -0.1005789, 1.1187297]])
TO_LMS = np.array([[0.412109375, 0.52392578125, 0.06396484375], [0.166748046875, 0.720458984375, 0.11279296875], [0.024169921875, 0.075439453125, 0.900390625]])
TO_ICTCP = np.array([[0.5, 0.5, 0.0], [1.61376953125, -3.323486328125, 1.709716796875], [4.378173828125, -4.24560546875, -0.132568359375]])
FROM_ICTCP = np.array([[1.0, 0.00860904, 0.11103], [1.0, -0.00860904, -0.11103], [1.0, 0.560031, -0.320627]])
FROM_LMS = np.array([[3.43661, -2.50645, 0.0698454], [-0.79133, 1.9836, -0.192271], [-0.0259499, -0.0989137, 1.12486]])
PQ_M, PQ_C = (0.1593017578125, 78.84375), (0.8359375, 18.8515625, 18.6875)
LUMA = np.array([0.2126, 0.7152, 0.0722])
OKLAB1 = np.array([[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566], [0.0883024619, 0.2817188376, 0.6299787005]])
OKLAB2 = np.array([[0.2104542553, 0.7936177850, -0.0040720468], [1.9779984951, -2.4285922050, 0.4505937099], [0.0259040371, 0.7827717662, -0.8086757660]])


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def srgb(v):
    v = np.maximum(v, 0)
    return np.where(v <= 0.0031308, 12.92 * v, 1.055 * v ** (1 / 2.4) - 0.055)


def linear(v):
    v = np.asarray(v, float)
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def pq(v):
    y = (np.maximum(v, 0) * 0.01) ** PQ_M[0]
    return ((PQ_C[0] + PQ_C[1] * y) / (1 + PQ_C[2] * y)) ** PQ_M[1]


def pq_light(n):
    p = np.clip(n, 0, 1) ** (1 / PQ_M[1])
    return (np.maximum(p - PQ_C[0], 0) / (PQ_C[1] - PQ_C[2] * p)) ** (1 / PQ_M[0]) * 100.0


def ictcp(rgb):
    return pq(rgb @ M709_2020.T @ TO_LMS.T * GT7_PEAK) @ TO_ICTCP.T


def from_ictcp(i):
    return np.maximum(pq_light(i @ FROM_ICTCP.T) @ FROM_LMS.T @ M2020_709.T / GT7_PEAK, 0)


def uchimura(x, peak=1.0):
    reach = (peak - TONE_M) * TONE_L / TONE_A
    knee, shoulder = TONE_M + reach, TONE_M + TONE_A * reach
    toe = TONE_M * (np.maximum(x, 0) / TONE_M) ** TONE_C
    line = TONE_M + TONE_A * (x - TONE_M)
    curve = peak - (peak - shoulder) * np.exp(-TONE_A * (x - knee) / (peak - shoulder))
    low = 1 - smoothstep(0, TONE_M, x)
    return np.where(x >= knee, curve, line * (1 - low) + toe * low)


def hue_held(x, mapped, peak):
    wanted = ictcp(x)
    chroma = 1 - smoothstep(HUE_FADE[0], HUE_FADE[1], x.max(-1, keepdims=True) / peak)
    grey = ictcp(np.repeat(uchimura((x @ LUMA)[..., None], peak), 3, -1))[..., :1]
    intensity = grey + (ictcp(mapped)[..., :1] - grey) * chroma
    c = from_ictcp(np.concatenate([intensity, wanted[..., 1:] * chroma], -1))
    limit = mapped.max(-1, keepdims=True)
    return c * np.minimum(1.0, limit / np.maximum(c.max(-1, keepdims=True), 1e-9))


def finish(rgb, peak, saturation):
    """post.wgsl `finish`: the vibrance, the sRGB coding, the saturation about the luma, within the display."""
    grey = rgb.mean(-1, keepdims=True)
    s = (rgb.max(-1, keepdims=True) - rgb.min(-1, keepdims=True)) / np.maximum(rgb.max(-1, keepdims=True), 1e-4)
    k = smoothstep(-0.1, 0.1, s - VIBRANCE_MAX)
    gain = (1 - k) * VIBRANCE * (1 - s) + k * DESATURATE * (VIBRANCE_MAX - s)
    c = srgb(np.clip(grey + (rgb - grey) * (1 + gain), 0, peak))
    luma = c @ np.array([0.299, 0.587, 0.114])
    return np.clip(luma[..., None] + (c - luma[..., None]) * saturation, 0, srgb(np.array(peak)))


def operator(lin, hue, peak=1.0, saturation=SATURATION):
    """Display-coded sRGB of the exposed linear Rec.709 light `lin` (post.wgsl `tone_curve`)."""
    x = np.maximum(lin * TONE_SCALE, 0)
    rgb = uchimura(x, peak)
    shown = finish(rgb, peak, saturation)
    if hue:
        knee = TONE_M + (peak - TONE_M) * TONE_L / TONE_A
        w = smoothstep(HUE_BLEND[0], HUE_BLEND[1], x.max(-1, keepdims=True) / knee)
        kept = finish(rgb * (1 - w) + hue_held(x, rgb, peak) * w, peak, saturation)
        luma = (kept @ np.array([0.299, 0.587, 0.114]))[..., None]
        over = kept.max(-1, keepdims=True) - luma
        room = shown.max(-1, keepdims=True) - luma
        scale = np.where(over > room, np.clip(room / np.maximum(over, 1e-9), 0, 1), 1.0)
        shown = np.where(w > 0, luma + (kept - luma) * scale, shown)
    return shown


def oklab_hue(srgb_coded):
    lab = np.cbrt(linear(srgb_coded) @ OKLAB1.T) @ OKLAB2.T
    return np.degrees(np.arctan2(lab[..., 2], lab[..., 1])) % 360, np.hypot(lab[..., 1], lab[..., 2])


def patches():
    text = (ROOT / 'crates/rbr-render/src/grade_chart.rs').read_text()
    found = re.findall(r'\("([a-z0-9 .]+)", \[(\d+), (\d+), (\d+)\]\)', text)
    out = {n: np.array([int(a), int(b), int(c)]) / 255 for n, a, b, c in found}
    out.update({'sRGB ' + n: np.array(v) for n, v in
                {'R': [1, .02, .02], 'G': [.02, 1, .02], 'B': [.02, .02, 1], 'C': [.02, 1, 1], 'M': [1, .02, 1], 'Y': [1, 1, .02]}.items()})
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--stops', nargs=2, type=int, default=[-4, 6])
    ap.add_argument('--patches', nargs='*', default=['red', 'green', 'blue', 'cyan', 'magenta', 'yellow', 'orange', 'moderate red',
                                                        'sRGB R', 'sRGB G', 'sRGB B', 'sRGB C', 'sRGB M', 'sRGB Y'])
    ap.add_argument('--chroma', type=float, default=0.05)
    args = ap.parse_args()
    stops = np.arange(args.stops[0], args.stops[1] + 1)
    every = patches()
    worst, nearest = {False: 0.0, True: 0.0}, {False: 0.0, True: 0.0}
    for hue, label in ((False, 'channel (main)'), (True, 'hue held')):
        print(f'{label}: hue change from 0 stops, degrees ("." under chroma {args.chroma})')
        print(f'  {"":13s}' + ''.join(f'{s:+4d}' for s in stops) + '   max to +3  to +5')
        for name in args.patches:
            lin = linear(every[name]) * KEY / 0.18
            h0 = oklab_hue(operator(lin, hue))[0]
            cells, top, near = [], 0.0, 0.0
            for s in stops:
                h, c = oklab_hue(operator(lin * 2.0 ** s, hue))
                d = (h - h0 + 180) % 360 - 180
                cells.append(f'{d:+4.0f}' if c > args.chroma else '   .')
                if 0 <= s <= 5 and c > args.chroma:
                    top = max(top, abs(d))
                    near = max(near, abs(d) if s <= 3 else 0.0)
            worst[hue] = max(worst[hue], top)
            nearest[hue] = max(nearest[hue], near)
            print(f'  {name:13s}' + ''.join(cells) + f'   {near:6.1f} {top:5.1f}')
        print(f'  largest {nearest[hue]:.1f} to +3, {worst[hue]:.1f} to +5')
    print('red lamp (R 1, G 0.03, B 0.01) times white, display 0-255')
    for k in (1, 2, 4, 8, 16, 32, 64):
        lamp = np.array([k, 0.03 * k, 0.01 * k]) / TONE_SCALE
        print(f'  {k:3d}x  channel {np.round(operator(lamp, False) * 255).astype(int)}  hue held {np.round(operator(lamp, True) * 255).astype(int)}')


if __name__ == '__main__':
    main()
