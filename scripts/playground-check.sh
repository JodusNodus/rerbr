#!/usr/bin/env bash
# Drive the built-in Golf over Playground using only repository data.
set -euo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || ${1:-} != "" && ${1:-} != --regression ]]; then
    echo "usage: scripts/playground-check.sh [--regression]" >&2
    exit 2
fi
source scripts/test-data-env.sh
unset RERBR_TRACE_WHEELS
cargo build --quiet --release -p rbr-standalone
id=vw-golf-ii-gti-16v-gra
car=data/cars/$id
mkdir -p target/playground-tests
out=$(mktemp -d "$PWD/target/playground-tests/golf-XXXXXX")
mkdir "$out/empty"
report_failure() {
    local status=$?
    if ((status != 0)); then
        echo "Playground check failed. See $out" >&2
    fi
}
trap report_failure EXIT

drive() {
    local course=$1 speed=$2 label=$3 stage
    stage=$(scripts/playground-stage.sh "$course")
    if ! target/release/rbr-standalone --boot --btb 41 --surface gravel --stage "$stage" \
        --data "$out/empty" --physics physical --car-spec "$car/car.json" --car-model "$car/Cars/$id/$id.sgc" \
        --steps 50000 --top-speed "$speed" --autopilot "$out/$label.trace" > "$out/$label.log" 2>&1 ||
        ! grep -q 'steps driven, finish reached,' "$out/$label.log" || [[ ! -s $out/$label.trace ]]; then
        tail -10 "$out/$label.log" >&2
        return 1
    fi
    printf '%s: ' "$label"
    tail -1 "$out/$label.log"
}

if [[ ${1:-} == --regression ]]; then
    export RERBR_TRACE_WHEELS=1
    drive verification 20 mixed
    drive verification 20 mixed-repeat
    cmp "$out/mixed.trace" "$out/mixed-repeat.trace"
    echo "mixed: repeat trace identical"
    drive smooth 20 smooth
    drive washboard 20 washboard
    drive jumps 30 jumps
    python3 -I scripts/playground-verdict.py "$out"
else
    drive verification 20 mixed
fi
rm -r -- "$out"
