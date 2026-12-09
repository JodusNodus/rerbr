# Car model (ours, design; step 1 built on `physics/car-model-roundtrip`)

One description of a car that every physics model can run from: NGP's (through an adapter that writes its pack), ReRBR's
own experimental models, an AC-style model, and models we have not written yet. It describes the car as built, not any
simulator's parameters. Agreed with the user 2026-12-09 as the direction; nothing here is implemented on `main`.

Starting point: `crates/rbr-car-spec` v1 (branch `tools/ac-car-poc`, the AC car work): a typed `CarSpec` in SI units and
ReRBR's frame, JSON, no NGP names; AC cars convert into it and an adapter writes an NGP pack from it
(`notes/ac-cars.md` "Car spec" on that branch). The design plans that motivated this note are on the same branch:
`notes/ac-physics-integration.md`, `notes/ac-physics-driveline.md`, `notes/ac-physics-suspension.md`.

## Principles

- The car, not a simulator: hardpoints, masses, characteristic curves, real component kinds. No strut fits, gear slots,
  type bitfields or other encodings of one simulator in the core.
- Every value has a source and a confidence: measured, published, derived (by a named rule), from an AC mod, from an NGP
  pack, or a guess. Per-value provenance is what makes a car "verified" and shows what is still borrowed.
- A subsystem can be described at the level its source gives: full hardpoints (AC), a few published figures (roll centre
  height, camber gain), or a fitted strut (NGP). An adapter uses the richest level present and derives the rest by
  documented rules, never silently.
- Curves are values: a scalar, a 1D or 2D table, each with units (torque against rpm and throttle, lift against ride
  height and pitch).
- SI units, ISO 8855 frame (x forward, y left, z up), as v1.
- Simulator namespaces hold what only one simulator needs (`ngp.*`: thermal constants, damage hinges, tyre tables;
  `ac.*`: AC-only extras). The core stays neutral; core plus a namespace round-trips that simulator's car losslessly.
- A setup is a patch over the car: each adjustable value names a field of the model with its range, step and default, so
  setups are not tied to one simulator.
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
`Curve`/`Curve2` with axis units; `Layered` (a value with per-surface overrides); `namespaces`. A v1 file reads by upgrade
(`Car::from_v1`, hardpoints and other v2-less fields dropped), another version is refused.

- Namespace form: the pack's files verbatim, as lines of text, with `{{field}}` where the core owns a value. Not key records:
  the game's reader is a schema-less token stream (comments included, tables as bare number rows), so a record form would
  need the key/value segmentation to be right to be lossless; text with holes cannot be wrong. Queries (coverage) scan the
  text (`scan.rs`: groups labelled by the key before them, else their quoted name; a key and the numbers after it).
- Claim rule: a key goes to the core only if its value, written back from the core, reads as the same `f32` (`atof`) as the
  original; this is checked at import, a field that fails stays in the namespace (reported). Across files (`common`,
  `<surface>`, `r_<surface>`, `setups/d_<surface>`) a field has one core value: non-layered fields claim the sites equal to
  it and leave a differing site verbatim (82 keys in 42 cars); layered fields (brakes, default-setup springs, dampers, roll
  bars, bump stops, brake pressure) take the common file's value (else tarmac's) as `base` and a surface's different value
  as an override (1672 overrides in 42 cars, about 40 per car: gravel and snow setups, tarmac brakes).
- Writer: namespace text, holes filled by the inverse conversion, numbers as the shortest decimal with the same `f32`.
  Textual differences from the original: number text (`1395.0` -> `1395`, `+0.300` -> `0.3`) and the white space inside a
  claimed value; nothing else. Of 504 files in 42 packs 194 are byte-identical, the others identical token for token
  (numbers equal as `f32`); test `every_rsf_pack_round_trips` (`RBR_RSF`).
- Derived views (recomputed on import, ignored on export, `Derived` provenance): `wheelbase` (|front - rear `vecDriveAxleJointPos_VF` y| of
  the left wheels), `driveline.layout` (low nibble of `Features_NGP`: 3/4 FWD, 5 RWD, 1/6/7 AWD), `gear_ratios`,
  `reverse_ratio` (the default tarmac setup's `GearIdN` rows of `GearListNNGear/Pinion`, gear over pinion, as the game's
  `gear_ratio`), `final_drive` (final row's ratio times the drop gear row's inverse: all 42 packs give 3.5-7.5 this way and
  0.1-0.3 the other; not checked against the drive line's own use).

Mapping (core <- NGP key(s), conversion; sites in `slots.rs`; NGP frame `[x, y, z]` -> ISO `[-y, x, z]`):

| Core | NGP key(s) | Conversion |
| --- | --- | --- |
| `mass` | `InverseMass` (CAR_ROOT; also `CarOptions`) | 1/x |
| `inertia` [roll, pitch, yaw] | `vecLocalInverseInertiaDiagonal` | [1/y, 1/x, 1/z] |
| `cg` | `vecCenterOfGravity` (CAR_BODY; `CarOptions`) | frame |
| `aero.frontal_area`, `drag_coefficient` | `FrontArea`, `DragCoefficient` | as is |
| `aero.downforce` (at 150 km/h) | `FrontDownforce_NGP`, `RearDownforce_NGP` | as is, speed 150/3.6 |
| `tyre_radius` | `EffWheelRadius` | as is |
| `steering.road_wheel_lock_rad`, `rack_travel_per_turn` | `MaxSteeringLock` (also the default setups'), `SteeringRackRatio` | as is |
| `engine.torque` (rpm, N·m, 16 knots) | `Tq_NN_RPM_NGP`, `Tq_NN_NGP` x `MaxTorque_NGP` (r_) | shape x peak; back: peak = largest knot (claimed only if the shape peaks at 1) |
| `engine.idle_rpm`, `rev_limit_rpm`, `inertia` | `IdleRPM_NGP` (r_), `RPMLimit`, `EngineInertia` | as is |
| `driveline.efficiency`, `gearbox_inertia` | `DriveTrainLoss_NGP` (r_), `GearBoxInertiaIn/Out` | 1 - x/100; as is |
| `brakes.pad_friction` | `MidBrakeTempCOF_NGP` | as is (the pad's friction at working temperature, as the AC adapter used it) |
| `brakes.wheels[w].effective_radius`, `piston_area` (layered) | `BrakeRadiusEff_W_NGP`, `BrakePistonArea_W_NGP` (common, `<surface>`) | as is |
| `brakes.max_pressure` [front, rear] (layered) | `MaxBrakePressureFront/Rear` (setups) | as is; `Brakes::max_torque` = mu x p x area x radius |
| `corners[w].unsprung_mass` | `InverseMass` of the wheel block | 1/x |
| `corners[w].spring_rate`, `bump_damping`, `rebound_damping`, `fast_bump_damping`, `fast_bump_threshold` (layered) | `SpringStiffness`, `DampingBump`, `DampingRebound`, `DampingBumpHighSpeed`, `BumpHighSpeedBreak` (setups) | as is; units as the AC adapter's (N/m, N s/m, m/s) |
| `axles[a].anti_roll_bar`, `bump_stop_rate`, `fast_rebound_damping`, `fast_rebound_threshold` (layered) | `{Front,Rear}RollBarStiffness`, `BumpStopStiffness{..}_NGP`, `HighSpeedDampingRebound{..}_NGP`, `HighSpeedBreakRebound{..}_NGP` | as is |

Core fields written back: 60 (59 slots, one per core value or per-wheel/axle value, plus the torque curve, 16 + 16 + 1 keys); derived views: 5. Left in the namespace
as candidates: spring/damper free lengths and helper springs (the strut fit's own, not a wheel rate), `EngineMass_NGP` (the
AC adapter found it a thermal mass, 20 kg per litre), `CylinderVolume_NGP` (a quarter of the displacement), track and
wheel hardpoints (`vec*_VF`, `Strut*`: NGP's strut fit, not the wheel centre), differentials (`Features_NGP` packs types
and `*Diff*`/`*SpeedMap*` tables), brake thermals and the `*COF` temperature tables, tyre keys (`Carcass*`, `Tread*`,
`HubOffset_NGP`: the tyre is NGP's own model), body parts (doors, bonnet), `r_` option ranges (`*Min/Max/Step`), shift points,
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
Not verified: drives on gravel or snow, other stages, packs of the added-cars folder beyond those seven.
