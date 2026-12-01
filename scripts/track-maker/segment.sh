#!/usr/bin/env bash
# One stretch of a stage (default TM_chevron), built as a piece and compared with the onboard video, for matching a spot with hand edits.
#
#   scripts/track-maker/segment.sh FROM_KM TO_KM [EDITS.json|DIR ...] [--label NAME] [--step M] [--at "S S ..."] [--jobs N]
#                                  [--name STAGE] [--no-lidar] [--no-labels] [--preview]
#
# ONE DISTANCE: every sheet name, --at and label here is the driveline's s of the FULL stage
# (TM_chevron's driveline.ini). FROM_KM and TO_KM are route kilometres (the piece build's --from/--to);
# the default sheets run over their full-stage s. The hand lists are route metres (read off the video),
# converted to the fitted line by the build. Sheet names are dNNNNN = full-stage s, the same names as the
# full-stage sweep's (scripts/video-compare.py), so a piece sheet at s matches the sweep's sheet at s:
# the same camera (position, heading over +-10 m, height 1.2 m, pitch 16.5 deg up, fov 100 deg) taken from
# the FULL stage's driveline (--camera-stage), and the same video frame (reference/alignment-dl.json maps
# video seconds to driveline s; alignment.json's route metres fall up to ~37 m short of s and must not be
# used for sheets). The pose comes from the full stage throughout (even within 10 m of the piece's
# ends, where the piece's own heading window would clamp); the render near the ends can still differ
# where the piece's own fit or its missing context shows. Keep --at inside the piece regardless.
#
# The stage is the folder RBR_STAGE_DIR (default ~/rerbr-tracks/spa-chevron) with its stage.json, which also gives the build flags
# (stage.py, shared with stage-build.sh); the full stage is RBR_FULL_STAGE (default the tracks folder's stage of that name).
#
# 1. piece-builds the stage between FROM_KM and TO_KM with the full flag set into STAGE (default TM_seg) under RBR_PIECES (default
#    /tmp/rerbr-pieces; never the player's tracks folder, never TM_chevron) with --full-stage TM_chevron, so the piece takes the full stage's s and the hand lists
#    (fences, guard rails, gutters, props, road look) land where the full build puts them, and applies the edits files (several, or a directory of *.json, merged by file name);
#    --name gives parallel workers a stage each;
# 2. renders video-compare sheets (video above, render below) at the full-stage s of --at (default every
#    --step m) into ~/rerbr-tracks/spa-chevron/segments/<from>-<to>[-<label>]/ as dNNNNN.png
#    (NNNNN = full-stage driveline s): the camera comes from the full stage (--camera-stage), the video
#    frame from alignment-dl.json, so the sheets match the full-stage sweep's sheets at the same s.
# 3. beside each sheet: dNNNNN.json (camera pose, s, route metre, the projected shapes) and dNNNNN-labels.png, the render with the
#    generated buildings' footprints and ids, the edits' entries with their index and the generated trees within 60 m;
#    objects.json lands in the built piece's folder (the editor's map and `locate --what` read it there); --no-labels skips this step (look work; it
#    can take longer than the build);
# --preview leaves out the far woods and the bank props (drawn only), for a quicker try of something else; the sheets then lack them.
#
# 4. prints the paths, the build's edits and warning lines and the time each step took.
#
# Needs RBR_DATA (scripts/dev-env.sh loads dev.env), ffmpeg, python3 with PIL, and release builds of rbr-track-maker and the viewer
# (built here when missing). The sheets are local data: nothing here is committed.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
P=${RBR_POLYHAVEN:-$HOME/rerbr-tracks/assets/polyhaven}
T=${RBR_STAGE_DIR:-$HOME/rerbr-tracks/spa-chevron}
TRACKS=${RBR_TRACKS:-$HOME/.local/share/rerbr/tracks}
# Pieces are test builds: they go to RBR_PIECES (default /tmp/rerbr-pieces), never the player's tracks folder.
PIECES=${RBR_PIECES:-/tmp/rerbr-pieces}
STAGEPY=(python3 -I "$ROOT/scripts/track-maker/stage.py" "$T")
[[ -f $T/stage.json ]] || { echo "segment.sh: no $T/stage.json (RBR_STAGE_DIR)" >&2; exit 1; }
FULLNAME=$("${STAGEPY[@]}" get name)
FULL=${RBR_FULL_STAGE:-$TRACKS/$FULLNAME}
NAME=TM_seg

usage() { sed -n '2,39p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }

[[ $# -ge 2 ]] || usage
FROM=$1; TO=$2; shift 2
EDITS=(); LABEL=""; STEP=50; AT=""; JOBS=4; LIDAR=1; LABELS=1; PREVIEW=0
while [[ $# -gt 0 ]]; do
    case $1 in
        --label) LABEL=$2; shift 2 ;;
        --step) STEP=$2; shift 2 ;;
        --at) AT=$2; shift 2 ;;
        --jobs) JOBS=$2; shift 2 ;;
        --name) NAME=$2; shift 2 ;;
        --no-lidar) LIDAR=0; shift ;;
        --no-labels) LABELS=0; shift ;;
        --preview) PREVIEW=1; shift ;;
        -*) usage ;;
        *) EDITS+=("$1"); shift ;;
    esac
done
[[ $NAME != "$FULLNAME" ]] || { echo "segment.sh: never build into the full stage $FULLNAME" >&2; exit 1; }
for e in "${EDITS[@]}"; do
    [[ -e $e ]] || { echo "segment.sh: no edits file or folder $e" >&2; exit 1; }
done
[[ -f $FULL/driveline.ini ]] || { echo "segment.sh: no full stage at $FULL (RBR_FULL_STAGE)" >&2; exit 1; }

# shellcheck source=../dev-env.sh
source "$ROOT/scripts/dev-env.sh"
[[ -n ${RBR_DATA:-} ]] || { echo "segment.sh: RBR_DATA is not set (dev.env)" >&2; exit 1; }

BIN=$ROOT/target/release/rbr-track-maker
VIEWER=$ROOT/target/release/viewer
# Always brought up to date (a no-op when current): a stale binary silently builds the old code. The viewer only when missing.
(cd "$ROOT" && ${RBR_SCOPE:-} cargo build --release -j 6 -p rbr-track-maker)
if [[ ! -x $VIEWER ]]; then
    (cd "$ROOT" && ${RBR_SCOPE:-} cargo build --release -j 6 -p rbr-render --bin viewer)
fi

ROUTE=$("${STAGEPY[@]}" get route)
LIDAR_DIR=$("${STAGEPY[@]}" get lidar)
OUT=$T/segments/$FROM-$TO${LABEL:+-$LABEL}
SHIFT=$(mktemp -d "${TMPDIR:-/tmp}/segment.XXXXXX")
trap 'rm -rf "$SHIFT"' EXIT
mkdir -p "$OUT/work"

LOG=$OUT/build.log
EDIT_ARGS=(); NO_EDITS=()
for e in "${EDITS[@]}"; do EDIT_ARGS+=(--edits "$e"); NO_EDITS=(--no-edits); done  # edits given here replace the stage's own
mapfile -d '' FLAGS < <("${STAGEPY[@]}" flags --piece "$FROM" "$TO" --full-stage "$FULL" "${NO_EDITS[@]}")
if [[ $PREVIEW == 1 ]]; then  # a quick try: no far woods, no bank props (drawn only; collision, driveline and the near look are unchanged)
    kept=(); for f in "${FLAGS[@]}"; do [[ $f == --far-trees || $f == --bank-props ]] || kept+=("$f"); done; FLAGS=("${kept[@]}")
fi
t0=$(date +%s)
mkdir -p "$PIECES"
STAGE=$PIECES/$NAME
# The placement dump lands in the built piece's folder, where the editor's map and `labels --objects` read it.
"$BIN" build "${FLAGS[@]}" --name "$NAME" --out "$PIECES" --objects "$STAGE/objects.json" ${RBR_BUILD_ARGS:-} "${EDIT_ARGS[@]}" >"$LOG" 2>&1 ||
    { tail -20 "$LOG" >&2; echo "segment.sh: the build failed (log $LOG)" >&2; exit 1; }
t1=$(date +%s)

# The piece's driveline s 0 on the full stage's driveline (informational; the sheets stay in full s throughout).
OFFSET=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1]))['s_offset'])" "$STAGE/tm-build.json")

# The alignment in driveline s (the sweep's file). alignment.json holds route metres and would put the
# camera ~22 m ahead of the video frame at 6.5 km; the dl file is `where --alignment` with --shift 0.
ALIGN=$("${STAGEPY[@]}" get alignment)
DL=${ALIGN%.json}-dl.json
if [[ ! -f $DL ]]; then
    "$BIN" where --stage "$FULL" --route "$ROUTE" --alignment "$ALIGN" --out "$SHIFT/dl.json" --shift 0 >/dev/null
    DL=$SHIFT/dl.json
fi

# The sheets' distances, in the full stage's s.
if [[ -z $AT ]]; then
    S0=$("$BIN" where --stage "$FULL" --route "$ROUTE" --route-m "$(python3 -I -c "print(float('$FROM') * 1000)")" --json |
        python3 -I -c "import json,sys; print(json.load(sys.stdin)['s'])")
    S1=$("$BIN" where --stage "$FULL" --route "$ROUTE" --route-m "$(python3 -I -c "print(float('$TO') * 1000)")" --json |
        python3 -I -c "import json,sys; print(json.load(sys.stdin)['s'])")
    AT=$(python3 -I -c "
a, b, step = float('$S0'), float('$S1'), float('$STEP')
print(' '.join(f'{x:g}' for x in [round(a / step) * step + i * step for i in range(int((b - a) // step) + 1)]))")
fi
rm -f "$OUT"/work/r*.png "$OUT"/d*.png "$OUT"/d*.json "$OUT"/d*-labels.png
# shellcheck disable=SC2086
python3 -I "$ROOT/scripts/video-compare.py" "$STAGE" "$DL" --out "$OUT" --at $AT --camera-stage "$FULL" \
    --jobs "$JOBS" ${RBR_VC_ARGS:-} --no-contact --viewer "$VIEWER" --viewer-arg=--clouds --viewer-arg=heavy >/dev/null
t2=$(date +%s)

# Sheets keep the full stage's names (dNNNNN = s); the work renders already match the sweep's names.
LIDAR_ARG=(); [[ $LIDAR == 1 ]] && LIDAR_ARG=(--lidar "$LIDAR_DIR")
LABEL_AT=$AT; [[ $LABELS == 1 ]] || LABEL_AT=""
for s in $LABEL_AT; do
    printf -v d '%05d' "$(python3 -I -c "print(round(float('$s')))")"
    "$BIN" labels --stage "$STAGE" --s "$s" --out "$OUT/d$d.json" --objects "$STAGE/objects.json" --route "$ROUTE" \
        "${LIDAR_ARG[@]}" "${EDIT_ARGS[@]}" || continue
    python3 -I "$ROOT/scripts/track-maker/label-sheet.py" "$OUT/work/r$d+0.png" "$OUT/d$d.json" "$OUT/d$d-labels.png"
done
t3=$(date +%s)

echo "stage:   $STAGE (piece s 0 = full stage s $OFFSET)"
echo "sheets:  $OUT/dNNNNN.png (full-stage driveline s; video above, render below), dNNNNN-labels.png, dNNNNN.json"
echo "log:     $LOG"
echo "time:    build $((t1 - t0)) s, sheets $((t2 - t1)) s, labels $((t3 - t2)) s"
grep -E '^(edits|warning)|edits v2|matched nothing|not drawn|both' "$LOG" || echo "(no edits or warning lines)"
