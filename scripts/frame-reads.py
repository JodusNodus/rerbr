#!/usr/bin/env python3
"""frame-reads.py DUMP [--owner ADDR (--aligned SIZE | --plain SIZE)] [--depth N] [--runner]: who reads and writes a
binding's frame.

DUMP is what a `frame-reads` build of rbr-standalone writes to $RBR_FRAME_READS (rbr_physics::mem::frame_reads;
`cargo build --release -p rbr-standalone --features rbr-physics/frame-reads`, with
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only for the paths; RBR_FRAME_READS_OWNERS=ADDR,... keeps those owners only).

Without --owner: the owners, with their accesses by another binding and their reads of words no write of the run left.
With --owner: a line per slot and access, the offset in the frame at `((esp - 4) & ~0xF) - SIZE` (--aligned) or
`esp - SIZE` (--plain): the kind, the count, the running binding when it is not the owner (`ports.csv` names it), the
path from the access out to the owner's binding (--depth functions, default 3), and for a read where the value came
from (`stale`: no write of this run). The runner's own accesses (the argument words it reads at each binding's
entry and writes at each call) are left out unless --runner.
"""
import argparse, collections, csv, pathlib, sys


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump")
    ap.add_argument("--owner", type=lambda a: int(a, 16))
    size = ap.add_mutually_exclusive_group()
    size.add_argument("--aligned", type=lambda a: int(a, 0))
    size.add_argument("--plain", type=lambda a: int(a, 0))
    ap.add_argument("--depth", type=int, default=3)
    ap.add_argument("--runner", action="store_true")
    args = ap.parse_args()

    ports = pathlib.Path(__file__).resolve().parent.parent / "crates/rbr-physics/ports.csv"
    names = {int(r["addr"], 16): r["rust_item"].rsplit("::", 1)[-1] for r in csv.DictReader(ports.open())}
    name = lambda addr: names.get(addr, f"{addr:#x}") if addr else "driver"
    rows = {int(r["row"]): r for r in csv.DictReader(open(args.dump), delimiter="\t", quoting=csv.QUOTE_NONE)}
    for r in rows.values():
        r["owner"], r["by"] = int(r["owner"], 16), int(r["by"], 16)
    shown = [r for r in rows.values() if args.runner or r["path"]]

    if args.owner is None:
        seen = collections.defaultdict(lambda: [0, 0, 0])
        for r in shown:
            s = seen[r["owner"]]
            s[0] += 1
            s[1] += r["by"] != r["owner"]
            s[2] += r["from"] == "stale"
        print(f"{'owner':<34} {'rows':>6} {'by another':>10} {'stale reads':>11}")
        for owner, s in sorted(seen.items(), key=lambda kv: -kv[1][1]):
            print(f"{owner:08x} {name(owner):<25} {s[0]:>6} {s[1]:>10} {s[2]:>11}")
        return

    def path(r):
        return " < ".join(r["path"].split(" < ")[: args.depth]) or "(runner)"

    def slot(r):
        offset, misalign = int(r["offset"]), int(r["misalign"])
        if args.aligned is not None:
            return offset + 4 + misalign + args.aligned
        return offset + (args.plain or 0)

    lines = collections.Counter()
    for r in shown:
        if r["owner"] != args.owner:
            continue
        source = ""
        if r["kind"] == "r":
            source = "stale" if r["from"] == "stale" else path(rows[int(r["from"])]).split(" < ")[0]
        by = "" if r["by"] == r["owner"] else name(r["by"])
        lines[(slot(r), r["kind"], by, path(r), source)] += int(r["count"])
    for (at, kind, by, where, source), count in sorted(lines.items(), key=lambda kv: (kv[0][0], kv[0][1] != "w")):
        at = f"-{-at:#x}" if at < 0 else f"+{at:#x}"
        tail = f"  <- {source}" if source else ""
        print(f"{at:>7} {kind} {count:>8}  {by + ': ' if by else ''}{where}{tail}")


if __name__ == "__main__":
    sys.exit(main())
