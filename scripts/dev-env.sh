# Sourced by the scripts (and run by harness/dev_env.py): loads dev.env and fills in the development folders.
# dev.env is this checkout's, else the main checkout's (worktrees share it); KEY=value lines, `#` comments, `~` and
# `$VAR` expanded. A variable already set in the environment wins over the file. dev.env.example lists the keys.
# shellcheck shell=bash

# Another shell (zsh) has no BASH_SOURCE, so it would miss dev.env and export the defaults instead.
if [ -z "${BASH_VERSION:-}" ]; then
    echo "scripts/dev-env.sh: source it from bash (bash -c 'source scripts/dev-env.sh; ...')" >&2
    return 1 2>/dev/null || exit 1
fi

_dev_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
_dev_file=$_dev_root/dev.env
if [[ ! -f $_dev_file ]]; then
    _dev_common=$(git -C "$_dev_root" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) &&
        _dev_file=$(dirname "$_dev_common")/dev.env
fi
if [[ -f $_dev_file ]]; then
    while IFS= read -r _dev_line || [[ -n $_dev_line ]]; do
        _dev_line=${_dev_line%%#*}
        [[ $_dev_line =~ ^[[:space:]]*([A-Za-z_][A-Za-z0-9_]*)=(.*)$ ]] || continue
        _dev_key=${BASH_REMATCH[1]}
        _dev_value=${BASH_REMATCH[2]%"${BASH_REMATCH[2]##*[![:space:]]}"}
        [[ -n ${!_dev_key+set} || -z $_dev_value ]] && continue
        _dev_value=${_dev_value/#\~/$HOME}
        _dev_value=$(eval "printf '%s' \"$_dev_value\"")
        export "$_dev_key=$_dev_value"
    done <"$_dev_file"
fi

# The folders the remaining scripts default into, each overridable: the MSVC toolchain the FFB probe build
# uses and the runs'/FFB traces' output. RBR_CAR_PACKS (from dev.env, no default) lists folders holding NGP pack
# folders/zips (`:`-separated) for rbr-ngp-car's tests and ngp-car-spec-drive-check.sh; unset skips them.
export RBR_DEV=${RBR_DEV:-$HOME/rerbr-dev}
export RBR_TOOLCHAIN=${RBR_TOOLCHAIN:-$RBR_DEV/toolchain}  # MSVC 7.1 (msvc71/) and its Wine prefix (wineprefix/)
export RBR_RUNS=${RBR_RUNS:-$RBR_DEV/runs}                  # the sweeps' output
export RBR_FFB_TRACE=${RBR_FFB_TRACE:-$RBR_DEV/ffb-trace}

unset _dev_root _dev_file _dev_common _dev_line _dev_key _dev_value
