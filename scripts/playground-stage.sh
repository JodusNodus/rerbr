#!/usr/bin/env bash
# Print a prepared Playground stage stem for headless tests, unpacked from data/playground-stages.tar.xz.
# The generator and the archive's packer live in rerbr-tracks (notes/playground.md).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
course=${1:-verification}
courses=(verification smooth washboard jumps)
[[ " ${courses[*]} " == *" $course "* ]] || { echo "usage: $0 [verification|smooth|washboard|jumps]" >&2; exit 2; }
archive=$root/data/playground-stages.tar.xz
out=$root/target/playground-tests
stage=$out/$course/Kiln_Yard-stage/track-1999999_M
mkdir -p "$out"
exec 9>"$out/.prepare.lock"
flock 9
key=$(sha256sum <"$archive")
ready() {
    [[ -f $out/.ready && $(<"$out/.ready") == "$key" ]] || return 1
    local ext
    for ext in col trk dls mat lbs ini fnc; do [[ -s $stage.$ext ]] || return 1; done
}
if ! ready; then
    rm -rf -- "$out/.ready" "${courses[@]/#/$out/}"
    tar -xJf "$archive" -C "$out"
    printf '%s\n' "$key" >"$out/.ready"
fi
printf '%s\n' "$stage"
