#!/bin/bash
# The physics gate in one command. Builds the binaries with the `gate` profile (`codegen-units = 16` for fast rebuilds;
# `--perf` uses `--release` so perf numbers stay apples-to-apples with release builds), then runs these side by side
# (niced), using `rsf_compare.py --fast --stop-on-diff` (skips the 1.4 GB FRM1 trace and PNG plots, checks every step
# and STA1, and fails fast on the first diff):
# - standalone: drive2 attempt 5 through rbr-standalone (harness/rsf_compare.py, physics section), PASS when it prints
#   physics PASS and exits 0 (84084/84084);
# - poison: a build with rbr-physics/poison into target/poison (a read of a typed-state word from the image while a step
#   holds it panics) and the drive with it, PASS as the standalone check;
# - poison-awd: ap-awd-wet (Evo IX N4 on map 41, realistic damage: parts detach, so the damage paths the drive2 drive
#   does not reach) through the same poison build to 40392 steps, beside the poison drive; GATE_NO_POISON_AWD=1 skips it;
# - aids: the drive's command again with every driving aid on, the paths drive2 (aids off) does not reach: PASS on exit
#   status 0, or 1 with no failure but the recording's (no stop, the time card and the application state equal;
#   headless/report.rs);
# - tarmac, retail and the driverless drives: the other NGP drives that run equal, PASS as the standalone check: drive1
#   attempt 2 (tarmac, Fiesta Rally3, recorded before GAM1's damage level, on off, with drive2 attempt 1's setup) to
#   48143 of its 103802 steps: the reinstalled stage 176 data differs from what it was recorded on past there, on every
#   tip (drift, not code) until drive1 is re-recorded; retail: ngp-pair1 (NGP 7.4.778, retail car slot 6 on map 54) to 13043, where its playback's controls end;
#   scripts/rsf-autopilot.sh's playbacks on realistic damage, each to where its controls end: fwd-gravel (Opel ADAM R2,
#   Tanner, test3/1's controls), rwd-gravel (BMW M3 E30, map 21, drive2/2's), fwd-tarmac (Peugeot 208 R2, map 41,
#   drive2/4's), awd-wet and rwd-wet (Evo IX N4 on map 41, Porsche 911 SC on map 43; rain, wet tyres; drive2/4's and
#   drive2/3's);
# - with --quick: a worker branch's one gate — builds and runs only the poison build on drive2/5 (the whole drive,
#   ~100 s; GATE_QUICK_STEPS shortens it for probing), skipping the normal build and the other drives;
# - with --perf BASE_BIN, after the others: the step's cost of this release build against BASE_BIN (scripts/perf-step.sh,
#   3 runs), no verdict.
# Prints one line per check and a final PASS/FAIL (exit 1). A check's full output is in /tmp/gate-<pid>-<name>.txt,
# kept when it fails. scripts/rust-check.sh stays a separate run (fmt, clippy, tests).
# Needs RBR_RECORDINGS, RBR_DATA, RBR_PATCH, RBR_NGP_PHYSICS, RBR_RSF (dev.env). PY is the Python, default this checkout's .venv, else the main checkout's.
# Usage: scripts/gate.sh [--quick] [--perf BASE_BIN]
set -uo pipefail
# One heavy run at a time, in its own memory-capped scope (scripts/heavy.sh).
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
source scripts/dev-env.sh
usage='usage: scripts/gate.sh [--quick] [--perf BASE_BIN]'
perf=""
quick=0
while [ $# -gt 0 ]; do
    case $1 in
    --perf) perf=${2:?$usage}; shift ;;
    --quick) quick=1 ;;
    *) echo "$usage" >&2; exit 2 ;;
    esac
    shift
done
missing=""
for v in RBR_RECORDINGS RBR_DATA RBR_PATCH RBR_NGP_PHYSICS RBR_RSF; do [ -n "${!v:-}" ] || missing+=" $v"; done
[ -z "$missing" ] || { echo "gate: FAIL (unset:$missing; docs/development.md \"Set up\")"; exit 1; }
if [ -z "${PY:-}" ]; then
    PY=.venv/bin/python
    [ -x "$PY" ] || PY=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.venv/bin/python
fi
[ -x "$PY" ] || { echo "gate: FAIL (no Python at $PY; set PY)"; exit 1; }
[ -z "$perf" ] || [ -x "$perf" ] || { echo "gate: FAIL (--perf: no binary $perf)"; exit 1; }
fail=0
renice -n 10 $$ >/dev/null # every check niced

profile=gate
profile_dir=gate
if [ -n "$perf" ]; then
    profile=release
    profile_dir=release
fi

# start NAME CMD...: runs CMD in the background into /tmp/gate-<pid>-NAME.txt; finish NAME VERDICT_CMD waits for
# it, and VERDICT_CMD (the log and the exit status) prints the line shown after "NAME:", exiting non-zero for a FAIL.
# GATE_DRIVE_TIMEOUT (default 300 s) caps each drive so an infinite loop in a binding fails promptly instead of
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
    "$@" >"/tmp/gate-$$-$name.txt" 2>&1 &
    printf -v "pid_${name//-/_}" %s "$!"
}
start_drive() {
    local name=$1
    shift
    start "$name" run_timed "$GATE_DRIVE_TIMEOUT" "$@"
}
finish() {
    local name=$1 verdict=$2 log=/tmp/gate-$$-$1.txt status line pid=pid_${1//-/_} began=began_${1//-/_}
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

standalone_bin=target/$profile_dir/rbr-standalone
settings_bin=target/$profile_dir/rsf-settings
poison_bin=target/poison/$profile_dir/rbr-standalone

out=$(mktemp -d /tmp/gate-XXXXXX)
trap 'rm -rf "$out"' EXIT

built() { [ "$2" = 0 ] && echo "$profile" || { tail -1 "$1"; return 1; }; }

drive() {
    local session=$1 attempt=$2
    shift 2
    "$PY" -I -B harness/rsf_compare.py "$RBR_RECORDINGS/rsf/$session" --attempt "$attempt" --sections physics \
        --fast --stop-on-diff --out "$out/$session-$attempt" \
        --standalone "$standalone_bin" --settings "$settings_bin" "$@"
}

poison_drive() {
    local extra=()
    [ "$quick" = 1 ] && extra=(--steps "${GATE_QUICK_STEPS:-84084}")
    "$PY" -I -B harness/rsf_compare.py "$RBR_RECORDINGS/rsf/drive2" --attempt 5 --sections physics \
        --fast --stop-on-diff --out "$out/poison" --standalone "$poison_bin" --settings "$settings_bin" \
        ${extra[@]+"${extra[@]}"}
}

poison_awd_drive() {
    local steps=40392
    [ "$quick" = 1 ] && steps=${GATE_QUICK_STEPS:-$steps}
    "$PY" -I -B harness/rsf_compare.py "$RBR_RECORDINGS/rsf/ap-awd-wet" --attempt 1 --sections physics \
        --fast --stop-on-diff --out "$out/poison-awd" --standalone "$poison_bin" --settings "$settings_bin" \
        --steps "$steps"
}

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

if [ "$quick" = 1 ]; then
    # The poison build alone, one build in a fresh worktree: the feature only adds checks, so its PASS is the normal
    # build's too. The full gate runs both.
    quick_steps=${GATE_QUICK_STEPS:-84084}
    settings_bin=target/poison/$profile_dir/rsf-settings
    start poison_build cargo build --profile "$profile" --target-dir target/poison -p rbr-standalone -p rbr-formats \
        --bin rbr-standalone --bin rsf-settings --features rbr-physics/poison
    finish poison_build built
    [ "$fail" = 0 ] && start_drive poison poison_drive
    [ "$fail" = 0 ] && [ -z "${GATE_NO_POISON_AWD:-}" ] && start_drive poison_awd poison_awd_drive
    [ -n "${pid_poison:-}" ] && finish poison standalone
    [ -n "${pid_poison_awd:-}" ] && finish poison_awd standalone
    [ "$fail" = 0 ] && echo "gate (quick, $quick_steps steps): PASS" || { echo "gate (quick): FAIL"; exit 1; }
    exit $fail
fi

# Build the normal binaries and the poison binary in parallel (separate target dirs), then run the drives.
start build cargo build --profile "$profile" -p rbr-standalone -p rbr-formats --bin rbr-standalone --bin rsf-settings
start poison_build cargo build --profile "$profile" --target-dir target/poison -p rbr-standalone --features rbr-physics/poison
finish build built
[ "$fail" = 0 ] || { kill "$pid_poison_build" 2>/dev/null; echo "gate: FAIL"; exit 1; }

# Launch every drive (including aids, no longer blocked on standalone finishing) in parallel.
start_drive standalone drive drive2 5 --keep-work
start_drive aids "$standalone_bin" --boot --recording "$RBR_RECORDINGS/rsf/drive2/5/physics.bin" \
    --ngp-physics "$RBR_NGP_PHYSICS" --ffb-sensitivity 280,250,280 --head-gasket-durability 10 \
    --setup "$RBR_RECORDINGS/rsf/drive2/5/setup.lsp" --weather 2 --tyre 6 --rsf-car 55 --stage track-10_O \
    --steps 84084 --recorded-payload \
    --auto-gears on --gear-guard on --neutral-lock on --clutch-help on
start_drive tarmac drive drive1 2 --damage off --setup "$RBR_RECORDINGS/rsf/drive2/1/setup.lsp" --steps 48143
# driverless playbacks (scripts/rsf-autopilot.sh), each to the step before its controls end (where rbr-standalone stops)
start_drive fwd-gravel drive ap-fwd-gravel 1 --steps 19353
start_drive rwd-gravel drive ap-rwd-gravel 1 --steps 45485
start_drive fwd-tarmac drive ap-fwd-fast 1 --steps 40392
start_drive awd-wet drive ap-awd-wet 1 --steps 40392
start_drive rwd-wet drive ap-rwd-wet 1 --steps 61155
start_drive retail drive ngp-pair1 1 --steps 13043

finish poison_build built
[ "$fail" = 0 ] && start_drive poison poison_drive
[ "$fail" = 0 ] && [ -z "${GATE_NO_POISON_AWD:-}" ] && start_drive poison_awd poison_awd_drive

aids() {
    if [ "$2" = 124 ]; then
        echo "timed out (${GATE_DRIVE_TIMEOUT}s)"
        return 1
    fi
    grep -om1 "[0-9]* of [0-9]* steps run" "$1" || echo "no run line"
    [ "$2" -le 1 ] && ! grep -qE "^  (stopped: |Game's time card differs|Game's application state .* differs)" "$1"
}

finish standalone standalone
[ -n "${pid_poison:-}" ] && finish poison standalone
[ -n "${pid_poison_awd:-}" ] && finish poison_awd standalone
finish aids aids
finish tarmac standalone
for c in fwd-gravel rwd-gravel fwd-tarmac awd-wet rwd-wet; do finish $c standalone; done
finish retail standalone

if [ -n "$perf" ]; then
    # After the others, so the counts run alone. perf-step.sh's last line, "B vs A: instructions ..."; only a run
    # that fails is a FAIL.
    perf_verdict() { tail -1 "$1"; [ "$2" = 0 ]; }
    start perf env PY="$PY" scripts/perf-step.sh "$perf" "$standalone_bin"
    finish perf perf_verdict
fi

[ "$fail" = 0 ] && echo "gate: PASS" || { echo "gate: FAIL"; exit 1; }
