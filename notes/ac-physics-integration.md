# AC cars on ReRBR's own physics: the integration plan (design, not built)

The AC car import (`rbr-ac-cars`, `notes/ac-cars.md`) was removed 2026-12-24 (`status.md`); where this note names either,
read them at `bb100ad02`.

The umbrella plan for (1) the experimental profile reading ReRBR's car spec (`crates/rbr-car-spec`) instead of an NGP
pack, subsystem by subsystem, and (2) AC cars reliable enough to ship. The driveline and the suspension are planned in
`notes/ac-physics-driveline.md` and `notes/ac-physics-suspension.md`; this note defines the frame they plug into and
plans the small subsystems. Background: `notes/ac-cars.md` (converter, spec, provenance, dependence test),
`notes/status.md` Decisions (rustyAC reference only; off NGP slowly; the faithful path bit-exact until the user
decides). rustyAC (HEAD `e29dd8a0`) is cited as `file:function` for what AC does with a car's data; nothing of it is
to be copied, translated or paraphrased into code. "Unverified" marks what was not checked in code or by a run.

**Status (2026-12-10): superseded as the route, kept as research.** The plan for our own physics is
[physical-car.md](physical-car.md): a separate car reading the spec's core only, behind a contract, not NGP's car
growing spec-fed subsystems under `experimental`. That profile stays a lab tool and is not grown. Per section:
- 2 (frame), 6 (roadmap), 5b (overlay): replaced. The spec is the stored truth in self-contained `vehicles/<id>/`
  folders ([car-model.md](car-model.md), launcher), NGP cars boot from their spec (step 3), `fill_ngp` fills `ngp.*`
  from the nearest pack. No `rerbr-spec.json` beside a pack, no `CarView` mixing spec and NGP values, no overlay
  packs; a hand-edited spec folder does what 5b's overlay would.
- 5 (NGP reader): done as `rbr-ngp-car`'s import (212 packs round trip).
- Decision questions: 3 chosen as nearest (`fill_ngp`), 4-5 done, 6 replaced (NGP cars run on our car through the
  closeness tests). 2 done (user, 2026-12-10: year and group from `ui_car.json`, the group only when the class or a tag names one outright, else none). 1 (AC cars and records) is open.
- Still current: 1 (where today's NGP path reads what), 3 (an AC car's subsystems: input for the physical car's
  fidelity rounds and the AC importer), 4 (reliability and tiers for shipping AC cars).

## 1. Today: a car from files to the step

| Stage | Where | What |
| --- | --- | --- |
| Pack | `rbr_formats::car_pack::Pack` (`Dir`/`Zip`), `boot::CarPack` (`rbr-standalone/src/boot/mod.rs:141`) | `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp`, `setups/d_<surface>.lsp` of `rsfdata/cars/<pack>/`; the tyre brand folder |
| Files to definitions | `boot::build` (`boot/mod.rs:521`): `lsp_root` (:451) / `pack_file` (:475) -> `load::physics_file`, `setup_file`, `options_file`, `select_tyre_type`, `select_drive_options`, `select_top_mounts`, `set_driver_aids` (:577-610) | the original's parser writes the `CDef` objects into the image; NGP's load edits (`notes/ngp.md` "Load path" 1) |
| Setups into the car | `boot::adopt_setups`, `hold_for_mrr`, `update_mrr` (the held state, no lift) | `CCar::UpdateA720`: setups into definitions, first frames |
| NGP car init | `boot::ngp_init` (:819) -> `rbr_physics::ngp::layout::car_init::init` (`car_init.rs:166`) | NGP's per-car `.data` words (`MaxTorque_NGP` x 1/3/1.3/13, axle split, `HubOffset_NGP`..., `notes/ngp.md`) |
| Typed state | `store::typed::Typed` (`notes/physics.md` "Typed storage") | lifted on the first step; `defs` (`WheelDef`, `TyreDef`, `CarDef`, VCU `Def`, `DriveDefinition`, `EngineDefinition`) read only, watched |
| Ports | `rbr-physics` pure functions over typed values; `rbr-step` calls them | every subsystem reads its definition and NGP's `.data` |

The experimental profile (`rbr-standalone/src/profile.rs:8`, `Profile::EXPERIMENTAL` :34) is fitted once per start
and restart by `physics::fit_physics` (`rbr-standalone/src/physics.rs:122`) onto `Runner::models`
(`rbr-step/src/models.rs:14`). Each of its models reads **what NGP's init left**, not the files:

| System | Seam | Parameters from |
| --- | --- | --- |
| Engine (`rbr_engine`, `realistic`) | `Models::set_engine`; NGP's engine wrapper asks `Models::torque` | `rbr_step::read::engine_params` (`read/engine.rs:24`): `engine_figures` = the pack's 16 torque knots x `MaxTorque_NGP`, `RPMLimit` (VCU def), `IdleRPM_NGP`, `BrakeCoefficient_NGP`, `EngineType_NGP` bit 0, `CylinderVolume_NGP`, `InletPipeArea_NGP`, `TorqueCut_NGP`, `EngineInertia + GearBoxInertiaIn`; `rbr_engine::Car` (folder, group, year) from `race::engine_car` (`race.rs:158`): `--car-group/--car-year` from the launcher's catalog (the `cars.ini` section), else the RSF listing |
| Tyre (`rbr_tyre`, brush; not released) | `Models::set_tyre`; `tyre::model::apply` after NGP's solve | `read::tyre_wheels` (`read/tyre.rs:24`): each wheel's NGP `TyreDef` and setup tables; grip stays NGP's (user 2026-12-09) |
| Aero (`wings+downforce`) | `Models::set_aero`; factors in NGP's downforce update (`rbr-step/src/car_body/aero.rs`, port `rbr_physics::car_body::downforce::downforce`) | the pack's `FrontDownforce_NGP`/`RearDownforce_NGP` (N at 150 km/h, applied at the axles through the wheel arms) and `Cd x A`; factors fitted on the 2017-21 WRC files (`DOWNFORCE` 0.5, `WING_DRAG` 0.074) |
| Drivetrain loss | `Models::loss` (`models.rs:111`) | `max(DriveTrainLoss_NGP, 17)` for drive types 6 and 7 |

An AC car reaches this only as an NGP pack: AC files -> `rbr_ac_cars::spec::to_spec` -> `CarSpec` ->
`ngp_adapter::adapt` (reference = nearest installed pack) or, for the launcher's Import, `convert::convert_synth`
(`add.rs:197`, the median path through `to_spec`). The spec itself is not kept beside the pack and never reaches the
step.

## 2. Target architecture

**Principle**: the spec is the car's source of truth; the NGP pack is the adapter's derived cache, which the step
still loads (the image-based load path has no other door until the store seam builds the car without an image,
`notes/status.md` 2026-12-08). Under the experimental profile a replaced subsystem's model is fitted **from the
spec**; a subsystem not yet replaced runs NGP's code on the pack, which the adapter wrote from the same spec. Under
`Profile::NGP` nothing reads the spec.

1. **Spec beside the pack.** `add` writes `rsfdata/cars/<pack>/rerbr-spec.json` (the spec) and `rerbr-pack.json`
   (`spec_sha256`, `adapter_version`, `reference: {folder, sha256}`, `converter_version`). `boot::CarPack` gains
   `spec: Option<CarSpec>`, read through `Pack::read` (works for folders and zips); `--car-spec FILE` overrides it for
   tools. A pack whose `spec_sha256` does not match its spec, or whose `adapter_version` is older than the build's, is
   **stale**: the launcher re-runs the adapter (physics only, seconds; the model stays) before driving.
2. **Spec v2** (`rbr-car-spec`, `VERSION` 2, reads 1 with the new fields absent; all new fields optional):
   `source: {kind: ac|ngp|hand, folder, data_sha256, converter_version}`; `meta: {display_name, year, group}`;
   `engine.turbo: {max_boost, reference_rpm, gamma, lag_up, lag_down, wastegate}` and `engine.coast: {rpm, torque,
   non_linearity}`; `aero.wings[]` (below); `steering.rack_per_deg`; `setup[]` (below); `electronics` (recorded only).
   The driveline and suspension plans add theirs under `driveline` and `front/rear`.
3. **Each model fits from a `CarView`, and says where every parameter came from.** In each model crate:
   `fn fit(view: &CarView) -> Fit<Params>`, `Fit { params, sources: Vec<(&'static str, Source)> }`,
   `Source::{Spec(path), Ngp(key), Default(reason)}` (the provenance vocabulary of `rbr-ac-cars/src/provenance.rs`,
   carried to run time). `CarView { spec: Option<&CarSpec>, ngp: NgpCar }`, `NgpCar` = what `rbr_step::read` gives
   today (`engine_params`, `tyre_wheels`, the downforce keys): the adapter's run-time half. A model takes a spec value
   where the spec has it and its own `Params` field is physical, else NGP's with `Source::Ngp`. A test per model:
   `fit` on a spec with every optional field set records no `Ngp` source for a field the spec defines.
4. **Profile names the car source.** `Profile` gains `cars: CarSource::{Pack, Spec}`; `EXPERIMENTAL` and
   `EXPERIMENTAL_BRUSH` take `Spec` once phase 2 lands (a car with no spec falls back to `Pack`, so NGP cars are
   unchanged); `NGP` and `NGP_BRUSH` stay `Pack`. `fit_physics(playback, profile, car, spec: Option<&CarSpec>)`;
   `rbr-standalone --physics-report` prints each model's `sources` (the run-time provenance table).
5. **Consistency check at fit.** Values both NGP's running code and one of our models read (mass, inertia, wheelbase,
   engine inertia, gear ratios, tyre radius, track) are compared between the spec and NGP's lifted state (f32
   rounding apart); a mismatch is a stale or hand-edited pack: the run refuses the spec with the list, rather than
   drive two cars at once.
6. **Mixed cars and the shrinking adapter.** "Ours" for a subsystem means NGP's code for it does not run (the engine
   and tyre pattern: an `Option` hook in `rbr-step`, `None` = NGP's path). The adapter keeps writing every key while
   any profile might run NGP's code on them (the NGP profile runs AC packs too). Progress is measured, not declared:
   the **influence test** perturbs each `ngp-constant` key family of `provenance::ngp_constant_families` (about 15
   families: x1.1 or the second-nearest reference's values) and runs the acceptance drives (section 4a) under the
   experimental profile; a family whose perturbation changes no trace is dead for that profile. The count of live
   `ngp-constant` keys per car is the adapter's remaining role (R2 today: 2048 of 2534 `ngp-constant`, all live).
7. **The faithful path stays bit-exact.** (a) Spec-reading code lives in the model crates and `rbr-standalone`, never
   in `rbr-physics` ports; new seams in `rbr-step` are `Option` hooks whose `None` is today's code. (b)
   `fit_physics` returns before touching the spec for `Profile::NGP` (a unit test with a spec whose values are NaN).
   (c) NGP packs carry no `rerbr-spec.json`, so even the experimental profile drives them as today until phase 8
   opts them in. (d) Every batch: `scripts/gate.sh` PASS and `scripts/same-build.sh` (five drives, presentation
   reads) equal to main; for a batch that touches only experimental code, `scripts/same-image.py --physics
   experimental` on an NGP pack too.
8. **End state (phase 10)**: the spec builds the typed car (`CarTyped`, `defs`) directly, the pack and the image
   load gone for spec cars; depends on the store seam's "car built from the game's files without an image".

New code: `rbr-car-spec` (v2 types, `derive`, the 1-D reference of section 4a), one `fit` per model crate, a new
crate `rbr-ngp-car` (the pack <-> spec adapter moved out of `rbr-ac-cars`: `ngp_adapter.rs`, `geometry.rs`,
`gears.rs`, `corpus.rs`, `provenance.rs`, plus the reader of section 5), so `rbr-ac-cars` is AC -> spec only.

## 3. Subsystems of an AC car

Owner: **D** driveline plan, **S** suspension plan, **I** this note. "Adapter" = spec -> pack keys (affects both
profiles); "seam" = a model hook in `rbr-step` (experimental only).

| Subsystem | Today | Target | Owner | Depends on | Order |
| --- | --- | --- | --- | --- | --- |
| Frame (spec beside pack, `fit`/`Source`, consistency, report) | spec not kept | section 2 | I | - | 0 |
| Engine | AC curve -> 16 NGP knots -> NGP init -> `rbr_engine` | `rbr_engine::Params` from the spec | I | 0 | 2 |
| Aero | wings summed to two NGP axle forces at 150 km/h, then x0.5 under experimental | per wing, ground height, at its position | I | 0 | 3 |
| Brakes | pressures solved from AC torque, NGP disc/pad/thermal | unchanged physics; adapter exact; spec bias range | I | 0 | 4 |
| Steering | rack ratio from geometric gain | rack travel from AC's rod ratio | I (geometry S) | S's geometry | 4 |
| Setup ranges | reference's option ranges, widened to hold the value | from `setup.ini` | I (items' mapping D, S) | 0 | 4 |
| Collision hulls | the model template's `c_*` bodies (another car) | `collider.kn5` mesh as `c_e_body` | I | model writer | 5 |
| Driveline (gears, diffs, AWD split, clutch, shift, coast, loss) | adapter onto NGP's drive | D's note | D | 0 | 6 |
| Suspension, springs, dampers, ARB, bump stops, geometry | adapter, DWB fitted as strut | S's note | S | 0 | 7 |
| Tyre | NGP's (reference brand) | stays NGP's grip, spec dimensions (user decision) | - | - | - |
| Electronics (ABS, TC, EDL) | not read | recorded in spec; not run (rally classes run none; the engine's start mode covers launch) | I | - | later |
| Damage | NGP's model on the template's parts | NGP's; AC damage keys not mapped | - | - | later |

### Engine calibration from the spec (phase 2)

- AC: `power.lut` torque by rpm, x `(1 + boost)`, boost `MAX_BOOST x clamp01(gas x rpm / REFERENCE_RPM)^GAMMA` with
  first-order lag `LAG_UP/LAG_DN` and a `WASTEGATE` cap; coast torque from `[COAST_REF]` (two coefficients from `RPM`,
  `TORQUE`, `NON_LINEARITY`, linear minus quadratic in `rpm - MINIMUM`); limiter cuts for `1000/LIMITER_HZ/3` steps
  (rustyAC `car/engine.rs:VanillaEngine::load_ini`, `load_coast_settings`, `Turbo::step`, `step`).
- Ours (`rbr_engine::Params`, fields physical already): `torque_knots` and `max_torque` from `engine.torque_curve`
  (the boosted WOT curve; rpm to rad/s, N m over the peak; every knot, not NGP's 16 at 500 rpm), `rev_limit`,
  `idle_speed`, `inertia` from the spec (`GearBoxInertiaIn` stays NGP's until D defines it), `cylinder_volume` =
  displacement / 4 (`notes/ac-cars.md`: NGP's quarter rule), `turbo` = `engine.turbo.is_some()`,
  `brake_coefficient` = AC's coast torque at the limit over the peak torque where `coast` is set (NGP's meaning:
  closed-throttle braking at the limit as a fraction of `MaxTorque`, `read/engine.rs`), `inlet_area` and
  `torque_cut` NGP's (`Source::Ngp`), `car.group/year` from `spec.meta`.
- The realistic engine's class (`rbr_engine::class`) keys on group and year: for AC cars it gets today the
  **template's** (the `cars.ini` section is copied from the template, `add.rs` `section`; inferred through the
  catalog, not traced). Fixed by `meta` (decision Q2).
- Turbo lag: the spec's `lag_up/lag_down` are recorded; `rbr_engine`'s turbo model has its own spool physics
  (`notes/engine-model.md` "Turbo"); whether to calibrate its time constant to AC's lag is an open item (unverified
  that the two quantities are comparable).
- Done: the engine dyno sweep (WOT, steady, each 250 rpm) gives the spec's curve +-1 % at the crank; R2 and Yaris
  0-100 within the knife-edge noise of today's; NGP cars unchanged (no spec).

### Aero per wing with ride height (phase 3)

- AC: `aero.ini` `[WING_n]`/`[FIN_n]`: `CHORD x SPAN` area, `POSITION`, `ANGLE`, `LUT_AOA_CL/CD` with `CL_GAIN/CD_GAIN`,
  optional `LUT_GH_CL/CD` on the wing point's height above the plane of the tyres' contact points (the mean of two
  planes, LF-RF-LR and LF-RF-RR; not the axle ride heights), `YAW_CL_GAIN` (v3), damage `ZONE_*` (v2); lift `0.5 rho A
  cl (vz^2 + vy^2)` normal to the local air speed at the wing point, drag along it; the angle of attack is the local
  flow's; old `[DATA]` one-body format when there are no wings; density from ambient temperature (rustyAC
  `car/aero.rs:VanillaAero::new`, `load_wing`, `Wing::step`, `add_lift`, `add_drag`, `get_point_ground_height`,
  `AeroBase::add_lift`; `car/engine.rs:get_air_density`).
- Spec: `aero.wings[] {name, position, chord, span, angle_deg, cl: [[aoa, cl]], cd: [[aoa, cd]], cl_gain, cd_gain,
  ground_cl?, ground_cd?: [[height, factor]], yaw_cl_gain, vertical}`, `aero.body? {area, cd, cl, front_share}`.
  `downforce` (the two-number summary) stays, derived, for the adapter.
- Seam: `rbr-step` `car_body::aero_model` gains a `Wings` model beside the factor models: per step, for each wing,
  the air velocity at its point from the car solid's velocity and spin, the angle of attack, the height of the point
  above the contact plane (the four wheels' contact points from the typed wheel state; three points as AC, or a
  least-squares plane: decide on the R2 against rustyAC's numbers), then lift and drag. It returns the same
  accumulator terms NGP's update fills (`DownforceOut`: `force_sum`, `moment_sum`; the drag factor) with the moment
  about the CG from the wing's real position (NGP's uses the axles: a rear wing behind the axle gives more pitch
  moment than NGP's split). Density: NGP's atmosphere (`car_body::atmosphere`), not AC's. Damage: NGP's front/rear
  aero part states scale the wings by their side of the CG (AC's zones not mapped). Yaw: AC's `YAW_CL_GAIN` where
  given; the profile's `yaw` prototype not applied on spec wings.
- The experimental profile's x0.5 downforce and the wing drag rule were fitted on NGP's WRC files; they are **not**
  applied to spec wings (AC's tables carry their own drag). The adapter's two-number summary keeps feeding NGP's path
  (NGP profile).
- Wing angle setup (`setup.ini` `WING_n`) enters through `setup[]` as an angle offset.
- Done: wing forces at 100/150/200 km/h at static height and +-20 mm pitch against a table computed from the spec by
  hand-written reference (and rustyAC's dumps where available, 4e); Yaris Rally1 top speed and 504 pace; cars with no
  wings unchanged.

### Brakes (phase 4)

- AC: torque `MAX_TORQUE x BRAKE_POWER_MULT x pedal`, front wheels `x bias` each, rears `x (1 - bias)`, handbrake rears
  `x HANDBRAKE_TORQUE`; bias from setup (`[FRONT_BIAS] MIN/MAX`), optional `[TEMPS_*]` (a performance curve on disc
  temperature), EBB, ABS as an on/off per wheel acting on the tyre's brake torque (rustyAC `car/brakes.rs:load_ini`,
  `step`, `step_temps`; `car/aids.rs:Abs::step`).
- NGP's brake (`rbr_physics::engine_driveline::brake::brake_step`) is a physical disc: `mu(T) x pressure x piston area
  x effective radius`, with fade and a two-layer thermal model. The adapter already solves the pressures so the
  torque at mid-temperature `mu` equals AC's (`notes/ac-cars.md` "Brakes"); discs come from `derive`.
- Target: **no seam** (the change is not needed): keep NGP's brake; add `brakes.front_share_range` and
  `brake_power_range` to the spec from `setup.ini` for the setup page (the bias spinner maps to the front/rear pressure
  ratio). AC's `TEMPS_*` curves are not mapped (NGP's pad table holds the fade). Open check: the R2's brake-from-100
  0.63 g with AC's torque against NGP's own 0.99 g (`notes/ac-cars.md`): the acceptance braking test (4a) decides
  whether the mod's torque is low or the mapping wrong.

### Steering (phase 4)

- AC: steer signal `STEER_LOCK x steer / STEER_RATIO`; each front rod's length offset `-signal x
  LINEAR_STEER_ROD_RATIO` (default 0.003), the wheel angle from the linkage (Ackermann geometric) (rustyAC
  `car/chassis.rs` around `finalSteerAngleSignal`, `set_steer_length_offset`; `[CONTROLS]` read near L1068). FFB
  `FFMULT`, `STEER_ASSIST` not mapped (force feedback is the user's).
- Spec: `steering.rack_per_deg` = `LINEAR_STEER_ROD_RATIO / STEER_RATIO` (m of rod per degree of steering wheel;
  unverified that AC's signal unit is degrees of road wheel, so the division needs a check on the R2's lock angle).
- Adapter: `SteeringRackRatio` = `rack_per_deg x 360` with the sign rule of `notes/ac-cars.md` (opposite to the
  geometry's gain), instead of the lock-angle-over-gain derivation; `MaxSteeringLock` from `lock_deg`. Where the
  geometry is the reference's (kept axle), the old derivation stays.
- Done: full-lock road-wheel angle within 0.5 deg of AC's linkage (`linkage::solve`) on the R2, Celica, E30;
  the acceptance circle's low-speed check (4a) passes for all 24 rally cars.

### Setup ranges (phase 4)

- AC: `setup.ini` per item `MIN`, `MAX`, `STEP`, display mode (value = position, `STEP x position`, or `MIN + STEP x
  position`), gears through `.rto` files of `label|ratio`; the default is the car's loaded value rounded onto the grid
  (rustyAC `car/setup.rs:SetupManager::init`, `Spinner::of`, `apply_setup_screen_defaults`, `load_gear_ratios`).
- Spec: `setup[] {item, min, max, step, default}` in SI (the item names ours: `spring_rate.front`, `bump.front`,
  `rebound.front`, `fast_bump.front`, `arb.front`, `camber.front`, `toe.front`, `ride_height.front` (AC `ROD_LENGTH`),
  `bump_stop.front`, `packer.front`, `brake_bias`, `brake_power`, `diff.power`, `diff.coast`, `diff.preload`,
  `awd_split`, `final_drive` (a list), `gear_set` (lists), `wing.<n>`), the units converted at the AC reader (AC's
  multipliers x1000, x0.01, x1e-4...). Tyre pressure is skipped (NGP's tyre).
- Adapter: each item to NGP's option range (`r_*.lsp` `*Options*` min/max/step and slots) instead of the reference's
  ranges widened (today's `ngp-constant` family "option ranges", 288 + 276 + 273 keys on the R2). Items with no NGP
  counterpart are dropped with a report line. D and S own which NGP option each of their items lands in.
- Done: the launcher's setup page shows AC's ranges for the R2 and Yaris; option-range keys move from
  `ngp-constant` to `spec` in `--provenance`.

### Collision hulls (phase 5)

- AC: `collider.kn5` (429 of 434 installed cars; 5 lack it) holds one mesh (the first child's first child of the
  root), placed by `car.ini [BASIC] GRAPHICS_OFFSET` and `GRAPHICS_PITCH_ROTATION`; it collides with walls, cars and
  objects, and with the ground only when the car is on its side or roof; `colliders.ini` boxes are the floor against
  the track (rustyAC `car/colliders.rs:load_collider_kn5`, `make_body_matrix`, `load_boxes`).
- Ours: the hulls are `.sgc` collision records `c_e_body`, `c_e_door_l`... (`rbr_formats::sgc`, kind 16/0), built
  into grids 1-8 by `rbr_physics::load::car_grids` (`PARTS`). Today the AC car takes its **template's** hulls (another
  car's shape, `rbr-car-model/src/lib.rs`). Target: `rbr-car-model` writes the collider mesh as `c_e_body` in the
  model frame the KN5 fit already uses (`model.rs`: wheels on the physics' rest hubs), doors and hood hulls dropped
  (no hinged parts) or kept from the template (decide on a crash test). Physics code unchanged; affects both profiles.
- Unverified: the grid builder's limits (face count, convexity) on a 1-5k triangle collider; RBR's floor contact
  against the stage (whether a body hull below the wheels touches the ground as AC's boxes do).
- Done: a wall hit and a roll on the R2 and Yaris against the template's hulls (a scripted drive: `--manoeuvre` has
  only handling kinds, `ramp-steer`, `step-steer`, `sine-dwell`, `lift-in-turn`...); no ground contact at rest; hull
  bounds within 2 cm of the KN5 outline.

## 4. Reliability for shipping

### 4a. Acceptance drive at import

Headless `rbr-standalone --autopilot --boot` runs on the generated flat pad (`--stage pad-tarmac`: no stage of the
install, so the same for every user), release build, the car's default setup, under the profile the user drives
(both profiles when the experimental one is offered). The reference numbers come from the spec by a 1-D longitudinal
model (`rbr_car_spec::reference`: point mass, the spec's torque curve through the gears and final drive, drag area,
rolling resistance 0.015, a traction cap `mu_ref x g x` the driven axle's static share, `mu_ref` the NGP tarmac tyre's
level measured once on the circle below). Every bound's band is **calibrated on the 42 NGP packs**: each NGP car must
pass `ok`; the band is the NGP cars' range of measured over reference, widened 10 %.

| Test | Run | Measured | Hard (refuse) | Soft (flag) |
| --- | --- | --- | --- | --- |
| Settle | 3 s at rest | wheel loads, travels, body speed | NaN/panic; a wheel on its bump or droop stop; body moving > 0.01 m/s after 2 s | load sum off m g by > 2 %; front share off `cg_x / wheelbase` by > 3 % |
| Launch, gears | `--flat-out` straight | 0-100, every gear engaged, engine speed | peak < 15 m/s; an engaged gear the run never reaches; engine under 0.8 x idle in gear after the start (the `ks_abarth_595ss` collapse) | 0-100 / reference outside the band; peak / reference speed at the same distance outside the band |
| Circle | `--circle` r 40 (fits the pad: unverified) then r 100 (run before, `notes/tyre-evidence.md`), `--circle-ramp` | steer at 5 m/s, peak lateral g, spin | road-wheel steer at 5 m/s of the wrong sign (the R2 and 180SX wrong-way rack); spun before 0.5 g | steer at 5 m/s off `wheelbase / r` by > 20 %; peak g / (`mu_ref` with the spec's downforce at that speed) outside the band |
| Braking | `--flat-out --brake-from 27.8` | mean decel 25-5 m/s, heading, offset | spin or > 3 m off line | decel / (`mu_ref g`) outside the band; heading change > 5 deg; brake capacity `max_torque / (m g r_tyre)` under 1 (cannot lock) |
| Repeat | launch and circle with the start yaw +-0.5 deg | the two runs | - | > 10 % apart (a knife edge, `ysg_golf_r`, `hsrc_subaru_gc8`) |

- Verdict: **refuse** (any hard check: Import fails with the reason, nothing kept), **flag** (imported as
  experimental with the reasons shown on the car's card), **ok**. Written to `rsfdata/cars/<pack>/rerbr-acceptance.json`
  (build, profile, spec hash, each measure and bound).
- Cost: about 6 runs of 10-30 s simulated; at the measured 3000+ steps/s (tyre-model "no measurable step cost":
  100000 steps 31-33 s) about 30-60 s wall, on the Import's thread with Cancel (`add_stoppable`), after the model.
- Re-run on a stale pack (2.1) and on a build whose `converter_version` or `adapter_version` changed.

### 4b. Determinism across users

Spec-defined values come only from the AC files and `derive` (the dependence test: every `spec`/`derived` key equal
across three corpora). Still per user today:

| Input | Effect | Fix |
| --- | --- | --- |
| The reference pack (nearest installed NGP car) | ~2000 `ngp-constant` keys; pace up to 6 % (R2) and 11 % (Yaris) between corpora | pin: `rerbr-pack.json` records the reference and its hash; decision Q3; shrinks with each phase |
| The Import's median path (`convert_synth`, peers = RSF and added packs) | the launcher's packs differ from `convert --spec`'s | phase 0 moves `add` to the spec path |
| The model template's hulls | collision shape is another car's, chosen from the user's added cars | phase 5 |
| The template's `cars.ini` group and year | the realistic engine's class | Q2 (`meta`) |
| The tyre brand of the reference | grip tables | stays NGP's by decision; pinned with the reference |
| NGP 7.4.778's `physics.rbz` and DLL tables | everything NGP | the same for every user of that version (`notes/ngp.md`) |

### 4c. Tiers in the launcher

- Key: AC folder name + `data_sha256` (SHA-256 over the decrypted `data.acd` entries, or the `data/` files, by sorted
  name) + `converter_version`.
- **Verified**: listed in a committed `data/ac-cars-verified.csv` (folder, data hash, converter version, reference
  folder and hash, verdict, the evidence: pair or hand drive, date): acceptance `ok` and a regression pair (4d) within
  bounds, or a hand drive the user signs off. Hashes and names only, no content.
- **Experimental**: acceptance `ok` or `flag`, not listed. **Refused**: not added.
- The card shows the tier ("Verified · Assetto Corsa import", "Experimental · Assetto Corsa import · flagged: ...").
  Records, ghosts and championship results only for verified cars (decision Q1), as the experimental profile already
  saves none.

### 4d. Regression pairs (AC mod against an NGP car of the same real car)

Found in the user's installs (AC `content/cars`, 434 cars; NGP `$RBR_RSF/rsfdata/cars` 42 packs; added
`~/.local/share/rerbr/cars/rsfdata/cars`), by `ui_car.json` name and year:

| AC folder (ui name, year) | NGP pack | Match |
| --- | --- | --- |
| `R2_ford_fiesta_2020` (R2 Fiesta '20) | added `Ford Fiesta Mk VIII R2`; RSF `Ford_Fiesta_R2_ngp6` | same car (Mk VIII: likely closer; the RSF R2 is today's pair) |
| `Ford_Fiesta_Rally2` (2022) | `Ford_Fiesta_Rally2_ngp7` | same |
| `r2_ford_fiesta_rally3` (2020) | `Ford_Fiesta_Rally3_ngp6` (and `_Evo_ngp7`) | same |
| `rfc_renault_clio_rally3` (2023) | `Renault_Clio_Rally3_ngp7` | same (AC model protected: physics only) |
| `rfc_alpine_a110_rally_rgt` (2020) | `Alpine_A110_Rally_RGT_ngp6` | same (model protected) |
| `soll_bmw_m3_e30_gra_rally` (1987) | `BMW_M3_E30_GrpA_ngp6` | same |
| `ks_toyota_celica_st185_gravel` (1989) | `Toyota_Celica_..._ST185_GrpA_ngp6` | same |
| `ford_escort_mk2_rally_spec` (1975) | `Ford_Escort_Mk_II_RS_Grp4_ngp6` | same |
| `citroen_xsara_rally` (VTS Kit Car 1999) | `Citroen_Xsara_Kit_Car_ngp6` | same |
| `ks_audi_sport_quattro_rally` (S1 E2) | added `Audi Sport quattro GrpB` | likely (version unverified) |
| `rl_ford_fiesta_wrc` (2015) | `Ford_Fiesta_RS_WRC_2014_ngp6` | one season apart |
| `rl_volkswagen_polo_wrc_2015` | added `VW Polo R WRC 2016` | one season apart |
| `rl_ds3_wrc_2015` | added `Citroen DS3 WRC` | year unverified |
| `asg_skoda_fabia_wrc_2005` | added `Skoda Fabia WRC 2006` | one season apart |

No pair: Delta S4 (`rl_lancia_delta_s4*`; no S4 pack installed), Sierra RS500, 206 WRC, Puma Rally1, Yaris Rally1
(NGP has the Yaris WRC 2018), Focus WRC 2001 (NGP's is the 2006); weak: `hsrc_subaru_gc8` (a road STi against the
555 Group A), `dj_peugeot_106_rallye_s2` (road car against the S20 Group A).

- Use: (1) **data diff**: the NGP pack read into a spec (section 5) against the AC car's spec, field by field (mass,
  CG, inertia, torque curve, ratios, springs, geometry): two authors' data of one car, so differences point at a
  source, not at our code. (2) **drive diff**: the acceptance suite on both cars under the same profile: bands
  0-100 +-10 %, peak +-5 %, circle g +-10 %, braking +-10 % (the pairs are different authors: wider than a
  regression bound). (3) a **regression set**: the measures of the first nine pairs pinned per build in
  `data/ac-pairs.csv`; a batch that moves any by more than 3 % says why. Run by a script beside `scripts/stage-sweep.sh`.

### 4e. Against rustyAC for the same AC car

- Tools: `tools/car_oracle` drives the real `acs.exe` 1.16.4 mapped into its process (Windows only, scenarios
  `launch_autoclutch_*`, `brake` 250 km/h to rest, `steady_corner_60/120/180` on r 100, `slalom`, `settle`; a fake flat
  plane with grip 1.0 and AC's own tyre); `tools/chassis_compare` checks rustyAC's chassis bit for bit against those
  recordings; `rustyac-game --headless --replay FILE --dump-states F` runs a car on an endless flat road from scripted
  controls (Linux, Rust). Not built or run here (no build present; car_oracle needs Windows): unverified that they run
  on this PC.
- Comparable (no tyre or surface in them): WOT and coast torque by rpm, boost over time on a throttle step;
  wing lift and drag at a speed, pitch and height; brake torque per wheel at a pedal and bias; static wheel loads and
  ride height; gear speeds at the limiter; suspension kinematics (S's note).
- Not comparable: launch, braking, cornering and top-speed times (AC's tyre on a grip-1.0 plane against NGP's tyre on
  RBR surfaces), damage, collisions.
- How: a harness script reads rustyAC's state dumps and our `--trace-*` outputs into one CSV per measure; tool to
  tool, nothing of rustyAC's code in ReRBR.

## 5. NGP's own cars in the same system

A reader `rbr_ngp_car::read(pack) -> (CarSpec, Report)` (the adapter's inverse), with the same provenance per field.

| Spec field | NGP keys (physical) |
| --- | --- |
| body mass, inertia, CG | `InverseMass`, `vecLocalInverseInertiaDiagonal` (inverted), CG position |
| wheelbase, track | the wheels' axle points (`_VF`) |
| drag area, frontal area | `DragCoefficient x FrontArea`, `FrontArea` |
| engine curve, idle, limit, inertia | `Tq00..Tq95` x `MaxTorque_NGP`, `IdleRPM_NGP`, `RPMLimit`, `EngineInertia` |
| displacement, turbo | `CylinderVolume_NGP` x 4, `EngineType_NGP` bit 0 |
| gears, final drive | `GearList` slots by `GearId`/`FinalDriveId`/`DropGearId`, `Gear/Pinion` |
| springs, dampers, bump stops, ARB | `SpringStiffness`, `DampingBump/Rebound`, `DampingBumpHighSpeed`, `BumpHighSpeedBreak`, `BumpRubberStiffness`, `Front/RearRollBarStiffness` |
| geometry (strut hardpoints) | `vecJointMount_VF`, `vecJointAxis`, `WishboneLength`, `vecTopMount`, `StrutDim*`, `WheelAxisInclination` at rest (`geometry::pose` inverted; S) |
| tyres | `EffWheelRadius`, `TreadWidth_NGP`, `SideWallHeight_NGP`, hub masses |
| brakes | max torque from pressures x `BrakePistonArea` x `BrakeRadiusEff` x mid-temperature `mu`; `BrakeMass` |
| downforce | `FrontDownforce_NGP`, `RearDownforce_NGP` at 150 km/h |
| steering | `MaxSteeringLock`, `SteeringRackRatio` |
| driveline loss | `DriveTrainLoss_NGP` (D) |

NGP-internal (no physical counterpart, stay with the pack): `Features_NGP` and the type bitfields, option slots and
ranges' encodings, VCU maps and thresholds, the 11-knot diff maps (D maps their meaning), `TorqueCut_NGP`,
`BrakeCoefficient_NGP` (physical-ish: coast), `ShiftLatency_NGP` (unread by the port), the thermal model's
coefficients, the tyre's tables (`RubMyFct`, performance tables), damage and body parts' hinges, `CarId`,
`LightSystem`.

- Round trip: pack -> spec -> pack (adapter onto the same pack as reference) leaves every spec-mapped key equal (f32);
  a strong test of both directions on 42 packs.
- **Recommendation: yes, NGP cars on our models are a goal**, under the experimental profile only, opted in per car
  (the reader's spec kept in ReRBR's own cache, keyed by the pack's hash: RSF's packs are never written to). It is the
  only like-for-like check of our subsystems against NGP's on cars with known pace, and the way off NGP the user
  asked for. The NGP profile keeps reading the pack: bit-exact.

## 5b. Experiment: NGP cars on better data (user request, opt-in)

Separate from section 5's "NGP cars unchanged on the new system": the user drives an NGP car with better data for a
few systems, to feel the difference. Never default, never committed, never on the NGP profile's records.

- **Cars** (installed pairs, 4d; the AC mod is read from the user's own AC install at run time):

  | NGP car | Better data | What it brings |
  | --- | --- | --- |
  | `Ford_Escort_Mk_II_RS_Grp4_ngp6` | `ford_escort_mk2_rally_spec` | live rear axle (`AXLE`), torque curve, ratios, diff |
  | `BMW_M3_E30_GrpA_ngp6` | `soll_bmw_m3_e30_gra_rally` | DWB hardpoints, curve, diff locks, brakes |
  | `Toyota_Celica_..._ST185_GrpA_ngp6` | `ks_toyota_celica_st185_gravel` (Kunos) | AWD split and centre diff, turbo, strut hardpoints |
  | `Ford_Fiesta_Rally2_ngp7` | `Ford_Fiesta_Rally2` | strut hardpoints, wings, turbo, diffs |
  | `Ford_Fiesta_R2_ngp6` | `R2_ford_fiesta_2020` | the converter's best-checked pair; same car per `notes/ac-cars.md` (generation unverified) |

  Delta S4: no NGP S4 pack is installed, so not possible here. Where no AC mod exists, published specs (FIA
  homologation forms: mass, dimensions, ratios) fill an overlay by hand; no sources gathered yet.
- **Attachment: a spec overlay per car**, a partial `CarSpec` JSON (any subset of fields: hardpoints, axle kind, AWD
  split, clutch, shift times, curve, wings...) in ReRBR's user folder (`<player folder>/overlays/<pack folder>.json`;
  never committed, never written into RSF). It is merged field by field over the car's base spec: before phase 8 the
  base is the AC spec mapped onto the NGP pack as its own donor (`ngp_adapter::from_donor` with the NGP car as donor:
  everything not overlaid stays the NGP car's); after phase 8 the base is the NGP pack read into a spec. `rbr-ac-cars
  overlay AC_CAR --fields engine,driveline,front.hardpoints... --out FILE` writes one from the AC car.
- **Switch**: per car, in the launcher's car card ("Data: NGP / with overlay", shown only when an overlay exists).
  The overlay builds a variant pack in ReRBR's cache (`<pack> (overlay)`, keyed by overlay and pack hashes) that the
  drive loads in place of the pack; the profile is the user's choice as before, so the four combinations NGP or
  experimental x pack or overlay stay separate. Drives with the overlay save no records or championship results
  (as the experimental profile); replays carry the overlay hash and refuse to play without it.
- **Compare**: the same car, stage, setup name and profile, only the toggle changes; the launcher's restart keeps the
  stage. The variant uses the base car's setup files where the keys exist (an overlay that changes springs or ratios
  moves the defaults: the card says which setup values changed). Times and ghosts of the two variants are kept apart
  (a ghost of A is drivable against B). The acceptance suite (4a) on both gives numbers beside the feel.
- **What it can show when**: with the donor path, from phase 0 on, the adapter-level systems (curve, ratios, diffs,
  springs, dampers, strut geometry, brakes, wings as two axle forces); the realistic engine on an overlaid curve
  after phase 2; per-wing aero after 3; a live axle, DWB without the strut fit, clutch and shift times only after D and
  S land their models (until then the overlay's fields with no consumer are listed as "not used yet").

## 6. Roadmap (all three plans)

Sizes: S < 300 lines, M 300-1000, L > 1000. Every phase: `scripts/rust-check.sh` PASS; phases touching
`rbr-step`/`rbr-standalone`: `scripts/gate.sh` PASS and `scripts/same-build.sh` equal; acceptance suite on the 24
rally cars and the pairs; note updated.

| Phase | Plan | Done when | Size | Depends |
| --- | --- | --- | --- | --- |
| 0 Frame | I | spec v2 + `source`/`meta`; `rerbr-spec.json`/`rerbr-pack.json` beside the pack; `add` on the spec path (`adapt`, pinned reference); `CarPack.spec`, `--car-spec`; `fit`/`Source`/`CarView`; consistency check; `--physics-report`; `rbr-ngp-car` split; experimental drives of NGP packs same-image | M | - |
| 1 Acceptance and tiers | I | `rbr_car_spec::reference`; the suite and verdict; bands calibrated: all 42 NGP packs `ok`; Import runs it; tiers on the card; `data/ac-cars-verified.csv` started with the pairs that pass | M | 0 |
| 1b Overlay experiment (5b) | I | overlay merge, the variant pack by donor, the card's toggle, no records; drivable on the Escort, E30, Celica, Fiesta Rally2, R2 with the adapter-level fields | S-M | 0 |
| 2 Engine from spec | I | dyno sweep +-1 %; `meta` group/year; NGP cars unchanged | S | 0 |
| 3 Aero per wing | I | wing seam; table check; Yaris Rally1 pace; no x0.5 on spec wings | M | 0 |
| 4 Brakes, steering, setup ranges | I (D, S items) | spec ranges on the setup page; rack from rod ratio; braking test explained | M | 0, S geometry for steering |
| 5 Hulls | I | collider as `c_e_body`; crash and roll check | S-M | model writer |
| 6 Driveline | D | D's note | D's | 0 |
| 7 Suspension | S | S's note | S's | 0 |
| 8 NGP reader | I | round trip on 42 packs; NGP cars opt in under experimental; pair data diffs | M | 0, 6-7 for their fields |
| 9 Determinism | I | reference constants replaced per family by authored defaults (Q3); influence test shows the live `ngp-constant` count falling | M | 2-8 |
| 10 Pack-free | I + store seam | spec builds the typed car; no pack for spec cars | L | store seam |

Order: 0 -> 1 first (measures today's packs before anything changes: the baseline every later phase is judged by),
1b right after (the user's early, visible milestone; it grows as 2, 3, D and S land), then 2, 3, 4, 5 in any order beside D and S; 8 after 6-7.

Risks:

- Launches are knife edges (+-1 s single runs; `ysg_golf_r`, `hsrc_subaru_gc8`): acceptance repeats and bands from
  NGP's own spread, not a single number.
- NGP's tyre tables were tuned with NGP's suspension and aero; our suspension or wings on NGP's tyre can move
  handling in ways no AC or NGP data predicts (S and this plan's phase 3: check on the pairs first).
- A shared-code change slips into the faithful path: hooks are `Option`, gate and same-build per batch.
- AC data quality varies by author (box inertia roll 34 % under on the R2; `power.lut` at the crank or the wheels by
  author: unverified which, D decides the loss); acceptance flags, pairs calibrate.
- Stale packs after a converter change: versions in `rerbr-pack.json`, re-adapt on start.
- Licence: rustyAC GPL parts are read for behaviour only; formulas in our notes are described in words.

## Decision questions (recommendations first)

1. **AC cars and records.** Recommend: AC cars drive under either profile; records, ghosts and championship results
   only for verified cars. (Alternative: AC cars experimental-only.)
2. **`cars.ini` group, year, class.** Recommend: year from `ui_car.json` `year`; group by a rule on layout, year,
   power-to-weight and tags (`rally`, `wrc`, `group b`...) onto RSF's group names, "unknown" when none fits; never
   the template's. `ui_car.json` `class` is unusable ("race", "street", "" on the rally cars above).
3. **NGP-only constants: source.** (a) nearest installed pack (today, per user), (b) one named reference pack per
   drive layout, pinned by hash, (c) authored defaults with sources, committed, (d) corpus median. Recommend (b) now,
   then (c) family by family as phases land (the families from `provenance::ngp_constant_families`).
4. **Spec or pack as the stored truth.** Recommend: the spec, with the pack a cache regenerated when stale;
   later (phase 10) no pack.
5. **Adapter's home.** Recommend the `rbr-ngp-car` split (section 2).
6. **NGP cars on our models.** Recommend yes, experimental only, opt-in per car (section 5).
7. **The overlay experiment's switch.** Recommend per car on the car card (only where an overlay exists), not a
   global profile, so the A/B is one toggle on one car; no records with it.
