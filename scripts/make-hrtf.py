#!/usr/bin/env python3
"""Builds the head's filters for the sound's headphone mode (`crates/rbr-sound/src/mixer/stage.rs`) from a SADIE II
SOFA file (https://www.york.ac.uk/sadie-project/database.html, Apache-2.0): `D1_48K_24bit_256tap_FIR_SOFA.sofa`, the
KU 100 dummy head, already diffuse-field equalised.

Usage: make-hrtf.py IN.sofa OUT.bin [--count 1200] [--taps 128]     (needs numpy and h5py)

The directions nearest `--count` points spread evenly over the sphere are kept, each ear's response cut to `--taps`
from the earliest arrival at any ear (so the ears' time difference stays) with a short fade at the end, and all scaled
to a mean power of 1 over the sphere: a sound from everywhere is as loud as in plain stereo.

File, little-endian: "HRIR", u32 rate, u32 taps, u32 count, f32 scale; per direction three f32 (right, up, forward) and
2 x taps i16 (left ear, right ear), a sample being `i16 * scale`.
"""
import argparse
import struct

import h5py
import numpy as np

FADE = 24
LEAD = 4


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("sofa")
    parser.add_argument("out")
    parser.add_argument("--count", type=int, default=1200)
    parser.add_argument("--taps", type=int, default=128)
    args = parser.parse_args()
    with h5py.File(args.sofa, "r") as f:
        ir = np.asarray(f["Data.IR"], dtype=np.float64)
        at = np.radians(np.asarray(f["SourcePosition"])[:, :2])
        rate = int(np.asarray(f["Data.SamplingRate"]).ravel()[0])
        assert np.asarray(f["ReceiverPosition"]).reshape(2, -1)[0, 1] > 0, "the first ear is the left one"
    azimuth, elevation = at.T
    # SOFA: azimuth counter-clockwise from the front. Ours: right, up, forward.
    toward = np.stack(
        [-np.sin(azimuth) * np.cos(elevation), np.sin(elevation), np.cos(azimuth) * np.cos(elevation)], axis=1
    )
    k = np.arange(args.count) + 0.5
    up, turn = 1 - 2 * k / args.count, np.pi * (1 + 5**0.5) * k
    ring = np.sqrt(1 - up**2)
    even = np.stack([ring * np.cos(turn), up, ring * np.sin(turn)], axis=1)
    keep = np.unique(np.argmax(even @ toward.T, axis=1))
    # The first arrival at either ear: the first sample at a tenth of the response's peak.
    peak = np.abs(ir).max(axis=2, keepdims=True)
    start = max(int(np.argmax(np.abs(ir) > 0.1 * peak, axis=2).min()) - LEAD, 0)
    full = ir[keep]
    cut = full[:, :, start : start + args.taps].copy()
    cut[:, :, -FADE:] *= np.cos(np.linspace(0, np.pi / 2, FADE)) ** 2
    cut /= np.sqrt((cut**2).sum(axis=2).mean())
    scale = np.abs(cut).max() / 32767
    with open(args.out, "wb") as out:
        out.write(b"HRIR" + struct.pack("<IIIf", rate, args.taps, len(keep), scale))
        for direction, ears in zip(toward[keep], cut):
            out.write(direction.astype("<f4").tobytes() + np.round(ears / scale).astype("<i2").tobytes())

    # What the cut costs against the whole response, by band, dB.
    whole = full / np.sqrt((full**2).sum(axis=2).mean())
    a, b = (np.abs(np.fft.rfft(x, 4096, axis=2)) for x in (whole, cut))
    hz = np.fft.rfftfreq(4096, 1 / rate)
    print(f"{len(keep)} directions, start {start}, {args.taps} taps at {rate} Hz")
    nearest = np.degrees(np.arccos(np.clip((even @ toward[keep].T).max(axis=1), -1, 1)))
    print(f"from any direction to a kept one: {np.median(nearest):.1f} deg median, {nearest.max():.1f} most")
    for lo, hi in [(60, 120), (120, 300), (300, 1000), (1000, 4000), (4000, 16000)]:
        band = (hz >= lo) & (hz < hi)
        error = 20 * np.log10(b[:, :, band] / a[:, :, band])
        print(f"{lo}-{hi} Hz: {np.sqrt((error**2).mean()):.2f} dB rms")


if __name__ == "__main__":
    main()
