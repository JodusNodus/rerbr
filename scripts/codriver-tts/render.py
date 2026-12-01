#!/usr/bin/env python3
"""Render the TTS co-driver vocabulary (phase 5b research) to pack-layout OGGs.

Reads scripts/codriver-tts/vocabulary.tsv (key, phrase) and synthesises one
clip per row with an offline Piper voice (the TTS engine is a dev tool only:
never shipped or linked). Output is the Pacenote pack layout, one folder per
voice: <out>/<voice-id>/<key>.wav (22050 Hz mono, the voice's native rate),
with --ogg also <key>.ogg (Vorbis). Nothing here replaces the built-in pack or touches the launcher.

Setup (throwaway venv, never inside the repo):
    python3 -m venv /tmp/tts-venv && /tmp/tts-venv/bin/pip install "piper-tts>=1.2"

    # voice models (examples; see README.md for the licence table):
    # https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/bryce/medium/en_US-bryce-medium.onnx
    # plus the matching .onnx.json config beside it.

Usage:
    python3 scripts/codriver-tts/render.py --model /tmp/tts-venv/voices/en_US-bryce-medium.onnx \\
        --voice bryce --out /tmp/pack-build --keys-file scripts/codriver-tts/demo.txt
    python3 scripts/codriver-tts/render.py --model ... --voice bryce --out /tmp/pack-build --all
    python3 scripts/codriver-tts/render.py --model ... --voice bryce --out /tmp/pack-build \\
        --keys-file scripts/codriver-tts/demo.txt --concat /tmp/codriver-tts/bryce-demo.wav

Options: --length-scale (default 0.85, brisk co-driver delivery), --noise-scale
and --noise-w (the voice card's defaults when omitted), --ogg (also write OGG
via ffmpeg next to each WAV), --radio (light band-pass demo variant via
ffmpeg: highpass 300 Hz, lowpass 3.4 kHz, gentle compression).
"""

import argparse
import re
import struct
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
VOCABULARY = HERE / "vocabulary.tsv"

DEMO_GAP_S = 0.3


def read_vocabulary(path):
    """(key, phrase) rows of vocabulary.tsv, in file (usage-ranked) order."""
    rows = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            key, phrase = line.split("\t")[:2]
            rows.append((key, phrase))
    return rows


def synthesize(voice, text, length_scale, noise_scale, noise_w):
    from piper.config import SynthesisConfig

    config = SynthesisConfig(
        length_scale=length_scale, noise_scale=noise_scale, noise_w_scale=noise_w
    )
    pcm = bytearray()
    for chunk in voice.synthesize(text, config):
        pcm += chunk.audio_int16_bytes
    return voice.config.sample_rate, bytes(pcm)


def trim_silence(rate, pcm, threshold_db=-50.0, edge_ms=20.0):
    """Cut leading/trailing near-silence; keep a short edge so clips join cleanly."""
    ns = len(pcm) // 2
    if ns == 0:
        return pcm
    samples = struct.unpack(f"<{ns}h", pcm)
    limit = int(32768 * 10 ** (threshold_db / 20.0))
    start, end = 0, ns
    while start < end and abs(samples[start]) < limit:
        start += 1
    while end > start and abs(samples[end - 1]) < limit:
        end -= 1
    edge = int(rate * edge_ms / 1000.0)
    start = max(0, start - edge)
    end = min(ns, end + edge)
    return struct.pack(f"<{end - start}h", *samples[start:end])


def write_wav(path, rate, pcm):
    import wave

    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(pcm)


def to_ogg(wav_path, ogg_path):
    subprocess.run(
        [
            "ffmpeg", "-nostdin", "-v", "error", "-y",
            "-i", str(wav_path), "-c:a", "libvorbis", "-q:a", "4", str(ogg_path),
        ],
        check=True,
    )


def radio_filter(wav_path, out_path):
    subprocess.run(
        [
            "ffmpeg", "-nostdin", "-v", "error", "-y",
            "-i", str(wav_path),
            "-af", "highpass=f=300,lowpass=f=3400,acompressor=threshold=-18dB:ratio=2:attack=5:release=50",
            str(out_path),
        ],
        check=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--model", required=True, help=".onnx voice model (.onnx.json beside it)")
    parser.add_argument("--voice", required=True, help="voice id: names the output folder")
    parser.add_argument("--out", required=True, help="pack-layout root: <out>/<voice>/*.wav")
    parser.add_argument("--keys-file", help="render only these keys, in file order (e.g. demo.txt)")
    parser.add_argument("--all", action="store_true", help="render the whole vocabulary")
    parser.add_argument("--length-scale", type=float, default=0.85)
    parser.add_argument("--noise-scale", type=float, default=None)
    parser.add_argument("--noise-w", type=float, default=None)
    parser.add_argument("--ogg", action="store_true", help="also encode OGGs (needs ffmpeg)")
    parser.add_argument("--radio", action="store_true", help="also write *-radio.wav (needs ffmpeg)")
    parser.add_argument("--concat", help="concatenate the rendered keys here with 0.3 s gaps")
    args = parser.parse_args()

    if not args.keys_file and not args.all:
        parser.error("give --keys-file or --all")

    from piper import PiperVoice

    vocab = read_vocabulary(VOCABULARY)
    wanted = None
    if args.keys_file:
        wanted = [l.strip() for l in open(args.keys_file, encoding="utf-8")
                  if l.strip() and not l.strip().startswith("#")]
        known = {k for k, _ in vocab}
        missing = [k for k in wanted if k not in known]
        if missing:
            sys.exit(f"unknown keys (not in vocabulary.tsv): {missing}")
        vocab = [(k, p) for k, p in vocab if k in set(wanted)]
        vocab.sort(key=lambda kv: wanted.index(kv[0]))

    voice = PiperVoice.load(args.model)
    out_dir = Path(args.out) / re.sub(r"[^a-z0-9_.-]+", "_", args.voice.lower())
    out_dir.mkdir(parents=True, exist_ok=True)

    rendered = []
    for key, phrase in vocab:
        rate, pcm = synthesize(voice, phrase + ".", args.length_scale,
                               args.noise_scale, args.noise_w)
        pcm = trim_silence(rate, pcm)
        wav = out_dir / f"{key}.wav"
        write_wav(wav, rate, pcm)
        if args.ogg:
            to_ogg(wav, out_dir / f"{key}.ogg")
        if args.radio:
            radio_filter(wav, out_dir / f"{key}-radio.wav")
        rendered.append((key, rate, pcm))

    if args.concat:
        rate = voice.config.sample_rate
        gap = b"\x00" * int(rate * DEMO_GAP_S) * 2
        demo = gap.join(pcm for _, _, pcm in rendered)
        write_wav(args.concat, rate, demo)

    seconds = sum(len(p) / 2 / voice.config.sample_rate for _, _, p in rendered)
    print(f"{args.voice}: {len(rendered)} clips, {seconds:.1f} s audio -> {out_dir}")


if __name__ == "__main__":
    main()
