# Car model (ours, design; step 1 built on `physics/car-model-roundtrip`, step 2 on `physics/car-model-input`, step 3 on `physics/car-model-init`)

One description of a car that every physics model can run from: NGP's (through an adapter that writes its pack), ReRBR's
own experimental models, an AC-style model, and models we have not written yet. It describes the car as built, not any
simulator's parameters. Agreed with the user 2026-12-09 as the direction; steps 1-3 (below) are on `main`.

Starting point: `crates/rbr-car-spec` v1 (branch `tools/ac-car-poc`, the AC car work): a typed `CarSpec` in SI units and
ReRBR's frame, JSON, no NGP names; AC cars convert into it and an adapter writes an NGP pack from it
(`notes/ac-cars.md` "Car spec" at `bb100ad02`; the AC car import was dropped 2026-12-24). The design plans that motivated this note
(`notes/ac-physics-integration.md`, `notes/ac-physics-driveline.md`, `notes/ac-physics-suspension.md`) are research
now; our physics' route is [physical-car.md](physical-car.md).

## Principles

- The car, not a simulator: hardpoints, masses, characteristic curves, real component kinds. No strut fits, gear slots,
  type bitfields or other encodings of one simulator in the core.
- Every value has a source and a confidence: measured, published, derived (by a named rule), from an AC mod, from an NGP
  pack, or a guess. Per-value provenance is what makes a car "verified" and shows what is still borrowed.
- A subsystem can be described at the level its source gives: full hardpoints (AC), a few published figures (roll centre
  height, camber gain), or a fitted strut (NGP). An adapter uses the richest level present and derives the rest by
  documented rules, never silently.
- Every rate is along its element's own line: springs, helper, bump stops in N/m of element length change, dampers
  (fast stages included) in N·s/m of element speed; the element relates to the wheel by `motion_ratio_at_init`. A
  source with only wheel rates (AC) states them as an equivalent element at the wheel with `motion_ratio_at_init = 1.0`
  explicitly (with provenance). No field has a source-dependent meaning. Spec v5: NGP loads its strut travel with the
  tyre force along the knuckle's slide axis, so a pack's strut rates are not element rates; the import multiplies
  spring, helper, damping (fast stages included), bump stop rate and damping, their setup ranges and the anti-roll bar
  by `MR / c` (MR = wheel-centre rise per metre of NGP travel at the rest travel, c = the slide axis' vertical part),
  which gives NGP's wheel force and rate at rest through virtual work; the export divides back on the same geometry,
  lossless (`rbr_ngp_car::strut_rates`). Factors 1.039-1.269 over the 42 RSF packs; left and right equal, so the
  roll bar's mean factor is exact. Lengths and thresholds are unchanged. v3/v4 files whose namespace carries those
  holes are refused by `Car::from_json`; `rbr_ngp_car::upgrade` (`read_car`, which the standalone's `--car-spec`
  and `ngp-car` use; the launcher lists such a file as it is) converts them in place, factors from the car's own
  pack: an AC rate (provenance `ac` on either corner of the axle) times MR², any other times the factor; the
  knuckle points, the ratio at the centre and the hub offset from the pack's import. `fill` gives AC's wheel
  rates as the filled strut's element rates (`k MR²`, provenance derived) and writes `k MR² / factor` to the pack
  (a first fill for the geometry, a second for the rates and the springs' free lengths), so NGP's wheel rate at
  init is AC's: the pack figures of the 5 installed AC conversions rise x1.02-1.22 (before, NGP ran AC's wheel
  rate as its strut figure). The 5 (copies) upgrade and read back as v5 (`filled_specs_before_version_5_upgrade`,
  `RBR_CAR_SPECS`). `fill` also keeps the import's tyre figures the source lacks (carcass, tread): the export
  needed them.
- Curves are values: a scalar, a 1D or 2D table, each with units (torque against rpm and throttle, lift against ride
  height and pitch).
- SI units, ISO 8855 frame (x forward, y left, z up), as v1.
- Simulator namespaces hold what only one simulator needs (`ngp.*`: thermal constants, damage hinges, tyre tables;
  `ac.*`: AC-only extras). The core stays neutral; core plus a namespace round-trips that simulator's car losslessly.
- One car, plus variants and setups: the core fields are the car in its base configuration with its base setup (for NGP,
  the common file's value, else tarmac's). A variant is a hardware kit (NGP's per-surface files: discs, calipers, piston
  areas) and a setup (NGP's `default-<surface>`) patches field paths over car plus variant; `Car::resolve(variant, setup)`
  gives the plain car. Each adjustable value names a field with its range, step and default, so setups are not tied to one
  simulator.
- Overlays (the opt-in experiments on NGP cars with better data) are patches too, kept local, never committed.

## Sections

| Section | Content |
| --- | --- |
| Identity | name, year, class and regulations, sources |
| Mass | sprung body, each unsprung part, fuel and crew: mass, centre of gravity, inertia each |
| Suspension (per axle) | a kind (strut, double wishbone, multilink, semi-trailing arm, live axle, de Dion, leaf spring, ...) with its hardpoints; a generic rod-and-joint list as the fallback for any other linkage; force elements (spring, damper, bump stop, packer, anti-roll bar), each with its line of action and characteristic curve; bush compliance optional; steering rack and column |
| Powertrain (a graph) | engine (torque map, friction, inertia, turbo, limiter) → clutch (capacity curve) → gearbox (ratios, shift kind and times) → centre coupling or diff → axle diffs → shafts (compliance optional) → wheels; a diff is a kind (open, locked, plate with power/coast ramps and preload, viscous, torque-biasing, coupling, active map) plus a split ratio |
| Brakes (per wheel) | disc and caliper geometry, pad friction (optionally against temperature), bias, handbrake |
| Aero | elements (body, wings) at their positions, coefficient tables against ride height, pitch, yaw and angle |
| Tyres | the physical tyre (size, construction, compound, pressure); parameter sets per tyre model (brush, NGP, Pacejka, ...) |
| Controllers | ABS, traction control, launch control, anti-lag, active diff maps: inputs, outputs, tables (AC's `ctrl_*.ini` fit here) |
| Collision, damage | a collision mesh reference; damage optional and simulator-specific |

## End state (user, 2026-12-09)

The physics knows only this car model, not NGP's pack format. NGP packs become one import format among others (NGP pack
→ spec), as AC cars are. The car init builds the typed state from the spec; the faithful profile reads its NGP-only values
from `ngp.*`, and the round trip (test 1, plus bit-identical drives) is what keeps it bit-exact on the way. The writer
spec → NGP pack is temporary: it goes once the car init reads the spec directly.

## Modules (user, 2026-12-10)

The car is made physical piece by piece; what belongs to one simulator moves into that simulator's module.

| Part | Knows | Does |
| --- | --- | --- |
| Core (`rbr-car-spec`) | physics only | the physical car (the sections below) |
| NGP module (`rbr-ngp-car`) | NGP and the core | (1) NGP pack → core plus `ngp.*`, lossless; (2) core → `ngp.*` for a car without one (the fill from the nearest installed pack, `ngp-fill.md`), so any car runs on NGP's faithful physics |
| Our physics | the core only | never reads a namespace |
| NGP's faithful physics | `ngp.*` | bit-exact, as today |

The NGP module is also a physics backend (we run NGP's physics). Per subsystem, in this order: the core gets the physical
description in proper units; the NGP module maps it both ways (NGP keys → core exactly, core → NGP keys when filling a
car); our model for it reads the core. `ngp.*` shrinks to what only NGP's own
models need (their tyre constants, thermal constants, damage hinges, quirks). First piece: move the AC converter's NGP
synthesis (peer selection, key filling, the pack write) into the NGP module, working from any spec.

## Use

- Importers fill it: AC car → spec, NGP pack → spec (core plus `ngp.*`), published data → spec.
- Adapters read it: spec → NGP pack (while NGP's physics runs), spec → kinematics tables for our suspension, spec →
  driveline rules, spec → multibody for an AC-style or future model. Each adapter declares what it reads and how it
  fills a gap.
- Our own models read the core only, never a simulator namespace.

## Tests that the design holds

1. NGP pack → spec → NGP pack is lossless (core plus `ngp.*`) for all 42 RSF cars.
2. AC car → spec keeps everything AC's physics reads (checked against rustyAC's loaders; rustyAC is a reference only,
   `notes/status.md` decisions).
3. Our models run from the core alone.
4. A car described only by published figures still gives a drivable car through documented derivations.

## From v1 to this

v1 lacks: suspension kinds beyond strut and double wishbone, the powertrain graph (it has a flat diff list), curves as
values, per-value provenance (the converter's report has it, the spec does not), description levels, simulator
namespaces, setup parameters. Evolve v1 rather than start over; first milestone test 1 (the NGP round trip), which proves
the format on 42 known cars without any new physics.

Prior art to read before the schema (from memory, not re-checked): MSC Adams/Car (templates per suspension and driveline
kind, hardpoints, subsystems), Project Chrono's vehicle JSON (modular suspension, driveline and tyre templates).

Timing (2026-12-09): after the suspension force-path proof of concept (branch `physics/suspension-force-path`) shows
whether deeper physics changes are worth it.

## State (step 1: the NGP round trip, no physics change)

Built: `crates/rbr-car-spec` (v1 as on the AC branch, plus `car.rs`, version 2) and `crates/rbr-ngp-car` (pack -> car ->
pack, `ngp-car coverage|import|export`). Version 2: every field optional; per-field `provenance` map (`Source`: measured,
published, derived(rule), ac, ngp, guess; a field without an entry has the file's `source`, so numbers stay plain);
`Curve`/`Curve2` with axis units; plain fields with `variants`/`setups` patches over them (version 3, below);
`namespaces`. A v1 file reads by upgrade (`Car::from_v1`; only `tyre_model` and the body's `cg_x` are dropped), another
version is refused.

- Namespace form: the pack's files verbatim, as lines of text, with `{{field}}` where the core owns a value. Not key records:
  the game's reader is a schema-less token stream (comments included, tables as bare number rows), so a record form would
  need the key/value segmentation to be right to be lossless; text with holes cannot be wrong. Queries (coverage) scan the
  text (`scan.rs`: groups labelled by the key before them, else their quoted name; a key and the numbers after it).
- Claim rule: a key goes to the core only if its value, written back from the core, reads as the same `f32` (`atof`) as the
  original; this is checked at import, a field that fails stays in the namespace (reported). Across files (`common`,
  `<surface>`, `r_<surface>`, `setups/d_<surface>`) a field has one plain value (the common file's, else tarmac's): a site
  stating that value is claimed outright. A patching bind's differing site (brakes, springs, dampers, roll bars, bump
  stops, brake pressure, differential locks and torques, fitted tyres) is claimed into a
  patch by its file's role (a surface file's into that surface's variant, a setup file's into its
  `default-<surface>` setup, an options file's ranges likewise into the variant); every other bind's differing site
  stays verbatim. The body values are patching binds too: the boot loads
  `common.lsp` then the surface file, and a surface restating `InverseMass`, `vecCenterOfGravity`,
  `vecLocalInverseInertiaDiagonal` or a wheel's `InverseMass` is what runs (Audi quattro A2 on the tarmac pad:
  the runner's mass 1200.48 kg, the tarmac file's, against 1300.39 kg on the gravel pad, where the surface file is
  silent; 11 of the 42 packs restate a body value on a surface, the same six restating a wheel mass). An options
  file's body values never differ from its surface's (or the common file's) in the 42 packs, and its file loads
  into the setup-options object, not over the physics definition, claimed only where it equals the base.
- Writer: namespace text, holes filled by the inverse conversion, numbers as the shortest decimal with the same `f32`.
  Textual differences from the original: number text (`1395.0` -> `1395`, `+0.300` -> `0.3`) and the white space inside a
  claimed value; nothing else. Of 504 files in 42 packs 194 are byte-identical, the others identical token for token
  (numbers equal as `f32`); test `every_rsf_pack_round_trips` (`RBR_RSF`).
- Derived views (recomputed on import, ignored on export, `Derived` provenance): `wheelbase` (|front - rear `vecDriveAxleJointPos_VF` y| of
  the left wheels), `driveline.layout` (low nibble of `Features_NGP`: 3/4 FWD, 5 RWD, 1/6/7 AWD), `gear_ratios`,
  `reverse_ratio` (the default tarmac setup's `GearIdN` rows of `GearListNNGear/Pinion`, gear over pinion, as the game's
  `gear_ratio`), `final_drive` (final row's ratio times the drop gear row's inverse: all 42 packs give 3.5-7.5 this way and
  0.1-0.3 the other; not checked against the drive line's own use), and `brakes.handbrake_torque` (with `HandbrakePercentage_NGP`). These four follow the surface: the base is tarmac's, and a surface whose default setup or options file reads differently carries its own as a `Derived` patch of `default-<surface>` (`derive::surface_views`). The wheels' `at_init` and `motion_ratio_at_init` follow it too, in the surface's variant (`derive::patch_surface_poses`).

Mapping (core <- NGP key(s), conversion; sites in `slots.rs`; NGP frame `[x, y, z]` -> ISO `[-y, x, z]`).
Strut lengths in the core are measured along the strut axis from the strut's foot on the lower arm (the
reference: the foot, through the top mount): in NGP's terms that is `StrutDimZ` + `StrutPlatformHeight` +
travel, converted in `rbr-ngp-car` with the wheel's own geometry (the helper spring's minimum length never
entered the core; it stays verbatim in `ngp.*`):

| Core | NGP key(s) | Conversion |
| --- | --- | --- |
| `mass` | `InverseMass` (CAR_ROOT; also `CarOptions`) | 1/x |
| `inertia` [roll, pitch, yaw] | `vecLocalInverseInertiaDiagonal` | [1/y, 1/x, 1/z] |
| `cg` | `vecCenterOfGravity` (CAR_BODY; `CarOptions`) | frame |
| `aero.frontal_area`, `drag_coefficient` | `FrontArea`, `DragCoefficient` | area as is; Cd = `DragCoefficient` / 1.2040719 (NGP's drag `0.5 (rho / 1.2040719) x A v^2`; spec v4) |
| `aero.downforce` (at 150 km/h) | `FrontDownforce_NGP`, `RearDownforce_NGP` | as is, speed 150/3.6 |
| `tyre_radius` | `EffWheelRadius` | as is |
| `tyres[a]` | `CarcassRadius_NGP`, `TreadDepth_NGP`, `TreadWidth_NGP`, `HubOffset_NGP`, `CarcassStiffnessVertical_NGP` | Per surface. Outer radius is carcass radius plus tread depth. Both wheels follow an axle edit when they agree. A differing right wheel stays verbatim in the namespace (`tests/synthetic.rs`). |
| `steering.steering_wheel_lock_rad`, `rack_travel_per_turn` | `MaxSteeringLock` (also the default setups'), `SteeringRackRatio` | turns x 2π (rad, one side); as is (m per turn) |
| `engine.torque` (rpm, N·m, 16 knots) | `Tq_NN_RPM_NGP`, `Tq_NN_NGP` x `MaxTorque_NGP` (r_) | shape x peak; back: peak = largest knot (claimed only if the shape peaks at 1) |
| `engine.idle_rpm`, `rev_limit_rpm`, `inertia` | `IdleRPM_NGP` (r_), `RPMLimit`, `EngineInertia` | as is |
| `engine.displacement` | `CylinderVolume_NGP` (common, `Engine`) | x4 / /4 (`Conv::Quarter`, exact in binary) |
| `driveline.efficiency`, `gearbox_inertia` | `DriveTrainLoss_NGP` (r_), `GearBoxInertiaIn/Out` | 1 - x/100; as is |
| `brakes.pad_friction` | `MidBrakeTempCOF_NGP` | as is (the pad's friction at working temperature, as the AC adapter used it) |
| `brakes.wheels[w].effective_radius`, `piston_area` | `BrakeRadiusEff_W_NGP`, `BrakePistonArea_W_NGP` (common, `<surface>`) | as is |
| `brakes.max_pressure` [front, rear] | `MaxBrakePressureFront/Rear` (setups) | as is; `Brakes::max_torque` = mu x p x area x radius |
| `corners[w].unsprung_mass` | `InverseMass` of the wheel block | 1/x |
| `corners[w].spring_rate`, `bump_damping`, `rebound_damping`, `fast_bump_damping`, `fast_bump_threshold` | `SpringStiffness`, `DampingBump`, `DampingRebound`, `DampingBumpHighSpeed`, `BumpHighSpeedBreak` (setups) | as is; units as the AC adapter's (N/m, N s/m, m/s) |
| `corners[w].spring_free_strut_length` | `SpringLength` (+ `StrutPlatformHeight` + `HelperSpringMinLength` + `StrutDimZ`, setups' `SpringDamper<w>` and the surface file) | the strut length where the main spring's force is zero in its own branch, m; the helper's minimum length stays verbatim in `ngp.*` |
| `corners[w].helper_spring_span`, `helper_spring_rate` | `HelperSpringLength` − `HelperSpringMinLength`, `HelperSpringStiffness` (setups' `SpringDamper<w>`) | the helper's span along the strut, m (its solid length itself stays in `ngp.*`); rate N/m |
| `corners[w].bump_stop_length`, `droop_stop_length` | `InnerBumpRubberPos`, `OuterBumpRubberPos` (+ `StrutDimZ`; the surface file's wheel `SpringDamper` definition) | the strut length where the bump stop touches / at full extension, m from the foot |
| `corners[w].bump_stop_rate`, `bump_stop_damping`, `bump_stop_damping_rebound` | the axle setup's `BumpStopStiffness{..}_NGP`, `BumpStopDampingBump{..}_NGP`, `BumpStopDampingRebound{..}_NGP` (setups' `Drive`) where the pack gives them, else the corner rubber's `BumpRubberStiffness`, `DampingBumpRubber` (the surface file) | the effective figures NGP's init uses, one per corner; the overridden source stays verbatim in `ngp.*`; rebound falls back to the bump damping where no rebound value is given |
| `axles[a].anti_roll_bar` | `{Front,Rear}RollBarStiffness` | as is, per metre of element travel difference (NGP applies it to the strut-travel difference along the strut; AC per hub-height difference, its element being the wheel at ratio 1) |
| `corners[w].fast_rebound_damping`, `fast_rebound_threshold` | `HighSpeedDampingRebound{..}_NGP`, `HighSpeedBreakRebound{..}_NGP` (per axle in its setup) | as is; the axle figure fills both corners, the hole is the axle key's (export requires the corners to agree) |

**Version 3.** The strut terms above were version 2's `spring_free_length` (offset by the helper's minimum),
`helper_spring_min_length`/`helper_spring_length`, `bump_stop_pos`/`droop_stop_pos` in the strut coordinate
(`StrutPlatformHeight` + travel), the corner rubber's and the axle setup's bump-stop figures side by side, a
mapped diff's `*DiffMaxTorque` in `preload_torque`, and tarmac-only lock curves. Version 3 removes those:
`Car::from_json` migrates a version 2 file (the lengths plus the namespace's `StrutDimZ` where one is carried,
the axle-over-corner resolution, a mapped diff's torque to `scale_torque`) and still upgrades version 1. The same
version 3 then drops `Layered`/`LayeredCurve` for plain fields: the core is the base car with its base setup, a
surface file's differing value is its variant's patch and a default setup's its patch, the lock curves and the setup
ranges included (ranges are variant patches, `setup.<parameter>.<min|max|step>`); `Car::resolve` applies them, and the
v2 migration places each old override the same way (a setup field's into `default-<surface>`, else into the variant).
An installed AC spec carried no strut lengths, so its migration is the bump-stop rate to the corners.

**How an AC car fills the aligned fields** (one line each; the importer is gone, 2026-12-24: kept for the
fields' meaning against AC's keys):

- `spring_free_strut_length`: `|STRUT_CAR − STRUT_TYRE|` at rest + `ROD_LENGTH` (AC's strut spring is zero at base length + rod length).
- `helper_spring_span`: AC's strut has no series helper spring (`PROGRESSIVE_SPRING_RATE` is a progressive main spring) — absent/0.
- `helper_spring_rate`: as the span — absent/0.
- `bump_stop_length`: rest strut length + `ROD_LENGTH` − `PACKER_RANGE` (the packer engages past `PACKER_RANGE` of travel).
- `droop_stop_length`: the strut length at the hub's `BUMPSTOP_DN` below its reference point, through the linkage pose (AC's droop stop is that hub-vertical limit).
- `bump_stop_rate`: `BUMP_STOP_RATE` as read today, per axle hence both its corners.
- `bump_stop_damping` / `bump_stop_damping_rebound`: AC's packer force is undamped — absent/0 (`DAMP_BUMP`/`DAMP_REBOUND` are the damper's).
- `scale_torque`: AC's LSD diffs have no mapped scale (the AWD2 centre clutch's `CENTRE_MAX_TORQUE`, read as its preload today, is the nearest analogue) — unset.
- `preload_torque`: `PRELOAD` / `{FRONT,CENTRE,REAR}_DIFF_PRELOAD` as read today (a preload for every kind now).
- `lock_throttle` / `lock_brake` / `lock_speed`: AC gives scalar `POWER`/`COAST` locks — `[(0,0),(1,power)]` / `[(0,0),(1,coast)]`, the same on every surface; no speed map.

The steering target is `slew x MaxSteeringLock x SteeringRackRatio` (`crates/rbr-physics/src/car_body/controls.rs`; the wheel pose takes it as a rack displacement in metres along the steering axis, `wheel/refresh.rs`), so `MaxSteeringLock` is the steering wheel's turns from centre to full lock (lock-to-lock `x 720` degrees, `rbr_input::wheel_rotation::car_degrees`) and `SteeringRackRatio` the rack travel per turn, m. The road wheels' lock follows from the rack travel at full lock through the linkage (per wheel, inner != outer): it is no longer a stored field (`Steering::rack_travel_at_full_lock` gives the travel; a full-lock pose view could derive the angles later). The `MaxSteeringLockRange` setup parameter names `steering.steering_wheel_lock_rad` with the same turns-to-rad conversion. Specs written with the old field name lose the lock on reading (no alias: its numbers were turns) and the init's hole fill then fails naming `steering.steering_wheel_lock_rad`; no distributed v2 specs predate the rename. A v1 file's `steering.lock_deg` (one side, degrees) upgrades to the rad field; its `ratio` still has no v2 field.

The initial import wrote back 60 core fields (59 slots, one per core value or per-wheel/axle value, plus the torque curve, 16 + 16 + 1 keys); derived views: 5. Left in the namespace
as candidates: `EngineMass_NGP` (the
AC adapter found it a thermal mass, 20 kg per litre), track and
wheel hardpoints (`vec*_VF`, `Strut*`: NGP's strut fit, not the wheel centre), differentials (`Features_NGP` packs types
and `*Diff*`/`*SpeedMap*` tables), brake thermals and the `*COF` temperature tables, tyre model keys beyond the fitted dimensions, body parts (doors, bonnet), `r_` option ranges (`*Min/Max/Step`), shift points,
clutch and gear actuator times, handbrake pressure, `ForceFeedbackSensitivity_NGP`, the `VE00-15` aliases.

Coverage, keys with values (`ngp-car coverage`, 42 RSF packs): 5.8-6.9 % per car in the core, 94 % in the namespace. By
file, core / namespace: common 2275 / 9809, `r_` 616 / 44777, setups 3318 / 29019, surface 620 / 19282. By family: engine 2563 /
23533 (r_ tables, VE aliases), suspension and steering 3066 / 29538, brakes 794 / 11526, differentials 160 / 20218,
gearbox and drive 126 / 5217, body and aero 120 / 6, body parts 0 / 5208, tyre 0 / 6129. The core counts are mapped keys
(one per site), not fields; most of NGP's keys are options ranges, per-wheel repeats and thermal data.

Results: all 42 RSF packs round trip (`cargo test -p rbr-ngp-car`, `RBR_RSF`), 0 mapped fields refused. Drives
(`scripts/ngp-car-drive-check.sh`, RSF 504, 6000 steps, flat out, trace and autopilot output compared with `cmp`): Fiesta
Rally2, Fiesta WRC 2019 (type 7, 4-way dampers), Fiesta RS WRC 2014 (4-way), Lancia Delta HF 4WD (type 7), Porsche 911 SC
3.0 Grp4 (RWD), Renault Twingo R1 (FWD), Peugeot 208 R2 (FWD): the original and the round-tripped pack are bit-identical.
Not verified (step 1): drives on gravel or snow, other stages, packs of the added-cars folder beyond those seven; step 2 below covers gravel and tarmac.

## State (step 2: the physics takes the spec as its input; three groups join the core)

**Entry point.** `rbr-standalone --car-spec FILE.json --car-model PATH` (also with `--rsf-car KEY`, where the spec replaces that
car's pack and the model stays RSF's; `--live` and `--autopilot` alike, one binary): `car_spec.rs` reads the v2 spec,
refuses one without an `ngp` namespace ("the faithful physics needs it"), writes `rbr_ngp_car::export` to a temporary
folder (`Pack` is a path, not bytes; removed on drop) and the car init runs unchanged on it. Not accepted by the viewer, the
sound crate or the launcher yet (they forward `car_pack::Flags`). `ngp-car import PACK OUT.json` existed already.
Proof: `scripts/ngp-car-spec-drive-check.sh` (`--rsf-car PACK` against `--rsf-car PACK --car-spec` of its import; 6000 steps
flat out, autopilot output and speed trace `cmp`): Fiesta Rally2 (ngp7), Fiesta WRC 2019, Lancia Delta HF 4WD (type 7),
Porsche 911 SC Grp4 (RWD), Twingo R1 (FWD), 208 R2, GR Yaris Rally2, Lada VFTS, on stage 504, 568 (tarmac) and 345 (gravel):
bit-identical (results in the last paragraph).

**Launcher, later.** A launcher car is `--car-pack DIR --car-model PATH [--car-bank] [--car-key]` from `cars.ini` and
`rsfdata/cars`. To give it as a spec: the launcher's car record gets an optional `spec` path (a `.json` beside or instead of
the pack folder); `car_pack::Flags` gets `--car-spec` and its `check`/`resolve`/`argv` treat a spec as the pack (`Flags::pack`
becomes a `Pack::Spec`), the viewer and `rbr-sound` forward it like `--car-pack`; the pack's other files used outside the
physics (`repair.ini`, the car's text file, the tyre brand) would need to live in the spec's namespace or beside it.
Nothing of this is built.

**The three groups** (`rbr_car_spec::parts`; owned = a hole in the namespace text, written back from the core, same `f32`;
derived = recomputed on import, ignored on export, `Source::Derived` in the provenance):

| Group | Owned (core field <- NGP key) | Derived views | Stays in the namespace (why) |
| --- | --- | --- | --- |
| Suspension geometry, per corner (`suspension[w]`, kind `strut`) | `lower_arm_pivot`, `lower_arm_axis`, `lower_arm_length`, `rack_end` <- `vecJointMount_VF`, `vecJointAxis_VF`, `WishboneLength`, `vecSteeringMount_VF` (surface and options files); `rack_axis` <- `vecSteeringAxis_VF`; `top_mounts` <- `vecTopMount00-07`; `tie_rod_length`, `top_mount_choice`, `platform_height`, `axle_inclination` (the default setups') <- `SteeringRodLength`, `TopMountSlot`, `StrutPlatformHeight`, `WheelAxisInclination`. Positions NGP frame -> ISO, exact | `at_init`: hub, contact height, spin axis, strut axis, camber, toe, from the physics' own pose functions (`wheel::refresh::{strut_geometry, linkage, hub_frame, place_hub}`, `inclined_axle`, `rest_travel`, 53-bit) at the rest travel (`0.67 droop + 0.33 bump` stop positions), steering centred, no damage, default tarmac setup; and the knuckle's points at that pose, `lower_ball_joint`, `strut_slide_axis`, `tie_rod_outer` (the knuckle as a car: with the owned points they close the MacPherson linkage, tie rod within 1e-4 m, strut length within 1.5e-4 m on every pack). `tyres[a].hub_offset` <- `HubOffset_NGP` (owned, as is) | `StrutDimX/Z`, `vecStrutRodMount_SF`, `vecStrutHubPoint_SF`, `vecStrutHubAxis_SF`, `WishboneSign`, `SteeringSign` (the strut fit in its own frame: what they mean as a car is the derived pose, not a field); `InnerBump/OuterBumpRubberPos` (read by the view); `vecPosOffset_NGP` (the drive axle's joint offset, the driveshaft only); top-mount deformation keys (damage) |
| Driveline (`driveline.diffs.{centre,front,rear}`, `rear_torque_split`, shift times) | per diff `preload_torque` <- `*DiffMaxTorque` (the mapped diff's goes to `scale_torque` instead: the same key, its scale torque there, its preload elsewhere), `lock_power` <- `*DiffThrottle_00`, `lock_coast` <- `*DiffBrake_00` (the first knot of the control unit's maps, which NGP's lock reads; a torque-biasing diff's halved, with its `*DiffMapLockPct*` range, as NGP holds half its number: `Conv::Lock`, holes ending in `.ngp_lock`, [ngp.md](ngp.md#differential-locks); a filled car's stand as its source has them); `lock_throttle`, `lock_brake`, `lock_speed` curves (11 knots: pedal maps evenly over 0..1, speed map over its velocity keys, m/s), as the base setup has them (a differing surface's whole map is its default setup's patch) <- `*DiffThrottle_*`, `*DiffBrake_*`, `*SpeedMapVelocity_*`/`*SpeedMapFactor_*` of each surface's default setup; `gear_engage_time`, `gear_disengage_time`, `shift_latency` <- `GearActuatorEngageTime_NGP`, `GearActuatorDisengageTime_NGP`, `ShiftLatency_NGP` | `diffs.*.kind` (open, locked, torque_biasing, viscous, mapped) from the nibbles of `Features_NGP` (types 2, 3, 4, 5, 1; the mapping is in `rbr-ngp-car` only); `rear_torque_split` = `TorqueSplit_NGP`/100 only for drivetrain type 7 (NGP uses 0.5 for the others, whatever the key says); `layout`, gear and final ratios as before | `Features_NGP` (a packed word: drivetrain, diff types and feature bits), the left-foot centre maps, the gear list; no clutch capacity or clutch inertia exists in the packs (`MaxTorque_NGP` is the engine's peak, already the torque curve's scale), so the clutch is these three times only |
| Setup parameters (`setup`, by the field they adjust) | `min`, `max`, `step` per parameter, or a discrete `values` list (ascending; `driveline.final_drive`: the ratios the `FinalDriveOptions` x `DropGearOptions` rows make, a variant's patch `setup.driveline.final_drive.values` where a surface's options differ; absent in a range's JSON) (plain; a surface's differing range is its variant's patch), from every `<name>Min/Max/Step` of the options files; unit converted (the lock-percent ranges /100, `MaxSteeringLockRange` turns to rad; the rest is SI already); `Pct` ranges are the power lock's range, which the coast lock shares | the value a parameter starts at is the named field's own (the car is its default setup): no copy | 74 parameters (Lancia Delta; 39 name a core field and 35 not) (`corners.LF.spring_rate`, `axles.front.anti_roll_bar`, `brakes.max_pressure.front`, `steering.steering_wheel_lock_rad`, `suspension.LF.platform_height`, `driveline.diffs.rear.preload_torque`, ...); the others are named `ngp:<group>.<name>` (spring length, helper springs, tyre pressure, gear torque ranges, final drive and drop gear ranges, map speed ranges, handbrake release): their field is not in the core yet |

Frame: positions are in the source's frame, which the core says instead of assuming: ISO axes, the origin of an NGP pack
(on the rear axle's x and the centre plane; z about 0.2 m above the ground at the init pose, and the CG at x 1.385, z 0.32 in
the Fiesta Rally2). `Car::reference` (derived) gives `rear_axle_x` and `origin_height_at_init` so a model can move to the
ground-origin frame; the core values stay the pack's, because shifting them by a derived offset would put the offset in the
round trip. The v1 frame text (origin on the ground) holds for v1 files only. Positions of the strut view are for the
struts at the physics' init travel (`0.67 droop + 0.33 bump`, near full extension), not the loaded car: the live struts sit
0.13 m (Fiesta Rally2 front) to 0.10 m shorter, the origin about 0.08 m lower. `at_init` is checked against live wheels
(`--trace-hubs` on the autopilot trace, `ngp-car pose PACK T...` for the view at given travels): with the live strut travels
the view reproduces the live camber, toe and hub (Fiesta Rally2 front -1.66 deg, rear -2.24 deg against live -1.67, -2.24;
hub y 0.8555 against 0.856; also Porsche 911 SC and Lancia Delta). So the +0.3 degrees front camber is the real pose at the
init travel, not a sign or axis error. A loaded view needs the strut's force model (free length, helper spring, bump rubber,
the strut's lean): spring rate against the share of weight predicts the loaded travel only to 5-35 mm, so it is not built.
`hub` is the wheel's anchor as the physics stores it (the tyre's `HubOffset` already applied), the point that matches the live anchor; the wheel centre is `hub + hub_offset * spin_axis` (equal to NGP's hub position within 1e-5 m on every pack, `tests/roundtrip.rs`; the offset is negative, the centre inboard of the anchor). `contact`'s lateral place is unverified.

**Coverage** (`ngp-car coverage`, 42 RSF packs, keys with values; both rows by the same classifier, which no longer counts the
whole surface file as `engine` because of `PhysicsEngine`):

| | core keys | namespace keys | core % per car | derived views |
| --- | --- | --- | --- | --- |
| step 1 | 6829 | 102887 | 5.8-6.9 | 5 |
| step 2 | 44317 | 65399 | 38-41 | 11 per car (466 in all) |

By file after (core / namespace): common 2401 / 9683, `r_` 32308 / 13085, setups 6468 / 25869, surface 3140 / 16762. The jump is
the setup ranges (about 28000 keys: 74 parameters x min/max/step x 3 surfaces x 42 cars) and the wheel options. Per-surface
overrides held by the core: 1672 -> 2438.

**Results.** `cargo test -p rbr-ngp-car` (`RBR_RSF`): all 42 packs round trip, 0 slots refused; every wheel has a rest pose, a
diff kind and the setup ranges. Token-identical files, 84 of 504 byte-identical (was 194: the new number texts `+0.300` ->
`0.3`). Drives: see the table in the run log below.

## State (step 3: the init builds from the spec, no pack is written)

**Seam.** The seam is the loader's parsed tree (`load::physics_file`/`setup_file`/`options_file` over
`Vec<Node>`, numbers as atoms the loader `atof`s) — NGP's format semantics, an intermediate until the car init
is built from typed state without the memory image (the image retirement, `notes/status.md` 2026-12-08; the spec
must not learn Mem addresses, so the NTweak walk stays as it is for now).

**Builder.** `rbr_ngp_car::init_nodes(car, surface)` returns the four trees the boot's car load consumes for a
surface — `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp`, `setups/d_<surface>.lsp` — built in memory: the
`ngp` namespace's files are parsed once (they are stored as text lines with a `{{field}}` hole where the core
owns a value) and each hole atom is replaced by the number atoms its slot's inverse conversion gives from the
core field. One table (`slots.rs`) defines each key for import, `export` and this builder; nothing unclaimed is
touched. The boot (`boot::CarPack::init_nodes`) hands these trees to the loader exactly as it handed the pack's
parsed files; a player's `--setup` file remains the boot's overlay over the default setup. No LSP text is
rendered for the init.

**Switch** (packs reversed 2026-12-22, see "NGP's boot reads the pack's own files"). `--car-spec` is a car source of its own with the generic flags (`--car-spec FILE --car-model PATH`;
the temporary folder and `SpecPack` are gone, and the step-2 `--rsf-car --car-spec` combination is removed — a
spec car carries no pack at all). Normal pack loading builds them
the same way from the pack (`car_spec::from_pack`: `car_pack::Pack::files` → `rbr_ngp_car::import` →
`init_nodes`), so the gate drives the spec path for pack cars. The spec→pack writer (`export`, `ngp-car export`)
stays: the launcher and other tools still use it.

**Import coverage.** Import cannot fail on any pack the game loads today, checked 2026-12-10: the 42 RSF packs
as folders and as zips, and all 128 pack folders in the user's added-cars folder (`~/.local/share/rerbr/cars`,
including the AC-converted ones) import and build init trees bit-equal to their own files on every surface (212
packs in the tests' corpus). A pack whose import did fail would stop the run with the import error (no silent
fallback to the pack path); retail slot cars are unaffected (they are not pack cars). Five slots in the added
packs do not read back and stay verbatim in their namespaces; the trees are still bit-equal.

**Counts** (42 packs; `ngp-car coverage`, holes in the namespace = core-owned key sites): all files core 44317 /
namespace 65399 (common 2401/9683, `r_` 32308/13085, setups 6468/25869, surface 3140/16762); one surface's init
set (say tarmac) holds 16492 core-owned sites in 42 cars. No conversion is inexact: a key whose value does not
read back as the same `f32` is never claimed (checked at import); 82 claimable keys stay verbatim in the
namespace (a second differing site at one destination) and 0 slots are refused in the 42 packs.
The default setups (`d_<surface>.lsp`) are namespace files whose claimed values are the resolved car's plain fields,
filled for the surface being built (its variant and default setup applied).

**Proof.** `spec_init_nodes_match_the_pack_on_every_surface` (`cargo test -p rbr-ngp-car`, `RBR_CAR_PACKS`):
for every pack in the corpus (212 with the RSF folders and zips and the added cars) × 3 surfaces, the
JSON-round-tripped spec's init trees equal the pack's parsed files atom for atom (numbers by `atof` `f32`
bits): 2544 trees, 1560278 atoms, bit-equal.
`scripts/rust-check.sh` PASS, `scripts/gate.sh` PASS (84084/84084 and the rest of the matrix, pack cars now
loaded through the spec), `scripts/ngp-car-spec-drive-check.sh` PASS (8 packs × stages 504/568, 6000 steps, `--car-pack` against
`--car-spec` at the same model, identical; a spec car carries `pack: None`, its name from the spec, and nothing
reads a pack file for it). Load cost (Fiesta Rally2, stage 504, boot + 120 steps, 3 runs each): old pack path 0.419-0.433 s,
spec path 0.418-0.435 s — indistinguishable (the import itself is ~10 ms). A spec built by hand (no `ngp` namespace) is filled by step 4's `fill_ngp`.

## State (NGP's boot reads the pack's own files)

NGP's walk (`boot::walk`, `car_file`) reads a pack's files, or a retail slot's in NGP's `physics.rbz`, as they are. Only a
car with no pack (`--car-spec`: AC's, the Golf) has its files made from its spec (`rbr_ngp_car::init_nodes`). The physical
car takes the spec, a pack's import (`boot::CarSource`). Until 2026-12-22 every car went through the spec
(step 3's switch, C5). `boot::tests::the_walk_from_the_spec_is_the_walk_from_the_files` keeps the two equal: the walk's
records byte for byte and the registry, 8 retail slots and every RSF pack x 3 surfaces.

## State (step 4: the fill, and the core's physical fields)

Built on this branch (`tools/ac-car-poc`): `rbr_ngp_car::fill_ngp(&mut Car, &[Peer])` fills a car with no `ngp`
namespace from the installed pack nearest it (`fill::load_peers(dirs)`, never written to; selection on the core:
layout, gear slots, nearest in log mass/log power, the old `synth::nearest_to` rule). The peer's pack text is
taken, the core's values and the encodings the slot table does not own are written into it (gear rows, slots and
shift tables; the options' `Tq` rows; the centre diff's 11-knot map scaled under the core's lock; a type 7
`TorqueSplit_NGP` and `Features_NGP` nibble when the core states a rear split; a downforce key when the reference
lacks one; `CarId`; the disc, tyre and spring-free-length keys; the strut fit's keys, fitted from the core's
hardpoints by `rbr_ngp_car::geometry`; the centre of gravity),
the result is imported through the slot table, and the source core is overlaid where the import could not claim a
value. A car that already has an `ngp` namespace is refused. `ngp-car fill CAR.json OUT.json [--corpus DIR...]`
exposes it. The suspension fit moved here from the AC converter; `--donor` is a fill whose peers are prefiltered
to the donor pack. A car with variants or setups is filled per surface (2026-12-18): each surface's `{s}.lsp`, `r_{s}.lsp` and `setups/d_{s}.lsp` come from a fill of `resolve(variant_for(s), default_setup_for(s))`, the common file from the first surface's, so the Golf's gravel and snow files carry gravel's springs, bars, ride and camber (tarmac front spring 84808, gravel 56717 N/m); a car with none is filled as before. `r_{s}.lsp`'s spring, damper and ride-height ranges widen (end only, step kept) to hold the car's own default (`tests/golf_fill.rs`). The AC converter now only imports: AC data -> core (+ provenance), in `rbr-ac-cars::spec`.

Core additions (physical, all optional; `Car::from_v1` fills them from a v1 file): per-axle hardpoints, kind, kind
name and track (`parts::AxleGeometry`, left wheel); per-axle tyre width, radius and rim (`tyres`); disc outer
radius and mass per axle and the brake torque total, front share and handbrake torque (`brakes`); the steering
ratio; static camber per axle (`axles[a].static_camber_deg`); engine displacement and mass; and
`driveline.rear_torque_split`, settable by a source (on import it stays a derived view, from `TorqueSplit_NGP`
for drivetrain type 7). Packs give displacement and the fitted tyre dimensions above. The fields still
**missing from NGP pack imports** include hardpoints and kind (a pack gives the fitted strut per wheel in
`suspension`), tyre section width and rim size, disc outer radius and mass (`BrakeRadiusEff` is
slot-owned; the outer radius and `BrakeMass` are written by a fill from the core), engine mass (`EngineMass_NGP`
is a thermal mass at 20 kg per litre in most packs, not an exact ratio to claim), brake total/front-share/
handbrake torque (packs hold pressures, piston areas, effective radii and pad friction; the total is computed,
see `Brakes::max_torque`), steering ratio (`SteeringRackRatio` is slot-owned as travel per turn; the ratio a
source states is wheel-angle over road-wheel-angle), static camber (`WheelAxisInclination` is slot-owned as the
setup's inclination). There is no drag-area field: the core holds `Cd` and `A`; a fill that finds `A` unset and
`Cd` set from an AC car with no measured outline divides the drag area by the reference pack's area (marked
Derived). Toe (v1's `toe_out`) is dropped: the toe comes from the geometry.

Proof (this branch): the five AC test cars' filled specs drive bit-identical to the pre-move nearest-peer specs
(stage 504 flat-out, 12000 steps, traces compared); across the 431-car AC survey every namespace differs from the
pre-fill spec by the `CylinderVolume_NGP` hole alone and every pre-existing core value is unchanged (the new
fields are populated). The single nearest peer replaces the median of seven everywhere (launcher `add` included;
the five cars' pace both ways: `notes/ac-cars.md` at `bb100ad02`).

## Optional fields after v5 (`physics/car-spec-fields`, 2026-12-12; no version bump, absent = the old fallback)

From the evidence round (`notes/vehicle-dynamics-evidence.md`); all `skip_serializing_if` none, so a car without them
writes as before. A variant or setup may patch one its base leaves out: `Car::resolve` inserts a missing key and checks
the patched car still carries it (an unknown key is refused as before).

| Field | Unit | Filled by | Absent |
| --- | --- | --- | --- |
| `driveline.gearbox_kind` (`h_pattern`, `sequential_manual`, `sequential_paddle`) | - | AC: `SUPPORTS_SHIFTER=1` -> h_pattern, else `[AUTOBLIP] ELECTRONIC=1` -> sequential_paddle (derived); NGP: none (no pack key says it) | phase fallbacks below |
| `driveline.gear_engagement` (`synchro`, `dog`; 2026-12-23) | - | by hand from the homologation forms (the built-in cars); no importer | the launcher's Gearbox pick, for an H-pattern box |
| `driveline.shift_time_up`, `shift_time_down` | s, gear out + engage | AC `CHANGE_UP_TIME`/`CHANGE_DN_TIME` (ms; AC's time in neutral) | the phase times |
| `driveline.clutch_capacity` | N·m | AC `[CLUTCH] MAX_TORQUE` (0 = AC's 450 placeholder: left absent) | 1.6 x peak torque |
| `steering.road_wheel_lock_rad` | rad, inner wheel | AC `STEER_LOCK / STEER_RATIO` (derived) | 0.08 m steering arm (straight table) |
| `tyres[a].vertical_stiffness` | N/m | AC tyres.ini `RATE`; NGP `CarcassStiffnessVertical_NGP` (slot, per axle like the carcass keys; no RSF pack states it) | no use yet |
| `axle_geometry[0].caster`, `kingpin_inclination` | rad | AC: `derive::steering_axis` over the front hardpoints (strut top or upper joint to lower joint) | - |
| `axle_geometry[a].hardpoints_origin` | m | where the hardpoints' frame stands in the car's, set by `rbr_ngp_car::geometry::place_hardpoints` on a double wishbone (the fill, and every car read), by hand for a live axle; absent: the points are not placed and not driven on | - |
| `axle_geometry[0].scrub_radius` | m, + axis inboard of the patch | as above | - |
| `suspension[w].lower_arm_pivot`, `lower_arm_axis` on a `semi_trailing_arm` (0.1.39) | m, unit vector: a bush and the line through both | by hand; no importer | the wheels move straight up and down |
| `driveline.diffs.<diff>.viscous_torque` (0.1.39) | N·m at 100 rpm between the shafts the diff joins | by hand; no importer | `lock_power` x peak torque x 3 s, linear |
| `axle_geometry[1].axle_links` (`body`, `axle` per link), `spring_base` (2026-12-24) | m, the hardpoints' frame, both sides' links stated; the springs' spacing | by hand; no importer | without links a live axle's wheels move straight up and down; the springs stand 0.75 of the track apart |
| `lights.headlamp`, `.extra` (headlight records `Id` 6 and 7, 2026-12-24), `.tail`, `.brake`, `.reverse`: `kelvin`, `colour` (before `kelvin`), `candela` (2026-12-18) | K, 0-255 rgb, cd on the axis | by hand from sources (the Golf's); no importer | the model's lamp records, the view's intensity per kind, a headlamp type by `year` |
| `lights.dash.colour` (2026-12-18) | 0-255 rgb, hue only | as above | the model's backlight masks' own colour |

- Shift phases (`rerbr-car-physics` `driveline::ShiftPhases::from_core`): each stated phase time (`shift_latency`,
  `gear_disengage_time`, `gear_engage_time`; every NGP pack states all three) both ways, else the kind's fallback
  (`defaults::shift_phases`: paddle 0.010/0.015/0.025 s up, x1.5 down; lever 0.03/0.04/0.05; H 0.05/0.20/0.15; no kind
  0.05/0.08/0.12); a stated whole-shift time then scales gear out and engage to its length.
- Fill: the source's kind, shift times, clutch and lock carry over (no pack key); a vertical stiffness is written to
  the pack only where the reference states the key, else NGP keeps its preset's.
- Lights are identity like `year`: no physics reads them; the viewer does, from the spec file (`notes/renderer.md` "Lights").
- Not added: the clutch bite window (nothing fills it; the bite shape stays `defaults`), dog/synchro (no evidence
  splits by it), an NGP road-wheel lock (the pack's linkage gives it: inner 0.394-0.593 rad over the 42 packs, the
  check `every_pack_runs_its_strut_linkage_with_ngp_s_rate_at_init` prints), NGP's `UpShiftDelay_NGP`/
  `DownShiftDelay_NGP` (VCU lockouts by inference, in no RSF pack).

## Our own car on the three physics (`physics/golf-three-modes`)

One spec drives NGP, experimental and the physical car: `data/cars/vw-golf-ii-gti-16v-gra`. Its folder as a spec car is our core (the
twist-beam rear stays) with an `ngp` namespace whose holes are all filled (`ngp-car fill SPEC OUT --reference NAME --keep-core`;
`--reference` forces the base pack where the nearest by drive, gears, mass and power is another car: for the Golf, Renault 5 GT Turbo
comes first, NGP's own Golf is forced). A core with a twist-beam rear cannot be the pack's holes' source: the pack's rear geometry (hub,
strut, cg height) holds NGP's own figures, which a filled core would put in place of ours. The fill:
- gives NGP our values where it has the slot: mass, inertia, the torque table (x the base's `MaxTorque` ratio), gears and final drive
  (tooth counts, so ratios to 0.2 %), springs, dampers, bump stops and the rear roll bar at the same wheel rate (`at_the_wheel` divides a
  source's element rates by its own motion ratio squared; an AC car's is 1), the beam as NGP's roll bar (`beam_as_bar`);
- keeps the base pack's linkage shape, moved as a whole where the core states the place (axles it cannot build from hardpoints: the Golf's front strut and twist-beam rear): the front along the car so the **hubs at rest** (the keys' rest pose, not the joint keys' y distance, which is 2.53 on NGP's Golf against hubs 2.477 apart) stand the core's wheelbase apart, and each wheel across to the core's track (body points and top mounts shifted together; `vecPosOffset_NGP` is not read by NGP). The CG key's z is the core's ground-referenced height less where the ground is at the CG's place: the ground under a kept axle is its rest hub less the loaded tyre radius (radius less load over vertical stiffness), so the key is written (0.3177 for the Golf's 0.47 m, NGP's own 0.28); without a tyre stiffness in the core it stays the base's; NGP's tyre stands 2 to 3 mm higher than load over stiffness, so the settled CG is 4 mm over ours. Settled at rest on the pad (`ct` rest, NGP's side): wheelbase 2.4750 (was 2.4199), track 1.4271/1.4220 (was 1.5067/1.4942), CG 0.4718 m (was 0.4344; ours 0.4677). Pitch stays 0.40 deg against the physical car's 0.075: NGP's kept axles rest at one strut travel (0.17 m), which leaves its front hub 22 mm lower than the rear's in the frame, where ours level out from the stop gaps Static toe: the core has no static toe value (its `at_init` toe is 0 by construction), so NGP's own (front 0.12 deg, rear 0.70 deg per wheel in the Golf) stays: a spec gap, not invented. The base pack's remaining keeps: thermal and wear data, bump stop lengths, clutch and
  shift times, brake pads, tyre grip, lights.
`frozen_namespace` renders the namespace once and the folder's `car.json` keeps it as plain text.

The folder is the game's built-in car (2026-12-18): `data/cars/vw-golf-ii-gti-16v-gra/` holds the core `car.json` and our own
model (`Cars/vw-golf-ii-gti-16v-gra/`, named as the car: `docs/cars.md` defines the folder); the launcher embeds both and installs them as `vehicles/vw-golf-ii-gti-16v-gra`, filling the
`ngp` namespace from the player's packs (`notes/cameras-hud-launcher.md`, the built-in cars). `scripts/build-golf-car.sh [--no-ngp] OUT_DIR
[LIBRARY]` builds the same folder without the launcher. No sound bank: a spec car without one plays the default bank of its
core's engine.
- The model is built outside the repository (a Blender car as a GLB and a manifest, converted through `rbr-car-model`); the
  repository holds its output alone. Nothing of another car's model is in it: the collision bodies (a convex hull of 30 corners
  and 56 faces around the pressed panels, 1.67 x 3.99 x 1.17 m, its zone map a square per face holding
  `rerbr_car_damage::zones::octant`'s zone; boxes for the tear-off parts), the crew's and hands' nodes, the node table, the
  cameras and points and the shader classes' lighting are made from the car's own measurements. Wheels at rest stand the spec's
  wheelbase and tracks apart (2.475, 1.427/1.422). Others' marks it shows are listed in its `MODEL.md`. Textures: the cabin's,
  the instruments', the paint's, the trim's and the tarmac wheels' 4096 (the modeller's size), the others 2048 (277 MB,
  2026-12-18; the shell's open panels two-sided, the centre mirror's glass found by its material).
- Not in it: meshes of the parts that come off (`e_door_l/r`, `e_bonnet`, `e_bumper_f/b`, `e_exhaust`: their bodies are there,
  nothing is drawn coming off).
- `live::tests::golf_car` takes the folder's one model by its folder's name.

Shipping on the physical car alone (2026-12-18, `golf-ship-physical`): the folder needs no namespace. `scripts/build-golf-car.sh --no-ngp OUT` copies the
spec as it is; the Physical setup page's ranges are the spec's own (`sources.md` "Setup ranges", grade S); the physical car reads the namespace for
two frame words only (the force feedback's sensitivity, NSD1's torque caps; `notes/physical-car.md` "Setup ranges of a car with no NGP data"). The
catalogue lists the car, and NGP and the old experimental profile refuse it with a plain reason. The built-in car is this folder with our model
(above); a player with no NGP packs gets it with no namespace.

