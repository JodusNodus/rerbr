#!/usr/bin/env python3
"""dead-bindings.py ROOT EXE DUMP_PREFIX: bindings no route reaches.

A binding is DEAD when no run entered it, the 1.02 exe holds its address in no data word, and no source under
crates/ names the address outside its bind row, a constant's definition, the leaves table, a `use` line or a
comment. `cold` lines are the other bindings no run entered, with what still names them. Emits and NGP's own
addresses are left out.

The entry counts come from a throwaway instrumented build: apply scripts/call-survey-instrumentation.patch
(`git apply --3way`) in a scratch worktree, run scripts/gate.sh and scripts/school-sweep.sh there with
RBR_CALL_SURVEY=DUMP_PREFIX exported, and pass the same DUMP_PREFIX here. Never commit the patched tree."""
import glob, pathlib, re, struct, sys

root, exe, prefix = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
data = open(exe, "rb").read()

entered = {}
for f in glob.glob(prefix + ".*"):
    if f.endswith(".tmp"):
        continue
    for line in open(f):
        p = line.split()
        if p and p[0] == "enter":
            entered[int(p[1], 16)] = entered.get(int(p[1], 16), 0) + int(p[2])

files = {}
for p in (root / "crates").rglob("*.rs"):
    if "/target/" not in str(p):
        files[str(p.relative_to(root))] = p.read_text().splitlines()

const_def = re.compile(r"const (\w+): u32 = (0x[0-9a-fA-F_]+);")
consts = {}
for rel, lines in files.items():
    for line in lines:
        for m in const_def.finditer(line):
            consts.setdefault(int(m.group(2).replace("_", ""), 16), set()).add(m.group(1))

binds = []
bind_row = re.compile(r'bind\(\s*(?:"[^"]*",\s*)?([^,]+?)\s*,\s*"([^"]+)"')
for rel, lines in files.items():
    if not rel.startswith("crates/rbr-step/src/"):
        continue
    names = {m.group(1): int(m.group(2).replace("_", ""), 16) for l in lines for m in const_def.finditer(l)}
    for n, line in enumerate(lines):
        m = bind_row.search(line)
        if not m or "fn bind" in line:
            continue
        expr = m.group(1)
        if expr.startswith("0x"):
            addr = int(expr.replace("_", ""), 16)
        else:
            addr = names.get(expr) or next((a for a, ns in consts.items() if expr in ns), None)
        if addr is None:
            print("unresolved", rel, n + 1, expr, file=sys.stderr)
            continue
        binds.append((addr, m.group(2), rel, n + 1))


def refs(addr):
    hexes = "%x" % addr
    literal = re.compile(r"0x0*" + "_?".join(hexes) + r"\b", re.I)
    names = consts.get(addr, set())
    named = re.compile(r"\b(" + "|".join(map(re.escape, names)) + r")\b") if names else None
    out = []
    for rel, lines in files.items():
        if rel.endswith("runner/leaves.rs"):
            continue
        for n, line in enumerate(lines):
            code = line.split("//")[0]
            s = code.strip()
            if not s or s.startswith("use ") or s.startswith("pub use ") or s.startswith("pub(crate) use "):
                continue
            if const_def.search(code) and (literal.search(code)):
                continue
            if bind_row.search(code) and "fn bind" not in code:
                continue
            if literal.search(code) or (named and named.search(code)):
                out.append("%s:%d" % (rel, n + 1))
    return out


print("bindings", len(binds), "entered addresses", len(entered))
for addr, name, rel, line in sorted(binds):
    if addr >= 0x10000000 or "emit" in name.lower():
        continue
    n = entered.get(addr, 0)
    words = data.count(struct.pack("<I", addr))
    r = refs(addr)
    if n == 0 and words == 0 and not r:
        print("DEAD   %#x %-48s %s:%d" % (addr, name, rel, line))
    elif n == 0:
        print("cold   %#x %-48s exe=%d refs=%s" % (addr, name, words, ",".join(r[:3])))
