#!/usr/bin/env bash
# Starts a track-maker stage in a new folder: layout, stage.json, then the automatic data steps that exist.
#
#   scripts/track-maker/stage-new.sh [--dry] [--like STAGE_DIR] STAGE_DIR ROUTE.geojson FROM_KM TO_KM NAME
#
# Creates STAGE_DIR/{sources,bake,reference,logs}, copies the route to sources/route.geojson and writes stage.json (from
# stage.example.json: name NAME, e.g. TM_xxx; the hand lists and reference are left to you, the build leaves out what is missing).
# --like OTHER takes OTHER's build options and packs (its relative paths made absolute), not its bake files or hand edits.
# The cache's position-keyed parts (osm, ortho, dem; trees are by model) are links into RBR_SHARED_CACHE (default
# ~/rerbr-tracks/cache-shared): stages that share roads fetch them once. Then, as far as its inputs exist:
# scripts/picc-fetch.py (PICC survey, Wallonia only, network) into sources/picc; the LiDAR tiles within 1 km of the route
# linked from RBR_LIDAR_STORE (default ~/rerbr-tracks/lidar-liege; scripts/lidar-fetch.py fetches missing ones, hours);
# `trees` and `poles --picc` from them (bake/trees.json, bake/poles.json), and road-look-auto.py's bake/road-look.json
# from the trees. Run it again after a fetch (existing files are kept). --dry only prints the steps. It prints what is left by hand at the end.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
DRY=0; LIKE=""
while [[ ${1:-} == --* ]]; do
    case $1 in
        --dry) DRY=1; shift ;;
        --like) LIKE=$(cd "$2" && pwd); shift 2 ;;
        *) break ;;
    esac
done
[[ $# -eq 5 ]] || { sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
DIR=$1; ROUTE=$2; FROM=$3; TO=$4; NAME=$5
BIN=$ROOT/target/release/rbr-track-maker
SHARED=${RBR_SHARED_CACHE:-$HOME/rerbr-tracks/cache-shared}
STORE=${RBR_LIDAR_STORE:-$HOME/rerbr-tracks/lidar-liege}
[[ -f $ROUTE ]] || { echo "stage-new.sh: no route file $ROUTE" >&2; exit 1; }

run() { echo "+ $*"; [[ $DRY == 1 ]] || "$@"; }

run mkdir -p "$DIR"/{sources/lidar,bake,reference,logs,cache}
for part in osm ortho dem trees; do
    [[ -e $DIR/cache/$part ]] || { run mkdir -p "$SHARED/$part"; run ln -s "$SHARED/$part" "$DIR/cache/$part"; }
done
if [[ ! -f $DIR/sources/route.geojson ]]; then run cp "$ROUTE" "$DIR/sources/route.geojson"; fi
if [[ ! -f $DIR/stage.json ]]; then
    echo "+ write $DIR/stage.json (name $NAME, route km $FROM-$TO)"
    if [[ $DRY == 0 ]]; then
        python3 -I - "$ROOT/scripts/track-maker/stage.example.json" "$DIR/stage.json" "$NAME" "$FROM" "$TO" "$LIKE" <<'PY'
import json, os, sys
src, dst, name, lo, hi, like = sys.argv[1:]
s = json.load(open(src))
s.update(name=name, title=name, route="sources/route.geojson", **{"from": float(lo), "to": float(hi)})
s["reference"] = {}
s["bake"] = {"trees": "bake/trees.json", "poles": "bake/poles.json", "props": "osm", "road_look": "bake/road-look.json"}
if like:
    o = json.load(open(os.path.join(like, "stage.json")))
    def absolute(v):
        if isinstance(v, dict):
            return {k: absolute(x) for k, x in v.items()}
        if isinstance(v, str) and v and not v.startswith(("/", "~")) and os.path.exists(os.path.join(like, v)):
            return os.path.join(like, v)
        return v
    s["options"] = absolute(o.get("options", {}))
    if "packs" in o:
        s["packs"] = absolute(o["packs"])
json.dump(s, open(dst, "w"), indent=2); open(dst, "a").write("\n")
PY
    fi
fi

if [[ ! -x $BIN ]]; then run cargo build --release -p rbr-track-maker; fi
if [[ ! -d $DIR/sources/picc ]]; then run python3 -I "$ROOT/scripts/picc-fetch.py" "$DIR/sources/route.geojson" "$DIR/sources/picc"; fi
run python3 -I "$ROOT/scripts/lidar-fetch.py" link "$STORE" "$DIR"
MARGIN=$([[ -f $DIR/stage.json ]] && python3 -I "$ROOT/scripts/track-maker/stage.py" "$DIR" get margin || echo 200)
if [[ $DRY == 1 ]] || compgen -G "$DIR/sources/lidar/*.laz" >/dev/null; then
    [[ -f $DIR/bake/trees.json ]] || run "$BIN" trees --route "$DIR/sources/route.geojson" --from "$FROM" --to "$TO" \
        --margin "$MARGIN" --lidar "$DIR/sources/lidar" --out "$DIR/bake/trees.json"
    [[ -f $DIR/bake/poles.json ]] || run "$BIN" poles --route "$DIR/sources/route.geojson" --from "$FROM" --to "$TO" \
        --margin "$MARGIN" --lidar "$DIR/sources/lidar" --picc "$DIR/sources/picc" --out "$DIR/bake/poles.json"
else
    echo "(no .laz in $DIR/sources/lidar yet: trees and poles wait for it)"
fi
if [[ $DRY == 1 || ( -f $DIR/bake/trees.json && ! -f $DIR/bake/road-look.json ) ]]; then
    run python3 -I "$ROOT/scripts/track-maker/road-look-auto.py" "$DIR/sources/route.geojson" "$DIR/bake/trees.json" "$DIR/bake/road-look.json" --osm "$DIR/cache/osm"
fi

cat <<TXT

By hand, still:
  - LiDAR: tiles missing from the store: python3 -I scripts/lidar-fetch.py fetch $STORE 1000 $DIR/sources/route.geojson
    (streams SPW's province zip, up to hours), then run this again for bake/trees.json and bake/poles.json.
  - Start and finish on the route's own ends, with the stage's 200 m of road before and after them ("margin"):
    scripts/track-maker/route-extend.py $DIR/sources/route.geojson $DIR/bake/route-extended.geojson --before 210 --after 210,
    then "route", "from" 0.21 and "to" (the extended length - 0.21 km) in stage.json, and bake/trees.json, poles.json and
    road-look.json again (route metres change with the route).
  - bake/trees.json is the raw \`trees\` output; Chevron's build uses the understorey/hedge variants of it (notes/track-maker.md).
  - Reference: the onboard video and its alignment (scripts/video-align.py) into $DIR/reference, and "reference" in stage.json
    (video, alignment) for segment.sh.
  - Hand lists read off the video (props, guard rails, fences, gutters, road look, edits): files in bake/, named in stage.json "bake".
  - Check the options in stage.json (road_texture, buildings, barriers: osm+picc only in Wallonia), and the Poly Haven folders
    (RBR_POLYHAVEN, RBR_WOODS_DETAIL).
Then: scripts/track-maker/stage-build.sh $DIR --print, then without --print; pieces: --piece FROM TO --name TM_piece.
TXT
