#!/usr/bin/env bash
# usage: scripts/same-build.sh [BASE_REV]
#
# Whether this checkout's rbr-standalone behaves as BASE_REV's (default main) for a change that must not change
# behaviour: what presentation reads on two full recorded drives: each live picture's fields ($RBR_PICTURE_HASH,
# live/picture_hash.rs), the telemetry packets, the steer breakdown and the event records. The image is not compared:
# retired words keep their boot values by design (notes/status.md, 2026-12-09); scripts/same-image.py still compares
# it on demand. The tyre-particle payloads (PTC1) are compared with their residue lanes masked: the gaps between
# the fields and the normal's and motion's w, which the original fills with stack leftovers no reader reads and the
# value-built payload leaves 0 (crates/rbr-physics/src/step/wheel/step.rs, emit_tyre_particles); the picture's
# `tyres` field, the same payloads unmasked, is left out of its compare. Every line must end SAME;
# prints PASS or FAIL. The base binary and its reference outputs are cached once per commit in /tmp/same-build (a
# detached worktree, removed after). Builds use the `gate` profile (`codegen-units = 16` for fast rebuilds) when
# BASE_REV defines it, falling back to `release` for older commits.
# Needs the dev.env folders (scripts/dev-env.sh) and RBR_NGP_PHYSICS.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 1
source scripts/dev-env.sh
work=/tmp/same-build
mkdir -p "$work"

base_rev=$(git rev-parse "${1:-main}") || exit 1
base_short=${base_rev:0:12}
base_bin=$work/bin-base-$base_short
ref=$work/ref-$base_short
mkdir -p "$ref"
if [ ! -x "$base_bin" ]; then
    tree=$work/base-$base_short
    git worktree add -q --detach "$tree" "$base_rev" || exit 1
    if grep -q '^\[profile\.gate\]' "$tree/Cargo.toml" 2>/dev/null; then
        (cd "$tree" && CARGO_TARGET_DIR=$work/target-base cargo build --profile gate -q -p rbr-standalone) &&
            cp "$work/target-base/gate/rbr-standalone" "$base_bin"
    else
        (cd "$tree" && CARGO_TARGET_DIR=$work/target-base cargo build --release -q -p rbr-standalone) &&
            cp "$work/target-base/release/rbr-standalone" "$base_bin"
    fi
    git worktree remove --force "$tree"
    [ -x "$base_bin" ] || { echo "same-build: the base $base_short does not build"; exit 1; }
fi
cargo build --profile gate -q -p rbr-standalone --bin rbr-standalone ||
    { echo "same-build: this checkout does not build"; exit 1; }
new_bin=$work/bin-new-$$
cp target/gate/rbr-standalone "$new_bin"
out=$work/out-$$
mkdir -p "$out"
trap 'rm -rf "$out" "$new_bin"' EXIT
echo "base $base_short, new $(git rev-parse --short=12 HEAD)$(git diff --quiet HEAD || echo ' (uncommitted changes)')"

# What presentation reads, in parallel (cached for base per commit SHA under $ref, written atomically so partial runs
# aren't reused; later runs only simulate `new`).
R=$RBR_RECORDINGS/rsf
reads() { # tag binary dst name attempt steps stage flags...
    local tag=$1 bin=$2 dst=$3 name=$4 att=$5 steps=$6 stage=$7
    shift 7
    local args=(--boot --recording "$R/$name/$att/physics.bin" --ngp-physics "$RBR_NGP_PHYSICS"
        --ffb-sensitivity 280,250,280 --head-gasket-durability 10 --setup "$R/$name/$att/setup.lsp" "$@"
        --stage "$stage" --steps "$steps")
    if [ "$tag" = new ] || [ ! -s "$dst/$name.events" ] || [ ! -s "$dst/$name.pic" ]; then
        (
            # A read's exit status is its own comparison with the recording (1 is usual with these options): not checked.
            RBR_PICTURE_HASH="$out/$tag.$name.pic.tmp" "$bin" "${args[@]}" --events-out "$out/$tag.$name.events.tmp" \
                > "$out/$tag.$name.live.log" 2>&1
            [ -f "$out/$tag.$name.events.tmp" ] || exit 1
            mv "$out/$tag.$name.events.tmp" "$dst/$name.events"
            [ -f "$out/$tag.$name.pic.tmp" ] && mv "$out/$tag.$name.pic.tmp" "$dst/$name.pic" || true
        ) &
    fi
    if [ "$tag" = new ] || [ ! -s "$dst/$name.tel" ] || [ ! -s "$dst/$name.steer" ]; then
        (
            "$bin" "${args[@]}" --telemetry-out "$out/$tag.$name.tel.tmp" --steer-breakdown "$out/$tag.$name.steer.tmp" \
                > "$out/$tag.$name.headless.log" 2>&1
            [ -f "$out/$tag.$name.tel.tmp" ] && [ -f "$out/$tag.$name.steer.tmp" ] || exit 1
            mv "$out/$tag.$name.tel.tmp" "$dst/$name.tel"
            mv "$out/$tag.$name.steer.tmp" "$dst/$name.steer"
        ) &
    fi
}
for tag in base new; do
    bin=$base_bin dst=$ref
    [ $tag = new ] && { bin=$new_bin; dst=$out/new; mkdir -p "$dst"; }
    reads $tag "$bin" "$dst" drive2 5 84084 track-10_O --weather 2 --tyre 6 --rsf-car 55 --auto-gears off --gear-guard off \
        --neutral-lock off --clutch-help off
    reads $tag "$bin" "$dst" ap-awd-wet 1 40392 track-41_O --weather 2 --tyre 2 --rsf-car 24 --damage realistic \
        --auto-gears off --gear-guard on --neutral-lock off --clutch-help on
done
wait

# The event records with each PTC1 payload's residue lanes zeroed (see the top).
masked_events() {
    python3 -c '
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read())
gaps = [(0x04, 0x10), (0x30, 0x40), (0x4c, 0x50), (0x5c, 0x80), (0x8c, 0x90), (0x9c, 0xa0)]
i = 0
while i + 8 <= len(b):
    n = struct.unpack_from("<I", b, i + 4)[0]
    j, end = i + 8, i + 8 + n
    while j + 8 <= end:
        m = struct.unpack_from("<I", b, j + 4)[0]
        if b[j:j + 4] == b"PTC1":
            for p in range(j + 8, j + 8 + m, 0xb0):
                for lo, hi in gaps:
                    b[p + lo:p + hi] = bytes(hi - lo)
        j += 8 + m
    i = end
try:
    sys.stdout.buffer.write(b)
except BrokenPipeError:  # cmp stops reading at the first difference
    pass' "$1"
}

fail=0
for name in drive2 ap-awd-wet; do
    for kind in pic tel steer events; do
        a=$ref/$name.$kind b=$out/new/$name.$kind
        if [ ! -s "$b" ]; then
            echo "$name $kind MISSING (see $kind's log)"
            tail -n 3 "$out/new.$name.live.log" "$out/new.$name.headless.log" | sed 's/^/    /'
            fail=1
        elif [ $kind = pic ] && [ ! -s "$a" ]; then
            echo "$name $kind not compared: the base writes no picture hash"
        elif [ $kind = events ] && cmp -s <(masked_events "$a") <(masked_events "$b"); then
            echo "$name $kind SAME (PTC1 residue masked)"
        elif [ $kind = pic ] && cmp -s <(sed 's/ tyres=[^ ]*//' "$a") <(sed 's/ tyres=[^ ]*//' "$b"); then
            echo "$name $kind SAME (tyres left to the events)"
        elif cmp -s "$a" "$b"; then
            echo "$name $kind SAME"
        else
            echo "$name $kind DIFFERENT"
            if [ $kind = events ]; then
                cmp <(masked_events "$a") <(masked_events "$b") | sed 's/^/    masked: /'
            elif [ $kind = pic ]; then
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
