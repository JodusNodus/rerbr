#!/usr/bin/env python3
"""Regenerate the `base/` fallback files from the retail install.

Reads the retail install (`RBR_DATA`, else `--data`) and writes into `base/`
ONLY the subset the code reads (notes/standalone.md "Standalone data layer").
Small functional game data, committed as generated tables; assets are never
written. Two layers, by who may change the file (notes/standalone.md):

- Embedded-only: read ONLY from the compiled-in copy, never from disc. These
  hash identical between the vanilla retail install and the RSF install, so no
  install can differ: `Misc/nice_w.ini`, `bad_w.ini`, `track_w.ini`, `times.ini`,
  `ai/ai.ini`, `aidrv.ini` (all of `Root/misc.rbz`, complete) and the complete
  `Maps/TrackSettings.ini`. In check mode the script also compares them against
  `RBR_RSF` (else `--rsf`) when set; any difference is an error naming the file.
- Install first, embedded fallback (through `Data`'s bytes API): `Cars/Cars.ini`
  (the `[Car05]` section alone: what the boot needs so a pack car in slot 5
  boots; the pack's entry replaces the slot's), `Maps/track-41_M.ini` (a minimal
  file of our own: a prepared BTB stage's `.ini` is never read; BTB prepare
  always uses it), and `Strings/bstrings.eng` (whole; what `strings` reads).
  RSF modifies `Cars.ini` and `bstrings.eng`, so these stay install-first.

`Maps/track-41_M.fnc` is never written: the retail file holds geometry a BTB
stage uses (its 2 fence groups, 24 posts, drawn and physical as under RSF), so it
is an asset. The generator reports its groups and posts and skips it.

Run from the repo root:

    python3 -I -B scripts/gen-base-tables.py [--data DIR] [--rsf DIR] [--write]

Without `--write` the script checks that every managed file matches the
checked-in bytes (a differing output goes to `<file>.regen`, as in
`gen-prime-lsp.py`); with `--write` it accepts the regenerated files.
`Maps/track-41_M.fnc` is reported, never written: the script fails when the
retail file stops holding fence geometry, so the asset premise is re-checked.
"""

import argparse
import os
import re
import struct
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA = os.environ.get("RBR_DATA", "")
RSF = os.environ.get("RBR_RSF", "")
BASE = os.path.join(ROOT, "base")
OUT: dict = {}

ONLY = [
    "Misc/nice_w.ini",
    "Misc/bad_w.ini",
    "Misc/track_w.ini",
    "Misc/times.ini",
    "Misc/ai/ai.ini",
    "Misc/ai/aidrv.ini",
    "Maps/TrackSettings.ini",
]

HEADER_SECTIONS = re.compile(rb"^\[(?P<name>[^\]\r\n]+)\]")


def sections_of(blob):
    """The file's sections: `(name, text)` with the header through the blank line before the next."""
    lines = blob.split(b"\n")
    heads = [i for i, l in enumerate(lines) if HEADER_SECTIONS.match(lines[i].strip(b"\r"))]
    out = []
    for k, i in enumerate(heads):
        end = heads[k + 1] if k + 1 < len(heads) else len(lines)
        name = HEADER_SECTIONS.match(lines[i].strip(b"\r")).group("name").decode("ascii")
        out.append((name, b"\n".join(lines[i:end])))
    return out


def read_install(data):
    """The embedded-only files' bytes from the retail install at `data`."""
    got = {}
    misc = zipfile.ZipFile(os.path.join(data, "Root", "misc.rbz"))
    for member in ONLY:
        if member.startswith("Maps/"):
            with open(os.path.join(data, member.replace("/", os.sep)), "rb") as f:
                got[member] = f.read()
        else:
            got[member] = misc.read(member)
    return got


def read_rsf(rsf):
    """The embedded-only files' bytes from the RSF install at `rsf` (its top-level `misc.rbz`)."""
    got = {}
    misc = zipfile.ZipFile(os.path.join(rsf, "misc.rbz"))
    for member in ONLY:
        if member.startswith("Maps/"):
            path = os.path.join(rsf, member.replace("/", os.sep))
            got[member] = open(path, "rb").read() if os.path.exists(path) else None
        else:
            try:
                got[member] = misc.read(member)
            except KeyError:
                got[member] = None
    return got


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", default=DATA)
    ap.add_argument("--rsf", default=RSF)
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()
    if not args.data:
        sys.exit("set RBR_DATA (or --data) to the retail install")
    got = read_install(args.data)

    def car05(blob):
        secs = sections_of(blob)
        five = [t for n, t in secs if n == "Car05"]
        if len(five) != 1:
            sys.exit("Cars.ini: no single [Car05]")
        keys = {}
        for line in five[0].split(b"\n"):
            m = re.match(rb"\s*([A-Za-z]+)\s*=\s*\"([^\"]*)\"\s*\r?$", line)
            if m:
                keys[m.group(1).decode("ascii")] = m.group(2).decode("ascii")
        want = ["FileName", "IniFile", "ShaderFile", "ShaderSettings", "TexturePath"]
        if sorted(keys) != sorted(want):
            sys.exit(f"Cars.ini [Car05]: keys {sorted(keys)}, want {want}")
        body = "".join(f'{k} = "{keys[k]}"\r\n' for k in want)
        return f"[Car05]\r\n{body}".encode("ascii")

    OUT.update(got)
    with open(os.path.join(args.data, "Cars", "Cars.ini"), "rb") as f:
        OUT["Cars/Cars.ini"] = car05(f.read())

    with open(os.path.join(args.data, "Maps", "track-41_M.ini"), "rb") as f:
        retail_ini = f.read()
    textures = re.findall(rb"(?m)^Texture\d+\s*=", retail_ini)
    if len(textures) != 34:
        sys.exit(f"track-41_M.ini: {len(textures)} Texture entries, want 34 (a prepared BTB stage may read it now)")
    # Authored: nothing reads a prepared BTB stage's `.ini`.
    OUT["Maps/track-41_M.ini"] = b"[TextureInfo]\r\nNumTextures=0\r\nNumShadowTextures=0\r\nNumSpecularTextures=0\r\n"

    with open(os.path.join(args.data, "Maps", "track-41_M.fnc"), "rb") as f:
        fnc = f.read()
    # The retail loader's shape (`rbr_formats::fnc`): magic, group count, then per group a post count.
    magic, groups = struct.unpack("<II", fnc[:8])
    if magic != 2:
        sys.exit(f"track-41_M.fnc: magic {magic}, want 2")
    at, posts = 8, 0
    for _ in range(groups):
        (n,) = struct.unpack("<I", fnc[at : at + 4])
        posts += n
        at += 4 + 4 * 4 + 6 * 4 + n * (9 * 4 + 4)
    print(f"Maps/track-41_M.fnc: {groups} groups, {posts} posts: an asset, not embedded")
    if groups == 0:
        sys.exit("track-41_M.fnc: no fence geometry after all; author the minimal empty file")
    if os.path.exists(os.path.join(BASE, "Maps", "track-41_M.fnc")):
        sys.exit("base/Maps/track-41_M.fnc: an asset must not be committed")

    strings = zipfile.ZipFile(os.path.join(args.data, "Root", "strings.rbz"))
    OUT["Strings/bstrings.eng"] = strings.read("Strings/bstrings.eng")

    if args.rsf:
        rsf = read_rsf(args.rsf)
        for member in ONLY:
            if rsf[member] is None:
                print(f"{member}: no copy in RBR_RSF, skipping the comparison")
            elif rsf[member] != got[member]:
                sys.exit(f"{member}: RBR_RSF differs from RBR_DATA (embedded-only files must be identical)")

    failed = False
    for rel, want in OUT.items():
        path = os.path.join(BASE, *rel.split("/"))
        if args.write:
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as f:
                f.write(want)
            print(f"wrote {path}")
            continue
        try:
            with open(path, "rb") as f:
                checked = f.read()
        except FileNotFoundError:
            checked = None
        if checked != want:
            with open(path + ".regen", "wb") as f:
                f.write(want)
            print(f"{path} differs; wrote {path}.regen (run with --write to accept)")
            failed = True
    if failed:
        sys.exit(1)
    if not args.write:
        print("base/ matches the retail install")


if __name__ == "__main__":
    main()
