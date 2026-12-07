#!/usr/bin/env bash
# spa26-review-live.sh STAGE_DIR SOCKET: the review player's live viewer of one installed stage, headless, dev env sourced, in its
# own memory-capped scope (heavy). Started by spa26-review through the slot. VIEWER names the viewer binary.
unset DISPLAY WAYLAND_DISPLAY
cd "$HOME/worktrees/rerbr/staging-track-maker" && source scripts/dev-env.sh >/dev/null 2>&1
exec "${SPA26_TOOLS:-$HOME/rerbr-tracks/night-tools}/heavy" 8G "${VIEWER:-$HOME/worktrees/rerbr/staging-track-maker/target/release/viewer}" "$1/track-1_M" \
  --serve "$2" --headless --size 960x540 --fov 75 --no-hud --no-sound --enhance all,grass
