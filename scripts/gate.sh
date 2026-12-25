#!/bin/bash
# The physical car's driving gate, on the checks' car (scripts/checks-car.sh) and repository data. --rebaseline also
# writes the measured values as the baseline data/playground-gate.csv compares them with (after a deliberate change to
# the car or the courses).
set -euo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || ${1:-} != "" && ${1:-} != --rebaseline ]]; then
    echo "usage: scripts/gate.sh [--rebaseline]" >&2
    exit 2
fi
if scripts/playground-check.sh "${1:---regression}"; then
    echo "gate: PASS"
else
    echo "gate: FAIL" >&2
    exit 1
fi
