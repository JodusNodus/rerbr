#!/usr/bin/env bash
# Builds the crowd's assets (crates/rbr-render/assets/crowd/) from Microsoft Rocketbox (MIT) with Blender 5.2 and
# ImageMagick 7: `notes/renderer.md` "Characters".
#
#   scripts/crowd/build.sh ROCKETBOX WORK [NAME...]
#
# ROCKETBOX: a clone of https://github.com/microsoft/Microsoft-Rocketbox (only `Assets/Avatars/<used>` and
# `Assets/Animations` are read: `git clone --depth 1 --filter=blob:none --sparse`, then `git sparse-checkout set`).
# WORK: a scratch folder (prepared textures, Blender's .glb, previews). NAMEs: only those figures of specs.json.
# Steps: the avatars' colour maps resized and toned (TONE), our textures (vests, camera palette), one Blender
# run per figure (`rb.py figure`) and per sex (`rb.py clips`), then `pack.py` into the shipped .glb.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
ROCKETBOX=$(cd "$1" && pwd)/Assets
CROWD_WORK=$(mkdir -p "$2" && cd "$2" && pwd)
export ROCKETBOX CROWD_WORK
shift 2
out=$root/crates/rbr-render/assets/crowd
# The figures' tone under the stage's light (pack.py measured; notes/renderer.md): brightness, saturation (percent).
TONE=${TONE:-"-modulate 92,80"}
jobs=${JOBS:-8}
mkdir -p "$CROWD_WORK"/{tex,ours,glb,prev,log}
names=$(python3 -c "import json,sys; print(' '.join(s['name'] for s in json.load(open(sys.argv[1]))))" "$here/specs.json")
[ $# -gt 0 ] && names="$*"
spec() { python3 -c "import json,sys; print(json.dumps(next(s for s in json.load(open(sys.argv[1])) if s['name']==sys.argv[2])))" "$here/specs.json" "$1"; }

# The avatars' colour maps (normal and specular maps are not read by the renderer).
avatars=$(python3 -c "import json,sys; print(' '.join(sorted({s['src'] for s in json.load(open(sys.argv[1]))} | {'Adults/Male_Adult_04','Adults/Female_Adult_04'})))" "$here/specs.json")
for src in $avatars; do
    d=$CROWD_WORK/tex/$(basename "$src")
    [ -f "$d/.done" ] && [ "$(cat "$d/.done")" = "$TONE" ] && continue
    mkdir -p "$d"
    for f in "$ROCKETBOX/Avatars/$src/Textures/"*_color.tga; do
        part=$(basename "$f" _color.tga); part=${part##*_}
        case $part in
            body) magick "$f" $TONE -resize 768x768 -quality 78 "$d/body.jpg" ;;
            head) magick "$f" $TONE -resize 256x256 -quality 88 "$d/head.jpg" ;;
            opacity) magick "$f" $TONE -resize 256x256 -channel A -threshold 50% +channel -colors 96 PNG8:"$d/opacity.png" ;;
            *) magick "$f" $TONE -resize 512x512 -quality 85 "$d/$part.jpg" ;;
        esac
    done
    echo "$TONE" > "$d/.done"
done

# Ours: vests 1024x512 (u around the trunk: front 0.25, back 0.75; v up), the camera's 8x8 palette.
cd "$CROWD_WORK/ours"
vest() { # name colour stripes(yes/no) text textcolour
    local stripes=()
    [ "$3" = yes ] && stripes=(-fill "#c9cdcc" -draw "rectangle 0,300 1024,326" -draw "rectangle 0,384 1024,410")
    magick -size 1024x512 xc:"$2" "${stripes[@]}" \
        -font DejaVu-Sans-Bold -fill "$5" -gravity center \
        -pointsize 64 -annotate +256-110 "$4" -pointsize 30 -annotate -256-120 "$4" \
        -attenuate 0.12 +noise Gaussian $TONE -quality 88 "vest_$1.jpg"
}
vest orange '#f2621c' yes MARSHAL '#1a1a1a'
vest yellow '#cfe02a' yes MARSHAL '#1a1a1a'
vest media '#2a52a8' no MEDIA '#f0f0f0'
vest media_green '#3d8a35' no PHOTO '#f0f0f0'
# Palette cells (rb.py): black, rubber, white (the lens), red ring, front glass, grey.
magick -size 64x64 xc:'#141414' \
    -fill '#202020' -draw 'rectangle 8,0 15,7' -fill '#d6d6d0' -draw 'rectangle 16,0 23,7' \
    -fill '#9a1414' -draw 'rectangle 24,0 31,7' -fill '#0c1220' -draw 'rectangle 32,0 39,7' \
    -fill '#5a5a5a' -draw 'rectangle 40,0 47,7' PNG24:camera.png
cd "$here"

# Blender: the figures and the two clip sets.
run() { blender -b --factory-startup --python "$here/rb.py" -- "$@"; }
for n in $names; do
    run figure "$(spec "$n")" "$CROWD_WORK/glb/$n.glb" ${PREVIEW:+--preview "$CROWD_WORK/prev"} > "$CROWD_WORK/log/$n.log" 2>&1 &
    while [ "$(jobs -r | wc -l)" -ge "$jobs" ]; do sleep 1; done
done
if [ -z "${NO_CLIPS:-}" ]; then
    for sex in m f; do run clips $sex "$CROWD_WORK/glb/clips_$sex.glb" > "$CROWD_WORK/log/clips_$sex.log" 2>&1 & done
fi
wait
if grep -l Traceback "$CROWD_WORK"/log/*.log; then echo "build.sh: Blender failed" >&2; exit 1; fi
python3 "$here/pack.py" "$CROWD_WORK/glb" "$out"
