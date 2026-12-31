# What Physical's numbers rest on

Every number of the physics code with what its comment says it rests on, written by `scripts/physics-docs.py --write`. To
change a row, change the comment. What the numbers lead to stands [beside the real thing](physical-realism.md#against-the-real-thing).

| Rests on | Meaning |
| --- | --- |
| Decision | The owner chose it, with the evidence named beside it |
| Guess | Nothing gives this value. What is named beside it brackets it or is near it. One guess in a comment makes a guess of every number under it. [Read the ranked list](#reading-the-guesses) |
| Set to match | Chosen so that the model gives a measurement, which no longer tests it |
| Inferred | Derived from other data or from mechanics |
| Source | A measurement, paper, maker or textbook, named beside it: of the thing itself or, more often, of [something like it](physical-realism.md#evidence-kinds) |
| The game's | From NGP or 1.02 |
| Setting | A definition, a setting of the calculation or a rule of ours that nothing real could give: it claims nothing about a car. Counted, not listed |

### Reading the guesses

[data/physics-guesses.csv](../data/physics-guesses.csv) holds each guess's range and what it does, the most felt first.
That order is where to look for facts next.

- **May lie in**: the lowest and highest believable value, from evidence or judgement (the file's `range from`).
  **Evidence** is where held sources put a value of ours that they do not bear out; [for and
  against](physical-realism.md#what-would-settle-it).
- **In a drive**: the greatest change with the number at either end, over the drives' own noise. The autopilot drove a
  Golf on tarmac and gravel, wet too where the number is about water, and a Fabia R5 on gravel, on Physical 0.1.69. It
  keeps to a plan of speeds, so its times say little of the grip at the limit; the outcomes do.
- **In an outcome**: the greatest change of a [locked outcome](verification.md#locked-outcomes), over the largest of its
  kind.
- Empty means nothing moved, so a better value would change nothing there. It does not cover what those runs never
  reach: damage, a flat tyre, an overheated engine, the driver's aids.
- The order weighs a change against what a driver might notice (0.3 % of time, 2 % of g, 10 % of steering weight): a
  judgement.
- A new guess gets its row by hand, with `not run` until somebody measures it.

Not here: each tyre type's values ([sources](../data/tyres/SOURCES.md)), each car's (its folder in rerbr-cars), and a number written
inside a formula or as a fallback where it is used, which the script does not read.

<!-- outcomes:start -->
| Rests on | Tyres | Car | Engine | Body hits | Damage | Water | Ground | Wheel feel | All |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Decision | 6 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 7 |
| Guess | 18 | 76 | 56 | 1 | 1 | 49 | 1 | 0 | 202 |
| Set to match | 14 | 1 | 2 | 1 | 0 | 0 | 1 | 1 | 20 |
| Inferred | 2 | 3 | 23 | 0 | 0 | 1 | 1 | 0 | 30 |
| Source | 69 | 39 | 25 | 5 | 0 | 3 | 2 | 0 | 143 |
| The game's | 2 | 13 | 2 | 0 | 15 | 0 | 0 | 0 | 32 |
| Setting | 9 | 30 | 19 | 38 | 0 | 14 | 2 | 3 | 115 |

## Guesses, the most felt first

| Number | Value | May lie in | Acts | In a drive | In an outcome | What it is | In |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ALS_RETARD` | 60.0 | 35 to 65 | anti-lag cars, off the pedal and at launch | cornering g +21 % (gravel, turbo) | +45 % a 2023 1.6 turbo engine: N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm | The anti-lag map, a guess | ecu.rs |
| `W_REF` | 0.105 | 0.085 to 0.16 | turbo cars, always (spool) | pull g -3.9 % (gravel, turbo) | +106 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The flow of a 52 mm compressor at `PI_REF`, kg/s | turbo.rs |
| `ROLLING_RESISTANCE` | [0.0095, 0.018, 0.0095, 0.015, 0.02, … | 0.0075 to 0.015; 0.014 to 0.03; 0.0075 to 0.013; 0.011 to … | always, by the ground | stage time -1.1 % (wet tarmac) | +98 % the Golf rolling from 60 km/h on tarmac; gravel; snow: resistance over its weight | Rolling resistance coefficient per material class, and at `GRASS` grass, for `Force::rolling_moment` | wheel.rs |
| `VOLUME` | 0.3 | 0.15 to 0.8 | per-cylinder throttle cars, part throttle |  | +76 % a 1978 2.0 engine: share of the full torque with 0.2; 0.4; 0.6 of the pedal at 5000 rpm | The runner's volume from the plate to the valve over the cylinder's displacement | runner.rs |
| `HANDBRAKE_OVER_REAR_SERVICE` | 3.0 | 1.5 to 3.8 | lever pulled, cars stating no handbrake torque |  | -71 % a rear-wheel-drive car that states little on tarmac: yaw after 1 s of handbrake in rad/s | The handbrake's rear-axle torque over the rear service brakes' at a full pedal on the car's own balance, … | defaults.rs |
| `WET_WEAR_RELIEF` | 0.3 | 0.1 to 0.8 | only on a damp or wet road |  | -64 % rally-tarmac-wet: tread in C and wear in 1/1000 after 30 s at 6 deg | The share of the abrasion a wet road takes away, at wetness 1, a guess | tread.rs |
| `PAD_CURVE` | [(20.0, 0.80), (150.0, 0.90), (250.0, … | 20 to 20; 0.58 to 0.98; 150 to 150; 0.75 to 0.98; 250 to … | always; past 800 °C hardly ever | braking g -4.5 % (gravel) | +35 % a rear-wheel-drive car that states little on tarmac: yaw gained 1 s after braking in a turn in deg/s | The pad's friction against disc temperature, as a share of the spec's `pad_friction`, taken as the maker's … | brakes.rs |
| `SIGMA_OVER_RADIUS` | 1.5 | 0.9 to 2 | always | pull g -3.3 % (gravel, turbo) | -40 % a dry tarmac tyre: m rolled to 63 % of its side force at 1 deg | The lateral carcass relaxation length over the outer radius, `σ = 1.5 R` | catalogue.rs |
| `ETA_V_TURBO` | [(1000.0, 0.82), (1500.0, 0.85), … | 0.8 to 1.02 | turbo cars, always | pull g -3.0 % (gravel, turbo) | +33 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | A turbo's volumetric efficiency on the manifold's density over rpm | engine.rs |
| `TAU_EXHAUST` | 0.3 | 0.05 to 1 | turbo cars, when the load changes | throttle used -0.4 % (gravel, turbo) | +39 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The exhaust temperature's lag, s, first order | turbo.rs |
| `PEDAL_CLOSED` | 0.02 | 0.005 to 0.05 | ECU-idle cars, closed-pedal lifts |  | +38 % a 2012 1.6 engine: kPa in the manifold idling; pulling nothing at 2500 rpm | Overrun fuel cut | ecu.rs |
| `PI_ETA_IG` | 0.38 | 0.32 to 0.42 | turbo cars' calibration; cap in ruleless classes | stage time -0.1 % (gravel, turbo) | +32 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The first boost target's assumptions | calibrate.rs |
| `ETA_C_EDGE` | 0.15 | 0.1 to 0.6 | turbo cars, full boost at low rpm | throttle used -0.6 % (gravel, turbo) | -31 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | Compressor efficiency over flow only | turbo.rs |
| `ALS_AIR_END` | 0.12 | 0.11 to 0.3 | anti-lag cars, picking up the pedal | pull g +5.7 % (gravel, turbo) | +2.0 % a 2023 1.6 turbo engine: N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm | The anti-lag map, a guess | ecu.rs |
| `V_BOOST` | 2.0 | 1.5 to 8 | turbo cars, boost rising or falling | stage time +0.3 % (gravel, turbo) | +20 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | A turbo engine's volumes over the displacement | engine.rs |
| `ETA_T` | 0.65 | 0.55 to 0.75 | turbo cars, always | throttle used +0.1 % (gravel, turbo) | +29 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The turbine's efficiency, turbine and bearings' mechanical losses apart | turbo.rs |
| `TAKE_UP_RATE` | 5.0 | 2 to 15 | clutch help or automatic gears | pull g +5.0 % (tarmac) |  | How fast the clutch may take up, per second, as a share of its capacity | aids.rs |
| `START_C` | 175.0 | 60 to 250 | always, the first one or two stops | stage time -0.1 % (gravel, turbo) | +21 % a rear-wheel-drive car that states little on tarmac: yaw gained 1 s after braking in a turn in deg/s | The discs' temperature at the start, °C | brakes.rs |
| `LAMBDA` | 0.88 | 0.75 to 0.95 | always, every load | stage time -0.2 % (gravel, turbo) | +17 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The full-load λ, used at every load | gas.rs |
| `STEERING_ARM` | 0.08 | 0.067 to 0.13 | a car stating neither linkage nor lock |  | -25 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | Steering-arm length, m, of the straight table | defaults.rs |
| `START_RPM` | 0.78 | 0.65 to 0.95 | anti-lag cars, standing start | not run |  | Launch control, once armed on cars whose class ran anti-lag | ecu.rs |
| `WHEEL_DRAG` | 1.7 | 0.7 to 2.8 | always | not run | +22 % the Golf rolling from 60 km/h on tarmac; gravel; snow: resistance over its weight | A wheel's bearings, seals and rubbing brake pads, N m | defaults.rs |
| `INTERCOOLER` | 0.7 | 0.55 to 0.95 | turbo cars, always | pull g -2.7 % (gravel, turbo) | -6.5 % a 2023 1.6 turbo engine: share of the fuel's energy on the pistons at 4000 rpm | The intercooler's effectiveness on a car with no better figure | class.rs |
| `INTERCOOLER_R5` | 0.9 | 0.8 to 0.97 | turbo cars under a 2.5 bar limit, always | not run | not run | The same under a boost limit | class.rs |
| `ETA_C_MAX` | 0.75 | 0.7 to 0.78 | turbo cars, always | pull g -2.9 % (gravel, turbo) | -4.3 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | Compressor efficiency over flow only | turbo.rs |
| `ANTI_ROLL_STIFFNESS_TARMAC` | 40_000.0 | 1e+04 to 6e+04 | an axle that states no bar |  | -19 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | Roll stiffness of an axle's anti-roll bar, N·m/rad, by the variant's surface, where the core states no bar | defaults.rs |
| `ALS_BOOST` | 1.2e5 | 5e+04 to 1.6e+05 | anti-lag cars, off the pedal | pull g -3.6 % (gravel, turbo) | +0.9 % a 1993 2.0 turbo engine: N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm | The anti-lag map, a guess | ecu.rs |
| `WASTEGATE_BAND` | 1.0e5 | 4e+04 to 2e+05 | electronic-throttle turbo cars, near full boost | pull g -3.5 % (gravel, turbo) |  | The wastegate, a guess | turbo.rs |
| `OIL_SHARE` | 0.10 | 0.04 to 0.25 | always | pull g -2.7 % (gravel, turbo) | -2.0 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | The oil's share of that heat, from piston cooling and the bearings' film | heat.rs |
| `RESTRICTOR_LOSS` | 0.2 | 0.05 to 0.35 | restricted cars, high flow | throttle used +0.2 % (gravel, turbo) | -14 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The restrictor's discharge coefficient and its loss k_r at choke | turbo.rs |
| `TREAD_TAN_DELTA` | 0.25 | 0.12 to 0.35 | always | stage time -0.6 % (wet tarmac) | -8.1 % rally-tarmac-dry: tread in C and wear in 1/1000 after 30 s at 6 deg | The tread rubber's loss tangent, tan δ, at its working temperature | tread.rs |
| `ALS_SPARK_FADE` | 0.20 | 0.05 to 0.28 | anti-lag cars, picking up the pedal | stage time -0.3 % (gravel, turbo) | +3.8 % a 2023 1.6 turbo engine: N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm | The anti-lag map, a guess | ecu.rs |
| `TAU_WASTEGATE` | 0.125 | 0.05 to 0.4 | electronic-throttle turbo cars, near full boost | pull g -2.6 % (gravel, turbo) |  | The wastegate, a guess | turbo.rs |
| `ALS_ARM` | 0.45 | 0.2 to 0.55 | anti-lag cars, off the pedal | pull g -2.6 % (gravel, turbo) |  | The anti-lag map, a guess | ecu.rs |
| `TRACK_WANDER_SCALE` | 15.0 | 8 to 50 | only on damp or wet roads | stage time -1.3 % (wet tarmac) |  | How far a track wanders across the road, m, over this length along it, m | build.rs |
| `PER_CYLINDER_BORE` | 0.045 | 0.04 to 0.05 | NA per-cylinder cars stating no bore |  | +11 % a 1978 2.0 engine: share of the full torque with 0.2; 0.4; 0.6 of the pedal at 5000 rpm | A throttle per cylinder of unknown size is at least 45 mm | calibrate.rs |
| `C_D_PER_CYLINDER` | 0.85 | 0.7 to 1 | per-cylinder throttle cars, part throttle |  | -9.0 % a 1978 2.0 engine: share of the full torque with 0.2; 0.4; 0.6 of the pedal at 5000 rpm | The discharge coefficient of a throttle per cylinder, one number for every opening | engine.rs |
| `V_IM_TURBO` | 1.0 | 0.8 to 2.5 | turbo cars, every pedal move | cornering g +0.5 % (gravel, turbo) | +6.4 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | A turbo engine's volumes over the displacement | engine.rs |
| `SPRING_BAND` | 0.5e5 | 2e+04 to 8e+04 | cable-throttle turbo cars, at full boost |  | +7.5 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The wastegate, a guess | turbo.rs |
| `RESTRICTOR_CD` | 0.95 | 0.9 to 0.99 | restricted cars, high flow | throttle used -0.3 % (gravel, turbo) | -5.7 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The restrictor's discharge coefficient and its loss k_r at choke | turbo.rs |
| `ALS_TIMEOUT` | 3.0 | 2 to 12 | anti-lag cars, lifts over 3 s | braking g +1.3 % (gravel, turbo) |  | The anti-lag map, a guess | ecu.rs |
| `ALS_AREA` | 0.165 | 0.1 to 0.3 | anti-lag cars, off the pedal | stage time +0.2 % (gravel, turbo) |  | The anti-lag map, a guess | ecu.rs |
| `SHIFT_BLIP_GAIN` | 0.008 | 0.002 to 0.015 | every downshift with simulated phases | braking g +1.1 % (gravel, turbo) |  | Downshift blip gain, throttle per rad/s of speed error to the target gear's gearbox speed | defaults.rs |
| `GAMMA_RESIDUAL` | 1.3 | 1.2 to 1.4 | always, most at low manifold pressure | sideslip -1.0 % (gravel, turbo) | +4.2 % a 1993 2.0 turbo engine: kPa in the manifold idling; pulling nothing at 2500 rpm | The residual gas's ratio of specific heats in the ideal-cycle η_v | engine.rs |
| `GEAR_DISENGAGE` | 0.08 | 0.015 to 0.25 | a car stating no times and no kind |  | +4.9 % a four-wheel-drive car that states little on tarmac: 0-100 km/h in s | Shift times, s, where the core gives none and states no gearbox kind | defaults.rs |
| `NA_BACK_PRESSURE` | 0.15e5 | 5000 to 4e+04 | NA cars, high flow |  | +4.7 % a 1978 2.0 engine: bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm | NA exhaust back pressure p_a + 0.15 bar·(W/W_rated)² | engine.rs |
| `VENT_FACTOR` | 2.0 | 1 to 2.5 | always, ventilated discs | tyre pressure +0.6 % (gravel) | -2.7 % a rear-wheel-drive car that states little on tarmac: yaw gained 1 s after braking in a turn in deg/s | A ventilated disc's total convective cooling over its outer faces' own, which are all a solid one has | brakes.rs |
| `WASTEGATE_TI` | 0.5 | 0.3 to 3 | electronic-throttle turbo cars, near full boost | throttle used +0.5 % (gravel, turbo) | -2.8 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The wastegate, a guess | turbo.rs |
| `WEAR_GRIP_LOSS` | 0.10 | 0 to 0.2 | always, grows with the wear | wheel load spread +0.6 % (gravel) | +2.4 % rally-tarmac-dry: side peak half worn | The grip a tread worn out has lost of a new one's, a guess | tread.rs |
| `ETB_TAU` | 0.03 | 0.02 to 0.06 | electronic-throttle cars, every pedal move | cornering g +0.5 % (gravel, turbo) | +1.1 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The electronic throttle | ecu.rs |
| `V_IM_SINGLE` | 2.0 | 0.5 to 2.8 | single-throttle NA cars, every pedal move | not run | +2.4 % a four-wheel-drive car that states little on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | The volume between one throttle and the valves over the displacement, without a turbo | engine.rs |
| `OIL_FULL` | 373.15 | 365.1 to 393.1 | always, the oil sits in this band | pull g +0.4 % (tarmac, 40 °C) | +1.2 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | The oil cooler's thermostat opens over this band, K | heat.rs |
| `BERM_FROM` | 0.8 | 0.65 to 0.95 | braking near lock on loose ground | wheel load spread +0.5 % (gravel) | +2.1 % rally-gravel-hard: braking peak at 0.5; 1; 2; 6; 8 kN | The braking slip the berm starts to grow from | loose.rs |
| `DPI_LIMIT` | 0.5 | 0.32 to 0.6 | extreme setup pressure or a leak |  | +3.0 % rally-tarmac-wet: side at 2 deg at 150; 280 kPa | The range of `dpi` the factors are held to, a guess | pressure.rs |
| `OIL_COOLER_CONDUCTANCE` | 1.0 | 0.2 to 1 **evidence: 0.5** | always, once the oil passes 85 °C | wheel load spread +1.1 % (tarmac, 40 °C) | -0.7 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | The oil cooler to the air at the design face speed, W/K per kW | heat.rs |
| `W0` | 0.7 | 0.45 to 0.9 | turbo cars, always | throttle used +0.3 % (gravel, turbo) | +1.8 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | The speed line's droop a and the flow of its peak w0, of W/(W*·ν) | turbo.rs |
| `ETB_TRAVEL` | 0.04 | 0.03 to 0.1 | electronic-throttle cars, every pedal move | throttle used +0.3 % (gravel, turbo) | +1.7 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The electronic throttle | ecu.rs |
| `DROOP` | 0.6 | 0.4 to 2.5 | turbo cars, always | throttle used +0.5 % (gravel, turbo) | -0.7 % a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | The speed line's droop a and the flow of its peak w0, of W/(W*·ν) | turbo.rs |
| `TYRE_DAMPING_RATIO` | 0.05 | 0.01 to 0.06 | always | wheel load spread +1.1 % (tarmac) |  | The tyre's vertical damping as a fraction of critical against the hub's mass at the tyre's secant stiffness … | defaults.rs |
| `OIL_COOLANT_CONDUCTANCE` | 0.6 | 0.3 to 3 | always | cornering g +0.4 % (gravel, turbo) |  | The oil to the coolant through the oil-water exchanger, W/K per kW | heat.rs |
| `ALS_LIFT` | 0.1 | 0.02 to 0.11 | anti-lag cars, picking up the pedal | steering weight -0.1 % (gravel, turbo) | +1.9 % a 2023 1.6 turbo engine: N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm | The anti-lag map, a guess | ecu.rs |
| `DFCO_ON` | 800.0 | 600 to 1500 | ECU-idle cars, closed-pedal lifts |  | +2.0 % a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | Overrun fuel cut | ecu.rs |
| `REBOUND_DAMPING` | 6_500.0 | 2700 to 8000 | a car that states none |  | -1.8 % a four-wheel-drive car that states little on tarmac: yaw gained 1 s after braking in a turn in deg/s | Damping, N·s/m at the wheel, one rate each way | defaults.rs |
| `RUT_HOLLOW` | [0.0, 0.05] | 0 to 0.003; 0.013 to 0.06 | gravel, only when damp or wet | braking g -1.2 % (wet gravel) |  | Hollows along a loose road's wheel tracks at wear factor 1, m deep | build.rs |
| `DIP_SCALE` | 2.0 | 1 to 4 | tarmac, only when damp or wet | braking g -1.0 % (wet gravel) |  | Tarmac's settlement dips at wear factor 1, m deep | build.rs |
| `RIM_OVER_TYRE` | 5.0 | 2 to 10 | tyre crushed onto its rim | wheel load spread -0.8 % (gravel, turbo) |  | The crushed layer's stiffness over the tyre's vertical stiffness | flat.rs |
| `POND_MAX` | [0.06, 0.10] | 0.03 to 0.1; 0.05 to 0.2 | wet or damp stages, deepest puddles only | braking g -1.0 % (wet gravel) |  | The deepest a puddle stands, m | build.rs |
| `HOT_WEAR` | 0.02 | 0.01 to 0.04 | tread hotter than its window |  | +1.4 % a soft gravel tyre's wear over a hard one's | The abrasion a tread over its window's top gains per kelvin | tread.rs |
| `POTHOLE_TARMAC` | [0.005, 0.03, 0.08] | 0 to 0.01; 0.005 to 0.08; 0.02 to 0.3 | tarmac, only when damp or wet | braking g -0.9 % (wet gravel) |  | Candidates kept, tarmac by wear and gravel per unit wear factor, a share of the 16 m² squares | build.rs |
| `BUMP_DAMPING` | 4_500.0 | 2000 to 6500 | a car that states none |  | +1.3 % a front-wheel-drive car that states little on tarmac: yaw gained 1 s after braking in a turn in deg/s | Damping, N·s/m at the wheel, one rate each way | defaults.rs |
| `LAUNCH_REV_FRACTION` | 0.72 | 0.62 to 0.9 | test drivers only, standing starts |  | +1.2 % the Golf on tarmac: 0-100 km/h in s | The launch revs as a share of the rev limit | support.rs |
| `FRICTION` | 0.6 | 0.4 to 0.9 | only against rocks, kerbs and posts | wheel load spread +0.6 % (gravel) |  | The tyre's and the rim's sliding friction on rock, kerb and wood | obstacle.rs |
| `OIL_OPEN` | 358.15 | 343.1 to 363.1 | always, the oil sits in this band |  | +1.1 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | The oil cooler's thermostat opens over this band, K | heat.rs |
| `GEAR_ENGAGE` | 0.12 | 0.025 to 0.2 | a car stating no times and no kind |  | -1.0 % a four-wheel-drive car that states little on tarmac: 0-100 km/h in s | Shift times, s, where the core gives none and states no gearbox kind | defaults.rs |
| `H_NATURAL` | 10.0 | 5 to 15 | only a nearly standing car | wheel load spread +0.5 % (gravel) |  | Natural convection's floor, W/m²K | brakes.rs |
| `RADIATOR_FACE` | 2.0e-3 | 0.001 to 0.0022 | always | steering used +0.5 % (tarmac) |  | The radiator core's face, m2 per kW | heat.rs |
| `DRAG_FROM` | [0.5e-3, 1.5e-3] | 0 to 0.00015; 0.0002 to 0.001 **evidence: 0; 0.0002** | only in standing water | cornering g +0.7 % (wet tarmac) |  | The depths over which standing water starts to drag, m, whole from the second | brush.rs |
| `DFCO_OFF` | 300.0 | 100 to 500 | ECU-idle cars, closed-pedal lifts |  | +1.0 % the Golf on gravel: yaw gained 1 s after braking in a turn in deg/s | Overrun fuel cut | ecu.rs |
| `BERM` | [0.010, 0.025] | 0 to 0.03; 0.01 to 0.05 | road's edge, only damp or wet | sideslip -2.6 % (wet gravel) |  | What holds the water at the road's edge, at most, m | build.rs |
| `POCKET_SCALE` | 3.0 | 1 to 6 | tarmac's edge, only damp or wet | sideslip -2.5 % (wet gravel) |  | Tarmac's edge pockets at wear factor 1, m deep | build.rs |
| `T_EM_MAX` | 1423.15 | 1240 to 1423 **evidence: 1263** | anti-lag cars, off the pedal; launch | throttle used +0.2 % (gravel, turbo) |  | The most the exhaust reaches, K | turbo.rs |
| `LEFT_IN_TRACK` | 0.1 | 0.05 to 0.3 | rear wheels in standing water, in line | steering used +0.9 % (wet gravel, worn) |  | The share of the water's depth left in a cleared path | wake.rs |
| `TYRE_WIDTH` | 0.20 | 0.14 to 0.215 | a car that states no tyre width |  | +0.5 % a made four-wheel-drive car on tarmac: yaw gained 1 s after lifting off in a turn in deg/s | Tread width, m, where a car's core states no tyre width | defaults.rs |
| `ALS_REARM` | 0.3 | 0.22 to 0.5 | anti-lag cars, picking up the pedal | throttle used +0.1 % (gravel, turbo) |  | The anti-lag map, a guess | ecu.rs |
| `POTHOLE_RADIUS` | [[0.2, 0.6], [0.25, 0.9]] | 0.1 to 0.3; 0.3 to 0.9; 0.15 to 0.4; 0.5 to 1.2 | only on damp or wet roads | steering weight -1.0 % (wet tarmac) |  | Radius ranges, m, and depth ranges at the middle, m | build.rs |
| `TEXTURE_LOOSE` | 0.003 | 0.001 to 0.01 | gravel, only in the wet setting | steering weight -0.8 % (wet tarmac) |  | Texture depths, m | build.rs |
| `ALS_CUT` | 0.3 | 0 to 0.6 | anti-lag cars, off the pedal | steering weight -0.2 % (gravel, turbo) |  | The anti-lag map, a guess | ecu.rs |
| `POTHOLE_GRAVEL` | 0.15 | 0.03 to 0.6 | gravel, only when damp or wet | throttle used +0.2 % (wet gravel) |  | Candidates kept, tarmac by wear and gravel per unit wear factor, a share of the 16 m² squares | build.rs |
| `RAM_RATIO` | 0.3 | 0.2 to 0.5 | always when moving, over the fan's air | steering weight -0.1 % (gravel, turbo) |  | The ram air at the core is this share of the car's speed | heat.rs |
| `METAL_HEAT_CAPACITY` | 200.0 | 100 to 400 | always, only how fast the water warms | steering weight -0.1 % (gravel, turbo) |  | ---- Masses and sizes, per kW of peak power The engine metal that follows the coolant's temperature, J/K per … | heat.rs |
| `IDLE_FLOOR_P` | 0.1 | 0.08 to 0.2 | ECU-idle cars, closed pedal, near idle | steering weight -0.1 % (gravel, turbo) |  | The idle loop's least air over idle with the fuel on | ecu.rs |
| `PI_CAP` | 3.5 | 3.3 to 4.5 | turbo cars' calibration; cap in ruleless classes |  |  | The first boost target's assumptions | calibrate.rs |
| `IDLE_GAIN` | 2.0 | 0.5 to 5 | curve engine only, below idle |  |  | The idle governor's gain, N·m per rad/s of speed error | curve_model.rs |
| `IDLE_MAX_FRACTION` | 0.35 | 0.15 to 0.6 | curve engine only, far below idle |  |  | The idle hold's most torque, as a share of peak torque | curve_model.rs |
| `IDLE_PEDAL` | 0.05 | 0.005 to 0.1 | curve engine only, below idle |  |  | The throttle under which the idle hold acts | curve_model.rs |
| `ALS_BURN` | 0.6 | 0.3 to 0.9 | anti-lag cars, off the pedal |  |  | The anti-lag map, a guess | ecu.rs |
| `ALS_TRIM` | 0.2 | 0 to 0.3 | anti-lag cars, off the pedal |  |  | The anti-lag map, a guess | ecu.rs |
| `ANTI_STALL_FULL` | 300.0 | 200 to 350 | ECU-idle cars, closed pedal, under idle |  |  | Anti-stall | ecu.rs |
| `ANTI_STALL_ZERO` | 0.5 | 0.3 to 0.55 | ECU-idle cars, closed pedal, under idle |  |  | Anti-stall | ecu.rs |
| `FIRE_RPM` | 150.0 | 80 to 220 | starting and stalling | not driven | not run | No combustion below this speed, rpm | ecu.rs |
| `START_PEDAL` | 0.9 | 0.5 to 0.97 | anti-lag cars, standing start |  |  | Launch control, once armed on cars whose class ran anti-lag | ecu.rs |
| `ETA_C_MIN` | 0.4 | 0.2 to 0.55 | almost never |  |  | Compressor efficiency over flow only | turbo.rs |
| `TAU_SPRING` | 0.01 | 0.005 to 0.05 | cable-throttle turbo cars, boost changing fast |  |  | The wastegate, a guess | turbo.rs |
| `SNOWBANK_RESISTANCE` | 0.15 | 0.05 to 0.4 | snow stages, wheels on the ploughed bank |  |  | What a snowbank costs a rolling wheel over road snow's coefficient, per newton of load | handle.rs |
| `ACTUATOR_THRESHOLD` | 7500.0 | 5000 to 1.1e+04 | only in hard crashes, Reduced and up |  |  | The shift actuator's threshold on our car, for the game's 3000 | rules.rs |
| `DOWNSHIFT_OF_LANDING` | 0.9 | 0.75 to 0.97 | automatic gears, high torque peak or wide gears |  |  | A downshift point is held under this share of the speed the engine lands at after the upshift out of the gear … | aids.rs |
| `DOWNSHIFT_OF_PEAK` | 0.6 | 0.65 to 1.05 **evidence: 0.9** | automatic gears, second gear and up |  |  | A downshift waits for the engine to fall under this share of the speed of peak torque | aids.rs |
| `LOCK_INPUT` | [0.7, 1.0] | 0.5 to 0.9; 0.95 to 1.15 | clutch help on, near idle in gear |  |  | The gearbox input speeds, as shares of idle, between which the lock fades in | aids.rs |
| `REQUEST_DWELL` | 0.5 | 0.4 to 0.9 | automatic gears only |  |  | The least time between two gear requests of the automatic gears, s | aids.rs |
| `UPSHIFT_AT_LIMIT` | 0.97 | 0.9 to 0.98 | automatic gears, shift point near the limiter |  |  | An engine this close to its rev limit is shifted up whatever the gear's race shift point is | aids.rs |
| `INNER_OVER_OUTER` | 0.65 | 0.65 to 0.73 | cooling of every disc | not driven | not run | The ring's inner radius over its outer | brakes.rs |
| `CONTROL_ARM_BEND` | [0.06, 0.02] | 0.03 to 0.1; 0 to 0.04 | only after an arm is damaged |  |  | How far a bent control arm leaves the lower ball joint from its place at full damage, m, back and inboard | damage.rs |
| `FOLD` | [0.25, 0.2] | 0.1 to 0.5; 0.05 to 0.4 | only when an arm is broken |  |  | How far the wheel of a broken control arm folds, rad | damage.rs |
| `ANTI_ROLL_STIFFNESS_GRAVEL` | 17_000.0 | 0 to 3e+04 | an axle that states no bar |  |  | Roll stiffness of an axle's anti-roll bar, N·m/rad, by the variant's surface, where the core states no bar | defaults.rs |
| `BODY_CLEARANCE` | 0.25 | 0.18 to 0.32 | only a car without a model hull |  |  | The box's floor over the tyres' contact level at init, m | defaults.rs |
| `BREAKAWAY_SPEED` | 5.0 | 2 to 20 | stalled car in gear, near rest |  |  | A dead engine holds the car up to its breakaway torque at rest, falling to its turning friction at this … | defaults.rs |
| `FALLBACK_BUMP_STOP_RATE` | 80_000.0 | 5e+04 to 3e+05 | a car that states none, bottoming |  |  | Bump-stop rate, N/m along the strut, where the corner gives none | defaults.rs |
| `PUSH_START_FRACTION` | 0.5 | 0.42 to 0.65 | dead engine, in gear, wheels turning |  |  | The wheels turning a dead engine over this share of its idle speed start it | defaults.rs |
| `SHIFT_LATENCY` | 0.05 | 0.01 to 0.1 | a car stating no times and no kind |  |  | Shift times, s, where the core gives none and states no gearbox kind | defaults.rs |
| `SPRING_BASE` | 0.75 | 0.6 to 0.77 | a live axle that states none |  |  | A live axle's springs' spacing over its track where the core states none | defaults.rs |
| `STALL_SPEED_FRACTION` | 0.4 | 0.15 to 0.4 **evidence: 0.25** | in gear, engine dragged under idle |  |  | The engine dies when the clutch drags it under this share of its idle speed, so a clutch dumped on held or … | defaults.rs |
| `STARTER_TORQUE_FRACTION` | 0.4 | 0.15 to 0.4 **evidence: 0.2** | dead engine, ignition held |  |  | The starter's torque over the breakaway torque, as a share of the engine's peak | defaults.rs |
| `STUB_INERTIA` | 0.002 | 0.0005 to 0.007 | only after a driveshaft breaks |  |  | What a broken driveshaft leaves turning in the differential, kg m² | defaults.rs |
| `VISCOUS_TIME_S` | 3.0 | 1 to 6 | a viscous diff that states no rating |  |  | Viscous diff coefficient per unit of, s | defaults.rs |
| `BODY_CONDUCTANCE` | 0.12 | 0.05 to 0.4 | always; counts only without the radiator |  |  | The engine's outside, W/K per kW | heat.rs |
| `BOIL_HEAT` | 2.1e6 | 1.7e+06 to 2.26e+06 | only once the coolant boils at 129 °C |  |  | What a kilogram of coolant takes to boil off, J/kg | heat.rs |
| `BRAKE_EFFICIENCY` | 0.30 | 0.25 to 0.36 | only with the simple curve engine |  |  | The brake efficiency a model with no fuel flow is taken to have, to get the fuel's power from the engine's | heat.rs |
| `CAP_PRESSURE` | 1.1e5 | 6.5e+04 to 1.6e+05 | only with a holed radiator |  |  | ---- Losses The coolant system's cap, Pa over the air | heat.rs |
| `DERATE_LOSS` | 0.6 | 0.3 to 0.9 | only overheated, water over 110 °C |  |  | ---- Consequences The ECU derates over this coolant temperature, K, to the loss `DERATE_LOSS` of the … | heat.rs |
| `DESIGN_FACE_SPEED` | 10.0 | 10 to 10 | always |  |  | The core's NTU at `DESIGN_FACE_SPEED`, m/s, which is only where it is stated | heat.rs |
| `DESIGN_NTU` | 0.75 | 0.5 to 1.5 | always |  |  | The core's NTU at `DESIGN_FACE_SPEED`, m/s, which is only where it is stated | heat.rs |
| `DRY_FRICTION` | 0.15 | 0.05 to 0.5 | only after most of the oil is lost |  |  | A dry crank's friction as a share of the peak torque, and how long it runs dry before the bearings go, s | heat.rs |
| `DRY_SECONDS` | 60.0 | 10 to 180 | only after most of the oil is lost |  |  | A dry crank's friction as a share of the peak torque, and how long it runs dry before the bearings go, s | heat.rs |
| `FAN_BAND` | 5.0 | 2 to 10 | only slow or standing, water over 98 °C |  |  | The cooling fan comes on over 5 K from this, K | heat.rs |
| `FAN_SPEED` | 3.0 | 2 to 4.5 | under 10 m/s with the fan on |  |  | The fan's air through the core, m/s | heat.rs |
| `LEVEL_DRY` | 0.35 | 0.2 to 0.6 | only after a leak or a boil |  |  | The coolant level above which the radiator is full, and under which the pump takes air and the block is dry | heat.rs |
| `LEVEL_FULL` | 0.85 | 0.75 to 0.95 | only after a leak or a boil |  |  | The coolant level above which the radiator is full, and under which the pump takes air and the block is dry | heat.rs |
| `MOTORED_SHARE` | 0.5 | 0.3 to 0.7 | on the overrun with the fuel cut |  |  | A fuel-cut engine drags the car and heats itself | heat.rs |
| `OIL_LEAK` | 0.075 | 0.015 to 0.3 | only after damage to the oil system |  |  | The oil's hole at the damage word's lost pressure of 1, kg/s | heat.rs |
| `OIL_METAL_HEAT_CAPACITY` | 100.0 | 30 to 200 | always, only how fast the oil warms |  |  | The sump, filter, crank and bearing metal that follow the oil, J/K per kW | heat.rs |
| `OIL_REFERENCE` | 368.15 | 353.1 to 373.1 | always, but only the gauge shows it |  |  | The oil's temperature the pump's pressure is given at, K, and the kelvins that thin or thicken it e-fold | heat.rs |
| `OIL_THINNING` | 50.0 | 35 to 80 | always, but only the gauge shows it |  |  | The oil's temperature the pump's pressure is given at, K, and the kelvins that thin or thicken it e-fold | heat.rs |
| `RADIATOR_HOLE` | 3.0e-5 | 5e-06 to 0.0002 | only after a hit that splits the radiator |  |  | A radiator hole at the full damage word's area, m2 | heat.rs |
| `RELIEF_PRESSURE` | 4.7 | 3.9 to 6 | over 3100 rpm, only the gauge |  |  | The relief valve's pressure at the gauge, bar | heat.rs |
| `SUPPLY_DRY` | 0.15 | 0.05 to 0.25 | only after damage to the oil system |  |  | The oil supply at which bearings begin to starve and at which they run dry | heat.rs |
| `SUPPLY_OK` | 0.5 | 0.35 to 0.75 | only after damage to the oil system |  |  | The oil supply at which bearings begin to starve and at which they run dry | heat.rs |
| `T_DERATE` | 383.15 | 373.1 to 391.1 | only overheated, water over 110 °C |  |  | ---- Consequences The ECU derates over this coolant temperature, K, to the loss `DERATE_LOSS` of the … | heat.rs |
| `T_FAIL` | 423.15 | 408.1 to 443.1 | only after damage or a long overheat |  |  | The block's limit, K, and the oil's, K | heat.rs |
| `T_FAN` | T_FULL - 3.0 | 362.1 to 376.1 | only slow or standing, water over 98 °C |  |  | The cooling fan comes on over 5 K from this, K | heat.rs |
| `T_OIL_FAIL` | 453.15 | 433.1 to 473.1 | only after damage or a long overheat |  |  | The block's limit, K, and the oil's, K | heat.rs |
| `ARCH_RUB` | 500.0 | 100 to 1500 | only when an arm is broken |  |  | The torque a wheel folded into its arch rubs with, N m | solve.rs |
| `ARM_STRENGTH` | 32.0 | 11 to 50 | only in hard hits on rocks or kerbs |  |  | The most an arm carries across the car before it bends, N per kg of the car's mass | obstacle.rs |
| `GIVE_MAX` | 0.15 | 0.08 to 0.2 | only once an arm has given way |  |  | How far the wheel moves back in the body before it is against it and the body takes the push, m | obstacle.rs |
| `STRAP_RATE` | 1.0e6 | 4e+05 to 2e+06 | a wheel hanging at full droop |  |  | The droop strap's rate along the element, N/m | suspension.rs |
| `GRAZE` | 0.05 | 0.03 to 0.1 | only sliding along wall ends |  |  | A solid's side the body reaches past by no more than this is only grazed, m | find.rs |
| `PARKING_SPEED` | 0.1 | 0.05 to 1 | steering a wheel under 0.1 m/s |  |  | The rolling speed, m/s, by which van der Jagt's rounding of the slide has faded out | bore.rs |
| `CAMBER_MU_LIMIT` | 10.0 * core::f64::consts::PI / 180.0 | 0.087 to 0.262 | a wheel leaning past 10 deg |  |  | The inclination past which the peak friction's camber term stops growing, rad | brush.rs |
| `LEAK_GAIN` | 2.0 | 0.5 to 10 | only after a cut tyre |  |  | A pinch just over the limit leaks with this time constant, s, and a large one no faster than `LEAK_TAU_FAST` | flat.rs |
| `LEAK_TAU_FAST` | 4.0 | 0.5 to 5 | only after a cut tyre |  |  | A pinch just over the limit leaks with this time constant, s, and a large one no faster than `LEAK_TAU_FAST` | flat.rs |
| `LEAK_TAU_SLOW` | 20.0 | 6 to 120 | only after a cut tyre |  |  | A pinch just over the limit leaks with this time constant, s, and a large one no faster than `LEAK_TAU_FAST` | flat.rs |
| `RIM_FRICTION` | [0.5, 0.45, 0.55, 0.25, 0.5, 0.08, 0.4] | 0.3 to 0.6; 0.3 to 0.8; 0.3 to 0.6; 0.1 to 0.4; 0.3 to 0.7; … | a flat tyre on its rim |  |  | The rim's sliding friction on a surface by NGP's material class and, last, grass and other soil under class … | flat.rs |
| `RIM_WET_LOSS` | 0.3 | 0 to 0.5 | flat tyre on its rim, wet |  |  | The rim's sliding friction on a surface by NGP's material class and, last, grass and other soil under class … | flat.rs |
| `FLAT_ROLLING` | 0.06 | 0.017 to 0.2 | tyre over half deflated |  |  | The rolling resistance coefficient of an airless tyre, a guess | pressure.rs |
| `COLLECT` | [0.5, 30.0] | 0.25 to 1.5; 10 to 60 | wet and damp stages, always |  |  | How much of the routed rain passes a cell, log-scaled from the first to the second drainage length, m | build.rs |
| `CROWN_BELOW` | 6.0 | 3 to 12 | damp stages, trees below the road |  |  | The trees' shelter over the road | build.rs |
| `CROWN_COVER` | 0.25 | 0.1 to 0.45 | damp stages with trees beside the road |  |  | The trees' shelter over the road | build.rs |
| `CROWN_REACH` | [10.0, 7.0, 5.0] | 6 to 15; 4 to 11; 2.5 to 8 | damp stages with trees beside the road |  |  | The trees' shelter over the road | build.rs |
| `DAMP_BASE` | 0.0 | 0 to 0.6 | damp stages, always |  |  | Damp | build.rs |
| `DAMP_COLLECT` | 1.1 | 0.5 to 2 | damp stages, always |  |  | Damp | build.rs |
| `DAMP_HALO` | 1.5 | 0.3 to 3 | damp stages, beside puddles |  |  | Damp | build.rs |
| `DAMP_NOISE` | 2.4 | 1 to 3.5 | damp stages, always |  |  | Damp | build.rs |
| `DAMP_POND_LOSS` | 0.004 | 0.001 to 0.01 | damp stages, all puddles |  |  | Damp | build.rs |
| `DAMP_POND_SHARE` | 0.6 | 0.3 to 0.9 | damp stages, all puddles |  |  | Damp | build.rs |
| `DAMP_SHELTER` | 1.6 | 0.5 to 2.5 | damp stages, always |  |  | Damp | build.rs |
| `DIP` | 0.007 | 0.003 to 0.012 | tarmac, only when damp or wet |  |  | Tarmac's settlement dips at wear factor 1, m deep | build.rs |
| `DIP_FROM` | [0.55, 0.9] | 0.4 to 0.65; 0.75 to 1 | tarmac, only when damp or wet |  |  | Tarmac's settlement dips at wear factor 1, m deep | build.rs |
| `EDGE_SAG` | 0.006 | 0.001 to 0.02 | tarmac's edge, only damp or wet |  |  | Tarmac's edge sag at wear factor 1, m, over this distance from the edge, m | build.rs |
| `EDGE_SAG_WIDTH` | 0.6 | 0.3 to 1.2 | tarmac's edge, only damp or wet |  |  | Tarmac's edge sag at wear factor 1, m, over this distance from the edge, m | build.rs |
| `FLOW_OVER` | [1.0, 0.5] | 1 to 1; 0 to 1 | wet gravel, water running in ruts |  |  | How much of the texture's depth the running water must rise over to count | build.rs |
| `PATCH_SCALES` | [15.0, 5.0, 1.5] | 8 to 30; 3 to 10; 0.8 to 3 | wet and damp stages, always |  |  | The road's patches of wetness | build.rs |
| `PATCH_WEIGHTS` | [0.5, 0.3, 0.2] | 0.35 to 0.7; 0.2 to 0.35; 0.1 to 0.3 | wet and damp stages, always |  |  | The road's patches of wetness | build.rs |
| `POCKET` | 0.04 | 0.01 to 0.06 | tarmac's edge, only damp or wet |  |  | Tarmac's edge pockets at wear factor 1, m deep | build.rs |
| `POCKET_FROM` | [0.5, 0.75] | 0.35 to 0.6; 0.65 to 0.95 | tarmac's edge, only damp or wet |  |  | Tarmac's edge pockets at wear factor 1, m deep | build.rs |
| `POCKET_WIDTH` | 0.7 | 0.3 to 1.2 | tarmac's edge, only damp or wet |  |  | Tarmac's edge pockets at wear factor 1, m deep | build.rs |
| `POTHOLE_DEPTH` | [[0.015, 0.040], [0.030, 0.090]] | 0.01 to 0.03; 0.03 to 0.08; 0.015 to 0.05; 0.05 to 0.15 | only on damp or wet roads |  |  | Radius ranges, m, and depth ranges at the middle, m | build.rs |
| `RUT` | [0.004, 0.030] | 0.002 to 0.01; 0.008 to 0.045 | only in the wet | not driven | not run | Rut depths at wear factor 1, m | build.rs |
| `RUT_HOLLOW_FROM` | [0.4, 0.8] | 0.25 to 0.55; 0.65 to 0.95 | gravel, only when damp or wet |  |  | Hollows along a loose road's wheel tracks at wear factor 1, m deep | build.rs |
| `RUT_HOLLOW_SCALE` | 2.5 | 1 to 5 | gravel, only when damp or wet |  |  | Hollows along a loose road's wheel tracks at wear factor 1, m deep | build.rs |
| `TEXTURE_PATCH` | 25.0 | 5 to 150 | tarmac, only in the wet setting |  |  | Tarmac's texture varies by this share either way over patches of `TEXTURE_PATCH` m, so the film over it does | build.rs |
| `TEXTURE_TARMAC` | [0.0004, 0.0007, 0.0010] | 0.0002 to 0.0007; 0.0004 to 0.0012; 0.0006 to 0.002 | tarmac, only in the wet setting |  |  | Texture depths, m | build.rs |
| `TEXTURE_VARY` | 0.3 | 0.15 to 0.6 | tarmac, only in the wet setting |  |  | Tarmac's texture varies by this share either way over patches of `TEXTURE_PATCH` m, so the film over it does | build.rs |
| `TRACK_WANDER` | 0.25 | 0.1 to 0.5 | only on damp or wet roads |  |  | How far a track wanders across the road, m, over this length along it, m | build.rs |
| `TRACK_WIDTH` | 0.22 | 0.15 to 0.5 | only on damp or wet roads |  |  | A track's half width, m | build.rs |
| `UNEVEN` | [0.004, 0.008] | 0.002 to 0.01; 0.004 to 0.025 | only on damp or wet roads |  |  | Unevenness at wear factor 1, m, and its octaves' weights | build.rs |
| `UNEVEN_WEIGHTS` | [0.5, 0.3, 0.2] | 0.41 to 0.59; 0.28 to 0.33; 0.13 to 0.26 | only on damp or wet roads |  |  | Unevenness at wear factor 1, m, and its octaves' weights | build.rs |
| `WET_BASE` | 0.2 | 0 to 0.4 | wet stages, always |  |  | Wet | build.rs |
| `WET_COLLECT` | 0.7 | 0.4 to 1 | wet stages, always |  |  | Wet | build.rs |
| `WET_DRIEST` | 0.3 | 0.15 to 0.6 | wet stages, always |  |  | Wet | build.rs |
| `WET_FILM` | 0.2e-3 | 0.0001 to 0.0005 | wet stages, where water covers the texture |  |  | Wet | build.rs |
| `WET_HALO` | 1.2 | 0.3 to 3 | wet stages, beside puddles |  |  | Wet | build.rs |
| `WET_NOISE` | 1.0 | 0 to 1.5 | wet stages, always |  |  | Wet | build.rs |
| `WET_RAIN_MM_H` | 6.0 | 2 to 15 | wet stages, always |  |  | The rain under `Level::Wet`, mm/h | field.rs |

## Tyres

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `BORE_RADIUS_SHARE` | 2.0 / 3.0 | The bore radius over the contact radius | source | Rill, eq. 3.98 | bore.rs |
| `RELAXATION_OVER_HALF_LENGTH` | 5.0 / 6.0 | The twist's relaxation length over the patch's half length at zero slip | source | arXiv 2303.03018; Rill's Fig. 3.47 | bore.rs |
| `M_CY` | 0.6 | Load exponent of the cornering stiffness, Cy ~ Fz^M_CY | source | arXiv 2305.18422; avon-racing-tyre-data-2001-2003 | brush.rs |
| `M_CX` | 1.2 | Load exponent of the longitudinal slip stiffness, Cx ~ Fz^M_CX | source | MF 6.1 | brush.rs |
| `KX_OVER_KY` | 1.4 | Longitudinal over cornering stiffness at the nominal load | source | MF 6.1; github-race-tyre-tir-2026 | brush.rs |
| `HARD_KX_OVER_KY` | 1.1 * KX_OVER_KY | The hard-surface brush's longitudinal over cornering stiffness, 1.1 times `KX_OVER_KY` | set to match |  | brush.rs |
| `N_MU_Y` | 0.87 | Load exponent of the lateral peak force from the reference load up, Fy ~ Fz^N_MU_Y | source | arXiv 2305.18422 | brush.rs |
| `N_MU_X` | 0.93 | Load exponent of the longitudinal peak force | source | MF 6.1 | brush.rs |
| `TRAIL_OVER_HALF_LENGTH` | 0.43 | The pneumatic trail at small slip over the contact patch's half length, t0/a, at the calibration load | inferred | Tyre and Vehicle Dynamics, Fig. 3.36 | brush.rs |
| `M_TRAIL` | 0.35 | Load exponent of the pneumatic trail at small slip over the half contact length, t0/a ∝ Fz^M_TRAIL | source | MF 6.1 | brush.rs |
| `M_HALF_LENGTH` | 0.6 | Load exponent of the contact patch's half length, a ∝ Fz^0.6 | source | MF 6.1 | brush.rs |
| `V_S`, `STRIBECK_EXP`, `MU_C_OVER_S`, `SPEED_DECAY` | 7.0; 3.0; 0.8; 0.008 | The friction curve against sliding speed | set to match | Control 4, 1998; VSD 39, 2003; Lambourn & Wesley, TRL PPR496 2010; SAE 760029; TRR 621 | brush.rs |
| `V_SHAPE` | 16.7 | The rolling speed, m/s, above which the friction's sliding speed scales with the theoretical slip instead of … | source | MF 6.1; SAE 760029; TRR 621 | brush.rs |
| `WET_LEAD_LOSS` | 0.4 | The share of the static friction's lead sideways that a fully wet road takes from the start | set to match |  | brush.rs |
| `SLIDE_SLIP_V_MIN` | 2.8 | The lowest speed, m/s, the lateral transition follows the slip at | source | SAE 760029 | brush.rs |
| `FILM_MAX` | 0.7e-3 | Water film at W = 1 | source | PLOS ONE 2025, Table 2; ASTM E274 | brush.rs |
| `TREAD_NEW` | 8.0e-3 | Groove depth of a new tyre, 8 mm | source | ADAC's 2026 | brush.rs |
| `ROAD_TEXTURE` | 0.7e-3 | Mean profile depth of the road's macrotexture, 0.7 mm, which drains with the grooves and keeps a lifted … | source | LCA 2017 | brush.rs |
| `V_TOTAL` | 24.98 | Total hydroplaning speed, m/s | source | NASA TN D-2056 | brush.rs |
| `DRAIN_SPEED` | 6.3 | Drainage speed of the tread, m/s | set to match | Williams & Evans, ASTM STP 793, 1983; SWOV R-73-08, 1973; TRR 621; autobild-contidrom-sportscars; continental-2021-test-report | brush.rs |
| `FILM_EXP` | 0.43 | The onset's film exponent | source | Ketabdari et al., PLOS ONE 2022 | brush.rs |
| `LIFT_AT` | 2.2 | Speed over v_on at which a patch on a road without texture is wholly lifted, unless `V_TOTAL` is higher | set to match |  | brush.rs |
| `TEXTURE_LIFT` | 50.0 | The road texture's share of the speed of whole lift, m/s, at a texture and film of 0.7 mm, ∝ texture and … | set to match |  | brush.rs |
| `WET_KEPT` | 0.05 | Wet friction kept at total hydroplaning | source | Horne & Dreher, NASA TN D-2056, 1963 | brush.rs |
| `WET_COULOMB_LOSS` | 0.25 | The Coulomb level's loss on a wet surface at fast sliding, times the wetness W | set to match | Lambourn & Wesley, TRL PPR496 2010; ASTM E274 | brush.rs |
| `LOW_MU_KNEE`, `LOW_MU_EXPONENT` | 0.55; 1.0 | Slip stiffness on low-friction hard surfaces | source | Lund 2007, Table 7.1; SAE 2010-01-0374 | brush.rs |
| `CAMBER_OVER_CORNERING` | 0.05 | Camber stiffness over cornering stiffness, C_gamma / C_alpha | source | MF 6.1 | brush.rs |
| `THIN_FILM_LOSS` | 0.0037 | The wet peak's loss with speed on a thin film, per m/s over `THIN_FILM_FROM` at W = 1 | decision | Räder, 1986; Rallye Deutschland 2017; Beautru 2012 | brush.rs |
| `THIN_FILM_FROM` | 60.0 / 3.6 | The speed the thin-film loss starts from, m/s | source | Reimpell & Sponagel 1986 | brush.rs |
| `THIN_FILM_BY_FILM` | [(0.0, 0.0), (0.2, 0.0014), (0.5, 0.0058), (0.7, 0.0074), … | The thin-film loss of Reimpell & Sponagel 1986 per m/s over 60 km/h against the film, mm | source | Reimpell & Sponagel 1986 | brush.rs |
| `WATER_DENSITY` | 1000.0 | Water's density, kg/m^3 | source | textbook: fresh water | brush.rs |
| `DISPLACEMENT_DRAG` | 0.75 | The displacement drag coefficient of a tyre in standing water on its frontal area in the water, below its … | source | EASA NPA 14/2004; vti-carlson-2021-rr-water-snow | brush.rs |
| `DAMP_W` | 0.25 | The wetness of NGP's damp tarmac, where `DAMP_LOSS` is whole | the game's |  | brush.rs |
| `DAMP_LOSS` | 0.098 | The friction lost at damp on top of NGP's damp surface values, so that the brush's damp peak is 0.82 of dry … | decision | Persson et al., Nature Materials 3, 2004; TU Darmstadt 1998; FAT 299 and Klempau 2004 | brush.rs |
| `DAMPING_X`, `DAMPING_Y` | 1000.0; 425.0 | Carcass damping against the deflection's rate, N/(m/s), longitudinal and lateral | source | Hochschule Regensburg 2009; Wheel Dynamics, DINAME 2007 | brush.rs |
| `CARCASS_X` | 450_000.0 | Longitudinal carcass stiffness at the calibration pressure, N/m | source | Schmeitz & Pacejka, VSD 48 S1, 2010, eqs. 17-20; MF 6.1; Veld 2008, Table 4.2 | brush.rs |
| `PDY3` | 2.4957 | MF 6.1 example, `PDY3` | source | MF 6.1 | camber.rs |
| `PDX3` | 0.94173 | MF 6.1 example, `PDX3` | source | MF 6.1 | camber.rs |
| `LOAD_EXPONENT` | 0.8 | Rated-load exponent on the annulus volume | source | etrto-2015-malinverni-standardisation | catalogue.rs |
| `VERTICAL_OVER_LOAD_PER_HEIGHT` | 4.3 | Vertical stiffness times sidewall height over the rated load | source | MF 6.1 | catalogue.rs |
| `PATCH_FILL` | 0.8 | The share of the contact pressure balance the patch's tread area takes, `f` in `a0 = fz0 /` | source | Pacejka Table 9.3; tno-205-60r15; continental-225-50r18 | catalogue.rs |
| `FLANGE` | 0.0175 | The height of a rim's flange over its bead seat, m | source | gent-walter-2006 | flat.rs |
| `CRUSHED_LAYER` | 0.0275 | The thickness of the crushed layer under the flange, m | source | kth-2015-rallycross-jump-simulation | flat.rs |
| `ROLLING_LOSS` | 0.02 | The rolling radius a tyre loses with all its air | source | IOP Conf. Ser. 252, 2017 | flat.rs |
| `PINCH_ENERGY` | 220.0 | The crushed layer's energy at which the wall is cut, J | source | DOT 139 | flat.rs |
| `GRAVEL_DEPTH_LEVEL`, `DIRT_DEPTH_LEVEL`, `SNOW_DEPTH_LEVEL` | [(0.015, 1.0), (0.030, 0.96)]; [(0.009, 1.0), (0.020, … | The factor on a ground's grip at its loose layer's depth, linear between the two depths and held past them | decision | TR-10-11, Fig. 13 | grip.rs |
| `GRAVEL_DAMP_LEVEL` | 1.0 / 0.925 | Gravel's level at damp over NGP's | decision | Moyer 1933; González 2015; buck-coutermarsh-shoop-2010 | grip.rs |
| `HEAP_DEPTH` | 0.05 | The loose layer's depth, m, that heaps up whole ahead of a locked wheel | source | DOT HS 808; Finland 2021 | grip.rs |
| `GRAVEL_ALPHA0_DEG` | 6.3 | Gravel's shear law reaches 1 - 1/e of the friction at this slip angle on dry deep gravel, degrees | source | TR-10-11 p. 11 | loose.rs |
| `GRAVEL_WET_ALPHA0_DEG` | 9.7 | The same on wet gravel | source | SAE 2010-01-0374 | loose.rs |
| `GRAVEL_DEPTH_ALPHA0_DEG` | [(0.009, 3.4), (0.0175, 4.8), (0.025, GRAVEL_ALPHA0_DEG)] | Dry gravel's α0, degrees, at NGP's loose layer depths, m | set to match | Gee-Clough & Sommer 1981; El-Razaz 1988; Metz 1993; Hindiyeh 2013 | loose.rs |
| `SNOW_HELD_LEVEL` | 0.40 | The share of snow's level the snow held in the tread carries | source | Baliga & Hiregoudar, Chalmers MSc 2018; Albinsson et al., AVEC'16, Fig. 7; Hjort et al., AVEC'24, Fig. 2b; Arctic 2021; Sweden 2018 | loose.rs |
| `SNOW_HELD_STIFFNESS` | 0.14 | The held snow's share of the longitudinal slip stiffness | source | Baliga & Hiregoudar 2018 | loose.rs |
| `PFZ1` | 0.88241 | MF 6.1 example, `VERTICAL_STIFFNESS`'s pressure term | source | MF 6.1; Yoon & Kim 2021 | pressure.rs |
| `PPY1`, `PPY2` | 0.34039; 1.1056 | MF 6.1 example, the cornering stiffness against pressure and the pressure's share in the load that sets its … | source | MF 6.1; arXiv 2305.18422 | pressure.rs |
| `PKY2`, `PKY4` | 3.313; 2.7364 | MF 6.1 example, the load shape of the cornering stiffness, which `PPY2` bends | source | MF 6.1 | pressure.rs |
| `LOAD_OVER_SET_LOAD` | 0.5 / 0.69 | The brush's `fz0` over the MF 6.1 example's `Fz0`, so the load the cornering stiffness's pressure term is … | source | MF 6.1 | pressure.rs |
| `PPX1`, `PPX2` | -0.8733; 0.7035 | MF 6.1 example, the longitudinal slip stiffness against pressure, linear and quadratic | source | MF 6.1 | pressure.rs |
| `PCFY3` | 0.69715 | MF 6.1 example, the lateral carcass stiffness against pressure | source | MF 6.1 | pressure.rs |
| `QSY8` | -0.4 | MF 6.1 example, the rolling resistance against pressure, `(p / p0)^QSY8` | source | MF 6.1 | pressure.rs |
| `TYRE_SHARE` | 0.5 | The share of the patch's friction power that goes into the tyre | source | arXiv 2407.12989; VSD 2022, Table 3 | thermal.rs |
| `RUBBER_CONDUCTIVITY` | 0.25 | The tread rubber's thermal conductivity, W/(m·K) | source | Gent & Walter, The Pneumatic Tire, NHTSA DOT HS 810 561, 2006, ch. 1; PhD Surrey 2016 | thermal.rs |
| `AIR_CONDUCTIVITY`, `AIR_VISCOSITY` | 0.0257; 1.51e-5 | Air at 20 °C | source | textbook: dry air | thermal.rs |
| `STILL_AIR` | 10.0 | A standing tyre's cooling in still air, W/(m²·K) | source | textbook: Holman, Heat Transfer | thermal.rs |
| `ROAD_OVER_AIR` | 10.0 | The road's temperature over the air's where a stage gives none, K | source | VSD 2022, Table 2 | tread.rs |
| `START_C` | 35.0 | Maximum artificial heating at a stage start, °C | source | WRC Sporting Regulations 13.1.3 | tread.rs |
| `RUBBER_DENSITY` | 1052.0 | The tread rubber's density, kg/m³ | source | Polymers 15 2023 | tread.rs |
| `TREAD_SPECIFIC_HEAT`, `CARCASS_SPECIFIC_HEAT` | 2400.0; 1600.0 | The tread's specific heat, J/(kg·K), and the carcass's | source | VSD 2022, Table 2 | tread.rs |
| `GROOVE_SHARE` | 0.17 | The share of the tread band's area the grooves take, from the tread rule of the FIA 2006 | source | FIA 2006; pirelli-citroen-racing-trophy-2011; ep4605249b1-michelin-rally-block | tread.rs |
| `BAND_DENSITY`, `SIDEWALL_DENSITY` | 20.2; 5.9 | The areal densities of a tyre's tread band and sidewall, kg/m² | source | Gent & Walter, ch. 10; michelin-recommendations-2018-03; versenyabroncs-hankook-rally-weights; dmack-2011-wrc-technical-information | tread.rs |
| `ROAD_CONDUCTION` | 12_000.0 | The road's conduction coefficient over the patch, W/(m²·K) | source | VSD 2022, Table 2 | tread.rs |
| `ROAD_SHARE` | 0.55 | The share of the patch that conducts to the road | source | VSD 2022, Table 2, eq. 14 | tread.rs |
| `TREAD_CARCASS_CONDUCTION` | 218.1 | The conductance between the tread and the carcass per tread area, W/(m²·K) | source | west-e-thesis-2020 | tread.rs |
| `RIM_SHARE` | 0.4 | The share of the brake disc's radiation that reaches the rim and through it the tyre's carcass and gas | set to match | Stefanelli et al., Vehicles 6 2024; pirelli-ra-asphalt-pdf | tread.rs |
| `WET_COOLING` | 0.8 | A wet road's extra cooling of the tread over a dry one, per unit wetness, on both the road's conduction and … | set to match | ejsmont-2015-road-wetness-rolling-resistance | tread.rs |
| `ROLLING_SPEED` | [5.184e-7, 0.0, 5.184e-7, 0.0, 0.0, 5.184e-7, 0.0] | The speed term of the rolling resistance per material class, per² | source | SAE J2452; Ground Vehicles, eq. 1.1 | wheel.rs |
| `ROLLING_OVER_FREE` | 3.05 / std::f64::consts::PI | The radius a tyre rolls on over its unloaded one where its type states none | source | Standards Manual 2005; motorsport-1991-ford-sierra-cosworth-4x4-test | wheel.rs |
| `DENSITY` | 1300.0 | kg/m³, NGP's gravel material 17 | the game's |  | wheel.rs |
| `COMPLIANCE` | 1.5e-7 | m/Pa, inferred | inferred |  | wheel.rs |
| `MAX_SPEED` | 8.0 | m/s, set to match the ramp and the slides | set to match |  | wheel.rs |

## Car

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `IRON_DENSITY` | 7220.0 | Grey cast iron's density, kg/m³ | source | textbook: FC250 brake iron | brakes.rs |
| `MEAN_THICKNESS` | 0.0145 | A vented disc's mean metal thickness, m, where the spec has no mass | source | msmotorsport-ap-cp4542-355x32-disc | brakes.rs |
| `AIR_K`, `AIR_NU` | 0.0263; 1.6e-5 | Air at 20-60 °C | source | textbook: dry air | brakes.rs |
| `EMISSIVITY` | 0.5 | A cast iron disc's emissivity | source | mdpi-2020-disc-brakes-aero-thermal | brakes.rs |
| `PATCH_LENGTH` | 0.14 | The length of ground a tyre averages the bumps over, m | inferred |  | car.rs |
| `TOP_MOUNT_DEFORM` | 0.05 | How far a top mount moves along each of its two axes at full damage, m | the game's |  | damage.rs |
| `STEERING_ROD_SHORTENING` | 0.015 | How much a steering rod shortens at full damage, m | the game's |  | damage.rs |
| `WOBBLE_TILT` | 0.07 | The largest tilt of a wobbling axle, rad, at a hub damage of one half or more (the game's | the game's |  | damage.rs |
| `GEARBOX_BAND` | 10_000.0 | The torque a gearbox holds a gear against when it is whole, N·m | the game's |  | damage.rs |
| `FALLBACK_BUMP_STOP_LENGTH`, `FALLBACK_DROOP_STOP_LENGTH` | 0.14; 0.32 | Fallbacks for a car whose core states no strut terms at all | the game's |  | defaults.rs |
| `SPRING_RATE`, `SPRING_RATE_TARMAC` | 30_000.0; 55_000.0 | Fallbacks at the wheel for a corner whose core gives no spring or damper, and for an axle whose core gives no … | source | peugeot-sport-2021-208-rally4-user-guide; globalmotorsport-peugeot-citroen-rally-springs; peugeotsport-store-208-t16-r5-springs; … | defaults.rs |
| `UNSPRUNG_MASS` | 45.0 | Unsprung mass per corner, kg, where the core gives none | source | oz-racing-2026-rally-motorsport-wheels; hoosier-2023-gravel-rally-tyre-sizing; apracing-2019-brake-calipers; beissbarth-1999-in-situ-shock-absorber-test-patent | defaults.rs |
| `CLUTCH_CAPACITY_FACTOR` | 1.6 | Clutch capacity as a multiple of the engine's peak torque, where the core states no … | source | citroen-racing-c3-rally2-tech-sheet; luk-clutch-course | defaults.rs |
| `CLUTCH_BITE_START`, `CLUTCH_BITE_END` | 0.55; 0.85 | The clutch pedal's bite-point curve, as pedal-released fractions | source | luk-clutch-course; linkoping-2014-dry-clutch-modeling | defaults.rs |
| `CRANKING_SPEED` | 250.0 * std::f32::consts::TAU / 60.0 | The starter turns a dead engine over, on the player's ignition, until it reaches this speed, rad/s, and the … | source | subaru-2002-impreza-sti-service-manual-supplement; volvo-1986-tp30176-11-specifications-240; wrc-2022-rally1-telemetry | defaults.rs |
| `STARTER_HOLD_FROM`, `STARTER_HOLD_TO` | 0.5; 2.5 | The starter cranks once the ignition has been held longer than this, s, and while the hold is at most … | the game's |  | defaults.rs |
| `FALLBACK_BRAKE_COEFFICIENT`, `FALLBACK_TORQUE_CUT`, `FALLBACK_INLET_AREA` | 0.25; 0.5; 0.0018 | Fallbacks for an engine whose core lacks the figures | the game's |  | defaults.rs |
| `WHEEL_FORM_FACTOR`, `WHEEL_ASSEMBLY_MASS`, `WHEEL_ASSEMBLY_RADIUS`, `WHEEL_HUB_INERTIA` | 0.6; 22.3; 0.322; 0.1 | Where the core states no wheel spin inertia | source | zegelaar-1998-tyre-dynamic-response; tno-2016-wltp-correction-algorithms; oz-racing-2026-rally-motorsport-wheels; hoosier-2023-gravel-rally-tyre-sizing; … | defaults.rs |
| `EFFICIENCY_FWD`, `EFFICIENCY_RWD`, `EFFICIENCY_AWD` | 0.94; 0.92; 0.89 | Driveline efficiency, engine to wheels, where the core gives none, by layout | source | yan-2019-manual-transmission-efficiency-torque; patel-2012-manual-transmission-power-losses; kakavas-2016-hypoid-axle-efficiency; … | defaults.rs |
| `GEARBOX_DRAG` | [0.8, 0.0026] | What turns without a torque through it drags in its oil, bearings and seals, N m at rest and per rad/s | source | yan-2019-manual-transmission-efficiency-torque; michaelis-hoehn-2011-gearbox-power-loss-factors | defaults.rs |
| `FINAL_DRIVE_DRAG` | [1.4, 0.026] | A final drive with its differential, at the wheels' speed | source | kakavas-2016-hypoid-axle-efficiency; tno-2016-wltp-correction-algorithms | defaults.rs |
| `WING_DRAG` | 0.074 | Drag area of the downforce devices per square metre of lift area squared, 1/m² | set to match | webappsdata.wrc.com; SAE 2004-01-3508 | defaults.rs |
| `NGP_DOWNFORCE_LEVEL` | 0.5 | The share of an NGP file's downforce the real cars have, both axles, the balance kept, inferred from telemetry | inferred | webappsdata.wrc.com | defaults.rs |
| `AWD_LOSS` | 0.17 | The loss from engine to road of a four-wheel-drive car, as a share of the engine's torque, where the source … | decision | webappsdata.wrc.com | defaults.rs |
| `VISCOUS_EXPONENT` | 0.5 | How a viscous coupling's torque rises with the speed difference, `T ~ dw^this`, where the core rates it | source | r3vlimited-2020-bmw-325ix-viscous-coupler-bench | defaults.rs |
| `BODY_OVERHANG` | 0.40 | The body's collision box, built from the wheels at init | source | fia-homologation-a5576-peugeot-306-s16 | defaults.rs |
| `BODY_HEIGHT` | 1.40 | The box's roof over the tyres' contact level at init, m | source | volkswagen-2012-polo-r-wrc-press-kit; tech-racingcars-golf | defaults.rs |
| `SIDE_CD` | 1.1 | The side drag coefficient over the side area | source | Fluid-Dynamic Drag, ch. 3 | defaults.rs |
| `SIDE_FILL` | 0.75 | The share of the body box's side a car's profile fills | inferred |  | defaults.rs |
| `T_OPEN` | 361.15 | ---- The thermostat The thermostat begins to open, K | source | renault-1996-nt2613a-megane-scenic-mr312; volvo-1986-tp30425-4-specifications-240 | heat.rs |
| `T_FULL` | 374.15 | The thermostat is fully open, K | source | peugeot-sport-306-grn-manual; renault-1996-nt2613a-megane-scenic-mr312 | heat.rs |
| `HEAT_SHARE` | 0.27 | ---- Heat in The share of the fuel's energy that goes to the coolant and the oil | source | Heywood 1988, pp. 674-675 | heat.rs |
| `COOLANT_MASS` | 0.03 | The coolant, kg per kW | source | mitsubishi-1998-lancer-evo-iv-v-technical-information | heat.rs |
| `COOLANT_CP` | 3400.0 | The coolant's specific heat, J/kgK | source | textbook: a 50/50 mix of glycol and water | heat.rs |
| `OIL_MASS` | 0.025 | The oil, kg per kW | source | pts-1984-205-t16-technical; scribd-hyundai-i20-r5-user-manual | heat.rs |
| `OIL_CP` | 2000.0 | The oil's specific heat, J/kgK | source | textbook: engine oil at 100 °C | heat.rs |
| `UA_FLOW_EXPONENT` | 0.6 | The core's conductance follows the air's flow to this power, so NTU goes with the flow to the -0.4 | source | textbook: the air side's film coefficient over Re^0.6 on a compact core | heat.rs |
| `AIR_DENSITY`, `AIR_CP` | 1.2; 1005.0 | The air's density, kg/m³, and specific heat, J/kgK | source | textbook: dry air at 20 °C | heat.rs |
| `COOLANT_DENSITY` | 1070.0 | The coolant's density, kg/m3 | source | textbook: a 50/50 mix of glycol and water | heat.rs |
| `DISCHARGE` | 0.6 | The hole's discharge coefficient | source | textbook: a sharp-edged orifice | heat.rs |
| `T_BOIL` | 402.15 | The coolant's boiling point at the cap's pressure, K | source | textbook: a 50/50 mix at 2.1 bar absolute, 129 °C | heat.rs |
| `PUMP_PRESSURE` | 1.5 * 60.0 / (1000.0 * std::f32::consts::TAU) | ---- The oil pressure gauge | source | citroen-sport-c2-challenge-rallycross | heat.rs |
| `TOP_MOUNT_HEIGHT` | 0.6 | How high a strut's top mount stands over its lower ball joint, m | the game's |  | kinematics.rs |
| `STEP` | 0.007 | The public physics step the tests run at | the game's |  | support.rs |

## Engine

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `DT` | 1.0 / 720.0 | The game's step, s | the game's |  | bench.rs |
| `DT` | 1.0 / 720.0 | The calibration's step, s | the game's |  | calibrate.rs |
| `WASTEGATE_PORTS` | 3.0 | The wastegate's port in nozzles | inferred |  | calibrate.rs |
| `DRIVE_RATIO_MAX` | 2.0 | The largest exhaust over intake manifold pressure at steady WOT | inferred |  | calibrate.rs |
| `GRID` | 250.0 | The steps of speed the engine is fitted at, rpm, with the table's bends between them | inferred |  | calibrate.rs |
| `TURBO_FRICTION_MAX` | 1.0 | A turbo's friction scale at most | source | SAE 2003-01-0725; SAE 890836; Heywood eq. 13.6 | calibrate.rs |
| `ETA_FUEL_AIR` | [(6.0, 0.344), (8.0, 0.383), (9.5, 0.400), (11.0, 0.419)] | The fuel–air cycle's indicated efficiency at φ 1/λ = 1.136 | source | Heywood fig. 5-9 | calibrate.rs |
| `FRICTION_FADE` | 5.0 | Friction fades in over this speed, rad/s, as in `realistic` | inferred |  | curve_model.rs |
| `SPARK_C` | 2.8e-4 | Spark torque ratio η_ign = max(0, 1 − 2.8e-4·Δθ²), Δθ degrees from MBT | source | US 6363317; Guzzella & Onder, fig. 2.34; Heywood 1988, fig. 15-3b | ecu.rs |
| `IDLE_RETARD`, `IDLE_ADVANCE_ROOM`, `IDLE_RETARD_ROOM` | 27.0; 10.0; 15.0 | Idle | source | arXiv 2012.02859; US 7418943 | ecu.rs |
| `IDLE_AIR_HZ`, `IDLE_SPARK_HZ` | 0.5; 3.0 | The idle loops' bandwidths, Hz | inferred |  | ecu.rs |
| `IDLE_AIR_MAX_LIFT` | 0.10 | The idle air's ceiling, the plate's area at 10 % position | source | hpacademy.com | ecu.rs |
| `IDLE_BAND` | 800.0 | The idle loops run with the pedal closed below idle + 800 rpm | inferred |  | ecu.rs |
| `IDLE_INTEGRATE` | 100.0 | The idle air loop integrates below idle + 100 rpm | inferred |  | ecu.rs |
| `OVERRUN_P`, `OVERRUN_RPM` | 0.2; 3000.0 | The overrun air | set to match |  | ecu.rs |
| `OVERRUN_TAU` | 0.5 | The overrun air's decay once the cut ends, s | inferred |  | ecu.rs |
| `LIMITER_RANGE`, `LIMITER_FUEL` | 200.0; 100.0 | Rev limiter, Link's convention | source | hpacademy.com | ecu.rs |
| `START_SPEED`, `START_HOLD` | 10.0 / 3.6; 1.0 | The start is made at this speed and launch control stays for `START_HOLD` more | source | scribd-skoda-fabia-r5-user-manual-2017; scribd-skoda-fabia-r5-evo-user-manual | ecu.rs |
| `C_D_SINGLE` | 0.80 | One throttle's discharge coefficient, one number for every opening | inferred | US 6591667 | engine.rs |
| `FRICTION_FADE` | 5.0 | Below this speed friction and pumping fade to 0 with the speed's sign | inferred |  | engine.rs |
| `VALVE_LOSS` | 3.0 | The valves' flow loss constant, Pa·s²/m² | source | SAE 2003-01-0725; SAE 890836 | friction.rs |
| `HOLD_PRESSURE` | 1.28e4 | The highest crank torque of a cylinder closed at half stroke at 1 atm and pushed up to its top, over its … | inferred |  | friction.rs |
| `R` | 287.0 | The gas constant of air, J/(kg·K) | source | textbook: dry air | gas.rs |
| `CP_AIR` | 1005.0 | c_p of air, J/(kg·K) | source | textbook: dry air | gas.rs |
| `KAPPA_AIR` | 0.4 / 1.4 | (γ − 1)/γ of air, γ = 1.4 | source | textbook: dry air | gas.rs |
| `CP_EXHAUST`, `KAPPA_EXHAUST` | 1150.0; 0.33 / 1.33 | c_p of exhaust gas, J/(kg·K), and its/γ, γ = 1.33 | source | Heywood 1988 | gas.rs |
| `LHV`, `AFR` | 43.4e6; 14.7 | Gasoline's lower heating value, J/kg, and stoichiometric air-fuel ratio | source | textbook: gasoline | gas.rs |
| `PI_LINEAR` | 0.98 | Above this ratio Ψ is a line to 0 at Π = 1, so its slope stays finite near equal pressures | inferred |  | gas.rs |
| `THETA_CLOSED`, `COS_CLOSED` | 7.0; 0.992_546_151_641_322 | The closed plate's angle, degrees, and its cosine | source | US 6591667 | gas.rs |
| `STROKE` | 0.25 | The share of the cycle a cylinder draws in | inferred |  | runner.rs |
| `OMEGA_STAR` | 15_000.0 | The reference rotor's design shaft speed, rad/s | source | Guarda 2020, fig. 2 | turbo.rs |
| `INERTIA` | 1.7e-5 | Shaft inertia, kg·m² | source | Perge 2017; Chung 2016 | turbo.rs |
| `LOSS_A`, `LOSS_B` | 0.002; 2.5e-6 | Bearing losses | source | Chung 2017; Perge 2017; Guzzella & Onder p. 50 | turbo.rs |
| `T_EM_CYLINDER`, `T_EM_WALL`, `EM_LOSS` | 1298.15; 653.15; 21.0 | The exhaust's heat loss | inferred | feup-2020-citroen-c3-r5-dynamics | turbo.rs |
| `T_EM_MOTORED` | 573.15 | What cylinders that pump air without burning it leave it at, K | inferred |  | turbo.rs |
| `RETARD_EXHAUST` | 0.5 | Half the work the spark's retard takes reaches the turbine | inferred |  | turbo.rs |
| `AIM_OPEN_RATIO` | 0.95 | The plate's pressure ratio p_im/p_b where it stops controlling the air | inferred |  | turbo.rs |
| `BOV_OPEN`, `BOV_FULL`, `BOV_EMPTY` | 0.3e5; 0.4e5; 0.1 | The blow-off valve opens over 0.3–0.4 bar across the throttle and empties the boost pipe in about 0.1 s | inferred | feup-2020-citroen-c3-r5-dynamics; scribd-citroen-c3-rally2-user-guide-e | turbo.rs |

## Body hits

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `STIFFNESS` | 0.70e6 | The stiffness per metre of contact width, N/m² | source | jsheld-2017-frontal-crush-stiffness-trends | crush.rs |
| `EDGE` | 0.28 | The width the edges add, m, set to match a 0.219 m pole | set to match | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `POLE_STIFFNESS` | STIFFNESS * (0.219 + EDGE) | The stiffness of the pole tests' hit, N/m | source | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `SPRINGBACK` | 0.05 | The crush that springs back, m | source | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `PRELOAD` | 52.0e3 | The force per metre of contact width before a structure yields, N/m | source | jsheld-2017-frontal-crush-stiffness-trends | give.rs |
| `RESTITUTION` | [(5.0, 0.2), (13.0, 0.15), (21.0, 0.08)] | The coefficient of restitution by closing speed | source | monson-1997-planar-restitution-thesis; ircobi-2023-low-speed-restitution | solve.rs |

## Damage

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `LEAST` | 1.0 / 1.1 | The smallest `threshold x pinch` a draw can turn into a cut | the game's |  | puncture.rs |
| `IMPACT_SCALE` | 0.08 | The impact `length` the game scales by 0.08 to the damage value | the game's |  | rules.rs |
| `ENGINE_GATE_LIMIT`, `EMIT_IMPACT` | 11000.0; 500.0 | The engine gate's limit and the impact above which a hit emits, at factor 1 | the game's |  | rules.rs |
| `SPREAD` | f32::from_bits(0x3E4C_CCD0) | the game's | the game's |  | rules.rs |
| `ZONE_SCALE` | 0.000_5 | The zone scale the constructor sets in every zone | the game's |  | tables.rs |
| `GAME_STEP` | 1.0 / 720.0 | The game's physics step | the game's |  | wheel.rs |
| `TOP_MOUNT_THRESHOLD`, `TOP_MOUNT_MAX_FORCE`, `HUB_THRESHOLD`, `HUB_MAX_TORQUE` | 32_000.0; 70_000.0; 8_000.0; 60_000.0 | NGP's wheel definition's defaults | the game's |  | wheel.rs |
| `STEERING_LOW`, `STEERING_HIGH` | 28_000.0; 60_000.0 | The steering rod's lower and upper force along the axle, N | the game's |  | wheel.rs |
| `ORIGIN`, `REACH` | [0.0, 0.0, 0.35]; 10.0 | The game's probe | the game's |  | zones.rs |

## Water

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `TRACKS` | [0.8, 2.3] | Wheel tracks' distances from the road's edge, m | inferred | gravel-road-profiles-figshare-33252830 | build.rs |
| `POND_MIN` | 0.0005 | The least depth kept, m | source | michelin-2001-grip | build.rs |
| `FLOW_EXP` | 1.1 | Freeman's multiple-flow exponent | source | Freeman's 1991 | build.rs |
| `MANNING` | [0.015, 0.03] | Manning's roughness of the water's flow over the road, s/m^(1/3) | source | Chow 1959 | build.rs |

## Ground

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `BAND` | [0.5, 8.0] | The longest and the shortest wave, cycles/m | inferred |  | bumps.rs |
| `LOOSE_FALL`, `HARD_FALL` | 1.46; 2.0 | The fall of the height's power with the wave's number, by surface | source | World Bank TP45; ISO 8608 | bumps.rs |
| `LOOSE_LEVEL` | 0.6 | Loose ground's height over NGP's, set to match the roads of World Bank TP45 | set to match | World Bank TP45. | bumps.rs |

## Wheel feel

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `SUGGESTED_TRAIL` | 0.025 | The mechanical trail, m, set to match AC EVO's torque by front slip angle on the r40 circle | set to match |  | tyre_ffb.rs |
<!-- outcomes:end -->
