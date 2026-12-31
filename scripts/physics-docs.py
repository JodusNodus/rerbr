#!/usr/bin/env python3
"""Check the physics guides. --write refreshes only the figures derived from repository data; --since REF tells what
moved in Physical's outcomes since then, and fails when that is without a new version."""

import argparse
from collections import namedtuple
import csv
from html import escape
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
GUIDE = "docs/experimental-physics.md"
REGISTER = "notes/physics-decisions.md"
REALITY = "notes/physical-realism.md"
CHART = "docs/images/tyre-grip.svg"
OUTCOMES = "data/physics-outcomes.csv"
RANGES = "data/tyre-ranges.csv"
VERSION = "crates/rbr-recording/src/physics.rs"
START, END = "<!-- outcomes:start -->", "<!-- outcomes:end -->"

# The material of each ground, Ground::reference in grip.rs.
GROUNDS = {
    "Tarmac dry": "37", "Tarmac damp": "38", "Tarmac wet": "39", "Gravel dry": "49", "Gravel wet": "51", "Dirt dry": "133",
    "Dirt wet": "135", "Grass dry": "97", "Grass wet": "99", "Rough dry": "129", "Rough wet": "130", "OtherHard dry": "0",
    "OtherHard wet": "157", "Snow": "101", "Ice": "116",
}

# The columns of rerbr_car_tests::outcomes::HEAD, which also checks them.
Outcome = namedtuple("Outcome", "value low high decided real_low real_high evidence role source")


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def outcomes(text):
    head, *lines = csv.reader(text.splitlines())
    if head != ["outcome", *(f.replace("_", " ") for f in Outcome._fields)]:
        raise ValueError("unrecognised physics outcomes header")
    rows = {name: Outcome(*rest) for name, *rest in lines}
    if len(rows) != len(lines):
        raise ValueError("an outcome listed twice")
    return rows


def places(field, count):
    """The numbers of a field, None where it says nothing."""
    return [float(v) if v.strip() else None for v in field.split(";")] if field else [None] * count


def real(row, value=None):
    """Each value with its real range and whether it lies there, None where the range is unknown."""
    values = places(value or row.value, 0)
    ends = zip(values, places(row.real_low, len(values)), places(row.real_high, len(values)), strict=True)
    for v, low, high in ends:
        known = low is not None or high is not None
        yield v, low, high, known and (low is None or v >= low) and (high is None or v <= high) if known else None


def score(rows, values=None):
    """How many readings lie in their real range, and how many have one."""
    inside = [i for name, row in rows.items() for *_, i in real(row, values and values[name]) if i is not None]
    return sum(inside), len(inside)


def between(page, table):
    text = read(page)
    if text.count(START) != 1 or text.count(END) != 1 or text.index(END) < text.index(START):
        raise ValueError(f"{page} needs one pair of outcome markers")
    return text.split(START)[0] + START + "\n" + "\n".join(table) + "\n" + END + text.split(END)[1]


def register(rows):
    table = ["| Quantity | Result | Allowed | Decided |", "| --- | ---: | --- | --- |"]
    for name, row in rows.items():
        if row.decided:
            when = re.split("[,:]", row.decided, maxsplit=1)[0]
            allowed = row.low if row.low == row.high else f"{row.low}–{row.high}"
            table.append(f"| {name} | {row.value} | {allowed} | {when} |")
    return between(REGISTER, table)


def span(low, high):
    if low is None or high is None:
        return "?" if low is high else f"under {high:g}" if low is None else f"over {low:g}"
    return f"{low:g} to {high:g}"


def by_ground(rows):
    """The grips on each ground that data/tyre-ranges.csv holds; crates/rerbr-car-physics/tests/tyre_ranges.rs checks them."""
    ranged = {(r["tyre"], r["material"]) for r in csv.DictReader(read(RANGES).splitlines())}

    def of(name):
        tyre, _, rest = name.partition(" on ")
        return tyre, GROUNDS.get(rest.partition(":")[0])

    return [name for name in rows if of(name) in ranged]


def reality(rows):
    tables, count = [], {}
    for role in ["tested against", "set from"]:
        those = {name: row for name, row in rows.items() if row.role == role}
        inside, known = score(those)
        count[role] = f"{len(those)} (readings in the real range: {inside} of {known})"
        tables += ["", f"**{role.capitalize()}**", "", "| Outcome | Ours | Real | Evidence |", "| --- | --- | --- | --- |"]
        for name, row in those.items():
            readings = list(real(row))
            ours = "; ".join(f"**{v:.4g}**" if i is False else f"{v:.4g}" for v, _, _, i in readings)
            ranges = "; ".join(span(low, high) for _, low, high, _ in readings)
            tables.append(f"| {name} | {ours} | {ranges} | {row.evidence}: {row.source} |")
    grips = by_ground(rows)
    decided = [name for name, row in rows.items() if row.decided and not row.role]
    rest = len(rows) - len(grips) - len(decided) - sum(bool(row.role) for row in rows.values())
    return between(REALITY, [
        "| What stands behind an outcome | Outcomes |", "| --- | --- |",
        f"| Tested against evidence that set none of our numbers | {count['tested against']} |",
        f"| Beside the evidence a number of ours was set from | {count['set from']} |",
        f"| Grip by ground, inside [its range](../{RANGES}), which most of the levels were set from | {len(grips)} |",
        f"| A decision alone | {len(decided)} |",
        f"| Nothing: it only shows what a change does | {rest} |",
        "", "A reading outside its range is bold.", *tables])


def since(ref):
    """What moved since `ref`, scored by today's ranges, so that a changed range cannot pass for better physics."""
    def then(path):
        return subprocess.run(["git", "show", f"{ref}:{path}"], cwd=ROOT, capture_output=True, text=True, check=True).stdout

    now, before = outcomes(read(OUTCOMES)), list(csv.DictReader(then(OUTCOMES).splitlines()))
    was = {row["outcome"]: row for row in before}
    versions = [version(text) for text in (then(VERSION), read(VERSION))]
    moved = [name for name in was if name not in now or now[name].value != was[name]["value"]]
    print(f"Physical {versions[0]} -> {versions[1]}: {len(moved)} of {len(was)} outcomes moved, {len(now.keys() - was)} new")
    for name in moved:
        row = now.get(name)
        ranges = f" (really {'; '.join(span(low, high) for _, low, high, _ in real(row))})" if row and row.source else ""
        print(f"  {name}: {was[name]['value']} -> {row.value if row else 'gone'}{ranges}")
    both = {name: row for name, row in now.items()
            if name in was and row.value.count(";") == was[name]["value"].count(";")}
    if known := score(both)[1]:
        old = score(both, {name: was[name]["value"] for name in both})[0]
        print(f"In the real range, both by today's ranges: {old} -> {score(both)[0]} of {known}")
    for name in both:
        old = [was[name].get(end) or "" for end in ("real low", "real high")]
        if any(old) and old != [now[name].real_low, now[name].real_high]:
            print(f"  range changed, {name}: {' to '.join(old)} -> {now[name].real_low} to {now[name].real_high}")
    if moved and versions[0] == versions[1]:
        yield f"Physics outcomes moved since {ref}, and it is still Physical {versions[1]}"


def version(source):
    found = re.search(r'const PHYSICAL_VERSION: &str = "([^"]+)"', source)
    return found and found[1]


def chart(rows):
    medium, wet, gravel = "rally-tarmac-dry", "rally-tarmac-wet", "rally-gravel-hard"
    names = {medium: "Tarmac medium", wet: "Tarmac wet", gravel: "Gravel hard", "rally-snow": "Snow"}
    groups = [
        ("Dry tarmac", "Tarmac dry", [medium, wet, gravel]),
        ("Wet tarmac", "Tarmac wet", [medium, wet]),
        ("Dry gravel", "Gravel dry", [gravel, medium]),
        ("Packed snow", "Snow", ["rally-snow"]),
    ]
    bands = {(r["tyre"], r["material"]): r for r in csv.DictReader(read(RANGES).splitlines())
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
    for surface, ground, tyres in groups:
        svg.append(f'<path d="M30 {y-27}H930" stroke="#bccfd7"/>')
        svg.append(f'<text x="30" y="{y+6}" font-weight="bold">{surface}</text>')
        for tyre in tyres:
            key = f"{tyre} on {ground}: side; braking; driving; locked"
            peak = places(rows[key].value, 0)[0]
            band = bands[tyre, GROUNDS[ground]]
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
    current = version(read(VERSION))
    latest = re.search(r"^## Recent changes\s+### Physical ([\d.]+)$", read(GUIDE), re.M)
    if not current or not latest or latest[1] != current:
        yield f"Review {GUIDE} and describe the current PHYSICAL_VERSION under Recent changes"

    # The handbook uses ordinary relative links and unique, plain heading fragments.
    for page in [GUIDE, "docs/tyre-model.md", "docs/physical-reference.md", REGISTER, REALITY]:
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
    rows = outcomes(read(OUTCOMES))
    for path, content in [(REGISTER, register(rows)), (REALITY, reality(rows)), (CHART, chart(rows))]:
        if (ROOT / path).is_file() and read(path) == content:
            continue
        if write:
            (ROOT / path).write_text(content, encoding="utf-8")
        else:
            yield f"{path} is stale. Run python3 scripts/physics-docs.py --write and review the diff."
    yield from review()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate the chart and the notes' outcome tables")
    parser.add_argument("--since", metavar="REF", help="what moved since this commit, and how real it was and is")
    args = parser.parse_args()
    errors = list(since(args.since) if args.since else check(args.write))
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Cannot build physics documentation from repository data. Check {error}")
