#!/usr/bin/env bash
# Writes the checks' car (scripts/checks-car.sh), our VW Golf II GTI 16V Group A, as the launcher keeps it for NGP: the
# `ngp` namespace filled from NGP's own Golf pack, its core kept (`ngp-car fill --reference --keep-core`). Without
# the namespace it is the checks' car as it is, which the physical car drives.
#
#   scripts/build-golf-car.sh OUT_DIR [LIBRARY]
#
# LIBRARY: a car library with `rsfdata/cars/VW Golf II GTI 16V GrpA` (default `$HOME/.local/share/rerbr/cars`).
# Writes OUT_DIR/vw-golf-ii-gti-16v-gra. Nothing is installed here.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${1:?usage: build-golf-car.sh OUT_DIR [LIBRARY]}
lib=${2:-$HOME/.local/share/rerbr/cars}
car=$("$root/scripts/checks-car.sh")
dir=$out/vw-golf-ii-gti-16v-gra
[[ ! -e $dir ]] || { echo "$dir exists" >&2; exit 1; }
mkdir -p "$dir"
cargo build -q -p rbr-ngp-car --manifest-path "$root/Cargo.toml"
"$root/target/debug/ngp-car" fill "$car/car.json" "$dir/car.json" \
    --corpus "$lib/rsfdata/cars" --reference "VW Golf II GTI 16V GrpA" --keep-core
cp -r "$car/Cars" "$dir/"
echo "built $dir"
