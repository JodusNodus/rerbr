#!/bin/bash
# Prints the folder of the checks' car (docs/cars.md, "The checks' car"): the published pack data/checks-car.txt names,
# downloaded, checked and unpacked once into ~/.cache/rerbr/checks-car ($XDG_CACHE_HOME's when set), which every
# checkout shares. $RERBR_CHECKS_CAR names another car folder in its place. The Rust tests find the same folder
# (rbr_car_spec::fixture). Needs curl, and unzip or, on Windows, PowerShell.
# Usage: scripts/checks-car.sh
set -euo pipefail
if [ -n "${RERBR_CHECKS_CAR:-}" ]; then
    [ -f "$RERBR_CHECKS_CAR/car.json" ] || { echo "RERBR_CHECKS_CAR: $RERBR_CHECKS_CAR holds no car.json" >&2; exit 1; }
    (cd "$RERBR_CHECKS_CAR" && pwd)
    exit
fi
pin=$(cd "$(dirname "$0")/.." && pwd)/data/checks-car.txt
field() { sed -n "s/^$1=//p" "$pin"; }
id=$(field id)
cache=${XDG_CACHE_HOME:-$HOME/.cache}/rerbr/checks-car
to=$cache/$id-$(field version)
if [ ! -d "$to" ]; then
    command -v shasum >/dev/null && sha="shasum -a 256" || sha=sha256sum
    echo "fetching the checks' car, $(basename "$to")" >&2
    mkdir -p "$cache"
    new=$(mktemp -d "$cache/new-XXXXXX")
    trap 'rm -rf "$new"' EXIT
    curl -fL --retry 3 --progress-bar -o "$new/pack.zip" "$(field url)"
    echo "$(field sha256)  $new/pack.zip" | $sha -c - >&2
    if command -v unzip >/dev/null; then
        unzip -q "$new/pack.zip" -d "$new/car"
    else # Git Bash on Windows, as scripts/package.sh
        powershell -NoProfile -Command "Expand-Archive -Path '$(cygpath -w "$new/pack.zip")' -DestinationPath '$(cygpath -w "$new/car")'"
    fi
    # Another checkout may have fetched it meanwhile: its copy is the same.
    [ -d "$to" ] || mv "$new/car" "$to"
fi
echo "$to/$id"
