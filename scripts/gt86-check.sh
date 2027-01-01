#!/bin/bash
# A real GT86's track drives on the physical car (harness/gt86_replay.py): its yaw rate from the driver's steering on the
# held-out days, freely and let go from the real one for a second at a time, and its axles' side force beside the real car's
# when it is held on the real motion, against the scores kept in data/gt86-replay.csv. About a minute. The logs stay outside
# git: without them it says so and passes. Makes the harness's Python environment in $RBR_DEV/venv when it is not there.
# Usage: scripts/gt86-check.sh [--write]   (--write keeps the new scores)
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/dev-env.sh
logs=$RBR_DEV/references/datasets/m3rlin45-gt86-track-logs-2025-26
[ -d "$logs" ] || { echo "gt86: SKIPPED, no logs in $logs"; exit 0; }
[ -n "${RBR_HEAVY:-}" ] || exec scripts/heavy.sh "$0" "$@"
python=$RBR_DEV/venv/bin/python
"$python" -c 'import duckdb, numpy, scipy' 2>/dev/null ||
    { python3 -m venv "$RBR_DEV/venv" && "$python" -m pip install -q --disable-pip-version-check -r harness/requirements.txt; }
cargo build -q --release -p rerbr-car-physics --example replay
exec "$python" -B harness/gt86_replay.py --logs "$logs" --check "$@"
