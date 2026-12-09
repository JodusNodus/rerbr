#!/usr/bin/env python3
"""Static survey of the step's bindings: for every binding (subsystem, address, name),
how the Rust sources can still reach it by address.

Reads the BINDINGS tables in crates/rbr-step/src and reports, per binding, the static
routes: const / vtable / ngp / table / entry (see data/call-survey.md for the column
definitions). Output: TSV on stdout with columns
subsystem, addr, name, static, detail.

Usage: scripts/call-survey.py [--root DIR]
Only the Python 3 standard library is used.
"""
import argparse
import pathlib
import re
import sys

# Call words that pass an address to the host (trivial() resolves without a call).
CALL_WORDS = ("call_at", "call_direct", "call_in_place", "call_or_trivial",
              "call(", "enter(", "enter_with(", "enter_leaf(")
# Any other `call_*(...)` helper (call_grid, call_wheel, ...): a route toward a host call.
CALL_HELPER = re.compile(r'\bcall\w*\s*\(')

# Slots answered by entities/dispatch.rs with no call by address.
RETIRED_SLOTS = {0x80, 0x88, 0x8C, 0x10C, 0x110, 0x114, 0x118}


def hexforms(addr):
    """Literal spellings of addr found in the sources."""
    h = "%x" % addr
    out = {"0x%x" % addr, "0x%08x" % addr, "0x%X" % addr, "0x%08X" % addr}
    for w in (h, h.zfill(8), h.upper(), h.zfill(8).upper()):
        if "_" not in w:
            for i in range(1, len(w)):
                out.add("0x" + w[:i] + "_" + w[i:])
    return out


def parse_bindings(root):
    """(subsystem, addr, name, bind_file, bind_line, expr) for every BINDINGS entry."""
    srcdir = root / "crates/rbr-step/src"
    per_file_consts = {}
    all_consts = {}
    files = {}
    for p in sorted(srcdir.rglob("*.rs")):
        rel = str(p.relative_to(root))
        lines = p.read_text().splitlines()
        files[rel] = lines
        consts = {}
        for i, line in enumerate(lines, 1):
            m = re.search(r'const\s+([A-Z_0-9]+)\s*:\s*u32\s*=\s*(0x[0-9a-fA-F_]+)\s*;', line)
            if m:
                consts.setdefault(m.group(1),
                                  (int(m.group(2).replace("_", ""), 16), rel, i))
        per_file_consts[rel] = consts
        for name, val in consts.items():
            all_consts.setdefault(name, []).append(val)

    def resolve(expr, rel):
        if expr.startswith("0x"):
            return int(expr.replace("_", ""), 16)
        own = per_file_consts.get(rel, {}).get(expr)
        if own:
            return own[0]
        same_dir = str(pathlib.Path(rel).parent)
        cands = [v for r, c in per_file_consts.items()
                 if str(pathlib.Path(r).parent) == same_dir and expr in c
                 for v in [c[expr]]]
        if len(cands) == 1:
            return cands[0][0]
        glob = all_consts.get(expr, [])
        if len(glob) == 1:
            return glob[0][0]
        raise ValueError("ambiguous const %s in %s: %r" % (expr, rel, glob or cands))

    table_files = {
        "crates/rbr-step/src/car_body/mod.rs": None,
        "crates/rbr-step/src/collision/mod.rs": None,
        "crates/rbr-step/src/engine_driveline/mod.rs": None,
        "crates/rbr-step/src/entities/mod.rs": None,
        "crates/rbr-step/src/game_log.rs": None,
        "crates/rbr-step/src/graph.rs": None,
        "crates/rbr-step/src/spring_damper.rs": None,
        "crates/rbr-step/src/timekeeper.rs": None,
        "crates/rbr-step/src/tyre.rs": None,
        "crates/rbr-step/src/vcu.rs": None,
        "crates/rbr-step/src/wheel/mod.rs": None,
        "crates/rbr-step/src/rigid_body/mod.rs": None,
        "crates/rbr-step/src/physics_core/mod.rs": None,
        "crates/rbr-step/src/ntweak.rs": None,
        "crates/rbr-step/src/ngp/mod.rs": None,
    }
    bindings = []
    for rel in table_files:
        lines = files[rel]
        text = "\n".join(lines)
        m = re.search(r'pub static BINDINGS: \[Binding; \d+\] =\s*\[(.*?)\];', text, re.S)
        assert m, rel
        dm = re.search(r'fn bind\(.*?crate::bind\("([^"]+)"', text, re.S)
        default_sub = dm.group(1) if dm else None
        base = text[:m.start()].count("\n")
        body = m.group(1)
        # crate::bind("sub", addr, "name", run): 4 arguments.
        for em in re.finditer(r'crate::bind\("([^"]+)",\s*([^,]+?)\s*,\s*"([^"]+)"', body):
            subsystem, expr, name = em.group(1), em.group(2).strip(), em.group(3)
            addr = resolve(expr, rel)
            lineno = base + body[:em.start()].count("\n") + 1
            bindings.append((subsystem, addr, name, rel, lineno,
                              None if expr.startswith("0x") else expr))
        # bind(addr, "name", run): 3 arguments (not preceded by `::`).
        for em in re.finditer(r'(?<!:)bind\(\s*([^,]+?)\s*,\s*"([^"]+)"', body):
            expr, name = em.group(1).strip(), em.group(2)
            if expr.startswith('"'):
                continue
            addr = resolve(expr, rel)
            lineno = base + body[:em.start()].count("\n") + 1
            bindings.append((default_sub, addr, name, rel, lineno,
                              None if expr.startswith("0x") else expr))
    # Sanity: the per-subsystem counts the bindings_per_subsystem test expects.
    expected = {"car_body": 61, "collision": 57, "engine_driveline": 24,
                "entities": 83, "game_log": 1, "graph": 2, "ngp": 21,
                "ntweak": 4, "physics_core": 29, "rigid-body": 46,
                "spring_damper": 3, "timekeeper": 1, "timing": 4,
                "tyre": 10, "vcu": 13, "wheel": 13}
    got = {}
    for b in bindings:
        got[b[0]] = got.get(b[0], 0) + 1
    assert got == expected, (got, expected)
    seen = {}
    for b in bindings:
        seen.setdefault(b[1], []).append(b[0] + ":" + b[2])
    dups = {a: v for a, v in seen.items() if len(v) > 1}
    if dups:
        print("duplicate bound addresses: %r" % (dups,), file=sys.stderr)
    return bindings, files, per_file_consts


def frame_spans(code):
    """Spans of the frame label in `with_frame(NAME, ...)` calls in code: NAME there names the
    frame (the caller it reports), it is not an entry by address."""
    spans = []
    for m in re.finditer(r'with_frame\(', code):
        i = m.end()
        while i < len(code) and code[i] in ' \t':
            i += 1
        depth = 0
        while i < len(code):
            if code[i] == '(':
                depth += 1
            elif code[i] == ')':
                if depth == 0:
                    break
                depth -= 1
            elif code[i] == ',' and depth == 0:
                break
            i += 1
        spans.append((m.end(), i))
    return spans


def in_spans(pos, spans):
    return any(a <= pos < b for a, b in spans)


def parse_dispatch_tables(root):
    """target -> [(vtable, class, slot)] from data/entity-dispatch.md section 1."""
    targets = {}
    for line in (root / "data/entity-dispatch.md").read_text().splitlines():
        m = re.match(r'\| (0x[0-9a-f]+) \| ([^|]+) \| (0x[0-9a-f]+) \| (0x[0-9a-f]+) \| ([^|]+) \|', line)
        if m:
            vtable, cls, slot, target = m.group(1), m.group(2).strip(), m.group(3), m.group(4)
            targets.setdefault(int(target, 16), []).append((vtable, cls, int(slot, 16)))
    return targets


# The entity vtables the section-1 table covers, with the reader-facing class name.
TABLES = {
    0x737e04: "E34WallVf", 0x73828c: "CarSolidScr", 0x738b44: "CCar", 0x738e4c: "CBody::CState",
    0x738e9c: "CCarBody", 0x739214: "E35DamageOps", 0x739978: "CCollisionSolver", 0x7399f8: "CollSys",
    0x73cf1c: "CGround", 0x73d23c: "CHingedRigidBody", 0x73e62c: "CMountedRigidBody",
    0x73f5a8: "L2Det", 0x73f5b4: "L1PenDet", 0x73f5d0: "GiantDet", 0x73f7b0: "L1CollDet",
    0x73fc04: "E47SolidState", 0x73fc54: "CSolid", 0x74288c: "CWheel", 0x74f64c: "CDummyObject",
}


def extend_vtables(exe_path, vtable_targets, bound):
    """Verify every section-1 mapping against the exe, then add the slots the
    section-1 runs never called: a bound address the exe holds at (table, slot)
    within the table's called range is a vtable route whether or not a run
    took it."""
    import struct
    d = open(exe_path, "rb").read()
    raw = lambda img: (img - 0x400000) + (3377988 - 0x338b44)  # RVA2RAW of 1.02

    def word(img):
        try:
            return struct.unpack_from("<I", d, raw(img))[0]
        except Exception:
            return None

    for target, addrs in vtable_targets.items():
        for v, c, s in addrs:
            assert word(int(v, 16) + s) == target, (v, c, s, hex(target))
    known, maxslot = set(), {}
    for addrs in vtable_targets.values():
        for v, c, s in addrs:
            known.add((int(v, 16), c, s))
            maxslot[(int(v, 16), c)] = max(maxslot.get((int(v, 16), c), 0), s)
    for tv, cls in TABLES.items():
        for off in range(0, maxslot.get((tv, cls), -1) + 4, 4):
            a = word(tv + off)
            if a in bound and (tv, cls, off) not in known:
                vtable_targets.setdefault(a, []).append(("0x%08x" % tv, cls + " (exe)", off))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=".")
    ap.add_argument("--exe", default=None,
                    help="1.02 exe to verify the section-1 table against and to extend\n"
                         "the vtable routes with slots the section-1 runs never called")
    args = ap.parse_args()
    root = pathlib.Path(args.root)
    bindings, files, per_file_consts = parse_bindings(root)
    vtable_targets = parse_dispatch_tables(root)
    if args.exe:
        extend_vtables(args.exe, vtable_targets, {addr for _, addr, _, _, _, _ in bindings})

    def driver_names(addr, rel, lines):
        """Const names for addr as seen from driver file rel: its own and its
        directory's consts, plus names with a single workspace-wide value."""
        names = set()
        same_dir = str(pathlib.Path(rel).parent)
        for r, c in list(per_file_consts.items()) + list(standalone_consts.items()):
            if r == rel or str(pathlib.Path(r).parent) == same_dir:
                names.update(n for n, (v, _, _) in c.items() if v == addr)
        for n, vals in const_values.items():
            if len(vals) == 1 and next(iter(vals)) == addr:
                names.add(n)
        return names

    def names_for(addr, rel):
        """Const names for addr as seen from step file rel."""
        names = set()
        same_dir = str(pathlib.Path(rel).parent)
        for r, c in per_file_consts.items():
            if r == rel or str(pathlib.Path(r).parent) == same_dir:
                names.update(n for n, (v, _, _) in c.items() if v == addr)
        for n, vals in const_values.items():
            if len(vals) == 1 and next(iter(vals)) == addr:
                names.add(n)
        return names

    addr_src = "\n".join(files["crates/rbr-step/src/ngp/address.rs"])
    def array_body(name):
        m = re.search(name + r'[^=]*=\s*\[(.*?)\];', addr_src, re.S)
        assert m, name
        return m.group(1)
    tramps = re.findall(r'\(0x([0-9a-f_]+),\s*0x([0-9a-f_]+)\)', array_body("TRAMPOLINES"))
    tramp_exe = {int(e.replace("_", ""), 16) for _, e in tramps}
    wraps = re.findall(r'\(0x([0-9a-f_]+),\s*0x([0-9a-f_]+)\)', array_body("EMIT_WRAPPERS"))
    wrap_exe = {int(e.replace("_", ""), 16) for _, e in wraps}

    dmg = (root / "crates/rbr-physics/src/car_body/layout/damage_tables.rs").read_text()
    table_fns = {int(x.replace("_", ""), 16)
                 for x in re.findall(r'function:\s*(0x[0-9a-fA-F_]+)', dmg)}

    step_files = {k: v for k, v in files.items() if k.startswith("crates/rbr-step/src/")}
    # Driver entries: the playback driver (STEP_FORWARD, EMIT, UPDATE_SEED) and the
    # standalone program (the boot's UpdateA720). The runner's other files only mark
    runner_entry_files = {k: v for k, v in step_files.items()
                          if k == "crates/rbr-step/src/runner/playback.rs"}
    standalone_files = {}
    standalone_consts = {}
    const_values = {}
    for p in sorted((root / "crates/rbr-standalone").rglob("*.rs")):
        rel = str(p.relative_to(root))
        lines = p.read_text().splitlines()
        standalone_files[rel] = lines
        consts = {}
        for i, line in enumerate(lines, 1):
            m = re.search(r'const\s+([A-Z_0-9]+)\s*:\s*u32\s*=\s*(0x[0-9a-fA-F_]+)\s*;', line)
            if m:
                consts.setdefault(m.group(1),
                                  (int(m.group(2).replace("_", ""), 16), rel, i))
        standalone_consts[rel] = consts
    for c in list(per_file_consts.values()) + list(standalone_consts.values()):
        for n, (v, _, _) in c.items():
            const_values.setdefault(n, set()).add(v)

    def resolves_to(expr, rel, addr):
        """How the const name expr resolves as seen from file rel: True (names
        addr), False (names another address: shadowed), None (not defined in
        the file or its directory)."""
        own = per_file_consts.get(rel, {}).get(expr)
        if own:
            return own[0] == addr
        same_dir = str(pathlib.Path(rel).parent)
        for r, c in per_file_consts.items():
            if str(pathlib.Path(r).parent) == same_dir and expr in c:
                return c[expr][0] == addr
        return None

    rows = []
    for subsystem, addr, name, _bf, _bl, expr in sorted(bindings, key=lambda b: (b[0], b[1])):
        forms = hexforms(addr)
        routes = []
        detail = []
        # const: the address (or its named constant, as seen from that file) passed to a host call.
        # Leaves (runner/leaves.rs) run as plain calls: an entry by address too.
        leaves = {int(x, 16) for x in re.findall(r'^\s*(0x[0-9a-fA-F_]+),',
            "\n".join(files["crates/rbr-step/src/runner/leaves.rs"]), re.M)}
        if addr in leaves:
            routes.append("const")
            for i, line in enumerate(step_files["crates/rbr-step/src/runner/leaves.rs"], 1):
                if any(f in line.split("//")[0] for f in forms):
                    detail.append("const crates/rbr-step/src/runner/leaves.rs:%d" % i)
                    break
        first = None
        for rel, lines in step_files.items():
            if first is not None:
                break
            names = names_for(addr, rel) | ({expr} if expr else set())
            for i, line in enumerate(lines, 1):
                code = line.split("//")[0]
                if re.search(r'const\s+\w+\s*:\s*u32\s*=', code):
                    continue  # a definition, not a use
                if "bind(" in code and name in line:
                    continue
                labels = frame_spans(code)
                toward_call = any(w in code for w in CALL_WORDS) or CALL_HELPER.search(code) \
                    or "LEAVES" in code
                if not toward_call:
                    continue
                if "trivial(" in code and "call_or_trivial" not in code:
                    continue
                hit = False
                for f in forms:
                    at = code.find(f)
                    while at != -1:
                        if not in_spans(at, labels):
                            hit = True
                            break
                        at = code.find(f, at + 1)
                    if hit:
                        break
                if not hit and names:
                    for m in re.finditer(r'\b(%s)\b' % '|'.join(sorted(names)), code):
                        if in_spans(m.start(), labels):
                            continue
                        n = m.group(1)
                        if expr and n == expr and resolves_to(n, rel, addr) is False:
                            continue  # shadowed: the name means another address here
                        hit = True
                        break
                if not hit:
                    continue
                first = "%s:%d" % (rel, i)
                break
        if first is not None and "const" not in routes:
            routes.append("const")
            detail.append("const %s" % first)
        elif first is not None:
            detail.append("const %s" % first)
        # vtable: a known vtable slot holds this address.
        vt = vtable_targets.get(addr, [])
        live = [(v, c, s) for v, c, s in vt if s not in RETIRED_SLOTS]
        retired = [(v, c, s) for v, c, s in vt if s in RETIRED_SLOTS]
        if live:
            _v, c, s = live[0]
            routes.append("vtable")
            extra = " +%d more" % (len(live) - 1) if len(live) > 1 else ""
            detail.append("vtable %s+0x%x%s" % (c, s, extra))
        if retired and not live:
            _v, c, s = retired[0]
            routes.append("vtable-retired")
            detail.append("vtable %s+0x%x (entities/dispatch.rs, no call)" % (c, s))
        # ngp: reached from NGP.dll, or an NGP address itself.
        if subsystem == "ngp":
            routes.append("ngp")
            detail.append("ngp NGP.dll file address, bound in ngp/mod.rs")
        else:
            if addr in tramp_exe:
                routes.append("ngp")
                detail.append("ngp trampoline target (ngp/address.rs)")
            if addr in wrap_exe:
                routes.append("ngp")
                detail.append("ngp emit-wrapper target (ngp/address.rs)")
        # table: a function pointer the game data holds at run time.
        if addr in table_fns:
            routes.append("table")
            detail.append("table damage functor (damage_tables.rs)")
        # entry: the runner driver or the standalone enters it from outside a binding.
        entry_hit = None
        for rel, lines in list(runner_entry_files.items()) + list(standalone_files.items()):
            names = driver_names(addr, rel, lines)
            for i, line in enumerate(lines, 1):
                code = line.split("//")[0]
                if code.strip().startswith("use "):
                    continue  # an import, not an entry
                if "bind(" in code:
                    continue
                if re.search(r'const\s+\w+\s*:\s*u32\s*=', code):
                    continue  # a definition, not a use
                labels = frame_spans(code)
                for f in forms:
                    at = code.find(f)
                    while at != -1:
                        if not in_spans(at, labels):
                            entry_hit = "%s:%d" % (rel, i)
                            break
                        at = code.find(f, at + 1)
                    if entry_hit:
                        break
                if entry_hit:
                    break
                if names:
                    for m in re.finditer(r'\b(%s)\b' % '|'.join(sorted(names)), code):
                        if not in_spans(m.start(), labels):
                            entry_hit = "%s:%d" % (rel, i)
                            break
                    if entry_hit:
                        break
            if entry_hit:
                break
        if entry_hit is not None:
            routes.append("entry")
            detail.append("entry %s" % entry_hit)
        if not routes:
            routes.append("none")
            detail.append("")
        rows.append((subsystem, addr, name, "+".join(routes), " ; ".join(d for d in detail if d)))
    out = ["subsystem\taddr\tname\tstatic\tdetail"]
    for subsystem, addr, name, static, detail in rows:
        out.append("%s\t0x%08x\t%s\t%s\t%s" % (subsystem, addr, name, static, detail))
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
