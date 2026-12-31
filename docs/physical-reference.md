# Physical engineering reference

[Player guide and current version](experimental-physics.md#recent-changes) ·
[Decisions and limits](../notes/physics-decisions.md) · [Evidence by subsystem](../notes/physical-realism.md) ·
[What each number rests on](../notes/physics-numbers.md) · [NGP step](physics-map.md)

Use this page for the path from an input to a force and the test that can catch a regression.
The [design history](../notes/physical-car.md) and [validation notebook](../notes/physical-car-validation.md)
contain earlier implementations. A result there belongs to the revision and test conditions beside it.

## From file to wheel

1. A [car spec](cars.md) supplies a physical core, a surface variant and a default setup. Physical
   applies the player's JSON setup over that base. An NGP import can supply values and provenance.
   The solver reads the core alone. See [setup resolution](../notes/physical-car.md#setups-phys-setups-spec-format-phys-spec-setup-files)
   and the [construction code](../crates/rerbr-car-physics/src/build.rs).
2. The [catalogue](../crates/rerbr-tyre-model/src/catalogue.rs) maps a set and kind to a tyre.
   The [car adapter](../crates/rerbr-car-physics/src/catalogue.rs) fits the car's dimensions and
   pressure. [Type files](../data/tyres) hold the calibration. [Sources](../data/tyres/SOURCES.md)
   separate measured inputs, derived numbers and guesses. A missing car value may select a
   [documented fallback](../crates/rerbr-car-physics/src/defaults.rs).
3. The [world contract](../crates/rerbr-car-contract/src/lib.rs) supplies controls and ground queries.
   In the solver, the ISO car axes point forward, left and up. The contract body axes
   point left, back and up. [Axis conversion](../crates/rerbr-car-physics/src/support.rs) matters for steering and telemetry. Positive steering input turns right. Forces
   are in N, torques in N·m, distances in m, speeds in m/s and angular rates in rad/s.
   The tyre adapter converts spec pressure from Pa to kPa. Tread temperatures are in °C.

## One step

[Live integration](../crates/rbr-standalone/src/physics/physical/car.rs) calls the car once per
game step. The game can run at 1/720 s. The [pad and autopilot step](../crates/rerbr-car-physics/src/support.rs)
is 0.007 s. Record the actual time step when comparing runs. The order below follows
[`Car::advance`](../crates/rerbr-car-physics/src/car/step.rs).

| Order | What changes | Read or test |
| --- | --- | --- |
| 1 | Advance leaks, move the rack, sample air and retain the opening pose and wheel travels. | [Air](../crates/rerbr-car-physics/src/air.rs), [flat tyres](../crates/rerbr-car-physics/tests/flat_tyre.rs) |
| 2 | Find ground and obstacles. Advance the hubs in four substeps, then evaluate geometry and loads at the new travel. | [Hubs](../crates/rerbr-car-physics/src/car.rs), [obstacles](../crates/rerbr-car-physics/src/obstacle.rs), [ride tests](../crates/rerbr-car-physics/tests/validation_ride.rs) |
| 3 | Resolve each tyre's contact velocity, spin and load into forces and moments. | [Wheel](../crates/rerbr-tyre-model/src/wheel.rs), [tyre tests](../crates/rerbr-car-physics/tests/validation_tyre.rs) |
| 4 | Solve the driveline, brakes and wheel spins with those forces. Include the wheels' reaction torque this step. | [Solve](../crates/rerbr-car-physics/src/driveline/state/solve.rs), [angular momentum](../crates/rerbr-car-physics/tests/wheel_momentum.rs) |
| 5 | Sum body loads and moments, then advance the body. The game also resolves contacts and applies damage through its adapter. | [Conservation](../crates/rerbr-car-physics/tests/validation_conservation.rs), [contacts](../crates/rbr-standalone/src/physics/contacts.rs), [damage](../crates/rbr-standalone/src/physics/physical/damage.rs) |

## Tyre and road

### Reading a grip number

For one steady wheel, μᵧ = |Fᵧ| / Fz and μₓ = |Fₓ| / Fz. Compare like quantities.
The [catalogue rig](../crates/rerbr-car-physics/tests/common/rig.rs) sweeps 0.5° to 45° in 0.5°
steps for the side peak and braking slip up to 0.8 in steps of 0.02 for the brake peak. A
separate sample at −1 measures locked grip. The usual
conditions are a new tyre at reference size, 4,000 N and 60 km/h. The rig's degree inputs and
dimensionless slip ratio use negative slip for braking. A catalogue adhesion input can exceed
the measured peak. A car's lateral acceleration in g includes load distribution, aerodynamic
forces and which wheels actually reach their peak.

| Input | Rule and units | Evidence or limitation |
| --- | --- | --- |
| Surface | [Grip rows](../crates/rerbr-tyre-model/src/grip.rs) start on a reference material. Friction, wetness and layer depth in m determine the level. A tyre across two grounds uses their separate shares. | [Ranges and mixed contacts](../notes/tyre-realism.md). A material number alone cannot specify standing water. |
| Hard ground | [Brush](../crates/rerbr-tyre-model/src/brush.rs) adhesion gives way to sliding within the patch. Longitudinal and lateral slip share a friction ellipse. [Bore](../crates/rerbr-tyre-model/src/bore.rs) adds a moment from turning the patch. | [Post-peak measurements](../notes/tyre-evidence.md#the-fall-past-the-side-peak) are proxies. Test slip curves as well as peak values. |
| Loose ground | [Shear](../crates/rerbr-tyre-model/src/loose.rs) builds with displacement. A near-locked wheel on gravel adds a depth-dependent braking force. | [Gravel](../notes/physical-realism.md#tyre-on-gravel) and [snow](../notes/physical-realism.md#snow-and-ice) use different longitudinal laws. |
| Stage start | Cold starts at ambient. [Warmers](../crates/rbr-launcher/src/settings/tyres.rs) heat to 35 °C. [Stage preparation](../crates/rbr-standalone/src/car_tests.rs) caps older requests before applying the ambient floor. | [Rally rules and Auto compound choice](../notes/tyre-catalogue.md#stage-temperatures-0133). The initial temperature through the whole tyre is an estimate. |
| Temperature and wear | [Tread](../crates/rerbr-tyre-model/src/tread.rs) and [heat transfer](../crates/rerbr-tyre-model/src/thermal.rs) account for heat at the surface, tread and carcass. Wear volume scales with dissipated work in J. | [Temperature, pressure and wear](../notes/physical-realism.md#tyre-catalogue-temperature-wear-pressure). Temperature scaling follows the rubber contact share. Wear coefficients are estimates. |
| Inflation | Each wheel’s [starting pressure](../notes/physical-setup.md) is gauge Pa after warmers. [The gas model](../notes/tyre-catalogue.md#starting-pressure) scales absolute pressure with carcass temperature in K at constant volume. [Force terms](../crates/rerbr-tyre-model/src/pressure.rs) use gauge kPa against the catalogue calibration. | [GT86 pressure trials](../harness/gt86_trials.py). Gas temperature is estimated. Existing heat transfer and peak adhesion laws remain. Snow has no thermal model. |
| Water and bumps | [Water](../crates/rerbr-water/src/lib.rs) supplies wetness and extra depth in m. [Wake](../crates/rerbr-car-physics/src/wake.rs) reduces water in a leading wheel's track. [Bumps](../crates/rbr-world/src/bumps.rs) perturb both height and slope. | [Water map](../notes/water.md). Vary film, puddle depth and speed independently. The procedural roughness is an estimate. |

**Worked example — load sensitivity.** Let r = Fz / Fref. On hard ground the friction multiplier
in `brush::load_factor` is r^(n−1) for r ≥ 1 and 1 + (1−n)(1−r) below. With lateral n = 0.87
and 1 kN on a 4 kN reference, the multiplier is 1.0975. Multiplying by the quarter load gives
about 27% of the reference force before the rest of the brush calculation. The
[protected outcome](../notes/physics-decisions.md#protected-outcomes) measures a ratio of
**peak friction** after that calculation. Four published road tyre sets, named beside `load_factor`, set the part below the
reference.

### Isolating a tyre change

For the [wetness sweep](../notes/tyre-realism.md#speed-wetness-and-standing-water) the full
wets' lateral and longitudinal adhesion increase by the fraction 0.075 d(1 + d)/2, with d the
shared damp weight. It peaks at wetness 0.25 and vanishes at both endpoints. The hard-ground
brush uses the same longitudinal adhesion for braking and drive. It takes sliding friction on
both axes from `brake × locked`, so the grip table divides the locked ratio by the adhesion
factor. The brush still blends in a little adhesion at full slip.

In [the rig example](../crates/rerbr-car-physics/examples/tyre_rain.rs) `uncorrected` removes
the tyre-specific adjustment, `lateral` keeps the 0.1.60 side correction alone and the `x`
trials vary longitudinal adhesion while retaining that same side curve. The `both` trials
apply the indicated percentage to both axes on a copy of the dry-pattern tyre.

Start with the same tyre size, load, camber, pressure, tread state, speed and road. Sweep steering
slip and braking slip separately, then together. Compare initial slope, peak, 15° and 30° falloff,
locked force and aligning moment. Repeat at low and high load. Hold dry and saturated endpoints
while studying damp grip. Test another tyre on the same road and the same tyre on another road.

For a flat-road reference, sum independent wheel peaks at the chosen Fz values and divide by
vehicle weight. State whether the loads include aero. This is a reference for those loads and
conditions. A stage can have different normal loads, camber, slope, banking, surface and line.
An apparent excess in GPS acceleration warrants checking those inputs before changing grip.
The [WRC comparisons](../notes/tyre-realism.md#checking-the-road-assumption) vary the road
with the same tyres, then look for excess on two passes of the same bend with two GPS methods.
At [Puhoi](../notes/tyre-realism.md#banking-at-puhoi), compare the inward slope needed to
remove that excess with independent terrain surveys. Check for verges before using a cross-section.
An apparent shortfall in a steering ramp may come from the front axle saturating first. Compare
front and rear use, steering, speed, slip and wheel loads before changing the tyre.

## Chassis and controls

| System | Working rule | How to challenge it |
| --- | --- | --- |
| [Suspension](../crates/rerbr-car-physics/src/suspension.rs) and [kinematics](../crates/rerbr-car-physics/src/kinematics.rs) | Geometry sets wheel pose and motion ratio. A linear spring segment has ΔF = k Δx (N/m × m). Damping uses shaft speed in m/s and separate bump and rebound slopes. | [Statics](../crates/rerbr-car-physics/tests/validation_static.rs), [ride modes](../crates/rerbr-car-physics/tests/validation_ride.rs) and [handling](../crates/rerbr-car-physics/tests/validation_handling.rs). Wheel rate differs from spring rate. |
| [Multilink](cars.md#multilink-suspension-in-physical) | Five fixed lengths locate each upright at a given travel. Holding the first lower joint at fixed height approximates fixed spring length when steering. Rack torque includes force along the moving steering axis times its translation per radian. | [Shared ball joints reproduce double wishbones](../crates/rerbr-car-physics/tests/multilink.rs). [Rig, published geometries and independent joint model](../notes/physical-car-validation.md#published-five-link-suspensions) check wheel paths, roll centres, loads and steering. The base linkage assumes rigid joints. |
| [Bushings](cars.md#experimental-suspension-bushings), experimental | Forces and moments at the hub change position and alignment about the design load. Spring modes share a damping time constant on each axle. The static rig holds rack and travel. | [Two wishbone simulations and a five-link rig](../notes/physical-car-validation.md#suspension-bushing-trial). The measured five-link recession remains unresolved. The [GT86 replay](../harness/gt86_replay.py) estimates front yaw compliance from driving behaviour. The rate is a guess. |
| Steering | Steering linkage and tyre moments determine rack torque. Changing feedback changes the output to the wheel. | [Steering torque](../crates/rerbr-car-physics/tests/validation_steer_torque.rs), [live feedback](../crates/rbr-standalone/src/physics/physical/ffb.rs), [driver controls](force-feedback.md) |
| [Brakes](../crates/rerbr-car-physics/src/brakes.rs) | Pressure × effective area gives force. Radius and pad friction turn it into torque. Heating power is the magnitude of brake torque × angular speed in W. Convection and radiation cool the disc. | [Repeated stops and descents](../crates/rerbr-car-physics/tests/validation_brakes.rs). Separate pad fade from a falling tyre limit. |
| [Driveline](../crates/rerbr-car-physics/src/driveline/mod.rs) | Ratios map shaft speeds and torques. Efficiency acts in the direction of power flow. [Differential coupling](../crates/rerbr-car-physics/src/driveline/diff.rs) depends on type, preload, power and coast settings or maps. | [Driveline tests](../crates/rerbr-car-physics/tests/validation_driveline.rs), [setup effects](../notes/physical-setup.md). Compare wheel speeds and input torque before blaming tyre slip. |
| [Engine](../crates/rbr-engine/src/realistic.rs) | The full-load curve constrains steady torque at 20 °C and 101325 Pa. At fixed pressures, [cylinder air mass](../notes/engine-model.md#intake-temperature) varies as 1/√T (K) without a simulated turbo. For a [cable throttle](../notes/part-throttle.md#cable-linkage-trials) feeding one plenum, the car can specify each bore and its shaft travel against pedal position. Open areas add in parallel. With [a throttle per cylinder](../notes/engine-model.md#individual-throttles) each cylinder draws through its own bore during its intake stroke, a quarter of the cycle, so a part opening passes less than the same area would before a plenum. Those shafts follow the pedal directly, a guess. A car can state its throttle, cylinders, compression ratio, idle control and turbocharger's fittings, as all of ours do. [Its group and year](../notes/engine-model.md#class-classrs) fill in what an imported car leaves out. Airflow, turbo speed, engine control and friction determine the transient. Shaft power in W is torque in N·m × speed in rad/s. | [Engine response](../crates/rerbr-car-physics/tests/engine_response.rs), [bench evidence](../notes/engine-model.md#against-measured-engines). [Part-throttle checks](../notes/part-throttle.md) separate pedal mapping, intake pressure and torque after a lift, and set the individual throttles against [two race cars' logs](../notes/part-throttle.md#individual-throttles-against-the-race-logs). [Slow sweeps](../notes/part-throttle.md#picking-up-the-pedal-in-our-cars) expose fuel resumption near 2%. The [turbo air balance](../notes/engine-model.md#intake-temperature) preserves stored mass when temperature changes. The pipe and manifold share one estimated charge temperature. |
| [Anti-lag](../crates/rbr-engine/src/ecu.rs) | Above 45% of the rev limit after more than 30% pedal, extra air, firing cut, enrichment and boost control fade together from 10 to 12% pedal. Ignition timing limits work from excess charge, easing that limit from 20 to 30%. Only a recent anti-lag air request enables that limit. The three-second timer phases out air before ignition control. | [Engine tests](../crates/rbr-engine/tests/model.rs) check rising torque, partial lifts and fuel cut. [Wheel force and pedal recordings](../notes/part-throttle.md#anti-lag-release-in-0167) test the transition. The map and the unboosted airflow reference are estimates. |
| [Launch control](../notes/engine-model.md#launch-control) | A rally stage countdown arms turbo cars with anti-lag. Above 90% pedal the cap is 78% of the rev limit, an estimate from World Rally crews. The mode ends one second after a wheel or the car reaches 10 km/h in either direction, the FIA's rule as Škoda's R5 manuals give it. | [Engine tests](../crates/rbr-engine/tests/model.rs) cover engagement, lift and motion. The [live start](../crates/rbr-standalone/src/live/tests/launch.rs) covers waiting at GO, stopping and restarting. |
| [Aero](../crates/rerbr-car-physics/src/aero.rs) | Along each axis drag is −½ρ CdA v\|v\|. Axle downforce scales with density and forward speed squared. Density is in kg/m³ and area in m². | [Air tests](../crates/rerbr-car-physics/tests/air.rs), [aero estimates](../notes/physical-realism.md#aerodynamics). Check the source of the front downforce before applying any pack correction. |

## Damage

[Contacts](../crates/rbr-standalone/src/physics/contacts.rs) find what the body hits,
[`crush`](../crates/rerbr-contacts/src/crush.rs) says how deep, the [damage crate](../crates/rerbr-car-damage/src/lib.rs)
runs the game's rules on that and [`Effects`](../crates/rerbr-car-physics/src/damage.rs) says what the damaged parts do to
the car. The [glue](../crates/rbr-standalone/src/physics/physical/damage.rs) joins them each step.

- **State.** The game's own damage words. The HUD, the dents, the sounds, the service park and `--damage-in` and
  `--damage-out` read the physical car as they read NGP's.
- **Size of a hit.** The depth it crushes, told once as the hit begins, though the body then gives to it for some 50 ms.
  The parts' thresholds are read as hits on a 0.219 m pole. A part that several body points reach takes the deepest, once.
- **Place.** The car model's zone maps name the part behind a body point. A model without them takes the hull's octants.
- **Level.** One strength for body, suspension and tyres: Off only dents, Safe is 5 times and Reduced 1.4 times as strong
  as Realistic. A hit can end the engine from Reduced up.
- **Wheels** meet rocks, kerbs and steep faces in each substep of the hub, on the tread or on a side face. The tyre's
  vertical curve pushes the wheel off and its moment goes to the steering. Past the
  [arms' strength](../crates/rerbr-car-physics/src/obstacle.rs) the wheel goes back in the body and the control arm bends.
- **Wheel loads** wear the top mount, the hub and the steering rod by [NGP's rules](../crates/rerbr-car-damage/src/wheel.rs),
  on the quantities NGP's step has. In the top mount's sum a compressing damper counts off, so it is not the force through
  the mount. Measure them at `RERBR_DRIVE_HZ=720`: the headless step of 7 ms averages a landing's spike away.
- **Punctures** come only from a pinch against the [rim](../crates/rerbr-tyre-model/src/flat.rs). Its energy is the crushed
  layer's, and no more than the wheel's own mass brings at its closing speed, about 3.5 m/s to cut. The tyre leaks for
  seconds to a minute and runs on its rim.
- **Engine.** Radiator, water pump and oil feed the [heat model](../crates/rerbr-car-physics/src/driveline/heat.rs). A
  radiator worn up to 0.3 runs hot and holds, past that it leaks. Overheated coolant or oil, or a minute of dry
  bearings, ends the engine.

| Damaged part | What the car does |
| --- | --- |
| Top mount | It sits up to 50 mm off on the body, camber and toe follow |
| Steering rod | Up to 15 mm shorter: toe, and less lock |
| Hub | The wheel wobbles by up to 0.07 rad |
| Control arm | The ball joint sits up to 60 mm back. Broken, the wheel folds, loses its driveshaft and rubs in the arch |
| Driveshaft | The wheel is off the drive. Its stub turns in the differential, so the other wheel gets what the lock holds |
| Differential | Open, unless it was built locked |
| Clutch, gearbox | Less clutch torque; the gear jumps out over 10,000 N·m times what is left of the gearbox |
| Gear actuator, starter, front brake circuit | No more shifts, no restart, no front brakes |
| Door latch | The door swings. Picture only |

On a one-arm rear axle the arm is the link, so its wheel turns with the bend. A live axle does not bend.

What does nothing: no rule writes the damper's or the brake caliper's word, and no zone reaches the cooling hoses, the oil
cooler, the hydraulics and one lamp. A wheel never leaves the car. Body damage changes neither its aero nor its shape for
later contacts. The signs of the hub's and the rod's loads follow the port's axle frame and were never compared with an NGP
drive.

A service mends the gearbox whole on the physical car; the original leaves its factor worn. Tyre wear travels from stage to
stage beside the damage (`--tyre-wear`), because the tyres' words hold their lost air.

[`tests/port.rs`](../crates/rerbr-car-damage/tests/port.rs) holds the rules to the port, [effects
tests](../crates/rerbr-car-physics/tests/damage_effects.rs) and [flat tyres](../crates/rerbr-car-physics/tests/flat_tyre.rs)
hold what they do. The ignored tests of [`damage_probe`](../crates/rbr-standalone/src/physics/damage_probe.rs) drive real
cars into poles, walls, rocks and kerbs. Look at where the contact is before moving a threshold.
[Decisions](../notes/physics-decisions.md#contacts-and-damage).

## Reproducing a result

From the repository root, use the [development setup](development.md#test-data) and run the
smallest check that answers the question. `scripts/checks-car.sh` supplies the published Golf the car tests drive.

| Question | Command |
| --- | --- |
| Are the tyre pairs within their evidence bands and Classic shares? | `cargo test -p rerbr-car-physics --test all tyre_ranges -- --nocapture` |
| Did the steady brush or combined slip change? | `cargo test -p rerbr-car-physics --test all validation_tyre` |
| Did any recorded output move, including a protected decision? | `cargo test -p rerbr-car-physics --test all outcomes` |
| Do ride frequency and damping still agree with mechanics? | `cargo test -p rerbr-car-physics --test all validation_ride` |
| How closely do five links follow the rig, published curves and joint model? | `cargo test -p rerbr-car-physics --test all multilink -- --nocapture` |
| What does bushing compliance change under braking and lateral force? | `cargo test -p rerbr-car-physics --test all bushing -- --nocapture` |
| Does it turn as a real GT86 did on its track days? | `./dev gt86` ([the logs and what they can say](../harness/gt86_replay.py)) |
| How do that car's steering, rear toe, tyre pressure and heat affect the same turns? | `scripts/heavy.sh python3 harness/gt86_trials.py suspension tyres weather targets fill` |
| What does a crash, a rock or a kerb break? | `scripts/heavy.sh cargo test --release -p rbr-standalone damage_probe::matrix -- --ignored --nocapture`, or `obstacles`, `wheels`, `effects`; needs RSF's cars |
| Do driving traces still match? | `./dev gate` for Physical and `./dev ngp-gate` for NGP |

A passing regression check proves repeatability against its baseline. For accuracy, find
which data a number was fitted to and compare against other data. See the
[evidence kinds](../notes/physical-realism.md#evidence-kinds), [locked outcomes](../notes/verification.md#locked-outcomes)
and [way of working](development.md#working-on-the-physics).
