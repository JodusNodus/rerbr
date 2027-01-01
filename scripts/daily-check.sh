#!/bin/bash
# The checks too slow for every merge, once a day on main and before a release: every crate's clippy and tests, those that
# need the installed game too (--compat names what dev.env leaves unset), the NGP
# gate (rust-check.sh, RUST_CHECK_ALL=1), the physical car's driving gate (gate.sh) and a real car's track drives
# (gt86-check.sh, skipped where its logs are not). A merge runs rust-check.sh only,
# so this is where a driving regression or a dependent crate's broken test shows.
# Its result on main is kept in the git folder every worktree shares, and rust-check.sh ends with it: whoever merges
# sees that main is broken, or that the check is due. A failure lists the merges since the last pass.
# Run it in the main checkout, whose build it reuses, with no uncommitted changes. A merge that lands while it runs
# makes the result count for nothing: run it again. A commit that is not on main (a release branch, in its worktree) is
# checked the same way and nothing is kept.
# Usage: scripts/daily-check.sh [--status]
set -uo pipefail
cd "$(dirname "$0")/.."
kept=$(git rev-parse --path-format=absolute --git-common-dir)/daily-check # .pass and .fail: "<commit> <epoch s>"
day=$((24 * 3600))

status() {
    local commit at hours merges
    if read -r commit at 2>/dev/null <"$kept.fail"; then
        echo "daily check: main FAILED at ${commit:0:9}: mend it before merging anything else"
    elif read -r commit at 2>/dev/null <"$kept.pass"; then
        hours=$((($(date +%s) - at) / 3600))
        merges=$(git rev-list --count --merges --first-parent "$commit..main" 2>/dev/null || echo "?")
        echo "daily check: main passed at ${commit:0:9}, $hours h ago, $merges merges since"
        [ $(($(date +%s) - at)) -lt $day ] || echo "daily check: due, run scripts/daily-check.sh after this merge"
    else
        echo "daily check: no result here yet, run scripts/daily-check.sh after this merge"
    fi
}

case ${1:-} in
--status) status; exit 0 ;;
"") ;;
*) echo "usage: scripts/daily-check.sh [--status]" >&2; exit 2 ;;
esac
# Before the wait for the queue, and again when its turn comes.
[ -z "$(git status --porcelain)" ] || { echo "daily-check: uncommitted changes here: they belong to no commit, so nothing was run" >&2; exit 2; }
# All checks in one turn of the queue.
[ -n "${RBR_HEAVY:-}" ] || exec scripts/heavy.sh scripts/daily-check.sh
commit=$(git rev-parse HEAD)
read -r passed _ 2>/dev/null <"$kept.pass" || passed=
fail=0
RUST_CHECK_ALL=1 RUST_CHECK_BASE=${RUST_CHECK_BASE:-$passed} scripts/rust-check.sh --compat || fail=1
scripts/gate.sh || fail=1
scripts/gt86-check.sh || fail=1
if [ "$(git rev-parse HEAD)" != "$commit" ] || [ -n "$(git status --porcelain)" ]; then
    echo "daily-check: the checkout changed while it ran, so the result counts for no commit: run it again" >&2
    exit 1
fi
if git merge-base --is-ancestor "$commit" main 2>/dev/null; then
    if [ $fail = 0 ]; then
        echo "$commit $(date +%s)" >"$kept.pass"
        rm -f "$kept.fail"
    else
        echo "$commit $(date +%s)" >"$kept.fail"
        [ -z "$passed" ] || { echo "merged since the last pass:"; git log --first-parent --format='    %h %s' "$passed..$commit"; }
    fi
fi
[ $fail = 0 ] && echo "daily-check: PASS" || echo "daily-check: FAIL"
exit $fail
