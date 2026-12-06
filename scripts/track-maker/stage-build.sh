#!/usr/bin/env bash
# Builds a track-maker stage (or a piece of it) from its folder's stage.json (stage.example.json documents it).
#
#   scripts/track-maker/stage-build.sh STAGE_DIR [--piece FROM_KM TO_KM --name NAME] [--print] [extra build flags ...]
#
# Rebuilds the release binary first (cargo build --release -p rbr-track-maker), then runs `rbr-track-maker build` with the
# flags stage.py makes of stage.json, into the player's tracks folder, logging to STAGE_DIR/logs/. --piece builds only that
# route stretch under --name (never the stage's own name; the piece takes the full stage's driveline s when it is built
# with --full-stage, as segment.sh does). --print prints the command and stops. Extra flags come last and win. RBR_SCOPE, if set, is a command
# prefix for cargo and the build (for example "systemd-run --user --scope --quiet -p MemoryMax=10G --"). RBR_TM_BIN, if set,
# is the rbr-track-maker binary to run, and cargo is not run (a copy per worktree, so builds sharing one cargo target
# run side by side without cargo).
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
TRACKS=${RBR_TRACKS:-$HOME/.local/share/rerbr/tracks}
usage() { sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }

[[ $# -ge 1 && $1 != -* ]] || usage
DIR=$(cd "$1" && pwd); shift
[[ -f $DIR/stage.json ]] || { echo "stage-build.sh: no $DIR/stage.json" >&2; exit 1; }
PIECE=(); NAME=""; PRINT=0; EXTRA=()
while [[ $# -gt 0 ]]; do
    case $1 in
        --piece) PIECE=("$2" "$3"); shift 3 ;;
        --name) NAME=$2; shift 2 ;;
        --print) PRINT=1; shift ;;
        *) EXTRA+=("$1"); shift ;;
    esac
done
STAGE=$(python3 -I "$ROOT/scripts/track-maker/stage.py" "$DIR" get name)
FLAGS_ARGS=()
if [[ ${#PIECE[@]} -gt 0 ]]; then
    [[ -n $NAME && $NAME != "$STAGE" ]] || { echo "stage-build.sh: --piece needs --name other than $STAGE" >&2; exit 1; }
    FLAGS_ARGS=(--piece "${PIECE[@]}")
    [[ -f $TRACKS/$STAGE/driveline.ini ]] && FLAGS_ARGS+=(--full-stage "$TRACKS/$STAGE")
elif [[ -n $NAME ]]; then
    EXTRA=(--name "$NAME" "${EXTRA[@]}")
fi
mapfile -d '' FLAGS < <(python3 -I "$ROOT/scripts/track-maker/stage.py" "$DIR" flags "${FLAGS_ARGS[@]}")
CMD=("${RBR_TM_BIN:-$ROOT/target/release/rbr-track-maker}" build "${FLAGS[@]}")
if [[ -n $NAME && ${#PIECE[@]} -gt 0 ]]; then
    # --name given for a piece replaces the stage's own name in the flag list
    for i in "${!CMD[@]}"; do [[ ${CMD[i]} == --name ]] && CMD[i+1]=$NAME; done
fi
CMD+=("${EXTRA[@]}")

if [[ $PRINT == 1 ]]; then printf '%q ' "${CMD[@]}"; echo; exit 0; fi

# The placement dump lands in the built stage's folder, where the editor's map reads it.
if [[ " ${EXTRA[*]} " != *" --objects "* ]]; then
    CMD+=(--objects "$TRACKS/${NAME:-$STAGE}/objects.json")
fi

# shellcheck disable=SC2206
SCOPE=(${RBR_SCOPE:-})
[[ -n ${RBR_TM_BIN:-} ]] || (cd "$ROOT" && "${SCOPE[@]}" cargo build --release -j "${RBR_JOBS:-6}" -p rbr-track-maker)
mkdir -p "$DIR/logs"
LOG=$DIR/logs/${NAME:-$STAGE}-$(date +%Y%m%d-%H%M%S).log
echo "log: $LOG"
if "${SCOPE[@]}" "${CMD[@]}" >"$LOG" 2>&1; then echo "built ${NAME:-$STAGE}"; else
    tail -20 "$LOG" >&2; echo "stage-build.sh: the build failed (log $LOG)" >&2; exit 1
fi
