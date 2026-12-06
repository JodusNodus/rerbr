#!/usr/bin/env python3
"""Build the built-in co-driver pack: Kokoro's bm_daniel voice, rendered offline into the Pacenote pack layout.

Inputs: calls.tsv (call name, id, link, phrase) and the range set below. One clip per distinct phrase:
Kokoro-82M (Apache-2.0) voice bm_daniel at speed 1.45, the phrase without punctuation (with "." or "!" Kokoro
releases a final consonant into an extra vowel: "jump" becomes "jumper"); the creaky voice Kokoro ends words
with (an octave drop) faded down (WORLD's F0, pyworld). With --check each clip is transcribed (faster-whisper
small.en) and a slower take (1.35, 1.25) replaces one that does not say its phrase; the ones no take fixes are
listed. Then the radio
chain (pitch +7 %, 4:1 compression, 300 Hz-3.4 kHz band) and a level of -16 dBFS RMS, peaks under -1 dBFS;
mono Vorbis OGG. The pack's ini files are written from the same table. A clip already in --out is kept (Kokoro is
deterministic, and a re-render can pick another take for a few clips), so a new style renders only its new phrases;
--fresh renders everything again.

No call says another's words except the twins below (`TWINS`): the plugin's own pack plays one clip for each
pair, the not-in-use and no-link variants of a call, so the same words are the community's. The build stops on any
other repeated phrase in a style.

Call styles: calls.tsv holds the default style's phrases (Rbr.ini). The calls that name a corner grade (corners, their
plus and minus, "tightens to", "to", the scale grades; `GRADE`) are restyled for the others: the grade words and
the direction's place, each style its own call names (`<tag>_<name>`, so its texts in strings.ini stay its own), its
own `config/pacenotes/<style>.ini` and `packages/<style>.ini`; everything else is shared. The style files carry the
Pacenote plugin's names, which the launcher labels. The TTS model and tools are dev tools:
never shipped or linked; only the rendered clips are.

Setup (throwaway venv, never inside the repo):
    python3 -m venv /tmp/kokoro/venv && /tmp/kokoro/venv/bin/pip install kokoro-onnx soundfile pyworld \
        "setuptools<81" faster-whisper
    # model files: https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0
    #   kokoro-v1.0.onnx, voices-v1.0.bin

Usage:
    /tmp/kokoro/venv/bin/python scripts/codriver-tts/build_pack.py --models /tmp/kokoro/models \\
        --out crates/rbr-sound/sounds/codriver --check
Needs ffmpeg (rubberband, acompressor, libvorbis). Re-running gives the same clips (Kokoro is deterministic).
"""

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
VOICE, VOICE_DIR, SPEEDS = "bm_daniel", "kokoro-daniel", (1.45, 1.35, 1.25)
# Whisper's context for the check: the pace-note words it otherwise hears as names ("Titans" for "tightens").
PROMPT = "Rally pace notes: hairpin, flat, tightens, opens, crest, jump, care, caution, keep left, don't cut, bad, square, kay."
CHAIN = (
    "rubberband=pitch=1.07,acompressor=threshold=-20dB:ratio=4:attack=2:release=60:makeup=4,"
    "highpass=f=300,lowpass=f=3400"
)
RMS_DB, PEAK_DB = -16.0, -1.0
# Distances, metres: tens to two hundred, then fifties to five hundred, then hundreds to a thousand.
RANGES = [*range(30, 201, 10), 250, 300, 350, 400, 450, 500, 600, 700, 800, 900, 1000]
# Not Pacenote calls: the countdown's numbers and the damage calls the game says itself (1.02's `NUMBER::NUMBERS`
# and `Audio\Speech\Broken\Eng`), voiced by the pack's clips when the install's `audio.dat` is absent
# (`rbr_sound::data::CoDriverBank::builtin`, which names these files). Rendered with the calls, in no ini file.
EXTRAS = [
    "One", "Two", "Three",
    "The battery's flat", "Steering's broken", "Engine problem", "We've lost the brakes", "Water temperature's high",
    "Suspension's broken", "We've got a fire", "Gearbox is broken",
]
# The grade words of the default (ascending, one tightest) phrases, and what each style says in their place. The
# words style is the one Janne Laahanen's Descriptive installs say (Hairpin, Bad, Square, K, Medium, Fast, Easy, Flat).
ASCENDING = {}
DESCENDING = {
    "one": "six", "two": "five", "three": "four", "four": "three", "five": "two", "six": "one",
}
WORDS = {
    "one": "bad", "two": "square", "three": "k", "four": "medium", "five": "fast", "six": "easy",
}
# File name -> (call name tag, grade words, direction first). Rbr.ini is the default and keeps its names.
STYLES = {
    "Rbr.ini": ("", ASCENDING, False),
    "Numeric-Swapped.ini": ("NS", ASCENDING, True),
    "Numeric-Descending.ini": ("ND", DESCENDING, False),
    "Numeric-Descending-Swapped.ini": ("NDS", DESCENDING, True),
    "Descriptive.ini": ("DE", WORDS, False),
}
# A call that says a corner grade: optional "Tightens to"/"To", the grade (a half step is "<grade> plus", the plugin's
# `3 Left+`), optional direction.
GRADE = re.compile(
    r"^(?:(Tightens to|To) )?(Flat|(?:Hairpin|One|Two|Three|Four|Five|Six)(?: plus)?)(?: (left|right))?$",
    re.I,
)
# Calls that say the same words as each other in every community pack (one clip, or the same text, for all of them).
TWINS = [
    {"CARE", "CARE_NOLINK"}, {"CAUTION", "CAUTION_NOLINK"}, {"OVERCREST", "OVERCREST_NOLINK"},
    {"CREST", "NIU_BROW"}, {"SMALL_CREST", "NIU_SMALL_CREST_FABZ"}, {"BRAKE_AND", "NIU_BRAKE_JATKUU"},
    {"L_FOOT_BRAKING", "NIU_DAB"}, {"DIP", "NIU_COMPRESSION"}, {"DROPS", "NIU_STEEP_DROP"},
    {"FENCE_IN", "NIU_BARRIER_IN"}, {"FENCE_OUT", "NIU_BARRIER_OUT"}, {"FLATOUT", "FLAT_SCALE"},
    {"ICY", "NIU_ICE"}, {"INSIDE", "NIU_IN"}, {"LATE", "NIU_LOIVA_ALKU"}, {"NIU_EXACT", "PRECISE", "NIU_WATCH"},
    # The words style's own grade words are also driving calls (Janne Laahanen's Descriptive installs say them alike).
    {"EASY", "EASY_SCALE"}, {"FAST", "FAST_SCALE"}, {"BAD", "SLOW_SCALE"},
    {"NIU_POST", "DONTBLOCK"}, {"20", "DIST21"}, {"NIU_LONGLONG", "VERY_LONG"}, {"NIU_WATER", "NIU_PUDDLE"},
]
ONES = "zero one two three four five six seven eight nine".split()
TENS = "_ ten twenty thirty forty fifty sixty seventy eighty ninety".split()


def spoken(metres):
    """How a co-driver says a distance: "forty", "one hundred", "one-fifty", "two hundred", "one thousand"."""
    if metres == 1000:
        return "One thousand"
    hundreds, rest = divmod(metres, 100)
    if hundreds == 0:
        return TENS[rest // 10].capitalize()
    if rest == 0:
        return f"{ONES[hundreds].capitalize()} hundred"
    return f"{ONES[hundreds].capitalize()}-{TENS[rest // 10]}"


def slug(phrase):
    return re.sub(r"[^a-z0-9]+", "_", phrase.lower().replace("'", "")).strip("_")


def read_calls(path):
    calls = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        name, ident, link, phrase = line.split("\t")
        calls.append((name, ident, link, phrase))
    return calls


def restyle(name, phrase, tag, words, first):
    """The call `name` saying `phrase` in the default style, as another style says it: (name, phrase). None when it
    names no grade (every style shares it) or is the "flat out" call, which is no grade."""
    match = GRADE.match(phrase)
    if not match or name == "FLATOUT":
        return None
    prefix, grade, side = match.groups()
    grade, plus = grade.lower().removesuffix(" plus"), grade.lower().endswith(" plus")
    grade = words.get(grade, grade) + (" plus" if plus else "")
    if prefix:
        text = f"{prefix} {grade}"
    elif side:
        text = f"{side.capitalize()} {grade}" if first else f"{grade.capitalize()} {side.lower()}"
    else:
        text = grade.capitalize()
    return (f"{tag}_{name}" if tag else name), text


def defry(x, sr):
    """Fade the creaky end of a word: voiced frames in the last half below 0.8x the word's median F0."""
    import numpy as np
    import pyworld as pw

    x = x.astype(np.float64)
    f0, t = pw.harvest(x, sr, f0_floor=55, f0_ceil=400, frame_period=5.0)
    v = np.where(f0 > 0)[0]
    g = np.ones(len(f0))
    if len(v) >= 6:
        a, b = v[0], v[-1]
        mid = np.median(f0[v[v < a + 0.6 * (b - a)]])
        g[[i for i in v if i >= a + 0.5 * (b - a) and f0[i] < 0.8 * mid]] = 0.15
    g = np.convolve(np.pad(g, 2, mode="edge"), np.ones(5) / 5, mode="valid")
    y = x * np.interp(np.arange(len(x)), t * sr, g)
    loud = np.where(np.abs(y) > np.abs(y).max() * 0.02)[0]
    return y[max(0, loud[0] - int(0.005 * sr)) : loud[-1] + int(0.02 * sr)]


class Checker:
    """Whether a clip says its phrase, by faster-whisper's transcript (numbers as digits or words)."""

    WORDS = {w: str(n) for n, w in enumerate(ONES)} | {"to": "2", "too": "2", "for": "4"}

    def __init__(self):
        from faster_whisper import WhisperModel

        self.model = WhisperModel("small.en", device="cpu", compute_type="int8")

    def norm(self, text):
        text = re.sub(r"[^a-z0-9 ]", " ", text.lower().replace("-", " ").replace("'", ""))
        return [self.WORDS.get(w, w) for w in text.split()]

    def says(self, samples, sr, phrase, metres=None):
        import numpy as np

        pcm = np.interp(np.arange(0, len(samples), sr / 16000), np.arange(len(samples)), samples).astype(np.float32)
        pad = np.zeros(8000, np.float32)
        segments, _ = self.model.transcribe(
            np.concatenate([pad, pcm, pad]), beam_size=5, language="en", initial_prompt=PROMPT
        )
        heard = self.norm(" ".join(s.text for s in segments))
        return heard == self.norm(phrase) or (metres is not None and heard == [str(metres)]), " ".join(heard)


def take(kokoro, phrase, speed):
    samples, sr = kokoro.create(phrase, voice=VOICE, speed=speed, lang="en-gb")
    return defry(samples, sr), sr


def render(kokoro, checker, phrase, metres, ogg):
    """Renders `phrase` to `ogg`; with a checker, the first take that says it. Returns what was heard if none did."""
    import numpy as np
    import soundfile as sf

    samples, sr = take(kokoro, phrase, SPEEDS[0])
    failed = None
    if checker:
        for speed in SPEEDS:
            candidate, sr = take(kokoro, phrase, speed)
            ok, heard = checker.says(candidate, sr, phrase, metres)
            if ok:
                samples, failed = candidate, None
                break
            failed = failed or heard
    with tempfile.TemporaryDirectory() as tmp:
        raw, chained = Path(tmp) / "raw.wav", Path(tmp) / "chained.wav"
        sf.write(raw, samples, sr)
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", raw, "-af", CHAIN, chained], check=True)
        y, sr = sf.read(chained)
        rms = np.sqrt(np.mean(y**2))
        y = y * (10 ** (RMS_DB / 20) / max(rms, 1e-9))
        y = y * min(1.0, 10 ** (PEAK_DB / 20) / max(np.abs(y).max(), 1e-9))
        sf.write(raw, y, sr, subtype="PCM_16")
        subprocess.run(
            ["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", raw, "-c:a", "libvorbis", "-q:a", "4", ogg], check=True
        )
    return failed


def pacenote(name, ident, link, clip):
    lines = [f"[PACENOTE::{name}]"]
    if ident:
        lines.append(f"id={ident}")
    lines += ["Sounds=1", f"Snd0={clip}"]
    if link:
        lines.append(f"link={link}")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--models", required=True, type=Path, help="folder with kokoro-v1.0.onnx, voices-v1.0.bin")
    parser.add_argument("--out", required=True, type=Path, help="the pack's folder (config and texts replaced, clips kept)")
    parser.add_argument("--fresh", action="store_true", help="render every clip again (default: keep the ones in --out)")
    parser.add_argument("--check", action="store_true", help="transcribe each clip; retry slower takes")
    args = parser.parse_args()
    warnings.filterwarnings("ignore")
    from kokoro_onnx import Kokoro

    kokoro = Kokoro(str(args.models / "kokoro-v1.0.onnx"), str(args.models / "voices-v1.0.bin"))
    calls = read_calls(HERE / "calls.tsv")
    shared = [c for c in calls if restyle(c[0], c[3], "", {}, False) is None]
    styled = {}  # style file -> its grade calls
    for file, (tag, words, first) in STYLES.items():
        styled[file] = [
            (name, ident, link, phrase)
            for n, ident, link, base in calls
            if (hit := restyle(n, base, tag, words, first))
            for name, phrase in [hit]
        ]
    for file, rows in styled.items():
        tag = STYLES[file][0]
        said = {}
        for name, _, _, phrase in shared + rows:
            said.setdefault(phrase.lower(), set()).add(name.removeprefix(f"{tag}_") if tag else name)
        aliased = [(p, n) for p, n in said.items() if len(n) > 1 and n not in TWINS]
        if aliased:
            sys.exit(f"{file}: calls saying another's words: {aliased}")
    every = shared + [c for rows in styled.values() for c in rows]
    phrases = {phrase: None for *_, phrase in every} | {p: None for p in EXTRAS} | {spoken(m): m for m in RANGES}
    checker = Checker() if args.check else None
    sounds = args.out / "sounds" / VOICE_DIR
    for part in ("config", "language"):
        shutil.rmtree(args.out / part, ignore_errors=True)
    if args.fresh:
        shutil.rmtree(sounds, ignore_errors=True)
    sounds.mkdir(parents=True, exist_ok=True)
    for old in sounds.glob("*.ogg"):  # a phrase no call says any more
        if old.stem not in {slug(p) for p in phrases}:
            old.unlink()
    unheard = []
    todo = [(p, m) for p, m in sorted(phrases.items()) if not (sounds / f"{slug(p)}.ogg").exists()]
    for k, (phrase, metres) in enumerate(todo):
        heard = render(kokoro, checker, phrase, metres, sounds / f"{slug(phrase)}.ogg")
        if heard is not None:
            unheard.append(f"{phrase} (heard: {heard})")
        print(f"{k + 1}/{len(todo)} {phrase}" + (f"  UNHEARD: {heard}" if heard is not None else ""), file=sys.stderr)
    print(f"{len(todo)} clips rendered, {len(phrases) - len(todo)} kept", file=sys.stderr)
    if unheard:
        print(f"{len(unheard)} clips no take says as written:\n  " + "\n  ".join(unheard), file=sys.stderr)

    header = (
        "; Built-in co-driver: Kokoro-82M (Apache-2.0) voice bm_daniel, rendered by\n"
        "; scripts/codriver-tts/build_pack.py from scripts/codriver-tts/calls.tsv. Generated: edit the table.\n"
    )
    (args.out / "PaceNote.ini").write_text(
        header
        + f"[SETTINGS]\nsounds={VOICE_DIR}\nlanguage=english\n\n"
        + "[CREDITS]\nvoice=Kokoro-82M by hexgrad, voice bm_daniel\n"
        + "source=https://huggingface.co/hexgrad/Kokoro-82M\nlicense=Apache-2.0\n"
    )
    styles = args.out / "config" / "pacenotes"
    (styles / "packages").mkdir(parents=True)
    body = "\n\n".join(pacenote(n, i, l, f"{slug(p)}.ogg") for n, i, l, p in shared)
    (styles / "packages" / "calls.ini").write_text(header + "\n" + body + "\n")
    for file, rows in styled.items():
        body = "\n\n".join(pacenote(n, i, l, f"{slug(p)}.ogg") for n, i, l, p in rows)
        (styles / "packages" / file).write_text(header + "\n" + body + "\n")
        (styles / file).write_text(
            header + f"\n[PACKAGE::CALLS]\nfile=packages/calls.ini\n\n[PACKAGE::GRADES]\nfile=packages/{file}\n"
        )
    ranges = args.out / "config" / "ranges"
    (ranges / "packages").mkdir(parents=True)
    (ranges / "Rbr.ini").write_text(header + "\n[PACKAGE::RANGES]\nfile=packages/ranges.ini\n")
    body = "\n\n".join(f"[RANGE::{m}]\nSounds=1\nSnd0={slug(spoken(m))}.ogg" for m in RANGES)
    (ranges / "packages" / "ranges.ini").write_text(header + "\n" + body + "\n")
    strings = args.out / "language" / "english" / "calls"
    strings.mkdir(parents=True)
    body = "\n".join(f"{n}={p}" for n, _, _, p in every)
    (strings / "strings.ini").write_text(header + "\n[STRINGS]\n" + body + "\n")


if __name__ == "__main__":
    main()
