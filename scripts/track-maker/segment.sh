#!/usr/bin/env bash
# One stretch of TM_chevron, built as a piece and compared with the onboard video, for matching a spot with hand edits.
#
#   scripts/track-maker/segment.sh FROM_KM TO_KM [EDITS.json] [--label NAME] [--step M] [--at "M M ..."] [--jobs N]
#
# 1. piece-builds the stage between FROM_KM and TO_KM (route km) with the full flag set into TM_seg (the player's tracks
#    folder; never TM_chevron), applying EDITS.json when given;
# 2. writes a shifted copy of reference/alignment.json (route values minus (FROM_KM * 1000 - 60): the piece's driveline
#    starts 60 m before FROM) into a temporary folder;
# 3. renders video-compare sheets (video above, render below) every --step m (default 50) or at the route distances of
#    --at, into ~/rerbr-tracks/spa-chevron/segments/<from>-<to>[-<label>]/ as rNNNNN.png (NNNNN = route metres);
# 4. prints the paths, the build's edits and warning lines and the time each step took.
#
# Needs RBR_DATA (scripts/dev-env.sh loads dev.env), ffmpeg, and release builds of rbr-track-maker and the viewer
# (built here when missing). The sheets are local data: nothing here is committed.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
P=${RBR_POLYHAVEN:-$HOME/rerbr-tracks/assets/polyhaven}
T=${RBR_CHEVRON:-$HOME/rerbr-tracks/spa-chevron}
TRACKS=${RBR_TRACKS:-$HOME/.local/share/rerbr/tracks}
NAME=TM_seg

usage() { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }

[[ $# -ge 2 ]] || usage
FROM=$1; TO=$2; shift 2
EDITS=""; LABEL=""; STEP=50; AT=""; JOBS=4
while [[ $# -gt 0 ]]; do
    case $1 in
        --label) LABEL=$2; shift 2 ;;
        --step) STEP=$2; shift 2 ;;
        --at) AT=$2; shift 2 ;;
        --jobs) JOBS=$2; shift 2 ;;
        -*) usage ;;
        *) EDITS=$1; shift ;;
    esac
done
if [[ -n $EDITS && ! -f $EDITS ]]; then echo "segment.sh: no edits file $EDITS" >&2; exit 1; fi

# shellcheck source=../dev-env.sh
source "$ROOT/scripts/dev-env.sh"
[[ -n ${RBR_DATA:-} ]] || { echo "segment.sh: RBR_DATA is not set (dev.env)" >&2; exit 1; }

BIN=$ROOT/target/release/rbr-track-maker
VIEWER=$ROOT/target/release/viewer
if [[ ! -x $BIN || ! -x $VIEWER ]]; then
    (cd "$ROOT" && cargo build --release -p rbr-track-maker -p rbr-render --bin viewer)
fi

# Route metres of the piece's first driveline point; the piece's driveline s = route s - OFFSET.
OFFSET=$(python3 -I -c "print(float('$FROM') * 1000 - 60)")
OUT=$T/segments/$FROM-$TO${LABEL:+-$LABEL}
SHIFT=$(mktemp -d "${TMPDIR:-/tmp}/segment.XXXXXX")
trap 'rm -rf "$SHIFT"' EXIT
mkdir -p "$OUT/work"

LOG=$OUT/build.log
t0=$(date +%s)
"$BIN" build --route "$T/sources/route-rally-maps.geojson" --cache "$T/cache" --replace --name "$NAME" \
    --from "$FROM" --to "$TO" \
    --trees "$T/bake/trees-understorey-full.json" --tree-models "$P" --road-texture "$P/asphalt_02" \
    --ground-detail "$P" --lidar "$T/sources/lidar" --poles "$T/bake/poles-full.json" --buildings osm+lidar \
    --barriers osm --osm-roads guide --road-look "$T/bake/road-look.json" --props "$T/bake/props-full.json" \
    --guardrails "$T/bake/guardrails-chevron.json" --fences "$T/bake/fences-chevron.json" \
    --gutters "$T/bake/gutters-chevron.json" --yards osm ${EDITS:+--edits "$EDITS"} >"$LOG" 2>&1 ||
    { tail -20 "$LOG" >&2; echo "segment.sh: the build failed (log $LOG)" >&2; exit 1; }
t1=$(date +%s)

# The shifted alignment, with the video beside it (video-compare reads it next to the alignment file).
ln -s "$T/reference/chevron-2024-onboard-720p.mp4" "$SHIFT/chevron-2024-onboard-720p.mp4"
python3 -I - "$T/reference/alignment.json" "$SHIFT/alignment.json" "$OFFSET" <<'PY'
import json, sys
src, dst, off = sys.argv[1], sys.argv[2], float(sys.argv[3])
a = json.load(open(src))
a["map"] = [[t, round(s - off, 2)] for t, s in a["map"]]
json.dump(a, open(dst, "w"))
PY

# The sheets' distances, in the piece's driveline s (route s - OFFSET).
if [[ -z $AT ]]; then
    AT=$(python3 -I -c "
a, b, step = float('$FROM') * 1000, float('$TO') * 1000, float('$STEP')
print(' '.join(f'{x:g}' for x in [a + i * step for i in range(int((b - a) // step) + 1)]))")
fi
SHIFTED=$(python3 -I -c "print(' '.join(f'{float(x) - $OFFSET:g}' for x in '$AT'.split()))")

rm -f "$OUT"/work/r*.png "$OUT"/d*.png "$OUT"/r*.png
# shellcheck disable=SC2086
python3 -I "$ROOT/scripts/video-compare.py" "$TRACKS/$NAME" "$SHIFT/alignment.json" --out "$OUT" --at $SHIFTED \
    --jobs "$JOBS" --no-contact --viewer "$VIEWER" --viewer-arg=--clouds --viewer-arg=heavy >/dev/null
t2=$(date +%s)

# Name the sheets by route metres.
for f in "$OUT"/d*.png; do
    s=${f##*/d}; s=${s%.png}
    printf -v r '%05d' "$(python3 -I -c "print(round(float('$((10#$s))') + $OFFSET))")"
    mv "$f" "$OUT/r$r.png"
done

echo "stage:   $TRACKS/$NAME"
echo "sheets:  $OUT/rNNNNN.png (route metres; video above, render below)"
echo "log:     $LOG"
echo "time:    build $((t1 - t0)) s, sheets $((t2 - t1)) s"
grep -E '^(edits|warning)|edits v2|matched nothing|not drawn' "$LOG" || echo "(no edits or warning lines)"
