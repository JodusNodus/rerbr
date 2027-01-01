#!/bin/bash
# Prints the folder of the real GT86's track logs (harness/gt86_replay.py says what they are and what they can judge):
# what the harness reads of their public project at the commit below, 340 MB, fetched once into
# $RBR_DEV/references/datasets, which every checkout shares. Git checks each file against the commit. Needs git 2.19.
# Usage: scripts/gt86-logs.sh
set -euo pipefail
source "$(dirname "$0")/dev-env.sh"
project=https://github.com/m3rlin45/motorsports_data_notebook
commit=c9cc01168e5b82cb30f1f448d4629a994fd61daa
to=$RBR_DEV/references/datasets/m3rlin45-gt86-track-logs-2025-26
if [ ! -d "$to" ]; then
    echo "fetching the GT86's logs, 340 MB, into $to" >&2
    mkdir -p "$(dirname "$to")"
    new=$(mktemp -d "$(dirname "$to")/new-XXXXXX")
    trap 'rm -rf "$new"' EXIT
    git init -q "$new/logs"
    cd "$new/logs"
    git remote add origin "$project"
    git config core.sparseCheckout true
    printf '%s\n' /LICENSE /data/telemetry/laps.parquet /data/tire_dataset/notes_matches.parquet \
        /data/tire_dataset/weather_hourly/ '/data/tire_dataset/timeseries/*/*_Inferno-86_*.parquet' \
        '/data/lapsim/survey/*.npz' >.git/info/sparse-checkout
    git fetch -q --depth 1 --filter=blob:none origin "$commit"
    git checkout -q FETCH_HEAD
    rm -rf .git
    # Another checkout may have fetched them meanwhile: its copy is the same.
    [ -d "$to" ] || mv "$new/logs" "$to"
fi
echo "$to"
