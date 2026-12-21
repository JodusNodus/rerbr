#!/usr/bin/env python3
"""Frame statistics of render-shots folders, for the tone operator's targets (`notes/renderer.md` "Colour chart"):

    python3 -I scripts/tone-stats.py DIR [DIR ...] [--only NAME,NAME] [--clip NAME,NAME]

Per shot and folder: the lower 60 % of the frame's L* percentiles (5, 25, 50, 75, 95), its mid-tone chroma (C*ab of
the pixels with L* 30 to 70: median and 90th percentile), the share of pixels with one channel at 250 or more and with
two or more, the mean L* of the saturated highlights (whole frame, C*ab over the frame's own 90th percentile and L*
over 70), and the luma 5th/50th/95th. Then the medians over the shots, each folder against the first (the baseline):
the percentile differences, the mid-tone chroma ratio. `--clip` names the shots the clipping shares are reported for
separately (the pale-sky ones)."""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

XYZ = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
WHITE = XYZ.sum(axis=1)


def lab(srgb):
    v = srgb / 255.0
    lin = np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)
    x = lin @ XYZ.T / WHITE
    f = np.where(x > (6 / 29) ** 3, np.cbrt(x), x / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def stats(png):
    im = np.asarray(Image.open(png).convert('RGB'), dtype=np.float64)
    h = im.shape[0]
    low = lab(im[int(h * 0.4):].reshape(-1, 3))
    chroma = np.hypot(low[:, 1], low[:, 2])
    mid = (low[:, 0] >= 30) & (low[:, 0] <= 70)
    whole = lab(im.reshape(-1, 3))
    wc = np.hypot(whole[:, 1], whole[:, 2])
    hot = (wc > np.percentile(wc, 90)) & (whole[:, 0] > 70)
    channels = (im >= 250).sum(-1)
    luma = (im @ np.array([0.2126, 0.7152, 0.0722])).ravel()
    return dict(L=np.percentile(low[:, 0], [5, 25, 50, 75, 95]),
                c50=float(np.median(chroma[mid])) if mid.any() else 0.0,
                c90=float(np.percentile(chroma[mid], 90)) if mid.any() else 0.0,
                one=float((channels >= 1).mean()) * 100, two=float((channels >= 2).mean()) * 100,
                hot=float(whole[hot, 0].mean()) if hot.any() else float('nan'), luma=np.percentile(luma, [5, 50, 95]))


def main():
    args = sys.argv[1:]
    opts = {a: args[i + 1] for i, a in enumerate(args) if a in ('--only', '--clip')}
    dirs = [Path(a) for i, a in enumerate(args) if not a.startswith('--') and (i == 0 or args[i - 1] not in opts)]
    names = sorted({p.stem for p in dirs[0].glob('*.png') if not p.name.endswith('.chart.png')})
    if '--only' in opts:
        names = [n for n in names if n in opts['--only'].split(',')]
    clip = opts.get('--clip', '').split(',')
    rows = {n: {str(d): stats(d / f'{n}.png') for d in dirs if (d / f'{n}.png').exists()} for n in names}
    for n in names:
        for d, s in rows[n].items():
            print(f"{n:32s} {Path(d).name:11s} L* {' '.join(f'{v:5.1f}' for v in s['L'])}  c {s['c50']:5.1f}/{s['c90']:5.1f}"
                  f"  ch>=250 {s['one']:5.2f}% 2ch {s['two']:5.2f}%  hot L* {s['hot']:5.1f}  luma {' '.join(f'{v:4.0f}' for v in s['luma'])}")
    print('--- medians over the shots common to every folder')
    common = [n for n in names if all(str(d) in rows[n] for d in dirs)]
    base = str(dirs[0])
    for d in map(str, dirs):
        ss = [rows[n][d] for n in common]
        bs = [rows[n][base] for n in common]
        dl = [np.median([s['L'][i] - b['L'][i] for s, b in zip(ss, bs)]) for i in range(5)]
        print(f"{Path(d).name:11s} n={len(common)} L* " + ' '.join(f"{np.median([s['L'][i] for s in ss]):5.1f}" for i in range(5))
              + '  vs base ' + ' '.join(f'{v:+5.2f}' for v in dl)
              + f"  chroma {np.median([s['c50'] for s in ss]):5.2f} (x{np.median([s['c50'] / b['c50'] for s, b in zip(ss, bs) if b['c50']]):.3f})"
              + f"  p90 {np.median([s['c90'] for s in ss]):5.2f}")
    for label, group in (('clip shots', [n for n in common if n in clip]),):
        if group:
            for d in map(str, dirs):
                print(f"{label}: {Path(d).name:11s} " + '  '.join(f"{n}: {rows[n][d]['one']:.2f}% / {rows[n][d]['two']:.2f}% hot {rows[n][d]['hot']:.1f}" for n in group))


if __name__ == '__main__':
    main()
