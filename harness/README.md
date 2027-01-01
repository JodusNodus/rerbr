# Harness

Driving manoeuvres, telemetry, wheel traces and recording packaging. Each script's docstring says what it measures, on
what data and how to run it.

| Path | What |
| --- | --- |
| `brake_test.py` | stopping on the pad: full pedal against threshold braking at slip targets |
| `coast_test.py` | declutched coast-down: the car's rolling coefficient |
| `pad_start.py` | flat-out standing starts per car, surface and physics |
| `pad_drive.py` | a flat pad driven by hand with the launcher's saved car and settings |
| `handling.py` | handling manoeuvres on a pad: ramp and step steer, sine dwell, lift, brake and power in a turn, and the slide caught by a driver with a reaction time |
| `brake_turn.py` | braking in a turn on a pad |
| `limit_recovery.py` | past the limit on a circle, then a lift or full throttle: the g kept, the way back |
| `limit_pace.py` | the autopilot at each car's limits on a stage: the fastest clean run |
| `corner_limit.py` | lateral g and speed in each corner of a stage against real drives of the same road |
| `rally_gg.py` | whole-car g on a stage against WRC telemetry, filtered alike |
| `rally_wot.py` | full-throttle acceleration, launches, lift-off, sideslip and pedal of the WRC telemetry against ours |
| `replay_gg.py` | a player's saved drive in the real telemetry's terms |
| `car_grip.py` | the g of a steady circle in the real telemetry's terms, per car and surface |
| `implied_grip.py` | the grip real cars use per surface, from official stage times and routes |
| `tyre_bank.py`, `tyre_wet.py`, `tyre_conditions.py` | the WRC corners behind the wet and gravel rows: the road's bank, a wet year against a dry one, their demand against our tyres |
| `car_pace.py` | flat-out traces into a table of launch and pace |
| `part_load.py`, `cable_throttle.py`, `runner_check.py` | part throttle: the bench's tables, linkage shapes, two race cars with a throttle per cylinder |
| `steer_fit.py` | the steering response against speed, fitted to the lock drivers use |
| `gt86_replay.py` | a real GT86's track logs on the physical car: yaw error and the axles' side force; `./dev gt86` is its check |
| `gt86_calibration.py`, `gt86_trials.py` | what that car's numbers rest on, and trials of one change at a time |
| `gt86_heat.py`, `gt86_pressure.py` | the same logs' tyre temperatures; the intake's pressure against the pedal and the plate |
| `revs_replay.py` | two historic race cars' logs the same way: which axle gives, `classic-tarmac`'s level |
| `rally_replay.py` | real rally drives on the physical car, along the same path at the same speed: the nose's angle into the turn by the pedals, and the wheels' slip |
| `session.py` | RSS1 session files: read, summarise, strip for published bundles ([verification.md](../notes/verification.md#rsf-sessions)) |
| `telemetry_udp.py` | NGP's UDP telemetry off the wire: capture, compare with ours, field by field ([ngp.md](../notes/ngp.md#udp-telemetry)) |
| `ffb_trace.sh`, `.c`, `.py` | the wheel's force feedback at its evdev device: NGP's calls beside ours |
| `probes/` | DirectInput test programs (`ffb_trace.sh probe`) |

The recorder of the original game and the wider comparison matrix are on `ngp-frozen`; the last comparison with it is in the
[archived checkout](../notes/verification.md#original-recorded-drive). `./dev gate` and `./dev ngp-gate` are today's driving
regression on Playground.

## Trail braking

`rbr-standalone --car-tests --ct-tests trail` writes `trail.csv` on a pad. The controller applies normalised readings of
Fig. 3 in Velenis, Tsiotras & Lu (MED 2007), with brake and steering scaled apart by 0.5, 0.75 and 1.0. NGP and Physical get
the same inputs from 77 km/h. The paper's car, steering ratio, pressure scale and gravel differ or are unknown, so this is a
sensitivity test and no locked outcome.

Positive steering is right, positive rear slip is outward in a left bend. Each sample carries every wheel's load, slips,
forces, aligning moment and steer angle and the yaw moment about the CG by part (`yawmom_*`). Variants: `trail-hb` (a pull of
the handbrake at the apex), `trail-cl` (clutch down), `trail-ds` (one downshift), `trail-st` (brake closed loop on the paper's
speed), `trail-bt` (steering closed loop on its rear slip), `trail-btst` (both), `trail-x` (brake and steering scales 1.25-2
and 1-1.5) and `pedal-sweep` (the pedal held at 0-1 in tenths for two seconds from 90 km/h at 22 % left steer).
