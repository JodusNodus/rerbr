"""Append this pack to a local props library, refusing conflicting files or IDs."""

import json
from pathlib import Path
import sys
import tempfile


def install(pack, library):
    index = (library / "props-index.json").resolve(strict=True)
    before = index.read_bytes()
    target = json.loads(before)
    source = json.loads((pack / "props-index.json").read_bytes())
    if source["version"] != 1 or target["version"] != 1:
        raise ValueError("Expected version 1 model indexes")
    known = {r["id"]: r for r in target["models"]}
    files = {}
    for record in source["models"]:
        key = record["id"]
        slug = key.removeprefix("rerbr/")
        if not slug.isidentifier() or record["path"] != f"rerbr/{slug}/{slug}.glb":
            raise ValueError(key)
        if key in known and known[key] != record:
            raise ValueError("Conflicting ID " + key)
        if key not in known:
            target["models"].append(record)
            known[key] = record
        for path in [
            Path(record["path"]),
            Path(record["path"]).with_name("SOURCE.json"),
        ]:
            dest = index.parent / path
            data = (pack / path).read_bytes()
            if dest.exists():
                if dest.read_bytes() != data:
                    raise ValueError("Conflicting file " + str(dest))
            else:
                files[dest] = data
    for dest, data in files.items():
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as f:
            f.write(data)
    replace_index(index, before, target)


def replace_index(index, before, target):
    if target == json.loads(before):
        return
    with tempfile.NamedTemporaryFile(dir=index.parent, delete=False) as f:
        f.write((json.dumps(target, indent=2, ensure_ascii=False) + "\n").encode())
    tmp = Path(f.name)
    try:
        tmp.chmod(index.stat().st_mode & 0o777)
        if index.read_bytes() != before:
            raise RuntimeError("Index changed during installation")
        tmp.replace(index)
    finally:
        tmp.unlink(missing_ok=True)


if __name__ == "__main__":
    install(Path(sys.argv[1]), Path(sys.argv[2]))
