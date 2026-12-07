#!/usr/bin/env bash
# spa26-review-ride.sh KEY [FPS]: the review player's ride-along video of one stage, headless, dev env sourced (run through the slot, SLOT_GB=8).
T=$(dirname "$(readlink -f "$0")")
exec >> "/tmp/spa26/review-ride-$1.log" 2>&1
unset DISPLAY WAYLAND_DISPLAY
cd "$HOME/worktrees/rerbr/staging-track-maker" && source scripts/dev-env.sh >/dev/null 2>&1
echo "$(date +%H:%M) $1"; nice -n 19 python3 -I "$T/spa26-review-ride" "$1" "${2:-15}"
