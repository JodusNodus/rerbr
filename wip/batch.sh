#!/bin/bash
# usage: batch.sh KIND(pad|stage) PAR LISTFILE  — one process per car, inside one heavy run
kind=$1; par=$2; list=$3
export RBR_CAR_PACKS=/tmp/phys-car-sweep-packs
source /home/thomas/worktrees/rerbr/phys-car-sweep/scripts/dev-env.sh >/dev/null 2>&1
cd /home/thomas/worktrees/rerbr/phys-car-sweep
export KIND=$kind
one() {
  car=$1; out=/tmp/phys-car-sweep-$KIND/$car; mkdir -p "$out"
  if [ "$KIND" = pad ]; then tests=rest,accel,brake,circle; else tests=stage; fi
  s=$(date +%s)
  timeout 1500 target/release/rbr-standalone --car-tests --boot --stage pad-tarmac --ngp-physics "$RBR_NGP_PHYSICS" \
    --out "$out" --ct-cars "${car}" --ct-tests $tests --ct-pairing plain --ct-tyre catalogue --ct-engine realistic --ct-noise 1 \
    > "$out/stdout.log" 2> "$out/stderr.log"
  echo "exit $? wall $(( $(date +%s) - s ))" > "$out/done"
}
export -f one
xargs -a "$list" -P "$par" -I{} bash -c 'one {}'
