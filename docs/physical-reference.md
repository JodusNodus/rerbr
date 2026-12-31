# Physical engineering reference

[Player guide and current version](experimental-physics.md#recent-changes) ·
[Decisions and limits](../notes/physics-decisions.md) · [Evidence by subsystem](../notes/physical-realism.md) ·
[What each number rests on](../notes/physics-numbers.md) · [NGP step](physics-map.md)

Use this page for the path from an input to a force, how the game drives the car, and the test that can
catch a regression.

## From file to wheel

1. A [car spec](cars.md#carjson) states a physical core, its surface variants and a default setup for each. The
   player's [setup](#setups) goes over that base. An installed NGP pack becomes a spec through its
   [importer](../crates/rbr-ngp-car/src/lib.rs). The solver reads the core alone. See the [construction
   code](../crates/rerbr-car-physics/src/build.rs).
2. The [catalogue](../crates/rerbr-tyre-model/src/catalogue.rs) maps a set and kind to a tyre. The [car
   adapter](../crates/rerbr-car-physics/src/catalogue.rs) fits the car's dimensions and pressure. [Type
   files](../data/tyres) hold the calibration. [Sources](../data/tyres/SOURCES.md) separate measured inputs, derived
   numbers and guesses. A missing car value may select a [documented
   fallback](../crates/rerbr-car-physics/src/defaults.rs).
3. The car meets the game through the [contract](#the-contract). In the solver, the ISO car axes point forward, left
   and up. The contract body axes point left, back and up. [Axis
   conversion](../crates/rerbr-car-physics/src/support.rs) matters for steering and telemetry. Positive steering input
   turns right. Forces are in N, torques in N·m, distances in m, speeds in m/s and angular rates in rad/s. The tyre
   adapter converts spec pressure from Pa to kPa. Tread temperatures are in °C.

## One step

The game calls the car [once per step](#a-game-step) of 1/720 s. The [pad and autopilot
step](../crates/rerbr-car-physics/src/support.rs) is 0.007 s. Record the actual time step when comparing runs. The
order below follows [`Car::advance`](../crates/rerbr-car-physics/src/car/step.rs).

| Order | What changes | Read or test |
| --- | --- | --- |
| 1 | Advance leaks, move the rack, sample air and retain the opening pose and wheel travels. | [Air](../crates/rerbr-car-physics/src/air.rs), [flat tyres](../crates/rerbr-car-physics/tests/flat_tyre.rs) |
| 2 | Find ground and obstacles. Advance the hubs in four substeps, then evaluate geometry and loads at the new travel. | [Hubs](../crates/rerbr-car-physics/src/car.rs), [obstacles](../crates/rerbr-car-physics/src/obstacle.rs), [ride tests](../crates/rerbr-car-physics/tests/validation_ride.rs) |
| 3 | Resolve each tyre's contact velocity, spin and load into forces and moments. | [Wheel](../crates/rerbr-tyre-model/src/wheel.rs), [tyre tests](../crates/rerbr-car-physics/tests/validation_tyre.rs) |
| 4 | Solve the driveline, brakes and wheel spins with those forces. Include the wheels' reaction torque this step. | [Solve](../crates/rerbr-car-physics/src/driveline/state/solve.rs), [angular momentum](../crates/rerbr-car-physics/tests/wheel_momentum.rs) |
| 5 | Sum body loads and moments, then advance the body. [Contacts and damage](#a-game-step) follow outside the car. | [Conservation](../crates/rerbr-car-physics/tests/validation_conservation.rs) |

## In the game

### Crates and what they may use

| Crate | Job in Physical |
| --- | --- |
| `rerbr-car-contract` | The plain values and the two traits a car and a world meet in |
| `rerbr-car-physics` | The car on its four corners, built from the spec's core |
| `rerbr-tyre-model`, `rbr-engine` | The tyre and the engine, each over its own inputs |
| `rerbr-contacts` | The body and the wheels against triangles and hulls, and the movable props |
| `rerbr-car-damage` | The damage state and what an impact does to it |
| `rbr-world` | The stage: ground, materials, water, bumps, walls and scenery, behind the contract |
| `rbr-ngp-car` | An NGP pack as a car spec, once at load |
| `rbr-standalone`, in `src/physics` | Joins them and answers the game |

[`rust-check.sh`](../scripts/rust-check.sh) fails a merge that breaks one of these:

- The contract, the tyre model, the car, the contacts and the car tests never depend on `rbr-physics`, NGP's port,
  directly or through another crate.
- The code that joins them (`physics/physical/`, `physics/contacts.rs`, `physics/world_boot.rs`,
  `autopilot/physical.rs`) names neither `rbr-physics` nor a crate built on it. `rbr-ngp-car` is the exception.
- `rerbr-car-physics` never reads a spec's `namespaces`, where values for other simulators stand.

One file escapes the check. [`walls.rs`](../crates/rbr-standalone/src/physics/walls.rs), which Physical steps, takes
the brake walls' impulse from `rbr-physics`.

### The contract

[`CarPhysics`](../crates/rerbr-car-contract/src/traits.rs) is what the game steps and reads. `WorldQuery` is what the
car asks the world. Values are plain and SI, in the game's frame: z up, the car drives along its body's −Y. A
`CarPose` is at the body's origin, which is not the centre of gravity. The game, the HUD and the timing read the pose
at the centre of gravity (`Physical::pose`).

The world names what the ground is made of, how wet it is and how deep it lies. How much a tyre grips there is its
own [grip table](../crates/rerbr-tyre-model/src/grip.rs). A material's static friction only tells grounds of one kind
apart: it scales the table's row.

### The stage under the car

The stage boots alone, without NGP's car or its physics files. Materials, gravity and the solids' masses come from
[generated tables](../crates/rbr-formats/src/world_tables.rs), written by `scripts/gen-world-tables.py`. Only an NGP
car in one of the game's own slots needs a file of NGP's: its spec is read from the player's `physics.rbz` at load. A
slot that holds the stock 1.02 car states no engine and is refused.

### A game step

[`PhysicalStep`](../crates/rbr-standalone/src/physics/physical/game.rs) runs these in order, 720 times a second:

1. Take the player's control. In the countdown a car without throttle stands on its brakes. An outside assistance
   holds the control neutral on the handbrake.
2. Work the [driver aids](../crates/rerbr-car-physics/src/aids.rs) the player has on, the clutch help and the
   automatic gears. They change the control and nothing inside the car. The car tests leave them off. The autopilot
   drives with the clutch help, because it cannot restart a stalled engine.
3. Find what stands against each wheel beside its ground, then [step the car](#one-step).
4. Find and resolve the [body's contacts](#contacts-and-props) and step the props.
5. Give the impacts and the wheels' loads to the [damage](../crates/rbr-standalone/src/physics/physical/damage.rs),
   and what it broke back to the car.
6. Apply the stage's [brake walls](../crates/rbr-standalone/src/physics/walls.rs), the invisible bounds: they
   take away the speed into the wall. The rule and its numbers are NGP's.
7. Update the progress along the drive line, and place the car there when an [outside
   assistance](../crates/rbr-standalone/src/physics/rescue.rs) runs out.

The race flow, school, circuits and championship run the same code on either physics. They follow the car through the
step's `StepSample`. A lesson's verdict also reads its damage, and a rally stage's result its damage and tyre wear.

### Contacts and props

The body is the convex hull of the model's collision mesh `c_e_body`, or a box guessed from the spec for a car without
a model. [`rerbr-contacts`](../crates/rerbr-contacts/src/lib.rs) finds where it meets the ground's faces, the fixed
scenery and the props, and answers with impulses the car takes through `apply_impulse`. Friction comes from the
material under each contact. The push is no larger than the structure there can carry as it crushes. Overlap is worked
off on the pose, so it adds no speed.

Cones, posts and logs are bodies of their own with the stage's masses. They sleep until something reaches them, and
one solve handles them together with the car. Fence cloth does not push the car, as in the original. There is
no contact between cars.

`cargo test -p rerbr-contacts` checks hits against finely stepped ones. In `rbr-standalone`, `contact_runs` and the
ignored `crash_runs` drive the car into the objects of installed RSF stages, and the ignored `roll_runs` tips it over
on made ground.

### Setups

A setup is JSON: a surface variant and values by their path in the spec's core
([`rbr_car_spec::car::Setup`](../crates/rbr-car-spec/src/car.rs)). It goes over the car's default for that surface. A
path or a variant the car does not have is an error. Changed suspension links move the rest position with them. The
setup page takes each value's range from the spec's own `setup` table, then from an import's. Nothing converts NGP's
`.lsp` setups into these or back.

### Records and versions

[`PHYSICAL_VERSION`](../crates/rbr-recording/src/physics.rs) goes up with every change that moves the car. Times,
ghosts and seasons are kept per major.minor line and per tyre set. A replay is the inputs stepped again, so it needs
the exact version. It stops at the first frame that differs.

A drive steps to the same bits on every system: maths comes from the `libm` crate, turns from `DQuat`. The
[rules](development.md#rules) say how, `same_everywhere` checks the source and `scripts/same-drive.sh` the drives.

### Force feedback

The wheel gets the front tyres' torque about each wheel's own steering line (`Car::steering`). It goes through one
level for all cars, the car's sensitivity and NGP's curve, which the wheel thread [inverts to a straight
line](../crates/rbr-input/src/ffb.rs). Nothing else is added: [no texture, no drive-shaft
torque](../notes/physics-decisions.md#force-feedback). It reads the car and changes nothing in it. The player's side
is [force-feedback.md](force-feedback.md).

The kingpin's inclination turns into caster as the wheels steer. The outside wheel, which carries most of the side
force, loses trail by it. So a car with little caster can go light or pull the wrong way near full lock. That is
geometry, not a wrong sign.

### Measuring

| For | Run |
| --- | --- |
| Pad manoeuvres of Physical beside NGP | `rbr-standalone --car-tests` ([options](../crates/rbr-standalone/src/car_tests.rs)). They run the `curve` engine unless `--ct-engine realistic` asks for the one players drive |
| The wheel's torque, beside NGP's | `--car-tests --ct-tests ffb`, read by `scripts/ffb-compare.py` |
| A stage without a player | `--autopilot` with `--physics physical`. `RERBR_DRIVE_HZ=720` takes the game's step and `RERBR_TRACE_WHEELS=1` writes each front wheel's load, forces and slip, and the parts of the wheel's torque |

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
| Inflation | Each wheel’s [starting pressure](../notes/physical-setup.md) is gauge Pa after warmers. [The gas model](../notes/tyre-catalogue.md#starting-pressure) scales absolute pressure with carcass temperature in K at constant volume. [Force terms](../crates/rerbr-tyre-model/src/pressure.rs) use gauge kPa against the catalogue calibration. | [GT86 and stage checks](../notes/gt86-replay.md#starting-pressures-for-rally-cars). Gas temperature is estimated. Existing heat transfer and peak adhesion laws remain. Snow has no thermal model. |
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
| [Suspension](../crates/rerbr-car-physics/src/suspension.rs) and [kinematics](../crates/rerbr-car-physics/src/kinematics.rs) | Geometry sets wheel pose and motion ratio. A linear spring segment has ΔF = k Δx (N/m × m). Damping uses shaft speed in m/s and separate bump and rebound slopes. | [Statics](../crates/rerbr-car-physics/tests/validation_static.rs), [ride modes](../crates/rerbr-car-physics/tests/validation_ride.rs) and [handling](../crates/rerbr-car-physics/tests/validation_handling.rs). Wheel rate differs from spring rate. |
| [Multilink](cars.md#multilink-suspension-in-physical) | Five fixed lengths locate each upright at a given travel. Holding the first lower joint at fixed height approximates fixed spring length when steering. Rack torque includes force along the moving steering axis times its translation per radian. | [Shared ball joints reproduce double wishbones](../crates/rerbr-car-physics/tests/multilink.rs). [Rig, published geometries and independent joint model](../notes/physical-car-validation.md#published-five-link-suspensions) check wheel paths, roll centres, loads and steering. The base linkage assumes rigid joints. |
| [Bushings](cars.md#experimental-suspension-bushings), experimental | Forces and moments at the hub change position and alignment about the design load. Spring modes share a damping time constant on each axle. The static rig holds rack and travel. | [Two wishbone simulations and a five-link rig](../notes/physical-car-validation.md#suspension-bushing-trial). The measured five-link recession remains unresolved. The [GT86 replay](../notes/gt86-replay.md#calibrated-track-car) estimates front yaw compliance from driving behaviour. The rate is a guess. |
| Steering | Steering linkage and tyre moments determine rack torque. Changing feedback changes the output to the wheel. | [Steering torque](../crates/rerbr-car-physics/tests/validation_steer_torque.rs), [live feedback](../crates/rbr-standalone/src/physics/physical/ffb.rs), [driver controls](force-feedback.md) |
| [Brakes](../crates/rerbr-car-physics/src/brakes.rs) | Pressure × effective area gives force. Radius and pad friction turn it into torque. Heating power is the magnitude of brake torque × angular speed in W. Convection and radiation cool the disc. | [Repeated stops and descents](../crates/rerbr-car-physics/tests/validation_brakes.rs). Separate pad fade from a falling tyre limit. |
| [Driveline](../crates/rerbr-car-physics/src/driveline/mod.rs) | Ratios map shaft speeds and torques. Efficiency acts in the direction of power flow. [Differential coupling](../crates/rerbr-car-physics/src/driveline/diff.rs) depends on type, preload, power and coast settings or maps. | [Driveline tests](../crates/rerbr-car-physics/tests/validation_driveline.rs), [setup effects](../notes/physical-setup.md). Compare wheel speeds and input torque before blaming tyre slip. |
| [Engine](../crates/rbr-engine/src/realistic.rs) | The full-load curve constrains steady torque at 20 °C and 101325 Pa. At fixed pressures, [cylinder air mass](../notes/engine-model.md#intake-temperature) varies as 1/√T (K) without a simulated turbo. For a [cable throttle](../notes/part-throttle.md#cable-linkage-trials) feeding one plenum, the car can specify each bore and its shaft travel against pedal position. Open areas add in parallel. With [a throttle per cylinder](../notes/engine-model.md#individual-throttles) each cylinder draws through its own bore during its intake stroke, a quarter of the cycle, so a part opening passes less than the same area would before a plenum. Those shafts follow the pedal directly, a guess. A car can state its throttle, cylinders, compression ratio, idle control and turbocharger's fittings, as all of ours do. [Its group and year](../notes/engine-model.md#class-classrs) fill in what an imported car leaves out. Airflow, turbo speed, engine control and friction determine the transient. Shaft power in W is torque in N·m × speed in rad/s. | [Engine response](../crates/rerbr-car-physics/tests/engine_response.rs), [bench evidence](../notes/engine-model.md#against-measured-engines). [Part-throttle checks](../notes/part-throttle.md) separate pedal mapping, intake pressure and torque after a lift, and set the individual throttles against [two race cars' logs](../notes/part-throttle.md#individual-throttles-against-the-race-logs). [Slow sweeps](../notes/part-throttle.md#picking-up-the-pedal-in-our-cars) expose fuel resumption near 2%. The [turbo air balance](../notes/engine-model.md#intake-temperature) preserves stored mass when temperature changes. The pipe and manifold share one estimated charge temperature. |
| [Anti-lag](../crates/rbr-engine/src/ecu.rs) | Above 45% of the rev limit after more than 30% pedal, extra air, firing cut, enrichment and boost control fade together from 10 to 12% pedal. Ignition timing limits work from excess charge, easing that limit from 20 to 30%. Only a recent anti-lag air request enables that limit. The three-second timer phases out air before ignition control. | [Engine tests](../crates/rbr-engine/tests/model.rs) check rising torque, partial lifts and fuel cut. [Wheel force and pedal recordings](../notes/part-throttle.md#anti-lag-release-in-0167) test the transition. The map and the unboosted airflow reference are estimates. |
| [Launch control](../notes/engine-model.md#launch-control) | A rally stage countdown arms turbo cars with anti-lag. Above 90% pedal the cap is 78% of the rev limit, an estimate from World Rally crews. The mode ends one second after a wheel or the car reaches 10 km/h in either direction, the FIA's rule as Škoda's R5 manuals give it. | [Engine tests](../crates/rbr-engine/tests/model.rs) cover engagement, lift and motion. The [live start](../crates/rbr-standalone/src/live/tests/launch.rs) covers waiting at GO, stopping and restarting. |
| [Aero](../crates/rerbr-car-physics/src/aero.rs) | Along each axis drag is −½ρ CdA v\|v\|. Axle downforce scales with density and forward speed squared. Density is in kg/m³ and area in m². | [Air tests](../crates/rerbr-car-physics/tests/air.rs), [aero estimates](../notes/physical-realism.md#aerodynamics). Check the source of the front downforce before applying any pack correction. |
| [Damage](../crates/rerbr-car-damage/src/lib.rs) | Contacts feed impact zones and wheel loads. Leaks, bent parts, heat and drivetrain failures feed back into the car. | [Effects tests](../crates/rerbr-car-physics/tests/damage_effects.rs), [damage evidence](../notes/physical-damage-review.md). Compare contact geometry before adjusting a failure threshold. |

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
