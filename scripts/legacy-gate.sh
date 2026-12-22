#!/bin/bash
# The physics gate in one command: a release build of rbr-standalone (and rsf-settings), then
# drive2 attempt 5 through harness/rsf_compare.py --fast --stop-on-diff (skips the 1.4 GB FRM1 trace and
# PNG plots, checks every step and STA1, fails fast on the first diff). PASS when it prints physics PASS
# 84084/84084 and exits 0. NGP 7's port is frozen (tag ngp-frozen); this drive is its one regression check,
# run when a change touches rbr-physics, the world or the step.
# --quick is accepted and does the same run, so existing habits don't break.
# With --perf BASE_BIN, after the drive: the step's cost of this release build against BASE_BIN
# (scripts/perf-step.sh, 3 runs), no verdict.
# Prints one line per check and a final PASS/FAIL (exit 1). A check's full output is in /tmp/legacy-gate-<pid>-<name>.txt,
# kept when it fails. scripts/rust-check.sh stays a separate run (fmt, clippy, tests).
# Needs RBR_RECORDINGS, RBR_DATA, RBR_PATCH, RBR_NGP_PHYSICS, RBR_RSF (dev.env). PY is the Python, default this checkout's .venv, else the main checkout's.
# Usage: scripts/legacy-gate.sh [--quick] [--perf BASE_BIN]
set -uo pipefail
# One heavy run at a time, in its own memory-capped scope (scripts/heavy.sh).
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
source scripts/dev-env.sh
usage='usage: scripts/legacy-gate.sh [--quick] [--perf BASE_BIN]'
perf=""
while [ $# -gt 0 ]; do
    case $1 in
    --perf) perf=${2:?$usage}; shift ;;
    --quick) ;;
    *) echo "$usage" >&2; exit 2 ;;
    esac
    shift
done
missing=""
for v in RBR_RECORDINGS RBR_DATA RBR_PATCH RBR_NGP_PHYSICS RBR_RSF; do [ -n "${!v:-}" ] || missing+=" $v"; done
[ -z "$missing" ] || { echo "legacy-gate: FAIL (unset:$missing; docs/development.md \"Set up\")"; exit 1; }
if [ -z "${PY:-}" ]; then
    PY=.venv/bin/python
    [ -x "$PY" ] || PY=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.venv/bin/python
fi
[ -x "$PY" ] || { echo "legacy-gate: FAIL (no Python at $PY; set PY)"; exit 1; }
[ -z "$perf" ] || [ -x "$perf" ] || { echo "legacy-gate: FAIL (--perf: no binary $perf)"; exit 1; }
fail=0
renice -n 10 $$ >/dev/null # every check niced

standalone_bin=target/release/rbr-standalone
settings_bin=target/release/rsf-settings

out=$(mktemp -d /tmp/legacy-gate-XXXXXX)
trap 'rm -rf "$out"' EXIT

# start NAME CMD...: runs CMD in the background into /tmp/legacy-gate-<pid>-NAME.txt; finish NAME VERDICT_CMD waits for
# it, and VERDICT_CMD (the log and the exit status) prints the line shown after "NAME:", exiting non-zero for a FAIL.
# GATE_DRIVE_TIMEOUT (default 300 s) caps the drive so an infinite loop in a binding fails promptly instead of
# hanging the gate.
GATE_DRIVE_TIMEOUT=${GATE_DRIVE_TIMEOUT:-300}
run_timed() {
    local secs=$1
    shift
    "$@" &
    local cmd_pid=$!
    ( sleep "$secs" && kill -TERM "$cmd_pid" 2>/dev/null && sleep 2 && kill -KILL "$cmd_pid" 2>/dev/null ) &
    local dog_pid=$!
    wait "$cmd_pid"
    local st=$?
    # The watchdog's sleep first: killing the subshell alone leaves it running out its time.
    pkill -P "$dog_pid" 2>/dev/null
    kill "$dog_pid" 2>/dev/null
    wait "$dog_pid" 2>/dev/null || true
    if [ "$st" -eq 143 ] || [ "$st" -eq 137 ]; then
        echo "timed out after ${secs}s"
        return 124
    fi
    return "$st"
}
start() {
    local name=$1
    shift
    printf -v "began_${name//-/_}" %s "$SECONDS"
    "$@" >"/tmp/legacy-gate-$$-$name.txt" 2>&1 &
    printf -v "pid_${name//-/_}" %s "$!"
}
finish() {
    local name=$1 verdict=$2 log=/tmp/legacy-gate-$$-$1.txt status line pid=pid_${1//-/_} began=began_${1//-/_}
    wait "${!pid}"
    status=$?
    if line=$($verdict "$log" "$status"); then
        echo "$name: ok, $line ($((SECONDS - ${!began})) s)"
        rm -f "$log"
    else
        echo "$name: FAIL, $line ($log)"
        fail=1
    fi
}

built() { [ "$2" = 0 ] && echo release || { tail -1 "$1"; return 1; }; }

# rsf_compare's headline "attempt 5: <stage> | <physics> | ...": the physics column, PASS only with exit status 0.
standalone() {
    if [ "$2" = 124 ]; then
        echo "timed out (${GATE_DRIVE_TIMEOUT}s)"
        return 1
    fi
    local physics
    physics=$(sed -n 's/^attempt [0-9]*: [^|]*| \([^|]*\) |.*/\1/p' "$1" | head -1)
    physics=${physics% }
    echo "${physics:-no physics line}"
    [ "$2" = 0 ] && [[ $physics == PASS* ]]
}

start build cargo build --release -p rbr-standalone -p rbr-formats --bin rbr-standalone --bin rsf-settings
finish build built
[ "$fail" = 0 ] || { echo "legacy-gate: FAIL"; exit 1; }

start standalone run_timed "$GATE_DRIVE_TIMEOUT" "$PY" -I -B harness/rsf_compare.py "$RBR_RECORDINGS/rsf/drive2" \
    --attempt 5 --sections physics --fast --stop-on-diff --out "$out/drive2-5" \
    --standalone "$standalone_bin" --settings "$settings_bin" --keep-work
finish standalone standalone
[ "$fail" = 0 ] || { echo "legacy-gate: FAIL"; exit 1; }

if [ -n "$perf" ]; then
    # After the drive, so the counts run alone. perf-step.sh's last line, "B vs A: instructions ..."; only a run
    # that fails is a FAIL.
    perf_verdict() { tail -1 "$1"; [ "$2" = 0 ]; }
    start perf env PY="$PY" scripts/perf-step.sh "$perf" "$standalone_bin"
    finish perf perf_verdict
fi

[ "$fail" = 0 ] && echo "legacy-gate: PASS" || { echo "legacy-gate: FAIL"; exit 1; }
