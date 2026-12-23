#!/usr/bin/env python3
"""The listening page: 1.02's sounds against ours, measured, with comments, served locally.

    scripts/sound-listen.py DIR [--host ADDR] [--port N] [--no-serve] [--table] [--report]

DIR is `cargo run --release -p rbr-sound --example listen -- DIR` (scripts/sound-listen.sh does both). Writes
DIR/index.html from DIR/manifest.tsv, the WAVs and scripts/sound-listen-notes.tsv (the comments), then serves DIR on
ADDR (default 127.0.0.1; an address of another interface, or 0.0.0.0, shows the install's samples to that network: no login). The measurements are on the WAVs: level (RMS, the loudest 50 ms, the peak), length, spectral centroid, the
dominant pitch of a tonal sound and the octave bands' shares of the energy; a flag says where ours is far from 1.02's.
Nobody's ears are in them: a voice the notes do not say was listened to stays "not judged by ear".

Your labels: each voice (the engine: each default bank) takes one of perfect (replace the sound for everyone), ok (not
yet) or bad (needs a new sound). The page saves them to DIR/labels.json through the server, with a hash of the sound
they were given for, so a label on a sound that has changed since shows as old and counts as none. `--report` lists
them by label.
"""

import argparse
import csv
import datetime
import functools
import hashlib
import html
import http.server
import json
import math
import re
import sys
import threading
import wave
from collections import defaultdict
from pathlib import Path

import numpy as np

NOTES = Path(__file__).with_name("sound-listen-notes.tsv")
BANDS = [31.5 * 2**k for k in range(10)]  # octave centres, 31.5 Hz to 16 kHz
STATUS = {
    "off": "not right yet",
    "weak": "works, known weakness",
    "kept": "kept by ear",
    "unjudged": "not judged by ear",
}
LABELS = {"perfect": "replace the sound for everyone", "ok": "not yet", "bad": "needs a new sound"}
# The engine's scenes in the order the page lists them, and the banks: the install's .eng first.
SCENES = [
    ("inside-sweep", "In the car, idle to 8000 rpm and back"),
    ("outside-sweep", "Outside, idle to 8000 rpm and back"),
    ("inside-lift", "In the car, 7000 rpm then off the throttle"),
    ("outside-lift", "Outside, 7000 rpm then off the throttle"),
]
ENGINES = [
    ("eng", "1.02 .eng"),
    ("i3", "ours i3 turbo"),
    ("i4", "ours i4"),
    ("i4turbo", "ours i4 turbo"),
    ("boxer4", "ours boxer4 turbo"),
    ("i5", "ours i5 turbo"),
    ("i6", "ours i6"),
    ("v8", "ours v8"),
]


def read_wav(path):
    """The samples as floats in -1..1 (stereo mixed down) and the rate."""
    with wave.open(str(path)) as w:
        raw = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").astype(np.float64) / 32768.0
        channels, rate = w.getnchannels(), w.getframerate()
    return raw.reshape(-1, channels).mean(axis=1), rate


def db(x):
    return 20 * math.log10(max(x, 1e-9))


def measure(path):
    """One file's seconds, rate, peak, RMS and loudest 50 ms (dBFS), centroid, dominant pitch and how tonal it is, and
    the octave bands' shares of its energy (dB)."""
    x, rate = read_wav(path)
    if len(x) < 2:
        return None
    window = max(int(rate * 0.05), 1)
    power = x * x
    # A click shorter than the window is spread over it: a short sound's loudness is its energy over ~50 ms.
    loud = np.convolve(np.pad(power, (0, window)), np.ones(window) / window, mode="valid")
    spectrum = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    freq = np.fft.rfftfreq(len(x), 1 / rate)
    total = max(spectrum.sum(), 1e-30)
    bands = [
        10 * math.log10(max(spectrum[(freq >= c / 2**0.5) & (freq < c * 2**0.5)].sum() / total, 1e-12)) for c in BANDS
    ]
    pitch = freq[int(np.argmax(spectrum[1:])) + 1]
    near = (freq > pitch * 0.95) & (freq < pitch * 1.05)
    return {
        "seconds": len(x) / rate,
        "rate": rate,
        "peak": db(np.abs(x).max()),
        "rms": db(math.sqrt(power.mean())),
        "loud": db(math.sqrt(loud.max())),
        "centroid": float((spectrum * freq).sum() / total),
        "pitch": float(pitch),
        "tonal": float(spectrum[near].sum() / total),
        "bands": bands,
    }


def aggregate(measures):
    """A voice's samples as one: the median of each number, the bands averaged as energy shares."""
    measures = [m for m in measures if m]
    if not measures:
        return None
    keys = ("seconds", "peak", "rms", "loud", "centroid", "pitch", "tonal")
    out = {k: float(np.median([m[k] for m in measures])) for k in keys}
    out["rate"] = min(m["rate"] for m in measures)
    shares = np.mean([[10 ** (b / 10) for b in m["bands"]] for m in measures], axis=0)
    out["bands"] = [10 * math.log10(max(s, 1e-12)) for s in shares]
    out["count"] = len(measures)
    return out


def flags(retail, ours):
    """Where ours is far from 1.02's, in words: level, peak, length, pitch, brightness, the worst octave band."""
    out = []
    loop = retail["seconds"] > 2.0 or ours["seconds"] > 2.0
    key = "rms" if loop else "loud"
    d = ours[key] - retail[key]
    if abs(d) >= 3:
        out.append(f"{'louder' if d > 0 else 'quieter'} by {abs(d):.1f} dB ({'RMS' if loop else 'loudest 50 ms'})")
    d = ours["peak"] - retail["peak"]
    if abs(d) >= 4:
        out.append(f"peaks {abs(d):.1f} dB {'over' if d > 0 else 'under'} (1.02 {retail['peak']:.1f}, ours {ours['peak']:.1f} dBFS)")
    ratio = ours["seconds"] / max(retail["seconds"], 1e-6)
    if not 0.5 <= ratio <= 2 and max(retail["seconds"], ours["seconds"]) < 0.9:
        out.append(f"{'longer' if ratio > 1 else 'shorter'} (1.02 {retail['seconds']:.2f} s, ours {ours['seconds']:.2f} s)")
    ratio = ours["pitch"] / max(retail["pitch"], 1)
    if min(retail["tonal"], ours["tonal"]) >= 0.3 and not 0.92 <= ratio <= 1.08:
        out.append(f"pitch 1.02 {retail['pitch']:.0f} Hz, ours {ours['pitch']:.0f} Hz")
    ratio = ours["centroid"] / max(retail["centroid"], 1)
    if not 0.6 <= ratio <= 1.6:
        out.append(
            f"{'brighter' if ratio > 1 else 'duller'} (centroid 1.02 {retail['centroid']:.0f} Hz, ours {ours['centroid']:.0f} Hz)"
        )
    # Bands the lower rate cannot hold, or whose period does not fit the clips, say nothing.
    nyquist = min(retail["rate"], ours["rate"]) / 2
    short = min(retail["seconds"], ours["seconds"])
    worst = max(
        [
            (abs(o - r), c, o - r)
            for c, r, o in zip(BANDS, retail["bands"], ours["bands"])
            if max(r, o) > -30 and c * 2**0.5 <= nyquist and c * short >= 6
        ],
        default=(0, 0, 0),
    )
    if worst[0] >= 9:
        out.append(f"{'more' if worst[2] > 0 else 'less'} energy at {worst[1]:.0f} Hz by {worst[0]:.0f} dB")
    if retail["count"] != ours["count"]:
        out.append(f"samples: 1.02 {retail['count']}, ours {ours['count']}")
    return out


def load(directory):
    """The manifest as {group: {id: {"title", "retail": [(index, file)], "ours": [...]}}}, in its order."""
    groups = defaultdict(dict)
    with open(directory / "manifest.tsv", newline="") as f:
        for group, vid, title, side, index, file in csv.reader(f, delimiter="\t"):
            voice = groups[group].setdefault(vid, {"title": title, "retail": [], "ours": []})
            voice[side].append((index, file))
    return groups


def measure_all(directory, groups):
    """Measures every file (cached in DIR/measures.json by file time): per voice, `<side>_m` the aggregate and
    `<side>_files` the numbers by index."""
    cache_path = directory / "measures.json"
    cache = json.loads(cache_path.read_text()) if cache_path.exists() else {}
    fresh = {}
    for voices in groups.values():
        for voice in voices.values():
            for side in ("retail", "ours"):
                per_file = {}
                for index, file in voice[side]:
                    stamp = (directory / file).stat().st_mtime_ns
                    hit = cache.get(file)
                    m = hit["m"] if hit and hit["stamp"] == stamp else measure(directory / file)
                    fresh[file] = {"stamp": stamp, "m": m}
                    per_file[index] = m
                voice[side + "_files"] = per_file
                voice[side + "_m"] = aggregate(list(per_file.values()))
    cache_path.write_text(json.dumps(fresh))


def read_notes(path=NOTES):
    """The comments: {id: (status, when, comment)}; an id starting `@` is a group's."""
    notes = {}
    with open(path, newline="") as f:
        lines = (line for line in f if line.strip() and not line.startswith("#"))
        for row in csv.reader(lines, delimiter="\t", quoting=csv.QUOTE_NONE):
            if len(row) not in (3, 4):
                raise SystemExit(f"{path}: {row[0]!r}: {len(row)} columns, want id, status, when[, comment]")
            vid, status, when, comment = row + [""] * (4 - len(row))
            if status not in STATUS:
                raise SystemExit(f"{path}: {vid}: status {status!r} is none of {', '.join(STATUS)}")
            notes[vid] = (status, when, comment)
    return notes


def summary(m):
    if not m:
        return "none"
    count = f"{m['count']} × " if m["count"] > 1 else ""
    return (
        f"{count}{m['seconds']:.2f} s, RMS {m['rms']:.1f}, loudest 50 ms {m['loud']:.1f}, peak {m['peak']:.1f} dBFS, "
        f"centroid {m['centroid']:.0f} Hz"
    )


def profile(retail, ours):
    """The octave bands' shares, 1.02's and ours, as a small inline SVG (dB, -60 to 0)."""
    w, h = 280, 56
    x = lambda i: 8 + i * (w - 16) / (len(BANDS) - 1)
    y = lambda v: h - 10 - (max(min(v, 0), -60) + 60) / 60 * (h - 16)
    parts = [f'<svg class="prof" viewBox="0 0 {w} {h}" role="img" aria-label="octave band shares, 1.02 and ours">']
    for i, label in enumerate(["31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"]):
        if i % 3 == 0:
            parts.append(f'<text x="{x(i):.0f}" y="{h - 1}" text-anchor="middle">{label}</text>')
    for m, cls in ((retail, "r"), (ours, "o")):
        if m:
            pts = " ".join(f"{x(i):.1f},{y(v):.1f}" for i, v in enumerate(m["bands"]))
            parts.append(f'<polyline class="{cls}" points="{pts}"/>')
    parts.append("</svg>")
    return "".join(parts)


def chips(files, side):
    return "".join(
        f'<button class="chip {side}" data-src="{html.escape(file)}" title="{html.escape(file)}">▶ {html.escape(index)}</button>'
        for index, file in files
    )


def revision(directory, files):
    """A short hash of a voice's samples: a label is for this version of the sound."""
    return hashlib.sha1(b"".join((directory / f).read_bytes() for _, f in files)).hexdigest()[:8]


def label_buttons(vid, rev):
    buttons = "".join(f'<button data-label="{k}" title="{html.escape(t)}">{k}</button>' for k, t in LABELS.items())
    return f'<span class="labels" data-id="{html.escape(vid)}" data-rev="{rev}">{buttons}</span>'


def voice_html(vid, v, note, rev):
    status, when, comment = note
    retail, ours = v["retail_m"], v["ours_m"]
    measured = flags(retail, ours) if retail and ours else []
    badge = "ours only, " * (not v["retail"]) + STATUS[status]
    out = [f'<article class="voice {status}" data-status="{status}" id="{html.escape(vid)}">']
    out.append(f'<div class="head"><h3>{html.escape(v["title"])} <span class="badge {status}">{badge}</span></h3>{label_buttons(vid, rev)}</div>')
    if when:
        out.append(f'<p class="when">{html.escape(when)}</p>')
    if comment:
        out.append(f'<p class="comment">{html.escape(comment)}</p>')
    if measured:
        out.append('<ul class="flags">' + "".join(f"<li>{html.escape(f)}</li>" for f in measured) + "</ul>")
    elif retail and ours:
        out.append("<p class=\"flags none\">Measured: nothing past the flags' limits (level, peak, length, pitch, brightness, octave bands).</p>")
    none = "<em>no separate 1.02 sample: the install plays ours here too</em>"
    out.append('<div class="pair">')
    out.append(f'<div><h4>1.02 audio.dat</h4><div class="chips">{chips(v["retail"], "r") or none}</div><p class="m">{html.escape(summary(retail))}</p></div>')
    out.append(f'<div><h4>ours</h4><div class="chips">{chips(v["ours"], "o")}</div><p class="m">{html.escape(summary(ours))}</p></div>')
    out.append(profile(retail, ours))
    out.append("</div></article>")
    return "".join(out)


def engine_html(voices, note, revs):
    """The engine as a table: a row a scene, a column the install's .eng and each default bank."""
    rows = []
    for index, label in SCENES:
        cells = []
        for vid, name in ENGINES:
            side = "retail" if vid == "eng" else "ours"
            voice = voices.get(vid, {})
            file = next((f for i, f in voice.get(side, []) if i == index), None)
            m = voice.get(side + "_files", {}).get(index)
            cells.append(
                f'<td><button class="chip {side[0]}" data-src="{html.escape(file)}">▶ {html.escape(name)}</button>'
                f'<span class="m">RMS {m["rms"]:.1f} dBFS<br>centroid {m["centroid"]:.0f} Hz</span></td>'
                if file and m
                else "<td></td>"
            )
        rows.append(f"<tr><th>{html.escape(label)}</th>{''.join(cells)}</tr>")
    status, when, comment = note
    head = "".join(
        f"<th>{html.escape(n)}" + (f"<br>{label_buttons(vid, revs[vid])}" if vid in revs else "") + "</th>"
        for vid, n in ENGINES
    )
    return (
        f'<article class="voice {status}" data-status="{status}" id="engine"><h3>Engine <span class="badge {status}">{STATUS[status]}</span></h3>'
        f'<p class="when">{html.escape(when)}</p><p class="comment">{html.escape(comment)}</p>'
        f'<table class="engine"><tr><th></th>{head}</tr>{"".join(rows)}</table></article>'
    )


CSS = """
:root{color-scheme:dark;--bg:#14161a;--panel:#1c2026;--line:#2c323b;--text:#d8dde4;--dim:#8a93a0;--r:#d9a441;--o:#58a6ff;
--off:#e5534b;--weak:#d9a441;--kept:#57ab5a;--unjudged:#8a93a0}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font:15px/1.5 system-ui,sans-serif}
header{padding:1.2rem 1.5rem .6rem;max-width:1100px;margin:0 auto}h1{margin:0 0 .3rem;font-size:1.5rem}
main{max-width:1100px;margin:0 auto;padding:0 1.5rem 6rem}h2{margin:2.2rem 0 .6rem;font-size:1.2rem;border-bottom:1px solid var(--line);padding-bottom:.3rem}
.lead,.groupnote{color:var(--dim);max-width:75ch}.filters{display:flex;gap:.5rem;flex-wrap:wrap;margin:.8rem 0}
.filters button{background:var(--panel);color:var(--text);border:1px solid var(--line);border-radius:999px;padding:.25rem .8rem;cursor:pointer}
.filters button.on{border-color:var(--o)}.voice{background:var(--panel);border:1px solid var(--line);border-left:4px solid var(--unjudged);
border-radius:6px;padding:.7rem 1rem;margin:.8rem 0}.voice.off{border-left-color:var(--off)}.voice.weak{border-left-color:var(--weak)}
.voice.kept{border-left-color:var(--kept)}h3{margin:0;font-size:1.05rem}h4{margin:.2rem 0;color:var(--dim);font-size:.8rem;font-weight:600;text-transform:uppercase;letter-spacing:.04em}
.badge{font-size:.7rem;font-weight:600;border-radius:4px;padding:.1rem .45rem;margin-left:.4rem;vertical-align:middle;border:1px solid currentColor}
.badge.off{color:var(--off)}.badge.weak{color:var(--weak)}.badge.kept{color:var(--kept)}.badge.unjudged{color:var(--unjudged)}
.when{color:var(--dim);margin:.1rem 0 .3rem;font-style:italic}.comment{margin:.3rem 0}.flags{margin:.3rem 0;padding-left:1.2rem;color:#e6b673}.flags.none{color:var(--dim);list-style:none;padding:0}
.pair{display:grid;grid-template-columns:1fr 1fr auto;gap:1rem;align-items:start;margin-top:.5rem}.chips{display:flex;flex-wrap:wrap;gap:.3rem}
.chip{background:#252b33;color:var(--text);border:1px solid var(--line);border-radius:4px;padding:.15rem .5rem;cursor:pointer;font:inherit;font-size:.85rem}
.chip.r{border-bottom:2px solid var(--r)}.chip.o{border-bottom:2px solid var(--o)}.chip.playing{background:var(--o);color:#001}.chip.r.playing{background:var(--r)}
.m{color:var(--dim);font-size:.78rem;margin:.3rem 0 0}.prof{width:280px;height:56px}.prof text{fill:var(--dim);font-size:8px}
.prof polyline{fill:none;stroke-width:1.5}.prof .r{stroke:var(--r)}.prof .o{stroke:var(--o)}
table.engine{border-collapse:collapse;margin-top:.6rem;width:100%}.engine th,.engine td{border:1px solid var(--line);padding:.4rem .5rem;vertical-align:top;text-align:left}
.engine th{color:var(--dim);font-weight:600;font-size:.8rem}.engine .m{display:block}
#bar{position:fixed;left:0;right:0;bottom:0;background:#0e1013;border-top:1px solid var(--line);padding:.5rem 1.5rem;display:flex;gap:1rem;align-items:center}
#bar audio{flex:1;height:32px}#now{color:var(--dim);font-size:.85rem;min-width:18ch}
.head{display:flex;justify-content:space-between;align-items:baseline;gap:1rem;flex-wrap:wrap}
.labels{display:inline-flex;gap:.3rem}.labels button{background:#252b33;color:var(--text);border:1px solid var(--line);border-radius:4px;padding:.1rem .6rem;cursor:pointer;font:inherit;font-size:.8rem}
.labels button.on{color:#001;font-weight:600}.labels [data-label=perfect].on{background:var(--kept)}.labels [data-label=ok].on{background:var(--weak)}.labels [data-label=bad].on{background:var(--off)}
.labels.stale button.on{opacity:.45;outline:1px dashed var(--text)}.engine .labels{margin-top:.3rem}.legend{color:var(--dim);font-size:.85rem;margin:.2rem 0}
@media(max-width:800px){.pair{grid-template-columns:1fr}}
"""

JS = """
const audio = document.getElementById('player'), now = document.getElementById('now');
let current = null;
function play(chip) {
  const same = current === chip && !audio.paused;
  if (current) current.classList.remove('playing');
  if (same) { audio.pause(); current = null; now.textContent = ''; return; }
  current = chip; chip.classList.add('playing');
  audio.src = chip.dataset.src;
  audio.play().catch(() => { chip.classList.remove('playing'); current = null; });
  now.textContent = chip.dataset.src;
}
document.addEventListener('click', e => { const c = e.target.closest('.chip'); if (c) play(c); });
audio.addEventListener('ended', () => { if (current) current.classList.remove('playing'); current = null; });
let saved = {};
const controls = () => [...document.querySelectorAll('.labels')];
const effective = el => { const l = saved[el.dataset.id]; return l && l.rev === el.dataset.rev ? l.label : null; };
function refilter() {
  const on = k => new Set([...document.querySelectorAll(`.filters button.on[data-${k}]`)].map(x => x.dataset[k]));
  const status = on('status'), lab = on('lab');
  document.querySelectorAll('.voice').forEach(v => {
    const labels = [...v.querySelectorAll('.labels')].map(el => effective(el) || 'none');
    v.hidden = (status.size > 0 && !status.has(v.dataset.status)) || (lab.size > 0 && !labels.some(l => lab.has(l)));
  });
  document.querySelectorAll('section').forEach(s => s.hidden = !s.querySelector('.voice:not([hidden])'));
}
function paint() {
  const counts = {perfect: 0, ok: 0, bad: 0, none: 0};
  for (const el of controls()) {
    const entry = saved[el.dataset.id], cur = effective(el);
    el.classList.toggle('stale', !!entry && !cur);
    el.querySelectorAll('button').forEach(b => b.classList.toggle('on', !!entry && b.dataset.label === entry.label));
    counts[cur || 'none']++;
  }
  for (const k in counts) document.getElementById('n-' + k).textContent = counts[k];
  refilter();
}
document.addEventListener('click', async e => {
  const b = e.target.closest('.labels button');
  if (!b) return;
  const el = b.parentElement, label = effective(el) === b.dataset.label ? null : b.dataset.label;
  try {
    const r = await fetch('label', {method: 'POST', headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({id: el.dataset.id, rev: el.dataset.rev, label})});
    if (!r.ok) throw new Error(r.status + ' ' + (await r.text()).slice(0, 80));
    saved = await r.json();
    now.textContent = '';
  } catch (err) { now.textContent = 'not saved: ' + err.message; return; }
  paint();
});
document.querySelectorAll('.filters button').forEach(b => b.addEventListener('click', () => { b.classList.toggle('on'); refilter(); }));
fetch('labels.json', {cache: 'no-store'}).then(r => r.ok ? r.json() : {}).catch(() => ({})).then(l => { saved = l; paint(); });
"""


def page(directory, groups, notes):
    counts = defaultdict(int)
    sections = []
    for group, voices in groups.items():
        body = []
        if note := notes.get("@" + group):
            body.append(f'<p class="groupnote">{html.escape(note[2])}</p>')
        if group == "Engine":
            engine = notes.get("engine", ("unjudged", "", ""))
            counts[engine[0]] += 1
            revs = {vid: revision(directory, v["ours"]) for vid, v in voices.items() if vid != "eng"}
            body.append(engine_html(voices, engine, revs))
        else:
            for vid, v in voices.items():
                n = notes.get(vid, ("unjudged", "", ""))
                counts[n[0]] += 1
                body.append(voice_html(vid, v, n, revision(directory, v["ours"])))
        sections.append(f"<section><h2>{html.escape(group)}</h2>{''.join(body)}</section>")
    filters = "".join(f'<button data-status="{k}">{label} · {counts[k]}</button>' for k, label in STATUS.items())
    mine = "".join(f'<button data-lab="{k}">{k} · <span id="n-{k}">0</span></button>' for k in (*LABELS, "none")).replace(">none ·", ">unlabelled ·")
    return f"""<!doctype html><meta charset="utf-8"><title>ReRBR sound: 1.02 against ours</title><style>{CSS}</style>
<header><h1>ReRBR sound: 1.02's audio.dat against ours</h1>
<p class="lead">Each voice, the install's samples (amber) and ours (blue). Click a button to play, again to stop. The numbers are measured on the
files; the comments come from <code>notes/sound.md</code> and those measurements. Nobody has heard a voice unless it says "kept by ear": the
comments are not ears. Short effects are compared by their loudest 50 ms, loops by RMS. 1.02's clipped, dense bursts (gears, pops, bangs) land
up to about 6 dB above ours by the loudest 10 ms, the notes' own measure.</p>
<p class="legend">Label each voice: <b>perfect</b> means replace the sound for everyone, <b>ok</b> not yet, <b>bad</b> it needs a new sound. Click a label again to clear it.
Saved on the server. A label on a sound that has changed since shows dashed and counts as unlabelled.</p>
<div class="filters">{mine}</div><div class="filters">{filters}</div></header><main>{''.join(sections)}</main>
<div id="bar"><span id="now"></span><audio id="player" controls></audio></div><script>{JS}</script>"""


def table(groups):
    for group, voices in groups.items():
        print(f"\n== {group}")
        for vid, v in voices.items():
            r, o = v["retail_m"], v["ours_m"]
            print(f"{vid:14s} | 1.02 {summary(r)} | ours {summary(o)}")
            for f in flags(r, o) if r and o else []:
                print(f"{'':14s}   ! {f}")


class LabelStore:
    """Your labels, {id: {"label", "rev", "at"}}, kept in DIR/labels.json and written whole on every change."""

    def __init__(self, path, known):
        self.path, self.known, self.lock = path, known, threading.Lock()
        self.labels = json.loads(path.read_text()) if path.exists() else {}
        if not path.exists():
            self.save()

    def save(self):
        tmp = self.path.with_name(self.path.name + ".tmp")
        tmp.write_text(json.dumps(self.labels, indent=1, sort_keys=True) + "\n")
        tmp.replace(self.path)

    def set(self, vid, label, rev):
        """Gives voice `vid` a label (None clears it) for the sound `rev`; returns every label."""
        if vid not in self.known or label not in (*LABELS, None) or not (isinstance(rev, str) and re.fullmatch(r"[0-9a-f]{8}", rev)):
            raise ValueError("unknown voice, label or revision")
        with self.lock:
            if label is None:
                self.labels.pop(vid, None)
            else:
                self.labels[vid] = {"label": label, "rev": rev, "at": datetime.datetime.now().isoformat(timespec="seconds")}
            self.save()
            return dict(self.labels)


class Handler(http.server.SimpleHTTPRequestHandler):
    """The folder's files, never cached (the page is rebuilt in place), and POST /label."""

    def __init__(self, *args, store, **kwargs):
        self.store = store
        super().__init__(*args, **kwargs)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_POST(self):
        # Only JSON from the page itself: a cross-site form cannot send this type, and a fetch needs our consent.
        if self.path != "/label":
            return self.send_error(404)
        if self.headers.get("Content-Type", "").split(";")[0] != "application/json":
            return self.send_error(415)
        size = int(self.headers.get("Content-Length") or 0)
        if not 0 < size <= 4096:
            return self.send_error(400)
        try:
            body = json.loads(self.rfile.read(size))
            reply = json.dumps(self.store.set(body["id"], body["label"], body["rev"])).encode()
        except (ValueError, KeyError, TypeError) as e:
            return self.send_error(400, str(e)[:80])
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(reply)))
        self.end_headers()
        self.wfile.write(reply)

    def log_message(self, *args):
        pass


def report(directory, groups, notes):
    """Your labels by label, with the voice's note status and whether the sound changed since."""
    path = directory / "labels.json"
    labels = json.loads(path.read_text()) if path.exists() else {}
    titles = {vid: (v["title"], v["ours"]) for voices in groups.values() for vid, v in voices.items() if vid != "eng"}
    for label, meaning in LABELS.items():
        mine = sorted((vid for vid, l in labels.items() if l["label"] == label and vid in titles), key=list(titles).index)
        print(f"\n{label} ({meaning}): {len(mine)}")
        for vid in mine:
            title, files = titles[vid]
            old = "  [sound changed since]" if labels[vid]["rev"] != revision(directory, files) else ""
            print(f"  {vid:14s} {title}  ({notes.get(vid, ('unjudged',))[0]}, {labels[vid]['at']}){old}")
    print(f"\nunlabelled: {len(titles) - sum(vid in titles for vid in labels)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--host", default="127.0.0.1", help="the address to listen on (default: this PC only)")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--no-serve", action="store_true", help="write the page and stop")
    parser.add_argument("--table", action="store_true", help="print the measurements and stop")
    parser.add_argument("--report", action="store_true", help="print your labels by label and stop")
    args = parser.parse_args()
    groups = load(args.directory)
    measure_all(args.directory, groups)
    if args.table:
        table(groups)
        return
    notes = read_notes()
    if args.report:
        report(args.directory, groups, notes)
        return
    (args.directory / "index.html").write_text(page(args.directory, groups, notes))
    print(f"sound-listen: {args.directory / 'index.html'}", flush=True)
    if not args.no_serve:
        known = {vid for voices in groups.values() for vid, v in voices.items() if v["ours"] and vid != "eng"}
        store = LabelStore(args.directory / "labels.json", known)
        handler = functools.partial(Handler, directory=str(args.directory), store=store)
        with http.server.ThreadingHTTPServer((args.host, args.port), handler) as server:
            print(f"sound-listen: http://{args.host}:{args.port}/ (Ctrl-C to stop)", flush=True)
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass


if __name__ == "__main__":
    sys.exit(main())
