#!/usr/bin/env bash
# End-to-end check that ReRBR runs with no retail install: it assembles a fresh temporary player home (no install),
# asks the launcher for the exact commands (`rerbr --command`) and drives every given BTB stage with them, so a
# disc-less regression fails here. See notes/sources.md ("What an install still gives") and data/discless-allowlist.txt.
#
#   scripts/discless-smoke.sh -n NGP -c CAR -s STAGE [-c CAR... -s STAGE...] [-C CARS] [-d CODRIVER]
#     [-m CAR-NAME] [-N STEPS] [-a AT] [-S SECONDS] [-k] [-o DIR]
#
# Inputs (arguments or env vars): the NGP 7.4.778 download (the folder with physics.rbz and NGP.dll), car packs and
# BTB stage sources (folders), and optionally a co-driver pack. A car pack is either a whole added-cars folder
# (with cars.ini, as the launcher's Settings > Download cars makes) or a pack folder inside one
# (<cars>/rsfdata/cars/<pack>, which finds its tree by itself and is driven by default); a bare physics pack with
# no tree is refused, since without its model and bank the car cannot start. A stage source is a BTB folder (with
# track.ini). Each is symlinked, never copied, into the layout the no-install launcher expects: NGP 7.4.778/,
# cars/, tracks/ and codrivers/ beside the dedicated game/ folder in a fresh temporary player home (RERBR_HOME),
# with the no-install settings (no_install = on, empty install folder) written beside it. Nothing is read or
# written outside it.
#
# For every startable stage found there (a fresh home: only the given ones) it runs, with the environment and the
# arguments the launcher's --command prints for the saved selection (map, car):
#   (a) rbr-standalone --boot plus the autopilot for N steps (default 60000): the same arguments, --live traded
#       for --autopilot (the viewer's stick/key steering needs --live, so those two pairs are dropped), which must
#       exit 0 and reach the step count (or the finish);
#   (b) one viewer --screenshot (chase, HUD on) of an autopilot drive (--pilot autopilot), its command built like
#       scripts/render-shots.py builds its own (the same DROP list) but keeping the HUD and the launcher's options;
#   (c) once, a few seconds of rbr-sound from an autopilot replay: a short windowed drive (--quit-after) saves the
#       replay, whose header names the viewer's --live command; rbr-sound --replay steps it back to back, so the
#       replay's --pilot pair (a drive flag, not a replay's: "the replay drives") is dropped from a copy of the
#       header first. rbr-sound needs --recording or --replay and has no --help: when the replay cannot be made
#       the render is skipped with the reason printed, not failed.
# A display is needed for (b) and the replay (as for scripts/render-shots.py); (a) is headless.
#
# Every program log is scanned for panic/error/"not found"/"missing" lines (case-insensitive). A panic always
# fails; any other such line must be in data/discless-allowlist.txt (one extended regex a line, `#` comments: the
# known, accepted disc-less gaps with their reason). Any new line fails the run. Prints one line
# (discless-smoke: PASS/FAIL) and exits non-zero on failure. The temp dir is deleted on success unless --keep (or
# -o DIR copies the shots, the sound and the logs out first); on failure it is kept and its path printed.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

ngp=${RBR_DISCLESS_NGP:-}
cars=${RBR_DISCLESS_CARS:-}
car_packs=()
stages=()
codriver=${RBR_DISCLESS_CODRIVER:-}
car_name=${RBR_DISCLESS_CAR_NAME:-}
steps=${RBR_DISCLESS_STEPS:-60000}
at=${RBR_DISCLESS_AT:-500}
sound_secs=${RBR_DISCLESS_SOUND_SECONDS:-3}
keep=0
out=
allowlist=$root/data/discless-allowlist.txt
if [[ -n ${RBR_DISCLESS_CAR:-} ]]; then
    IFS=':' read -ra car_packs <<<"$RBR_DISCLESS_CAR"
fi
if [[ -n ${RBR_DISCLESS_STAGE:-} ]]; then
    IFS=':' read -ra stages <<<"$RBR_DISCLESS_STAGE"
fi
while getopts "n:C:c:s:d:m:N:a:S:ko:h" opt; do
    case $opt in
    n) ngp=$OPTARG ;;
    C) cars=$OPTARG ;;
    c) car_packs+=("$OPTARG") ;;
    s) stages+=("$OPTARG") ;;
    d) codriver=$OPTARG ;;
    m) car_name=$OPTARG ;;
    N) steps=$OPTARG ;;
    a) at=$OPTARG ;;
    S) sound_secs=$OPTARG ;;
    k) keep=1 ;;
    o) out=$OPTARG ;;
    *)
        sed -n '2,30p' "$0"
        exit 2
        ;;
    esac
done
[[ -n $ngp ]] || { echo "discless-smoke: no NGP download (-n DIR or RBR_DISCLESS_NGP)" >&2; exit 2; }
[[ ${#stages[@]} -gt 0 ]] || { echo "discless-smoke: no stages (-s DIR or RBR_DISCLESS_STAGE)" >&2; exit 2; }
[[ -n $cars || ${#car_packs[@]} -gt 0 ]] || {
    echo "discless-smoke: no cars (-C DIR or -c PACK)" >&2
    exit 2
}
[[ $steps =~ ^[0-9]+$ && $steps -gt 0 ]] || { echo "discless-smoke: bad step count $steps" >&2; exit 2; }
[[ $sound_secs =~ ^[0-9]+$ ]] || { echo "discless-smoke: bad sound seconds $sound_secs" >&2; exit 2; }

# The development folders must not leak in: the launcher takes RBR_DATA over the install folder and the other
# variables over the saved NGP paths, which would hide a disc-less regression behind the developer's install.
unset RBR_DATA RBR_PATCH RBR_RECORDINGS RBR_NGP_PHYSICS RBR_NGP_DLL RBR_RSF

missing_bin=0
for bin in rerbr viewer rbr-standalone rbr-sound; do
    [[ -x $root/target/release/$bin ]] || missing_bin=1
done
[[ $missing_bin = 0 ]] || cargo build --release -q -p rbr-launcher -p rbr-render -p rbr-standalone -p rbr-sound \
    --manifest-path "$root/Cargo.toml"
for bin in rerbr viewer rbr-standalone rbr-sound; do
    [[ -x $root/target/release/$bin ]] || { echo "discless-smoke: no $bin binary" >&2; exit 1; }
done

home=$(mktemp -d -t discless-smoke.XXXXXX)
logs=$home/logs
mkdir -p "$home/game" "$home/tracks" "$logs"
trap '[[ $keep = 1 ]] || rm -rf "$home"' EXIT

fail() {
    echo "discless-smoke: FAIL ($1; logs and home kept at $home)" | tee "$logs/summary.txt"
    keep=1
    exit 1
}

# --- content: NGP, cars, stages, co-driver, all symlinked into the fresh home. ---
[[ -f $ngp/physics.rbz ]] || fail "no physics.rbz in NGP download $ngp"
dll=$ngp/NGP.dll
[[ -f $dll ]] || dll=$ngp/Plugins/NGP.dll
[[ -f $dll ]] || fail "no NGP.dll (or Plugins/NGP.dll) in NGP download $ngp"
mkdir -p "$home/NGP 7.4.778"
ln -s "$(cd "$ngp" && pwd)/physics.rbz" "$home/NGP 7.4.778/physics.rbz"
ln -s "$(cd "$(dirname "$dll")" && pwd)/$(basename "$dll")" "$home/NGP 7.4.778/NGP.dll"

# The wholesale added-cars folder (at most one): -C outright, and -c packs that sit in one's rsfdata/cars/.
wholesale=()
consider_wholesale() {
    local real
    real=$(cd "$1" && pwd)
    [[ " ${wholesale[*]} " == *" $real "* ]] || wholesale+=("$real")
}
[[ -z $cars ]] || {
    [[ -f $cars/cars.ini ]] || fail "$cars has no cars.ini (not an added-cars folder)"
    consider_wholesale "$cars"
}
selected_pack=
for pack in ${car_packs[@]+"${car_packs[@]}"}; do
    [[ -d $pack ]] || fail "no car pack $pack"
    if [[ -f $pack/cars.ini ]]; then
        consider_wholesale "$pack"
    elif [[ $(basename "$(dirname "$pack")") = cars && $(basename "$(dirname "$(dirname "$pack")")") = rsfdata ]]; then
        consider_wholesale "$(dirname "$(dirname "$(dirname "$pack")")")"
        [[ -n $car_name ]] || selected_pack=$(basename "$pack")
    else
        fail "car pack $pack is neither an added-cars folder nor in one's rsfdata/cars/ (a bare physics pack has no model or bank to drive with)"
    fi
done
[[ ${#wholesale[@]} -eq 1 ]] || fail "no single added-cars folder (${#wholesale[@]} found)"
ln -s "${wholesale[0]}" "$home/cars"

for src in "${stages[@]}"; do
    [[ -f $src/track.ini ]] || fail "no track.ini in stage source $src"
    ln -s "$(cd "$src" && pwd)" "$home/tracks/$(basename "$src")"
done
if [[ -n $codriver ]]; then
    [[ -d $codriver ]] || fail "no co-driver pack $codriver"
    mkdir -p "$home/codrivers"
    ln -s "$(cd "$codriver" && pwd)" "$home/codrivers/$(basename "$codriver")"
fi
printf '[launcher]\nno_install = on\n' >"$home/launcher-settings.ini"

export RERBR_HOME=$home
launcher=$root/target/release/rerbr

"$launcher" --list >"$logs/list.txt" 2>"$logs/list.err" || fail "rerbr --list: $(tail -1 "$logs/list.err")"
maps=()
while IFS= read -r line; do maps+=("$line"); done < <(grep -oE '^Startable: [0-9]+' "$logs/list.txt" | awk '{print $2}' | sort -n)
[[ ${#maps[@]} -gt 0 ]] || fail "no startable stage ($(grep -c Unavailable "$logs/list.txt") unavailable)"
if [[ -z $car_name && -n $selected_pack ]]; then
    # A pack folder is named apart from its car ("BMW M3 E36 GrpA" is "BMW M3 E36 Group A"): take the name from the
    # list's "Added car: NAME (GROUP, added) — PATH" line for that folder.
    while IFS= read -r line; do
        [[ $line == "Added car: "*" — "*"/rsfdata/cars/$selected_pack" ]] || continue
        line=${line#Added car: }
        line=${line%% — *}
        car_name=${line% (*}
        break
    done <"$logs/list.txt"
    [[ -n $car_name ]] || fail "car pack $selected_pack not listed as an added car"
fi
if [[ -z $car_name ]]; then
    car_name=$(grep -m1 -oP '^Startable car: \K.*(?= \()' "$logs/list.txt" || true)
fi
[[ -n $car_name ]] || fail "no startable car"
esc_name=$(printf '%s' "$car_name" | sed 's/[][\.*^$/]/\\&/g')
grep -i -m1 -q "^Startable car: .*$esc_name" "$logs/list.txt" || fail "no startable car matching $car_name"
car_name=$(grep -oP '^Startable car: \K.*(?= \()' "$logs/list.txt" | grep -i -m1 -F "$car_name" || true)
[[ -n $car_name ]] || fail "no startable car (the match raced the list)"

echo "discless-smoke: ${#maps[@]} stage(s) (${maps[*]}) x $steps steps, car $car_name"

# Viewer arguments the screenshots do not want: drop_n is the slots they occupy (the flag alone, or the
# flag with its value), as in scripts/render-shots.py's DROP.
drop_arg() {
    case $1 in
    --fullscreen)
        drop_n=1
        ;;
    --title | --ghost-weather | --present | --fps | --hud-hide | --size | --quit-after | --save-replay)
        drop_n=2
        ;;
    *)
        return 1
        ;;
    esac
}

# Splits a `rerbr --command` file into cmd_env (VAR=value), viewer_bin, viewer_pre (viewer arguments before
# --live) and standalone_bin/standalone_args (after the standalone's own --live).
split_command() {
    mapfile -t lines <"$1"
    while [[ ${#lines[@]} -gt 0 && -z ${lines[-1]} ]]; do unset 'lines[-1]'; done
    local i=0
    cmd_env=()
    while [[ ${lines[$i]} == *"="* && ${lines[$i]} != /* ]]; do cmd_env+=("${lines[$i]}"); i=$((i + 1)); done
    viewer_bin=${lines[$i]}
    i=$((i + 1))
    viewer_pre=()
    while [[ ${lines[$i]} != "--live" ]]; do
        if drop_arg "${lines[$i]}"; then
            i=$((i + drop_n))
        else
            viewer_pre+=("${lines[$i]}")
            i=$((i + 1))
        fi
    done
    i=$((i + 1)) # the viewer's --live
    standalone_bin=${lines[$i]}
    i=$((i + 1)) # the binary: standalone_args start with the standalone's own --live
    standalone_args=("${lines[@]:$i}")
    [[ ${standalone_args[0]} = --live ]] || fail "unexpected command shape in $1"
}

export_env() {
    local kv
    for kv in ${cmd_env[@]+"${cmd_env[@]}"}; do export "${kv%%=*}=${kv#*=}"; done
}

# --- per stage: the launcher's command, the autopilot boot, the screenshot. ---
pngs=()
for map in "${maps[@]}"; do
    printf '[launcher]\nno_install = on\nmap = %s\ncar = %s\n' "$map" "$car_name" >"$home/launcher-settings.ini"
    "$launcher" --command >"$logs/command-$map.txt" 2>"$logs/command-$map.err" || {
        fail "rerbr --command for map $map: $(tail -1 "$logs/command-$map.err")"
    }
    split_command "$logs/command-$map.txt"
    export_env

    # (a) boot plus autopilot: the standalone's --live trades for --autopilot. The viewer's stick/key
    # steering needs --live, so those two pairs are dropped.
    boot_args=(--autopilot /dev/null)
    skip_next=0
    first=1
    for a in ${standalone_args[@]+"${standalone_args[@]}"}; do
        if [[ $first = 1 ]]; then first=0; continue; fi # the standalone's --live
        if [[ $skip_next = 1 ]]; then skip_next=0; continue; fi
        case $a in
        --stick-steering | --key-steering) skip_next=1 ;;
        *) boot_args+=("$a") ;;
        esac
    done
    timeout 1800 "$standalone_bin" "${boot_args[@]}" --steps "$steps" >"$logs/boot-$map.log" 2>&1 ||
        fail "map $map autopilot exit $?"
    driven=$(grep -oE '[0-9]+ steps driven' "$logs/boot-$map.log" | tail -1 | grep -oE '[0-9]+' || true)
    finish=$(grep -oE '[0-9]+ steps driven, finish [^,]*' "$logs/boot-$map.log" | tail -1 || true)
    if [[ -z $driven ]] || { [[ $driven -lt $steps ]] && [[ $finish == *"not reached"* ]]; }; then
        fail "map $map drove ${driven:-0}/$steps steps ($finish)"
    fi
    echo "discless-smoke: map $map booted, $driven steps driven ($finish)"

    # (b) the screenshot: the viewer's arguments with the screenshot's, then the live process on autopilot.
    [[ -z ${WAYLAND_DISPLAY:-} && -z ${DISPLAY:-} ]] && fail "no display (WAYLAND_DISPLAY or DISPLAY) for the viewer screenshots"
    png=$logs/shot-$map.png
    timeout 900 "$viewer_bin" "${viewer_pre[@]}" --size 1280x720 --screenshot "$png" --view chase --at "$at" \
        --live "$standalone_bin" "${standalone_args[@]}" --pilot autopilot >"$logs/shot-$map.log" 2>&1 ||
        fail "map $map screenshot exit $?"
    [[ -s $png ]] || fail "map $map screenshot missing"
    pngs+=("$png")
    echo "discless-smoke: map $map screenshot ${png##*/} ($(stat -c%s "$png") bytes)"
done

# --- (c) one sound render from an autopilot replay (once, on the first stage). ---
sound_note="skipped"
if [[ $sound_secs -gt 0 ]]; then
    map=${maps[0]}
    if [[ -z ${WAYLAND_DISPLAY:-} && -z ${DISPLAY:-} ]]; then
        sound_note="skipped (no display for the windowed drive)"
        echo "discless-smoke: sound $sound_note"
    else
        printf '[launcher]\nno_install = on\nmap = %s\ncar = %s\n' "$map" "$car_name" >"$home/launcher-settings.ini"
        "$launcher" --command >"$logs/command-sound.txt" 2>/dev/null || fail "rerbr --command for the sound drive"
        split_command "$logs/command-sound.txt"
        export_env
        rrp=$logs/mini.rrp
        if timeout 300 "$viewer_bin" "${viewer_pre[@]}" --size 640x360 --save-replay "$rrp" --quit-after go+8 \
            --live "$standalone_bin" "${standalone_args[@]}" --pilot autopilot >"$logs/mini.log" 2>&1 &&
            [[ -s $rrp ]]; then
            # The saved header names the --live command with --pilot (a drive flag, not a replay's: "the replay
            # drives"), which rbr-sound --replay refuses: drop that pair from a copy of the header (RRP1: the
            # argument count and each length-prefixed argument, then the frames untouched).
            python3 - "$rrp" "$rrp.pilotless" <<'EOF' || fail "replay header patch"
import struct, sys
raw = open(sys.argv[1], 'rb').read()
assert raw[:4] == b'RRP1', 'not a replay (RRP1)'
count, = struct.unpack('<I', raw[4:8])
pos, args = 8, []
for _ in range(count):
    ln, = struct.unpack('<I', raw[pos:pos + 4]); pos += 4
    args.append(raw[pos:pos + ln].decode()); pos += ln
assert '--live' in args, 'the replay has no --live command'
out, skip = [], False
for a in args:
    if skip:
        skip = False
    elif a == '--pilot':
        skip = True
    else:
        out.append(a)
assert len(out) == len(args) - 2, 'the replay has no --pilot pair'
hdr = b'RRP1' + struct.pack('<I', len(out))
for a in out:
    b = a.encode()
    hdr += struct.pack('<I', len(b)) + b
open(sys.argv[2], 'wb').write(hdr + raw[pos:])
EOF
            mv "$rrp.pilotless" "$rrp"
            snd_args=(--replay "$rrp" --out "$logs/sound.wav" --seconds "$sound_secs")
            want=0
            prev=
            while IFS= read -r line; do
                case $line in
                --codriver-mod | --codriver-voice | --codriver-style | --codriver-ranges) want=1 ;;
                *)
                    if [[ $want = 1 ]]; then snd_args+=("$prev" "$line"); want=0; fi
                    ;;
                esac
                prev=$line
            done <"$logs/command-sound.txt"
            if timeout 300 "$root/target/release/rbr-sound" "${snd_args[@]}" >"$logs/sound.log" 2>&1 &&
                [[ $(stat -c%s "$logs/sound.wav" 2>/dev/null || echo 0) -gt 44 ]]; then
                peak=$(grep -oE 'peak [0-9.]+' "$logs/sound.log" | tail -1 || true)
                sound_note="$sound_secs s ${peak:-rendered}"
                echo "discless-smoke: sound $sound_note"
            else
                fail "rbr-sound exit $? ($(tail -1 "$logs/sound.log"))"
            fi
        else
            sound_note="skipped (the windowed replay drive failed; see mini.log)"
            echo "discless-smoke: sound $sound_note"
        fi
    fi
fi

# --- the log scan: panics always fail, other hits need the allowlist. ---
[[ -f $allowlist ]] || fail "no allowlist $allowlist"
patterns=$(mktemp -t discless-patterns.XXXXXX)
grep -v -E '^\s*(#|$)' "$allowlist" >"$patterns"
hits=$(grep -rhiI -E 'panic|error|not found|missing' --include='*.log' --include='*.txt' --include='*.err' "$logs" || true)
new_lines=()
while IFS= read -r line; do
    [[ -n $line ]] || continue
    if [[ ${line,,} == *panic* ]]; then
        fail "panic: $line"
    fi
    grep -Eq -f "$patterns" <<<"$line" || new_lines+=("$line")
done <<<"$hits"
rm -f "$patterns"
if [[ ${#new_lines[@]} -gt 0 ]]; then
    printf '%s\n' "${new_lines[@]}" >"$logs/unallowlisted.txt"
    fail "$(printf '%s\n' "${new_lines[@]}" | head -3 | tr '\n' ';') not in $allowlist (all: logs/unallowlisted.txt)"
fi

summary="discless-smoke: PASS (${#maps[@]} stage(s) x $steps steps, ${#pngs[@]} screenshot(s), sound $sound_note)"
echo "$summary" | tee "$logs/summary.txt"
if [[ -n $out ]]; then
    mkdir -p "$out"
    cp "$logs"/shot-*.png "$logs/sound.wav" "$logs"/*.log "$logs/summary.txt" "$out/" 2>/dev/null || true
    echo "discless-smoke: results copied to $out"
fi
