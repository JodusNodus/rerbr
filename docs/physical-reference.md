# Physical engineering reference

[Player guide and current version](experimental-physics.md#recent-changes) ·
[Decisions and limits](../notes/physics-decisions.md) · [Evidence by subsystem](../notes/physical-realism.md) ·
[What each number rests on](../notes/physics-numbers.md) · [NGP step](../notes/physics.md#step)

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
| [Damage](../crates/rerbr-car-damage/src/lib.rs) | Contacts feed impact zones and wheel loads. Leaks, bent parts, heat and drivetrain failures feed back into the car. | [Effects tests](../crates/rerbr-car-physics/tests/damage_effects.rs), [damage evidence](../notes/physical-damage-review.md). Compare contact geometry before adjusting a failure threshold. |

## Engine, driveline, brakes and air

[`Driveline::build`](../crates/rerbr-car-physics/src/driveline/mod.rs) turns the core's engine into
[`rbr_engine::Params`](../crates/rbr-engine/src/lib.rs). `realistic` calibrates itself on them once per car and then
takes a pedal, a speed and the air each step and gives a net crank torque. It has no NGP code. `curve`, the torque curve
times the pedal with a drag line, serves the closeness tests and the tests of the driveline.

### From the pedal to the torque

One [step](../crates/rbr-engine/src/engine.rs) goes in this order.

1. **Control unit** ([`ecu.rs`](../crates/rbr-engine/src/ecu.rs)). It decides anti-lag, the launch limiter, the fuel cut, the
   idle's air and spark and the share of firings to drop. A cut drops whole firings, spread evenly.
2. **Throttle.** A cable moves the plate at once along the linkage's stated travel; without one, the plate follows the pedal.
   An electronic throttle follows a pedal table after some 30 ms, and the table is a World Rally Car's: slower than the
   pedal above 20 %, full only at the floor. The air's way through is the open area, 1 − cos θ from a plate shut at 7°.
   Several bores into one plenum add their areas. Idle and overrun air add to it as shares of the bore; anti-lag
   holds the plate itself open.
3. **Air** ([`gas.rs`](../crates/rbr-engine/src/gas.rs)). The throttle is an orifice, choked below 0.53 of the pressure before
   it. Behind one throttle lies a plenum, which holds pressure between the strokes. With a
   [throttle per cylinder](../crates/rbr-engine/src/runner.rs) each cylinder draws through its own bore in its own stroke, a
   quarter of the cycle, so a part opening passes less than the same area before a plenum.
4. **Turbo** ([`turbo.rs`](../crates/rbr-engine/src/turbo.rs)). Compressor behind the restrictor, intercooler, boost pipe,
   throttle, manifold; turbine and wastegate behind the engine; the shaft's energy between them. A pipe and manifold share one
   charge temperature, and when it changes the stored air keeps its mass. An electronic gate aims at less boost at part
   pedal, a spring gate at the full-load boost at any pedal, so a cable turbo kicks.
5. **Charge.** Manifold pressure × displacement / (R T) × volumetric efficiency, less the burnt gas that stays behind, more of
   it at low manifold pressure. Without a turbo the charge goes with 1/√T at fixed pressure; with one the intercooler has
   set the temperature.
6. **Torque.** Work per kg of air K(n) × charge / 4π × spark efficiency × fired share, less friction, pumping and the extra
   friction the car passes in. [Friction](../crates/rbr-engine/src/friction.rs) is a published law of rpm and oil
   temperature, scaled towards the limit. Pumping is exhaust less manifold pressure and the valves' loss: that is
   why a shut pedal brakes, and why a held boost pushes.

A dead engine and one turned backwards rub and pump and never fire. At rest an engine holds up to its `breakaway` torque.

### What the control unit does

| Function | Rule |
| --- | --- |
| Idle | Air by a slow loop, spark by a fast one, from a retarded base that leaves room to push. The reach of the air fades as the clutch drags the engine far under idle, so a loaded engine stalls. |
| Fuel cut | Pedal under 2 % above idle + 800 rpm, until idle + 300 or the pedal. Overrun air holds the manifold at 0.2 bar. The fuel comes back in one step just over 2 % pedal. An engine with a fixed idle stop has no fuel cut. |
| Rev limiter | Spark cut from none to all over the 200 rpm under the limit, fuel cut 100 over it. |
| Shift cut | Keeps the core's `torque_cut` share of the firings while a gear is out. |
| Anti-lag | Over 30 % pedal arms it for three seconds. Above 45 % of the limit and under 12 % pedal the plate stays a sixth open, some firings drop, fuel is added and the turbine lives on what burns late. Air, cuts and fuel fade together from 10 to 12 % pedal. The spark holds back the work of the charge left over up to 30 %, only after a recent air request. The timer lets the air go before the spark. |
| Launch | The stage's countdown arms it on turbo cars with anti-lag. Over 90 % pedal the cap is 78 % of the limit and the spark is late while it cuts, which builds boost. It ends one second after a wheel or the car reaches 10 km/h, once per start. |

A car with an electronic throttle and anti-lag has no blow-off valve. Every threshold is a constant in `ecu.rs` with what it
rests on; most of the anti-lag map and the two launch numbers are guesses.

### Calibration

[`calibrate`](../crates/rbr-engine/src/calibrate.rs) runs the model's own step to steady states at 101,325 Pa and 20 °C and
fits, in rounds, what the car does not state:

- the friction scale, so that a shut pedal at the limit gives the stated engine braking. A turbo engine's stays at the
  published law at most: friction does not grow with boost;
- without a turbo, the volumetric efficiency over rpm from the table's shape;
- with one, the turbine's nozzle and each speed's boost, so that one K makes the whole table under the class's boost cap and
  through its restrictor;
- K(n) from the table's torque plus friction and pumping, then the idle's air and gains.

So **full pedal gives the car's torque table back whatever the constants before K are**. A change to throttle, filling,
turbo or friction cannot be judged at full pedal. Look at part pedal, manifold pressure, engine braking and spool. Two
exceptions: a turbo below its boost keeps the K it has on boost and falls short of the table, and a K over the fuel-air
cycle goes into the filling on engines without a turbo.

Results are kept per set of parameters in the process and on disk. Raise `CALIBRATION_VERSION` in
[`cache.rs`](../crates/rbr-engine/src/cache.rs) when the fit changes: `the_calibration_is_pinned` fails until then.

What the car states wins. Our cars state throttle, cylinders, compression ratio, idle and turbo in their
[core](../crates/rbr-car-spec/src/car.rs) (`Engine`). For an imported car
[`class.rs`](../crates/rbr-engine/src/class.rs) fills in from its group and year. Do not mend one car there: state its
hardware.

### Clutch, gears and differentials

The clutch, the three differentials and the brakes are [solved together](../crates/rerbr-car-physics/src/driveline/state/solve.rs)
as one step's impulses: a trial impulse at the crank, each axle with its lock and both its brakes, the centre between them.
What can hold, holds rigidly. There are no springy shafts.

- **Clutch.** Capacity from the core, else 1.6 × the peak torque, by the pedal's
  [bite curve](../crates/rerbr-car-physics/src/driveline/clutch.rs): none until 55 % released, full at 85 %.
- **Loss.** A share of the torque, on the side the power comes from. Without torque there is none: oil and bearings
  that drag in neutral are missing.
- **Centre.** The gearbox turns at the axles' speeds weighted by their share of the torque. The handbrake opens it where the core
  says so.
- **[Differentials](../crates/rerbr-car-physics/src/driveline/diff.rs)**: open; locked; plate or helical, the larger of
  the preload and half the lock share × the axle's torque; viscous, rising with the square root of the speed difference
  through the rated torque at 100 rpm, or straight where the core rates none; mapped, a scale torque × the largest of its
  throttle, brake and speed maps. A lock passes torque from the faster side to the slower and never past equal speeds.
- **[Shift](../crates/rerbr-car-physics/src/driveline/shift.rs)**: the request's delay, in which the old gear pulls; the
  gear out, with the cut upwards and a blip downwards; the engagement, where clutch and throttle come back together. A
  driver who declutches or lifts for a gear on the lever has none of these times. Nothing refuses a downshift that
  over-revs the engine, as a paddle box's control unit does (`tudelft-2015-paddle-shift-gearbox`, 2.2.2.2). The options
  gear guard and neutral lock reach NGP's car only.
- **Stall and start.** The clutch kills an engine under 0.4 of its idle. The starter or wheels turning it over half its idle bring it
  back. Its [heat](../crates/rerbr-car-physics/src/driveline/heat.rs) sets the oil's friction and can end it.

### Brakes

A wheel's torque is the pedal × the core's pressure × piston area × radius × pad friction; at the rear the larger of that and the
handbrake's. Each [disc](../crates/rerbr-car-physics/src/brakes.rs) is one temperature, heated by the work the solve took
from the wheel, cooled by the car's speed and by radiation. The pad's friction follows it. A wheel held still makes no heat.

### Air

[The air](../crates/rerbr-car-physics/src/air.rs) has the race's temperature and the standard atmosphere's pressure at the
car's height in the stage. The engine, its cooling, the brakes and the aero read it. [Drag](../crates/rerbr-car-physics/src/aero.rs)
is −½ρ CdA v\|v\| along each body axis at the centre of gravity, without a moment. Downforce acts at each axle and grows
with the forward speed's square. No coefficient changes with yaw, pitch or ride height. A car from an NGP file gets half its
downforce and more drag; any other source's figures stand.

### Testing a change

| Question | Where |
| --- | --- |
| Does the engine still hold its rules: full-load table, smooth pedal, idle, cuts, spool, launch? | `cargo test -p rbr-engine`. With RSF's cars, `scripts/test.sh --compat -p rbr-engine` |
| Did part pedal, braking, spool or exhaust move against road engines and a C3 R5? | The engine rows of the [locked outcomes](../notes/verification.md#locked-outcomes), written by [`engines.rs`](../crates/rerbr-car-physics/tests/outcomes/engines.rs) |
| What does a pedal give in my car, held, after a lift, at 0.2 s? | `cargo run --release -p rerbr-car-physics --example part_load -- CAR`; its header lists the modes, `harness/part_load.py` sums up |
| How would another linkage pull? | `harness/cable_throttle.py`, then `part_load --csv` |
| Does it follow real logs? | `harness/rally_wot.py` (World Rally Cars' telemetry: power, launches, lifts, pedal), `harness/runner_check.py` (two race cars with a throttle per cylinder), `harness/gt86_pressure.py` (pedal, plate and manifold) |
| What do the curves look like? | `cargo run --release -p rbr-engine --example curves -- DIR`, then its `plot.py` |
| Do clutch, locks and brakes agree with plain mechanics? | `cargo test -p rerbr-car-physics --test all validation_driveline`; the same with `validation_brakes`, `stall`, `aids`, `handbrake`, `air`, `engine_response` |

Compare wheel speeds and the torque into the axle before blaming tyre slip, and pad fade before blaming grip. The
[decisions](../notes/physics-decisions.md#power-and-air) say what was tried.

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
