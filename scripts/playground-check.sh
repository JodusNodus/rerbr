#!/usr/bin/env bash
# Drive the built-in Golf over Playground's mixed loop with only repository data.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
unset RBR_RSF RBR_DATA RBR_PATCH RBR_NGP_PHYSICS RBR_CAR_PACKS
cargo build --quiet --release -p rbr-standalone
stage=$(scripts/playground-stage.sh verification)
id=vw-golf-ii-gti-16v-gra
car=data/cars/$id
out=$(mktemp -d "$root/target/playground-tests/golf-XXXXXX")
mkdir "$out/empty"
if ! target/release/rbr-standalone --boot --btb 41 --surface gravel --stage "$stage" \
    --data "$out/empty" --physics physical --car-spec "$car/car.json" --car-model "$car/Cars/$id/$id.sgc" \
    --steps 50000 --top-speed 20 --autopilot "$out/drive.trace" > "$out/drive.log" 2>&1 ||
    ! grep -q 'steps driven, finish reached,' "$out/drive.log" || [[ ! -s $out/drive.trace ]]; then
    tail -10 "$out/drive.log" >&2
    echo "Playground drive failed. See $out" >&2
    exit 1
fi
tail -1 "$out/drive.log"
rm -r -- "$out"
