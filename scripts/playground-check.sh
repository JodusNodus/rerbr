#!/usr/bin/env bash
# Drive the checks' car, the published Golf (scripts/checks-car.sh), over Playground using only repository data.
# --regression drives every course side by side and checks the traces against data/playground-gate.csv;
# --rebaseline does the same and, when every metric is within its limits, writes the measured values as the baseline.
# Every run is on gravel tyres but `tarmac`, the mixed loop again on dry tarmac tyres.
set -euo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || ${1:-} != "" && ${1:-} != --regression && ${1:-} != --rebaseline ]]; then
    echo "usage: scripts/playground-check.sh [--regression | --rebaseline]" >&2
    exit 2
fi
source scripts/test-data-env.sh
unset RERBR_TRACE_WHEELS
cargo build --quiet --release -p rbr-standalone
car=$(scripts/checks-car.sh)
model=("$car"/Cars/*/*.sgc)
mkdir -p target/playground-tests
out=$(mktemp -d "$PWD/target/playground-tests/golf-XXXXXX")
# The game folder: nothing in it but an NGP.dll of no supported version, which the physical car must not read.
mkdir -p "$out/empty/Plugins"
echo unsupported > "$out/empty/Plugins/NGP.dll"
report_failure() {
    local status=$?
    if ((status != 0)); then
        echo "Playground check failed. See $out" >&2
    fi
}
trap report_failure EXIT

# await PID...: waits for every one, fails when any failed.
await() {
    local pid status=0
    for pid in "$@"; do wait "$pid" || status=1; done
    return $status
}

# drive COURSE SPEED LABEL TYRES: one autopilot run, its output in LABEL.log and LABEL.trace.
drive() {
    RBR_DATA="$out/empty" target/release/rbr-standalone --boot --btb 41 --surface "$4" --stage "$(<"$out/$1.stage")" \
        --data "$out/empty" --physics physical --car-spec "$car/car.json" --car-model "${model[0]}" \
        --steps 50000 --top-speed "$2" --autopilot "$out/$3.trace" > "$out/$3.log" 2>&1
}

# report LABEL: its summary line, or the end of its log when it did not reach the finish.
report() {
    if grep -q 'steps driven, finish reached,' "$out/$1.log" && [[ -s $out/$1.trace ]]; then
        echo "$1: $(tail -1 "$out/$1.log")"
    else
        echo "$1: did not finish" >&2
        tail -10 "$out/$1.log" >&2
        return 1
    fi
}

if [[ -n ${1:-} ]]; then
    export RERBR_TRACE_WHEELS=1
    courses=(verification smooth washboard jumps)
    runs=("verification 20 mixed gravel" "verification 20 mixed-repeat gravel" "verification 20 tarmac tarmac"
        "smooth 20 smooth gravel" "washboard 20 washboard gravel" "jumps 30 jumps gravel")
else
    courses=(verification)
    runs=("verification 20 mixed gravel")
fi
# The stages unpack once (the first takes the lock), then the drives side by side.
pids=()
for course in "${courses[@]}"; do
    scripts/playground-stage.sh "$course" > "$out/$course.stage" &
    pids+=($!)
done
await "${pids[@]}"
pids=()
for run in "${runs[@]}"; do
    drive $run &
    pids+=($!)
done
await "${pids[@]}" || true # report says which
status=0
for run in "${runs[@]}"; do
    read -r _ _ label _ <<<"$run"
    report "$label" || status=1
done
((status == 0))
if [[ -n ${1:-} ]]; then
    cmp "$out/mixed.trace" "$out/mixed-repeat.trace"
    echo "mixed: repeat trace identical"
    python3 -I scripts/playground-verdict.py "$out" ${1/--regression/}
fi
rm -r -- "$out"
