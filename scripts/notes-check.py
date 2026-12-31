#!/usr/bin/env python3
"""Whether the notes still hold together: every Markdown file or section that a tracked file names exists, every note is in
AGENTS.md's table, and no note is a log. guide-check.sh runs it.

A file is named by its path or the end of it (`renderer.md`, `notes/renderer.md`), a section by its heading in quotes behind
the file, or as a link's fragment. One of another repository starts with that repository's name
(`rbr-recomp/notes/physics/tyre.md`).

Usage: scripts/notes-check.py [PATH-PREFIX ...]   (only what the files under these name; default: every tracked file)
"""

from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
ELSEWHERE = ("rbr-recomp", "rerbr-cars", "rerbr-tracks", "rerbr-content", "rustyAC")
TEXT = {".md", ".rs", ".py", ".sh", ".toml", ".csv", ".json", ".wgsl", ".yml", ".example"}
NAMED = re.compile(r"""(?<![\w./*{-])(?<!join\(")(?P<file>(?:[\w.-]+/|/)*[\w-]+\.md)\b(?P<fragment>\#[\w-]+)?
                       (?:[`)]*(?:'s|,|:)?\s\(?"(?P<section>[^"\n]+)")?""", re.X)
LOG = re.compile(r"^#+ .*(?:\b20\d\d\b|\b0\.1\.\d+|\b(?:[Mm]ilestone|[Ss]lice|[Pp]hase|[Rr]ound) \d)", re.M)


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()


def headings(text):
    return [h.replace("`", "") for h in re.findall(r"^#+ (.+?)\s*$", re.sub(r"^```.*?^```", "", text, flags=re.M | re.S), re.M)]


def fragment(heading):
    return "#" + re.sub(r"[^\w -]", "", heading.lower()).replace(" ", "-")


def main():
    tracked = [f for f in git("ls-files", "--cached", "--others", "--exclude-standard") if (ROOT / f).is_file()]
    notes = {f: headings((ROOT / f).read_text(encoding="utf-8")) for f in tracked if f.endswith(".md")}
    wrong = []
    for path in tracked:
        if Path(path).suffix not in TEXT or re.match(r"scripts/(?:notes-check|test_)", path) or not path.startswith(tuple(sys.argv[1:]) or ""):
            continue
        # A comment's lines as one, so that a name or a section may be wrapped.
        text = re.sub(r"\n[ \t]*(?://[/!]?|#(?!#* ))?[ \t]*", " ", (ROOT / path).read_text(encoding="utf-8"))
        for m in NAMED.finditer(re.sub(r"https?://\S+", "", text)):
            name = m["file"]
            while name.startswith(("../", "./")):
                name = name.partition("/")[2]
            if name.startswith(ELSEWHERE):
                continue
            found = [f for f in notes if f == name or f.endswith("/" + name)]
            if not found:
                wrong.append(f"{path}: no {name}")
            elif m["fragment"] and not any(m["fragment"] == fragment(h) for f in found for h in notes[f]):
                wrong.append(f"{path}: {name} has no heading at {m['fragment']}")
            elif m["section"] and not any(h.startswith(m["section"].replace("`", "")) for f in found for h in notes[f]):
                wrong.append(f'{path}: {name} has no section "{m["section"]}"')
    index = (ROOT / "AGENTS.md").read_text(encoding="utf-8")
    if not sys.argv[1:]:
        for note in notes:
            if re.match(r"notes/|docs/[^/]+$", note) and f"`{note}`" not in index:
                wrong.append(f"AGENTS.md: {note} is not in the table of notes")
            if note.startswith("notes/") and (dated := LOG.search((ROOT / note).read_text(encoding="utf-8"))):
                wrong.append(f"{note}: a dated heading ({dated[0]}): a note says what holds now, git says when it came")
    for line in dict.fromkeys(wrong):
        print(line)
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
