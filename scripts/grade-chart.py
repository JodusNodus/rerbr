#!/usr/bin/env python3
"""Colour chart readout: measures the ColorChecker of `viewer --chart camera|up` screenshots against the chart's own
colours, to judge the exposure and the grade against a neutral photograph.

    python3 -I scripts/grade-chart.py SHOT.png [SHOT.png ...] [--sheet OUT.png]
    python3 -I scripts/grade-chart.py DIR [--sheet OUT.png]     (every PNG in DIR with a .chart.json beside it)

Each PNG needs its `<name>.chart.json` (written by the screenshot: where each patch landed). Per shot it prints:
- the neutral ramp, 0-255, against the chart's own sRGB (white 243, neutral 5 122, black 52): where the frame's
  exposure put a grey card;
- the grey card's cast (CIELAB a*, b* of neutral 5; a neutral photograph is about 0, 0);
- the mid-tone contrast: L* per stop of albedo between neutral 8 and neutral 3.5, against the chart's own;
- the colour patches against the chart exposed to the same grey (its sRGB scaled so neutral 5 matches ours): chroma
  ratio, hue shift and CIEDE2000, with lightness matched so that only the colour counts.
`--sheet` writes, per shot, each patch as two halves: the chart exposed to our grey (left), ours (right).
"""
import argparse, json, sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

NEUTRALS = range(18, 24)
COLOURS = range(0, 18)
# Neutral 8 and neutral 3.5, the contrast's ends.
N8, N35 = 19, 22
# The most a patch's luma varies across it (10th to 90th percentile over its median) on an evenly lit chart.
UNEVEN = 0.15


def decode(v):
    v = np.asarray(v, dtype=np.float64)
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def encode(v):
    v = np.clip(v, 0.0, 1.0)
    return np.where(v <= 0.0031308, 12.92 * v, 1.055 * v ** (1 / 2.4) - 0.055)


XYZ = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
WHITE = XYZ.sum(axis=1)


def lab(srgb):
    """CIELAB (D65) of sRGB values in 0-1, one row each."""
    x = decode(srgb) @ XYZ.T / WHITE
    f = np.where(x > (6 / 29) ** 3, np.cbrt(x), x / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[:, 1] - 16, 500 * (f[:, 0] - f[:, 1]), 200 * (f[:, 1] - f[:, 2])], axis=1)


def de2000(a, b):
    L1, a1, b1 = a.T
    L2, a2, b2 = b.T
    c = (np.hypot(a1, b1) + np.hypot(a2, b2)) / 2
    g = 0.5 * (1 - np.sqrt(c ** 7 / (c ** 7 + 25 ** 7)))
    a1p, a2p = a1 * (1 + g), a2 * (1 + g)
    c1, c2 = np.hypot(a1p, b1), np.hypot(a2p, b2)
    h1, h2 = np.degrees(np.arctan2(b1, a1p)) % 360, np.degrees(np.arctan2(b2, a2p)) % 360
    dl, dc = L2 - L1, c2 - c1
    dh = h2 - h1
    dh = np.where(dh > 180, dh - 360, np.where(dh < -180, dh + 360, dh))
    dh = np.where(c1 * c2 == 0, 0, dh)
    dH = 2 * np.sqrt(c1 * c2) * np.sin(np.radians(dh / 2))
    lm, cm = (L1 + L2) / 2, (c1 + c2) / 2
    hs = h1 + h2
    hm = np.where(c1 * c2 == 0, hs, np.where(abs(h1 - h2) <= 180, hs / 2, np.where(hs < 360, (hs + 360) / 2, (hs - 360) / 2)))
    t = (1 - 0.17 * np.cos(np.radians(hm - 30)) + 0.24 * np.cos(np.radians(2 * hm))
         + 0.32 * np.cos(np.radians(3 * hm + 6)) - 0.2 * np.cos(np.radians(4 * hm - 63)))
    sl = 1 + 0.015 * (lm - 50) ** 2 / np.sqrt(20 + (lm - 50) ** 2)
    sc, sh = 1 + 0.045 * cm, 1 + 0.015 * cm * t
    rt = -2 * np.sqrt(cm ** 7 / (cm ** 7 + 25 ** 7)) * np.sin(np.radians(60 * np.exp(-((hm - 275) / 25) ** 2)))
    return np.sqrt((dl / sl) ** 2 + (dc / sc) ** 2 + (dH / sh) ** 2 + rt * (dc / sc) * (dH / sh))


def measure(png):
    chart = json.loads(png.with_suffix('.chart.json').read_text())
    image = np.asarray(Image.open(png).convert('RGB'), dtype=np.float64) / 255
    rows, cols = image.shape[:2]
    ours, clipped, spread = [], [], []
    for p in chart['patches']:
        (x, y), r = p['centre'], max(1, int(p['half']))
        x0, x1, y0, y1 = int(x) - r, int(x) + r + 1, int(y) - r, int(y) + r + 1
        if x0 < 0 or y0 < 0 or x1 > cols or y1 > rows:
            print(f'{png.name}: patch {p["name"]} is off the image, left out')
            return None
        block = image[y0:y1, x0:x1].reshape(-1, 3)
        ours.append(np.median(block, axis=0))
        clipped.append(float((block >= 254.5 / 255).any(axis=1).mean()))
        luma = block @ XYZ[1]
        spread.append(float((np.percentile(luma, 90) - np.percentile(luma, 10)) / max(np.median(luma), 0.02)))
    ours = np.array(ours)
    # An evenly lit chart: no patch varies by more than `UNEVEN` across itself (dappled shade, a leaf in front of
    # it), and the neutrals fall from white to black.
    ramp = ours[list(NEUTRALS)] @ XYZ[1]
    uneven = [p['name'] for p, s in zip(chart['patches'], spread) if s > UNEVEN]
    if np.any(np.diff(ramp) >= 0):
        uneven.append('neutral ramp out of order')
    reference = np.array([p['srgb'] for p in chart['patches']]) / 255
    names = [p['name'] for p in chart['patches']]
    # The chart exposed to our grey card: its linear light scaled so neutral 5's luminance matches ours.
    luminance = lambda s: decode(s) @ XYZ[1]
    k = luminance(ours[21:22])[0] / luminance(reference[21:22])[0]
    exposed = encode(decode(reference) * k)
    lab_ours, lab_ref, lab_exposed = lab(ours), lab(reference), lab(exposed)
    matched = lab_ours.copy()
    matched[:, 0] = lab_exposed[:, 0]
    chroma = lambda l: np.hypot(l[:, 1], l[:, 2])
    hue = lambda l: np.degrees(np.arctan2(l[:, 2], l[:, 1]))
    c = list(COLOURS)
    stops = np.log2(decode(reference[N8, 0]) / decode(reference[N35, 0]))
    return {
        'png': png, 'facing': chart['facing'], 'names': names, 'ours': ours, 'exposed': exposed,
        'ramp_luma': np.round(ours[list(NEUTRALS)] @ XYZ[1] * 255).astype(int),
        'grey_stops': float(np.log2(k)),
        'cast': lab_ours[21, 1:],
        'contrast': float((lab_ours[N8, 0] - lab_ours[N35, 0]) / stops),
        'contrast_chart': float((lab_ref[N8, 0] - lab_ref[N35, 0]) / stops),
        'chroma': chroma(lab_ours[c]) / np.maximum(chroma(lab_exposed[c]), 1e-6),
        'hue': (hue(lab_ours[c]) - hue(lab_exposed[c]) + 180) % 360 - 180,
        'de': de2000(lab_exposed[c], lab_ours[c]),
        'de_matched': de2000(lab_exposed[c], matched[c]),
        'clipped': clipped,
        'uneven': uneven,
    }


def report(m):
    ramp = ' '.join(f'{v:3d}' for v in m['ramp_luma'])
    print(f"{m['png'].name} (chart facing {m['facing']})")
    print(f"  neutrals white..black (luma) {ramp}   chart 243 200 160 122  85  52")
    print(f"  grey card: {m['ramp_luma'][3]}/255, {m['grey_stops']:+.2f} stops from the chart shown as is; "
          f"cast a* {m['cast'][0]:+.1f} b* {m['cast'][1]:+.1f}")
    print(f"  contrast {m['contrast']:.1f} L*/stop (the chart's {m['contrast_chart']:.1f})")
    print(f"  colour vs the chart at our grey: chroma x{m['chroma'].mean():.2f} "
          f"({m['chroma'].min():.2f}..{m['chroma'].max():.2f}), dE00 {m['de'].mean():.1f} (max {m['de'].max():.1f}), "
          f"lightness matched {m['de_matched'].mean():.1f} (max {m['de_matched'].max():.1f})")
    worst = np.argsort(-m['de_matched'])[:4]
    print('  most changed: ' + ', '.join(
        f"{m['names'][i]} (chroma x{m['chroma'][i]:.2f}, hue {m['hue'][i]:+.0f})" for i in worst))
    clipped = [m['names'][i] for i, share in enumerate(m['clipped']) if share > 0.1]
    if clipped:
        print(f"  clipped: {', '.join(clipped)}")
    if m['uneven']:
        print(f"  UNEVEN, left out of the summary: {', '.join(m['uneven'][:6])}")


def summary(measured):
    even = [m for m in measured if not m['uneven']]
    if len(even) < 2:
        return
    median = lambda f: float(np.median([f(m) for m in even]))
    print(f"summary over {len(even)} evenly lit charts (median): grey card {median(lambda m: m['ramp_luma'][3]):.0f}/255, "
          f"white {median(lambda m: m['ramp_luma'][0]):.0f}, black {median(lambda m: m['ramp_luma'][5]):.0f}; "
          f"contrast {median(lambda m: m['contrast']):.1f} L*/stop (chart {even[0]['contrast_chart']:.1f}); "
          f"chroma x{median(lambda m: m['chroma'].mean()):.2f}; "
          f"lightness-matched dE00 {median(lambda m: m['de_matched'].mean()):.1f}; "
          f"cast b* {median(lambda m: m['cast'][1]):+.1f}")


def sheet(measured, out):
    side, pad, label = 48, 6, 18
    width = 6 * (side + pad) + pad
    height = len(measured) * (4 * (side + pad) + pad + label)
    img = Image.new('RGB', (width, height), (40, 40, 40))
    draw = ImageDraw.Draw(img)
    for s, m in enumerate(measured):
        top = s * (4 * (side + pad) + pad + label)
        draw.text((pad, top + 3), f"{m['png'].stem} ({m['facing']})", fill=(220, 220, 220))
        for k in range(24):
            x, y = pad + (k % 6) * (side + pad), top + label + pad + (k // 6) * (side + pad)
            left = tuple(int(v) for v in np.round(m['exposed'][k] * 255))
            right = tuple(int(v) for v in np.round(m['ours'][k] * 255))
            draw.rectangle([x, y, x + side // 2 - 1, y + side - 1], fill=left)
            draw.rectangle([x + side // 2, y, x + side - 1, y + side - 1], fill=right)
    img.save(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('shots', nargs='+', type=Path, help='screenshots, or folders of them')
    ap.add_argument('--sheet', type=Path, help='write the patch comparison sheet here')
    args = ap.parse_args()
    pngs = []
    for path in args.shots:
        if path.is_dir():
            pngs += sorted(p for p in path.glob('*.png') if p.with_suffix('.chart.json').exists())
        else:
            pngs.append(path)
    if not pngs:
        sys.exit('no screenshot with a .chart.json')
    measured = [m for m in map(measure, pngs) if m]
    for m in measured:
        report(m)
    summary(measured)
    if args.sheet:
        sheet(measured, args.sheet)
        print(f'sheet: {args.sheet}')


if __name__ == '__main__':
    main()
