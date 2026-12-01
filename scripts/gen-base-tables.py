#!/usr/bin/env python3
"""Regenerate the `base/` fallback files from the retail install.

Reads the retail install (`RBR_DATA`, else `--data`) and writes into `base/`
ONLY the subset the code reads (notes/standalone.md "Standalone data layer"):
each file is what the readers of base-able files need, nothing more. Small
functional game data, committed as generated tables; assets are never written.

- `Cars/Cars.ini`: the `[Car05]` section alone: what the boot needs so a pack car
  in slot 5 boots (`rbr-standalone/src/boot`, `car_pack::SLOT`). The pack's entry
  replaces the slot's (`Data::car_slots`), so the section's values only give the
  parse its shape.
- `Misc/nice_w.ini`, `Misc/bad_w.ini`: complete; small and parsed whole.
- `Misc/track_w.ini`: the `[Track41]` section alone: a BTB stage's season is map
  41's (`rbr_btb::stage::SKY_MAP`), so only map 41's wind is ever read.
- `Maps/track-41_M.ini`: a minimal file of our own (`[TextureInfo]` with zero
  textures): a prepared BTB stage's `.ini` is never read (the renderer and the
  boot read only its `lbs/dls/mat/trk/col/fnc`; `stage::load`'s `[TextureInfo]`
  read is the classic path). The generator fails when the retail file stops
  holding 34 `Texture` entries, so the premise is re-checked.
- `Maps/track-41_M.fnc`: never written. The retail file holds geometry a BTB
  stage uses (its 2 fence groups, 24 posts, drawn and physical as under RSF),
  so it is an asset. The generator reports its groups and posts and skips it.
- `Maps/TrackSettings.ini`: only map 41's `41*` sky sections (7): the BTB sky
  (`rbr-render/src/atmosphere.rs`; phase 6e replaces them with a physical sky).
- `Misc/ai/ai.ini`, `Misc/ai/aidrv.ini`: whole; what the championship reads is
  not clearly separable (`rbr-season/src/ai`).
- `Strings/bstrings.eng`: whole; what `rbr_formats::strings` reads.

Run from the repo root:

    python3 -I -B scripts/gen-base-tables.py [--data DIR] [--write]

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
BASE = os.path.join(ROOT, "base")
OUT: dict = {}

HEADER_SECTIONS = re.compile(rb"^\[(?P<name>[^\]\r\n]+)\]")


def sections_of(blob):
    """The file's sections: `(name, text)` with the header through the blank line before the next."""
    lines = blob.split(b"\n")
    heads = [i for i, l in enumerate(lines) if HEADER_SECTIONS.match(l.strip(b"\r"))]
    out = []
    for k, i in enumerate(heads):
        end = heads[k + 1] if k + 1 < len(heads) else len(lines)
        name = HEADER_SECTIONS.match(lines[i].strip(b"\r")).group("name").decode("ascii")
        out.append((name, b"\n".join(lines[i:end])))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", default=DATA)
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()
    if not args.data:
        sys.exit("set RBR_DATA (or --data) to the retail install")
    misc = zipfile.ZipFile(os.path.join(args.data, "Root", "misc.rbz"))
    strings = zipfile.ZipFile(os.path.join(args.data, "Root", "strings.rbz"))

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

    with open(os.path.join(args.data, "Cars", "Cars.ini"), "rb") as f:
        OUT["Cars/Cars.ini"] = car05(f.read())
    for member in ["Misc/nice_w.ini", "Misc/bad_w.ini"]:
        OUT[member] = misc.read(member)
    track41 = [t for n, t in sections_of(misc.read("Misc/track_w.ini")) if n == "Track41"]
    if len(track41) != 1:
        sys.exit("track_w.ini: no single [Track41]")
    OUT["Misc/track_w.ini"] = track41[0]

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

    with open(os.path.join(args.data, "Maps", "TrackSettings.ini"), "rb") as f:
        sky = [(n, t) for n, t in sections_of(f.read()) if n.startswith("41")]
    if len(sky) != 7:
        sys.exit(f"TrackSettings.ini: {len(sky)} 41* sections, want 7")
    OUT["Maps/TrackSettings.ini"] = b"".join(t if t.endswith(b"\n") else t + b"\n" for _, t in sky)
    OUT["Misc/ai/ai.ini"] = misc.read("Misc/ai/ai.ini")
    OUT["Misc/ai/aidrv.ini"] = misc.read("Misc/ai/aidrv.ini")
    OUT["Strings/bstrings.eng"] = strings.read("Strings/bstrings.eng")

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
