#!/usr/bin/env bash
# Builds our VW Golf II GTI 16V Group A (data/cars/vw-golf-ii-gti-16v-gra) as a spec car folder that drives under NGP,
# the experimental physics and the physical car: our core (twist-beam rear included), NGP's own Golf pack as the base of
# the `ngp` namespace (filled once, `ngp-car fill --reference --keep-core`), and the RSF Golf's model and sound bank
# copied from the player's car library (read only).
#
#   scripts/build-golf-car.sh OUT_DIR [LIBRARY]
#
# LIBRARY: a car library with `rsfdata/cars/VW Golf II GTI 16V GrpA`, `Cars/vw_golf_86` and `AudioFMOD/Golf_mk2_GrpA*.bank`
# (default `$HOME/.local/share/rerbr/cars`). OUT_DIR/vw-golf-ii-gti-16v-gra-ours is the folder to copy into the player's
# `vehicles/`. Nothing is installed here.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${1:?usage: build-golf-car.sh OUT_DIR [LIBRARY]}
lib=${2:-$HOME/.local/share/rerbr/cars}
dir=$out/vw-golf-ii-gti-16v-gra-ours
[[ ! -e $dir ]] || { echo "$dir exists" >&2; exit 1; }
cargo build -q -p rbr-ngp-car --manifest-path "$root/Cargo.toml"
mkdir -p "$dir/Cars" "$dir/AudioFMOD"
"$root/target/debug/ngp-car" fill "$root/data/cars/vw-golf-ii-gti-16v-gra/car.json" "$dir/car.json" \
    --corpus "$lib/rsfdata/cars" --reference "VW Golf II GTI 16V GrpA" --keep-core
cp -r "$lib/Cars/vw_golf_86" "$dir/Cars/"
cp "$lib/AudioFMOD/Golf_mk2_GrpA.bank" "$lib/AudioFMOD/Golf_mk2_GrpA.strings.bank" "$dir/AudioFMOD/"
echo "built $dir"
