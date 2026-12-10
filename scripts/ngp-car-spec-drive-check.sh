#!/usr/bin/env bash
# `--car-spec` against `--car-pack`'s pack: each RSF car (`--rsf-car PACK`) drives the same headless run as it is, and
# with its pack replaced by its spec (`ngp-car import`, then `--rsf-car PACK --car-spec FILE`), and with the spec alone
# (`--car-spec FILE --car-model <the car's model>`, no pack). The autopilot's output and the speed trace must be
# identical bit for bit (cmp).
#
#   scripts/ngp-car-spec-drive-check.sh [-o DIR] [-s STEPS] [-t STAGES] [PACK...]
#
# Default stages 504 (gravel), 568 (tarmac); default cars: a spread of drivetrains, ages and damper kinds. Needs dev.env's
# RBR_DATA, RBR_NGP_PHYSICS, RBR_RSF. Exit 0 when every run matches.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=dev-env.sh
source "$root/scripts/dev-env.sh"
out=/tmp/ngp-car-spec-drive
steps=6000
stages="504 568"
while getopts "o:s:t:" opt; do
    case $opt in
    o) out=$OPTARG ;;
    s) steps=$OPTARG ;;
    t) stages=$OPTARG ;;
    *) sed -n '2,10p' "$0"; exit 2 ;;
    esac
done
shift $((OPTIND - 1))
packs=("$@")
((${#packs[@]})) || packs=(Ford_Fiesta_Rally2_ngp7 Ford_Fiesta_WRC_2019_ngp6 Lancia_Delta_HF_4WD_GrpA_ngp6 \
    Porsche_911_SC_3.0_Grp4_ngp6 Renault_Twingo_R1_ngp6 Peugeot_208_R2_ngp6 Toyota_GR_Yaris_Rally2_ngp7 Lada_VFTS_GrpB_ngp6)
bin=$root/target/release/rbr-standalone
tool=$root/target/release/ngp-car
[[ -x $bin && -x $tool ]] || cargo build --release -q -p rbr-standalone -p rbr-ngp-car --manifest-path "$root/Cargo.toml"
mkdir -p "$out"
status=0
for pack in "${packs[@]}"; do
    mkdir -p "$out/$pack"
    "$tool" import "$RBR_RSF/rsfdata/cars/$pack" "$out/$pack/car.json" 2>/dev/null
    for stage in $stages; do
        # The car's model (for the `specmodel` variant: `--car-spec --car-model` with no pack at all), from the
        # pack run's log line (`rsf car ..., model Cars\<folder>\<file>.sgc`).
        model=""
        for variant in pack spec specmodel; do
            car=(--rsf-car "$pack")
            [[ $variant == spec ]] && car+=(--car-spec "$out/$pack/car.json")
            if [[ $variant == specmodel ]]; then
                model=$(sed -n 's/.*model \(Cars[^ ]*\.sgc\).*/\1/p' "$out/$pack/$stage.pack.log" 2>/dev/null | head -1 | tr '\\' '/')
                # (No existence check: the data layer resolves the model case-insensitively, and some installs
                # hold the folder under a different case than the model's entry names.)
                if [[ -z $model ]]; then
                    echo "$pack stage $stage: no model for the specmodel variant"
                    status=1
                    continue
                fi
                car=(--car-spec "$out/$pack/car.json" --car-model "$RBR_RSF/$model")
            fi
            "$bin" --autopilot "$out/$pack/$stage.$variant.out" --boot --rsf-stage "$stage" --steps "$steps" --top-speed 80 \
                --flat-out "${car[@]}" --trace-speed "$out/$pack/$stage.$variant.trace" \
                --data "$RBR_DATA" --ngp-physics "$RBR_NGP_PHYSICS" >"$out/$pack/$stage.$variant.log" 2>&1 || true
        done
        t=$out/$pack/$stage
        if [[ -s $t.pack.trace ]] && cmp -s "$t.pack.trace" "$t.spec.trace" && cmp -s "$t.pack.out" "$t.spec.out" \
            && cmp -s "$t.pack.trace" "$t.specmodel.trace" && cmp -s "$t.pack.out" "$t.specmodel.out"; then
            echo "$pack stage $stage: identical (pack, spec, spec+model; $(grep -c '' "$t.pack.trace") trace lines; $(tail -n 1 "$t.pack.trace"))"
        else
            echo "$pack stage $stage: DIFFERENT or no trace (see $t.*.log)"
            status=1
        fi
    done
done
exit $status
