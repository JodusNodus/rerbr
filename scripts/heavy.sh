#!/bin/bash
# Runs a heavy command (a check, a sweep, a survey, a wide cargo test) one at a time on this machine, in its own
# memory-capped systemd scope, so a run that outgrows memory is killed alone instead of the terminal or agent manager
# it was started from (systemd-oomd kills a whole scope: a check started from a tmux pane takes the pane's session
# with it). Several worktrees' runs queue on one lock (/tmp/rerbr-heavy.lock) rather than add up.
#   scripts/heavy.sh COMMAND [ARGS...]
# RBR_HEAVY_MEMORY caps the scope (default 60%, systemd's MemoryMax syntax); swap is capped at 2G so a run fails fast
# instead of thrashing. Without systemd-run (macOS, no user session) only the lock applies; without flock, neither.
# rust-check.sh and gate.sh go through it themselves; a command already inside it (RBR_HEAVY=1) runs as it is.
set -euo pipefail
[ $# -gt 0 ] || { echo "usage: scripts/heavy.sh COMMAND [ARGS...]" >&2; exit 2; }
if [ -n "${RBR_HEAVY:-}" ] || ! command -v flock >/dev/null; then
    exec "$@"
fi
export RBR_HEAVY=1
lock=/tmp/rerbr-heavy.lock
scope=()
if command -v systemd-run >/dev/null && systemd-run --user --scope --quiet true 2>/dev/null; then
    scope=(systemd-run --user --scope --quiet -p "MemoryMax=${RBR_HEAVY_MEMORY:-60%}" -p MemorySwapMax=2G --)
fi
# A compile cache server (sccache as cargo's rustc-wrapper, docs/development.md) must not start inside a run: it would
# inherit the lock's descriptor and hold the lock while it lives. Start its user service first where there is one.
if systemctl --user cat sccache.service >/dev/null 2>&1 && ! systemctl --user is-active --quiet sccache.service; then
    systemctl --user start sccache.service || true
fi
exec 9>"$lock"
if ! flock -n 9; then
    echo "heavy: waiting for another heavy run on this machine ($lock)" >&2
    flock 9
fi
exec "${scope[@]}" "$@"
