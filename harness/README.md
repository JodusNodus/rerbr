# Harness

Records and replays the original 1.02 game for the exactness checks. How it fits together, commands and masks:
[notes/verification.md](../notes/verification.md). Python tools run with `.venv/bin/python -I -B` (unicorn, numpy);
each script's docstring holds its usage. The tests run on the published recordings
(`scripts/fetch-test-data.sh DIR recordings`); the ones that record or play the
original (`play.sh`, `record.sh`, `slots.sh`, `matrix.py`, `apitrace.sh`) need this PC's game installs (`dev.env`:
`RBR_GAME`/`RBR_PREFIX`, `RBR_NGP_GAME`/`RBR_NGP_PREFIX`). Harness Python runs locally with
`.venv/bin/python -I -B harness/...`.

| Path | What |
| --- | --- |
| `plugin/` | `RBRRecompHarness.dll`: recorder, playback, peeks, early stop (`build.sh [--install]`) |
| `play.sh` | one unattended playback run in a free slot locally (`RBR_DRIVE`, `RBR_PEEK`, ...); the transplant, count, shadow, capture and load-time dump modes live in rbr-recomp's plugin |
| `record.sh` | record a live drive by hand |
| `v1-drive.sh` | make a drive from another drive's controls on another stage and car |
| `drive-trial.sh` | find the StartGame numbers of a menu-started drive |
| `slots.sh` | make the parallel game slots locally |
| `matrix.py` | stage × car pairs end to end (Rust autopilot, NGP original, Rust check) |
| `brake_test.py` | the autopilot's brake test, full pedal against threshold braking at slip targets: stopping distance, time, g |
| `coast_test.py` | the autopilot's declutched coast-down: the car's rolling coefficient with the car file's drag held, and a free a + b v² fit |
| `pad_start.py` | the autopilot's flat-out standing starts on the flat pad per car × surface × physics: 0-60, 0-100, 0-140 km/h of the clutch dump and of the best clutch launch over slip targets |
| `pad_drive.py` | a flat pad driven by hand: the launcher's Start command (`rerbr --command`: the saved car, controls and settings) with the pad of one material as its stage, the replay saved beside the launcher's |
| `rally_gg.py` | whole-car g on a stage: `run` drives cars × physics over an RSF stage with the autopilot (`--trace-speed`'s `glong glat`), `stats` gives braking events, lateral 1 s percentiles and the g-g envelope per speed bin from traces and WRC+ merged telemetry CSVs, filtered alike ([tyre-model.md](../notes/tyre-model.md#real-stage-telemetry-wrc-gravel)) |
| `rally_wot.py` | full-throttle acceleration on straights, real against game: `fetch` downloads an event's merged telemetry from the WRC's archive, `table` gives the median level acceleration per gear and 10 km/h bin for the real cars and for `--trace-speed` traces of flat-out pad runs, `fit` separates wheel power against rpm from the drag area, `launch` times the standing starts to 10-100 m, `lift` gives the deceleration with the throttle lifted in gear, `sideslip` the car's sideslip in corners (the accelerometer's vector against the path's), `pedal` the real cars' steady pedal map (the share of the range from the shut to the open throttle per throttle band), `slip` the wheels' slip against their force ([tyre-model.md](../notes/tyre-model.md#real-stage-telemetry-wrc-gravel)) |
| `limit_pace.py` | the autopilot at each car's limits: `limits` measures the RSF 345 r40 circle's lateral g and the best threshold braking g from 80 km/h per car × physics, `search` drives a stage with `--plan` at factors of them and picks the fastest clean run (finished, no recovery, within 3 m of the driveline) for `rally_gg.py stats` ([tyre-model.md](../notes/tyre-model.md#real-stage-telemetry-wrc-gravel)) |
| `handling.py` | handling manoeuvres on a flat pad of one material per car × physics (`--manoeuvre`): ramp steer, step steer, sine dwell, lift, brake and power in a turn, and `--only catch`, the sine dwell's slide taken by a driver with a reaction time ([tyre-model.md](../notes/tyre-model.md#in-game)) |
| `corner_limit.py` | a car's lateral g and speed in each corner of a stage against real drives of the same road: `run` holds each corner at one speed per level (`--speed-zone`), on the driveline or on the race autopilot's line (`--race`); `read` gives per corner the body's and the path's lateral g and the speed of the fastest pass that held, and of WRC+ merged telemetry laid on the game's path; `demand` the g a line asks at the real drives' speeds over what they pulled; `circle` the same reading of a pad circle's ramp ([tyre-model.md](../notes/tyre-model.md#in-game)) |
| `brake_turn.py` | braking in a turn on a flat pad under the pursuit's steering (`--circle` with `--brake-from`): `run` sweeps circle × lateral g × pedal per physics, `read` gives each run's deceleration, lateral g, sideslip and width, `real` the lateral g and sideslip of real cars braking in a turn from WRC+ merged telemetry |
| `limit_recovery.py` | past the limit on a circle: the autopilot's ramp to the limit, then a lift or full throttle, the g kept, the widest path, the time back and the peak sideslip per car × physics |
| `tyre_curves.py` | the force curves of `docs/tyre-model.md` (`docs/images/tyre-model/*.svg`) from the scorecard's probes, NGP's tyre and the brush side by side |
| `realism_scorecard.py` | [Three-model report](#physical-realism-report) over the tyre, engine and vehicle benches with evidence and limitations per row |
| `vehicle_scorecard.py` | Paired pad runs and normalized gravel trail braking against `data/vehicle-targets.csv` |
| `engine_scorecard.py` | Realistic engine targets with the installed Experimental or Physical calibration and shared synthetic checks |
| `tyre_scorecard.py` | the tyre physics against the published targets (`data/tyre-targets.csv`) per physics profile: PASS/MISS table, `--json`, `--compare A B`, `--quick` ([tyre-model.md](../notes/tyre-model.md#scorecard)) |
| `diverge.py` | first differing step between two recordings; `--mask` writes the noise mask |
| `session.py` | RSS1 session files of an RSF session (`scripts/rsf-session.sh`): reader and summary; the format is its docstring ([verification.md](../notes/verification.md#rsf-sessions)) |
| `telemetry_udp.py` | NGP's UDP telemetry packets off the wire: `capture` records a drive's (the RSF game's with `[NGP] udpTelemetry=1`, ours with `--telemetry-udp`), `stats` gives the cadence and each field's range, `compare` sets the original's beside ours and marks fields whose sign, scale or constancy differ, `exact` compares a session's packets with `rbr-standalone --telemetry-out`'s of the same drive field by field ([ngp.md](../notes/ngp.md#udp-telemetry)) |
| `replay-approx.c` | the CPU's rsqrtss/rcpss tables (`crates/rbr-physics/data/rsqrt.bin`, `rcp.bin`) |
| `apitrace.sh` | D3D9 capture of a playback run |
| `ffb_trace.sh`, `.c`, `.py` | the wheel's force feedback at its evdev device locally (LD_PRELOAD, no root): RSF, Proton's dinput replaying NGP's calls (`probes/ffb_replay.c`) and ours (`rbr-input` example `ffb_play`); summary, level comparison, per-step pairing and timing |
| `probes/` | DirectInput test programs and peek configs |

## Physical realism report

Use an RSF install with the five packs in `harness/vehicle_scorecard.py`, the stages for the
[tyre probes](../notes/tyre-model.md#scorecard) and the normal development environment. The full
report runs the tyre, engine and vehicle benches in parallel. From the repository root run

```sh
source scripts/dev-env.sh
scripts/heavy.sh cargo build --release -p rbr-standalone -p rbr-tyre-lab -p rbr-engine \
  --bin rbr-standalone --example physical_scorecard --example scorecard --example ngp_transient --example engine_scorecard
scripts/heavy.sh python3 -IB harness/realism_scorecard.py --work /tmp/realism
```

Open `/tmp/realism/report.md`. The same folder holds `report.json` with the bands, sources and control grid,
the component snapshots, logs and the car-test CSVs. Keep these local. `--read` rebuilds the report from
saved JSON files. `python3 -IB harness/vehicle_scorecard.py --read --work /tmp/realism` rebuilds just the
vehicle snapshot from its CSVs. Use a new folder for each revision. Run
`python3 -IB harness/test_realism_scorecard.py` for the scoring and trace checks.

The car-test runner writes `trail.csv` for `--ct-tests trail` on a pad. The controller applies approximate
normalized readings of Fig. 3 in Velenis, Tsiotras & Lu (MED 2007) with independent brake and steering
scales of 0.5, 0.75 and 1.0. Positive steering in the CSV is right. Positive rear slip is outward in
a left bend. All three profiles see the same inputs after reaching 77 km/h. The paper's car, steering
ratio, pressure scale and gravel differ or are unknown. This is a sensitivity test. Keep its results
separate from comparisons against measured tyre curves. The old stage autopilot protocols remain in
`tyre_scorecard.py`. They cannot drive Physical and the common pad results have their own rows.

Each trail sample also carries per-wheel load, slips, forces, aligning moments and steer angles and the
yaw-moment split about the CG (`yawmom_*`), so the rotation budget is auditable. Diagnostic variants
ride the same sampler under `--ct-tests trail-hb` (handbrake pulse at the apex), `trail-cl` (clutch
down), `trail-ds` (one downshift), `trail-st` (brake closed loop on the paper's speed), `trail-bt`
(steering closed loop on the paper's rear slip), `trail-btst` (both), `trail-x` (brake/steer scales
1.25-2 / 1-1.5), and `pedal-sweep` (held pedal 0-1 in tenths at a fixed 22% left steer from 90 km/h,
two seconds; the samples' brake/steer scales carry pedal/steer). None of these enter the scorecard.
