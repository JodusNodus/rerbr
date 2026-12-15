# Physical car in live play: plan for a first drive

Read-only mapping (branch `research/live-physical-plan`, from `main`): the live loop today, every
per-step/per-frame read of the car, what `rerbr_car_contract` + `rerbr-car-physics` supply, and the
smallest change set for a hidden dev profile (`--physics physical`) that lets the user drive our car
on a tarmac stage: wheel/pad in, car on screen (chase + cockpit), and force feedback **only from
our tyre-force model** (`--ffb-tyres`, see "FFB" below) — NGP's FFB path is not carried over.
Engine sound, HUD and timing only where they come cheap (§3). No collisions (contract item 5),
no damage/particles/replays/saves in the first drive. Tarmac only.

Assumed precondition (another worker, not on this branch): `--physics physical` headless for
autopilot stage runs — our car stepped against `rbr_physics::step::read::StageWorld`
(`crates/rbr-physics/src/step/read/world.rs:20`), NGP's car idle in the booted world. This plan
reuses that adapter/build if it lands; nothing below depends on its exact shape (risk R11).

**State (`physics/car-live`): M0-M7 done**; the facts are in `notes/physical-car.md` "Live drive".
M0 came with slice 4 (the pinned-drive test leaves `physical` out: it writes no records). M1/M2 reuse
slice 4's build in `physics/physical.rs` (`Physical`, `PhysicalStep`). M4's sound is E1 (engine words
over the parked car's record), not silence. M5's formula sign is `moment_up - trail·left` (the brush's
`moment_up` is already `-pneumatic trail·left`), not `+`. M6 needed no fallback (1/720 s). M7 allows
`--frames` (the viewer's lockstep captures need it; the digest compare reads our synthesised frame).

## 1. Live loop today

```
viewer input thread (1 kHz poll, rbr-render/src/bin/viewer/window/feed.rs:110 run())
  rbr_input::devices::Input::controls -> Controls (rbr-input/src/controls.rs:45)
  -> Sender::input (rbr-render/src/live/mod.rs Sender) 32-byte Input payload
rbr-standalone realtime clock (live/realtime.rs:120 serve_realtime)
  one frame per image step (NGP 1/720 s), newest input; Step record per stepped frame
  (realtime.rs:264 step_record: wheel force + control); answer every 7 ms (Answering::after)
  -> Live::run/frame (live/mod.rs:510)
     poll() (live/mod.rs:699) uses read::poll_state (VCU word, gear in use) -> Raw
     Game::frame_with (rbr-gameplay/src/game.rs:352): filter tic per substep
       (drive_substeps game.rs:500), ngp() gear translation with PhysicsStep::drive_gear
     PhysicsStep::step (rbr-standalone/src/physics.rs:81 Runner)
       -> Playback::step(payload,1) StepForward on the image (NGP car + world)
       -> inside_step(StepSample) after the step (physics.rs:94 layout::car_state)
     Game::record_step (game.rs:683): timekeeper/markers/race clock/flow from the sample;
       picture (live/mod.rs:630) once per 7 ms answer -> Picture::of (live/picture.rs:105)
  FRM1 frame + HUD2 + DMG1 + tagged records -> viewer
viewer: Live::keep (rbr-render/src/live/mod.rs:367) decodes records;
  Drive::parse_with (playback/drive.rs:69) FRM1 bytes -> Samples;
  Playback::apply/lens, HUD, dials, sound, FFB thread, H-shifter, ghost draw from Samples+records.
```

Key facts:

- `Game::frame_with` is generic over `PhysicsStep` (game.rs:104 trait). The seam for "which car"
  needs no gameplay change: a second `PhysicsStep` impl selected in `Live::frame`.
- The game's step is the image's `MaxTimeStep` (NGP 1/720 s; `Live::boot` takes it from
  `read::max_time_step`, live/start.rs:117, and builds `StepClock{step:dt}` from it;
  `serve_realtime` ticks at `live.clock.step`). The physical car is developed/tested at
  `rerbr_car_physics::support::STEP = 0.007` (support.rs:50). See M6/R1.
- The viewer never reads physics state directly: everything arrives as the FRM1 frame bytes
  (car block `0x1700` + 4 wheel blocks `0xa00`, `rbr_physics::step::runner::frame_bytes`,
  runner/compare.rs:111) plus tagged records. `Drive::parse_with` also reads four extra words
  out of the car block (drive.rs:41-48,85-93): track `0x17c`, seat shake ×5, hold `0x1670`,
  brake-lamp `0x4b0+0x3c`; pose offsets are recording/pose.rs:26-50.
- Contract today (`crates/rerbr-car-contract/src/traits.rs:111`): `step, place, pose, wheels,
  drive, steering, body` — **no `apply_impulse`, no collision shape** (the trait doc says both
  arrive with item 5). `WheelRead/DriveRead/SteerRead/BodyRead` are traits.rs:17-95.
  The physical car fills all of them (rerbr-car-physics/src/car.rs `impl CarPhysics`, pose at
  car.rs `fn pose`, wheels/drive/steering/body likewise); `NgpCar` fills them with noted zeros
  (standalone/src/physics/ngp_car.rs:80-145: slips, clutch, throttle, inertia, cg).

## 2. Readers of the car, per step/frame

44 reader sites in the live path. "Contract?" = whether `CarPose/WheelPose/WheelRead/DriveRead/
SteerRead/BodyRead` (or the world types `GroundHit/SurfaceRead` + typed `DriveLine`) already
carry it. Supply: **H**ave today, **S**mall addition, **N**GP-only (stub/off for first drive).

| # | Reader (file:function) | Reads | Via | Contract? / supply |
|---|---|---|---|---|
| 1 | standalone live/mod.rs:699 `poll()` | VCU-enabled word, gear in use, car present | `read::poll_state` (read/car.rs:101) | gear_in_use: `DriveRead.gear+1` **H**; vcu word: **S** (tie to auto-gears aid, M7) |
| 2 | standalone physics.rs:81 `Runner::step` → gameplay game.rs:683 `record_step` | driveline param +0x17c, position, velocity, notify-A speed+vector (timekeeper, markers, filter speed fade, finish zone, moving start) | `read::car_state` (read/car.rs:19) + `Playback::notify_a_vector` (runner/playback.rs:111) | pose **H**; param: world `DriveLine::progress` (stage/typed.rs:35) **S** (new read fn); notify-A vector **N** → `None` fallback (game.rs:688) |
| 3 | physics.rs:81 (wall/outside/retire takes) | brake-wall emits, outside-assistance code, retire code | runner Watch queues | **N** → `None` (school checkpoints, call-for-help penalty dormant) |
| 4 | gameplay game.rs:523 via `PhysicsStep::drive_gear` | gear for select dedup in `ngp()` (control.rs:141) | `read::drive_gear` | `DriveRead.gear+1` **H** |
| 5 | gameplay game.rs `rescue_fall`/`physics_substep` via `drive_line_point` | road point at distance (fall check, school) | `read::drive_line_point` | typed `DriveLine::point` **H** (via `Runner::with_held`) |
| 6 | gameplay `PhysicsStep::assist` | call-for-help placement on the car | `Playback::assist` (image) | `place()` exists **S** (wire later; first drive no-op) |
| 7 | physics.rs:94 `accumulate_tyre_terms` | per-wheel tyre-noise term (SND1 word 1) | `read::tyre_terms` | **N** → 0 |
| 8 | live/picture.rs:117-119 HUD2 | HUD gear, engine speed, car speed | `read::hud_gear/hud_engine_speed/car_speed` | `DriveRead` + `pose.speed()` **H** |
| 9 | picture.rs:121 DMG1 | damage zones | `read::damage_zones` | **N** → zeros |
| 10 | picture.rs:123 FRM1 body | car+wheel blocks (pose, track, shake, hold, brake-lamp, assist words) | `read::frame_bytes` (image) | pose/wheels **H** (synthesise bytes, M4); track/brake-lamp **S** (write progress/control brake); shake/hold/assist **N** → 0 |
| 11 | picture.rs:128-129 DET1/DOR1 | detached parts, door hinges | `read::detached_poses/door_angles` | **N** → empty |
| 12 | picture.rs:132-133 FFB1 | steering force, surface index | `read::picture_steering_force/surface_index`; with `--ffb-tyres`: `Live::picture` replaces force with `wheel_force()` (live/mod.rs:661) | tyre-model force (FFB § below) **S**; surface: boot stage surface const **S** |
| 13 | picture.rs:136 SCN1 | interactive scenery poses | `read::interactive_poses` (idle image); under `physical` `Picture::with_physical` replaces it with `Physical::prop_poses` (our props moved since the boot, `rerbr_contacts::Props`) | world, not contract; ours under `physical` (no image write) |
| 14 | picture.rs:138 SND1 | engine/drivetrain/tyre/damper sound words, speed, battery/brakes/water | `read::sound_record` (+damper payloads #22) | partial **S** (E4); first drive valid zeros |
| 15 | picture.rs:147 NSD1 | NGP gear/diff caps, min/idle rpm | `read::ngp_sound_record` (init words) | **H** read once from idle boot (static) |
| 16 | picture.rs:187 GBX1/SHF1 | gear ratios+drive speed; shift points, rev limit | `read::gearbox/shift_points` | gear/limit **H** (`DriveRead`); ratios/shift points **S** (car driveline data, §3) |
| 17 | picture.rs:171 HUB1 | per-wheel HubOffset | `read::hub_offsets` | `WheelPose.hub_offset` (physical: 0) **H** |
| 18 | picture.rs:177 TYR1 | tyre surface/tread temps, grip, optimum, wear | `read::tyre_temperatures` | **N** → zeros (HUD tyres part only) |
| 19 | picture.rs:151 FMB1 | gear, brake, transmission speed, wheel speeds | `read::fmod_block` | `DriveRead`+`WheelRead.rim_speed` **H** (approx) |
| 20 | picture.rs:161 CDM1 | carried damage words (HUD car status) | `read::carried_damage` | **N** → default (healthy) |
| 21 | picture.rs:242 `dash()` DSH1 | driveline param/distance, motion (wrong-way), water/brakes/engine/battery/boost/engine-runs, still/problem signals, splits/stack keys | `read::dash_state` (read/picture.rs:327) + HUD signals | param/motion **H** (progress+pose); sensors **S** constants (§3); signals **N** |
| 22 | live/mod.rs:641 `damper_payloads` | damper signal words + strut velocities (into SND1) | `read::damper_payloads` | **N** → zeros (`WheelRead` has no strut rate) |
| 23 | live/mod.rs:656 PTC1/PEV1 | tyre-particle payloads; particle events (engine noise, exhaust, lamps, car damage) | runner queues + `read::particle_state` | **N** → empty records (viewer pose fallback #36) |
| 24 | picture.rs `with_emits` + `models.engine_telemetry` | engine-fire count, damage-speech codes, turbo words | runner queues; experimental engine model | **N** → 0 (turbo words zero) |
| 25 | live/telemetry.rs:369 UDP (opt-in `--telemetry-udp`) | full NGP telemetry packet | `read::telemetry_state` | partial; **off** for physical first drive (M7) |
| 26 | live/realtime.rs `logged()` digest | frame digest for frame-log/replay compare | `read::frame_bytes_digest` | **H** over synthesised bytes; replay compare **off** (M7) |
| 27 | live/mod.rs:440 `wheel_force()` per realtime step | force [-1,1] to the wheel each step: NGP's (`read::ngp_wheel_force`), or with `--ffb-tyres` the tyre model's (`rbr_ffb::tyre_ffb`, +levers/surface trials) | `read::...` on the Runner | tyre model over contract reads **S** (FFB §; must-have); NGP path **not used** for physical; levers/surface **N** v1 |
| 28 | live/mod.rs `picture()` splits/pace/flow/school/laps records | race clock, splits, callouts, flow events | `Game` state (not car reads) | **H** unchanged if #2 sample is right |
| 29 | rbr-render live/read.rs:115 `read_frame_records` → live/mod.rs:367 `keep()` | all records above → `Hud`, `HudModel.answer_over`, sound `Inputs`, damage, lamps | protocol | **H** unchanged (standalone keeps protocol) |
| 30 | playback/drive.rs:69 `Drive::parse_with` | FRM1: car/wheels poses, header control, track/shake/hold/brake-lamp/assist words | frame bytes | as #10 |
| 31 | playback/mod.rs:754 `apply()` | body pose; wheel `centre()`+roll per wheel part | `Sample` | **H** (`CarPose`+`WheelPose`; centre uses anchor since hub=0) |
| 32 | playback/mod.rs:635 `lens()`/`mounted()`, head.rs `follow`, game_camera `follow_cameras` | pose history (chase/head), seat shake[2] (cockpit shake) | `Sample` | poses **H**; shake 0 → rigid cockpit (head levelling still works) |
| 33 | characters/incar.rs:475 Crew `step` | control pedals/steer/flags, hold gate, shake lean, hands | `Sample` | control **H** (CTL1, live/mod.rs `keep` overwrites header floats); hold/shake 0 |
| 34 | characters/mod.rs:359 `on_line`, events.rs | track (driveline param), assist, car pose/velocity (countdown, helicopter, flip cam) | `Sample` | track/pose **H** via synth; assist none |
| 35 | particles/mod.rs:361 `frame`/`payloads_from_poses` | PTC1/PEV1 payloads, else poses: car vel, wheel anchor+roll, throttle | `Live::take_tyres` + `Sample` | **H** fallback: empty PTC1 keeps `live_tyres=false` (particles/mod.rs:292,329) → pose payloads + tyre marks from poses |
| 36 | fences/mod.rs:481 `draw` | car body pose (fence cells) | `Sample` | **H** (visual only; no collision, item 5 later) |
| 37 | ghost.rs:152 `record`, :340 `observe` (draw.rs:30) | car pose/step stream; splits+penalties for gap | `Sample` + SPL1 | **H** (best-ghost keeping is per-profile later, L3) |
| 38 | render/sound.rs:124 `context` + rbr-sound Models `step` (window/frame.rs:237 `take_sounds`) | `Inputs` (SND1/NSD1/FMB1/PCN1/PEV1, dash distance) + sample car/control (brake/handbrake), HUD car status | records | partial **S** as #14; codriver callouts come via PCN1 in `Inputs` **H** if SND1 present |
| 39 | bin/viewer/draw.rs:170 `readout`, :223 `dial_values`; needles.rs | HUD gear/rpm/speed, pedals/steer trace, shift/volts/tyres/car-status, dash lamps/water/boost, odometer | `Hud` (records) + `HudModel` view + `Sample.control` | **H** except TYR1 zeros, DSH1 constants (#21) |
| 40 | window.rs:360 `on_step` wheel.set; window/input.rs:306 `ffb_frame` | per-step force+steering; per-answer force/surface/speed/race for sensitivity learning | `Step` record + FFB1/HUD | **H** if #27/#12 supplied (viewer `shape()`/load learning unchanged; steering from `Step.control` word 4) |
| 41 | window/frame.rs:182 H-shifter `update` | engaged gear, engine speed, gearbox ratios (rev matching) | HUD + GBX1 | **S** as #16 (sequential shift works without it) |
| 42 | window.rs:248 rev lights | rpm, gear, shift points | HUD + SHF1 | **S** as #16 (up points) |
| 43 | bin/viewer/scene.rs:943 `take_damage`; playback `set_damage/on_damage/set_door_angles/set_detached` | DMG1 zones, PEV1 car-damage impacts, DET1/DOR1 | records | **N** → nothing dents/detaches (first drive) |
| 44 | playback/mod.rs:318 `inputs()` lamps | brake lamp word, reverse (hud gear==0, draw.rs:32), headlight toggle | `Sample`+`Hud` | **H** via synth brake word + HUD gear; PEV1 lamp switches absent |

### FFB: our tyre-force model is the only one for the physical car

Today `Live::wheel_force` (live/mod.rs:440) returns NGP's filtered torque force
(`read::ngp_wheel_force`), or, with `--ffb-tyres` (launcher Settings > Experimental;
`rbr_input::ffb::Options::tyres`), the tyre model in `crates/rbr-ffb/src/tyre_ffb.rs`:

- **Fixed-trail torque** (`tyre_ffb::torque` → `read::tyre_torque`, read/ffb.rs:34): per front
  wheel on the ground, from the tyre scratch — `pneumatic_trail`, `lateral_force`,
  `contact_velocity[1]`, `contact_frame.normal.z` — and wheel slots `inv_arm`, `inv_rack`, car
  `rack_ratio`: `fade(v_long/1 m/s) · (pneumatic_trail + trail) · lateral_force · normal.z ·
  |inv_arm·inv_rack|`, summed, × `-|rack_ratio|`. Default trail `SUGGESTED_TRAIL` = 25 mm
  (tyre_ffb.rs:19, `--ffb-tyres MM`).
- **Levers trial** (`--ffb-levers`, tyre_ffb.rs `Levers`): per-step `SteerTorque` adds kept by
  the runner (`Runner::keep_steer_torques`: hub force/torque, arm, strut_dir, axle/travel in
  car+world, world normal, gain, on_ground) through `steer_parts::caster` (lateral force at the
  contact one effective radius under the hub about the steering axis, lever clamped ±100 mm),
  plus `read::caster_inputs` (effective radius, contact long. velocity) and rack ratio.
- **Surface trial** (`--ffb-surface W`, surface_ffb.rs `Texture::fold`): the same adds split by
  `steer_parts::parts` (longitudinal+vertical about the steering axis, 5–30 Hz) plus a
  synthetic ISO-8608 grain (5–150 Hz) from `read::synthetic_inputs` (vertical stiffness, normal
  load, two surface classes+blend, soil depth) and `read::ffb_inputs` (rack ratio, sensitivity,
  forward speed); soft limit 0.3·S.
- **Shaping (both paths):** `tyre_ffb::force` → `read::ffb_force` → `ffb_curve::curve`
  (`sign(T)·(1−0.975^(|T|·100/S))`, S = car sensitivity after the `--ffb-sensitivity`
  percentage; 0 while muted/override — read/ffb.rs:88, car_body/ffb_curve.rs:13). Viewer:
  `Wheel::set` (rbr-input/src/ffb.rs `shape()`: at linearity 100 — forced when tyres on — the
  curve is inverted to torque ratio and drawn straight; `was` = the `--ffb-sensitivity` the
  viewer's command carried), then `rbr_gameplay::ffb::magnitude` (strength/inverse; dead zone
  in the wheel thread) and optional smoothing. Per-answer FFB1 force feeds the viewer's
  sensitivity-load learning (`ffb_frame`, window/input.rs:306).

What our car must supply (fixed trail v1; levers/surface later):

- Per front wheel: `on_ground` **H** (`WheelRead`); lateral force and aligning moment **S** —
  the brush already returns both (`rerbr_tyre_model::wheel::Force{left, moment_up}`,
  wheel.rs:66; `moment_up` already includes the pneumatic-trail part, and the physical car
  caches it per wheel for `SteerRead`, car.rs `steering()`) but `WheelRead` exposes neither,
  and the lateral force is not cached at all. Add both + contact forward speed (the step's
  `v_fwd`, computed and discarded in car.rs `step`) to `WheelRead` (cache `left`/`v_fwd` in
  `WheelState`). No separate pneumatic-trail term: ours is
  `fade · (moment_up + trail · left)`, fade from contact forward speed (not car speed).
- Steering gain: ours has no `inv_arm·inv_rack` (no linkage yet; steering is
  rack/`STEERING_ARM`, defaults.rs). Reuse the factor `SteerRead` already uses
  (`rack_per_turn/STEERING_ARM`, from the core's steering) so FFB and the read agree; sign
  convention: `SteerRead.steering_torque` is positive-right = −Σmoment_up·factor (ours:
  `moment_up`/`left` positive leftward) — the FFB torque must use the same sign so the force
  opposes the steering after `magnitude`'s negation. Verify on the r40 circle (R5).
- Normalisation: reuse the pure `ffb_curve::curve(torque, false, S)` with S from the idle
  boot's static setup read (`read::ffb_inputs(runner).max_torque` — an init word scaled by
  `--ffb-sensitivity`, the same flag the viewer parses for `was`; no NGP dynamics, muted/
  override treated as off). This keeps viewer `shape()`/load-learning unchanged. (A purely
  linear own scale would need viewer changes: `shape()` assumes curve output.)
- Compute it in a new plain-values fn (e.g. `rbr_ffb::tyre_ffb::torque_physical(&[WheelRead;4],
  trail, gain)`) called from the adapter's `wheel_force` branch — no Runner reads. Levers
  need per-wheel effective radius + steering-axis geometry from the core (linkage not built);
  surface needs tyre vertical stiffness + surface blend/soil per wheel + SteerTorque-shaped
  adds — both later, guarded off in M7.

### What the physical car supplies today (summary of §2)

- **Have:** pose, wheel poses (+spin/rim/load/slips/surface/on-ground), gear, engine speed, clutch,
  rev limit, effective throttle, rack, steering torque, mass/inertia/cg/angular velocity
  (car.rs `wheels/drive/steering/body`); ground/surface queries via `StageWorld`; typed
  driveline point/progress in `rbr-physics` (stage/typed.rs:23).
- **Small additions:** (a) world progress read for the adapter (`DriveLine::progress` over
  `Runner::with_held` → `Typed.stage`, or on `StageWorld`); (b) gear ratios + shift points out
  of the physical car (its `Driveline` has `gear_ratios/reverse_ratio/final_drive/shift_rpms`,
  driveline.rs:144 — `Car` exposes only `shift_rpm(gear)`/`top_gear()` today, car.rs:84);
  (c) FFB: `WheelRead` += lateral force, aligning moment, contact forward speed (FFB §);
  (d) DSH1 sensor constants
  (water 90, brakes 1, engine 1, battery 12, engine_runs = engine_speed>0 — lamp thresholds in
  hud/model.rs:153-179); (e) synthesised FRM1 bytes (offsets in §1); (f) optional later:
  `WheelRead.strut_rate` (damper sound), contact point/velocity (SND1 tyre block, particles).
- **NGP-only, stubbed/off:** damage zones/carried/impacts/detach/doors, tyre temperatures,
  damper payloads, engine fires/speech/turbo words, HUD still/problem signals, wall/retire/
  outside-assistance emits, notify-A vector, seat shake/hold/assist words, scenery animation
  (idle world), UDP telemetry, tyre-FFB variants, brake pressures.

## 3. Smallest change set for a first live drive

One seam: `Profile` gains which car it steps; `Live` branches on it in exactly three places
(frame step, picture, wheel force) plus setup in `main::live`. The viewer is untouched.

### Must have (drive, picture, cameras, tyre FFB)

- **M0 Profile plumbing.** `crates/rbr-standalone/src/profile.rs`: add `car: Ngp|Physical`
  field (per physical-car.md "Selection"), `Profile::PHYSICAL` (`name:"physical"`, engine/tyre
  names inert `"ngp"`), add to `ALL` (7→8). `crates/rbr-recording/src/physics.rs`: `VERSIONS`
  += `("physical","0.1.0")` (+ label arm). `args.rs` `--physics` already resolves via
  `Profile::named`; update USAGE line. `live/tests.rs:1194` pinned-drive test iterates `ALL`
  and unwraps `PINNED` — add the physical row (hash from that test's first run).
- **M1 Spec for the booted car.** New helper in `live/start.rs` or `car_spec.rs`:
  pack car → `rbr_ngp_car::import` spec (pattern in car_spec.rs `from_pack`, but returning the
  `Car`); `--car-spec` → read the file (`car_spec.rs:13 spec()`, currently private);
  retail slot car (no pack/spec) → error for now. Variant from the stage surface
  (`Race.surface`, boot/mod.rs:96), setup = `default-<variant>` (note: player's saved `.lsp`
  setups layer onto the NGP init only — ignored for physical in v1, R4).
- **M2 Physical adapter.** New `crates/rbr-standalone/src/physics/physical.rs` (sibling of
  `ngp_car.rs`): `PhysicalStep<'a> { car: rerbr_car_physics::Car, world: StageWorld<'a>,
  hint: f32, dt: f32 }` implementing `rbr_gameplay::game::PhysicsStep`:
  `step(control,index,inside)` → `car.step(dt, &control.unwrap_or_default(), &mut world)`,
  then `inside_step(StepSample{ driveline_parameter: progress(pose.position,hint),
  position/velocity/speed from pose(), notify_a_speed: pose.speed(), notify_a_vector: None,
  wall/outside/retire: None })`; `drive_gear() = drive().gear+1`;
  `drive_line_point(d) = typed line point`; `assist()` no-op v1. Plus a world-progress
  accessor: small new `read` fn in rbr-physics (`step/read/world.rs`) over
  `runner.with_held(|t| t.stage.line…progress(..))` — new code, no NGP path touched.
  Build tyres/engine: `rerbr_car_physics::build_with` as in car_tests.rs:321
  (`build_physical_car` — move/reuse that fn + `prepare_tyres` rather than duplicating).
- **M3 Live wiring (the one place).** `main.rs:238 live()`: if `profile.car == Physical`,
  `live.set_physical_car(spec, surface)?` instead of `live.set_physics(..)` (line 241);
  `fit_physics` is not called (NGP-side models stay unset on the idle runner).
  `live/mod.rs` `Live` gains `physical: Option<PhysicalStep>` built there: reads boot pose
  (`read::car_pose`), `car.place(..)` + settle-steps against `StageWorld` with neutral control
  until the suspension loads (datum risk R2; car_tests.rs:420 `place_physical` is the pattern,
  but live needs ground height from a StageWorld ray, not a pad constant), stores the settled
  pose as the restart pose. `Live::frame` (mod.rs:510): branch once — PhysicalStep instead of
  `physics::Runner`; `poll()` fed from `DriveRead` (`gear_in_use = gear+1`,
  `vcu_enabled = auto_gears` aid, `car_missing=false`). `Live::restart` (live/start.rs):
  `car.place(restart_pose)` (place() resets tyres/driveline, car.rs `place`); runner snapshot
  restore and Game restore unchanged. `serve_realtime`/`serve_frames` clocks unchanged.
- **M4 Picture branch.** `live/picture.rs`: in `Picture::of` (or a sibling `of_physical`
  called from `Live::picture` when physical) build from contract reads only:
  body = synthesised FRM1 (zeroed `CAR_BYTES+4*WHEEL_BYTES`; write car orientation/position/
  velocity at recording/pose.rs offsets, progress at `0x17c`, control brake at `0x4b0+0x3c`;
  per wheel anchor/orientation/axle/roll/strut at pose.rs wheel offsets); HUD2 from M2 reads;
  damage zeros; steering = M5 tyre-model force + surface const (tarmac=1); gearbox/shift from
  M2(b) (ratios `[reverse,0,gear×final…]`, drive_speed = mean driven rim spin — approximation,
  verify against shifter.rs use); hub zeros; FMB1 from reads; carried default; dash from
  progress+pose+§2 constants; sound = `Sound::default()` bytes (valid SND1, silence) +
  NSD1 via existing `read::ngp_sound_record` on the idle runner; tyres/events/detached/doors
  empty; scenery from idle runner as today. `Live::picture` skips damper/particle/tyre-term
  takes for physical (empty by construction — the runner queues stay empty since Playback
  never steps; just don't call the reads).
- **M5 Tyre-model FFB (must-have).** Contract: `WheelRead` += `lateral_force`,
  `aligning_moment`, `contact_forward_speed` (traits.rs; physical caches them in
  `WheelState` — `moment_up` already cached, `left`/`v_fwd` in car.rs `step`;
  `NgpCar::wheels` fills from `replay_scratches` best-effort or 0, documented). New
  `rbr_ffb` fn over `[WheelRead;4]` implementing the fixed-trail formula above (trail =
  `--ffb-tyres MM` if given, else `SUGGESTED_TRAIL`). `Live::wheel_force` physical branch:
  that torque through `ffb_curve::curve(·, S)` with S from the idle boot's `ffb_inputs`
  read taken once at `set_physical_car`; `step_record`'s racing gate already applies.
  FFB1 (picture) reuses the same value, surface = stage surface const. Sign/scale verified
  by driving (R5); viewer smoothing/strength/dead-zone/linearity all downstream unchanged.
- **M6 Step-rate check (first thing to run).** Keep Game dt = image dt (1/720) and step the
  physical car once per `PhysicsStep::step` at that dt. Verify on a tarmac stage that it is
  stable/drivable; the car was measured at 0.007 s (support.rs:50). Fallback if not: physical
  profile sets Game dt and `StepClock.step` to 0.007 in `Live::boot` (physical-only branch,
  live/start.rs `new_game` dt) — realtime period follows `clock.step` automatically.
- **M7 Guards.** Refuse for physical v1 (args.rs validation or `set_physical_car`): `--replay`,
  `--replay-out`, `--frames/--frames-out` (digest compare), `--telemetry-udp`, `--ffb-levers`,
  `--ffb-surface` (inputs not supplied yet), `--school`, `--championship`, `--laps`, and any
  non-tarmac stage surface. Quick-rally live on tarmac only. (`--ffb-tyres MM` is accepted:
  it sets the trail in M5.)

### Cheap extras (after the first drive moves)

- **E1 Sound synth (SND1/FMB1):** engine[0]=engine_speed, [1]=throttle; drivetrain[0]=
  transmission speed, [6]=load proxy, [8]=gear-change flag edge; tyre blocks from `WheelRead`
  (wheel idx, |slip| word 8, speed word 9, contact pos/vel words 0xc-0x17 approx, surface id,
  contact flag); dampers/strut_velocity 0. Unverified by ear (R10).
- **E2 FFB surface/levers trials for physical:** surface index from the front wheels'
  `WheelRead.surface` class→0/1/2; levers once the core's steering geometry gives per-wheel
  trails (linkage, fidelity round 5); surface texture needs stiffness/blend/soil in
  `WheelRead` + SteerTorque-shaped adds from the physical step. The viewer's per-surface
  sensitivity learning (window/input.rs:306) works from M5's FFB1 unchanged.
- **E3 Aids in gameplay** (physical-car.md decision 6): auto-gears + clutch-help (+gear-guard/
  neutral-lock) as control adjustments in `PhysicalStep::step` from `DriveRead` (test logic
  exists: support.rs `autoshift_control`). Until then: manual sequential shifts, clutch pedal
  or launch bog (R9). `poll()`'s `vcu_enabled` tie-in lands with auto-gears.
  Done in `physics/car-live-engine` (`rerbr_car_physics::aids`; `notes/physical-car.md` "Live engine round"): clutch
  help and auto gears from the race's settings, `vcu_enabled = auto_gears`; gear-guard and neutral-lock are not done.
- **E4 Launcher hidden flag:** `rbr-launcher/src/physics.rs` accept `"physical"` in
  `from_flag/parse` (session-only, not the Settings switch; keep `Choice::ALL`/page unchanged
  unless deliberately surfacing it); args = `--physics physical`, `keeps_championship=false`.
  Done (`physics/car-launcher`): surfaced deliberately as its own Settings switch, "Physical car (dev
  preview)", saved like the others; the command and refusals in `cameras-hud-launcher.md`.

### Later

- **L1 Collisions (contract item 5):** stage 1 done (`physical-car.md` "Body contacts": ground and fixed
  scenery); `BodyRead` shape + `apply_impulse` on the trait
  (traits.rs doc), world step seeing our car as an entity; then fences/walls/objects, wall
  emits, damage.
- **L2 Damage/detach/doors/particles payloads, lamps events, engine fires/speech, HUD signals,
  tyre temps/wear, damper payloads** (needs strut rate in `WheelRead`).
- **L3 Replays/saves/ghosts per line:** `.rrp` re-simulation through the physical adapter
  (`serve_replay` digest compare must be re-derived, realtime.rs `compare`), best-ghost and
  record keeping under `physical@0.1.0` (version plumbing in M0; launcher paths later),
  championship/school/circuit modes.
- **L4 Scenery animation**: props are ours under `physical` (`notes/physical-car.md` "Props"); fence cloth stays
  frozen. UDP telemetry for physical, `--ffb-levers`/`--ffb-surface` over our adds (E2).

### Why NGP stays bit-exact

`gate.sh` (rsf_compare on recorded drives, poison, aids-on, tarmac/gravel) and
`scripts/same-build.sh` (image after every step on 5 drives; picture/telemetry/steer/events
reads on 2) only ever run the default NGP profile. Every physical branch above is reachable
only when `profile.car == Physical`: no change to `rbr-physics` reads used by NGP (the new
progress accessor is additive), no Game dt/filter change on the NGP path (M6 fallback is
physical-only), `Picture::of` NGP branch byte-identical, boot/settle unchanged (the idle NGP
world is the existing boot). `same-build` picture hash (live/picture_hash.rs fields) sees no
diff on NGP drives. The pinned-drive test gains a physical row; `cargo tree` rule unchanged
(`rerbr-car-physics` is already a standalone dependency, Cargo.toml:28).

## 4. Risks / unknowns (not resolved by reading)

- **R1 Step rate.** Physical car at 1/720 s vs tested 0.007 s: stability, feel, and cost
  (4 wheels × up to 3 ground probes/step, car.rs `step` loaded-radius iteration, ×720 Hz
  against a 1.39 ms realtime period). Files: support.rs:50, car.rs `step`, read/world.rs
  (cost notes in physical-car.md item 2 are pad-measured). Decide by driving (M6).
- **R2 Placement datum.** NGP solid origin vs spec origin/cg: `place` at the boot pose may
  sit high/low/off until settled; ground height at the start must come from a StageWorld ray.
  Files: car_tests.rs:420 `place_physical`, rerbr-car-physics build.rs/suspension.rs
  (`at_init` mounts), car.rs `place`/`origin_height_at_init`.
- **R3 Wheel datum.** Renderer uses `centre()`+roll only (playback/mod.rs:793), but whether
  our anchor (mount+travel, hub_offset 0) matches the model's wheel centres (NGP anchor +
  HubOffset) is unverified — wheels could sit inboard/outboard or sunk. `WheelPose.orientation`
  frame is explicitly unproven (contract pose.rs, recording/pose.rs) — unused by the viewer.
  Files: suspension.rs `probe`, playback/mod.rs `apply`.
- **R4 Spec coverage.** Retail slot cars have no pack/spec to import; saved `.lsp` setups and
  non-tarmac variants are not wired for physical v1. Files: boot/mod.rs `Race::car_pack`,
  car_spec.rs, build.rs `variant_for`.
- **R5 FFB sign/scale.** The fixed-trail torque over our reads must match the sign the
  viewer expects (force opposing steering, after `magnitude`'s negation) and a scale where
  `ffb_curve` at the boot sensitivity gives forces in the normal load range — check against
  the r40 circle (the 25 mm suggestion's source, notes/ngp.md "Force feedback") and the
  viewer's load advice. Remaining unknowns: `moment_up`'s pneumatic part vs the explicit
  trail term at large slip, and the `STEERING_ARM` guess inside the gain. Files:
  rbr-ffb/src/tyre_ffb.rs, read/ffb.rs:34, rerbr-car-physics/src/car.rs `steering()`.
- **R6 Progress search.** `DriveLine::progress(position, hint)` needs a sane initial hint at
  the stage start and after restart (hint = last progress kept in the adapter). Files:
  stage/typed.rs:35, engine_driveline/line_search.rs `project`.
- **R7 Sample timing.** NGP's Runner calls `inside_step` after `Playback::step` with post-step
  state (physics.rs:82); Game's timekeeper semantics assume that point (game.rs:683 comment).
  The adapter must match (post-step pose) — verify markers/timekeeper against a driven start.
- **R8 Aids/launch feel.** Without clutch-help/auto-gears the launch bogs and shifts are
  manual (physical-car.md slice-1/2 notes; driveline.rs clutch defaults). First drive may
  feel broken off the line even if everything works. Files: driveline.rs, support.rs aids.
- **R9 Sound synth fidelity.** rbr-sound expects smoothed engine speed etc. (recording/
  sound.rs:113 payload doc, rbr-sound/src/car.rs:145). Zero/raw synth may run stopped or
  rough; needs listening. Cheap-extra E1, not must-have.
- **R10 Other worker's adapter.** The headless `--physics physical` branch is not on this
  branch; its adapter (`PhysicsStep` impl? Sense reads in autopilot/mod.rs?) may already
  solve M2/M3 differently. Reconcile at integration, don't duplicate. Files: autopilot/mod.rs
  `Sense`, car_tests.rs:321 `build_physical_car`.
- **R11 Threading/stack.** `Live` runs on the `serve_realtime` thread; NGP-step big-stack
  handling is in main/physics (`on_big_stack`, physics.rs). Physical step is shallow, but
  `StageWorld` is `RefCell`-based and `Box<dyn Tyre>` has no `Send` bound (rerbr-tyre-model
  wheel.rs:87) — fine single-threaded; compile will catch any move. Files: live/realtime.rs,
  read/world.rs:20.
