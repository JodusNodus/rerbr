#!/bin/bash
# The guide's rules (AGENTS.md) over added lines, plus the physics guides against the current tree.
# Needs no queue. rust-check.sh runs it.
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

rule "A comment states the rule and why it holds; git has the date:" \
    "$(grep -E '(^|[[:space:]])//.*\b20[0-9]{2}-[0-9]{2}-[0-9]{2}\b' <<<"$added")"
rule "Never branch on an error's text: give the error a type and match on it:" \
    "$(grep -E '(is_err_and\(|Err\((e|err|error)\) if ).*\.(contains|starts_with|ends_with)\(' <<<"$added" | grep -v 'assert')"
rule "A shared helper has this name (AGENTS.md, Shared helpers): use it, or extend it there:" \
    "$(grep -E '\bfn (u16_at|u32_at|f32_at|c_str|smoothstep)\b' <<<"$added" | grep -vE '^crates/(rbr-formats/src/le|rbr-math/src/math/mod)\.rs:')"
rule "A text a player reads goes in crates/rbr-lang/lang/en.json (docs/development.md, Texts): use t!:" \
    "$(grep -E '^crates/(rbr-launcher/src|rbr-render/src/hud)/' <<<"$added" |
        grep -E '(label|button|link|heading|hint|_text|row|RichText::new)\(([^"]*, )?"[A-Z][a-z]+[ a-z.…:]' |
        grep -vE 'assert|id_salt|"(ReRBR|RallySimFans|Richard Burns Rally)')"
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

# A reference to a note or a section that went, a note the guide does not list, a note that became a log.
scripts/notes-check.py || fail=1

# The generated measurements and version are checkable. Changes in feel, advice and evidence need a reader.
python3 scripts/physics-docs.py --base "$base" || fail=1
changed=$(git diff --name-only "$base") || exit 1
if grep -Eq -e '^crates/rerbr-(car-(physics|damage|contract)|tyre-model|water|contacts)/' \
            -e '^crates/rbr-(physics|world|engine|ffb|car-spec|ngp-car)/' \
            -e '^crates/rbr-(standalone|recording)/src/physics|^data/(tyres/|physics-outcomes|tyre-)' \
            <<<"$changed"$'\n'"$new"; then
    echo "Physics change — review the player and engineering docs, decisions and notes (docs/development.md#working-on-the-physics)."
    echo "Report what changed or why the docs still hold."
fi

[ $fail = 0 ] && echo "guide-check: PASS" || echo "guide-check: FAIL"
exit $fail
