#!/usr/bin/env bash
# spa26-review-frames.sh KEY...: the review player's stage frames for each KEY, headless, dev env sourced (run through the slot).
T=$(dirname "$(readlink -f "$0")")
exec >> /tmp/spa26/review-frames.log 2>&1
unset DISPLAY WAYLAND_DISPLAY
cd "$HOME/worktrees/rerbr/staging-track-maker" && source scripts/dev-env.sh >/dev/null 2>&1
for k in "$@"; do echo "$(date +%H:%M) $k"; nice -n 19 python3 -I "$T/spa26-review-frames" "$k" 10; done
echo "$(date +%H:%M) REVIEW-FRAMES-ALL-DONE"
