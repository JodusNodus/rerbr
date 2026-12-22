#!/bin/bash
# Device traces of the wheel's force feedback, without ptrace or root:
# harness/ffb_trace.c preloaded into the process that writes to the wheel's /dev/input/event* (Proton's winedevice
# for the probe, rbr-input's ffb_play example for ours) logs every EVIOCSFF, EVIOCRMFF and EV_FF write
# (notes/ngp.md "Force feedback"; harness/ffb_trace.py reads the logs). The wheel turns by itself: keep runs short.
#
#   harness/ffb_trace.sh probe NAME FILE   Proton's dinput plays FILE as NGP calls it (harness/probes/ffb_replay.c)
#   harness/ffb_trace.sh ours NAME FILE    rbr_input::ffb::Wheel plays FILE (`seconds magnitude` lines,
#                                          ffb_trace.py magnitudes) under the same lock
#   harness/ffb_trace.sh fetch NAME DIR    the trace to DIR
#
# Traces: $RBR_FFB_TRACE/NAME/ffb-<pid>.txt.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/../scripts/dev-env.sh"
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cmd=${1:-}
name=${2:-}
[[ "$name" =~ ^[A-Za-z0-9_-]+$ ]] || { sed -n '2,13p' "$0" >&2; exit 1; }
proton=${RBR_PROTON:-}
# the lock every wheel run holds
trace=${RBR_FFB_TRACE:?set RBR_FFB_TRACE to the FFB trace directory (notes/verification.md)}
toolchain=${RBR_TOOLCHAIN:?set RBR_TOOLCHAIN to the MSVC 7.1 toolchain (notes/verification.md)}
lock=${RSF_LOCK:-/tmp/rbr-rsf-run.lock}
[[ "$lock" =~ ^/[A-Za-z0-9._/-]+$ && "$proton" =~ ^(/[A-Za-z0-9._/-]+)?$ ]] ||
  { echo "bad RSF_LOCK or RBR_PROTON" >&2; exit 1; }

build() {
  mkdir -p "$trace"
  (cd "$trace" && cc -O2 -Wall -shared -fPIC -fno-stack-protector \
    -U_FORTIFY_SOURCE -o ffb_trace.so "$root/harness/ffb_trace.c")
}

case $cmd in
  probe)
    file=$3
    build
    out=$trace/$name
    rm -rf "$out" && mkdir -p "$out"
    export WINEPREFIX=$toolchain/wineprefix WINEDEBUG=-all
    wine "$toolchain/msvc71/bin/cl.exe" /nologo /O2 "$root/harness/probes/ffb_replay.c" \
      /Fo"$out/" /Fe"$out/ffb_replay.exe" /link "/LIBPATH:$toolchain/msvc71/lib" \
      /ENTRY:start /SUBSYSTEM:WINDOWS kernel32.lib user32.lib dinput8.lib dxguid.lib msvcrt.lib >"$out/cl.txt" ||
      { cat "$out/cl.txt"; exit 1; }
    cp "$file" "$out/ffb_replay.txt"
    exec 9>"$lock"
    flock -n 9 || { echo "another run holds $lock" >&2; exit 1; }
    # Proton in a prefix of its own (made on first use)
    (cd "$out" && WINEPREFIX=$trace/prefix ${proton:+PROTONPATH=$proton} GAMEID=umu-rbr-ffb-trace \
      WAYLAND_DISPLAY=wayland-1 DISPLAY=:0 XDG_RUNTIME_DIR=/run/user/$(id -u) \
      LD_PRELOAD=$trace/ffb_trace.so FFB_TRACE_DIR="$out" umu-run ./ffb_replay.exe >"$out/proton.log" 2>&1)
    cat "$out/ffb_replay.log"
    wc -l "$out"/ffb-*.txt
    ;;
  ours)
    file=$3
    build
    out=$trace/$name
    rm -rf "$out" && mkdir -p "$out"
    nice -n 10 cargo build -q --release -j 4 --manifest-path "$root/Cargo.toml" -p rbr-input --example ffb_play
    cp "$file" "$trace/$name.magnitudes"
    exec 9>"$lock"
    flock -n 9 || { echo "another run holds $lock" >&2; exit 1; }
    LD_PRELOAD=$trace/ffb_trace.so FFB_TRACE_DIR="$out" "$root/target/release/examples/ffb_play" \
      "$trace/$name.magnitudes" --device G923
    wc -l "$out"/ffb-*.txt
    ;;
  fetch)
    dir=$3
    mkdir -p "$dir"
    cp -a "$trace/$name/." "$dir/"
    echo "$dir" ;;
  *) sed -n '2,13p' "$0" >&2; exit 1 ;;
esac
