#!/bin/bash
# Replay the Golf's fixed inputs on Playground against the recorded NGP checkpoints.
set -euo pipefail
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/scripts/dev-env.sh"
exec python3 -I "$root/scripts/ngp-playground-check.py" "$@"
