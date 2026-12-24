# Suspension model (ours, design plan; experimental, not started)

The AC car import (`rbr-ac-cars`, `notes/ac-cars.md`) was removed 2026-12-24 (`status.md`); where this note names either,
read them at `bb100ad02`.

A plan for ReRBR's own suspension: Assetto Corsa cars (strut, double wishbone, multilink, live axle, COSMIC) drive
on their own linkage instead of an NGP strut fitted to it, and NGP's cars fit the same system. The faithful path stays
bit-exact: the model runs only in an experimental profile, as the engine and tyre models do (`models.rs`). rustyAC
(`~/Projects/rustyAC`, a port of AC 1.16) is a reference only (user decision, `status.md`): its behaviour is described
here in our words with `file:function` citations (paths under `crates/rustyac-physics/src/car/` unless said), none of
its code is used. Probes ran in `/tmp` (2026-12-09) and are gone; their results are summarised below.

Status (2026-12-10): the route is [physical-car.md](physical-car.md), the suspension built in `rerbr-car-physics` from
the core, not swapped into NGP's step under `experimental`. Sections 1-2 (AC, NGP), 5 (spec fields) and 6 (validation)
stay as input for that work's suspension round; 3-4 and 7 (the seam, options, phases), 8 (overlay) and the decisions
are superseded.

## 1. What AC models

Common to all kinds (`suspension.rs`; `docs/port/suspensions.md` §2):

- `suspensions.ini [FRONT]/[REAR] TYPE` = `DWB`, `STRUT`, `AXLE` (rear only) or `ML`; CSP adds `COSMIC`. Points are
  given for one side relative to the wheel centre at the design pose (wheel at `±TRACK/2`, `BASEY`, axle at
  `(1-CG_LOCATION)·WHEELBASE` ahead / `CG_LOCATION·WHEELBASE` behind the CoG) and mirrored; `RIM_OFFSET` shifts every
  x for `VERSION > 1` (`VanillaDwb::load_ini`).
- Links are ODE ball "distance" joints: each rod's length is fixed at creation from its two anchors at the design pose
  (`body.rs` `create_distance_joint`). The links only make geometry; springs, dampers, packers, bump stops are explicit
  forces each step.
- At the design pose the hub's rotation is the body's: geometric camber and toe are 0 there. `STATIC_CAMBER` is a
  rotation about the hub's z multiplied onto the hub matrix the tyre uses (`get_hub_world_matrix`), not geometry.
  `TOE_OUT` shifts the track rod's body anchor (geometry).
- Tyre forces act on the hub body at the contact point; they reach the car body only through the joint constraint
  forces, so jacking, anti-dive and anti-squat come out of the link geometry. Drive-torque reaction goes to the body
  (`suspension.rs` around l.834-850).
- Hubs have no collision shape (`chassis.rs` near l.3290).

| Kind | Bodies | Constraints | DOF | Spring and damper line |
| --- | --- | --- | --- | --- |
| DWB (`VanillaDwb`) | hub: `HUB_MASS` (20 kg if <= 0), inertia of a fixed 0.2×0.6×0.6 m box | 5 rods: upper front/rear → `WBTYRE_TOP`, lower front/rear → `WBTYRE_BOTTOM`, `WBCAR_STEER` → `WBTYRE_STEER`; ERP 0.3, CFM 1e-7, `[RIGIDITY]` read and dropped (`new`, `attach`) | 1 (travel) | vertical: hub centre along body up, reaction at the design point; so wheel rates, no motion ratio (`step`) |
| STRUT (`VanillaStrut`) | hub 80 % and strut body 20 % of `HUB_MASS` | lower front/rear rods, the steer rod, a slider strut↔hub along `STRUT_CAR`→`STRUT_TYRE`, a ball car↔strut at `STRUT_CAR` (`attach`) | 1 | along the strut line: `SPRING_RATE` is a spring rate, the strut angle gives a real motion ratio; travel = design strut length + `ROD_LENGTH` − current length (`step`). Damper speed sign is opposite to the other kinds (`DAMP_BUMP` acts in extension; `docs/port/suspensions.md` §2.1) |
| AXLE (`VanillaAxle`) | one beam `Car::rigidAxle`, `[REAR] HUB_MASS`, box (track, 0.2, 0.5) | `[AXLE] LINK_COUNT` rods `J<i>_CAR`→`J<i>_AXLE` (4 on every Kunos car); no Panhard or Watts element, lateral location from the links plus an optional lateral leaf rate `LEAF_SPRING_LAT_K` (VERSION ≥ 3) (`new`, l.334-342) | 2 (heave, roll) + what the links leave | springs from seats at `ATTACH_REL_POS`·half-track (VERSION ≥ 4, default 1) to a body point 0.2 m above, push only; damper speed at the wheel, force at the seat; bump stops fixed 500 kN/m; no packer; wheel pose = beam ± half-track: no camber or toe of its own, no steering (`get_hub_world_matrix`, `step`) |
| ML (`VanillaMultilink`) | hub, `HUB_MASS` (no fallback), same box | 5 free rods `JOINT0..4_CAR`→`_TYRE`, rod 4 steers (`load_ini`) | 1 | as DWB (vertical, wheel rate), spring may pull, no bump stops, no damper fallbacks; no stock car uses it (`docs/port/suspensions.md` §7.2) |
| COSMIC (CSP) | named bodies + a wheel body | ball, distance, hinge, slider, rack, steering joint with motor, compliant "wishbone" bushings | per car | spring LUTs, coil-overs (install rate, preload, helper, bump-stop LUT), torsion bars, LUT dampers with hysteresis, ARB with motion ratio; CSP also runs eight virtual K&C tests. Not ported by rustyAC (`chassis.rs` refuses it); documented from the CSP binary only (`docs/csp/physics_tyres_suspension.md` §2.4-2.7, rated XL) |

- Steer axis: DWB through `WBTYRE_TOP`/`WBTYRE_BOTTOM` (`get_steer_basis`), strut top mount → strut foot, ML the hub
  ends of rods 0 and 2. Caster and KPI come from those points.
- Spring: F = (k + k_prog·x)·x with x = (hub height − design height) + `ROD_LENGTH`: `ROD_LENGTH` is a preload / ride
  height offset in metres. DWB and strut push only, ML either sign (`suspension.rs`, `suspension_ml.rs`,
  `suspension_strut.rs` `step`).
- Packer: beyond `PACKER_RANGE` (≠ 0) adds (d·`BUMP_STOP_PROGRESSIVE` + `BUMP_STOP_RATE`)·d (strut, ML: no
  progressive term).
- Bump stops (DWB): on the height without `ROD_LENGTH`; up when dy > `BUMPSTOP_UP`, down when dy < −`BUMPSTOP_DN`; rate
  `BUMP_STOP_RATE` (0 → 500 kN/m) plus progressive; only when k ≠ 0. Strut and axle: always 500 kN/m.
- Damper (`Damper::get_force`): bilinear, slow rate below the threshold, fast rate above, per direction; loader
  fallbacks fast rate 0 → slow, threshold 0 → 0.2 m/s (`Damper::load`; ML skips them). DWB speed = hub velocity minus
  the body's at the design point, along body up.
- Heave spring (`heave_spring.rs` `step`): only when all four corners are DWB; acts on the mean height of an axle's two
  hubs, with its own rod length, bump stops (500 kN/m) and damper; may pull.
- Anti-roll bar (`antiroll_bar.rs` `step`): F = k·(y_R − y_L) on the hub heights in body coordinates, ± along body up at
  each hub and the opposite on the body; no geometry or motion ratio; `[ARB] FRONT/REAR` N/m; k ≤ 0 is off;
  `ctrl_arb_*.ini` controllers may set k per step (`chassis.rs` l.2246-2255).
- Steering (`chassis.rs` l.2080, l.2216-2230): signal (deg) = `STEER_LOCK`·input/`STEER_RATIO`; rack offset =
  −signal·`LINEAR_STEER_ROD_RATIO` (m/deg, fallback 0.003, condition unverified), applied to both fronts' steer-rod body
  anchor along body x (`set_steer_length_offset`). No angle is enforced: lock, Ackermann and bump steer are pure rod
  geometry; a negative `STEER_RATIO` (19 cars) flips the arm side. The rods move in the step's item 9 and the tyres see
  it next step. Rear steer from `ctrl_4ws.ini`. FFB torque is the tyre forces' moment about the steer axis.
- Setup (`setup.rs` `init`, `SetupManager::step`): each item writes multiplier × value into one float late in each
  step: springs (×1000 N/mm), progressive, bump-stop rate, the four damper rates, `ROD_LENGTH` (0.1 mm), `PACKER_RANGE`
  (mm), `CAMBER` (0.1°: the static rotation, not geometry), `TOE_OUT` (1e-5 m of rod anchor shift: geometry), ARB
  (N/m or N/mm). Ride height comes only from rod length and packers. Ranges are per car (`setup.ini` MIN/MAX/STEP).
- Step (`chassis.rs` `step_car_late`, `step_core`): brakes, EDL, suspension forces, tyres, heave springs, aero,
  steering rods, drivetrain, ARBs, setup, then collisions and one `dWorldStep(0.003)` (333 Hz, no sub-steps), an f32
  ODE 0.13.1 big-matrix solver; joints go to ERP 0.9 below 1 m/s on the first car (`chassis.rs` l.1997-2015).
- Car collision (`colliders.rs`): floor boxes from `colliders.ini` against the track (upward contacts only), and
  `collider.kn5` against walls, cars and objects (and the track when the car is on its side or roof).

### Kinds in the user's install (2026-12-09, `rbr-ac-cars inspect` over 434 folders)

- All cars, front/rear: DWB/DWB 230, STRUT/DWB 126, STRUT/STRUT 41, COSMIC/COSMIC 14, STRUT/AXLE 13, DWB/AXLE 4,
  STRUT/ML 3 (the three TCR cars), DWB/STRUT 1, unreadable 2.
- Folder names with rally, gravel, wrc, s4, gc8 or rgt (27): STRUT/STRUT 15, STRUT/DWB 7 (Escort Mk II, E30, Xsara,
  106, Fiesta Rally3), DWB/DWB 4 (Delta S4 ×3, Alpine A110 RGT), COSMIC 1 (`hsrc_subaru_gc8`); the Evos are STRUT/DWB.
  Live axles: `ks_ford_escort_mk1` and the AE86 family, Golf Mk1, Transit, Skyline R31.
- The six test cars: Celica ST185 gravel STRUT/STRUT; E30 gravel STRUT/DWB (the rear "DWB" is a semi-trailing arm:
  upper and lower arms share their pivots and the track rod spans them, pivot axis 13° off lateral; the strut fit refuses
  it: "the lower arm's pivots are not along the car", so the pack keeps the reference's rear); Yaris WRC STRUT/STRUT;
  Delta S4 gravel DWB/DWB; Escort Mk II rally STRUT/DWB (the real car's live axle is modelled as DWB by its author);
  Escort Mk1 STRUT/AXLE.

## 2. What NGP models (our port)

The wheel is not a free body: each corner is **one coordinate**, the strut travel (wheel `+0x5bc`, `STRUT_LENGTH`, the
strut's extension: larger is droop), with a velocity (`slot::strut_velocity`), integrated inside the wheel step.

- Pose (`wheel/refresh.rs` stages, sequence `wheel/layout/refresh_pose.rs` `refresh`, NGP's `M3B900`): pure in
  (travel, steer target, the wheel def's keys, damage): lower wishbone about `vecJointMount`/`vecJointAxis` with
  `WishboneLength`, strut from the (deformed) top mount, steering rod closing about the strut axis from
  `vecSteeringMount` moved along `vecSteeringAxis` by the car's steer target (`car_body/controls.rs`: slew ·
  `MaxSteeringLock` · `SteeringRackRatio`, metres of rack). Writes the hub position, orientation, axle,
  `NEG_KNUCKLE_Z` (the strut axis, negated), `strut_dir`, `inv_arm`, `inv_rack` (the steering lever), tip, rod mount,
  drive-axle direction. Camber from `WheelAxisInclination` (the axle turned in the knuckle's x-z plane). Frames and
  keys: `ac-cars.md` "Suspension geometry".
- Force law (`spring_damper::step`, NGP's wrapper 0x10059f70): spring `rate·(free − (travel − helper_min))`, a helper
  spring in series while its span holds; bilinear damper with high-speed break per direction and a hold counter; droop
  stop (600 kN/m) and bump rubber with damping (×0.3 one way), NGP's progressive bump rubber and rebound fade
  (`spring_damper/bump_stop.rs`), damper heat and fade (`FadeState`). Returns spring+stop force, the breakpoint offset
  and a damping coefficient.
- Roll bars (`car_body/roll_bars.rs`, from `car_body/controls.rs` each car step): force = −k·(travel_1 − travel_2) on the
  travels each wheel stored last step (`set_roll_bar_cell`, travel minus the top-mount deform), read by the wheel step
  (`roll_bar_force`): one step of lag, along the strut.
- Integration (`wheel/layout/step.rs` `spring_and_slip`): t = roll bar + spring/stop + breakpoint + (tyre force ·
  knuckle axis); v' = (v + m⁻¹·t·dt)/(1 + m⁻¹·c·dt) (damping implicit; m⁻¹ the def's inverse mass), clamped to ±100 m/s;
  travel += v'·dt; the travel is clamped to [bump stop − 0.05, droop stop + 0.02] at the step's start.
- What the body gets: the tyre force without its knuckle-axis part, plus the strut force s = (knuckle part − m·a) along
  the knuckle axis, at the hub, with the tyre torque, the drive axle term (−0.7·`axle_term` about the axle) and the spin
  cross; summed in the wheel's `CAR_FORCE`/`CAR_SCRATCH` and handed to the car by `E43Vf5C` at the next substep's start
  (`wheel/layout/wheel_calls.rs` `forward_to_car_and_clear`; order `physics.md` "Step": all S5C, then S6C+S58 per
  node). Steered wheels add `strut_dir·(arm × force + torque)·inv_arm·inv_rack` to the FFB sum.
- Contact: the ground probe and the tyre step use the refreshed hub position, axle and wheel frame; the hub velocity
  is the body's at the hub plus `knuckle·v` (`ground_contact`).

Agreement and difference with AC:

| | AC | NGP |
| --- | --- | --- |
| Kinematics | the real linkage, any kind | a strut only; other kinds fitted (`geometry.rs`) |
| Force path | constraint forces: consistent with the wheel's real path (virtual work) | the tyre force split along the **strut axis**, while the hub moves along the linkage's path |
| Spring line | wheel (DWB, ML), strut (STRUT), seat (AXLE) | strut |
| Bump stops, packers | per kind, see above | droop stop + bump rubber in strut travel |
| ARB | hub height difference, wheel N/m | strut travel difference, one step late |
| Damper | bilinear, no fade | bilinear with hold, heat fade |
| Camber setup | static rotation | `WheelAxisInclination` (also a rotation in the knuckle) |
| Rate | 333 Hz, ODE (soft constraints) | 143 Hz (`MaxTimeStep` 0.007), one coordinate per corner |

The force-path difference is measured on the fitted keys (probe: finite difference of `geometry::pose`'s wheel centre
against its knuckle z): real struts' path is 5-15° off the strut axis (Celica, Yaris, ±50 mm), so NGP's jacking arm
is the strut's lean (lateral/vertical 0.10-0.17) where the linkage's path has −0.02 to +0.13. A double wishbone's
equivalent strut is far worse: the Delta S4's axis is 36-54° off the path (front lateral/vertical −0.90, rear −1.20;
the path's −0.05 / −0.11), so a lateral tyre force loads the spring with ~0.6-0.8 of itself. Inferred, not driven:
this alone can explain odd handling of converted DWB cars (582 of 784 axles).

## 3. The seam: how cleanly NGP's strut can be replaced

Call sites (all in the wheel's own step, player car, typed state held):

| What | Where | In | Out | Read by |
| --- | --- | --- | --- | --- |
| Pose | `rbr-step/src/wheel/step.rs` `refresh_in` → `wheel/layout/refresh_pose.rs` `refresh` → `wheel/refresh.rs` | travel, steer target, damage (deformed top mount, wobbled axle, steering word), wheel def | hub position, orientation, axle, `NEG_KNUCKLE_Z`, `strut_dir`, `inv_arm`, `inv_rack`, tip, drive-axle dir | wheel step (probe, tyre, force split, FFB), renderer through `rbr_step::read` |
| Callers of the pose | `wheel_step` (each step), `update_strut` (`M3D030`: reset at rest travel), `Finish::refresh` (`Vf28`) | | | |
| Force law | `StepCalls::spring_step` → `rbr-step/src/spring_damper.rs` `spring` → `spring_damper::strut::step` | `StepInput {travel, coordinate, velocity}` | `StepOutput {spring_stop_force, breakpoint_offset, damping_coefficient}` | `spring_and_slip` |
| Roll bars | `StepCalls::roll_bar_force` / `set_roll_bar_cell`; `car_body::roll_bars::update_roll_bars` | travels | force per wheel | `spring_and_slip` |
| Travel limits | `wheel_step` head: the strut def's `InnerBumpRubberPos` − 0.05, `OuterBumpRubberPos` + 0.02 | | | |
| Integration, body force | `spring_and_slip` (bit-exact port, shared with damage, FFB, drive pair, roll-bar cell) | | | car via `E43Vf5C` |

Verdict, by part:

- **Independent corners (strut, DWB, ML, semi-trailing): clean seam.** Pose and force law are already pure functions
  with value interfaces, as the tyre's was (`models.rs` `with_tyre`). If our pose writes `NEG_KNUCKLE_Z` as the unit
  direction of the contact point's path and the travel coordinate is the arc length along it, NGP's integrator in
  `spring_and_slip` becomes a consistent one-coordinate reduced model unchanged: the hub velocity, the force split and
  the body's reaction all use that one direction. Our model then supplies: pose (table), force law (spring and damper
  along their own line through the motion ratio, packers, bump stops), roll bar force, the travel limits and the
  inverse mass. `strut_dir`/`inv_arm`/`inv_rack` become the steer axis and the rack lever from the table, so FFB keeps
  working. Hooks: `Models::suspension` (as `tyre`), consulted in `refresh_in`, `Step::spring_step`,
  `Step::roll_bar_force` and the travel clamp; `None` runs NGP's code untouched.
- **Live axle, heave springs: need a new seam.** Two corners share coordinates; the wheel step integrates each corner
  alone. The axle's integration has to run once both its wheels' tyre forces are known: a car-level pass after the
  axle's last wheel step (or at its `E43Vf5C` forward), with the wheel step's own integration skipped for those
  corners. That pass is ours (a small copy of `spring_and_slip`'s tail for the axle corners: force to the body, roll-bar
  cell, travel store); NGP's corners keep theirs. Wheel step order within the car (LF, RF, LB, RB) is assumed, not
  checked.
- Not needed: our own copy of the whole step. Unverified: whether the boot pose (`update_strut` at load) needs the
  model before the first step (it does if the rest travel differs; the hook covers it).

## 4. Options

| | (a) K&C tables, reduced coordinates | (b) constrained multibody hubs (AC-like) | (c) NGP strut, better fit |
| --- | --- | --- | --- |
| Kinematics | exact for any rod linkage (tabulated from our own solver) | exact | strut-exact; DWB p90 1.6° camber / 1.3° toe over ±80 mm; semi-trailing and multilink refused |
| Force path | consistent (path Jacobian), jacking and anti-geometry from the linkage | consistent | strut axis (§2): wrong for DWB fits |
| Compliance | later: compliance tables (deg/kN, mm/kN) | bushings natural | none |
| Cost | M (solver exists: `rbr-ac-cars/src/linkage.rs`) | XL: a constraint solver, hubs as new bodies integrated with the car body (the original's rigid-body code), our own step | S, but its ceiling is reached |
| Determinism | f64 tables built at load, f32 at the interface, `libm` | a new LCP to keep deterministic | as now |
| Perf | one 2-D lookup per corner per step | 5-6 bodies, ~25 rows per car per step | as now |
| Fit with the step | the two value seams of §3 | needs our own car step | none needed |

**Recommended: (a).** It reproduces AC's kinematics exactly (§6: our `linkage::solve` against rustyAC's ODE agree to
0.01-0.03° and < 0.5 mm), keeps NGP's integrator and step order, and NGP's own strut is the special case whose table is
its refresh. What (a) leaves out against AC: the hub's rotational inertia coupling (small), ODE's soft constraint
compliance (CFM 1e-7, negligible), the 333 Hz rate.

Table, per corner, built at load from the spec:

- Axes: wheel travel z (contact point height relative to the body, −0.15..+0.15 m, 2 mm) × rack offset r (lock to
  lock, 41 points); rears 1-D. Cubic Hermite in z, linear in r (deterministic, monotone where the data is).
- Entries: wheel centre (3), wheel rotation (axle and steer axis), contact point path dP/dz (the force direction), the
  hub's rotation per z (∂θ/∂z: brake-torque anti-dive and drive anti-squat through the upright's pitch, outboard
  brakes), spring and damper lengths and their motion ratios dL/dz, the steer axis and ∂(wheel angle)/∂r (FFB lever).
- Static camber and toe as offsets (AC's static camber rotation; toe as a rack-end shift), damage as offsets (top-mount
  deform → camber, steering damage → rod length), so the tables stay damage-free.
- Roll and pitch centres are not inputs: they come from dP/dz of the two sides; the dev tool reports them.

Live axle (Escort Mk1, AE86 family):

- Coordinates heave h and roll φ of the beam (plus nothing else: links that over-constrain are solved in the table
  build, the axle's pitch and lateral shift become functions of (h, φ)). Mass m_a, roll inertia I_a (AC's box:
  m(w² + h²)/12).
- Lateral location: links (AC's 4-link geometry), Panhard (arc: lateral shift and roll steer per h), Watts (straight
  line), leaf (lateral rate, as AC's `LEAF_SPRING_LAT_K`); a table over (h, φ) of each wheel's pose and path Jacobians
  ∂P/∂h, ∂P/∂φ.
- Springs and dampers at their seats (AC: `ATTACH_REL_POS`·half-track, so the roll stiffness ∝ the seat spacing²),
  bump stops per seat, ARB on φ.
- Driveshaft torque reaction: the pinion torque T reacts between beam and body about the car's x axis (AC:
  `TORQUE_REACTION`·gearbox torque twists the body about roll and the axle the other way): Q_φ −= T, body roll += T.
  Wind-up (axle pitch under drive and brake torque) reacts through the links: anti-squat from the link Jacobian.
- Integration: generalised forces Q = Σ_i Jᵢᵀ Fᵢ over both wheels' tyre forces, 2×2 mass matrix, damping implicit as
  NGP's; the body gets each wheel's force minus the beam's inertial share, in the car-level pass (§3).

## 5. CarSpec additions (version 2; SI, the spec's frame: x forward, y left, z up, origin on the ground under the rear axle)

- `SuspensionKind`: add `multi_link`, `semi_trailing` (informational; the linkage decides), keep `other` for COSMIC.
- `Axle.linkage` (replaces `hardpoints`, v1 read and converted): `Rods { rods: Vec<Rod>, steer_rod: Option<usize> }`
  with `Rod { chassis: Point, upright: Point }` (DWB, ML, semi-trailing as 5 rods), `Strut { lower: [Rod; 2], strut:
  {top, bottom}, track_rod: Rod }`, `Beam { links: Vec<Rod>, lateral: Links | Panhard {chassis, axle} | Watts {..} |
  Leaf {rate}, seats: [Point; 2] }`. Points at the design pose for the left wheel (beam: both sides).
- `Axle.spring`: `{ rate (N/m), progressive (N/m²), line: Wheel | Between {chassis, upright}, preload_offset (m: AC
  `ROD_LENGTH`'s meaning, the travel from the design pose at which the force is zero) }`; `helper: Option<{rate, gap}>`.
- `Axle.damper`: today's slow/fast fields plus `line` (as the spring).
- `Axle.packer_range: Option<f64>` (m of travel from the design pose); `Axle.bump_stops: { up, down (m from the design
  pose), rate, progressive }`.
- `Axle.anti_roll_bar` stays N/m at the wheel (AC's meaning); add `heave: Option<{rate, progressive, preload_offset,
  damping}>`.
- `Steering.rack_per_degree` (m of rack per steering-wheel degree, AC `LINEAR_STEER_ROD_RATIO`), rack axis along y.
- `Axle.compliance: Option<..>` reserved (bushings, steer compliance), empty for vanilla AC.
- Fix: `spring_rate`'s doc says "at the wheel", but `spec.rs` copies AC's `SPRING_RATE`, which is along the strut for
  `STRUT` axles (rustyAC `suspension_strut.rs` `step`); `line` resolves it.
- AC converter (`spec.rs` `to_spec`): rods straight from `suspensions.ini` (the reader already has them for DWB/strut;
  add ML's `JOINT0..4`, AXLE's `J<i>` and `ATTACH_REL_POS`, `LEAF_SPRING_LAT_K`, `TORQUE_REACTION`); `ROD_LENGTH`,
  `PACKER_RANGE`, `BUMPSTOP_UP/DN`, progressive rates, `LINEAR_STEER_ROD_RATIO`, `[HEAVE_*]`. COSMIC stays `other`.
- NGP packs into the same spec: `geometry::from_pack` already reads a pack's wheel keys; the NGP strut is a `Strut`
  linkage (lower rods from `vecJointMount` ± the joint axis to the tip, strut top = top mount, the knuckle axis,
  track rod = steering mount → rod mount), exact by construction; spring along the strut with `SpringLength` →
  `preload_offset`, helper spring, bump rubber and droop stop mapped from strut travel through the table's motion
  ratio; `RollBarStiffness` × MR² to the wheel; NGP's damper fade has no field (dropped, or an NGP-only option).

## 6. Validation

Kinematics (done for evidence, 2026-12-09): rustyAC's car built from `data.acd`, body pinned, hubs driven to heights,
only the ODE world step (no springs, tyres or ARB), against our `linkage::solve` and the current strut fit
(`geometry::pose`). Camber change from rest, degrees; track mm:

| Car, corner | travel mm | rustyAC | `linkage::solve` | strut fit |
| --- | --- | --- | --- | --- |
| Escort Mk1 front (strut) | −50 / −25 / +25 / +50 | +1.24 / +0.54 / −0.36 / −0.51 | +1.23 / +0.54 / −0.36 / −0.51 | same as linkage |
| | track | 1368.6 / 1370.2 / 1362.0 / 1352.2 | 1368.4 / 1370.1 / 1362.2 / 1352.5 | same |
| Celica front (strut) | camber | +1.00 / +0.42 / −0.23 / −0.25 | +0.99 / +0.42 / −0.24 / −0.27 | same |
| Celica rear (strut) | camber | +1.03 / +0.45 / −0.31 / −0.45 | +1.03 / +0.45 / −0.31 / −0.46 | same |
| | toe-in change | −0.70 / −0.23 / 0.00 / −0.20 | −0.73 / −0.24 / +0.02 / −0.17 | same |

- rustyAC's hubs settle 0.5-0.6 mm off target (its PD hold), which accounts for the 0.01-0.03° left.
- Steering at full lock (rustyAC): Escort Mk1 inner 37.6°, outer 32.3° (Ackermann), inner camber +9.9°; Celica
  37.5° / 38.4° (parallel to slight anti-Ackermann), +5.1°. Ours not yet compared (the spec lacks the rack ratio).
- Strut fit against `linkage::solve` (±50 mm, largest difference): struts exact (Celica, Yaris, Escort Mk1; E30 front
  0.01° camber, 0.04° toe; Escort Mk II front 0.19° camber at +50); DWB approximated: Delta S4 front 0.32° camber,
  0.36° toe, rear 0.28° / 0.15°; Escort Mk II rear 0.26° / 0.21°; E30 rear refused (semi-trailing). AC's rear toe of
  the S4 is 0 throughout, the fit's +0.06 to +0.15.

Dev tool (phase 1): `rbr-ac-cars kc CAR [--from-pack PACK]` prints, per corner, the table's camber, toe, track, wheel
centre, path direction, roll and pitch centre height vs travel and vs rack, as CSV; the rustyAC probe stays outside
the repo (a reference run, its CSV compared by a script under `scripts/`, no AC data committed). Tolerances against
rustyAC: camber and toe 0.05°, track and wheel centre 1 mm over ±80 mm, wheel angle at full lock 0.2°, roll centre
height 5 mm; NGP packs through `from_pack`: the table equals NGP's refresh (`geometry::pose`) to 1e-6.

Driving (headless autopilot and the map 85 circle, `--circle`; release build; NGP car on the model vs NGP, AC cars on the
model vs on the strut fit):

- Static: ride height and wheel loads at rest equal the spec's design pose (±2 mm, ±1 %); drop from 0.3 m settles
  without growth (energy).
- Steady circle (40 m): steering angle vs lateral acceleration (understeer gradient), roll gradient (deg/g), wheel
  loads per corner, body slip; jacking (body height change at 0.8 g).
- Step steer at 20 m/s: yaw-rate rise time and overshoot, roll overshoot.
- Braking from 100 km/h: pitch per g (dive), stopping distance, front/rear load; acceleration 0-100 (squat), 504 flat
  out (time and peak vs today's table in `ac-cars.md`).
- A rough gravel stage: no NaN, travel within the stops, bump-stop hits per km.
- Targets: an NGP car on its own table within 5 % of NGP on roll gradient, understeer gradient and 0-100 (the force
  path differs by design); AC cars: no target number exists beyond rustyAC (whole-car runs need acs.exe for its oracle,
  `tools/car_oracle`); compare roll gradient with AC's springs and ARB by hand calculation (±10 %).

## 7. Phases

| Phase | Work | Done when | Size |
| --- | --- | --- | --- |
| 0 | This note; rustyAC probe kept outside the repo | user decisions below | S |
| 1 | `crates/rbr-suspension` (pure): generalise `linkage::solve` to N rods (ML, semi-trailing), table build and lookup; spec v2 fields; AC reader fills them; `kc` tool | the six cars' tables within §6 tolerances of rustyAC; NGP packs' tables equal NGP's pose; `scripts/rust-check.sh` PASS | M |
| 2 | The seam: `Models::suspension`, hooks in `refresh_in`, `spring_step`, `roll_bar_force`, travel clamp; NGP-equivalent model (knuckle axis, NGP's force law) as the first implementation | `scripts/gate.sh` PASS with the model unset (faithful path untouched); NGP car with the NGP-equivalent model tracks NGP on drive2 (position within 0.1 m for 10 s, unverified target) | M |
| 3 | Our force path and laws: contact-path Jacobian, AC springs (wheel or strut line, progressive, preload), packers, bump stops, ARB on wheel travel, no fade; hidden profile `experimental-suspension` | the §6 driving checks on the five cars, no NaN on 504 and a gravel stage | M |
| 4 | Live axle: beam table over (h, φ), car-level pass, torque reaction | Escort Mk1 and one AE86 drive the checks; roll gradient matches the hand calculation | L |
| 5 | Setup: spec ranges for ride height (preload/packers), camber (static offset), toe (rack-end shift), springs, dampers, ARB; the launcher's setup on the model | a setup change moves only its field; ranges from `setup.ini` | S-M |
| 6 | NGP cars: every pack through `from_pack` on the model | all 42 packs drive the checks; differences from NGP listed | M |
| 7 (later) | Compliance tables; COSMIC reading (one rally car, GC8) | - | L |

Risks: stiff stops at 143 Hz (500 kN/m on a 50 kg hub, ω·dt ≈ 0.7: inside the implicit-damping integrator's range,
check with the drop test; sub-step the corner if not); NGP's tyre vertical behaviour was tuned with NGP's strut;
the shared bit-exact tail of the wheel step (every change behind `Option`, gate on each phase); the live axle's
wheel order assumption; FFB through `inv_arm`/`inv_rack` must keep its scale; the reference pack's other keys
(`ac-cars.md` "Car spec") still decide much of the drive.

Also, briefly:

- Collision hulls (`collider.kn5`, `colliders.ini` boxes): not suspension; a separate plan with the car's collision
  in `collision`/`car_body` (the packs' hull is the reference pack's today). Spec field later: `body.collision`.
- `setup.ini` ranges belong in the spec as adjustable ranges per field (min, max, step, SI), values in our setup
  files; NGP's option ranges are the adapter's (`ngp_adapter.rs`), not the spec's.

## 8. NGP cars with better data: a per-car overlay (opt-in)

The user wants to feel the model on NGP cars too. The example is the NGP Escort Mk II RS Grp4, whose live axle NGP
fakes with a strut. The model takes an NGP car's suspension from a local **overlay** instead of its pack, per axle.
The rest of the car stays the pack's.

- The NGP pack (`rsfdata/cars/Ford_Escort_Mk_II_RS_Grp4_ngp6`, `gravel.lsp`):
  - Rear `CAR_WHEEL_LB/RB`: `WishboneLength` 1.06 m with `vecJointMount_VF` x ∓0.45, so each rear wheel's arm pivots
    0.45 m past the centre line. This is a swing axle: camber follows each wheel's own travel (about 1/1.06 rad per m,
    inferred from the length; the joint axis was not read).
  - A real beam keeps both wheels square to each other: heave gives no camber, and roll gives the axle's tilt (track
    1.43 m).
  - Setup (`setups/d_gravel.lsp`): springs 23.2 kN/m on all four corners, no helper, rear bar 14 kN/m.
- **The AC mod cannot supply the axle.** `ford_escort_mk2_rally_spec` models its rear as DWB too (§1). Its front strut
  could replace the pack's front, but the pack's front is already a strut, so there is little to gain.
- Axle data sources:
  - `ks_ford_escort_mk1`'s `AXLE`: Kunos, 4 links, the same family of car. It would be mapped to the Mk II's rear track
    and wheel centres.
  - A hand-made beam: 4 links plus a Panhard rod, or leaf springs.
  - Recommended: the Mk1's linkage, labelled borrowed. Which locator the Grp 4 cars ran (Panhard, Watts or leaves) is
    unverified; the overlay records it.
- **What the overlay needs.** It is a partial `CarSpec` for one axle, in the spec's frame and SI units, in a local
  file keyed by the pack's folder name. It is not committed, because it is derived from AC data. Contents:
  - the `Beam` linkage (links, lateral locator, spring seats), the beam's mass, the torque reaction;
  - optionally the spring and damper lines;
  - which pack corners it replaces.
- **Fitting the overlay to the pack.** The beam's wheel centres are placed on the pack's wheel centres at its static
  travel (`geometry::from_pack`, `rest_travel`), using the pack's `ground_z`.
- **What the pack still supplies:** body mass, inertia and CoG, tyres, engine, driveline, brakes, aero, damage, the
  front corners (NGP's own code, unchanged), and the force-feedback lever. Per-axle rates come from the pack's setup
  (springs, dampers, bump rubber, bar) and are moved to the wheel through the old strut's motion ratio (§5), so the
  wheel rates are unchanged.
- **Setup and balance.** The car was tuned around the swing axle, so the balance will move.
  - Roll centre: the swing axle's comes from its 1.06 m arms; the beam's comes from the link and Panhard height. The
    roll stiffness distribution and the jacking change.
  - Rear camber: NGP's tyre gives 1.05 of its grip between −5 and −10° and 1.0 at 0° (`tyre::inclination`,
    `tyre-evidence.md`). The swing axle gains negative camber in bump; the beam stays square to the road, so rear grip in
    a corner may fall by up to about 5 % (inferred).
  - Driveshaft torque now lifts one rear wheel under power.
  - Setup items:
    - rear camber, toe and `WheelAxisInclination` mean nothing on a beam: shown locked;
    - ride height becomes the spring preload;
    - springs, dampers and the bar keep their meaning at the wheel.
  - Two overlay variants for the A/B:
    - **as is**: the pack's rates;
    - **balance-matched**: the rear bar rate solved so that the steady-circle roll gradient and the front/rear lateral
      load transfer equal the stock car's, a hand calculation from the tables. This shows the axle's own effect apart
      from the retune.
- **Smallest milestone for the A/B.**
  1. The §3 seam, per corner: the model replaces only the rear corners and the front runs NGP's code.
  2. The car-level axle pass.
  3. The beam table from the overlay.
  4. A switch: `rbr-standalone --suspension-overlay FILE` and a launcher Experimental toggle beside the tyre's.
  - Not needed: §7 phase 1's N-rod solver for every kind, phase 3's force laws for independent corners, setup editing.
  - Size: M (seam) + L (axle), about phases 2 and 4 pulled forward for one car.
  - Done when:
    - `scripts/gate.sh` passes with the overlay off;
    - the Escort Mk II drives stage 504 and a gravel stage with no NaN and the travel inside its stops;
    - the circle shows rear camber relative to the road ≈ the axle's tilt (0 in heave), with roll gradient and
      understeer gradient reported for stock, as is and balance-matched;
    - the user drives all three by hand.
- The same overlay works for any NGP car with a better source of one axle: an AC mod's DWB or strut through
  `linkage::solve`, or a hand-made beam.

## Decisions for the user

1. Model: K&C tables on NGP's integrator (a), recommended, over AC-like multibody (b) or a better strut fit (c).
2. Profile: a hidden `experimental-suspension` first, folded into `experimental` after the driving checks
   (recommended, as the brush tyre).
3. Spec v2 with a general rod list (recommended) or v1 hardpoints extended per kind.
4. How the run gets the spec: a `spec.json` written into the converted pack's folder and read at car load
   (recommended), or the table shipped instead.
5. Live axle now or after the independent corners (recommended: after, phase 4; one rally car needs it).
6. COSMIC: keep the reference geometry and defer (recommended; one rally car, GC8).
7. NGP's damper heat fade: dropped in our model for AC cars (AC has none); kept as an option for NGP cars?
8. NGP Escort Mk II overlay: the axle's source (recommended: `ks_ford_escort_mk1`'s links mapped to the Mk II, labelled
   borrowed; the AC Mk II mod's rear is DWB), the lateral locator (Panhard, Watts or leaves: unverified for Grp 4), and
   whether the A/B pulls the axle ahead of the independent-corner force laws (recommended: yes, as §8's milestone).
