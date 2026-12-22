#!/usr/bin/env bash
# A pack against its spec: each pack drives the same headless run as the pack (`--car-pack DIR --car-model PATH`)
# and as its spec (`ngp-car import`, then `--car-spec FILE --car-model PATH`, the same model). The autopilot's
# output and the speed trace must be identical bit for bit (cmp).
#
#   scripts/ngp-car-spec-drive-check.sh [-o DIR] [-s STEPS] [-t STAGES] [-m MODEL.sgc] [PACK...]
#
# PACK is a pack folder or zip; without PACKs, every pack under the `RBR_CAR_PACKS` roots (`:`-separated folders
# holding pack folders/zips). MODEL is the model both variants run on: `-m PATH` for every pack, else per pack
# from the `cars.ini` beside its packs root (`<root>/cars.ini`, section [<pack folder>], `model =
# <folder>/<file>` -> `<root>/Cars/<folder>/<file>.sgc`, the added-cars layout); a pack with neither is an error
# naming `-m`. By default drive Playground's gravel and tarmac straights. Numeric IDs in
# -t "504 568" still use community stages from RBR_RSF. Needs RBR_DATA and RBR_NGP_PHYSICS.
set -euo pipefail
# One heavy run at a time, in its own memory-capped scope (scripts/heavy.sh).
[ -n "${RBR_HEAVY:-}" ] || exec "$(dirname "$0")/heavy.sh" "$0" "$@"
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=dev-env.sh
source "$root/scripts/dev-env.sh"
out=/tmp/ngp-car-spec-drive
steps=6000
stages="gravel tarmac"
model_all=""
while getopts "o:s:t:m:" opt; do
    case $opt in
    o) out=$OPTARG ;;
    s) steps=$OPTARG ;;
    t) stages=$OPTARG ;;
    m) model_all=$OPTARG ;;
    *) sed -n '2,17p' "$0"; exit 2 ;;
    esac
done
shift $((OPTIND - 1))
packs=("$@")
if ((${#packs[@]} == 0)); then
    [[ -n ${RBR_CAR_PACKS:-} ]] || { echo "no packs given and RBR_CAR_PACKS unset" >&2; exit 2; }
    IFS=: read -ra roots <<<"$RBR_CAR_PACKS"
    for r in "${roots[@]}"; do
        [[ -d $r ]] || continue
        while IFS= read -r p; do packs+=("$p"); done < <(find "$r" -mindepth 1 -maxdepth 1 \( -type d -o -name '*.zip' \) | sort)
    done
fi
bin=$root/target/release/rbr-standalone
tool=$root/target/release/ngp-car
[[ -x $bin && -x $tool ]] || cargo build --release -q -p rbr-standalone -p rbr-ngp-car --manifest-path "$root/Cargo.toml"

# The model for `pack`: -m's, else its added-cars cars.ini entry, else failure.
model_for() {
    local pack=$1 folder root ini val
    if [[ -n $model_all ]]; then
        echo "$model_all"
        return 0
    fi
    folder=$(basename "$pack")
    folder=${folder%.zip}
    root=$(dirname "$(dirname "$(dirname "$pack")")")   # <root>/rsfdata/cars/<pack>
    ini=$root/cars.ini
    [[ -f $ini ]] || return 1
    val=$(awk -v sec="[$folder]" '
        $0 == sec { on = 1; next }
        /^\[/ { on = 0 }
        on && /^[[:space:]]*model[[:space:]]*=/ {
            sub(/^[^=]*=[[:space:]]*/, ""); sub(/[[:space:]]*$/, ""); print; exit
        }' "$ini")
    [[ -n $val ]] || return 1
    [[ $val == *.sgc ]] || val=$val.sgc
    echo "$root/Cars/$val"
}

for stage in $stages; do
    case "$stage" in
        tarmac) tarmac=$("$root/scripts/playground-stage.sh") ;;
        gravel) gravel=$("$root/scripts/playground-stage.sh" smooth) ;;
        *[!0-9]*) echo "unknown stage $stage" >&2; exit 2 ;;
    esac
done
mkdir -p "$out"
status=0
for pack in "${packs[@]}"; do
    name=$(basename "$pack")
    name=${name%.zip}
    dir=$out/$name
    mkdir -p "$dir"
    # `ngp-car import` reads a folder: a zip pack is unpacked beside its spec (first folder stripped, as a pack's).
    src=$pack
    if [[ $pack == *.zip ]]; then
        src=$dir/pack
        mkdir -p "$src"
        python3 - "$pack" "$src" <<'PY'
import os, sys, zipfile
z, dest = zipfile.ZipFile(sys.argv[1]), sys.argv[2]
for n in z.namelist():
    parts = n.replace("\\", "/").split("/", 1)
    if len(parts) == 2 and parts[1] and not parts[1].endswith("/"):
        target = os.path.join(dest, parts[1])
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "wb") as f:
            f.write(z.read(n))
PY
    fi
    "$tool" import "$src" "$dir/car.json" 2>/dev/null || { echo "$name: import failed (see above)"; status=1; continue; }
    if ! model=$(model_for "$pack"); then
        echo "$name: no model (pass -m MODEL.sgc, or a cars.ini beside the packs root)"
        status=1
        continue
    fi
    for stage in $stages; do
        case "$stage" in
            tarmac|gravel) route=(--stage "${!stage}" --btb 41 --surface "$stage") ;;
            *) route=(--rsf-stage "$stage") ;;
        esac
        drove=1
        for variant in pack spec; do
            if [[ $variant == pack ]]; then
                car=(--car-pack "$pack" --car-model "$model")
            else
                car=(--car-spec "$dir/car.json" --car-model "$model")
            fi
            "$bin" --autopilot "$dir/$stage.$variant.out" --boot "${route[@]}" --steps "$steps" --top-speed 80 \
                --flat-out "${car[@]}" --trace-speed "$dir/$stage.$variant.trace" \
                --data "$RBR_DATA" --ngp-physics "$RBR_NGP_PHYSICS" >"$dir/$stage.$variant.log" 2>&1 || drove=0
        done
        t=$dir/$stage
        if ((drove)) && [[ -s $t.pack.trace && -s $t.pack.out ]] && cmp -s "$t.pack.trace" "$t.spec.trace" && cmp -s "$t.pack.out" "$t.spec.out"; then
            echo "$name stage $stage: identical (pack, spec; $(grep -c '' "$t.pack.trace") trace lines; $(tail -n 1 "$t.pack.trace"))"
        else
            echo "$name stage $stage: DIFFERENT or no trace (see $t.*.log)"
            status=1
        fi
    done
done
exit $status
