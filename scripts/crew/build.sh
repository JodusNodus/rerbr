#!/usr/bin/env bash
# Builds the in-car crew's figures (crates/rbr-render/assets/crew/) from Microsoft Rocketbox (MIT) and the
# hands of Blender Studio's Human Base Meshes (CC0) with Blender 5.2: `notes/renderer.md` "In-car crew".
#
#   scripts/crew/build.sh ROCKETBOX HANDS WORK
#
# ROCKETBOX: a clone of https://github.com/microsoft/Microsoft-Rocketbox with at least
# `Assets/Avatars/Professions/Construction_Male_05`, `Assets/Avatars/Adults/Male_Adult_05` and
# `Assets/Animations/all_animations_max_motextr_static/m_sit_chair_breathe_01.max.fbx` checked out
# (`git clone --depth 1 --filter=blob:none --sparse`, then `git sparse-checkout set --no-cone ...`).
# HANDS: `human_base_meshes_bundle.blend` out of the Human Base Meshes bundle 1.4.1
# (https://download.blender.org/demo/asset-bundles/human-base-meshes/human-base-meshes-bundle-v1.4.1.zip).
# WORK: a scratch folder (painted textures, Blender's .glb, previews, logs).
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
ROCKETBOX=$(cd "$1" && pwd)/Assets
HANDS=$(realpath "$2")
CREW_WORK=$(mkdir -p "$3" && cd "$3" && pwd)
export ROCKETBOX HANDS CREW_WORK
mkdir -p "$CREW_WORK"/{glb,prev,log}
# One thread each: Blender sums vertex normals in thread order, which moves a few vertices by nanometres between builds.
for role in driver codriver; do
    blender -b -t 1 --factory-startup --python "$here/crew.py" -- $role "$CREW_WORK/glb/$role.glb" \
        ${PREVIEW:+--preview "$CREW_WORK/prev"} > "$CREW_WORK/log/$role.log" 2>&1 &
done
wait
if grep -l Traceback "$CREW_WORK"/log/*.log; then echo "build.sh: Blender failed" >&2; exit 1; fi
python3 "$here/pack.py" "$CREW_WORK/glb" "$root/crates/rbr-render/assets/crew"
