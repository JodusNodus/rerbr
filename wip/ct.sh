#!/bin/bash
# usage: ct.sh OUTDIR CARS TESTS
source /home/thomas/worktrees/rerbr/phys-car-sweep/scripts/dev-env.sh >/dev/null 2>&1
export RBR_CAR_PACKS=/tmp/phys-car-sweep-packs
cd /home/thomas/worktrees/rerbr/phys-car-sweep
mkdir -p "$1"
time target/release/rbr-standalone --car-tests --boot --stage pad-tarmac --ngp-physics "$RBR_NGP_PHYSICS" \
  --out "$1" --ct-cars "$2" --ct-tests "$3" --ct-pairing plain --ct-tyre catalogue --ct-engine realistic --ct-noise 1 \
  > "$1/stdout.log" 2> "$1/stderr.log"
