#!/usr/bin/env python3
"""Check the physics guides. --write refreshes only the figures derived from repository data."""

import argparse
import csv
from html import escape
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
GUIDE = "docs/experimental-physics.md"
REGISTER = "notes/physics-decisions.md"
CHART = "docs/images/tyre-grip.svg"
START, END = "<!-- outcomes:start -->", "<!-- outcomes:end -->"


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def outcomes():
    # The Rust reader splits four times. Reasons can contain additional commas.
    lines = read("data/physics-outcomes.csv").splitlines()
    if lines[0] != "outcome,value,low,high,decided":
        raise ValueError("unrecognised physics outcomes header")
    rows = {}
    for line in lines[1:]:
        name, value, low, high, decision = line.split(",", 4)
        if name in rows or (any((low, high, decision)) and not all((low, high, decision))):
            raise ValueError(f"duplicate or incomplete outcome {name}")
        rows[name] = value, low, high, decision
    return rows


def register(rows):
    page = read(REGISTER)
    if page.count(START) != 1 or page.count(END) != 1 or page.index(END) < page.index(START):
        raise ValueError(f"{REGISTER} needs one pair of outcome markers")
    table = ["| Quantity | Result | Allowed | Decided |", "| --- | ---: | --- | --- |"]
    for name, (value, low, high, reason) in rows.items():
        if reason:
            when = re.split("[,:]", reason, maxsplit=1)[0]
            allowed = low if low == high else f"{low}–{high}"
            table.append(f"| {name} | {value} | {allowed} | {when} |")
    return page.split(START)[0] + START + "\n" + "\n".join(table) + "\n" + END + page.split(END)[1]


def chart(rows):
    # The material identifiers correspond to Ground::reference in grip.rs.
    medium, wet, gravel = "rally-tarmac-dry", "rally-tarmac-wet", "rally-gravel-hard"
    names = {medium: "Tarmac medium", wet: "Tarmac wet", gravel: "Gravel hard", "rally-snow": "Snow"}
    groups = [
        ("Dry tarmac", "Tarmac dry", "37", [medium, wet, gravel]),
        ("Wet tarmac", "Tarmac wet", "39", [medium, wet]),
        ("Dry gravel", "Gravel dry", "49", [gravel, medium]),
        ("Packed snow", "Snow", "101", ["rally-snow"]),
    ]
    bands = {(r["tyre"], r["material"]): r for r in csv.DictReader(read("data/tyre-ranges.csv").splitlines())
             if r["metric"] == "side"}

    def x(v):
        return round(367 + float(v) * 295, 1)

    svg = [
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 542" role="img" aria-labelledby="title desc">',
        '<title id="title">Peak cornering grip of Pro tyres</title>',
        '<desc id="desc">Side force divided by vertical load. A dot shows the rig result and a bar '
        'shows the plausible interval inferred from other tests.</desc>',
        '<rect width="960" height="542" rx="14" fill="#f5f8fa"/>',
        '<g font-family="DejaVu Sans, sans-serif" fill="#152e3b" font-size="17">',
        '<text x="30" y="41" font-weight="bold" font-size="25">Peak cornering grip</text>',
        '<text x="30" y="71">Pro tyres  /  new and warm  /  4 kN  /  60 km/h</text>',
        '<path d="M564 63h48" stroke="#92bfcb" stroke-width="10" stroke-linecap="round"/>',
        '<text x="626" y="69">Plausible range</text>',
        '<circle cx="794" cy="63" r="8" fill="#b5401f"/><text x="812" y="69">Rig result</text>',
        '<g fill="#415f6c" font-size="15" font-weight="bold">',
        '<text x="30" y="119">SURFACE</text><text x="178" y="119">TYRE</text>',
        '<text x="928" y="119" text-anchor="end">PEAK</text>',
    ]
    for tick in range(5):
        v = tick * 0.4
        svg.append(f'<path d="M{x(v)} 132V493" stroke="#cddce2"/>')
        svg.append(f'<text x="{x(v)}" y="119" text-anchor="middle">{v:.1f}</text>')
    svg.append('</g>')
    y = 159
    for surface, ground, tag, tyres in groups:
        svg.append(f'<path d="M30 {y-27}H930" stroke="#bccfd7"/>')
        svg.append(f'<text x="30" y="{y+6}" font-weight="bold">{surface}</text>')
        for tyre in tyres:
            key = f"{tyre} on {ground}: side; braking; driving; locked"
            peak = float(rows[key][0].split(";")[0])
            band = bands[tyre, tag]
            low, high = map(float, (band["low"], band["high"]))
            if not 0 <= low <= peak <= high <= 1.6:
                raise ValueError(f"check the chart scale and evidence range for {key}")
            svg.extend([
                f'<g><title>{surface}, {names[tyre]} — {peak:.4f}, {low}–{high} ({escape(band["kind"])})</title>',
                f'<text x="178" y="{y+6}">{names[tyre]}</text>',
                f'<path d="M{x(low)} {y}H{x(high)}" stroke="#92bfcb" stroke-width="10" stroke-linecap="round"/>',
                f'<circle cx="{x(peak)}" cy="{y}" r="8" fill="#b5401f" stroke="#fff" stroke-width="2"/>',
                f'<text x="928" y="{y+6}" text-anchor="end" font-weight="bold">{peak:.2f}</text></g>',
            ])
            y += 42
        y += 8
    svg.extend(['<text x="30" y="523" font-size="16" fill="#415f6c">Sideways force divided by vertical load</text>',
                '</g></svg>'])
    return "\n".join(svg) + "\n"


def review():
    source = read("crates/rbr-recording/src/physics.rs")
    version = re.search(r'const PHYSICAL_VERSION: &str = "([^"]+)"', source)
    latest = re.search(r"^## Recent changes\s+### Physical ([\d.]+)$", read(GUIDE), re.M)
    if not version or not latest or latest[1] != version[1]:
        yield f"Review {GUIDE} and describe the current PHYSICAL_VERSION under Recent changes"

    # The handbook uses ordinary relative links and unique, plain heading fragments.
    for page in [GUIDE, "docs/tyre-model.md", "docs/physical-reference.md", REGISTER]:
        for link in re.findall(r"\]\(([^)]+)\)", read(page)):
            if link.startswith(("https://", "http://")):
                continue
            path, _, fragment = link.partition("#")
            target = (ROOT / page).parent / path if path else ROOT / page
            if not target.exists():
                yield f"{page} has a missing link to {link}"
            elif fragment:
                headings = re.findall(r"^#+ (.+)$", read(target), re.M)
                if fragment not in {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}:
                    yield f"{page} has a missing heading at {link}"


def check(write=False):
    rows = outcomes()
    for path, content in [(REGISTER, register(rows)), (CHART, chart(rows))]:
        if (ROOT / path).is_file() and read(path) == content:
            continue
        if write:
            (ROOT / path).write_text(content, encoding="utf-8")
        else:
            yield f"{path} is stale. Run python3 scripts/physics-docs.py --write and review the diff."
    yield from review()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate the chart and protected outcomes table")
    args = parser.parse_args()
    errors = list(check(args.write))
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyError, OSError, ValueError) as error:
        sys.exit(f"Cannot build physics documentation from repository data. Check {error}")
