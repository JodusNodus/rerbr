#!/bin/bash
# `cargo test`, with the test binaries run side by side instead of one by one: builds them once (`cargo test --no-run`),
# then runs RBR_TEST_JOBS of them at a time (default three quarters of the CPUs, at least 4), each in its package's
# directory as cargo test does, and prints their outputs in build order. Every binary runs (as --no-fail-fast); a
# failing build or binary fails the run. --compat loads dev.env for tests that use installed data, and runs at most 6
# binaries at a time: with that data the largest hold 4 to 8 GB each, and 24 side by side outgrow heavy.sh's memory cap.
# Fetches the checks' car first when it is not here (scripts/checks-car.sh); offline, its tests skip.
# Through scripts/heavy.sh (one heavy run at a time on this machine).
#   scripts/test.sh [--compat] CARGO_TEST_ARGS... [-- TEST_BINARY_ARGS...]
#   e.g. scripts/test.sh -p rbr-physics -p rbr-standalone -- live::tests
set -uo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
most=
if [ "${1:-}" = --compat ]; then
    shift
    most=6
    export RUST_TEST_THREADS=${RUST_TEST_THREADS:-$most} # a program holds all of a crate's data tests
    source scripts/dev-env.sh
else
    source scripts/test-data-env.sh
fi
scripts/checks-car.sh >/dev/null || echo "test.sh: no checks' car, so the tests that drive it skip" >&2
cpus=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 8)
jobs=${RBR_TEST_JOBS:-$((cpus * 3 / 4 > 4 ? cpus * 3 / 4 : 4))}
side_by_side=$((jobs < ${most:-jobs} ? jobs : ${most:-jobs}))
cargo_args=()
while [ $# -gt 0 ] && [ "$1" != -- ]; do
    cargo_args+=("$1")
    shift
done
[ $# -gt 0 ] && shift # the --; the rest goes to every test binary

status=0
dir=$(mktemp -d /tmp/rust-test-$$-XXXXXX) || exit 1
trap 'rm -rf "$dir"' EXIT
cargo test -j "$jobs" ${cargo_args[@]+"${cargo_args[@]}"} --no-run -q --message-format=json-render-diagnostics \
    >"$dir/build.json" || exit 1
# The binaries' own arguments, quoted for the runner's eval.
bin_args=
[ $# -gt 0 ] && bin_args=$(printf '%q ' "$@")
# "<n> <package dir> <binary>" NUL-separated, from the test artifacts cargo built.
python3 -I -c '
import json, os, sys
n = 0
for line in open(sys.argv[1]):
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m.get("executable"):
        sys.stdout.write("%d\0%s\0%s\0" % (n, os.path.dirname(m["manifest_path"]), m["executable"]))
        n += 1
' "$dir/build.json" | BIN_ARGS=$bin_args xargs -0 -n 3 -P "$side_by_side" bash -c 'echo "Running $3" >"$0/$1.txt"
    cd "$2" && eval "\"\$3\" $BIN_ARGS" >>"$0/$1.txt" 2>&1 || { echo "$3: exit $?" >>"$0/$1.txt"; exit 1; }' \
    "$dir" || status=1
for out in $(ls "$dir" | grep -E '^[0-9]+\.txt$' | sort -n); do cat "$dir/$out"; done
exit $status
