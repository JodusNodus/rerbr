#!/usr/bin/env bash
# Builds our VW Golf II GTI 16V Group A (data/cars/vw-golf-ii-gti-16v-gra, the game's built-in car) as the spec car
# folder the launcher installs, without the launcher: our core (twist-beam rear included) with NGP's own Golf pack as
# the base of the `ngp` namespace (filled once, `ngp-car fill --reference --keep-core`), and our own model from the
# repository. For the tests that take a Golf folder (`RBR_GOLF_CAR`) on a machine where the launcher has not run.
#
#   scripts/build-golf-car.sh [--no-ngp] OUT_DIR [LIBRARY]
#
# --no-ngp: the spec as the repository has it, with no `ngp` namespace and no NGP data (no fill, no pack read): the car
# the physical car drives (`--physics physical`, the launcher's ReRBR experimental physics); NGP and the older experimental
# profile refuse it. The model is copied as below.
#
# LIBRARY: a car library with `rsfdata/cars/VW Golf II GTI 16V GrpA` (default `$HOME/.local/share/rerbr/cars`; not read
# with --no-ngp).
# Writes OUT_DIR/vw-golf-ii-gti-16v-gra. Nothing is installed here.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
fill=1
if [[ ${1:-} == --no-ngp ]]; then fill=0; shift; fi
out=${1:?usage: build-golf-car.sh [--no-ngp] OUT_DIR [LIBRARY]}
lib=${2:-$HOME/.local/share/rerbr/cars}
car=$root/data/cars/vw-golf-ii-gti-16v-gra
dir=$out/vw-golf-ii-gti-16v-gra
[[ ! -e $dir ]] || { echo "$dir exists" >&2; exit 1; }
mkdir -p "$dir"
if ((fill)); then
    cargo build -q -p rbr-ngp-car --manifest-path "$root/Cargo.toml"
    "$root/target/debug/ngp-car" fill "$car/car.json" "$dir/car.json" \
        --corpus "$lib/rsfdata/cars" --reference "VW Golf II GTI 16V GrpA" --keep-core
else
    cp "$car/car.json" "$dir/car.json"
fi
cp -r "$car/Cars" "$dir/"
echo "built $dir"
