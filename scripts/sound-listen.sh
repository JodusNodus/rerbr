#!/bin/bash
# The listening page: 1.02's audio.dat sounds against ours, measured, with comments, on a local server.
#   scripts/sound-listen.sh [--redump] [--host ADDR] [--port N] [--no-serve]
# Dumps both sets once to $RBR_LISTEN (default $RBR_DEV/sound-listen; --redump dumps again after a sound changes), then
# writes the page and serves it on 127.0.0.1 (--host ADDR for another PC to reach it; default port 8765). The dump holds the install's samples: keep it out of git.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=dev-env.sh
source scripts/dev-env.sh

out=${RBR_LISTEN:-$RBR_DEV/sound-listen}
redump=0
args=()
for arg in "$@"; do
    if [ "$arg" = "--redump" ]; then redump=1; else args+=("$arg"); fi
done
if [ "$redump" = 1 ] || [ ! -f "$out/manifest.tsv" ]; then
    mkdir -p "$out"
    scripts/heavy.sh cargo run --release -q -p rbr-sound --example listen -- "$out"
fi
exec python3 -I scripts/sound-listen.py "$out" "${args[@]}"
