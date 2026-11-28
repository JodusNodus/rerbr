#!/usr/bin/env python3
"""Frames of a local reference video at given distances, through its alignment file.

    scripts/video-frames.py ALIGNMENT.json OUT_DIR DISTANCE_M... [--step M --to M]

Writes OUT_DIR/sNNNNN.jpg (name = the alignment's distance unit: driveline s with alignment-dl.json,
route metres with alignment.json; use the dl file for sweep/sheet work). Needs ffmpeg; the video sits
next to the alignment file. Accurate seek (-ss after -i). Local data only.
"""
import argparse, json, subprocess
from pathlib import Path
from bisect import bisect_left


def time_at(m, s):
    """Video time for route distance s on the monotone map [[t, s], ...] (first time it reaches s)."""
    i = max(1, min(bisect_left([p[1] for p in m], s), len(m) - 1))
    (t0, s0), (t1, s1) = m[i - 1], m[i]
    return t0 if s1 == s0 else t0 + (t1 - t0) * (s - s0) / (s1 - s0)


ap = argparse.ArgumentParser()
ap.add_argument("alignment"); ap.add_argument("out"); ap.add_argument("distances", nargs="*", type=float)
ap.add_argument("--step", type=float); ap.add_argument("--to", type=float, default=13620)
a = ap.parse_args()
al = json.load(open(a.alignment))
ds = list(a.distances) + (list(range(0, int(a.to) + 1, int(a.step))) if a.step else [])
Path(a.out).mkdir(parents=True, exist_ok=True)
video = Path(a.alignment).with_name(al["video"])
for d in ds:
    out = Path(a.out) / f"s{int(d):05d}.jpg"
    subprocess.run(["ffmpeg", "-v", "error", "-i", str(video),
                    "-ss", f"{time_at(al['map'], d):.2f}",
                    "-frames:v", "1", "-q:v", "3", "-y", str(out)], check=True)
