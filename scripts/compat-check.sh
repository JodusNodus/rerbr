#!/bin/bash
# Run Rust tests and recorded input checks with the data configured in dev.env.
set -euo pipefail
export RUST_CHECK_ALL=${RUST_CHECK_ALL:-1}
exec "$(dirname "$0")/rust-check.sh" --compat "$@"
