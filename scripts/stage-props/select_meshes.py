"""Switch existing library IDs between their simplified and original meshes."""

import argparse
import json
from pathlib import Path

from install import replace_index


def select(root, original):
    index = (root / "props-index.json").resolve(strict=True)
    before = index.read_bytes()
    data = json.loads(before)
    records = {r["id"]: r for r in data["models"]}
    for path in sorted((root / "simplified").glob("*/*/SOURCE.json")):
        light = json.loads(path.read_text())
        full = json.loads(path.with_name("original.json").read_text())
        key = light["id"]
        if full["id"] != key or records[key] not in (light, full):
            raise ValueError(f"Conflicting library entry for {key}")
        choice = full if original else light
        if not (root / choice["path"]).is_file():
            raise FileNotFoundError(choice["path"])
        records[key].update(choice)
    replace_index(index, before, data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path)
    parser.add_argument("--original", action="store_true")
    args = parser.parse_args()
    select(args.library, args.original)
