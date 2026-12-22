#!/bin/bash
# The physical car's repository-only driving gate.
set -euo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || ${1:-} != "" && ${1:-} != --quick ]]; then
    echo "usage: scripts/gate.sh [--quick]" >&2
    echo "For the recorded NGP drive and --perf, use scripts/legacy-gate.sh." >&2
    exit 2
fi
if scripts/playground-check.sh --regression; then
    echo "gate: PASS"
else
    echo "gate: FAIL" >&2
    exit 1
fi
