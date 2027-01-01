#!/usr/bin/env python3
"""Check the physics guides, and that every number of Physical says what it rests on. --base REF also fails on a number
that changed since then under the words it had. --write refreshes only what is derived from repository data; --since REF
tells what moved in Physical's outcomes since then, and fails when that is without a new version."""

import argparse
from collections import Counter, namedtuple
import csv
from html import escape
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
GUIDE = "docs/experimental-physics.md"
REGISTER = "notes/physics-decisions.md"
REALITY = "notes/physical-realism.md"
NUMBERS = "notes/physics-numbers.md"
CHART = "docs/images/tyre-grip.svg"
TYPES = "data/tyres"
SOURCES = "data/tyres/SOURCES.md"
OUTCOMES = "data/physics-outcomes.csv"
RANGES = "data/tyre-ranges.csv"
GUESSES = "data/physics-guesses.csv"
VERSION = "crates/rbr-recording/src/physics.rs"
START, END = "<!-- outcomes:start -->", "<!-- outcomes:end -->"

# The material of each ground, Ground::reference in grip.rs.
GROUNDS = {
    "Tarmac dry": "37", "Tarmac damp": "38", "Tarmac wet": "39", "Gravel dry": "49", "Gravel wet": "51", "Dirt dry": "133",
    "Dirt wet": "135", "Grass dry": "97", "Grass wet": "99", "Rough dry": "129", "Rough wet": "130", "OtherHard dry": "0",
    "OtherHard wet": "157", "Snow": "101", "Ice": "116",
}

# The code that holds Physical's numbers.
PARTS = {
    "Tyres": "crates/rerbr-tyre-model/src/**/*.rs", "Car": "crates/rerbr-car-physics/src/**/*.rs",
    "Engine": "crates/rbr-engine/src/**/*.rs", "Body hits": "crates/rerbr-contacts/src/**/*.rs",
    "Damage": "crates/rerbr-car-damage/src/**/*.rs", "Water": "crates/rerbr-water/src/**/*.rs",
    "Ground": "crates/rbr-world/src/*.rs", "Wheel feel": "crates/rbr-ffb/src/**/*.rs",
}

CONSTANT = re.compile(r"\s*(?:pub(?:\([a-z: ]+\))? )?const ([A-Z][A-Z_0-9]*): [^=]*\bf(?:32|64)\b[^=]*=(.*)")

# How a comment names a source: a paper's or rule's number, a maker or author with a year or a place in the work, an entry
# of the reference library, a web address, a textbook. A note is none: it only tells what a source said.
SOURCE = re.compile(r"""
    \b(?:SAE|arXiv|DOT|DOT[ ]HS|NTRS|NASA[ ]TN|ISO|ASTM|EASA[ ]NPA|MF|TRR|US|World[ ]Bank|WRC[ ]Sporting[ ]Regulations)
      [ ][A-Z]{0,2}-?\d[\w/.,-]*
    | (?:\b[A-Z][\w'’.-]+[ ](?:(?:&|and|et[ ]al\.?|[A-Z][\w'’.-]+|\d+),?[ ])*)
      \(?(?:(?:19|20)\d\d\b(?!-)|(?:ch\.|eq\.|eqs\.|fig\.|Fig\.|figs\.|Table|p\.|pp\.|App\.)[ ]?[\w.-]*\w)
    | \b[A-Z][\w'’-]+(?:[ ](?:&|and)[ ][A-Z][\w'’-]+)?,[ ](?:(?:19|20)\d\d\b(?!-)|(?:ch|eqs?|[Ff]igs?|pp?)\.[ ]?[\w.-]*\w)
    | `[a-z0-9.]+(?:-[a-z0-9.]+){2,}`
    | \b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|org|net|uk)\b
    | textbook:[ ](?:[^.;)]|\.\d)+""", re.X)

# What a number can rest on, and how its comment says so: the first that fits, so a guess near a source stays a guess.
KINDS = {
    "decision": r"\b(?:user|owner)(?:'s)? decision|\b(?:user|owner),? 20",
    "guess": r"\b[Gg]uess|\(G\b|\bG\)|\bG:",
    "set to match": r"\b[Ff]itted (?:to|on|with)\b|\b[Ss]et to match\b",
    "inferred": r"\b[Ii]nferred\b",
    "source": SOURCE.pattern,
    "the game's": r"\bNGP|\b1\.02\b|\b0x[0-9a-f]{6}\b|\b[Tt]he game's\b",
    "setting": r"\b[Ss]ettings?\b|\bby definition\b",
}

# The columns of rerbr_car_tests::outcomes::HEAD, which also checks them.
Outcome = namedtuple("Outcome", "value low high decided real_low real_high evidence role source")


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout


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


def constants(source):
    """The number constants above a file's tests: names, values, comment and line, those under one comment together."""
    group, comment = None, []
    lines = iter(enumerate(source.partition("\n#[cfg(test)]\nmod ")[0].splitlines(), 1))
    for number, line in lines:
        text = line.strip()
        if found := CONSTANT.match(line):
            value, _, beside = found[2].partition("//")
            while not value.rstrip().endswith(";"):
                value += " " + next(lines)[1].partition("//")[0].strip()
            comment += [beside.strip()] if beside else []
            if comment or not group:
                if group:
                    yield group
                group = [], [], " ".join(comment), number
            group[0].append(found[1])
            group[1].append(value.strip().rstrip(";"))
            comment = []
        elif text.startswith("//"):
            comment.append(text.lstrip("/! "))
        elif not text.startswith("#["):
            if group:
                yield group
            group, comment = None, []
    if group:
        yield group


def basis(comment):
    """The kind of thing a comment says its number rests on, None where it says nothing."""
    return next((kind for kind, words in KINDS.items() if re.search(words, comment, re.X if kind == "source" else 0)), None)


def follows(value):
    """Whether a value is only worked out from other constants, which say themselves what they rest on."""
    own = re.findall(r"(?<![\w.])\d[\d_]*\.?\d*(?:e-?\d+)?", value)
    return set(own) <= {"1.0", "2.0"} and bool(re.search(r"\b[A-Z][A-Z_0-9]+\b", value))


def numbers():
    """Every constant of Physical that states a number of its own: the part, the file, and what `constants` gives."""
    for part, files in PARTS.items():
        for path in sorted(str(file.relative_to(ROOT)) for file in ROOT.glob(files)):
            if not path.endswith("tests.rs"):
                yield from ((part, path, *group) for group in constants(read(path)) if not all(map(follows, group[1])))


def cell(text, most):
    text = re.sub(r"\[(`[^`]+`)\]", r"\1", text).replace("|", "\\|")
    return text if len(text) <= most else text[:most].rsplit(" ", 1)[0] + " …"


def guesses():
    """What each guess may be instead and what that does to the car, by file and name, the most felt first."""
    rows = list(csv.DictReader(read(GUESSES).splitlines()))
    found = {(row["file"], row["number"]): row for row in rows}
    if len(found) != len(rows):
        raise ValueError(f"{GUESSES}, where a guess is listed twice")
    return found


def resting():
    count, listed, unsure = Counter(), {part: [] for part in PARTS}, {}
    for part, path, names, values, comment, _ in numbers():
        kind = basis(comment) or "nothing"
        count.update({(kind, part): len(names), (kind, "All"): len(names)})
        what = re.split(r"[:;.](?: |$)", re.sub(r" \([^()]*\)", "", comment), maxsplit=1)[0]
        if kind == "guess":
            unsure.update({(path, name): (cell(value, 40), cell(what, 110)) for name, value in zip(names, values)})
        elif kind != "setting":
            named = dict.fromkeys(m[0].strip("`(, ").replace("(", "") for m in SOURCE.finditer(comment))
            listed[part].append(f"| {', '.join(f'`{n}`' for n in names)} | {cell('; '.join(values), 60)} | {cell(what, 110)} "
                                f"| {kind} | {cell('; '.join(named), 160)} | {Path(path).name} |")
    parts = [*PARTS, "All"]
    table = [f"| Rests on | {' | '.join(parts)} |", "| --- |" + " ---: |" * len(parts)]
    for kind in KINDS:
        table.append(f"| {kind.capitalize()} | {' | '.join(str(count[kind, part]) for part in parts)} |")
    table += ["", "## Guesses, the most felt first", "", "| Number | Value | May lie in | Acts | In a drive | In an outcome | "
              "What it is | In |", "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for (path, name), row in guesses().items():
        if (path, name) in unsure:
            value, what = unsure[path, name]
            ends = zip(row["low"].split("; "), row["high"].split("; "), strict=True)
            within = cell("; ".join(f"{low} to {high}" for low, high in ends), 60)
            told = f" **evidence: {row['evidence']}**" if row["evidence"] else ""
            table.append(f"| `{name}` | {value} | {within}{told} | {row['acts']} | {row['drive']} | {row['outcome']} "
                         f"| {what} | {Path(path).name} |")
    for part, rows in listed.items():
        table += ["", f"## {part}", "", "| Number | Value | What it is | Rests on | Named beside it | In |",
                  "| --- | --- | --- | --- | --- | --- |", *rows]
    return between(NUMBERS, table)


def unsaid():
    """The numbers nothing is said about."""
    for _, path, names, _, comment, line in numbers():
        if basis(comment) is None:
            yield (f"{path}:{line}: {', '.join(names)}: say in the comment what the number rests on, a named source or "
                   "that it is a guess (docs/development.md, Working on the physics)")

    unsure = {(path, name) for _, path, names, _, comment, _ in numbers() if basis(comment) == "guess" for name in names}
    for path, name in sorted(unsure ^ guesses().keys()):
        yield (f"{path}: {name} is a guess: say in {GUESSES} what it may lie in" if (path, name) in unsure else
               f"{path}: {name} is no guess any more: take it out of {GUESSES}")

    def keys(value, key):
        return {k for name, v in value.items() for k in keys(v, name)} if isinstance(value, dict) else {key}

    said = read(SOURCES)
    stated = set().union(*(keys(json.loads(read(f"{TYPES}/{f.name}")), "") for f in (ROOT / TYPES).glob("*.json")))
    for key in sorted(key for key in stated if not re.search(rf"\b{key}\b", said)):
        yield f"{SOURCES} does not say what the types' `{key}` rests on"


def unexplained(ref):
    """The numbers that changed since `ref` while what is said of them did not: the old source would vouch for the new
    value. A setting claims nothing, so it may."""
    def stated(source):
        seen, found = Counter(), {}
        for names, values, comment, line in constants(source):
            for name, value in zip(names, values):
                seen[name] += 1  # two functions of a file may each have one of this name
                found[name, seen[name]] = value, comment, line
        return found

    def leaves(value, path=()):
        if isinstance(value, dict):
            return {k: v for name, inner in value.items() for k, v in leaves(inner, (*path, name)).items()}
        return {" ".join(path): value}

    files = git("diff", "--name-only", "--diff-filter=M", ref, "--", *(f":(glob){files}" for files in PARTS.values()),
                f"{TYPES}").splitlines()
    for path in files:
        if path.endswith(".rs") and not path.endswith("tests.rs"):
            was, now = stated(git("show", f"{ref}:{path}")), stated(read(path))
            for key in now.keys() & was.keys():
                (old, before, _), (new, comment, line) = was[key], now[key]
                if new != old and comment == before and basis(comment) != "setting" and not follows(new):
                    yield (f"{path}:{line}: {key[0]} went from {old} to {new} and its comment is the old one: say what the new "
                           "value rests on (docs/development.md, Working on the physics)")
        elif path.endswith(".json") and SOURCES not in files:
            was, now = leaves(json.loads(git("show", f"{ref}:{path}"))), leaves(json.loads(read(path)))
            if moved := [key for key in now if key in was and now[key] != was[key]]:
                yield f"{path}: {', '.join(moved)} changed and {SOURCES} did not: say there what the new value rests on"


def same(was, now):
    """Whether two of the file's values differ by no more than a step of their last digit, which is rounding."""
    was, now = ([float(v) for v in text.split(";")] for text in (was, now))
    return len(was) == len(now) and all(abs(a - b) < 1.5e-4 for a, b in zip(was, now))


def since(ref):
    """What moved since `ref`, scored by today's ranges, so that a changed range cannot pass for better physics."""
    now, before = outcomes(read(OUTCOMES)), list(csv.DictReader(git("show", f"{ref}:{OUTCOMES}").splitlines()))
    was = {row["outcome"]: row for row in before}
    versions = [version(text) for text in (git("show", f"{ref}:{VERSION}"), read(VERSION))]
    moved = [name for name in was if name not in now or not same(was[name]["value"], now[name].value)]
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
    for page in [GUIDE, "docs/force-feedback.md", "docs/physical-reference.md", REGISTER, REALITY, NUMBERS]:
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


def check(write=False, base=None):
    rows = outcomes(read(OUTCOMES))
    for path, content in [(REGISTER, register(rows)), (REALITY, reality(rows)), (NUMBERS, resting()), (CHART, chart(rows))]:
        if (ROOT / path).is_file() and read(path) == content:
            continue
        if write:
            (ROOT / path).write_text(content, encoding="utf-8")
        else:
            yield f"{path} is stale. Run python3 scripts/physics-docs.py --write and review the diff."
    yield from unsaid()
    if base:
        yield from unexplained(base)
    yield from review()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate the chart and the notes' outcome tables")
    parser.add_argument("--base", metavar="REF", help="also fail on a number changed since this commit under its old comment")
    parser.add_argument("--since", metavar="REF", help="what moved since this commit, and how real it was and is")
    args = parser.parse_args()
    errors = list(since(args.since) if args.since else check(args.write, args.base))
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Cannot build physics documentation from repository data. Check {error}")
