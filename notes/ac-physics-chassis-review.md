# Our physical car's chassis against rustyAC's (research review, 2026-12-15)

Question: does rustyAC (a bit-exact port of AC 1.16, `~/Projects/rustyAC`, HEAD `e29dd8a0`) tell us whether our chassis
model is right? Method: a code-level read of both sides, subsystem by subsystem. Scope is the chassis (rigid body,
suspension, hub, steering, body contacts); powertrain and tyre are another review. rustyAC is GPL: this note
describes behaviour in our words with `file:function` cites (paths under `crates/rustyac-physics/src/car/` unless
stated) and copies nothing. Ours: `crates/rerbr-car-physics/src` (`car.rs`, `suspension.rs`, `kinematics.rs`,
`build.rs`), `crates/rerbr-contacts`, `crates/rbr-ffb/src/tyre_ffb.rs`. Background: `ac-physics-integration.md`,
`ac-physics-suspension.md`, `physical-car.md`.

**What AC can and cannot tell us.** AC is a reference for *structure* (what a simulator that drivers accept models
at all) and for *what it leaves out*. It is not a truth source: its numbers are Kunos's, its constants are tuned to
its tyre, and it is a circuit sim (no loose surface, no jumps). Where we differ by design (rally, NGP cars,
virtual-work load path) the verdict says so. Closeness tests so far compare us to NGP (`physical-car.md`), another
model; this review is the first look at a second, independent structure.

Verdicts: **ours better**, **AC better**, **equivalent**, **different by design**.

## 1. Rigid body and integration

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Bodies | Sprung body (mass = `TOTALMASS` minus the four hubs, plus ballast) + 4 hub bodies (strut cars +1 strut body each) + a fuel-tank body fixed to the body (`chassis.rs:calc_body_mass`, `update_body_mass`) | One body of the whole car's mass; wheels massless (`car.rs` header, `suspension.rs` header). `Corner.unsprung_mass` is built (`build.rs`) and never read | **AC better** (unsprung dynamics), see 2.4 |
| Inertia | Solid box of the sprung mass with the three `[BASIC] INERTIA` dimensions (`chassis.rs:new_in_core`, `body.rs:set_mass_box`); remade each second as fuel burns | The spec's principal moments of the whole car about the CG (`car.rs` fields `inertia`, `cg_iso`) | Different by design: ours is the measured/estimated whole-car figure, AC's a box. Ours is better where the spec has real moments; AC's split is consistent with its hubs |
| Integrator | ODE `dWorldStep` (big-matrix LCP, all joints and contacts solved together), 3 ms, f32 (`chassis.rs:step_core`, `rustyac-ode/step.rs`) | Semi-implicit Euler, forces at the current state then velocities then positions, 7 ms (`car.rs:step`, `support::STEP`) | Different by design (RBR's fixed 7 ms substep). Fine for the 1-3 Hz body modes; marginal for wheel hop (see 2.4) |
| Orientation update | First-order quaternion update from angular velocity then renormalise (`rustyac-ode/step.rs:step_body`) | Exact exponential map of the world angular velocity, normalised (`car.rs:step`) | **Ours better** (no first-order drift at 7 ms) |
| Gyroscopic term | Implicit (Lacoursière) torque added to the accumulator each step (`step.rs:gyroscopic_torque`) | Explicit omega x I omega in body axes (`car.rs:step`) | Equivalent at car rates (yaw/roll under 3 rad/s, inertia ratio under 10) |
| Joint error | Rods are soft constraints (ERP 0.3, CFM 1e-7; ERP 0.9 under 1 m/s on the first car; `chassis.rs:step_car_begin`) so geometry drifts slightly and absorbs error | Linkage solved to exact closure in a table at build | **Ours better** for determinism, no drift; AC gets bushing-like compliance for free but unintended |
| Sleeping | Under 0.5 m/s and 1 rad/s, no drive input, all wheels loaded, for 250 frames: velocities zeroed every step (`chassis.rs:step_car_controls`) | None; the tyres' sticking model holds the car and `Car::settle` places it | Different by design. A rest-creep or parked-on-a-slope check is worth one test (issue 10) |
| Gravity | 9.806 m/s2 (`body.rs:PhysicsCore::new`) | 9.80665 | Equivalent |

## 2. Suspension

### 2.1 How the tyre's force reaches the body

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Path | Tyre forces are applied on the **hub body** at the contact point; the hub is held by rods/slider; the body feels the rods' constraint forces (`suspension.rs:add_force_at_pos`, `vanilla_tyre.rs:add_ground_contact`). Jacking, anti-dive and anti-squat are emergent from rod geometry | Massless wheel on a one-coordinate path: element force reaches the contact by virtual work, `(N n + F_t) . J_c = F_element`, and the contact force goes whole to the body at the contact point (`suspension.rs:Probe::normal_load`, `car.rs:step` "Body forces") | Equivalent in the quasi-static limit: both are the exact principle of virtual work for a 1-DOF linkage. **Ours better** where it matters for us: the contact point's own path (`j_contact`, camber swing) gives the SAE roll centre; AC gets the same from its constraint solve only to the solver's tolerance |
| Brake and drive reaction | Drive torque reaction goes to the body (`suspension.rs:add_local_force_and_torque`); brake torque is a tyre-side torque on the hub, so the hub's pitch-up under brake torque (outboard brakes, anti-dive through the upright) is emergent | Wheel torques go through the driveline's spin integration only; no torque reaches the upright, so no anti-dive from the upright's rotation, only from the force at the contact point | Different. Our anti-dive/squat is the contact-force line only (`notes/ac-physics-suspension.md` §4 listed dtheta/dz for this and it was not built). Small for rear-drive pitch on rally cars; worth a look for brake dive (issue 8) |
| Driving the wheel off the ground | Ray cast from the hub; tyre carcass spring+damper load (`vanilla_tyre.rs:add_ground_contact`) | Ray cast, then the travel is solved so the centre stands one *loaded radius* off the plane (`suspension.rs:probe`, `car.rs:step` radius iteration) | Different by design (algebraic contact, see 2.4) |

### 2.2 Kinematics

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Types | DWB (5 rods), STRUT (rods + slider + ball), AXLE (rigid beam + links), ML (5 free rods) (`suspension.rs`, `suspension_strut.rs`, `suspension_axle.rs`, `suspension_ml.rs`); COSMIC refused | Table from hardpoints for MacPherson strut (`kinematics.rs:Kinematics::strut`), twist-beam arm about a pivot (`twist_beam`), else a straight vertical path (`straight`) | **AC better** in coverage: DWB/ML/live axle have a real linkage in AC and none in ours (they fall to `straight`) |
| Camber, toe, bump steer | Pure geometry, any pose, any steer (hub rotation is a rigid body); static camber is a rotation applied on top (`suspension.rs:get_hub_world_matrix`), toe is a rod-end shift | Strut: from the table (camber gain, bump steer, caster/KPI change with steer). Straight: none, the spin axis stays put with travel; toe as a fixed turn (`build.rs`) | Equal for strut cars with hardpoints; **AC better** for everything else. Measured for the Golf below |
| Steering | Steer signal (deg) times `LINEAR_STEER_ROD_RATIO` shifts both rod ends; Ackermann, lock and bump steer are rod geometry (`chassis.rs:step_car_late` item 10, `set_steer_length_offset`) | Strut: tie rod from `rack_end` closes in the table, Ackermann emerges (`kinematics.rs`). Straight: both wheels yaw by `-rack/steering_arm`, **parallel steer** (`kinematics.rs:straight`) | Equal for strut-with-hardpoints; **AC better** otherwise: our `straight` has 0 % Ackermann |
| Roll centre / anti-dive | Emergent from the links | Strut: the contact point's path, SAE roll centre (`physical-car.md` "Lateral load transfer decomposed": Fiesta front 0.371 m table, hand construction 0.376). Twist beam: wheels move on arcs in x-z only, no lateral locating element | Equal (strut); **ours wrong** for twist beam and straight: roll centre at ground (measured below) |
| Travel limit | Rod lengths; bump stops/packers explicit | Clamp of the strut length 0.05 m past the bump stop, 0.02 m past droop (`suspension.rs` consts) | Equivalent in effect |

**Numeric check (throwaway, not committed).** Golf II (`data/cars/vw-golf-ii-gti-16v-gra/car.json`, tarmac): the front
builds as `Straight`, the rear as `TwistBeam`. At q = -30, 0, +30 mm element travel, `Pose.j` plus the contact swing
(`j_contact`) give: front `J_y = 0`, camber rate 0.000 rad/m, roll centre `half-track * Jy/Jz = 0.000 m`; rear `J_y/J_z`
-0.001 to -0.004, camber rate -0.004 to -0.016 rad/m, roll centre about 0 m. Real Golf II: front roll centre about 0.08-0.12 m
(MacPherson), rear (beam with Panhard/shear-centre lateral location) about 0.2-0.35 m; MacPherson front gains
roughly 0.5-1 deg of negative camber per 50 mm bump. So the Golf has zero geometric load transfer at both axles, no
camber change in roll (the outside tyre leans out by the full roll angle, about 2.5 deg at 1 g), and parallel
steering. AC with a hardpoint set for the same car would give all three. This is a **gap in the spec fields for
cars without hardpoints**, not a bug in the strut solve.

### 2.3 Springs, dampers, stops, bars

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Spring line | DWB/ML: vertical at the wheel, wheel rate (no motion ratio). Strut: along the strut line, a real motion ratio. Axle: from a seat on the beam to a body point 0.2 m above (`suspension.rs:step`, `suspension_strut.rs:step`, `suspension_axle.rs:step`) | Element rate along the strut times the table's `J` (motion ratio at the wheel from the path); the core states element rates (`build.rs`) | Equivalent; ours is the more general (element at any angle) |
| Spring law | `(k + k_prog * x) x`, pushes only; `ROD_LENGTH` is a preload in metres | Linear `k (free - length)` with a helper spring in series below its span (`suspension.rs:Corner::spring_force`); load clamped at 0 downstream | Equivalent. **Ours** has the helper spring (NGP/rally progressive feel); AC has a progressive coefficient we lack (the spec has helper springs instead) |
| Packers, bump stops | Packer beyond `PACKER_RANGE`; DWB bump stops on hub height (`BUMPSTOP_UP/DN`, own rate); strut/axle fixed 500 kN/m, no packer | One bump-stop rate and damping, one droop stop length; stop rate from the core (`suspension.rs::Corner::static_force`) | Equivalent. Ours has damping on the stop (rally hydraulic stop); AC none |
| Damper | Continuous bilinear, per direction: slow rate below a knee speed, fast rate above (force continuous at the knee); fast-rate 0 falls back to slow, threshold 0 to 0.2 m/s (`suspension.rs:Damper::get_force`, `load`) | Rate times a damping coefficient chosen by direction; above the fast-bump threshold the **whole** speed is multiplied by the fast coefficient; no fast-rebound stage (`suspension.rs:Corner::damping_force`) | **AC better, ours likely wrong** if the core's fast rate is a slope past the knee (NGP/AC convention): the force steps down by `(slow - fast) * threshold` at the knee. The core also has no fast-rebound field, so any AC/NGP car's rebound knee is lost. Verify against NGP's `breakpoint_offset` form (`rbr-physics/src/spring_damper/strut.rs`) before changing |
| Damper speed | Hub speed relative to body along body-up (DWB), along the strut (strut); strut sign is opposite to the other kinds (`suspension_strut.rs:step`) | Finite difference of the solved travel over `dt`, clamped to +-8 m/s (`suspension.rs:probe`) | Different. Ours is first-order in the step: the rate comes from where the ground put the wheel this step, so a sharp edge gives a one-step spike up to the clamp (8 m/s x 4.5 kN s/m = 36 kN) |
| Anti-roll bar | `k * (hub height R - hub height L)` in body coordinates, applied vertically at each hub with the reaction on the body at the hub's body point; wheel rate N/m; works whether or not the wheels touch (`antiroll_bar.rs:step`) | `rate * (travel L - travel R)` in *element* travel, along each strut; both wheels must be on the ground (`suspension.rs:anti_roll_bar_forces`, `car.rs:bar_forces`); twist beam's torsion added as a bar (`build.rs`) | Equivalent when grounded. Ours is correct under motion-ratio scaling (AC's bar rate is silently a wheel rate, and its reaction on the body is vertical at the hub, not along the strut). Difference when one wheel is airborne: AC's bar lifts the airborne wheel's hub; ours does nothing, and a massless wheel needs nothing |
| Heave (third) spring | Only when all four corners are DWB, on mean axle height (`heave_spring.rs`) | None | Different by design (rally cars carry none) |
| Setup path | Rod length (ride height), packers, springs, dampers, camber (static rotation), toe (rod-end shift) written each step by the setup manager (`setup.rs`) | Setups resolved before the build (`rbr-car-spec`); platform height sets the strut rest length | Equivalent |

### 2.4 Wheel and hub

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Unsprung mass | Each hub a rigid body, `HUB_MASS` (20 kg DWB fallback; 80 % hub/20 % strut body for struts; axle = one beam body) | None: wheel massless; `unsprung_mass` stored, unused. Notes: "unsprung mass is no term in either car" (`physical-car.md`, load transfer round) | **AC better.** Unsprung mass changes (a) the lateral load transfer share that goes straight through the tyre (about 160-180 kg at 0.3 m against a lumped 1100 kg at 0.45 m), (b) wheel-hop dynamics, (c) how a bump or a landing loads the damper |
| Tyre vertical stiffness | Carcass spring `k(pressure) * depth` plus damper `d * (vertical speed)`; at rim contact a 200 kN/m stop; load can be negative in the applied force and is clamped only in the reported `status.load` (`vanilla_tyre.rs:add_ground_contact`) | A loaded radius from the tyre model at the load solved in the same step (two iterations, plus two for the bars); no tyre damping; no hop (`car.rs:step`) | Different by design. Ours is the static limit of AC's: correct at rest and in slow ramps, wrong above about 8 Hz where the wheel would resonate against the tyre. **Ours better** for noise (no hop jitter), **AC better** for rough roads |
| Wheel spin | Spin is a state of the tyre, driven by the drivetrain and brakes, coupled to the hub only through forces (`chassis.rs` tyre/drivetrain order, items 1-4, 11-14) | Spin integrated in the driveline's step on the forward forces of the same step (`car.rs:step` end) | Equivalent at hub side |
| Loaded radius | `radius - depth`, and the tyre's `radius_raise_k` grows radius with spin | Tyre model's loaded radius at the solved load | Different (tyre side); depends on the tyre review |
| Rolling-resistance/hub-side moment | in tyre | in tyre | n/a |

## 3. Steering and the force-feedback source

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Rack/column | Signal = `STEER_LOCK * input / STEER_RATIO` deg; no inertia, friction or slew inside the physics; the input filter is upstream (`chassis.rs:step_car_controls`) | Rack follows the control directly (`car.rs:step`); filter upstream (`notes/steering-input.md`) | Equivalent |
| Steering torque | Every force and torque the tyre puts on a front hub, resolved about the actual steering line (hub top/bottom joints for DWB; strut top to foot for struts): lateral force, **longitudinal force x scrub radius**, **vertical load x caster/KPI lever** (self-aligning from weight), Mz as a trailing force offset `trail(slip) * speed fade` (`suspension.rs:add_force_at_pos`, `vanilla_tyre.rs` trail block, `chassis.rs:get_steer_ff`) | Aligning moment about body-up of the two fronts, times rack-per-turn and the steering gain (`car.rs:steering`); `rbr-ffb` adds `trail * lateral force` with a fixed mechanical trail 25 mm (`tyre_ffb.rs:physical_torque`) | **AC better.** Ours has no scrub-radius lever for braking/drive kickback, no caster/KPI weight-centring, no jacking torque, a fixed trail not tied to the car's caster, and a moment about *body up* rather than the steering line (wrong by the line's tilt in roll or on a camber) |
| FFB conditioning | Low-pass on Mz, gyro term proportional to wheel speed and steering rate, x1.4, low-speed reduction, optional steer-assist power curve (`chassis.rs:get_steer_ff`, `on_tyres_step_completed`) | NGP's curve on the sum (`rbr-ffb`) | Different by design (product choice) |
| Ackermann | Rod geometry | Strut cars: tie rod geometry; straight: none | See 2.2 |

## 4. Body contacts with the world

| | AC | Ours | Verdict |
| --- | --- | --- | --- |
| Shapes | Floor boxes from `colliders.ini` (per car, hang on the body; collide with the track surface only, and a contact survives only if its normal points up in the body frame, `normal.y >= 0.9`), plus `collider.kn5` mesh against walls, cars and objects, and against the track only while the body's up axis is within 0.25 of horizontal (`colliders.rs`, `body.rs:collision_step`, `chassis.rs:update_collider_status`) | One box from the wheel positions plus overhang 0.40 m, from 0.25 m to 1.40 m above ground, 26 lattice points plus triangle/hull vertices and clipped edges against ground faces and hulls (`rerbr-contacts/src/lib.rs`, `defaults.rs` body constants) | **AC better** in structure: floor and walls are separate shapes with separate rules. Ours has one shape with one floor at the bumper height (the "floor at 0.14 m grazed the road" note in `physical-car.md`); a car's real skid plate and sump are lost |
| Solver | ODE LCP, 4-32 contacts per pair, soft CFM; floor boxes friction 0.1, soft (250 kN/m); other contacts friction 0.25, bounce 0.01 (`body.rs:on_collision`) | Sequential impulses on a velocity copy, 10 iterations, restitution by closing speed (bumper fit), friction by material 0.4-0.55, Baumgarte-like bias capped 1 m/s (`rerbr-contacts/src/lib.rs:solve`) | Different by design. **Ours better** on restitution, it is measured; AC's is a constant 0.01. **AC better** that the floor slides (friction 0.1) rather than digs in |
| Hub collision | None (hubs have no geometry) | Wheels are not bodies either | Equivalent |
| Timing | Two passes alternate: moving things on even steps, track on odd, each contact lives two steps; first 250 steps no contacts (`contacts.md` "How the game uses ODE") | After each car step, once | Different, no verdict |

## 5. What ours does better (keep)

1. Exact linkage closure in a table, `J` the exact derivative of the centre read, with the contact point's path (camber swing) for the roll centre; no constraint solver, deterministic, cheap (`kinematics.rs`).
2. Load by virtual work with the in-plane force's jacking share, on the element's motion ratio.
3. Anti-roll bars in element units, so the bar rate stays correct under a motion ratio; AC's bar is silently a wheel rate.
4. Exact exponential orientation update; no first-order drift at 7 ms.
5. Helper spring, bump-stop damping, droop stop and per-corner rates in the core; AC has none of the helper/hydraulic-stop forms.
6. Twist-beam axle with roll steer from the shear-centre line (AC has none; its live axle needs links).
7. Collision restitution and friction from measurements; AC's are constants.

## 6. Ranked issues (by driving impact)

1. **Cars without hardpoints drive on a kinematically blank suspension** (Golf done: sourced strut points and angled beam bush axes, `data/cars/vw-golf-ii-gti-16v-gra/sources.md`; the others still open) (Golf measured, and every converted AC car whose points are not mapped: `ac-physics-suspension.md` "AC hardpoints: not done"). Roll centre at ground, zero camber gain, parallel steer, no bump steer, twist beam without lateral location. Effect: roll gradient too high, load-transfer split between axles wrong, outside tyre leans out in corners (grip loss), tight-radius understeer from zero Ackermann. Fix: (a) for the hardpoint-less strut (`Straight`) add spec fields the table can read: roll-centre height per axle (sets `J_y/J_z`), camber gain per metre of travel, bump steer per metre, Ackermann percent; (b) for the twist beam add the lateral-location height (Panhard or shear centre) as the roll-centre height and the arm's lateral swing; (c) map AC's DWB/strut hardpoints into `StrutPoints` and add a DWB closure for the rest. Verify: roll gradient (deg/g) and understeer gradient on the ct circle against the published Golf values, steady-state turning circle at full lock (published about 10.5 m), a roll-centre test on the table (`J_y/J_z * t/2` against the hand figure).
2. **Wheels have no mass and the tyre has no vertical dynamics.** Wheel hop, high-frequency damper loads, bump/landing response and rough-road grip variation are absent; the finite-difference damper rate spikes at edges (36 kN clamp). Rally is the case for this (washboard, crests, kerbs, jump landings), and it also removes the unsprung share of load transfer. Fix: make the wheel a DOF along the path with mass `m_u |J|^2`, a tyre vertical stiffness and damper in series, solved implicitly in q or with 3-4 sub-steps of the corner per car step (`physical-car.md` lists this as "not done"). Verify: a quarter-car bump response against the analytic two-mass model (body mode 1-2 Hz, hop 12-15 Hz), the Golf over a 50 mm kerb at 20 m/s (peak damper force, wheel-load dip), a sine road sweep for load variance against a hand calc, and the closeness tests must not regress (they will move: roll and load transfer).
3. **Damper knee is discontinuous and has no fast rebound** (to verify against NGP's semantics first). Force drops by `(slow - fast) * threshold` as the speed crosses the threshold, and rebound ignores AC/NGP's fast stage. Fix: continuous bilinear per direction (slow slope below the knee, fast above), add `fast_rebound` to the core. Verify: a unit test that force is continuous across the knee and monotone; a damper-dyno sweep against the pack's NGP curve.
4. **Steering torque is not about the steering line.** (Done 2026-12-16: `Car::steering` sums each front's force and Mz about the table's steer line, tests K2 in `validation_steer_torque.rs`; the jacking torque from the path's rise is in the load term; level on the Golf 0.37 of the old fixed trail's, scale open.) No scrub lever for Fx (brake/drive pull), no caster/KPI weight-centring, a fixed 25 mm trail unrelated to the car. Effect: wheel feel at low speed, under braking, over bumps, not the car's path. Fix: in the car, sum each front wheel's contact force and Mz about the table's `steer_axis` (already in `Pose`) and pass that; keep the filter and curve in `rbr-ffb`. Verify: static weight at the wheel should centre the steering by the caster/KPI lever figure (sign and size on the Golf), a braking-in-straight-line pull equal to Fx times scrub radius.
5. **Zero Ackermann on `Straight` fronts**: a part of issue 1, called out because it is the cheapest: one field and a two-sided yaw split in `kinematics.rs:straight`. Verify with the full-lock inner/outer angle difference against `atan` of the wheelbase/track geometry.
6. **Contact box with one floor.** Real cars have skid plates, a sump, ground clearance that differs by axle, and a floor that slides. Ours has one floor at 0.25 m with friction 0.4. Fix: separate floor shape(s) from the spec (or the core's wheelbase and sump guess), upward-normal-only filter (as AC's 0.9 rule), low friction 0.1-0.2 on ground contacts, keep the lattice for walls. Verify: crest and ditch runs on RSF 504 (the previous grazing case), a skid-plate scrape test at 30 m/s, no regression in the scenery crash tests.
7. **7 ms step with first-order damper rate.** Becomes an issue only after issue 2: the wheel mode needs 3-4 sub-steps or implicit damping. Verify with the same quarter-car test at `dt` 7 ms against 1/720 s.
8. **Brake and drive torque reaction does not reach the upright.** Outboard brake anti-dive through the upright's rotation is missing; the force-line anti-dive remains. Effect: brake-dive and squat transients on cars where anti-dive geometry matters. Fix: add `d(spin)/dq` times the wheel torque into the load path (the table already has `spin_rate`). Verify: pitch under 0.8 g braking against NGP and a hand anti-dive calculation (`physical-car.md` "Braking decomposed").
9. **Inertia and mass lumped.** Lumped whole-car mass at the CG is exact only for total weight and moments; the sprung/unsprung split is lost. Falls out of issue 2 (move the unsprung mass to the corners, give the body the rest). Verify: rest weight and CG height unchanged, roll distribution changes by a few percent.
10. **No standstill sleeping.** AC zeroes the body after 250 slow frames; ours relies on the tyre's sticking and `settle`. Verify: a car parked on a 5 percent slope for 60 s holds; one test, no change unless it creeps.

## 7. Uncertain

- The damper convention for the core's fast-bump rate (secant or slope past the knee) is not confirmed from NGP's code; issue 3's fix waits on that.
- How AC's tyre damping constant `d` and rim-contact rate compare with a physical tyre was not examined (tyre review).
- The Golf's real roll-centre and camber-gain figures quoted above are from memory of the car's published geometry class, not from a source in the repository; put the sourced figures in `data/cars/vw-golf-ii-gti-16v-gra/sources.md` before using them as targets.
- AC's CSP/COSMIC suspension (compliance, bushings) is outside rustyAC and was not reviewed.
