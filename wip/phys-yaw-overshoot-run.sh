#!/bin/bash
# usage: run.sh OUTDIR [extra args]
cd /home/thomas/worktrees/rerbr/phys-yaw-overshoot
source scripts/dev-env.sh >/dev/null 2>&1
export RBR_CAR_PACKS=/tmp/phys-yaw-overshoot-packs/p
out=$1; shift
mkdir -p $out
CT_STEP_SWEEP=$out/tr target/release/rbr-standalone --car-tests --boot --stage pad-tarmac --ngp-physics "$RBR_NGP_PHYSICS" --ct-tests step ${CT_PAIR:---ct-tyre catalogue --ct-pairing plain} --ct-world flat --ct-noise 0 --ct-cars VW_Golf --ct-spec data/cars/vw-golf-ii-gti-16v-gra/car.json --out $out "$@" 2>&1 | tail -8
