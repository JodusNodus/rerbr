# Harness

Driving manoeuvres, telemetry, wheel traces and recording packaging.
Each script's docstring gives its usage.

The original-game recorder and wider comparison matrix live on `ngp-frozen`. The last original-game
comparison, its tests, performance wrapper and per-step FFB comparison are available in the
[archived checkout](../notes/verification.md#original-recorded-drive). Use `./dev gate` and
`./dev ngp-gate` for driving regression on Playground.

| Path | What |
| --- | --- |
| `brake_test.py` | the autopilot's brake test, full pedal against threshold braking at slip targets: stopping distance, time, g |
| `coast_test.py` | the autopilot's declutched coast-down: the car's rolling coefficient with the car file's drag held, and a free a + b v² fit |
| `pad_start.py` | the autopilot's flat-out standing starts on the flat pad per car × surface × physics: 0-60, 0-100, 0-140 km/h of the clutch dump and of the best clutch launch over slip targets |
| `pad_drive.py` | a flat pad driven by hand: the launcher's Start command (`rerbr --command`: the saved car, controls and settings) with the pad of one material as its stage, the replay saved beside the launcher's |
| `rally_gg.py` | whole-car g on a stage: `run` drives cars × physics over an RSF stage with the autopilot (`--trace-speed`'s `glong glat`), `stats` gives braking events, lateral 1 s percentiles and the g-g envelope per speed bin from traces and WRC+ merged telemetry CSVs, filtered alike ([tyre-model.md](../notes/tyre-evidence.md#real-stage-telemetry-wrc-gravel)) |
| `rally_wot.py` | full-throttle acceleration on straights, real against game: `fetch` downloads an event's merged telemetry from the WRC's archive, `table` gives the median level acceleration per gear and 10 km/h bin for the real cars and for `--trace-speed` traces of flat-out pad runs, `fit` separates wheel power against rpm from the drag area, `launch` times the standing starts to 10-100 m, `lift` gives the deceleration with the throttle lifted in gear, `sideslip` the car's sideslip in corners (the accelerometer's vector against the path's), `pedal` the real cars' steady pedal map (the share of the range from the shut to the open throttle per throttle band), `slip` the wheels' slip against their force ([tyre-model.md](../notes/tyre-evidence.md#real-stage-telemetry-wrc-gravel)) |
| `limit_pace.py` | the autopilot at each car's limits: `limits` measures the RSF 345 r40 circle's lateral g and the best threshold braking g from 80 km/h per car × physics, `search` drives a stage with `--plan` at factors of them and picks the fastest clean run (finished, no recovery, within 3 m of the driveline) for `rally_gg.py stats` ([tyre-model.md](../notes/tyre-evidence.md#real-stage-telemetry-wrc-gravel)) |
| `handling.py` | handling manoeuvres on a flat pad of one material per car × physics (`--manoeuvre`): ramp steer, step steer, sine dwell, lift, brake and power in a turn, and `--only catch`, the sine dwell's slide taken by a driver with a reaction time (see `notes/physical-realism.md`) |
| `corner_limit.py` | a car's lateral g and speed in each corner of a stage against real drives of the same road: `run` holds each corner at one speed per level (`--speed-zone`), on the driveline or on the race autopilot's line (`--race`); `read` gives per corner the body's and the path's lateral g and the speed of the fastest pass that held, and of WRC+ merged telemetry laid on the game's path; `demand` the g a line asks at the real drives' speeds over what they pulled; `circle` the same reading of a pad circle's ramp (see `notes/physical-realism.md`) |
| `brake_turn.py` | braking in a turn on a flat pad under the pursuit's steering (`--circle` with `--brake-from`): `run` sweeps circle × lateral g × pedal per physics, `read` gives each run's deceleration, lateral g, sideslip and width, `real` the lateral g and sideslip of real cars braking in a turn from WRC+ merged telemetry |
| `gt86_replay.py` | a real GT86's track logs (reference library) on the physical car: yaw error against the gyro by kind of turn, `--check` against the kept scores with the axles' side force on the car held to the real motion beside it (`./dev gt86`, which also makes the Python environment of `requirements.txt`), `--set` and `--sweep` for the guessed values (`notes/gt86-replay.md`) |
| `gt86_heat.py` | the same drives' tyre temperatures: skin, tread and carcass against the logged tread surface and gas, warm-up, cornering by temperature |
| `revs_replay.py` | two Revs database race cars (reference library) the same way: front less rear axle slip at steady g, `--set` and `--sweep` (needs numpy, scipy) |
| `limit_recovery.py` | past the limit on a circle: the autopilot's ramp to the limit, then a lift or full throttle, the g kept, the widest path, the time back and the peak sideslip per car × physics |
| `session.py` | Read, summarize and strip RSS1 session files for published recording bundles; the format is its docstring ([verification.md](../notes/verification.md#rsf-sessions)) |
| `telemetry_udp.py` | NGP's UDP telemetry packets off the wire: `capture` records a drive's (the RSF game's with `[NGP] udpTelemetry=1`, ours with `--telemetry-udp`), `stats` gives the cadence and each field's range, `compare` sets the original's beside ours and marks fields whose sign, scale or constancy differ, `exact` compares a session's packets with `rbr-standalone --telemetry-out`'s of the same drive field by field ([ngp.md](../notes/ngp.md#udp-telemetry)) |
| `ffb_trace.sh`, `.c`, `.py` | the wheel's force feedback at its evdev device locally (LD_PRELOAD, no root): Proton's dinput replaying NGP's calls (`probes/ffb_replay.c`) and ours (`rbr-input` example `ffb_play`); summary, level comparison, per-step pairing and timing |
| `probes/` | DirectInput test programs (`ffb_trace.sh probe`) |

## Trail braking

The car-test runner writes `trail.csv` for `--ct-tests trail` on a pad. The controller applies approximate
normalized readings of Fig. 3 in Velenis, Tsiotras & Lu (MED 2007) with independent brake and steering
scales of 0.5, 0.75 and 1.0. Positive steering in the CSV is right. Positive rear slip is outward in
a left bend. NGP and Physical see the same inputs after reaching 77 km/h. The paper's car, steering
ratio, pressure scale and gravel differ or are unknown. This is a sensitivity test. Keep its results
separate from comparisons against measured tyre curves.

Each trail sample also carries per-wheel load, slips, forces, aligning moments and steer angles and the
yaw-moment split about the CG (`yawmom_*`), so the rotation budget is auditable. Diagnostic variants
ride the same sampler under `--ct-tests trail-hb` (handbrake pulse at the apex), `trail-cl` (clutch
down), `trail-ds` (one downshift), `trail-st` (brake closed loop on the paper's speed), `trail-bt`
(steering closed loop on the paper's rear slip), `trail-btst` (both), `trail-x` (brake/steer scales
1.25-2 / 1-1.5), and `pedal-sweep` (held pedal 0-1 in tenths at a fixed 22% left steer from 90 km/h,
two seconds; the samples' brake/steer scales carry pedal/steer). None of these is a locked outcome.
