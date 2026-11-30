#!/usr/bin/env python3
"""Proves two built pieces (or stages) are the same: every file but the zips byte for byte, every Objects.zip and Textures.zip
member by name, size and CRC. tm-build.json is compared as JSON without its `timing` key (and without the stage's own
name and folder, which differ between two builds into two folders).

  same-build.py BASE NEW        folders (or names under the tracks folder); prints each check, PASS or FAIL, exit 1 on a difference
"""
import json, sys, zipfile
from pathlib import Path

TRACKS = Path.home() / ".local/share/rerbr/tracks"
IGNORED = {"timing", "name", "folder", "out"}


def folder(a):
    p = Path(a).expanduser()
    return p if p.is_dir() else TRACKS / a


def scrub(v, base, new):
    if isinstance(v, dict):
        return {k: scrub(x, base, new) for k, x in v.items() if k not in IGNORED}
    if isinstance(v, list):
        return [scrub(x, base, new) for x in v]
    if isinstance(v, str):
        return v.replace(str(base), "@").replace(str(new), "@").replace(base.name, "@").replace(new.name, "@")
    return v


def main(a, b):
    base, new = folder(a), folder(b)
    ok = True

    def check(what, good, detail=""):
        nonlocal ok
        ok &= good
        print(f"{'same' if good else 'DIFF'}  {what}{'  ' + detail if detail and not good else ''}")

    names = sorted(p.name for p in base.iterdir() if p.is_file())
    check("file list", names == sorted(p.name for p in new.iterdir() if p.is_file()), f"{names} vs {sorted(p.name for p in new.iterdir())}")
    for name in names:
        x, y = base / name, new / name
        if not y.exists():
            continue
        if name.endswith(".zip"):
            zx, zy = zipfile.ZipFile(x), zipfile.ZipFile(y)
            mx = {i.filename: (i.file_size, i.CRC) for i in zx.infolist()}
            my = {i.filename: (i.file_size, i.CRC) for i in zy.infolist()}
            bad = sorted(k for k in mx.keys() | my.keys() if mx.get(k) != my.get(k))
            check(f"{name}: {len(mx)} members by name, size, CRC", not bad, f"{len(bad)} differ, first {bad[:5]}")
        elif name == "tm-build.json":
            jx, jy = json.loads(x.read_text()), json.loads(y.read_text())
            check(name, scrub(jx, base, new) == scrub(jy, base, new),
                  str([k for k in jx if k not in IGNORED and scrub(jx.get(k), base, new) != scrub(jy.get(k), base, new)]))
        else:
            tx, ty = x.read_bytes(), y.read_bytes()
            # the stage's own name may appear in a file (a title): compare with it replaced
            check(name, tx.replace(base.name.encode(), b"@") == ty.replace(new.name.encode(), b"@"), f"{len(tx)} vs {len(ty)} bytes")
    print("PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], sys.argv[2]))
