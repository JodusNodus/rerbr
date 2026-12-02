#!/usr/bin/env python3
"""Regenerate crates/rbr-formats/src/prime_lsp.rs from the retail install.

Reads `Misc/prime.lsp` in the retail `Root/misc.rbz` (`RBR_DATA`, else
`--misc`) and emits the `Solid` name lists and the parsed-tree builder as a
Rust module. Nothing is transcribed: every name comes from the file, whose
shape the script checks.

The file is an ordered `Solid` name list in its wrapper (scenery solids, then
the car solids with `NULL_PPTOKEN` separators but one, `CAR_ROOT` last)
followed by the `Car` tree built from the car solids alone
(`("Car" ("CAR_ROOT" ("W1" ("W1")) NULL_PPTOKEN ...))`). The script fails
when the file holds anything else. The Rust side rebuilds the parsed tree
from the two name lists, so the boot gets the same tree with no retail
files.

Run from the repo root:

    python3 -I -B scripts/gen-prime-lsp.py [--misc PATH] [--write]

Without `--write` the script checks that its output matches the checked-in
file byte for byte (a differing output goes to `prime_lsp.rs.regen`).
"""

import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MISC = os.path.join(os.environ.get("RBR_DATA", ""), "Root", "misc.rbz")
MEMBER = "Misc/prime.lsp"
OUT = os.path.join(ROOT, "crates", "rbr-formats", "src", "prime_lsp.rs")

HEADER = """\
//! The `Solid` name list of `Misc/prime.lsp` (`Root/misc.rbz`), so the physics
//! boots with no retail files: the scenery and car solids in file order and the
//! parsed-tree builder the boot reads in place of the file.
//!
//! Small functional game data, committed as a generated table (run
//! `python3 -I -B scripts/gen-prime-lsp.py` from the repo root to regenerate);
//! do not edit.

use crate::lsp::Node;
"""


def rust_list(names):
    return "&[\n" + "".join(f'    "{n}",\n' for n in names) + "]"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--misc", default=MISC)
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()
    import zipfile

    with zipfile.ZipFile(args.misc) as z:
        raw = z.read(MEMBER)
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError:
        sys.exit("prime.lsp is not ASCII")
    if ";" in text or "\0" in text:
        sys.exit("prime.lsp holds comments or NUL bytes this table does not model")
    names = re.findall(r'"Solid"\s*\(\s*"([^"]+)"', text)
    if not names or len(names) != len(set(names)):
        sys.exit("prime.lsp: no Solid names or a duplicated one")
    split = next((i for i, n in enumerate(names) if n.startswith("CAR_")), len(names))
    scenery, car = names[:split], names[split:]
    if not car or any(not n.startswith("CAR_") for n in car) or car[-1] != "CAR_ROOT":
        sys.exit("prime.lsp: the trailing car solids do not end in CAR_ROOT")
    m = re.search(r'\("Car" \((.*)\)\)\s*\)', text, re.S)
    if m is None:
        sys.exit('prime.lsp: no ("Car" ...) tree')
    want = [car[-1]] + [n for n in car[:-1] for _ in (0, 1)]
    if re.findall(r'"([A-Z_0-9]+)"', m.group(1)) != want:
        sys.exit("prime.lsp: the Car tree is not built from the car solids alone")
    if f'("{car[-1]}" ("{car[0]}"' not in text:
        sys.exit("prime.lsp: no separator between CAR_ROOT and the first Car pair")
    if f'("{car[-2]}" ("{car[-2]}")) NULL_PPTOKEN))' not in text:
        sys.exit("prime.lsp: no trailing separator after the last Car pair")
    body = (
        HEADER
        + "\n/// The scenery solids, in `prime.lsp` order.\n"
        + f"pub const SCENERY: &[&str] = {rust_list(scenery)};\n"
        + "\n/// The car solids, in `prime.lsp` order (`CAR_ROOT` last).\n"
        + f"pub const CAR: &[&str] = {rust_list(car)};\n"
        + """
/// The parsed file: identical to `lsp::parse` of the retail `Misc/prime.lsp`
/// (blank lines and the `NULL_PPTOKEN` separators carry no meaning past the
/// tokeniser; the order of every name does).
pub fn nodes() -> Vec<Node> {
    let solid = |name: &str| {
        Node::List(vec![Node::Quoted("Solid".to_owned()), Node::List(vec![Node::Quoted(name.to_owned())])])
    };
    // The definitions in their own list: `DefManager ( ...solids... Car )`.
    let mut inner: Vec<Node> = Vec::new();
    inner.extend(SCENERY.iter().map(|n| solid(n)));
    let mut rest = CAR.iter().peekable();
    while let Some(name) = rest.next() {
        if rest.peek().is_some() {
            inner.push(Node::Atom("NULL_PPTOKEN".to_owned()));
        }
        inner.push(solid(name));
    }
    // ("Car" ("CAR_ROOT" ("W1" ("W1")) NULL_PPTOKEN ... ("W16" ("W16")) NULL_PPTOKEN)):
    // no separator between `CAR_ROOT` and the first pair, one after every pair.
    let mut car: Vec<Node> = vec![Node::Quoted(CAR[CAR.len() - 1].to_owned())];
    for name in &CAR[..CAR.len() - 1] {
        car.push(Node::List(vec![
            Node::Quoted((*name).to_owned()),
            Node::List(vec![Node::Quoted((*name).to_owned())]),
        ]));
        car.push(Node::Atom("NULL_PPTOKEN".to_owned()));
    }
    inner.push(Node::List(vec![Node::Quoted("Car".to_owned()), Node::List(car)]));
    let items: Vec<Node> = vec![
        Node::Quoted("PhysicsEngine".to_owned()),
        Node::Atom("DefManager".to_owned()),
        Node::List(inner),
    ];
    vec![Node::List(vec![Node::List(items)])]
}
"""
    )
    if args.write:
        with open(OUT, "w") as f:
            f.write(body)
        print(f"wrote {OUT}")
        return
    try:
        with open(OUT) as f:
            checked = f.read()
    except FileNotFoundError:
        checked = None
    if checked != body:
        with open(OUT + ".regen", "w") as f:
            f.write(body)
        sys.exit(f"{OUT} differs; wrote {OUT}.regen (run with --write to accept)")


if __name__ == "__main__":
    main()
