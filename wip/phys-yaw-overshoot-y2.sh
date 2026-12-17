#!/bin/bash
cd /home/thomas/worktrees/rerbr/phys-yaw-overshoot
spec=${SPEC:-data/cars/vw-golf-ii-gti-16v-gra/car.json}
target/release/examples/yaw_scratch2 $spec 80:0.1702 100:0.1291 120:0.1111 140:0.1003 80:0.0523 100:0.0411 120:0.0349 140:0.0298
