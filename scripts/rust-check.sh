#!/bin/bash
# The checks of every merge, in one run: the guide's rules (guide-check.sh), fmt --check, clippy -D warnings for the
# crates this change touches and the crates that depend on them, and the touched crates' tests. The dependents' tests
# and the driving gate are the daily check's (daily-check.sh), whose last result on main ends this one's output. Niced,
# RUST_CHECK_JOBS cargo jobs (default three quarters of the CPUs, at least 4; memory, not the CPUs, bounds it: the run's
# scope is capped, scripts/heavy.sh). The
# test step builds the test targets (--tests: the lib, bins and tests, no examples, which clippy --all-targets checks;
# the workspace has no doc tests) and runs the binaries side by side (scripts/test.sh). Prints one line per
# check and a final PASS/FAIL; the full output of a failing check is in /tmp/rust-check-<pid>-<name>.txt (per run, so
# parallel runs by several workers don't overwrite each other).
# The change is HEAD against its merge base with main (on main itself: against HEAD^1, the merge's first parent), or
# against RUST_CHECK_BASE. A change to Cargo.toml or Cargo.lock checks every crate.
# A base, diff or cargo tree that fails is a FAIL, not an empty change.
# RUST_CHECK_ALL=1 checks and tests every crate (daily-check.sh).
# Default checks use repository data. --compat loads dev.env for compatibility tests and input-session replays.
# Usage: scripts/rust-check.sh [--direct] [--compat]
# With --direct, clippy skips the dependents too.
set -uo pipefail
# One heavy run at a time, in its own memory-capped scope (scripts/heavy.sh).
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
compat=()
direct=0
while [ $# -gt 0 ]; do
    case $1 in
    --direct) direct=1 ;;
    --compat) compat=(--compat) ;;
    *) echo "usage: scripts/rust-check.sh [--direct] [--compat]" >&2; exit 2 ;;
    esac
    shift
done
if [ ${#compat[@]} -gt 0 ]; then
    source scripts/dev-env.sh
    unset_vars=$(for var in RBR_DATA RBR_PATCH RBR_RECORDINGS RBR_NGP_PHYSICS RBR_NGP RBR_RSF RBR_SAVES; do
        [ -n "${!var:-}" ] || echo "$var"; done | paste -sd' ' -)
    [ -z "$unset_vars" ] || echo "unset, their compatibility tests skip: $unset_vars"
else
    source scripts/test-data-env.sh
    echo "core checks use repository data"
fi
fail=0
renice -n 10 $$ >/dev/null # every check niced
cpus=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 8)
jobs=${RUST_CHECK_JOBS:-$((cpus * 3 / 4 > 4 ? cpus * 3 / 4 : 4))}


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

# The physical car's glue in rbr-standalone reads the world through rbr-world (WorldHandle) and the frame
# types through rbr-recording, never rbr-physics: the world split's end state (notes/physical-car.md,
# "Crates and dependency rules").
# Nor through another crate: every crate the glue names must not depend on rbr-physics, but rbr-ngp-car, NGP's
# importer, which turns a pack into a spec once at load with NGP's suspension geometry (the importer is NGP's by
# design, notes/decisions-archive.md 2026-12-10; no NGP code steps the physical car).
no_rbr_physics_in_glue() {
    local glue=(crates/rbr-standalone/src/physics/physical crates/rbr-standalone/src/physics/world_boot.rs
        crates/rbr-standalone/src/physics/contacts.rs crates/rbr-standalone/src/autopilot/physical.rs)
    local hits crate tree
    hits=$(grep -rn 'rbr_physics' "${glue[@]}" || true)
    if [ -n "$hits" ]; then
        echo "the physical glue mentions rbr_physics:"
        echo "$hits"
        return 1
    fi
    for crate in $(grep -rhoE '\b(rbr|rerbr)_[a-z_]+::' "${glue[@]}" | sed 's/::$//; s/_/-/g' | sort -u); do
        [ "$crate" = rbr-ngp-car ] && continue
        tree=$(cargo tree -p "$crate" -e normal --prefix none 2>/dev/null) || continue
        if grep -q '^rbr-physics ' <<<"$tree"; then
            echo "the physical glue uses $crate, which depends on rbr-physics"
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

# The locked physics outcomes (notes/verification.md), whatever the change touches: the tyres' data lies in no crate, and
# a merge does not test the dependents of the ones it touches. They move only with a new PHYSICAL_VERSION: one that gives
# another value than at the base, or is gone, needs it; a new outcome or another bound does not.
physics_outcomes() {
    local file=data/physics-outcomes.csv list=crates/rbr-recording/src/physics.rs was now moved
    scripts/checks-car.sh || { echo "they need the checks' car"; return 1; }
    cargo test -j "$jobs" -q -p rerbr-car-physics --test all outcomes || return 1
    git cat-file -e "$base:$file" 2>/dev/null || return 0 # none locked at the base
    was=$(git show "$base:$list" | grep '^const PHYSICAL_VERSION') && now=$(grep '^const PHYSICAL_VERSION' "$list") ||
        { echo "no PHYSICAL_VERSION in $list"; return 1; }
    [ "$was" = "$now" ] || return 0
    moved=$(awk -F, 'NR == FNR { now[$1] = $2; next } now[$1] != $2 { print $1 ": " $2 " -> " now[$1] }' \
        "$file" <(git show "$base:$file")) || return 1
    [ -z "$moved" ] || { echo "physics outcomes moved, and it is still $now"; echo "$moved"; return 1; }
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

echo "scope: ${crates[*]:-no crates} against $(git rev-parse --short "$base")"
echo "tests: ${touched[*]:-no crates}"
check guide scripts/guide-check.sh "$base"
check fmt cargo fmt --all --check
if [ ${#crates[@]} -gt 0 ]; then
    check clippy cargo clippy -j "$jobs" "${crates[@]}" --all-targets -q -- -D warnings
fi
if [ ${#touched[@]} -gt 0 ]; then
    check test env RBR_TEST_JOBS="$jobs" scripts/test.sh ${compat[@]+"${compat[@]}"} --tests "${touched[@]}" -- -q
fi
check no-rbr-physics no_rbr_physics
check no-namespaces no_namespaces
check physics-outcomes physics_outcomes
check no-rbr-physics-in-glue no_rbr_physics_in_glue
input_sessions() {
    cargo build -j "$jobs" --profile gate -q -p rbr-input --bin input_check || return 1
    find "$RBR_RECORDINGS"/rsf -mindepth 1 -maxdepth 1 -type d -print0 |
        xargs -0 -r -n 1 -P "$jobs" sh -c 'target/gate/input_check "$1"; s=$?; [ "$s" = 0 ] || [ "$s" = 3 ]' _
}
# The NGP gate (frozen port) when the change touches rbr-physics or a crate it builds on (but for the physics' version
# list: a new Physical version does not change NGP's), and the installed NGP physics and RallySimFans install it
# replays with are set in dev.env; else it says why it skipped.
ngp_crates=$(cargo tree -q -p rbr-physics -e normal --prefix none --format '{p}' | cut -d' ' -f1 | sort -u)
ngp_touched=$all
for crate in $ngp_crates; do
    grep -v '^crates/rbr-recording/src/physics.rs$' <<<"$changed" | grep -q "^crates/$crate/" && ngp_touched=1
done
if [ "$ngp_touched" = 1 ]; then
    if (source scripts/dev-env.sh && [ -f "${RBR_NGP_PHYSICS:-}" ] && [ -d "${RBR_RSF:-}" ]); then
        check ngp-gate scripts/ngp-playground-check.sh
    else
        echo "ngp-gate: skipped (set RBR_NGP_PHYSICS and RBR_RSF in dev.env)"
    fi
fi
if [ ${#compat[@]} -gt 0 ] && [ -n "${RBR_RECORDINGS:-}" ] && [ -d "$RBR_RECORDINGS/rsf" ] && { [ "$all" = 1 ] || [[ " ${crates[*]} " == *" rbr-input "* ]]; }; then
    export -f input_sessions; export jobs
    check input_check bash -c input_sessions
fi

[ "${RUST_CHECK_ALL:-0}" = 1 ] || scripts/daily-check.sh --status
[ $fail = 0 ] && echo "rust-check: PASS" || echo "rust-check: FAIL"
exit $fail
