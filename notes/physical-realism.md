# Physical car against reality

Use the [engineering reference](../docs/physical-reference.md) to trace the current code,
the [decision register](physics-decisions.md) for choices and protected values, and the
[player guide](../docs/experimental-physics.md#recent-changes) for changes by version.

[Where Physical stands now](#against-the-real-thing) is written from the locked outcomes, so it is the version's in this
checkout. The rest of this notebook collects the measurements and their limitations; a score or date beside one
describes that experiment.

| What | Where |
| --- | --- |
| Ranges Physical is held against, with evidence and source | [Outcomes](../data/physics-outcomes.csv) ([rules](verification.md#locked-outcomes)), [grip per tyre and ground](../data/tyre-ranges.csv) |
| The retired scorecard's other published targets | `git show 4af3367a3:data/tyre-targets.csv`, and `engine-` and `vehicle-targets.csv` |
| Each tyre type's values with source and grade | [Catalogue sources](../data/tyres/SOURCES.md) |
| Chassis, driveline, brake and aero assumptions | [Vehicle dynamics evidence](vehicle-dynamics-evidence.md) |
| Each constant's reason, beside the constant | doc comments in `brush.rs`, `loose.rs`, `tread.rs`, `wheel.rs`, `defaults.rs` |
| Experiments by version, with their numbers | `notes/physical-car-validation.md` |
| Design and build history | `notes/physical-car.md`, `notes/tyre-catalogue.md`, `notes/physical-setup.md` |

## Evidence kinds

Every data point below carries one of these. They are not interchangeable: only the first is a test of the model.

| Kind | Meaning |
| --- | --- |
| measured | A direct measurement of the quantity on a comparable tyre or car |
| proxy | A measurement on a different tyre, car or surface (most rows: road tyres, road cars) |
| inferred | Derived from other data or from mechanics (telemetry estimators, stage times, fitted models) |
| set to match | One constant chosen so the model reproduces one measurement; that measurement no longer tests it |
| owner decision | The owner chose the value, with the date; the evidence beside it informed the choice |
| guess | No source. Grade G in `data/tyres/SOURCES.md` |

We found no public rally-tyre force curve. Every tyre-rig row is a road, track or
all-terrain tyre, so the rig rows test the model's shape and the rally telemetry sets its level.

## How it is tested

- **Mechanics** (`crates/rerbr-car-physics/tests/validation_*.rs`): the Golf II spec car against closed forms
  from Gillespie, Milliken, Pacejka, Wong and Limpert, computed from the spec and never from NGP.
- **Locked outcomes** (`data/physics-outcomes.csv`, [rules](verification.md#locked-outcomes)): what the tyres, four
  engines and two cars give, beside the range of the real thing where one is known. A known miss may stand; a worse one
  fails the check. The nine published cars have the same list in rerbr-cars (`checks/outcomes.csv`).
- **Closeness tests** (`rerbr-car-tests`, `rbr-standalone --car-tests`): pad manoeuvres paired against NGP on eight
  to twelve pack cars. They measure distance from NGP, which is a reference and not the truth.
- **Stage runs**: the autopilot on RSF 504 (tarmac), 345 (gravel) and 615 (snow) for duty, heat and wear.

## Against the real thing

Written from the locked outcomes by `scripts/physics-docs.py --write`. Most ranges are of road tyres and road engines, and
only the first table tests the model, so this shows what is off and what got better, not how real the whole is. "bar" is mean
effective pressure.

With nothing behind them are how a tyre's force builds point by point, what the checks' car and the made cars do, and the
grips of the Classic tyres (shares of the Pro ones the owner chose) and of grounds nobody measured. The nine cars' own list has
real ranges for the Fabia, the 037 and the Sierra; the GT86's replay ([gt86-replay.md](gt86-replay.md)) stands beside both.

<!-- outcomes:start -->
| What stands behind an outcome | Outcomes |
| --- | --- |
| Tested against evidence that set none of our numbers | 43 (readings in the real range: 47 of 74) |
| Beside the evidence a number of ours was set from | 45 (readings in the real range: 54 of 73) |
| Grip by ground, inside [its range](../data/tyre-ranges.csv), which most of the levels were set from | 63 |
| A decision alone | 5 |
| Nothing: it only shows what a change does | 211 |

A reading outside its range is bold.

**Tested against**

| Outcome | Ours | Real | Evidence |
| --- | --- | --- | --- |
| a dry tarmac tyre: deg at its greatest aligning moment over deg at its side peak | **0.45** | 0.29 to 0.41 | proxy: fitted sets of TNO; MF 6.1 and Continental; a road tyre at 48 km/h: Svendenius, Lund 2007, fig 5.4 |
| a dry tarmac tyre at 4.4 kN: side at 1; 3; 5 deg over 8 deg's | 0.2782; 0.6778; 0.9015 | 0.27 to 0.41; 0.64 to 0.8; 0.85 to 0.93 | proxy: six racing slicks on Avon's drum, 2.9-5.9 kN; a 1963 Corvette and a 1965 Ferrari on track (Stanford's Revs drives) |
| a dry tarmac tyre at 4.4 kN: mm of aligning arm at 0.5 deg; of greatest moment over side at 8 deg | **24.4**; **12.64** | 29 to 66; 14 to 29 | proxy: racing slicks on Avon's drum, 3.4-4.9 kN |
| a dry tarmac tyre at 4.4 kN leaned 3 deg: side at 7 deg into the lean; away from it over upright | 0.9915; **0.9968** | 0.92 to 1.14; 0.73 to 0.9 | proxy: racing slicks on Avon's drum, 2.9-5.9 kN, where a wide tread leans hardest |
| a dry tarmac tyre: braking stiffness over the load | 31.89 | 23.8 to 42.8 | proxy: winter and summer road tyres on VTI's trailer, 70 km/h: Svendenius, Lund 2007, table 7.1 |
| a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at 3/4 of its peak; at 8 deg at half; most braking at 8 deg | 0.7399; 0.856; **0.8173** | 0.66 to 0.78; 0.82 to 0.92; 0.74 to 0.8 | proxy: a road tyre 195/55R16 on a flat belt, 60 km/h: SAE 2020-01-0896 figs 3-5 |
| a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at half its peak; most braking at 5 deg | 0.9461; 0.8871 | 0.86 to 0.95; 0.85 to 0.93 | proxy: a road tyre 195/55R16 on a flat belt, 60 km/h: SAE 2020-01-0896 figs 3-5 |
| a dry tarmac tyre: braking at slip 0.5 over its peak | 0.8262 | 0.75 to 0.95 | proxy: fitted sets of road tyres 0.75-0.87; racing slicks 0.90-0.95: Harsh & Shyrokau 2019 |
| a dry tarmac tyre: m rolled to 63 % of its side force at 1 deg | 0.4335 | 0.3 to 0.9 | proxy: a road tyre 205/65R15 on a rig, 2-6 kN, 30-70 km/h: Alcázar Vargas et al., Sensors 2022 |
| a dry tarmac tyre: % more cornering stiffness for 50 kPa more at 4; 6.3 kN | -12; **-8.005** | -18 to 5.7; -3.3 to 3.6 | inferred: road tyres and a slick, which disagree: Goodyear arXiv 2305.18422 fig 9; op het Veld, Eindhoven 2008; Richardson, Chalmers 2017 |
| a gravel tyre at walking pace on 25 mm of stones: a locked wheel's side at 20; 30 deg over a rolling one's | **0.3818**; 0.5395 | 0.42 to 0.7; 0.42 to 0.7 | proxy: an all-terrain road tyre: SAE 2010-01-0374 figs 15-16, pea stone |
| a gravel tyre at walking pace on thin gravel: side at 5; 10 deg over 20 deg's | 0.7268; 0.9293 | 0.68 to 0.8; 0.8 to 0.95 | proxy: a small block tyre on 8 mm of loose gravel over concrete: Sato & Tajiri 2006; an SUV on dry gravel: Acosta, Ilmenau 2020 |
| a gravel tyre at walking pace on thin gravel: side left braking at slip 0.2 at 5; 10; 20 deg | **0.4621**; **0.6297**; **0.8333** | 0.51 to 0.61; 0.69 to 0.79; 0.91 to 1 | proxy: a small block tyre on 8 mm of loose gravel over concrete: Sato & Tajiri 2006 |
| a gravel tyre at walking pace on thin gravel: side left driving at slip 0.2 at 5; 10; 20 deg | 0.3731; 0.533; **0.7665** | 0.3 to 0.4; 0.46 to 0.56; 0.63 to 0.73 | proxy: a small block tyre on 8 mm of loose gravel over concrete: Sato & Tajiri 2006 |
| a gravel tyre on wet gravel at 72 km/h: deg at 90 % of its side peak | 17 | 9 to 22 | measured: a WRC car's rear tyres on a wet stage: Croft-White, Cranfield 2006, figs 4.32-4.33 |
| a gravel tyre at walking pace on 25 mm of stones: locked over its side peak; over its driving peak | **1.043**; **1.151** | 1.45 to 1.6; 1.25 to 1.47 | proxy: the same tyre, one locked test on pea stone: SAE 2010-01-0374 |
| a gravel tyre at 6 deg: turning force left braking at 57 % of its side force | 0.8933 | 0.75 to 0.95 | inferred: a military tyre on soft soil: Janosi 1981 in El-Razaz, Leeds 1988, fig 6.40 |
| a studded tyre on packed snow: braking peak at 6 kN over 2 kN | 0.9522 | 0.95 to 1.05 | proxy: a road winter tyre on VTI's trailer: Svendenius, Lund 2007, table 7.1 |
| a studded tyre on ice: deg at 90 % of its side peak; side at 20 deg over it; locked over its braking peak | 3; 0.8263; **0.75** | 2.7 to 6.5; 0.74 to 0.96; 0.79 to 0.98 | proxy: studded road tyres on ice rigs: VTI 354 (1990); VTI notat 14-1997; Traficom 29/2019 |
| a dry tarmac tyre on ice: slip at its braking peak; braking at slip 0.45 over it | 0.04; **0.9684** | 0.03 to 0.06; 0.47 to 0.9 | proxy: road tyres without studs: Ružinskas; VTI's trailer 2024 and ice rig 1990 |
| a dry tarmac tyre on ice: deg at its side peak; side at 20 deg over it; locked over its braking peak | 4; **0.9432**; 0.9074 | 4 to 5.5; 0.57 to 0.86; 0.42 to 1 | proxy: road tyres without studs: CRREL TR0713; VTI R875; VTI notat 14-1997; VTI 354 (1990); VTI's trailer 2024 |
| a 2012 1.6 engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 28.34; 21.37 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles (engine-model.md) |
| a 2012 1.6 engine: bar at 2500 rpm with 90 kPa in the manifold | 8.2 | 7.8 to 9.3 | proxy: three road engines: EPA's maps (engine-model.md) |
| a 2012 1.6 engine: bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm | 1.634; 2.522 | 1.6 to 2.6; 2.45 to 2.75 | proxy: road engines of 1975-2000: Patton et al. figs 15-19; Heywood eq 13.6 |
| a 2012 1.6 engine: share of the pistons' work at the crank at full pedal at 2000 rpm; at the most power | 0.8915; 0.7926 | 0.85 to 0.95; 0.7 to 0.8 | proxy: road engines, typical: Heywood p. 49 |
| a 2012 1.6 engine: air at the most power over the air idling | 67.99 | 30 to 70 | proxy: road engines: Heywood p. 287 |
| a 2023 1.6 turbo engine: kPa in the manifold idling; pulling nothing at 2500 rpm | **15.68**; **15.61** | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles (engine-model.md) |
| a 2023 1.6 turbo engine: bar at 2500 rpm with 100 kPa in the manifold | **14.26** | 7.6 to 9.3 | proxy: four road turbos: EPA's maps (engine-model.md) |
| a 2023 1.6 turbo engine: share of the fuel's energy on the pistons at 4000 rpm | **0.4707** | 0.32 to 0.4 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 (engine-model.md) |
| a 2023 1.6 turbo engine: bar at 1500 rpm with 100 kPa in the manifold | **15.74** | 8.7 to 11 | proxy: four road turbos: EPA's maps (engine-model.md) |
| a 2023 1.6 turbo engine: torque at 2500 rpm with 50 kPa in the manifold over 100 kPa's | **0.4306** | 0.27 to 0.42 | proxy: two road turbos: EPA's maps (engine-model.md) |
| a 1978 2.0 engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 24.5; 21.68 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles (engine-model.md) |
| a 1978 2.0 engine: bar at 2500 rpm with 90 kPa in the manifold | 7.856 | 7.8 to 9.3 | proxy: three road engines: EPA's maps (engine-model.md) |
| a 1978 2.0 engine: bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm | **1.576**; **2.446** | 1.6 to 2.6; 2.45 to 2.75 | proxy: road engines of 1975-2000: Patton et al. figs 15-19; Heywood eq 13.6 |
| a 1978 2.0 engine: share of the pistons' work at the crank at full pedal at 2000 rpm; at the most power | 0.8897; **0.8077** | 0.85 to 0.95; 0.7 to 0.8 | proxy: road engines, typical: Heywood p. 49 |
| a 1978 2.0 engine: air at the most power over the air idling | 67.63 | 30 to 70 | proxy: road engines: Heywood p. 287 |
| a 1993 2.0 turbo engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 25.33; 18.72 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles (engine-model.md) |
| a 1993 2.0 turbo engine: bar at 2500 rpm with 100 kPa in the manifold | **12.51** | 7.6 to 9.3 | proxy: four road turbos: EPA's maps (engine-model.md) |
| a 1993 2.0 turbo engine: share of the fuel's energy on the pistons at 4000 rpm | 0.3806 | 0.32 to 0.4 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 (engine-model.md) |
| a 1993 2.0 turbo engine: bar at 1500 rpm with 100 kPa in the manifold | 9.656 | 8.7 to 11 | proxy: four road turbos: EPA's maps (engine-model.md) |
| a 1993 2.0 turbo engine: torque at 2500 rpm with 50 kPa in the manifold over 100 kPa's | 0.391 | 0.27 to 0.42 | proxy: two road turbos: EPA's maps (engine-model.md) |
| rally-tarmac-dry: braking at slip 0.02; 0.05; 0.1; 0.3 | **0.5905**; 1.142; 1.39; 1.291 | 0.6 to 0.95; 0.92 to 1.3; ?; ? | inferred: crews' braking g by slip, WRC Germany 2019, Spain 2021 and 2022; a GT86 on semi-slicks (tyre-evidence.md, data-hunt.md) |
| rally-gravel-hard: braking at slip 0.02; 0.05; 0.1; 0.3 | 0.2879; 0.548; 0.7327; 0.8048 | ?; 0.31 to 0.57; 0.44 to 0.75; 0.64 to 0.9 | inferred: crews' median braking g by slip, five gravel rallies of the WRC 2022-23, 0.04 either way for the channels' delay (tyre-evidence.md) |

**Set from**

| Outcome | Ours | Real | Evidence |
| --- | --- | --- | --- |
| a dry tarmac tyre at 30 deg over its side peak | 0.827 | 0.73 to 0.9 | proxy: fitted road tyres' full slide; a road racing tyre; Croft-White, Cranfield 2006, figs 4.29-4.30 |
| a dry tarmac tyre at 15 deg over its side peak | 0.9284 | 0.89 to 0.99 | proxy: a racing slick at 14 deg: Richardson, Chalmers 2017; a GT86's track tyres at 13-20 deg (gt86-replay.md); a shaved road radial falls further |
| a dry tarmac tyre's side grip in the wet over the dry | 0.752 | 0.73 to 0.77 | proxy: a GT86's track tyres in its own logs (gt86-replay.md) |
| a dry tarmac tyre's side grip at 1 kN over 4 kN | 1.127 | 1.06 to 1.14 | proxy: four published road sets (gt86-replay.md) |
| a dry tarmac tyre's side grip at 280 kPa over 220 | 0.9886 | 0.91 to 1.033 | proxy: fitted sets of TNO; MF 6.1 and Continental for 50 kPa more, which disagree in sign; racing slicks lose 5-9 %: Avon and Hoosier |
| a gravel tyre's side grip on gravel | 1.007 | 0.97 to 1.01 | inferred: WRC cars' g in slides at 60-160 km/h, Finland 2021 (tyre-evidence.md) |
| a gravel tyre at 45 deg over its side peak | 1 | 0.96 to 1.06 | inferred: a WRC car at 28-32 deg: Croft-White, Cranfield 2006 |
| damp gravel's side grip over dry | 0.9905 | 0.92 to 1.03 | proxy: tyres of 1933 towed at 15 deg over a sprinkled gravel road: Moyer, HRB Proc. 13 |
| a studded tyre's side grip on packed snow | 0.8834 | 0.69 to 0.98 | inferred: WRC cars' corners, Sweden 2022-23 and Arctic 2021 (tyre-realism.md) |
| a studded tyre locked over braking on packed snow | 1 | 0.93 to 1 | proxy: winter tyres on hard packed snow: VTI's trailer; Hjort et al., AVEC'24 |
| a dry tarmac tyre from 2 to 6 kN: power of the load in its side peak; in its cornering stiffness | 0.8744; 0.6157 | 0.68 to 0.94; 0.45 to 0.91 | proxy: road tyres: Goodyear arXiv 2305.18422 figs 9, 15; fitted sets of MF 6.1, TNO and Continental; Milliken RCVD fig 2.9; racing slicks on Avon's drum, 2.9-5.9 kN |
| a dry tarmac tyre: deg at its side peak; slip at its braking peak | 8; 0.1 | 5.6 to 8.5; 0.08 to 0.18 | proxy: fitted sets of road and racing tyres; Milliken RCVD fig 2.9 |
| a dry tarmac tyre from 2 to 6 kN: power of the load in its greatest aligning moment | 1.839 | 1.6 to 1.95 | proxy: fitted sets of TNO; MF 6.1 and Continental, the contact from their MF-Swift |
| a dry tarmac tyre locked over its braking peak at 32; 64; 100 km/h | 0.8076; 0.7408; **0.6845** | 0.73 to 0.82; 0.66 to 0.76; 0.59 to 0.67 | proxy: a road tyre 195/55R15 on a trailer, two asphalts: TRL PPR496 figs 6-9 |
| a dry tarmac tyre locked over its braking peak on wet tarmac at 32; 64; 100 km/h | **0.6898**; **0.5748**; **0.5204** | 0.64 to 0.67; 0.52 to 0.57; 0.49 to 0.52 | proxy: the same under 1 mm of water: TRL PPR496 figs 10-13 |
| a dry tarmac tyre's braking peak at 50 km/h: damp over dry; damp over wet | 0.8067; **1.1** | 0.7 to 0.85; 1 to 1.06 | proxy: new road tyres: Bachmann, Darmstadt 1998; ASTM STP 793 (Liedl & Köhler, Williams & Evans); SWOV R-73-08 |
| a gravel tyre at walking pace on 25 mm of stones: side at 5; 10; 20 deg over its peak | 0.5028; 0.7553; 0.945 | 0.4 to 0.6; 0.65 to 0.85; 0.88 to 0.97 | proxy: an all-terrain road tyre on wet gravel and pea stone: SAE 2010-01-0374 fig 15, 0.05 up for a stiffer rally tyre |
| a gravel tyre at walking pace on 25 mm of stones: deg at 90 % of its side peak | 16.25 | 12 to 22 | proxy: an all-terrain road tyre on wet gravel and pea stone: SAE 2010-01-0374 fig 15; a WRC tyre from 12: Croft-White, Cranfield 2006 |
| a gravel tyre at walking pace on 25 mm of stones: cornering stiffness over the load | 6.618 | 2.8 to 7 | proxy: an all-terrain road tyre: SAE 2010-01-0374 fig 15, 7 for a stiffer rally tyre ours |
| a gravel tyre from 2 to 6 kN: power of the load in its cornering stiffness | 0.616 | 0.47 to 0.81 | inferred: an ATV tyre on 25-50 mm of loose limestone: Krueger, Auburn 2007, fig 3.32 |
| a studded tyre on packed snow: deg at 90 % of its side peak; slip at its braking peak | 8.5; 0.32 | 7 to 9; 0.28 to 0.5 | proxy: road winter tyres: SAE 2010-01-0374 fig 8; VTI's trailer (Baliga & Hiregoudar, Chalmers 2018; Hjort et al., AVEC'24) |
| a studded tyre on packed snow: braking stiffness over the load; braking at slip 0.4 over slip 0.1 | 14.2; 1.208 | 9 to 14.4; 1 to 1.25 | proxy: road winter and studded tyres on VTI's trailer: Svendenius, Lund 2007, table 7.1; Baliga & Hiregoudar, Chalmers 2018 |
| a studded tyre on packed snow: cornering stiffness over the load; side at 17; 30 deg over its peak | 10.51; 1; 1 | 5 to 12; 0.95 to 1; 0.9 to 1 | proxy: road tyres: SAE 2010-01-0374 fig 8; CRREL TR0713 fig 13 |
| a studded tyre on 30 mm of loose snow over packed snow: side; braking | **0.92**; **0.92** | 0.73 to 0.83; 0.55 to 0.7 | proxy: the same road tyres without studs on both snows: CRREL TR0713 |
| locked at 50 km/h over braking at slip 0.15: a gravel tyre on thin gravel; a studded tyre on packed snow | **1.114**; 1.101 | 1.12 to 1.59; 1 to 1.18 | proxy: road cars locked and with ABS: NHTSA DOT HS 808 875; Macnabb, ESV 1998; studded road tyres: Ichihara & Mizoguchi, HRB SR 115 |
| a dry tarmac tyre on ice: cornering; braking stiffness over the load | 5.129; 6.608 | 3.7 to 5.5; 3.6 to 6.7 | proxy: road tyres: CRREL TR0713; Svendenius, Lund 2007, table 7.1 |
| a 2012 1.6 engine: bar with the pedal shut at 2000; 4000 rpm | **-1.636**; **-2.187** | -1.48 to -1.08; -2 to -1.74 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 2012 1.6 engine: bar with the pedal shut at 5000 rpm | **-2.571** | -2.5 to -2.16 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 2012 1.6 engine: share of the fuel's energy on the pistons at 4000 rpm | 0.419 | 0.32 to 0.42 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 (engine-model.md) |
| a 2023 1.6 turbo engine: share of the full torque with 0.2; 0.4; 0.6 of the pedal at 5000 rpm | 0.1625; 0.5217; 0.8064 | -0.04 to 0.29; 0.34 to 0.57; 0.51 to 0.94 | inferred: WRC cars' g by pedal over 4000 rpm on 17 rallies, 2017-21, with a shut pedal's pull of 7 % (engine-model.md) |
| a 2023 1.6 turbo engine: bar with the pedal shut at 2000; 4000 rpm | **-1.619**; **-2.067** | -1.48 to -1.08; -2 to -1.74 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 2023 1.6 turbo engine: bar with the pedal shut at 5000 rpm | -2.338 | -2.5 to -2.16 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 2000 rpm | 0.7361 | 0.54 to 1.6 | simulation: road turbos in GT-Power: Chalmers (engine-model.md) |
| a 2023 1.6 turbo engine: C in the exhaust idling; at the most power | **659.6**; 908.4 | 296 to 657; 828 to 954 | proxy: road engines: EPA's maps (engine-model.md) |
| a 2023 1.6 turbo engine: C in the exhaust at 13 bar at 1500 rpm | **565.1** | 585 to 732 | proxy: four road turbos: EPA's maps (engine-model.md) |
| a 1978 2.0 engine: bar with the pedal shut at 2000; 4000 rpm | **-0.9012**; -1.802 | -1.48 to -1.08; -2 to -1.74 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 1978 2.0 engine: bar with the pedal shut at 5000 rpm | -2.217 | -2.5 to -2.16 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 1978 2.0 engine: share of the fuel's energy on the pistons at 4000 rpm | 0.4135 | 0.32 to 0.42 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 (engine-model.md) |
| a 1993 2.0 turbo engine: bar with the pedal shut at 2000; 4000 rpm | **-1.589**; **-2.054** | -1.48 to -1.08; -2 to -1.74 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 1993 2.0 turbo engine: bar with the pedal shut at 5000 rpm | -2.336 | -2.5 to -2.16 | proxy: five road engines with the fuel cut: EPA's maps (engine-model.md) |
| a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | 1.392 | 0.54 to 1.6 | simulation: road turbos in GT-Power: Chalmers (engine-model.md) |
| a 1993 2.0 turbo engine: C in the exhaust idling; at the most power | 595.6; **959.7** | 296 to 657; 828 to 954 | proxy: road engines: EPA's maps (engine-model.md) |
| a 1993 2.0 turbo engine: C in the exhaust at 13 bar at 1500 rpm | 586.4 | 585 to 732 | proxy: four road turbos: EPA's maps (engine-model.md) |
| rally-snow: braking at slip 0.02; 0.05; 0.1; 0.3 | 0.2632; 0.5147; 0.6692; 0.8085 | ?; 0.45 to 0.56; 0.58 to 0.68; 0.73 to 0.81 | inferred: crews' median braking g by slip, WRC Sweden 2022-23, 0.04 either way for the channels' delay (tyre-evidence.md) |
| the Golf rolling from 60 km/h on tarmac; gravel; snow: resistance over its weight | 0.0102; 0.0182; 0.0148 | 0.007 to 0.0135; 0.015 to 0.025; 0.01 to 0.03 | proxy: road cars on Swedish roads: VTI 748A; CRREL TR-10-11 on rally gravel; VTI 971A and CRREL 95-7 on packed snow, where the range is ours |
<!-- outcomes:end -->

## Evidence by subsystem

| Subsystem | State | Main evidence | Largest open item |
| --- | --- | --- | --- |
| Tyre on tarmac, force shape | [Rows above](#against-the-real-thing); a slide holds a little more than road tyres do | TRL PPR496, MF sets, SAE 2020-01-0896 | No rally tyre measured |
| Tyre on tarmac, level | Threshold stop 29.4 m, inside semi-slicks' 28.8-31.0 m (0.1.44) | Auto Bild tyre tests; [tyre-realism.md](tyre-realism.md) | No rally tyre measured |
| Tyre on gravel, shape | Load exponent and saturation in range; a locked wheel gains less than on pea stone | Coutermarsh & Shoop, Krueger, Croft-White | No rally-tyre gravel curve at stage speed |
| Tyre on gravel, level | Car 0.89-0.91 g against 0.93-1.15 g inferred | WRC Finland telemetry, stage times | Level set on the Experimental chassis, not re-derived on Physical |
| Snow | Three-car pad comparison after 0.1.49 | [Arctic and Sweden](tyre-realism.md#studded-tyres-on-snow) | Fresh and wet snow |
| Ice | [Reference-wheel peaks](../data/physics-outcomes.csv) vary with type and studs | Road-tyre ice rigs | Studded level 0.77 is inferred ([tyre-realism.md](tyre-realism.md)) |
| Tyre heat | Stage tread 62-75 °C in the maker's 50-90 °C window; a real GT86's warm-up on tarmac within 6 K ([gt86-replay.md](gt86-replay.md)) | Pirelli windows, West & Limebeer, Ejsmont; 27 logged drives | Heat split between rubber and gravel unmeasured; the skin 40 K too cold (nothing reads it) |
| Rolling resistance | Coast 0.0094 tarmac, 0.0176 gravel, both in band | CRREL coast-down, Bosch, HDM-4 | No speed term on loose ground; snow value a guess |
| Statics, ride, load transfer | Within 0.03-3.6 % of theory | Gillespie, Milliken | Tested on one car (the Golf) |
| Handling | Understeer gradient 1.02 against 0.51 deg/g from the bicycle model; [GT86 held-out days](gt86-replay.md#calibrated-track-car) at recorded speed and steering, 15.46% yaw error outside slides and 21.71% overall | ISO 4138 and 7401 forms; 4,128 logged turns | Unexplained remainder after corrections is 5.6 %; GT86 slides remain poorly predicted, steering losses uncertain |
| Brakes | Torque from the spec; disc heat and pad fade modelled | Maker catalogues and pad charts | Pad curve past 800 °C; brake variant on mixed stages |
| Driveline | Diffs by kind, clutch, phased shifts | Maker data, bench papers | Active centre capacity, viscous curve at speed |
| Engine | [Rows above](#against-the-real-thing), four made engines | Road-engine benches (proxy) | Part-load torque high against road engines |
| Aero | Drag and downforce corrected from WRC telemetry | 244 tarmac drives, Dominy & Richardson | No measured Cd or Cl of any real rally car |

## Tyre on tarmac

**Mechanism** (`brush.rs`, called through `wheel.rs`):

- A steady brush with Pacejka's theoretical slips: an adhering part and a sliding part, force along the slip vector,
  a friction ellipse for combined slip.
- Friction falls from its static to its sliding level, times Burckhardt's speed factor: braking by the sliding speed (a
  Stribeck curve), sideways by the slip (the angle), with a separate speed loss for water on the road. Both axes slide on one
  friction. A rolling tyre above 16.7 m/s keeps its slip curve's shape; only the locked wheel keeps the full fall.
- Stiffness and peak friction follow load by power laws. Camber adds thrust as an equivalent slip and costs peak
  friction by MF 6.1's term.
- Rill's first-order carcass dynamics give the relaxation, exact to standstill. A bore-torque model (`bore.rs`,
  connected in 0.1.47) gives the parking and turn-slip moment: about 250 N·m a front wheel steered on the spot (Golf),
  3-30 rolling. It turns the car; the force feedback fades it out under 1 m/s with the tyre's other forces.
- The aligning moment turns over in reverse. The tyre rolls on less than its unloaded radius: gravel and studded types on
  0.957 of it, modern tarmac types on 0.979 (makers' rolling circumferences, `data/tyres/SOURCES.md`), the old tarmac types
  on ETRTO's 0.971 for a car tyre, which was every type's until 2026-12-27.
- Between tarmac and a loose surface each carries its share of the load on its own law (until 0.1.46 a trace of gravel made
  the whole tyre a gravel one). Loose earth and grass shear in the soil, so the tread's temperature does not act there.
- The ground under a wheel is the stage's mesh and bumps under 2 m long, spread over the lengths as measured roads' are and
  averaged over the tyre's patch, with their slope (0.1.52). How rough each material is against the others is NGP's; the
  gravels are IRI 4 to 13. No rally road's roughness is measured ([physical-car.md](physical-car.md) "The ground's bumps").
- Wet: a thin-film loss with speed from 60 km/h, partial hydroplaning by tread depth, and a damp level.

**Constants and their evidence:**

| Constant | Value | Evidence | Kind |
| --- | --- | --- | --- |
| Cornering stiffness per load `c_alpha` | dry tarmac types 24.5 /rad, others 22.9 | Between a car-mounted slick's 30-32 and road radials; Toyo R888R 21.9-22.3 (MegaRide with Calspan 2024); Avon's slicks on a drum about 28 at 4 kN (`avon-racing-tyre-data-2001-2003`) | proxy |
| Load exponent of cornering stiffness `M_CY` | 0.6 | Goodyear load sweep (arXiv 2305.18422); its two sets give 0.47 and 0.69; Avon's slicks 0.26-0.85, median 0.62 | proxy |
| Load exponent of longitudinal stiffness `M_CX` | 1.2 | Mean of two MF sets' 1.31 and 1.08; brush theory gives 1 | proxy |
| Longitudinal over cornering stiffness | 1.4, ×1.1 on hard surfaces | MF and TMeasy sets 1.62 and 1.15; the 1.1 from the braking peak's slip (band floor κ 0.08); Hoosier's slicks 1.0-1.6 (`github-race-tyre-tir-2026`) | proxy |
| Peak force load exponents `N_MU_Y`, `N_MU_X` | 0.87, 0.93; straight on below the reference load (0.1.59) | Goodyear sweep; partly fitted to NGP's load tables; below, four published road sets (`gt86-replay.md`). Avon's slicks fall faster, 0.66-0.89 | proxy, NGP-fit |
| Stribeck curve `V_S`, exponent, Coulomb ratio, decay | 7 m/s, 3, 0.8, 0.008 | Fitted to TRL PPR496: locked over peak 0.73-0.82, 0.66-0.76, 0.59-0.67 at 32, 64, 100 km/h | set to match |
| Lateral fall by slip `slide_slip`, dry | 0.3 on dry tarmac tyres and Classic, 0.2 on the others | Rolling tyres past the peak (`tyre-evidence.md` "The fall past the side peak"); no speed effect (SAE 760029) | set to match, owner decisions 2026-12-26, 12-28 |
| Lateral fall on wet, `slide_slip`'s wet value, `WET_LEAD_LOSS` | 0.5 (Classic 0.75), 0.4 | 0.97 of the wet peak at 20° (SAE 2006-01-0559), 0.955 at 21° (Beauregard & McNall), 0.87 at 32° (TRR 621) | set to match |
| Carcass stiffness and damping | 450 kN/m; 1000 and 425 N·s/m | MF-Swift sets 288-382 kN/m, measured 163-234; Rill's passenger values | proxy, range 350-550 ours |
| Lateral relaxation | carcass `Cα / (1.5 R)` | Bench 0.3-0.9 m; ours 0.48 m | proxy |
| Camber thrust over cornering stiffness | 0.05 | MF 6.1 example 0.047-0.052; brush theory 0.031-0.055 | proxy (one set) |
| Camber loss of peak friction | −0.7 % lateral at 3° | MF 6.1 example (`PDY3` 2.5); Avon's and Hoosier's slicks 3.4-3.8; two other sets state none | proxy |
| Wet locked-wheel loss `WET_COULOMB_LOSS` | 0.25 | TRL PPR496 wet: 0.64-0.67, 0.52-0.57, 0.49-0.52 | set to match |
| Thin-film loss, dry and wet tarmac tyre | 0.0050 and 0.0014 per m/s | Rally de España 2018 rain against 2019 dry; Reimpell & Sponagel's 0.2 mm curve | owner decision 2026-12-13 |
| Damp level `DAMP_LOSS` | 0.098 (original target 0.82 of dry) | Persson 2004, SWOV R-73-08, Williams & Evans, Bachmann's 0.70-0.85 | owner decision 2026-11-09 |
| Full wet `tarmac_damp_adhesion_gain` | 0.075 on both axes at damp | [Rolling side and braking peaks](tyre-realism.md#speed-wetness-and-standing-water) near the saturated level at 50 km/h | guess from road tyres |
| Hydroplaning onset and lift | `DRAIN_SPEED` 6.3 and related | Williams & Evans drum, SWOV trailer, Dijks TRR 621 | set to match (three sets) |
| Pressure terms | MF 6.1 example set | Two other sets and three measurements as cross-checks; peak friction held because the sets disagree in sign | proxy (one set) |

**Held elsewhere:** the slide's direction at 2, 5 and 8° against SAE 2020-01-0896 (`rerbr-tyre-model`'s
`tests/sliding_level.rs`) and the peak grips (`data/tyre-ranges.csv`). The Fiesta stops from 100 km/h in 29.4 m at threshold
slip (0.1.44; road tyres 36.3-41.7 m).

**Out of band and why:**

- A locked wheel at 100 km/h keeps 0.02 more than TRL's road tyres, at 32 km/h wet too: it slides on the friction the slide at
  30° sets (`tyre-evidence.md` "The fall past the side peak").
- The aligning moment peaks at 0.45 of the side peak's angle, real tyres' at 0.29-0.41: the trail that falls evenly with
  saturation (Hsu & Gerdes, for the torque they measured on a car) peaks later than the patch's own. So the wheel goes light a
  little late.
- The aligning moment is weak: at 4.4 kN its arm is 24 mm at 0.5° and 13 mm at 8°, on Avon's slicks 29-66 and 14-29. Slicks are
  wider than a rally tyre, so part of it may be theirs. It is felt in the wheel and hardly moves the car.
- Leaning a tyre 3° hardly changes its side grip at 7° (0.99 either way). Avon's slicks give 0.92-1.14 of upright leaned into the
  corner and 0.73-0.90 leaned out of it. The camber terms are one fitted road set's, so camber matters less here than on a real car.
- Side force under braking (2026-12-27): the 0.94 against 0.86-0.92 listed here was no fault. The band was read off the
  plot's driving side and at our tyre's angle, not its saturation (`tyre-evidence.md` "Braking and turning at once").
- The threshold stop is shorter than the road-tyre band because the band is road tyres. Semi-slicks stop in
  28.8-31.0 m (Auto Bild, BMW M2 CS), which brackets ours.

## Tyre on gravel

**Mechanism** (`loose.rs` `physical`, `wheel.rs`):

- On a gravel share of the surface the force follows the Janosi-Hanamoto soil shear law, `μ Fz (1 − exp(−u))` along
  the slip, with `u` the slip over a shear displacement. It has no peak and no fall: it rises to its level.
- The shear displacement scales with load, so the small-slip slope follows `Fz^0.6` laterally while the level at
  every load stays the same (Physical 0.1.12; Experimental keeps a fixed displacement).
- The displacement grows with layer depth (3.4°, 4.8°, 6.3° at 9, 17.5, 25 mm) and with wetness (9.7° deep and wet).
- A locked or nearly locked wheel builds a berm: from 0.8 braking slip the force rises to 1.3 times the
  level at 50 mm depth, in proportion to depth. No berm under drive.
- A separate soil-displacement side force (`gravel_drag`, `−ρ A v|v|`, capped at 8 m/s) acts at the patch centre.
- Since 0.1.21 the slip work on a gravel or snow share does not heat the tread, and tread temperature does not scale
  the force there. On a mixed surface both follow the rubber share, `1 − gravel − snow`.

**Constants and their evidence:**

| Constant | Value | Evidence | Kind |
| --- | --- | --- | --- |
| Shear angle, deep dry and wet | 6.3°, 9.7° | Coutermarsh & Shoop, SAE 2010-01-0374 Fig. 15: pea stone 0.33/0.55/0.80/0.91 at 2.5/5/10/15°, wet 0.23/0.40/0.65/0.79 | measured (all-terrain road tyre, 1-1.5 m/s) |
| Shear angle against depth | 3.4°, 4.8°, 6.3° | Direction from soil-strength studies (Gee-Clough & Sommer via El-Razaz; Metz 1993); sizes ours | inferred, sizes guessed |
| Load exponent of the slope | 0.6 | Krueger, Auburn MSc 2007, Fig. 3.32: about 0.65 on loose limestone, band 0.47-0.81 | measured |
| Longitudinal load exponent on gravel | 1.2 (the tarmac value) | None | guess |
| No fall past saturation | | Croft-White (Cranfield 2006), WRC car: 0.96-1.06 at 28-32°, saturation 9-22° | measured (the only stage-speed bound) |
| Level sideways (`grip.gravel`) | 0.96 dry (1.10 × NGP's) | WRC Finland 2021 slides hold 0.97 g at 60-100 km/h and 1.01 g at 100-160 | owner decision 2026-11-12 |
| Level braking (`grip.gravel`) | 0.80 dry (0.9 × NGP's) | Finland saturated braking; 0.85 fits the tyre force, 0.9 the car with the real cars' extra drag | owner decision 2026-11-11 |
| Depth level `GRAVEL_DEPTH_LEVEL` | 1 to 15 mm, 0.96 at 30 mm | Five gravel rallies brake 5-14 % under Finland | owner decision 2026-11-11 |
| Damp level `GRAVEL_DAMP_LEVEL` | damp gravel at the dry level | Moyer 1933: sprinkled gravel locked 1.06-1.18 of dry | owner decision 2026-11-09 |
| Locked over braking (`grip.gravel`) | 1.09 at 15 mm, 1.3 at 50 mm | NHTSA DOT HS 808 875: locked over ABS 1.12-1.42 per car on gravel; Macnabb ESV 98 | measured (road cars) |
| Berm onset `BERM_FROM` | 0.8 braking slip | No intermediate data; Wong Fig. 1.18 as support | guess |
| Displacement force | density 1300 kg/m³, compliance 1.5e-7 m/Pa, cap 8 m/s | The cap chosen from pad ramp and slide levels (0.1.16) | set to match |
| Base levels by load | `data/tyres/rally-gravel-*.json` | NGP's free-rolling peak on a unit surface, swept and rounded | NGP-fit |
| Hard against soft type | alike on dry gravel when new; −4 and −1.6 % per unit wetness; the soft wears 1.5 times as fast | Direction: Toyota at Rally Mexico 2017 and buying guides. No source gives a size | owner decision 2026-12-24, sizes guessed |

**Score at 0.1.21**, what no locked outcome holds:

| Row | Physical | NGP | Band | Kind |
| --- | --- | --- | --- | --- |
| Slip angle at 90 % of the level, stage speed | 13° | 7.5° | 9-22° | inferred |
| Side force at 30-38° over the maximum | 0.991 | 0.960 | 0.97-1.00 | measured |
| Locked over free-rolling side force, 20-30° | 0.43 | 0.50 | 0.42-0.70 | proxy |
| Peak braking slip | 0.38 | 0.24 | 0.4-0.7 | proxy |
| Fiesta ramp peak g | 0.908 | 0.914 | 0.93-1.15 | inferred (stage times) |
| Lancer Evo II ramp peak g | 0.890 | 0.884 | none | diagnostic |
| Fiesta full-pedal stop from 100 km/h | 0.864 g | 0.781 g | above 0.47 g | bound |

**Out of band and why:**

- Physical sits below the pea-stone curve at every angle. This is the load-scaled displacement: the test point is
  6.7 kN, where the scale is 1.115. The curve is an all-terrain road tyre at walking speed, and Krueger's load
  exponent supports the scaling. Kept on purpose (0.1.21).
- A locked wheel's gain is under the pea stone's: the berm scales with depth, and the test states none. Our 25 mm is a guess.
- The whole car is 2-3 % under the inferred stage band, as NGP is. The band comes from stage times with ±10 %
  transfer, on cambered roads with ruts; the pad is flat.

**Combined slip and the locked wheel.** At lock the force lies along the sliding velocity, so the part that turns the
car is near zero in every model and in Coutermarsh & Shoop's locked curves. Turning force kept at 6° and 4 kN is 70,
39, 24, 11 % at 10, 20, 30, 50 % braking slip (NGP 85, 63, 44, 28 %). A car that will not turn in at a heavy pedal on
gravel is behaving as the evidence says; the remedy is pedal level and the gravel brake torques (see "Brakes").

## Snow and ice

**Mechanism:** snow is soil with its own levels and a flat brush shape, a two-stage longitudinal curve (a tread
part and a held part), no berm, and a lower driving level. Bare ice is a hard surface on the brush with stiffness
falling below friction 0.55. A studded tyre takes its own level on ice.

| Constant | Value | Evidence | Kind |
| --- | --- | --- | --- |
| Level braking (`grip.snow`) | 0.81 studded (0.782 × NGP's × 1.2) | Arctic Rally Finland 2021, saturated braking 0.92 / 0.79-0.82 / 0.73 / 0.67 g over 160-130 / 130-100 / 100-70 / 70-40 km/h; set 5 % over at most, then ×1.02 and ×1.05 after hand drives | owner decision 2026-11-13 |
| Level sideways (`grip.snow`) | 0.88 studded (0.878 × NGP's × 1.2) | The same cars hold 0.82 g and 0.84 g in slides at 60-100 and 100-160 km/h; same chain | owner decision 2026-11-13 |
| Level driving (`grip.snow`) | 0.85 of braking | Crews' starts over braking 0.83 (Arctic), 0.82 (Sweden 2018) | inferred |
| Held part of the curve | 0.40 of level, 0.14 of stiffness | VTI BV12 Nordic tyre brush fit (Baliga & Hiregoudar, Chalmers MSc 2018) | measured (road winter tyre) |
| No berm on snow | locked equals level | Trailer tests: locked 0.93-1.00 of peak (VTI; Hjort AVEC'24) | measured |
| Bare ice without studs | 0.11–0.14 side peak across the catalogue at 4 kN and 60 km/h | [Summer tyres on smooth ice](../data/tyre-ranges.csv), 0.05–0.16 | proxy for rally tyres |
| Studded tyre on ice | 0.77 (0.85 until 0.1.44) | Road studs of 1.1-1.8 mm measure 0.21-0.30; per stud and by lap time a rally tyre's 0.45-0.95 ([tyre-realism.md](tyre-realism.md)) | inferred |

In the 0.1.21 comparison, 13 of 14 bounded snow rows were in band. Braking peak slip was 0.26
against 0.28–0.50. All three models missed the bare-ice level and post-peak fall checks.
The old 0.10 level gave 0.094 against 0.15–0.17 in that experiment.

The [Sweden comparison](tyre-realism.md#studded-tyres-on-snow) informed the 0.1.49 increase.
The snow calibration represents packed snow. Fresh and wet snow remain open. The rolls on
stage 615 came from steering on a banked road in the 0.1.17 test.

## Tyre catalogue, temperature, wear, pressure

**Catalogue.** [Six Pro types and four Classic types](../data/tyres) cover tarmac, gravel and snow.
The [selection and sizing rules](../docs/physical-reference.md#from-file-to-wheel) apply each type
across cars at the size the car specifies. Load capacity follows annulus volume to the power
0.8 (ETRTO), vertical stiffness `4.3 × rated load / section height` (three MF sets: 4.2-4.5). Full table with grades
in `data/tyres/SOURCES.md`.

**Temperature** (`tread.rs`): a skin, the tread under it and the carcass. Heat in from tread-block deformation,
surface friction, rolling resistance and the brake disc; out by air and road. Grip is a curve of the tread node.

| Value | Used | Evidence | Kind |
| --- | --- | --- | --- |
| Working windows | tarmac dry 50-90 °C, wet 20-60, gravel hard 50-100, soft 20-60 | Pirelli RA7, RW, K4, K6 tables, tread-probe temperatures | measured (maker), pick of compound ours |
| Grip below and above the window | −0.5 %/K, −0.3 %/K, floor 0.6 | Sensors 22 (2022) 6380 passenger tyre 0.5 %/K; West & Limebeer 0.15-0.18 %/K; Farroni GT tyre 1.1 %/K | proxy, value inside the bracket |
| Friction heat share to the tyre | 0.5 | Kobayashi 0.5; West & Limebeer 0.49-0.68. Total at the limit 61 % | measured (race tyre fits) |
| Tread deformation heat | 0.54 of the blocks' elastic cycle (tan δ 0.25) | Patents give 0.23-0.29 for grip compounds | form derived, tan δ guessed in a band |
| Road conduction, tread to carcass | 12 kW/m²K over 0.55 of the patch; 218 W/m²K | West & Limebeer Table 2 and thesis fits | measured (race tyre fits) |
| Wet cooling | × (1 + 0.8 wetness) | Ejsmont 2015: tyres 6-7 K cooler on a wet road | set to match |
| Brake disc heat into the carcass | 0.4 of the disc's radiation | Pirelli's hot pressure rise, 1.6 to 2.0-2.3 bar | set to match |
| Start | Ambient with Cold, otherwise at least 35 °C including rally school | [WRC and regional rally rules](tyre-catalogue.md#stage-temperatures-0133) limit artificial heating to 35 °C | rule, uniform initial temperature estimated |
| Heat on gravel and snow | friction heat × rubber share; rolling heat × hysteresis share (0.0095 / 0.018) | Soil shear strength has no rubber-temperature term (Janosi; Wong ch. 2) | inferred, 0.1.21 |

Checks: stage tread on RSF 504 62-75 °C, inside the window. Wet cooling of the rolling tread at equilibrium 5.96 K within the 5–8 K band fitted to [sidewall data](tyre-catalogue.md).
Holding 1.2 g for ten minutes gives 112 °C, which no stage does and no measurement covers.

**Wear:** worn volume is 0.6e-10 m³/J times friction work (Archard's form after Schallamach and Grosch), 0.9e-10 on the
soft and wet types (guessed), 30 % less on a wet road and 2 % more per °C of tread over the window (search excerpts' figures).
The coefficient is set so the owner's gravel drives in 4WD cars wear Hankook's 13-14 % per WRC gravel stage. Grip falls by a tenth of the square of the
share worn (guessed): 0.2 % after such a stage, 2 % after three. Wear carries between a championship's stages until a service.

**Pressure:** MF 6.1's terms on vertical, cornering, longitudinal and carcass stiffness. Peak friction is held
because the three published sets disagree in sign. Since 0.1.65 the [gas model](tyre-catalogue.md#starting-pressure) uses
the pressure set at departure, estimating gas temperature from the carcass at constant volume.
A leak further reduces it. Snow has no temperature model. The
[GT86 replay trial](gt86-replay.md#temperature-and-pressure) predicts pressure rise much better with
a measured starting fill but gives no consistent yaw improvement.

## Rolling resistance

A moment on the wheel, `coefficient × load × radius`, by surface class, plus a speed term on hard classes.

| Class | Value | Evidence | Kind |
| --- | --- | --- | --- |
| Tarmac | 0.0095 | EU label class D semi-slick 0.0091-0.0105; smooth road 0.0105 | proxy |
| Gravel | 0.018 | CRREL coast on pea stone, Team O'Neil 0.016, Bosch rolled gravel 0.02 | measured |
| Snow | 0.015 | Packed-snow band 0.010-0.030 | guess inside a band |
| Rock, grass | 0.02, 0.05 | HDM-4 cobbles 2 × paved; Pytka 2019 grass 0.05-0.07 | proxy, low confidence |
| Speed term, hard classes | +0.0013 at 50 m/s | Bosch radial fit, Wong eq. 1.1 | measured fit |
| Snowbank (`Snowwall`, its bottom) | +0.15 | CRREL 95-7: 0.174 in 37.5 cm of snow, 0.05-0.08 in 18-22 cm | guess between measurements |
| Pressure | (p/p0)^-0.4 | MF 6.1's QSY8 | model |
| Flat tyre | 0.06 | Cars coasting on one flat front tyre, 0.03-0.07 g (SAE 2017-01-1427) | guess inside a band |

Score (Fiesta coast from 100 km/h, free fit of `a + b v²`): tarmac 0.0094 in 0.007-0.0135, gravel 0.0176 in
0.015-0.025. The coast must be fitted free: holding the pack's drag charges the corrected wing drag to the tyre
(the 0.0172 of 0.1.20 was that artefact).

Not modelled: a speed term on loose ground, and bearing and gearbox drag with the clutch down (0.001-0.003 on road
cars, no rally figure).

## Body, suspension and steering

**Mechanism** (`car.rs`, `suspension.rs`, `kinematics.rs`):

- A rigid sprung body on four hubs, each of the corner's unsprung mass with one degree of freedom along its
  suspension path. Semi-implicit Euler at the game's step, the hubs in four substeps.
- A MacPherson strut is solved as a linkage from its points (lower arm, strut slide, tie rod), so camber gain, roll
  centre, bump steer and Ackermann follow from geometry. Double wishbones and [multilinks](physical-car.md#multilink) use their
  own links. The [five-link checks](physical-car-validation.md#published-five-link-suspensions) cover unloaded
  wheel motion and steering geometry. Spring location is a guess. [Experimental bushings](physical-car.md#suspension-bushings)
  add load-dependent wheel motion only where supplied. Two wishbone simulations agree with the static slopes.
  The loaded five-link rig still shows more recession than the model with estimated spring travel.
  A car without points gets vertical travel and parallel
  steer. A swing axle and a semi-trailing arm turn about the line of their joints. A twist beam is a trailing-arm
  pair with a torsional rate in the anti-roll bar. A live rear axle is one rigid
  piece on its links, its two hubs coupled, with the final drive's reaction and the propeller shaft's torque on it.
- Springs, helper springs, bump and droop stops, two-slope dampers and anti-roll bars from the spec; documented
  fallbacks in `defaults.rs` where a car states none.

**Score against textbook mechanics** (Golf II spec car, `notes/physical-car-validation.md` "Results"):

| Experiment | Theory | Ours |
| --- | --- | --- |
| Static axle loads | 6975 / 4209 N | 6974 / 4211 N |
| Load transfer at 0.5 g braking | 1025 N | 1033 N |
| Pitch gradient | 0.88 deg/g | 0.89 deg/g |
| Roll gradient | 1.83 deg/g | 1.87 deg/g |
| Heave and pitch frequency | 2.283 / 2.633 Hz | 2.297 / 2.568 Hz |
| Front wheel hop | 14.45 Hz, ζ 0.115 | 14.63 Hz, ζ 0.126 |
| Coast-down speeds at 15 and 40 s | 26.84 / 19.74 m/s | 26.99 / 19.99 m/s |
| Locked-wheel deceleration at 20 / 15 / 6 m/s | 1.131 / 1.169 / 1.246 g | 1.130 / 1.169 / 1.246 g |
| Ackermann at 16° (sourced Golf front) | above 30 % | 38 % |
| Understeer gradient | 0.51 deg/g (bicycle model) | 1.02-1.03 deg/g |
| Steady yaw gain at 25 m/s | 0.0581 rad/s | 0.0454 rad/s |

These test that the code does what its own geometry and tyre curves say. They do not test against a measured car:
no rally car's inertia or roll gradient is published. Since 2026-12-27 there are a few single readings: the centre of
gravity of a 208 R2 (0.51 m), one gravel damper on a dyno and a 208 R2's scanned front points (`notes/data-hunt.md`).

The understeer gradient is twice the bicycle model's. Static camber and toe explain 0.16 deg/g. With the measured
speed, roll steer and aligning moments added to the reference, the yaw gain is 5.6 % under it (0.1.12). A real
Golf II has 2-3 deg/g, so the car is not contradicted; the simple theory is.

**Fallbacks** (only for cars that state no value; packs state most): spring 30 kN/m gravel and 55 tarmac, dampers
4500 / 6500 N·s/m, unsprung mass 45 kg, anti-roll stiffness 17 and 40 kN·m/rad, wheel spin inertia from a measured
form factor 0.6. Evidence and confidence per value in `notes/vehicle-dynamics-evidence.md`.

**Steering:** a rack with an arm of 0.08 m where the car has no geometry. Real arms are 0.13-0.15 m on longer racks;
the lock angle is what is kept. The column itself has no friction, compliance or assist. The [GT86 replay](gt86-replay.md#calibrated-track-car)
sets the steering arm from slow turns and rack travel, then estimates front hub yaw compliance. Force feedback is computed from the tyre
forces; the wheels' gyroscopic moment and the drive shafts' are not small (`notes/physical-car-validation.md`, "Against
free bodies on joints"). Both were tried in it and removed
(`notes/physical-car.md`, "Force feedback").

Not probed against any measurement: bump and roll steer. The hub-inertia error under large roll found in 0.1.11 was
fixed in 0.1.12 (`tests/wheel_momentum.rs`).

## Brakes

**Mechanism** (`brakes.rs`, `driveline/state/solve.rs`): maximum torque per wheel from the spec's pressure, piston
area, radius and pad friction. Each disc is a lumped temperature heated by brake work and cooled by convection and
radiation; pad friction follows a curve of disc temperature. Brakes, clutch and differentials are solved together.

| Value | Used | Evidence | Kind |
| --- | --- | --- | --- |
| Torque and bias | The pack's per-surface values | Group A hardware matches: GC8 calipers 38.1/41.3 mm (FIA A-5480), Alcon's WRC gravel pair has the packs' area ratio 1.56 | measured (homologation) |
| Pad curve | 0.80 at 20 °C, 0.90 at 150, 1.0 from 250 to 700, 0.95 at 800, 0.70 at 900 | Ferodo and Pagid charts to 800 °C; beyond is a guess | measured to 800 °C |
| Disc cooling | Limpert's correlation, vanes ×2 | Limpert: vanes give 50-60 % of the total | proxy |
| Locked wheel on hard classes | kinetic level in the tyre's own ratio (tarmac types 0.85, others 0.826) | Locked over ABS stop 1.10-1.14 measured | measured |
| Locked wheel on loose classes | the whole grip, plus the berm | Macnabb, NHTSA: locked beats ABS by 10-42 % on gravel | measured (road cars) |
| Handbrake | 3 × the rear service torque at the car's own balance (a setup's does not move it) where the car states none | Median of eight NGP packs (2.2-3.8); no lock pressure published | guess, NGP-derived |

Checks: threshold stops agree with NGP within 1-3 % and sit between road and semi-slick tests. The first of ten
repeated stops is 5 % longer than the last (cold pads), as the pad curve predicts. Stage discs run 124-576 °C on RSF 504
(Brembo: optimum 450-550 °C).

**Trail braking** (Velenis, Tsiotras & Lu, MED 2007, Fig. 3: a Group A Impreza reaching about 42° rear slip): the
replay reaches 8.0° (NGP 8.7°). Conclusion of 0.1.21: the replay under-drives the car. The paper's track gravel
has μ 0.5-0.6 and the car brakes near its limit at about 0.5 g; our pad saturates at 0.82 and the replay reaches
0.38 g. With the brake scaled 1.5-2 times Physical reaches 20-32°; a handbrake pulse gives 44° (NGP 24.5°). No
chassis factor moves the result by more than 3.4°. WRC Finland 2021 shows braking sideslip of 12° median and 33° at
the 90th percentile, so large angles are normal in real driving. The paper's control scales are not stated, so this
row stays a proxy.

**Per-surface brake torques matter.** The Lancer Evo II's tarmac variant gives 2581 / 549 N·m front and rear, its
gravel variant 1438 / 510. On gravel with the tarmac torques the inside wheels lock from about 0.75 pedal and the car
stops turning (course change 12.0° at 0.6 pedal, 1.5° at full pedal). Which variant a mixed-surface stage selects
is a launcher decision, not physics.

## Driveline and engine

**Driveline** (`driveline/`): a stick-slip clutch with a bite curve, gear ratios, differentials by kind (open,
locked, torque-biasing with preload and power and coast shares, viscous, mapped active), and shifts in three phases
(latency, gear out with torque cut, engage).

| Value | Used | Evidence | Kind |
| --- | --- | --- | --- |
| Clutch capacity | 1.6 × peak torque | AP twin cerametallic rally clutch 636 N·m on a 420 N·m Rally2 engine, 1.5 × | measured (catalogue) |
| Viscous coupling, rated (`viscous_torque`, the Sierra) | its torque at 100 rpm × √(slip / 100 rpm) | BMW 325iX coupling on a lathe: 170 N·m at 100 rpm, power 0.35 to 0.6 | measured (owner's bench); the Sierra's rating a guess |
| Viscous coupling, unrated | 3 s × lock × peak torque | VW Syncro coupling 400 N·m at 10 rpm (about 380 N·m·s/rad); real units are degressive with slip | measured at one speed |
| Plate differential | max(preload, lock × input / 2) | A measured touring car: 350 N·m + 0.55 × input | proxy |
| Efficiency fallback | 0.94 FWD, 0.92 RWD, 0.89 AWD | Gearbox bench 92.5-97.5 %, hypoid 93.5-97.5 % | measured components |
| Where the gears' loss falls | on the side the power comes from, by the sign of torque × speed | mechanics; a car rolling back on a slipping clutch loses on the way to the engine | derived |
| What a dead engine in gear holds | friction at rest + one cylinder's compression from half stroke (Golf 77 N·m) | derived from the geometry; no measurement of a warm engine found | guess (low) |
| AWD loss for NGP-sourced cars | 17 % | The 2017-21 World Rally Cars lose 17-20 % from their stated 380 PS (WRC telemetry) | owner decision 2026-11-11 |
| Shift times | 0.05 / 0.08 / 0.12 s, or by gearbox kind | Geartronics, MoTeC, bench papers | measured (paddle), low for manual |

**Engine** (`rbr-engine`, `realistic` by default): a mean-value engine with an air path, throttle, friction and
pumping, an ECU with cuts and anti-lag, and a turbo, calibrated per car on the car's full-throttle torque curve. Its
[intake heating estimate](engine-model.md#intake-temperature) for engines without a simulated turbo agrees with
the standard full-load temperature correction near 20 °C. Response in extreme cold is uncertain.
Since 0.1.64 the [turbo intake](engine-model.md#intake-temperature) conserves stored air as temperature
changes. How fast both volumes heat and cool and how much torque anti-lag retains remain estimates.
The [misses](#against-the-real-thing) are against road engines: closed-throttle braking slightly strong and a turbo
engine's part-load torque high at a given manifold pressure. The [WRC acceleration comparison](part-throttle.md#wrc-stage-data) favours a nonlinear
response at high rpm. Only 14 steady samples below 4000 rpm passed the stage screen in three rallies.
The 15% pedal comparison previously quoted here had no direct measurement.

Checks: 0-100 km/h Polo R WRC 4.02 s against VW's claim of about 3.9 s at 200 kg less; Sport quattro 3.05 s against
Audi's 3.1 s. Launch runs at the traction limit with the test driver's slip guard.
[Launch control](engine-model.md#launch-control) arms only at stage starts from 0.1.63. The class proxy
and the 60% cap are guesses. The i20 holds about 4930 rpm against a median 6660 on the recorded Hyundais.

Ramp angles and preloads of rally differentials and Mitsubishi's centre clutch (2000 N·m) are now held (`notes/data-hunt.md`);
no measured lock, no other active centre's capacity and no rally engine's inertia.

## Aerodynamics

Drag from the car's drag area, downforce at the axles growing with speed squared, and side drag on a side area.

| Value | Used | Evidence | Kind |
| --- | --- | --- | --- |
| Drag of downforce devices `WING_DRAG` | 0.074 × lift area² added to the body's drag | 2017-21 World Rally Cars at full throttle: 1.74 m² against their files' 0.81 m² (244 tarmac drives); the rule gives 0.82-1.08 m² on 2006 cars against a wind-tunnel 0.85 (Dominy & Richardson, SAE 2004-01-3508) | inferred (telemetry), one cross-check measured |
| Downforce level `NGP_DOWNFORCE_LEVEL` | 0.5 × the file's | Braking gain with speed over nine tarmac rallies gives 1.3-1.5 m² of lift area against the file's 3.54 | inferred |
| Drag area fallback | 0.65 m² | EPA coast-down: Fiesta 0.65, Lancer Evolution 0.71-0.74, Impreza 0.72-0.84 | measured (road cars) |
| Side drag | Cd 1.1 × 0.75 × side box | Bluff bodies 1.05-1.3 (Hoerner, from memory) | guess |
| Air (`air.rs`, 0.1.48) | ISA pressure at the car's height in the stage, the race's temperature; 1.204 kg/m³ at 0 m and 20 °C, 0.785 of it at 2000 m. The engine, its cooling, the brakes and the aero read it | US Standard Atmosphere 1976 | standard; the stage's zero stands for sea level, as in NGP |

No absolute drag or lift coefficient of a real rally car is published. Side force has no moment and aero does not
change with yaw.

## Deliberate choices

The [physics decision register](physics-decisions.md) records the reasons, alternatives,
evidence and conditions for revisiting them. Its [protected outcomes](physics-decisions.md#protected-outcomes)
come from the same file the regression test reads.

## NGP-derived values still in the model

Physical runs no NGP code, but these numbers came from NGP and no published replacement was found:

- The world's friction per material (static 1.30 and kinetic 1.04 on dry tarmac, and every other surface) is NGP's
  material table. The tyre levels sit on top of it; since 0.1.44 they are set so the grip at the wheel fits published
  ranges ([tyre-realism.md](tyre-realism.md)).
- The loose base levels against load in `data/tyres/rally-gravel-*.json` and `rally-snow.json` are NGP's
  free-rolling peaks up to 1.5 times the reference load; past it the side level goes on at the table's own load exponent
  (0.87, a guess, since 0.1.46: NGP's fell until 12 kN held more to the side than 16). The gravel and snow levels above
  are multipliers on them.
- The peak-force load exponents 0.87 and 0.93, and the tyre types' factors per surface class, were partly fitted
  to NGP's tables.
- Cars from NGP packs take mass, inertia, geometry, springs, dampers, brakes, ratios and differentials from the pack.

## Known gaps, most consequential first

1. No direct full rally-tyre force curve in our sources. Whole-car telemetry constrains the levels.
   Road and track tyres inform the shapes.
2. The historical gravel comparison ran 2–3% below the inferred band. Separating tyre grip from
   how much each car uses remains important on both gravel and snow.
3. Almost no measured rally car: no inertia or roll gradient, single readings of the centre of gravity, a damper curve, a
   camber curve and a wind tunnel sheet, each of a different car (`notes/data-hunt.md`).
4. The heat split between rubber and gravel is from mechanism alone, and the rubber share follows the surface class,
   not the layer's depth. Firm 9 mm gravel has no temperature effect on force.
5. The whole car braking and turning at once has only the crews' whole g to be held against, a lower bound.
6. The studded tyre's level on ice, and fresh or wet snow. Loose snow over packed takes 8 % of a studded tyre's grip here, 17-45 % of
   road tyres' (CRREL TR0713). A tyre without studs keeps nearly all its grip sliding on ice, where road tyres lose 10-50 %.
7. Understeer gradient: 5.6 % of yaw gain unexplained; bump and roll steer unprobed.
8. [Part throttle](part-throttle.md) depends on intake dimensions, linkage, ECU mapping and the turbo fit.
   Cars with a throttle per cylinder follow [two race cars' logs](part-throttle.md#individual-throttles-against-the-race-logs)
   within 9% of a full pull on average since 0.1.68. Their pedals were not recorded.
   The [anti-lag release](part-throttle.md#anti-lag-release-in-0167) is smoother in 0.1.67. The real
   pedal and spark maps, and the torque available just after the lift, remain uncertain.
9. The trail-braking paper cannot be replayed faithfully: its surface friction and control scales differ or are
   unknown.
10. Rolling resistance has no speed term on loose ground and the snow value is a guess.
11. No stage states its altitude, so a stage of an altitude rally (up to 30 % less dense) has the air of its own heights only.

## Before Experimental is removed (done 2026-12-22)

Experimental was retired (the `ngp-frozen` tag runs it). `rerbr-tyre-model` and `rbr-engine` stayed as
Physical's tyre and engine; `rbr-tyre`, its hook in NGP's step and the experimental-only paths left with it
(`loose::eval`, the soil shares, `CORNERING_OVER_NGP`, the pack calibration, thermal's heat step).
`notes/engine-model.md` documents Physical's engine and keeps its name. The evidence Physical cites moved
from `notes/tyre-model.md` to `notes/tyre-evidence.md`, with references updated.
