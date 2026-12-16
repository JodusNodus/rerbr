#!/usr/bin/env bash
# usage: scripts/same-boot.sh [BASE_REV]
#
# Whether this checkout's boot produces the same typed state as BASE_REV's (default main), for the
# imageless-boot slices (notes/status.md "Next" 5): both builds run `rbr-standalone --boot-digest` over a
# boot matrix (maps, car slots and packs, damage fresh and carried, tyres, a setup, a school lesson, a
# championship stage) and the digests are compared section by section (`case section SAME|DIFFERENT`, the
# first 120 steps as one aggregated line unless one differs). Prints `same-boot: PASS|FAIL`. The base
# binary is cached once per commit in /tmp/same-boot (a detached worktree, removed after); builds use the
# `gate` profile when defined, else `release`, as scripts/same-build.sh. A base that predates
# `--boot-digest` has only the digest tool's files overlaid from this tree (the tool reads the boot, it
# does not change it) so the branch that introduces it still proves itself against its parent. Cases whose
# input is not installed are skipped and say so. Needs dev.env's RBR_DATA and RBR_NGP_PHYSICS; RBR_RSF and
# RBR_RECORDINGS add the RSF, pack, BTB and setup cases. SAME_BOOT_JOBS (default 4) caps the side-by-side
# runs. Goes through scripts/heavy.sh itself, like the other checks.
set -uo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root" || exit 1
source scripts/dev-env.sh
: "${RBR_DATA:?same-boot: RBR_DATA unset (dev.env)}" "${RBR_NGP_PHYSICS:?same-boot: RBR_NGP_PHYSICS unset (dev.env)}"
jobs=${SAME_BOOT_JOBS:-4}
work=/tmp/same-boot
mkdir -p "$work"

base_rev=$(git rev-parse "${1:-main}") || exit 1
base_short=${base_rev:0:12}
# The digest tool's own paths, overlaid on a base that has no `--boot-digest` yet (see the header).
tool_paths=(crates/rbr-physics/src/store crates/rbr-physics/src/collision/layout/cell_links.rs
    crates/rbr-physics/src/entities/layout/table.rs crates/rbr-physics/src/step/read/world.rs
    crates/rbr-standalone/src)
has_flag() { git show "$1:crates/rbr-standalone/src/args.rs" 2>/dev/null | grep -q 'boot-digest'; }
if has_flag "$base_rev"; then
    cache_key=$base_short
else
    tool_hash=$( { git diff "$base_rev" -- "${tool_paths[@]}"; for f in $(git ls-files --others --exclude-standard -- "${tool_paths[@]}"); do cat "$f"; done; } |
        sha256sum | cut -c1-12 )
    cache_key=$base_short-$tool_hash
fi
base_bin=$work/bin-base-$cache_key
if [ ! -x "$base_bin" ]; then
    tree=$work/base-$cache_key
    git worktree remove --force "$tree" 2>/dev/null || true
    rm -rf "$tree"
    git worktree add -q --detach "$tree" "$base_rev" || exit 1
    if ! has_flag "$base_rev"; then
        # Overlay the tool: every file this tree changed under the tool paths since the base (plus new ones).
        while IFS= read -r f; do
            [ -n "$f" ] || continue
            if [ -f "$f" ]; then
                mkdir -p "$tree/$(dirname "$f")"
                cp "$f" "$tree/$f"
            else
                rm -f "$tree/$f"
            fi
        done < <( { git diff --name-only "$base_rev" -- "${tool_paths[@]}"; git ls-files --others --exclude-standard -- "${tool_paths[@]}"; } | sort -u )
        echo "same-boot: base $base_short predates --boot-digest; its build carries the tool overlaid from this tree"
    fi
    built=
    if grep -q '^\[profile\.gate\]' "$tree/Cargo.toml" 2>/dev/null; then
        (cd "$tree" && CARGO_TARGET_DIR=$work/target-base cargo build --profile gate -q -p rbr-standalone) &&
            cp "$work/target-base/gate/rbr-standalone" "$base_bin" && built=1
    else
        (cd "$tree" && CARGO_TARGET_DIR=$work/target-base cargo build --release -q -p rbr-standalone) &&
            cp "$work/target-base/release/rbr-standalone" "$base_bin" && built=1
    fi
    git worktree remove --force "$tree"
    [ -n "$built" ] && [ -x "$base_bin" ] || { echo "same-boot: the base $base_short does not build"; exit 1; }
fi
profile=gate
grep -q '^\[profile\.gate\]' Cargo.toml 2>/dev/null || profile=release
cargo build --profile "$profile" -q -p rbr-standalone --bin rbr-standalone ||
    { echo "same-boot: this checkout does not build"; exit 1; }
new_bin=$work/bin-new-$$
cp "target/$profile/rbr-standalone" "$new_bin"
out=$work/out-$$
mkdir -p "$out/base" "$out/new" "$out/logs"
trap 'rm -rf "$out" "$new_bin"' EXIT
echo "base $base_short, new $(git rev-parse --short=12 HEAD)$(git diff --quiet HEAD || echo ' (uncommitted changes)')"

# The matrix: tab-separated cases (name, then rbr-standalone args). A case whose input is missing is
# skipped with a line saying so.
started=$SECONDS
cases=$out/cases.tsv
: >"$cases"
add_case() {
    local name=$1
    shift
    { printf '%s' "$name"; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >>"$cases"
}
add_case map11 --stage track-11_O --car 5 --weather 0
add_case map54 --stage track-54_E --car 5 --weather 0
add_case map41 --stage track-41_O --car 5 --weather 2
for car in 0 1 2 3 4 5 6 7; do
    add_case slot$car --stage track-54_E --car "$car" --weather 0
done
for tyre in 0 1 2 3 4 5 6; do
    add_case tyre$tyre --stage track-54_E --car 5 --weather 0 --tyre "$tyre"
done
for level in off safe reduced realistic; do
    add_case damage-$level --stage track-54_E --car 5 --weather 0 --damage "$level"
done
# Carried damage: a file with a few worn wheels (the boot test's words, in the file's CopyFrom order).
damage_in=$out/damage-in.bin
python3 - "$damage_in" <<'PY'
import struct, sys
words = [0] * (2 * 64 + 0xFA)
def set_tail(offset, value):
    words[128 + (offset - 0x3A0C) // 4] = value & 0xFFFFFFFF
def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]
for k in range(4):
    set_tail(0x3CE4 + 8 * k + 4, bits(k * 0.25))
    for off, v in [(0, (k + 1) * 0.1), (4, (k + 1) * 0.05), (8, k * 0.2), (0x10, (k - 1.5) * 0.25)]:
        set_tail(0x3C04 + 0x38 * k + off, bits(v))
    for sector in range(8):
        set_tail(0x3D04 + 0x20 * k + 4 * sector, bits((k * 8 + sector) / 32.0))
open(sys.argv[1], "wb").write(struct.pack("<%dI" % len(words), *words))
PY
for level in off safe reduced realistic; do
    add_case carried-$level --stage track-54_E --car 5 --weather 0 --damage "$level" --damage-in "$damage_in"
done
add_case championship --stage track-54_E --car 5 --weather 0 --championship rookie
add_case school0 --school 0

setup_file=${RBR_RECORDINGS:-}/rsf/drive2/5/setup.lsp
if [ -f "$setup_file" ]; then
    add_case setup --stage track-10_O --rsf-car 55 --weather 2 --tyre 6 --setup "$setup_file"
else
    echo "setup SKIPPED (no $setup_file)"
fi

if [ -n "${RBR_RSF:-}" ] && [ -d "${RBR_RSF:-}/Maps" ]; then
    if ls -d "$RBR_RSF"/Maps/504-* >/dev/null 2>&1; then
        add_case rsf504 --rsf-stage 504 --rsf-root "$RBR_RSF" --car 5 --weather 0
    else
        echo "rsf504 SKIPPED (no RSF stage 504 under $RBR_RSF/Maps)"
    fi
    # The packs the spec-drive check drives (RSF ids 55 and 24, as the gate runs them), on the three surfaces.
    for pack in 55 24; do
        add_case pack$pack-snow --stage track-11_O --rsf-car "$pack" --weather 0
        add_case pack$pack-tarmac --stage track-41_O --rsf-car "$pack" --weather 2
        add_case pack$pack-gravel --stage track-54_E --rsf-car "$pack" --weather 0
    done
else
    echo "rsf504 SKIPPED (RBR_RSF unset or its Maps folder missing)"
    echo "packs SKIPPED (RBR_RSF unset or its Maps folder missing)"
fi

btb_stage=
for lbs in "$HOME"/.local/share/rerbr/btb/*/track-*_M.lbs; do
    [ -f "$lbs" ] && { btb_stage=${lbs%.lbs}; break; }
done
if [ -n "$btb_stage" ]; then
    add_case btb --stage "$btb_stage" --btb 41 --surface gravel --car 5 --weather 0
else
    echo "btb SKIPPED (no prepared BTB stage under ~/.local/share/rerbr/btb)"
fi

# Every (side, case) run, side by side under the heavy scope's memory cap.
tasks=$out/tasks.tsv
while IFS=$'\t' read -r name rest; do
    printf 'base\t%s\t%s\n' "$name" "$rest" >>"$tasks"
    printf 'new\t%s\t%s\n' "$name" "$rest" >>"$tasks"
done <"$cases"
run_task() {
    local side=$1 name=$2
    shift 2
    local bin=$base_bin
    [ "$side" = new ] && bin=$new_bin
    timeout 300 "$bin" --boot --data "$RBR_DATA" --ngp-physics "$RBR_NGP_PHYSICS" "$@" \
        --boot-digest "$out/$side/$name.txt" >"$out/logs/$side-$name.log" 2>&1
    echo $? >"$out/logs/$side-$name.rc"
}
export base_bin new_bin out RBR_DATA RBR_NGP_PHYSICS
export -f run_task
xargs -d '\n' -P "$jobs" -n1 -a "$tasks" bash -c 'IFS=$'"'"'\t'"'"' read -ra f <<<"$0"; run_task "${f[@]}"' 2>/dev/null || true

fail=0
python3 - "$out" "$cases" <<'PY' || fail=1
import os, sys
out, cases = sys.argv[1], sys.argv[2]
fail = 0
names = [line.split("\t", 1)[0] for line in open(cases) if line.strip()]
for name in names:
    def load(side):
        rc_file = os.path.join(out, "logs", f"{side}-{name}.rc")
        log = os.path.join(out, "logs", f"{side}-{name}.log")
        try:
            rc = int(open(rc_file).read().strip())
        except Exception:
            rc = -1
        path = os.path.join(out, side, name + ".txt")
        digest = {}
        order = []
        if os.path.exists(path):
            for line in open(path):
                parts = line.split()
                if len(parts) == 2:
                    key, digest[key] = parts[0], parts[1]
                elif len(parts) == 3 and parts[0] == "step":
                    key, digest[key] = f"step {parts[1]}", parts[2]
                else:
                    continue
                order.append(key)
        return rc, digest, order, log
    brc, base, border, blog = load("base")
    nrc, new, norder, nlog = load("new")
    if brc != 0 or nrc != 0 or not base or not new:
        print(f"{name} ERROR (base rc {brc}, new rc {nrc})")
        for tag, log in (("base", blog), ("new", nlog)):
            if os.path.exists(log):
                tail = open(log).read().splitlines()[-3:]
                for line in tail:
                    print(f"    {tag}: {line}")
        fail = 1
        continue
    keys = border + [k for k in norder if k not in base]
    steps_bad = []
    for key in keys:
        if key.startswith("step "):
            if base.get(key) != new.get(key):
                steps_bad.append(key)
            continue
        if base.get(key) is not None and base.get(key) == new.get(key):
            print(f"{name} {key} SAME")
        else:
            print(f"{name} {key} DIFFERENT")
            fail = 1
    if steps_bad:
        for key in steps_bad:
            print(f"{name} {key} DIFFERENT")
        fail = 1
    else:
        print(f"{name} steps SAME")
sys.exit(fail)
PY
echo "same-boot: $((SECONDS - started)) s"
[ $fail = 0 ] && echo "same-boot: PASS" || echo "same-boot: FAIL"
exit $fail
