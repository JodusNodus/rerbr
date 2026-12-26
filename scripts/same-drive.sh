#!/usr/bin/env bash
# The physical car drives the same to the bit on every system: record on one, replay on another (CI: Linux records, macOS
# and Windows replay). FOLDER holds all the replay needs but the program and the checks' car, both made here.
#   scripts/same-drive.sh record FOLDER   the autopilot drives the checks' car (scripts/checks-car.sh) over Playground:
#                                         each case's inputs and every frame's digest
#   scripts/same-drive.sh replay FOLDER   steps those inputs on this system; fails at the first frame that differs
# RERBR_STANDALONE names a built rbr-standalone in place of this checkout's, RERBR_RUNNER what runs it (an emulator).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[[ $# == 2 && ($1 == record || $1 == replay) ]] || { echo "usage: $0 record|replay FOLDER" >&2; exit 2; }
what=$1 out=$2
# label, course, surface, wetness: each road the car meets, dry and wet, its jumps and its washboard.
cases=("gravel verification gravel dry" "gravel-wet verification gravel wet" "tarmac-wet smooth tarmac wet"
    "washboard washboard gravel dry" "jumps jumps gravel dry" "snow smooth snow dry")

if [[ -z ${RERBR_STANDALONE:-} ]]; then
    cargo build --quiet --release -p rbr-standalone
    RERBR_STANDALONE=target/release/rbr-standalone
fi
car=$(scripts/checks-car.sh)
model=("$car"/Cars/*/*.sgc)
if [[ $what == record ]]; then
    [[ ! -e $out ]] || { echo "$out is there already" >&2; exit 2; }
    mkdir -p "$out/empty"
    for course in verification smooth washboard jumps; do
        stage=$(scripts/playground-stage.sh "$course")
        mkdir -p "$out/$course"
        cp "$stage".* "$out/$course/"
    done
    # 9000 frames of 5 steps with no input, which the pilot replaces (`rbr_recording::replay`'s frame log).
    python3 -I -c 'import struct, sys
open(sys.argv[1], "wb").write(b"RTF1" + (bytes(32) + struct.pack("<IIQ", 5, 0, 0)) * 9000)' "$out/still.log"
fi

# drive LABEL COURSE SURFACE WETNESS: one case, what the program says in LABEL.txt.
drive() {
    local frames=(--frames "$out/$1.log")
    [[ $what == replay ]] || frames=(--pilot autopilot --frames "$out/still.log" --frames-out "$out/$1.log")
    ${RERBR_RUNNER:-} "$RERBR_STANDALONE" --live --boot --btb 41 --stage "$out/$2/track-1999999_M" --data "$out/empty" \
        --physics physical --car-spec "$car/car.json" --car-model "${model[0]}" --surface "$3" --wetness "$4" \
        "${frames[@]}" > /dev/null 2> "$out/$1.txt"
}

pids=()
for case in "${cases[@]}"; do
    drive $case &
    pids+=($!)
done
status=0
for k in "${!cases[@]}"; do
    wait "${pids[$k]}" || status=1
    label=${cases[$k]%% *}
    echo "$label: $(tail -1 "$out/$label.txt")"
done
((status == 0)) && echo "same drive: $what PASS" || echo "same drive: $what FAIL" >&2
exit $status
