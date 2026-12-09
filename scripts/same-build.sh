#!/usr/bin/env bash
# usage: scripts/same-build.sh [BASE_REV]
#
# Whether this checkout's rbr-standalone behaves as BASE_REV's (default main) for a change that must not change
# behaviour: the image after every step (scripts/same-image.py, held typed state lowered, stack left out) on the five
# full recorded drives, and what presentation reads on two of them: each live picture's fields ($RBR_PICTURE_HASH,
# live/picture_hash.rs), the telemetry packets, the steer breakdown and the event records. Every line must end SAME;
# prints PASS or FAIL. The base is built once per commit into /tmp/same-build (a detached worktree, removed after).
# Needs the dev.env folders (scripts/dev-env.sh) and RBR_NGP_PHYSICS.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 1
source scripts/dev-env.sh
work=/tmp/same-build
mkdir -p "$work"
python=$(git rev-parse --path-format=absolute --git-common-dir)/../.venv/bin/python
[ -x "$python" ] || python=python3

base_rev=$(git rev-parse "${1:-main}") || exit 1
base_bin=$work/bin-base-${base_rev:0:12}
if [ ! -x "$base_bin" ]; then
    tree=$work/base-${base_rev:0:12}
    git worktree add -q --detach "$tree" "$base_rev" || exit 1
    (cd "$tree" && CARGO_TARGET_DIR=$work/target-base cargo build --release -q -p rbr-standalone) &&
        cp "$work/target-base/release/rbr-standalone" "$base_bin"
    git worktree remove --force "$tree"
    [ -x "$base_bin" ] || { echo "same-build: the base ${base_rev:0:12} does not build"; exit 1; }
fi
cargo build --release -q -p rbr-standalone || { echo "same-build: this checkout does not build"; exit 1; }
new_bin=$work/bin-new-$$
cp target/release/rbr-standalone "$new_bin"
out=$work/out-$$
mkdir -p "$out"
trap 'rm -rf "$out" "$new_bin"' EXIT
echo "base ${base_rev:0:12}, new $(git rev-parse --short=12 HEAD)$(git diff --quiet HEAD || echo ' (uncommitted changes)')"

# The image after every step.
for run in "ap-fwd-gravel 1 19353" "ap-awd-wet 1 40392" "drive2 5 84084" "ap-rwd-gravel 1 45485" "ap-fwd-fast 1 40392"; do
    set -- $run
    "$python" scripts/same-image.py "$base_bin" "$new_bin" --session "$1" --attempt "$2" --steps "$3" \
        > "$out/$1.image" 2>&1 &
done
wait

# What presentation reads.
R=$RBR_RECORDINGS/rsf
reads() { # tag binary name attempt steps stage flags...
    local tag=$1 bin=$2 name=$3 att=$4 steps=$5 stage=$6
    shift 6
    local args=(--boot --recording "$R/$name/$att/physics.bin" --ngp-physics "$RBR_NGP_PHYSICS"
        --ffb-sensitivity 280,250,280 --head-gasket-durability 10 --setup "$R/$name/$att/setup.lsp" "$@"
        --stage "$stage" --steps "$steps")
    RBR_PICTURE_HASH=$out/$tag.$name.pic "$bin" "${args[@]}" --events-out "$out/$tag.$name.events" \
        > "$out/$tag.$name.live.log" 2>&1 &
    "$bin" "${args[@]}" --telemetry-out "$out/$tag.$name.tel" --steer-breakdown "$out/$tag.$name.steer" \
        > "$out/$tag.$name.headless.log" 2>&1 &
}
for tag in base new; do
    bin=$base_bin
    [ $tag = new ] && bin=$new_bin
    reads $tag "$bin" drive2 5 84084 track-10_O --weather 2 --tyre 6 --rsf-car 55 --auto-gears off --gear-guard off \
        --neutral-lock off --clutch-help off
    reads $tag "$bin" ap-awd-wet 1 40392 track-41_O --weather 2 --tyre 2 --rsf-car 24 --damage realistic \
        --auto-gears off --gear-guard on --neutral-lock off --clutch-help on
done
wait

fail=0
for name in ap-fwd-gravel ap-awd-wet drive2 ap-rwd-gravel ap-fwd-fast; do
    if grep -q "^same image" "$out/$name.image"; then
        echo "$name image SAME"
    else
        echo "$name image DIFFERENT"
        head -8 "$out/$name.image" | cut -c1-300 | sed 's/^/    /'
        fail=1
    fi
done
for name in drive2 ap-awd-wet; do
    for kind in pic tel steer events; do
        a=$out/base.$name.$kind b=$out/new.$name.$kind
        if [ ! -s "$b" ]; then
            echo "$name $kind MISSING (see $kind's log)"
            tail -3 "$out/new.$name.live.log" "$out/new.$name.headless.log" | sed 's/^/    /'
            fail=1
        elif [ $kind = pic ] && [ ! -s "$a" ]; then
            echo "$name $kind not compared: the base writes no picture hash"
        elif cmp -s "$a" "$b"; then
            echo "$name $kind SAME"
        else
            echo "$name $kind DIFFERENT"
            if [ $kind = pic ]; then
                # The first picture that differs and its fields that differ.
                paste -d '\n' "$a" "$b" | awk 'NR % 2 { a = $0; next } a != $0 {
                    n = split(a, x, " "); split($0, y, " "); s = ""
                    for (i = 1; i <= n; i++) if (x[i] != y[i]) { sub(/=.*/, "", x[i]); s = s " " x[i] }
                    print "    picture " NR / 2 ":" s; exit }'
            else
                cmp "$a" "$b" | sed "s|$out/||g; s/^/    /"
            fi
            fail=1
        fi
    done
done
[ $fail = 0 ] && echo "same-build: PASS" || echo "same-build: FAIL"
exit $fail
