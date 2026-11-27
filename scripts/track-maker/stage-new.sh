#!/usr/bin/env bash
# Starts a track-maker stage in a new folder: layout, stage.json, then the automatic data steps that exist.
#
#   scripts/track-maker/stage-new.sh [--dry] STAGE_DIR ROUTE.geojson FROM_KM TO_KM NAME
#
# Creates STAGE_DIR/{sources,bake,reference,logs}, copies the route to sources/route.geojson and writes stage.json (from
# stage.example.json: name NAME, e.g. TM_xxx; the hand lists and reference are left to you, the build leaves out what is missing).
# Then, as far as its inputs exist: scripts/picc-fetch.py (PICC survey, Wallonia only, network) into sources/picc; `trees` and
# `poles --picc` from the LiDAR in sources/lidar (bake/trees.json, bake/poles.json). No LiDAR tool exists: the point cloud is
# SPW's "Nuage de points LIDAR" geoportal download (.laz, EPSG:3812), by hand into sources/lidar; run this again after it
# (existing files are kept). --dry only prints the steps. It prints what is left by hand at the end.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
DRY=0; [[ ${1:-} == --dry ]] && { DRY=1; shift; }
[[ $# -eq 5 ]] || { sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
DIR=$1; ROUTE=$2; FROM=$3; TO=$4; NAME=$5
BIN=$ROOT/target/release/rbr-track-maker
[[ -f $ROUTE ]] || { echo "stage-new.sh: no route file $ROUTE" >&2; exit 1; }

run() { echo "+ $*"; [[ $DRY == 1 ]] || "$@"; }

run mkdir -p "$DIR"/{sources/lidar,bake,reference,logs}
if [[ ! -f $DIR/sources/route.geojson ]]; then run cp "$ROUTE" "$DIR/sources/route.geojson"; fi
if [[ ! -f $DIR/stage.json ]]; then
    echo "+ write $DIR/stage.json (name $NAME, route km $FROM-$TO)"
    if [[ $DRY == 0 ]]; then
        python3 -I - "$ROOT/scripts/track-maker/stage.example.json" "$DIR/stage.json" "$NAME" "$FROM" "$TO" <<'PY'
import json, sys
src, dst, name, lo, hi = sys.argv[1:]
s = json.load(open(src))
s.update(name=name, title=name, route="sources/route.geojson", **{"from": float(lo), "to": float(hi)})
s["reference"] = {}
json.dump(s, open(dst, "w"), indent=2); open(dst, "a").write("\n")
PY
    fi
fi

if [[ ! -x $BIN ]]; then run cargo build --release -p rbr-track-maker; fi
if [[ ! -d $DIR/sources/picc ]]; then run python3 -I "$ROOT/scripts/picc-fetch.py" "$DIR/sources/route.geojson" "$DIR/sources/picc"; fi
if [[ $DRY == 1 ]] || compgen -G "$DIR/sources/lidar/*.laz" >/dev/null; then
    [[ -f $DIR/bake/trees.json ]] || run "$BIN" trees --route "$DIR/sources/route.geojson" --from "$FROM" --to "$TO" \
        --lidar "$DIR/sources/lidar" --out "$DIR/bake/trees.json"
    [[ -f $DIR/bake/poles.json ]] || run "$BIN" poles --route "$DIR/sources/route.geojson" --from "$FROM" --to "$TO" \
        --lidar "$DIR/sources/lidar" --picc "$DIR/sources/picc" --out "$DIR/bake/poles.json"
else
    echo "(no .laz in $DIR/sources/lidar yet: trees and poles wait for it)"
fi

cat <<TXT

By hand, still:
  - LiDAR: SPW geoportal, "Nuage de points LIDAR" custom download for the route's box (.laz, EPSG:3812) into $DIR/sources/lidar,
    then run this again for bake/trees.json and bake/poles.json.
  - bake/trees.json is the raw \`trees\` output; Chevron's build uses the understorey/hedge variants of it (notes/track-maker.md).
  - Reference: the onboard video and its alignment (scripts/video-align.py) into $DIR/reference, and "reference" in stage.json
    (video, alignment) for segment.sh.
  - Hand lists read off the video (props, guard rails, fences, gutters, road look, edits): files in bake/, named in stage.json "bake".
  - Check the options in stage.json (road_texture, buildings, barriers: osm+picc only in Wallonia), and the Poly Haven folders
    (RBR_POLYHAVEN, RBR_WOODS_DETAIL).
Then: scripts/track-maker/stage-build.sh $DIR --print, then without --print; pieces: --piece FROM TO --name TM_piece.
TXT
