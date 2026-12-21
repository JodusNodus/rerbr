#!/usr/bin/env python3
"""Regenerate crates/rbr-formats/src/world_tables.rs from NGP's physics files.

The world values the physical car needs with no game files at runtime: every
material's words (NGP's `Physics/physics.lsp` entries with NGP.dll's stage table
written over them, as `stage_init` does), the scenery solids' definitions, the
step's gravity and time step, and the file's world part as tokens for a stage
boot with no `physics.rbz`. Nothing is transcribed: the generator is the Rust
example `crates/rbr-formats/examples/gen_world_tables.rs`, on the crate's own
`.lsp` parser, key tables and NGP.dll decoder (a DLL the decoder does not
know is refused), and it fails when the file or the table holds a shape it
does not model.

Run from the repo root:

    python3 -I -B scripts/gen-world-tables.py [--physics RBZ] [--ngp-dll DLL] [--write]

`--physics` defaults to `$RBR_NGP_PHYSICS` (NGP's `physics.rbz`; 7.4.778's and
7.5.779's differ only in the `PhysicsRevision_NGP` line, and the table keeps
778's), `--ngp-dll` to `$RBR_NGP_DLL` (7.4.778). Without `--write` the script
checks that its output matches the checked-in file byte for byte (a differing
output goes to `world_tables.rs.regen`).
"""

import argparse
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates", "rbr-formats", "src", "world_tables.rs")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--physics", default=os.environ.get("RBR_NGP_PHYSICS", ""))
    ap.add_argument("--ngp-dll", default=os.environ.get("RBR_NGP_DLL", ""))
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()
    for what, path in (("--physics (or RBR_NGP_PHYSICS)", args.physics), ("--ngp-dll (or RBR_NGP_DLL)", args.ngp_dll)):
        if not os.path.isfile(path):
            sys.exit(f"{what}: {path!r} is not a file")
    target = OUT if args.write else OUT + ".regen"
    run = subprocess.run(
        ["cargo", "run", "-q", "-p", "rbr-formats", "--example", "gen_world_tables", "--", args.physics, args.ngp_dll, target],
        cwd=ROOT,
    )
    if run.returncode != 0:
        sys.exit("the generator failed")
    if args.write:
        print(f"wrote {OUT}")
        return
    with open(target, "rb") as new, open(OUT, "rb") as old:
        same = new.read() == old.read()
    if same:
        os.remove(target)
        print("world_tables.rs is up to date")
    else:
        sys.exit(f"world_tables.rs differs from the generator's output ({target}); run with --write")


if __name__ == "__main__":
    main()
