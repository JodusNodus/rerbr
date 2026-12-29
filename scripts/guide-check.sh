#!/bin/bash
# The guide's rules (AGENTS.md) a script can read, over the lines this change adds: older lines are left alone, so a rule
# holds from the day it is written. Each failure names the line and what to write instead. Takes under a second and needs
# no queue; rust-check.sh runs it.
# Usage: scripts/guide-check.sh [BASE]   (default: the merge base with main; uncommitted changes count)
set -uo pipefail
cd "$(dirname "$0")/.."
base=${1:-$(git merge-base HEAD main)} || exit 1
diff=$(git diff -U0 --no-color --no-ext-diff "$base" -- 'crates/*.rs') || exit 1
new=$(git diff --diff-filter=A --name-only "$base" && git ls-files --others --exclude-standard) || exit 1
fail=0

# rule TEXT HITS: fails with the rule and where it is broken, when anything breaks it.
rule() {
    [ -z "$2" ] && return
    printf '%s\n' "$1"
    sed 's/^/    /' <<<"$2"
    fail=1
}

# The added lines as FILE:LINE: TEXT.
added=$(awk '/^\+\+\+ /{file = substr($0, 7); next}
    /^@@ /{split($3, at, /[+,]/); line = at[2]; next}
    /^\+/{print file ":" line++ ": " substr($0, 2)}' <<<"$diff")

rule "A comment states the rule and why it holds; the date goes in the area's note:" \
    "$(grep -E '(^|[[:space:]])//.*\b20[0-9]{2}-[0-9]{2}-[0-9]{2}\b' <<<"$added")"
rule "Never branch on an error's text: give the error a type and match on it:" \
    "$(grep -E '(is_err_and\(|Err\((e|err|error)\) if ).*\.(contains|starts_with|ends_with)\(' <<<"$added" | grep -v 'assert')"
rule "A shared helper has this name (AGENTS.md, Shared helpers): use it, or extend it there:" \
    "$(grep -E '\bfn (u16_at|u32_at|f32_at|c_str|smoothstep)\b' <<<"$added" | grep -vE '^crates/(rbr-formats/src/le|rbr-math/src/math/mod)\.rs:')"
rule "Never commit game files:" \
    "$(grep -iE '\.(bnk|cab|col|dll|dls|exe|fnc|iso|kn5|lbs|lsp|mat|rbz|sga|sgc|sgs|trk)$' <<<"$new")"

# The files beside a crate's tests/all.rs that neither it nor the crate's Cargo.toml names.
unlisted=$(for all in crates/*/tests/all.rs; do
    for file in "${all%all.rs}"*.rs; do
        name=$(basename "$file" .rs)
        [ "$name" = all ] || grep -q "^mod $name;" "$all" || grep -q "^name = \"$name\"" "${all%tests/all.rs}Cargo.toml" ||
            echo "$file"
    done
done)
rule "A test file that tests/all.rs does not list never runs: add its mod line there:" "$unlisted"

[ $fail = 0 ] && echo "guide-check: PASS" || echo "guide-check: FAIL"
exit $fail
