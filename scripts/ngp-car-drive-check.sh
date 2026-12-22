#!/usr/bin/env bash
# The car model's round trip on the physics: each car's NGP pack, as it is and after pack -> car -> pack
# (`ngp-car import`, `ngp-car export`), drives the same headless run; the autopilot's output and the speed trace must be
# identical bit for bit (cmp). Packs and models come from an added-cars folder (as car-pace-sweep.sh), by section name.
#
#   scripts/ngp-car-drive-check.sh [-o DIR] [-c CARS] [-s STEPS] "Section name" ...
#
# Default cars: a spread of drivetrains, ages and damper kinds. Uses the Playground tarmac straight and
# dev.env's RBR_DATA and NGP physics. Exit 0 when every car matches.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=dev-env.sh
source "$root/scripts/dev-env.sh"
out=/tmp/ngp-car-drive
cars_dir=~/.local/share/rerbr/cars
steps=6000
while getopts "o:c:s:" opt; do
    case $opt in
    o) out=$OPTARG ;;
    c) cars_dir=$OPTARG ;;
    s) steps=$OPTARG ;;
    *) sed -n '2,10p' "$0"; exit 2 ;;
    esac
done
shift $((OPTIND - 1))
cars=("$@")
((${#cars[@]})) || cars=("Ford Fiesta Rally2" "Ford Fiesta WRC 2019" "Ford Fiesta RS WRC 2014" "Lancia Delta HF 4WD GrpA" \
    "Porsche 911 SC 3.0 Grp4" "Renault Twingo R1" "Peugeot 208 R2")
ngp_physics=${RBR_NGP_PHYSICS_778:-${RBR_NGP_PHYSICS:-${RBR_NGP_DLL%/*}/physics.rbz}}
stage=$("$root/scripts/playground-stage.sh")
bin=$root/target/release/rbr-standalone
tool=$root/target/release/ngp-car
[[ -x $bin && -x $tool ]] || cargo build --release -q -p rbr-standalone -p rbr-ngp-car --manifest-path "$root/Cargo.toml"
mkdir -p "$out"
status=0
for section in "${cars[@]}"; do
    safe=${section//[^A-Za-z0-9_.-]/_}
    model=$(awk -v s="[$section]" '$0 == s {f=1; next} /^\[/ {f=0} f && /^model = / {sub(/^model = /, ""); print; exit}' "$cars_dir/cars.ini")
    [[ -n $model ]] || { echo "$section: no model in cars.ini"; status=1; continue; }
    pack=$cars_dir/rsfdata/cars/$section
    rm -rf "$out/$safe"
    mkdir -p "$out/$safe"
    "$tool" import "$pack" "$out/$safe/car.json"
    "$tool" export "$out/$safe/car.json" "$out/$safe/pack"
    drove=1
    for variant in original roundtrip; do
        dir=$pack
        [[ $variant == roundtrip ]] && dir=$out/$safe/pack
        "$bin" --autopilot "$out/$safe/$variant.out" --boot --btb 41 --surface tarmac --stage "$stage" --steps "$steps" --top-speed 80 --flat-out \
            --car-pack "$dir" --car-model "$cars_dir/Cars/$model.sgc" --trace-speed "$out/$safe/$variant.trace" \
            --data "$RBR_DATA" --ngp-physics "$ngp_physics" >"$out/$safe/$variant.log" 2>&1 || drove=0
    done
    if ((drove)) && [[ -s $out/$safe/original.trace && -s $out/$safe/original.out ]] && cmp -s "$out/$safe/original.trace" "$out/$safe/roundtrip.trace" &&
        cmp -s "$out/$safe/original.out" "$out/$safe/roundtrip.out"; then
        echo "$section: identical ($(grep -c '' "$out/$safe/original.trace") trace lines; $(tail -n 1 "$out/$safe/original.trace"))"
    else
        echo "$section: DIFFERENT or no trace (see $out/$safe)"
        status=1
    fi
done
exit $status
