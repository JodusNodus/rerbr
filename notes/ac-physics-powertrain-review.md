# Powertrain, brakes, aero and tyre: our physical car against rustyAC's AC 1.16 (review)

A code-level comparison of `rerbr-car-physics` (driveline, aero, car step), `rbr-engine` and `rerbr-tyre-model` with
rustyAC's port of AC 1.16, to see where our model is wrong, simplified or better. The chassis (body, suspension, steering,
contacts) is another note. Research only: no physics code changed (2026-12-15).

- rustyAC is GPL and a reference only. Everything below is behaviour in our words and plain formulas, cited as `rustyAC
  <file>:<fn>` (files under `crates/rustyac-physics/src/`). No code is copied.
- AC is a game model tuned to look right at 3 ms with explicit Euler. It is a direction for what to model, not an
  authority on values. Where we disagree, the physics or a measurement decides, not AC.
- Tags: **verified** (read in both codes), **inferred** (algebra, not run), **uncertain** (open).
- Earlier distilled research: `notes/ac-physics-driveline.md` (AC's driveline in full), `notes/ac-physics-integration.md`.
  This note goes into our side's code and the parts those notes did not cover (brakes, aero, tyre, engine).

## Verdict in one paragraph

rustyAC does not say our physical model is wrong in its structure. On engine, clutch, shifts, losses, stall and the
tyre we model more physics than AC does (AC is a thin layer there). Where AC is ahead is data-driven completeness:
brake disc temperature and fade, wings with angle of attack, ride-height and yaw tables, per-compound temperature
grip curves, a rolling resistance that grows with speed, and electronic brake bias. The one place a number may be
wrong is our torque-biasing diff (preload counted twice against AC's meaning, section 4). Nothing found that must be
fixed before the other work.

## 1. Engine

| Item | AC (`car/engine.rs`) | Ours (`rbr-engine`, `driveline.rs`) | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Torque | `power.lut` at rpm; out = ((T_full − C)·gas + C)·air, C the coast curve (`engine.rs:step`) | `curve`: WOT × throttle − braking·(1 − throttle)·(ω/ω_lim) + idle governor; `realistic`: mean-value air path, ECU, turbo, calibrated per car on the WOT table (`curve_model.rs`, `realistic.rs`) | ours better (physics); AC simpler | none |
| Throttle response | pedal through `throttle.lut`, optional rpm-blended second table (`engine.rs:get_throttle_response_gas`) | cable/DBW plate tables, ETB lag (`engine-model.md` Throttle) | different by design; ours fitted to WRC pedal maps | none |
| Engine braking | coast curve C = c1·x − c2·x², x = rpm − idle, from `COAST_REF` (`engine.rs:step`, `get_torque_at_rpm`) | `curve`: brake_coefficient·peak·ω/ω_lim; `realistic`: friction + pumping from the model | equivalent in intent; ours has one scalar for `curve` | when an AC car supplies `COAST_REF`, read it into the core and feed `curve`'s braking (low priority) |
| Inertia | engine.ini inertia; gearbox INERTIA also sets the clutch's and the carrier's (`drivetrain.rs:get_inertia_from_engine`) | engine + gearbox-input inertia on the crank (`Driveline::build`), gearbox-output inertia split over driven wheels (`car.rs`) | equivalent | none |
| Rev limiter | gas = 0 for (1000/LIMITER_HZ)/3 steps when rpm > limit | `curve`: torque 0 at speed ≥ limit (no hold time); `realistic`: Link-style cut ramp (`ecu.rs`) | ours better in `realistic`; `curve` is a bare cut | none; `curve` is the test engine |
| Idle | no idle control: a floor of 15 N·m below idle (`engine.rs:step`, stall off by default) | idle governor / ECU idle loops, anti-stall | ours better | none |
| Stall, start | stall flag off by default; below idle −0.01·rpm or starter torque | stall under 0.4 idle with the clutch in; starter turns it over free of the wheels (`DriveState::step`) | ours better | none |
| Turbo | rotation moves to target = (gas·rpm/ref)^γ at LAG_UP/LAG_DN per step; boost = MAX_BOOST·rotation capped by wastegate; only full-throttle torque is multiplied by (1 + boost) (`engine.rs:Turbo::step`, `step_turbos`) | pressure ratio through the manifold, turbo shaft speed, wastegate, anti-lag, blow-off (`turbo.rs`) | ours better; AC's lag is a rate, not a spool | none |
| Air density | torque × air density (from ambient temperature, 1.2922 − 0.0041·T) × 0.826 (`engine.rs:step`, `get_air_density`) | `Inputs.pressure/temperature` exist, set to the calibration's reference air, 101325 Pa / 293.15 K (`gas::P_REF`, `T_REF`), so a car makes its stated curve | ours capable, unused | wire weather/altitude in (section 9, rank 5) |
| Torque ripple | `OVERLAP_*` sinusoid (cam overlap) | none | AC cosmetic | none |

## 2. Clutch

| Item | AC (`drivetrain.rs:step_2wd`) | Ours (`driveline/clutch.rs:clutch`) | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Capacity | pedal_up^1.5 · MAX_TORQUE (0 means 450 N·m) | bite curve (dead to 55 %, cubic x²(2−x) to 85 %) · capacity (core, else 1.6 × peak) | different by design; ours has a published bite shape, AC a power law | none; AC's capacity (median 738 N·m) is converted through the core |
| Law | smoothed Coulomb −cap·s/(|s|+4), switched by pedal < 1 or |ω_g/ω_e − 1| ≥ 0.1 | Karnopp: sticks inside 3 rad/s if the impulse to zero the slip is under capacity·dt, else slides at capacity, never past zero slip | ours better (true lock, no creep, stable at any step); AC's 4 rad/s smoothing creeps | none |
| Coupling | engine inertia and gearbox inertia integrated as separate blocks, explicit | the clutch impulse solved against the predicted slip with both sides' inverse inertias (`needed = slip/(1/Ie + k)`) | ours better numerically | none |
| Slip heat/wear | none | none | equivalent | clutch temperature fade is a possible later item (low) |
| Autoclutch | `[AUTOCLUTCH]` writes the pedal (`shift_assists.rs:Autoclutch`) | `Aids` clutch help (`aids.rs:take_up`) in front of the car | equivalent (both aids outside the physics) | none |

## 3. Gearbox and shifts

| Item | AC | Ours | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Shift | neutral for CHANGE_UP/DN_TIME (defaults 100/150 ms), throttle cut AUTO_CUTOFF_TIME on upshifts; gear goes in when the time is out (`drivetrain.rs:gear_up/gear_down/step_2wd`) | latency, gear out (cut or blip), engage ramp of capacity and throttle, times by gearbox kind (`ShiftPhases`, `defaults::shift_phases`) | ours richer; AC's data on rally cars: medians up 100 ms, down 130, cut 100 | when the core has AC's two times, map them to disengage+engage (already done through `shift_time_up/down`) |
| Engagement | `reallign_speeds`: with the clutch held the common speed conserves momentum, else the shaft follows the wheels | engine free during gear-out, the clutch ramps in with Karnopp slip | equivalent in result | none |
| Downshift | `[DOWNSHIFT_PROTECTION]` refuses an over-rev; autoblip aid | blip proportional to the speed error; no refusal of an over-rev downshift | AC better on protection (aid) | an over-rev refusal belongs to gameplay's gear logic (low) |
| Efficiency | **none**: no loss key anywhere in `drivetrain.rs`; losses are the coast curve and tyre rolling only | per layout 0.94/0.92/0.89 on torque, inverted on overrun; NGP AWD capped to 17 % (`defaults::EFFICIENCY_*`) | ours better; a physically real loss | speed-independent: a gearbox's spin loss (oil, bearings) is missing at zero torque (low) |
| Per-gear inertia | single | single | equivalent | none |

## 4. Differentials

AC solves explicit friction between shafts (`drivetrain.rs:step_2wd` LSD block, `step_4wd` for AWD); we couple wheels by an impulse
bounded by the equalising impulse (`driveline/diff.rs:BuiltDiff::impulse`, `couple_pair`, `couple_centre`).

| Item | AC | Ours | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Lock model | lock L = |r|·(POWER or COAST)·T_in + PRELOAD, power or coast by sign of the engine-side torque; friction F = −L·Δω/(|Δω| + 0.01), applied ±dt·F/(2I); snaps to the carrier speed when |ω_L − ω_d| < 0.1 and |fb_R − fb_L| ≤ L | torque-biasing: transfer per side = max(preload, x·|T_in|/2), x = lock_power or lock_coast by sign of T_in; clamped to the impulse that equalises the predicted spins | equivalent on the power term (torque difference between sides x·T in both); **different on preload** | see below |
| Preload | additive: L = ramp·T + preload, so the side torque difference is L | a floor: max(preload, x·T/2) per side, so the side torque difference is 2·preload when it governs | **uncertain, possibly ours 2× too tight and not additive**; ours follows NGP's floor semantics (`DiffMaxTorque`), AC's data is additive | numeric check below; decide per source (core's `preload_torque` has no unit definition for AC) |
| Spool | POWER ≥ 1 and COAST ≥ 1 sets shaft speeds equal each step | `DiffKind::Locked` equalises fully | equivalent | none |
| Viscous | AWD2 coupling C = clamp(ramp·Δω, ±max) (`step_4wd_new`) | `viscous_coeff·|Δω| + preload`, coeff = lock_power·peak·3 s | different by design; ours is a guess scaled by peak torque (`defaults::VISCOUS_TIME_S`) | a measured coupling coefficient where AC data gives one (ramp, max): the `Coupling` rule of `ac-physics-driveline.md` section 5 |
| Mapped (NGP type 1) | `ctrl_*.ini` controller stages | throttle/brake/speed maps × scale torque | different; only ours reads the NGP VCU maps | none |
| Centre | AWD: one more lock from front/rear speed difference, torque split by FRONT_SHARE on engine increments; AWD2 a bounded coupling over an RWD step | rear_split shares on the shaft torque, centre coupling on the axle mean speeds, after the axle diffs | equivalent heuristic; both torque splits, neither planetary | none |
| Low speed stability | stick-snap threshold 0.1 rad/s | impulse never past equalisation: rigid when held, no chatter (documented fix for the VFTS at rest) | ours better | none |
| Wheel integration | tyres do not integrate driven wheels; the drivetrain integrates all driven shafts at 3 ms (`step_2wd`) | each wheel integrated in `DriveState::step` from this step's tyre force with the carcass dynamics absorbing the stiffness (1/720 s) | different by design | none |

**Numeric check (throwaway, not committed).** Golf II GTI 16V front diff: kind torque-biasing, preload 10 N·m, power 0.43,
coast 0.40. With 1000 N·m into the axle at full throttle: AC's reading gives side torque difference L = 0.43·1000 + 10 =
440 N·m. Ours gives transfer = max(10, 0.43·1000/2 = 215) = 215 per side, a difference of 430 N·m (the preload does not
add). At light throttle, 50 N·m: AC 0.43·50 + 10 = 31.5; ours max(10, 10.75) = 10.75 per side, difference 21.5. At zero
torque: AC 10, ours 2·10 = 20. So preload is under-counted under load and 2× over at rest if AC's meaning is intended.
The NGP meaning of the floor is **unverified** (units of NGP's `term` and lock bound, `ac-physics-driveline.md` phase 0).

## 5. Driveline losses, torque split

| Item | AC | Ours | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Shaft inertia | each shaft carries the tyre's own inertia (AWD sets all four to the mean of rear-left and front-left, a quirk) | wheel inertia from the core or `wheel_spin_inertia`, gearbox-out inertia over driven wheels | ours better | none |
| Torque split | FRONT_SHARE, engine increment weighted 2s and 2(1−s) | `rear_split` shares | equivalent | none |
| Reaction torque on the body | only a rigid rear axle gets the engine torque as a body/axle torque pair (`step_2wd` tail) | the tyre forces carry the reaction through the contact point; no engine-block roll reaction | equivalent; the chassis note covers squat | none |

## 6. Brakes

| Item | AC (`car/brakes.rs`) | Ours (`driveline/state.rs:DriveState::step`, `build.rs`) | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Torque | MAX_TORQUE · pedal, split by FRONT_SHARE (bias), rear less a correction torque | per-wheel max torque (core, else total × front share) · pedal | equivalent | none |
| Disc temperature | per disc T: cooling (1 + 0.001·v_kmh·k_cool)·k_transfer·(T_amb − T); heating ω·torque·TORQUE_K·0.001; torque scaled by a PERF_CURVE(T) (`brakes.rs:step_temps`) | per disc lumped T (`brakes.rs`): heat torque·|ω|, Limpert convection and radiation, cast iron c(T); pad µ a rally-chart curve of T | equivalent in structure; ours cites its constants | **done** (rank 1) |
| Bias adjustment, EBB | cockpit bias clicks; EBB internal (load-based) or controller | none | AC better (gameplay features) | bias as a control input, later |
| Handbrake | torque = max(service, handbrake) per wheel (`vanilla_tyre.rs:add_tyre_forces_v10`) | max(service, handbrake·total/2) per rear wheel (`brakes.rs:wheel_brake_torque`) | equivalent | **done** (rank 7) |
| Lock behaviour | `is_locked` flag when the speed changes sign, held while brake torque ≥ tyre torque (`vanilla_tyre.rs:update_locked_state`); driven wheels unlocked when the engine beats the brakes (`step_2wd`) | a wheel the brake holds stays at rest while it can hold the other torques and drive (`held`) | ours cleaner (no sign-change latch) | none |
| ABS | optional aid scaling `abs_override` per wheel (`aids.rs:Abs`), TC, EDL, stability | none; not in the car by design (`aids.rs` is clutch and gears only) | different by design; rally cars mostly have none | keep out until a car needs it |

## 7. Aerodynamics

| Item | AC (`car/aero.rs`) | Ours (`aero.rs`) | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Force law | per wing: ½·ρ·(air speed)²·area·CD or CL, direction from the body-frame air speed, force at the wing's position (`Wing::add_drag/add_lift`) | drag ½ρ·CdA·v·|v| along the forward axis at the CG (no moment); downforce (v/v_ref)² at the two axle points | AC richer | rank 2 below |
| Angle of attack and yaw | CD and CL from LUT of AOA (flow angle in the vertical plane), yaw gain on CL, fin yaw angle; air speed includes wind (ground wind ×0.44) | none; forward speed only | AC better | pitch and yaw sensitivity, side drag when sliding |
| Ride height | CL, CD scaled by `lutGH_CL/CD` of the wing's height over the road | none | AC better for ground-effect cars; low for rally | none unless a car has a table |
| Air density | `1.2922 − 0.0041·T` from ambient temperature, also scales engine | constant 1.225 | AC better (weather) | feed the world's air density |
| Centre of pressure | each wing at its own position | fixed front/rear axle points by NGP's split | equivalent for a two-point model | per-wing positions come with AC data |
| Drag for sliding | forces on the air-speed vector, so a car sliding sideways drags in y | forward-speed drag only; sideways slide has no drag | AC better | add y drag (small for rally) |
| Source of numbers | cars' own lut | NGP downforce halved, devices' drag added (`defaults::WING_DRAG`, `NGP_DOWNFORCE_LEVEL`, fitted to WRC telemetry) | ours better calibrated for NGP cars | none |

## 8. Tyre

AC (`tyre/sctm.rs:solve`, `vanilla_tyre.rs:add_tyre_forces_v10`) is a static normalised-brush curve with combined slip, lagged
slip inputs and a table-driven thermal grip multiplier. Ours (`rerbr-tyre-model/brush.rs`, `wheel.rs`, `thermal.rs`,
`loose.rs`) is a brush with sliding-velocity direction, a carcass spring/damper, a Stribeck friction, wet, temperature,
pressure and wear, and a loose-surface model.

| Item | AC | Ours | Verdict | Suggestion |
| --- | --- | --- | --- | --- |
| Slip definition | slip ratio κ = (ωR − V)/|V|; slips x = κ/(1+κ), y = tan α/(1+κ), combined s = |(x, y)|, or exponent norm with COMBINED_FACTOR; below 1 m/s hub speed: κ = 0.5·slide, α = −5.5·v_y, clamped to ±1 | Pacejka theoretical slips s = V_s/V_r; the force along the patch's sliding velocity | equivalent at speed; ours is a real brush so it reaches standstill | none |
| Combined slip | normalised curve of |s| times separate D_x, D_y, directed by x/s and y/s: an ellipse of peaks | one friction applied along the sliding velocity; scorecard note: Fy/Fy0 0.292 at κ −0.25, α 4° against the band 0.23–0.27 (`tyre-evidence.md` Open) | ours physical; AC's ellipse cheaper | none |
| Load sensitivity | D(F) = F^exp·mult/F or spline (`get_static_dy`); stiffness peak slip interpolated by load | cornering ∝ F^0.6, peak ∝ F^0.87, longitudinal F^1.2/0.93 (`brush.rs`) | equivalent; ours from published sets, calibrated to NGP | none |
| Camber | camber acts as extra slip angle (camber_gain·sin γ) and scales peak D_y by a DCAMBER curve (loss away from the leaning side) | camber thrust only: lateral slip velocity −0.05·sin γ·|V_r| (`brush::camber_slip_velocity`); no peak-grip change with camber | **AC better for peak grip vs camber** | rank 4 |
| Speed sensitivity | D/(1 + SPEED_SENSITIVITY·slide speed) | Stribeck + Burckhardt exp(−0.008·V_s), fitted to TRL locked-wheel braking, wet loss with speed | ours better supported | none |
| Relaxation | slip inputs lagged: rate = hub speed·dt/relax, relax from load and nd_slip, floor 0.04 per step | carcass spring and damper, relaxation from the secant stiffness, down to standstill | ours better physically | none |
| Standstill | slip computed from clamped velocities; no static friction | brush holds deflection at rest (bore, parking torque) | ours better | none |
| Rolling resistance | (rr1·v² + rr0)·sign·pressure factor, plus slip term; moment on the wheel (`vanilla_tyre.rs:step_rolling_resistance`) | constant coefficient × load × R per class, no speed term, no pressure (`wheel.rs:ROLLING_RESISTANCE`) | AC has the speed growth we lack | rank 3 |
| Temperature | 3×12 patches around the tread, core; grip multiplier = LUT of (camber-weighted contact temperature blended with the core) (`thermal.rs:step`, `get_corrected_d`) | surface layer and bulk driven by friction power, convection, road (`thermal.rs`); grip reads temperatures as NGP's | different by design; AC has no across-tread/around-the-tyre profile in ours | none; AC's per-compound curve is the data we do not have for the NGP tyres |
| Pressure, wear | D divided by (|p − p_ideal|·gain + 1); wear curve of virtual km; grain, blister factors (`get_corrected_d`) | pressure law in stiffness and grip, wear by tread depth | equivalent | none |
| Aligning moment | M_z = −trail·F_y, trail = (3 − 2t)t²·1.1 − 0.1, t = clamp(1 − 0.8·nd_slip), × contact length × 0.12; faded in below 1 m/s | affine trail, a/3 at zero slip, load exponent 0.35, faded below 0.5 m/s (`brush::trail_half_length`, `trail_rolling_share`) | equivalent; our peak Mz/(μFza) 0.159 against the sets' 0.19–0.26 (Open) | none |
| Surface grip | `u = corrected_d·surface grip·dynamic level` | world gives class and levels, compound gives the friction per class | equivalent | none |

## 9. Ranked issues (driving impact first)

1. **Brake fade and heat (DONE, `rerbr-car-physics/src/brakes.rs`; fade is small until 700 °C, see `notes/physical-car-validation.md` B1).** Constant torque at any temperature; AC heats each disc (`brakes.rs:step_temps`) and scales torque by a
   performance curve. The spec already carries disc radius and mass and max pressure; the car never reads them. A long
   downhill rally stage or a run of heavy stops loses brake in the real world. Fix: a per-disc lumped temperature,
   heat = brake torque·|ω|, cooling by convection scaling with speed (the structure of AC's), pad μ as a published
   curve of temperature (cold, peak, fade) and torque scaled by it; disc mass from the core, so heat capacity is real.
   Verify: a repeated 100 → 0 km/h series gives the published fade (stopping distance up 15–30 % for a rally pad at 600 °C),
   and the closeness tests' straight braking at ambient temperature moves under 1 %.
2. **Aero without angle, yaw or height (simplified). Side drag DONE (2026-12-16, `physics/resistance`); pitch/yaw downforce tables and the centre-of-pressure height not (no data).** Drag follows forward speed only and downforce is a fixed (v/v_ref)²
   at two axle points; AC drives each wing by its air speed vector with LUTs of angle of attack, yaw and ride height.
   Missing: drag on a sideways slide (a car in a hairpin drift), downforce loss when pitched or yawed, and the pitch
   moment of the centre of pressure. Fix: compute drag from the full body air-speed vector (CdA·|v|·v, with a side
   CdA ≥ forward) at a stated centre-of-pressure height and add downforce vs pitch/yaw tables only where the car's
   data has them. Verify: the coast-down and top-speed tests unchanged at zero slip; a drift in the closeness manoeuvres
   loses speed faster with side drag.
3. **Rolling resistance with no speed term. Speed term DONE on hard classes (2026-12-16, `wheel::ROLLING_SPEED`, Bosch radial fit via Wong eq. 1.1); pressure and slip factors not.** Ours is a constant coefficient per surface class (0.0095 tarmac). AC adds a
   rr1·v² term and pressure and slip factors; real tyres grow about 0.002–0.004 over 0–200 km/h and with pressure.
   Fix: add a quadratic speed term to `ROLLING_RESISTANCE` use in `wheel.rs`, with the coefficient from a tyre
   resistance source, and keep the coast fit. Verify: the `tarmac-car-coast-crr` and `ice-car-coast-crr` scorecard rows
   (already MISS, `tyre-evidence.md` Open item 3) move into band, and the top speed of a WRC car (aero + rolling) stays within
   its telemetry drag-area fit.
4. **Camber changes only thrust, not peak grip.** AC reduces D_y by a camber table and adds a camber slip; ours adds
   a thrust of 5 % of the cornering stiffness and leaves the peak alone. In a corner the loaded outside tyre at
   negative camber has a higher peak; ours gives it none. Fix: a peak friction factor vs camber (a published
   slick/road curve) in `brush::eval` multiplied before the limit; calibrate so the NGP-fit scorecard stays. Verify:
   the cornering circle's lateral g against camber; the NGP scorecard unchanged at zero camber (bit-exact when the
   factor is 1 at 0°).
5. **Air properties fixed (ISA).** Done in 0.1.48 (`rerbr_car_physics::air`). Before: aero uses 1.225; the engine model takes pressure and temperature but gets ISA.
   AC links both to ambient temperature (and a CSP-free default 20 °C). Fix: pass the world's pressure and
   temperature to `aero.rs` and the engine inputs. Verify: a hot-day and a high-altitude run lose torque and drag
   in proportion (6 % per 1000 m for naturally aspirated).
6. **Torque-biasing diff preload semantics.** See section 4's numeric check: preload is a floor per side in ours
   (difference 2·preload, not additive) and additive in AC (difference = preload + power term). If our lock numbers
   come from AC data the preload is off by up to a factor 2 at rest and under-counted under load. Fix: decide per
   source, then in `BuiltDiff::impulse` make the transfer (preload + x·|T_in|)/2 for AC-sourced diffs and keep the max
   for NGP; add a `source` check as the efficiency code does. Verify: a unit test of the Golf numbers above; a split-μ
   launch where the axle difference at zero throttle equals the preload; no change for NGP-source cars (gate).
7. **Handbrake and service brake sum (DONE, `wheel_brake_torque`).** Ours adds the handbrake to the service torque on the rear; AC takes the larger.
   A rally handbrake turn at speed over-brakes the rears in ours. Fix: max(service, handbrake) per rear wheel. Verify: a
   handbrake turn test, rear wheels locked either way, with the deceleration within 5 % of the handbrake torque alone.
8. **Viscous diffs and AWD2 couplings from a guess.** `VISCOUS_TIME_S` = 3 s tuned globally, where AC's data gives a ramp and
   a maximum (`[AWD2] CENTRE_RAMP_TORQUE/MAX_TORQUE`). Fix: the `Coupling` kind (min(ramp·|Δω|, max)). Verify: the ST185 launch
   on gravel, centre transfer matches AC's recorded torque.
9. **No downshift over-rev protection or ABS.** Aids by design; gameplay's gear logic can refuse an over-rev (AC: limiter + overrev).
   Verify with a downshift from 7000 rpm in 2nd to 1st.

## 10. Uncertain

- Our preload semantics (rank 6) rest on how the core states preload for an AC car; the NGP floor's units are open.
- Our ranking of brake fade by "driving impact" is an estimate: for a 20–30 km stage with an engine-braking driver it may be small.
- AC's performance curves are per-car data; there is no unmodded number we can copy for NGP cars. Any fade or camber
  curve must come from published sources, not from AC's files.
- I did not run AC (`car_oracle` needs `acs.exe` under Windows). All AC statements are from rustyAC's code, which claims
  bit-exactness to acs.exe.
- Not checked: AC's `step_4wd`/`step_4wd_new` in detail (as in `ac-physics-driveline.md`), rustyAC's suspension and body
  (the chassis worker's part), and `loose.rs` (AC has no loose-surface model).
