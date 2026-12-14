#!/bin/bash
# The Rust checks a report or merge needs, in one run: fmt --check, then clippy -D warnings and the tests for the
# crates this change touches and the crates that depend on them. Niced, RUST_CHECK_JOBS cargo jobs (default half the CPUs, at least 4). The test step builds the test
# targets (--tests: the lib, bins and tests, no examples, which clippy --all-targets checks; the workspace has no doc
# tests) and runs the binaries side by side, each in its package's directory as cargo test does. Prints one line per
# check and a final PASS/FAIL; the full output of a failing check is in /tmp/rust-check-<pid>-<name>.txt (per run, so
# parallel runs by several workers don't overwrite each other).
# The change is HEAD against its merge base with main (on main itself: against HEAD^1, the merge's first parent), or
# against RUST_CHECK_BASE. A change to Cargo.toml or Cargo.lock checks every crate.
# A base, diff or cargo tree that fails is a FAIL, not an empty change.
# RUST_CHECK_ALL=1 checks every crate (the daily full run).
# The tests read RBR_DATA, RBR_PATCH, RBR_RECORDINGS and the others in docs/development.md "Set up"; unset, the tests
# that need them skip, and the first line names them.
# When rbr-input is checked, input_check replays every RSF session in $RBR_RECORDINGS/rsf that has a profile and car
# control calls (notes/verification.md, "Input chain check").
# Usage: scripts/rust-check.sh [--direct | --batch]
# With --direct, checks only the crates directly touched by the diff (skipping reverse dependents). With --batch (a
# merger's run per batch of merges into a long-lived branch): clippy over the touched crates and their dependents, the
# tests of the touched crates only. Without flags (before merging to main): clippy and tests over both.
set -uo pipefail
# One heavy run at a time, in its own memory-capped scope (scripts/heavy.sh).
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
source scripts/dev-env.sh
direct=0
batch=0
while [ $# -gt 0 ]; do
    case $1 in
    --direct) direct=1 ;;
    --batch) batch=1 ;;
    *) echo "usage: scripts/rust-check.sh [--direct | --batch]" >&2; exit 2 ;;
    esac
    shift
done
fail=0
renice -n 10 $$ >/dev/null # every check niced
cpus=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 8)
jobs=${RUST_CHECK_JOBS:-$((cpus / 2 > 4 ? cpus / 2 : 4))}


check() {
    local name=$1
    shift
    if "$@" > "/tmp/rust-check-$$-$name.txt" 2>&1; then
        echo "$name: ok"
        rm -f "/tmp/rust-check-$$-$name.txt"
    else
        echo "$name: FAIL (/tmp/rust-check-$$-$name.txt)"
        fail=1
    fi
}

# tests CRATES...: the test binaries built once, then run $jobs at a time (cargo test runs them one by one), each in
# its package's directory; the outputs in build order. A failing build or binary fails the step.
tests() {
    local dir status=0
    dir=$(mktemp -d /tmp/rust-check-$$-tests-XXXXXX) || return 1
    cargo test -j "$jobs" "$@" --tests --no-run -q --message-format=json-render-diagnostics \
        >"$dir/build.json" || { rm -rf "$dir"; return 1; }
    # "<n> <package dir> <binary>" NUL-separated, from the test artifacts cargo built.
    python3 -I -c '
import json, os, sys
n = 0
for line in open(sys.argv[1]):
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m.get("executable"):
        sys.stdout.write("%d\0%s\0%s\0" % (n, os.path.dirname(m["manifest_path"]), m["executable"]))
        n += 1
' "$dir/build.json" | xargs -0 -n 3 -P "$jobs" sh -c 'cd "$2" && "$3" -q >"$0/$1.txt" 2>&1 ||
        { echo "$3: exit $?" >>"$0/$1.txt"; exit 1; }' "$dir" || status=1
    for out in $(ls "$dir" | grep -E '^[0-9]+\.txt$' | sort -n); do cat "$dir/$out"; done
    rm -rf "$dir"
    return $status
}

# Crates kept off rbr-physics by construction (notes/physical-car.md, "Crates and dependency rules"): a crate
# listed here must not reach rbr-physics through its normal dependencies. The physical car also never reads a
# spec's simulator namespaces (no_namespaces below).
no_rbr_physics() {
    local crate tree
    for crate in rerbr-car-contract rerbr-tyre-model rerbr-car-physics rerbr-car-tests rerbr-contacts; do
        tree=$(cargo tree -p "$crate" -e normal --prefix none) || { echo "$crate: cargo tree failed"; return 1; }
        if grep -q '^rbr-physics ' <<<"$tree"; then
            echo "$crate depends on rbr-physics (normal deps):"
            grep '^rbr-physics ' <<<"$tree"
            return 1
        fi
    done
}

# The physical car reads the spec's core only (notes/physical-car.md, "Rules, by construction"): the one
# allowed mention of the namespaces field is `build` dropping it at the entry in the crate's lib.rs.
no_namespaces() {
    local hits stray
    hits=$(grep -rn 'namespaces' crates/rerbr-car-physics/src || true)
    stray=$(grep -v 'src/lib.rs:.*namespaces: Default::default()' <<<"$hits" || true)
    if [ -n "$stray" ]; then
        echo "rerbr-car-physics mentions namespaces outside build's drop at the entry:"
        echo "$stray"
        return 1
    fi
}

if [ -z "${RUST_CHECK_BASE:-}" ]; then
    for ref in main origin/main; do
        git rev-parse -q --verify "$ref^{commit}" >/dev/null && break
    done
    RUST_CHECK_BASE=$(git merge-base HEAD "$ref") ||
        { echo "rust-check: FAIL (no merge base with $ref; set RUST_CHECK_BASE)"; exit 1; }
fi
base=$RUST_CHECK_BASE
[ "$base" = "$(git rev-parse HEAD)" ] && base=$(git rev-parse HEAD^1)
changed=$(git diff --name-only "$base" -- Cargo.toml Cargo.lock crates) ||
    { echo "rust-check: FAIL (git diff against $base)"; exit 1; }
all=${RUST_CHECK_ALL:-0}
# The workspace manifest, or a lock change no crate manifest explains (a dependency update), touches every crate.
grep -qx 'Cargo.toml' <<<"$changed" && all=1
grep -qx 'Cargo.lock' <<<"$changed" && ! grep -qE '^crates/(rbr|rerbr)-[a-z-]+/Cargo\.toml$' <<<"$changed" && all=1

crates=()
touched=()
if [ "$all" = 1 ]; then
    crates=(--workspace)
    touched=(--workspace)
else
    dependents=""
    for crate in $(sed -n 's|^crates/\([a-z]*-[a-z-]*\)/.*|\1|p' <<<"$changed" | sort -u); do
        [ -d "crates/$crate" ] || continue # a deleted crate has no dependents left to check
        [[ $crate =~ ^(rbr|rerbr)- ]] && touched+=(-p "$crate")
        if [ "$direct" = 1 ]; then
            dependents+=$'\n'$crate
        else
            tree=$(cargo tree -q -i "$crate" --workspace -e normal,dev --prefix none --format '{p}') ||
                { echo "rust-check: FAIL (cargo tree -i $crate)"; exit 1; }
            dependents+=$'\n'$tree
        fi
    done
    for crate in $(cut -d' ' -f1 <<<"$dependents" | grep -E '^(rbr|rerbr)-' | sort -u); do crates+=(-p "$crate"); done
fi

unset_vars=$(for v in RBR_DATA RBR_PATCH RBR_RECORDINGS RBR_NGP_PHYSICS RBR_NGP RBR_RSF RBR_SAVES; do
    [ -n "${!v:-}" ] || echo "$v"; done | paste -sd' ' -)
[ -z "$unset_vars" ] || echo "unset, their tests skip: $unset_vars"
tested=(${crates[@]+"${crates[@]}"})
[ "$batch" = 1 ] && tested=(${touched[@]+"${touched[@]}"})
echo "scope: ${crates[*]:-no crates} against $(git rev-parse --short "$base")"
[ "$batch" = 1 ] && echo "tests: ${tested[*]:-no crates}"
check fmt cargo fmt --all --check
if [ ${#crates[@]} -gt 0 ]; then
    check clippy cargo clippy -j "$jobs" "${crates[@]}" --all-targets -q -- -D warnings
fi
if [ ${#tested[@]} -gt 0 ]; then
    check test tests "${tested[@]}"
fi
check no-rbr-physics no_rbr_physics
check no-namespaces no_namespaces
input_sessions() {
    cargo build -j "$jobs" --profile gate -q -p rbr-input --bin input_check || return 1
    find "$RBR_RECORDINGS"/rsf -mindepth 1 -maxdepth 1 -type d -print0 |
        xargs -0 -n 1 -P "$jobs" sh -c 'target/gate/input_check "$1"; s=$?; [ "$s" = 0 ] || [ "$s" = 3 ]' _
}
if [ -d "${RBR_RECORDINGS:-}/rsf" ] && { [ "$all" = 1 ] || [[ " ${crates[*]} " == *" rbr-input "* ]]; }; then
    export -f input_sessions; export jobs
    check input_check bash -c input_sessions
fi

[ $fail = 0 ] && echo "rust-check: PASS" || echo "rust-check: FAIL"
exit $fail
