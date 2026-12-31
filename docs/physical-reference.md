# Physical engineering reference

[Player guide and current version](experimental-physics.md#recent-changes) ·
[Decisions and limits](../notes/physics-decisions.md) · [Evidence by subsystem](../notes/physical-realism.md) ·
[What each number rests on](../notes/physics-numbers.md) · [NGP step](../notes/physics.md#step)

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

For one steady wheel, μᵧ = |Fᵧ| / Fz and μₓ = |Fₓ| / Fz. The
[catalogue rig](../crates/rerbr-car-physics/tests/common/rig.rs) sweeps the slip angle from 0.5° to 45° in
steps of 0.5° for the side peak, and braking slip up to 0.8 in steps of 0.02 for the brake peak. A sample
at −1 measures the locked wheel. Its usual conditions are a new tyre at reference size, 4,000 N and
60 km/h. Negative slip brakes. A grip row in a type file is where the friction law starts on hard ground,
so it can exceed the measured peak. A car's lateral acceleration in g also holds the load distribution,
the aero and how near each wheel is to its peak.

| Input | Rule and units | Limitation |
| --- | --- | --- |
| Surface | [Grip rows](../crates/rerbr-tyre-model/src/grip.rs) hold on a reference material. Friction, wetness and layer depth in m move the level from there. A tyre across two grounds is two tyres side by side, each with its share. | [Published ranges](../data/tyre-ranges.csv) for every tyre and ground. A material number alone says nothing of standing water. |
| Hard ground | In the [brush](../crates/rerbr-tyre-model/src/brush.rs) adhesion gives way to sliding within the patch. Longitudinal and lateral slip share a friction ellipse. [Bore](../crates/rerbr-tyre-model/src/bore.rs) adds a moment from turning the patch. | The fall past the peak rests on [proxies](../data/tyres/SOURCES.md#stiffness-and-slide). Test slip curves as well as peaks. |
| Loose ground | [Shear](../crates/rerbr-tyre-model/src/loose.rs) builds with displacement, slower on deep and wet layers. On gravel a wheel near lock gains braking force by the layer's depth. On snow braking builds in two stages, the side force in one. | No measured rally tyre. The [levels](../notes/physics-decisions.md#gravel-snow-and-ice) are whole cars'. |
| Stage start | Cold starts at ambient. [Warmers](../crates/rbr-launcher/src/settings/tyres.rs) heat to 35 °C. [Stage preparation](../crates/rbr-standalone/src/car_tests.rs) caps higher requests, then applies the ambient floor. Auto takes the [soft tyre](../crates/rbr-launcher/src/command.rs) where start and road add up to less than 90 °C. | One temperature through the whole tyre at the start. |
| Temperature and wear | [Tread](../crates/rerbr-tyre-model/src/tread.rs) and [heat transfer](../crates/rerbr-tyre-model/src/thermal.rs) keep a skin, the tread under it and the carcass. Grip reads the tread, as the makers' probes do. Worn volume is proportional to the slip's work in J. | On loose ground only the rubber's share of the contact reads the tread's temperature. Snow types have no thermal model. |
| Inflation | Each wheel's setup pressure is gauge Pa at departure, after warmers. The [gas](../crates/rerbr-tyre-model/src/pressure.rs) keeps its volume: `p = ((p_start + 101.325) × T_carcass / T_start − 101.325) × (1 − deflation)`, in kPa and K. The force terms follow MF 6.1 within ±50 % of the type's `pressure_kpa`, stay level above that and run down to the bare carcass below it. Only a leak changes `deflation`, the rolling radius and slip on soil. | The carcass's temperature stands for the gas's. Peak adhesion ignores pressure. Snow types keep the starting pressure. |
| Water and bumps | [Water](../crates/rerbr-water/src/lib.rs) supplies wetness and extra depth in m. [Wake](../crates/rerbr-car-physics/src/wake.rs) takes water from a leading wheel's track. [Bumps](../crates/rbr-world/src/bumps.rs) move both height and slope. | [Water map](../notes/water.md). Vary film, puddle depth and speed independently. The roughness is generated. |

**Load sensitivity, worked.** Let r = Fz / Fref. On hard ground the friction multiplier in
`brush::load_factor` is r^(n−1) for r ≥ 1 and 1 + (1−n)(1−r) below. With lateral n = 0.87 and 1 kN on a
4 kN reference, the multiplier is 1.0975. Times the quarter load that gives about 27 % of the reference
force, before the rest of the brush. The
[protected outcome](../notes/physics-decisions.md#protected-outcomes) measures the ratio of
**peak friction** after it.

### Isolating a tyre change

Start with the same tyre size, load, camber, pressure, tread state, speed and road. Sweep steering
slip and braking slip separately, then together. Compare initial slope, peak, 15° and 30° falloff,
locked force and aligning moment. Repeat at low and high load. Hold the dry and saturated endpoints
while studying damp grip. Test another tyre on the same road and the same tyre on another road.

The full wets' gain on a damp road raises adhesion on both axes by the fraction 0.075 d(1 + d)/2, with d
the shared damp weight, which peaks at wetness 0.25 and is 0 at both ends. The brush takes sliding
friction on both axes from `brake × locked`, so the grip table divides the locked ratio by the same factor.
A little adhesion still blends in at full slip. The
[rain example](../crates/rerbr-car-physics/examples/tyre_rain.rs) prints the curves and the trials around
them, and [tyre-rain.py](../scripts/tyre-rain.py) sums them up.

For a flat-road reference, sum independent wheel peaks at the chosen Fz values and divide by the
vehicle's weight ([tyre_ideal](../crates/rerbr-car-physics/examples/tyre_ideal.rs)). State whether the
loads include aero. A stage has other normal loads, camber, slope, banking, surface and line, so check
those before a GPS excess changes grip. [tyre_conditions.py](../harness/tyre_conditions.py) varies the
road under the same tyres and looks for an excess on two passes of one bend by two GPS methods.
[tyre_bank.py](../harness/tyre_bank.py) compares the inward slope that would remove it with terrain
surveys. Look for verges before using a cross-section. A shortfall in a steering ramp may come from the front
axle saturating first. Compare front and rear use ([tyre_use](../crates/rerbr-car-physics/examples/tyre_use.rs)),
steering, speed, slip and wheel loads before changing the tyre.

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
