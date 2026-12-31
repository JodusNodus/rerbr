# Physical engineering reference

[Player guide and current version](experimental-physics.md#recent-changes) ·
[Decisions and limits](../notes/physics-decisions.md) · [Evidence by subsystem](../notes/physical-realism.md) ·
[What each number rests on](../notes/physics-numbers.md) · [NGP step](physics-map.md)

Use this page for the path from an input to a force and the test that can catch a regression.
The [design history](../notes/physical-car.md) contains earlier implementations.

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
| Inflation | Each wheel’s [starting pressure](#what-each-setup-key-does) is gauge Pa after warmers. [The gas model](../notes/tyre-catalogue.md#starting-pressure) scales absolute pressure with carcass temperature in K at constant volume. [Force terms](../crates/rerbr-tyre-model/src/pressure.rs) use gauge kPa against the catalogue calibration. | [GT86 and stage checks](../notes/gt86-replay.md#starting-pressures-for-rally-cars). Gas temperature is estimated. Existing heat transfer and peak adhesion laws remain. Snow has no thermal model. |
| Water and bumps | [Water](../crates/rerbr-water/src/lib.rs) supplies wetness and extra depth in m. [Wake](../crates/rerbr-car-physics/src/wake.rs) reduces water in a leading wheel's track. [Bumps](../crates/rbr-world/src/bumps.rs) perturb both height and slope. | [Water map](../notes/water.md). Vary film, puddle depth and speed independently. The procedural roughness is an estimate. |

**Worked example — load sensitivity.** Let r = Fz / Fref. On hard ground the friction multiplier
in `brush::load_factor` is r^(n−1) for r ≥ 1 and 1 + (1−n)(1−r) below. With lateral n = 0.87
and 1 kN on a 4 kN reference, the multiplier is 1.0975. Multiplying by the quarter load gives
about 27% of the reference force before the rest of the brush calculation. The
[protected outcome](../notes/physics-decisions.md#protected-outcomes) measures a ratio of
**peak friction** after that calculation. [Four road tyre datasets and the GT86 replay](../notes/gt86-replay.md#held-on-the-real-motion)
explain why the old extrapolation was replaced.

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
| [Suspension](../crates/rerbr-car-physics/src/suspension.rs) and [kinematics](../crates/rerbr-car-physics/src/kinematics.rs) | Each hub is a mass of its own between the tyre's vertical spring and its suspension. [The axle's points](#how-an-axle-is-built) decide where the wheel goes and how its forces reach the body. A linear spring segment has ΔF = k Δx (N/m × m). Damping uses the spring's speed in m/s, with separate bump and rebound slopes and a knee in each. | [Statics](../crates/rerbr-car-physics/tests/validation_static.rs), [ride modes](../crates/rerbr-car-physics/tests/validation_ride.rs), [hubs](../crates/rerbr-car-physics/tests/validation_wheel.rs) and [handling](../crates/rerbr-car-physics/tests/validation_handling.rs). Wheel rate is spring rate over the square of the motion ratio. |
| [Bushings](cars.md#experimental-suspension-bushings), experimental | Without them every joint is rigid. With them the load at the hub, beyond the standing car's, moves and turns the wheel by one linear matrix, delayed by a time constant. The static rig holds rack and travel. | [Two simulated wishbones](../crates/rerbr-car-physics/tests/bushings/race.rs) agree. A [measured five-link rig](../notes/physical-realism.md#misses-no-row-holds) does not. |
| Steering | The rack goes where the steering wheel puts it, by `rack_travel_per_turn`. Its torque is each force's moment about the wheel's own steering line, plus the force along that line where the line moves (multilink). The column has no inertia, friction, give or assistance. On road cars the wheel has 0.05 kg·m², the column 0.15 to 0.3 N·m of friction and the torsion bar 1 to 2.5 N·m/° (`dellamico-2013-hydraulic-power-steering-pressure-control`, `grondahl-2018-epas-functional-model`). Changing feedback changes only what the driver feels. | [Steering geometry](../crates/rerbr-car-physics/tests/validation_steering.rs), [steering torque](../crates/rerbr-car-physics/tests/validation_steer_torque.rs), [live feedback](../crates/rbr-standalone/src/physics/physical/ffb.rs), [driver controls](force-feedback.md) |
| [Brakes](../crates/rerbr-car-physics/src/brakes.rs) | Pressure × effective area gives force. Radius and pad friction turn it into torque. Heating power is the magnitude of brake torque × angular speed in W. Convection and radiation cool the disc. | [Repeated stops and descents](../crates/rerbr-car-physics/tests/validation_brakes.rs). Separate pad fade from a falling tyre limit. |
| [Driveline](../crates/rerbr-car-physics/src/driveline/mod.rs) | Ratios map shaft speeds and torques. Efficiency acts in the direction of power flow. [Differential coupling](../crates/rerbr-car-physics/src/driveline/diff.rs) depends on type, preload, power and coast settings or maps. | [Driveline tests](../crates/rerbr-car-physics/tests/validation_driveline.rs), [setup effects](#what-each-setup-key-does). Compare wheel speeds and input torque before blaming tyre slip. |
| [Engine](../crates/rbr-engine/src/realistic.rs) | The full-load curve constrains steady torque at 20 °C and 101325 Pa. At fixed pressures, [cylinder air mass](../notes/engine-model.md#intake-temperature) varies as 1/√T (K) without a simulated turbo. For a [cable throttle](../notes/part-throttle.md#cable-linkage-trials) feeding one plenum, the car can specify each bore and its shaft travel against pedal position. Open areas add in parallel. With [a throttle per cylinder](../notes/engine-model.md#individual-throttles) each cylinder draws through its own bore during its intake stroke, a quarter of the cycle, so a part opening passes less than the same area would before a plenum. Those shafts follow the pedal directly, a guess. A car can state its throttle, cylinders, compression ratio, idle control and turbocharger's fittings, as all of ours do. [Its group and year](../notes/engine-model.md#class-classrs) fill in what an imported car leaves out. Airflow, turbo speed, engine control and friction determine the transient. Shaft power in W is torque in N·m × speed in rad/s. | [Engine response](../crates/rerbr-car-physics/tests/engine_response.rs), [bench evidence](../notes/engine-model.md#against-measured-engines). [Part-throttle checks](../notes/part-throttle.md) separate pedal mapping, intake pressure and torque after a lift, and set the individual throttles against [two race cars' logs](../notes/part-throttle.md#individual-throttles-against-the-race-logs). [Slow sweeps](../notes/part-throttle.md#picking-up-the-pedal-in-our-cars) expose fuel resumption near 2%. The [turbo air balance](../notes/engine-model.md#intake-temperature) preserves stored mass when temperature changes. The pipe and manifold share one estimated charge temperature. |
| [Anti-lag](../crates/rbr-engine/src/ecu.rs) | Above 45% of the rev limit after more than 30% pedal, extra air, firing cut, enrichment and boost control fade together from 10 to 12% pedal. Ignition timing limits work from excess charge, easing that limit from 20 to 30%. Only a recent anti-lag air request enables that limit. The three-second timer phases out air before ignition control. | [Engine tests](../crates/rbr-engine/tests/model.rs) check rising torque, partial lifts and fuel cut. [Wheel force and pedal recordings](../notes/part-throttle.md#anti-lag-release-in-0167) test the transition. The map and the unboosted airflow reference are estimates. |
| [Launch control](../notes/engine-model.md#launch-control) | A rally stage countdown arms turbo cars with anti-lag. Above 90% pedal the cap is 78% of the rev limit, an estimate from World Rally crews. The mode ends one second after a wheel or the car reaches 10 km/h in either direction, the FIA's rule as Škoda's R5 manuals give it. | [Engine tests](../crates/rbr-engine/tests/model.rs) cover engagement, lift and motion. The [live start](../crates/rbr-standalone/src/live/tests/launch.rs) covers waiting at GO, stopping and restarting. |
| [Aero](../crates/rerbr-car-physics/src/aero.rs) | Along each axis drag is −½ρ CdA v\|v\|. Axle downforce scales with density and forward speed squared. Density is in kg/m³ and area in m². | [Air tests](../crates/rerbr-car-physics/tests/air.rs), [aero estimates](../notes/physical-realism.md#aerodynamics). Check the source of the front downforce before applying any pack correction. |
| [Damage](../crates/rerbr-car-damage/src/lib.rs) | Contacts feed impact zones and wheel loads. Leaks, bent parts, heat and drivetrain failures feed back into the car. | [Effects tests](../crates/rerbr-car-physics/tests/damage_effects.rs), [damage evidence](../notes/physical-damage-review.md). Compare contact geometry before adjusting a failure threshold. |

### How an axle is built

[`build.rs`](../crates/rerbr-car-physics/src/build.rs) solves each wheel's linkage once and stores it as a
[table](../crates/rerbr-car-physics/src/kinematics.rs): wheel centre, spin axis and steering line over the spring's travel `q` and a second
argument. That is the rack's travel, or the other wheel's on a twist beam and a live axle. The step only reads the table, so
a kind of suspension is whatever fills it (`Kinematics::strut` and its neighbours).

- **Which one runs.** A kind whose points are missing or do not close runs on what the points left allow, at worst straight up
  and down. `Car::unlike_stated` says so on the setup page and in the drive's log.
- **Loads.** No roll centre, anti-dive or anti-squat is stated anywhere. The road's force acts on the body at the contact patch
  and works on the hub's travel along the path of that contact point. The path decides how much the links carry past the
  spring: the same roll centre as drawn from the instant centres. A brake holds the wheel to its carrier, so its torque works
  on the travel too. A driveshaft's torque reacts on the body, on a live axle on the axle itself.
- **Rates.** Springs, dampers, stops and bars are per metre of `q`. A fallback from [`defaults.rs`](../crates/rerbr-car-physics/src/defaults.rs) is stated
  at the wheel and enters times the motion ratio squared. A stated `motion_ratio_at_init` scales the table to it.
- **At rest.** `static_camber_deg` and `static_toe_deg` are the wheels' with the car standing. The points of a double wishbone,
  a multilink and a live axle are the standing car's and include both. The other kinds hang at `at_init`, and the build turns
  them until they stand as stated: camber on the spin axis, toe there too or on a steered strut's tie rod.
- **Past its reach** a linkage's path goes straight on. `Kinematics::extrapolated` counts those poses. Between the
  stops there should be none.
- **Left out on every axle:** the turning inertia of a carrier, and what a spinning wheel does to its carrier. That part turns
  the whole body instead.

| Kind | Built from | Movement and loads | Known limits |
| --- | --- | --- | --- |
| Strut | `suspension[w]`: lower arm's pivot and axis, top mount, rack end and axis. `at_init`: ball joint, slide axis, tie rod joint | The arm swings, the strut slides through its mount and the tie rod sets the turn. Camber gain, bump steer and Ackermann follow | The top mount is rigid |
| Straight path | The wheel's place and motion ratio. In front the steering arm or `road_wheel_lock_rad`, and caster, kingpin inclination and scrub if stated | The wheel goes straight up the body. Both front wheels steer by the same angle about the stated line | No camber gain, bump steer or Ackermann. The roll centre lies on the ground |
| Double wishbone | `axle_geometry[a]`: `hardpoints` with the upper arm, `hardpoints_origin`, `track` | The spring sits on the lower arm, which steering leaves where it is. So the wheel rises or drops as the kingpin leans | With its arms or tie rod nearly in line the path steepens without end. Over 1.6 m per metre it goes straight on |
| [Multilink](cars.md#multilink-suspension-in-physical) | `axle_geometry[a]`: `wheel_links`, `hardpoints_origin`, `track` | Five fixed lengths place the carrier. The steering line moves with travel and rack, so a steered axle keeps three times the rack steps | Steering holds the first lower link's outer height, a guess that the spring sits there. Damage moves the lower pair or the upper pair of links as one, a guess |
| Twist beam | `suspension[w]`: the arm's bush and axis. `axle_geometry[1]`: `beam_shear_centre`, `beam_torsional_stiffness` | Each wheel swings about its bush. The beam's twist is an anti-roll bar of K/track² at the wheels. A difference in travel yaws both wheels alike: roll steer | The bushes are rigid, so side force does not steer the axle. [Which way roll steers it](../notes/physical-realism.md#misses-no-row-holds) is in doubt |
| Swing axle | `suspension[w]`: `lower_arm_pivot` and `_axis`, the line through the joint at the final drive and the radius arm's mount | The wheel stays square to its half axle, so camber follows ride height. Side force lifts the car by the joint's height over the half axle's length | `path_ratio` may not be held above zero: a floor of half the wheel's load takes that lift away |
| Semi-trailing arm | The same two fields, the line through the arm's two bushes | The line's sweep sets the camber and toe gained in bump, its fall towards the middle the roll centre | Compliance only as a whole wheel's, not a bush at a time |
| Live axle, rear only | `axle_geometry[1]`: `axle_links`, `track`, `hardpoints_origin`, `spring_base` | One rigid piece. The two travels set its height and lean, the links' lengths the rest, by least squares. A force on one wheel moves both. Springs stand `spring_base` b apart: roll stiffness k b²/2. The final drive's reaction works on the links, the propeller shaft's torque presses the left wheel down | Links that miss a joint by over 15 mm are refused. No steered live axle, no wind-up or side give of leaf springs, no roll stiffness from bushes, no bent links. Its mass sits at the wheels, so it is a little lazy in roll |

[`validation_multibody.rs`](../crates/rerbr-car-physics/tests/validation_multibody.rs) drives each kind but the straight path beside
the same car as free bodies held by joints, and says what it cannot see. [`benchmarks.rs`](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs)
holds multilinks to published ones, [`wishbone.rs`](../crates/rerbr-car-physics/tests/wishbone.rs) double wishbones to a second solver,
[`live_axle.rs`](../crates/rerbr-car-physics/tests/live_axle.rs) live axles to textbook mechanics, and the unit tests beside the table the one-arm axles.
After a change, look at the car's own figures: `cargo run -p rerbr-car-physics --example handling_probe -- car.json figures`.

### What each setup key does

A setup's keys are paths in the car's core. The setup page lists those the car gives a range
([`meta`](../crates/rbr-launcher/src/setup_page/physical.rs)) and shows the [figures](../crates/rerbr-car-physics/src/figures.rs) of the edited car
beside them. `<w>` is LF, RF, LR or RR, `<a>` front or rear, `<d>` centre, front or rear.

| Key | In our car |
| --- | --- |
| `corners.<w>.spring_rate`, `helper_spring_rate`, `helper_spring_span` | N/m along the spring. The helper works in series until its span is used up. They set ride frequency and, with the bars, each axle's share of the roll |
| `corners.<w>.spring_free_strut_length` | Ride height. Longer raises the body and its centre of gravity, about millimetre for millimetre on the Golf, and leaves less droop. `platform_height` is not a ride setting: alone it lowers the car |
| `corners.<w>.bump_stop_rate`, `bump_stop_packers` | The rubber's rate and how much sooner it touches. The ride height stays |
| `corners.<w>.bump_damping`, `rebound_damping`, `fast_bump_damping`, `fast_rebound_damping`, `fast_bump_threshold` | Slope below and above a speed of the spring. No heat, no fade |
| `axles.<a>.anti_roll_bar` | N/m of difference in travel. A twist beam's own stiffness comes on top |
| `axles.<a>.static_camber_deg` | Moves the tyre's thrust and its peak, which falls with the square of the lean to the road ([`camber.rs`](../crates/rerbr-tyre-model/src/camber.rs)). A degree or two in front pays in corners and costs in braking. Heat across the tread is not modelled |
| `axles.<a>.static_toe_deg` | Per wheel, positive inward. Drag, heat and wear follow from the slip |
| `suspension.<w>.axle_inclination`, `tie_rod_length`, `top_mount_choice` | Camber, toe and top mount of an NGP import. The [importer](../crates/rbr-ngp-car/src/player.rs) poses its links again |
| `corners.<w>.tyre_start_pressure` | Gauge Pa at the start, after any warmers, 100 to 350 kPa. Within the car's own range where it gives one. A car or a saved setup that states only a running pressure starts 20 kPa under it on tarmac and gravel, for the warming, a guess ([`catalogue.rs`](../crates/rerbr-car-physics/src/catalogue.rs)) |
| `brakes.max_pressure.<a>`, `brakes.front_share` | Torque at full pedal and its split. A stop at a g locks both axles together at the front share b/L + a h/L (b from the centre of gravity to the rear axle, h its height, L the wheelbase). The handbrake has a torque of its own and no key |
| `driveline.diffs.<d>.preload_torque`, `scale_torque`, `viscous_torque`, `lock_power`, `lock_coast` | What holds the two sides together, by the [kind of differential](../crates/rerbr-car-physics/src/driveline/diff.rs). A mapped one takes the largest of its throttle, brake and speed maps. `handbrake_release`, centre only: the pull from which it opens |
| `driveline.gear_set_choice`, `driveline.final_drive` | Which stated set of gears, and the final ratio |
| `steering.steering_wheel_lock_rad` | How far the steering wheel turns, and with it the rack's travel at full lock |

The tyre type is the race's choice, not a setup's. Nothing sets anti-lag, brake ducts or pads.

## Reproducing a result

From the repository root, use the [development setup](development.md#test-data) and run the
smallest relevant check. For the car tests, `scripts/checks-car.sh` supplies the published Golf.

| Question | Command |
| --- | --- |
| Are the tyre pairs within their evidence bands and Classic shares? | `cargo test -p rerbr-car-physics --test all tyre_ranges -- --nocapture` |
| Did the steady brush or combined slip change? | `cargo test -p rerbr-car-physics --test all validation_tyre` |
| Did any recorded output move, including a protected decision? | `cargo test -p rerbr-car-physics --test all outcomes` |
| Do ride frequency and damping still agree with mechanics? | `cargo test -p rerbr-car-physics --test all validation_ride` |
| How closely do five links follow the rig, published curves and joint model? | `cargo test -p rerbr-car-physics --test all multilink -- --nocapture` |
| What does bushing compliance change under braking and lateral force? | `cargo test -p rerbr-car-physics --test all bushing -- --nocapture` |
| Does the calibrated GT86 predict yaw on held-out track days? | [Build the replay and supply the logs](../notes/gt86-replay.md#calibrated-track-car), then `scripts/heavy.sh python3 harness/gt86_replay.py --compare` |
| How do steering, rear toe and tyre heat affect the same turns? | [GT86 component trials](../notes/gt86-replay.md#component-trials) with `scripts/heavy.sh python3 harness/gt86_trials.py suspension tyres weather fill`. The replay can also hold pressure fixed, specify measured fills and vary skin conduction. |
| Do driving traces still match? | `scripts/gate.sh` for Physical and `./dev ngp-gate` for NGP |

A passing regression check proves repeatability against its baseline. For accuracy, identify
which data set a parameter was fitted to and compare against an independent one. See the
[evidence grades](../notes/physical-realism.md#evidence-kinds), [locked outcomes](../notes/verification.md#locked-outcomes)
and [way of working](development.md#working-on-the-physics).
