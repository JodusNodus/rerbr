#!/usr/bin/env bash
# Print a prepared Playground stage stem for headless tests. Keep this cache
# separate from the art build. Only the generator runs without local scenery.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
course=${1:-verification}
case "$course" in
    verification|smooth|washboard|jumps) ;;
    *) echo "usage: $0 [verification|smooth|washboard|jumps]" >&2; exit 2 ;;
esac
cargo build --quiet --release -p rerbr-playground --manifest-path "$root/Cargo.toml"
generator=$root/target/release/rerbr-playground
out=$root/target/playground-tests/$course
stage=$out/Kiln_Yard-stage/track-1999999_M
mkdir -p "$out"
exec 9>"$out/.prepare.lock"
flock 9
# Cargo can restore an older binary, so compare content instead of timestamps.
key=$(sha256sum "$generator" "$root/scripts/playground-stage.sh")
ready() {
    [[ -f $out/.ready && $(cat "$out/.ready") == "$key" ]] || return 1
    local file
    for file in "$stage".{col,trk,dls,mat,lbs,ini,fnc} "$out/Kiln_Yard-stage/btb.ini" "$out/Kiln_Yard/track.ini"; do
        [[ -s $file ]] || return 1
    done
}
if ! ready; then
    # The BTB writer uses embedded map 41 data. The generator's HOME-based
    # lookups for the artist's Spa trees and local prop catalogue stay off.
    env -u HOME -u RERBR_PLAYGROUND_PROPS RBR_DATA="$out" "$generator" "$out" \
        --course "$course" --replace --prepare >&2
    printf '%s\n' "$key" > "$out/.ready"
fi
printf '%s\n' "$stage"
