#!/bin/bash
# Runs a heavy command (a check, a sweep, a survey, a wide cargo test) one at a time on this machine, in its own
# memory-capped systemd scope, so a run that outgrows memory is killed alone instead of the terminal or agent manager
# it was started from (systemd-oomd kills a whole scope: a check started from a tmux pane takes the pane's session
# with it). Several worktrees' runs queue on one lock (/tmp/rerbr-heavy.lock) rather than add up.
#   scripts/heavy.sh COMMAND [ARGS...]
#   scripts/heavy.sh --status    the run holding the lock and the runs waiting for it
# Other projects queue on the same lock through a link on the PATH (ln -s <checkout>/scripts/heavy.sh
# ~/.local/bin/heavy).
# RBR_HEAVY_MEMORY caps the scope (default 60%, systemd's MemoryMax syntax); swap is capped at 2G so a run fails fast
# instead of thrashing. RBR_HEAVY_TIMEOUT stops a run after that many minutes (default 40, 0 for none; the sweeps set
# none) so a run that slowed down or hung frees the queue: TERM to its process group, KILL 30 s later, exit 124.
# RBR_HEAVY_MIN_FREE (GB, default 20, 0 for none) is the free space a run needs to start, on the disks of its directory,
# /tmp and cargo's `build-dir` where one is set (docs/development.md); short of it the run is refused with exit 75.
# Without systemd-run (macOS, no user session) only the lock applies; without flock, neither.
# rust-check.sh, gate.sh and test.sh go through it themselves; a command already inside it (RBR_HEAVY=1) runs as it is.
# The lock is this script's, not the command's: the command runs without the lock's descriptor, so the lock ends when
# the command does, whatever it leaves running. TERM, HUP and INT are passed on to the command.
set -euo pipefail
lock=/tmp/rerbr-heavy.lock
holder=$lock.holder # "<pid> <start, epoch s> <directory> <command>" of the run holding the lock

# held: the holder's line as "<directory>: <command> (<n> s)", or "an older heavy.sh's run" when it left none.
held() {
    local pid start dir cmd
    if read -r pid start dir cmd 2>/dev/null <"$holder" && kill -0 "$pid" 2>/dev/null; then
        echo "$dir: $cmd ($(($(date +%s) - start)) s)"
    else
        echo "an older heavy.sh's run"
    fi
}

if [ "${1:-}" = --status ]; then
    command -v flock >/dev/null || { echo "no flock: runs are not queued"; exit 0; }
    if flock -n "$lock" true 2>/dev/null; then echo "free"; else echo "running: $(held)"; fi
    read -r holder_pid _ 2>/dev/null <"$holder" || holder_pid=
    for pid in $(pgrep -f '^[^ ]*bash ([^ ]*/)?heavy(\.sh)? [^-]' || true); do
        [ "$pid" = "$$" ] || [ "$pid" = "$holder_pid" ] && continue
        echo "waiting: $(readlink "/proc/$pid/cwd" 2>/dev/null): $(tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null)"
    done
    exit 0
fi
[ $# -gt 0 ] || { echo "usage: ${0##*/} COMMAND [ARGS...] | --status" >&2; exit 2; }
# Without flock the command runs as it is, marked as inside: rust-check.sh, gate.sh and test.sh would else come back here.
if [ -n "${RBR_HEAVY:-}" ] || ! command -v flock >/dev/null; then
    export RBR_HEAVY=1
    exec "$@"
fi
export RBR_HEAVY=1
scope=()
if command -v systemd-run >/dev/null && systemd-run --user --scope --quiet true 2>/dev/null; then
    scope=(systemd-run --user --scope --quiet -p "MemoryMax=${RBR_HEAVY_MEMORY:-60%}" -p MemorySwapMax=2G)
    # systemd-run would expand $$ and ${NAME} in the command's arguments itself (the option is systemd 254's).
    if [[ $(systemd-run --help) = *--expand-environment* ]]; then scope+=(--expand-environment=no); fi
    scope+=(--)
fi
# A compile cache server (sccache as cargo's rustc-wrapper, docs/development.md) must not start inside a run: it would
# live in the run's scope and its memory cap. Start its user service first where there is one.
if systemctl --user cat sccache.service >/dev/null 2>&1 && ! systemctl --user is-active --quiet sccache.service; then
    systemctl --user start sccache.service || true
fi
limit=${RBR_HEAVY_TIMEOUT:-40}
timer=()
if [ "$limit" != 0 ] && command -v timeout >/dev/null; then
    timer=(timeout --kill-after=30 "${limit}m")
fi
exec 9>"$lock"
if ! flock -n 9; then
    echo "heavy: waiting for $(held)" >&2
    flock 9
fi
# A run that fills the disk dies midway (and takes the other sessions' writes with it): refuse to start one short of
# space, checked once the lock is ours.
need=${RBR_HEAVY_MIN_FREE:-20}
if [ "$need" != 0 ]; then
    build=${CARGO_BUILD_BUILD_DIR:-$(sed -n 's/^build-dir *= *"\([^"]*\)".*/\1/p' "${CARGO_HOME:-$HOME/.cargo}/config.toml" 2>/dev/null || true)}
    build=${build%%/\{*} # The folder above a template's checkouts.
    for dir in "$PWD" /tmp ${build:+"$build"}; do
        free=$(df --output=avail -BG "$dir" 2>/dev/null | tail -1 | tr -dc 0-9) || free=
        if [ -n "$free" ] && [ "$free" -lt "$need" ]; then
            echo "heavy: only ${free} GB free on $dir's disk, below RBR_HEAVY_MIN_FREE=${need} GB: free space (old /tmp" \
                "outputs, cargo clean in a worktree that is done) before running" >&2
            exit 75
        fi
    done
fi
echo "$$ $(date +%s) $PWD $*" >"$holder"
( trap - INT QUIT; exec ${scope[@]+"${scope[@]}"} ${timer[@]+"${timer[@]}"} "$@" ) 9>&- <&0 &
child=$!
trap 'kill -TERM "$child" 2>/dev/null || true' TERM HUP
trap 'kill -INT "$child" 2>/dev/null || true' INT
# A trap interrupts wait; wait again until the command has ended.
while :; do
    status=0
    wait "$child" || status=$?
    kill -0 "$child" 2>/dev/null || break
done
if [ "$status" = 124 ] && [ ${#timer[@]} -gt 0 ]; then
    echo "heavy: stopped after $limit min (RBR_HEAVY_TIMEOUT): a check far past its usual time is a slowdown to find" >&2
fi
exit "$status"
