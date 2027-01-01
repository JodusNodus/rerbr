# Physical car against reality

What the physical car gives beside the real thing, and what nobody knows yet. The tables
[against the real thing](#against-the-real-thing) are written from the [locked outcomes](verification.md#locked-outcomes) by
`scripts/physics-docs.py --write`, so they are this checkout's. They show what lies outside its range and what moved. They do
not show how real the whole car is: most ranges are of road tyres and road engines, and only the first table tests the model.

How the model works is in the [engineering reference](../docs/physical-reference.md), why it is so in the
[decisions](physics-decisions.md), what each number rests on in [physics-numbers.md](physics-numbers.md) and beside the number,
the tyre types' values in [SOURCES.md](../data/tyres/SOURCES.md).

## Evidence kinds

| Kind | Meaning |
| --- | --- |
| measured | The quantity itself, on a comparable tyre or car. Only this and `tested against` test the model |
| proxy | Measured on another tyre, car or ground: most rows, by road tyres and road cars |
| inferred | Derived from other data or from mechanics: telemetry, stage times, fitted models |
| simulation | Another model's result |
| set to match | A number of ours chosen so that the model gives one measurement, which no longer tests it |
| owner decision | The owner chose the value; the evidence beside it informed the choice |
| guess | No source |

No force curve of a rally tyre is public. Road, track and all-terrain tyres test the model's shape and the rally telemetry
sets its level. How far a road tyre may stand in: one amateur car on both had 1.06 of the road tyre's grip on the rally tyre
braking and 0.93 sideways on gravel, 1.09 and 0.98 on tarmac (Oago, Tallinn 2018, abstract only), so within about 10 %.

## Against the real thing

"bar" is mean effective pressure. Not listed, because nothing real stands behind them: how a tyre's force builds point by
point, what the checks' car and the made cars do, the grips of the Classic tyres (shares of the Pro ones the owner chose) and
of grounds nobody measured. The nine cars' own list is in rerbr-cars (`checks/outcomes.csv`), with real ranges for the Fabia,
the 037 and the Sierra.

<!-- outcomes:start -->
| What stands behind an outcome | Outcomes |
| --- | --- |
| Tested against evidence that set none of our numbers | 41 (readings in the real range: 53 of 74) |
| Beside the evidence a number of ours was set from | 49 (readings in the real range: 59 of 77) |
| Grip by ground, inside [its range](../data/tyre-ranges.csv), which most of the levels were set from | 63 |
| A decision alone | 5 |
| Nothing: it only shows what a change does | 219 |

A reading outside its range is bold.

**Tested against**

| Outcome | Ours | Real | Evidence |
| --- | --- | --- | --- |
| a dry tarmac tyre: deg at its greatest aligning moment over deg at its side peak | **0.45** | 0.29 to 0.41 | proxy: fitted sets of TNO; MF 6.1 and Continental; a road tyre at 48 km/h: Svendenius, Lund 2007, fig 5.4 |
| a dry tarmac tyre at 4.4 kN: side at 1; 3; 5 deg over 8 deg's | 0.2782; 0.6778; 0.9015 | 0.27 to 0.41; 0.64 to 0.8; 0.85 to 0.93 | proxy: six racing slicks on Avon's drum, 2.9-5.9 kN; a 1963 Corvette and a 1965 Ferrari on track (Stanford's Revs drives) |
| a dry tarmac tyre at 4.4 kN: mm of aligning arm at 0.5 deg; of greatest moment over side at 8 deg | **25.57**; **13.24** | 29 to 66; 14 to 29 | proxy: racing slicks on Avon's drum, 3.4-4.9 kN |
| a dry tarmac tyre at 4.4 kN leaned 3 deg: side at 7 deg into the lean; away from it over upright | 0.9968; **0.9915** | 0.92 to 1.14; 0.73 to 0.9 | proxy: racing slicks on Avon's drum, 2.9-5.9 kN, where a wide tread leans hardest |
| a dry tarmac tyre: braking stiffness over the load | 31.89 | 23.8 to 42.8 | proxy: winter and summer road tyres on VTI's trailer, 70 km/h: Svendenius, Lund 2007, table 7.1 |
| a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at 3/4 of its peak; at 8 deg at half; most braking at 8 deg | 0.7399; 0.856; **0.8173** | 0.66 to 0.78; 0.82 to 0.92; 0.74 to 0.8 | proxy: a road tyre 195/55R16 on a flat belt, 60 km/h: SAE 2020-01-0896 figs 3-5 |
| a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at half its peak; most braking at 5 deg | 0.9428; 0.8871 | 0.86 to 0.95; 0.85 to 0.93 | proxy: a road tyre 195/55R16 on a flat belt, 60 km/h: SAE 2020-01-0896 figs 3-5 |
| a dry tarmac tyre: braking at slip 0.5 over its peak | 0.8262 | 0.75 to 0.95 | proxy: fitted sets of road tyres 0.75-0.87; racing slicks 0.90-0.95: Harsh & Shyrokau 2019 |
| a dry tarmac tyre: m rolled to 63 % of its side force at 1 deg | 0.4184 | 0.3 to 0.9 | proxy: a road tyre 205/65R15 on a rig, 2-6 kN, 30-70 km/h: Alcázar Vargas et al., Sensors 2022 |
| a dry tarmac tyre: % more cornering stiffness for 50 kPa more at 4; 6.3 kN | -12; **-8.005** | -18 to 5.7; -3.3 to 3.6 | inferred: road tyres and a slick, which disagree: Goodyear arXiv 2305.18422 fig 9; op het Veld, Eindhoven 2008; Richardson, Chalmers 2017 |
| a gravel tyre at walking pace on 25 mm of stones: a locked wheel's side at 20; 30 deg over a rolling one's | **0.3817**; 0.5395 | 0.42 to 0.7; 0.42 to 0.7 | proxy: an all-terrain road tyre: SAE 2010-01-0374 figs 15-16, pea stone |
| a gravel tyre at walking pace on thin gravel: side at 5; 10 deg over 20 deg's | 0.7269; 0.9294 | 0.68 to 0.8; 0.8 to 0.95 | proxy: a small block tyre on 8 mm of loose gravel over concrete: Sato & Tajiri 2006; an SUV on dry gravel: Acosta, Ilmenau 2020 |
| a gravel tyre at walking pace on thin gravel: side left braking with the rim 0.2 under the travel speed at 5; 10; 20 deg | **0.4693**; **0.6602**; 0.9195 | 0.51 to 0.61; 0.69 to 0.79; 0.91 to 1 | proxy: a small off-road block tyre on 8 mm of loose gravel over concrete, which brakes harder than it corners: Sato & Tajiri 2006 |
| a gravel tyre at walking pace on thin gravel: side left driving with the travel speed 0.2 under the rim at 5; 10; 20 deg | 0.3678; 0.5084; 0.687 | 0.3 to 0.4; 0.46 to 0.56; 0.63 to 0.73 | proxy: a small off-road block tyre on 8 mm of loose gravel over concrete: Sato & Tajiri 2006; it brakes harder than it corners and its drive falls past a peak, ours does neither, and the two offset |
| a gravel tyre on wet gravel at 72 km/h: deg at 90 % of its side peak | 16.75 | 9 to 22 | measured: a WRC car's rear tyres on a wet stage: Croft-White, Cranfield 2006, figs 4.32-4.33 |
| a gravel tyre at walking pace on 25 mm of stones: locked over its side peak; over its driving peak | **1.043**; **1.151** | 1.45 to 1.6; 1.25 to 1.47 | proxy: the same tyre, one locked test on pea stone: SAE 2010-01-0374 |
| a gravel tyre at 6 deg: turning force left braking at 57 % of its side force | 0.8933 | 0.75 to 0.95 | inferred: a military tyre on soft soil: Janosi 1981 in El-Razaz, Leeds 1988, fig 6.40 |
| a studded tyre on packed snow: braking peak at 6 kN over 2 kN | 0.9522 | 0.95 to 1.05 | proxy: a road winter tyre on VTI's trailer: Svendenius, Lund 2007, table 7.1 |
| a studded tyre on ice: deg at 90 % of its side peak; side at 20 deg over it; locked over its braking peak | 3; 0.8263; **0.75** | 2.7 to 6.5; 0.74 to 0.96; 0.79 to 0.98 | proxy: studded road tyres on ice rigs: VTI 354 (1990); VTI notat 14-1997; Traficom 29/2019 |
| a dry tarmac tyre on ice: slip at its braking peak; braking at slip 0.45 over it | 0.04; **0.9684** | 0.03 to 0.06; 0.47 to 0.9 | proxy: road tyres without studs: Ružinskas; VTI's trailer 2024 and ice rig 1990 |
| a dry tarmac tyre on ice: deg at its side peak; side at 20 deg over it; locked over its braking peak | 4; **0.9432**; 0.9074 | 4 to 5.5; 0.57 to 0.86; 0.42 to 1 | proxy: road tyres without studs: CRREL TR0713; VTI R875; VTI notat 14-1997; VTI 354 (1990); VTI's trailer 2024 |
| a 2012 1.6 engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 28.34; 21.37 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles: motor-idle-map; gears-idle-map; the Tuning School |
| a 2012 1.6 engine: bar at 2500 rpm with 90 kPa in the manifold | 8.2 | 7.8 to 9.3 | proxy: three road engines: EPA's maps |
| a 2012 1.6 engine: bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm | 1.634; 2.523 | 1.6 to 2.6; 2.45 to 2.75 | proxy: road engines of 1975-2000: Patton et al. figs 15-19; Heywood eq 13.6 |
| a 2012 1.6 engine: share of the pistons' work at the crank at full pedal at 2000 rpm; at the most power | 0.8915; 0.7926 | 0.85 to 0.95; 0.7 to 0.8 | proxy: typical road engines: Heywood p. 49 |
| a 2012 1.6 engine: air at the most power over the air idling | 67.99 | 30 to 70 | proxy: road engines: Heywood p. 287 |
| a 2023 1.6 turbo engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 25.36; **17.78** | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles: motor-idle-map; gears-idle-map; the Tuning School |
| a 2023 1.6 turbo engine: share of the fuel's energy on the pistons at 4000 rpm | 0.3993 | 0.32 to 0.4 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 |
| a 2023 1.6 turbo engine: bar in the manifold 1 s after a lift at 4000; 5000 rpm | **1.786**; **1.605** | 1.4 to 1.75; 1.1 to 1.45 | proxy: a C3 R5's log read off plots: feup-2020-citroen-c3-r5-dynamics; another turbo of the class may be of another size |
| a 2023 1.6 turbo engine: torque at 2500 rpm with 50 kPa in the manifold over 100 kPa's | 0.3991 | 0.27 to 0.42 | proxy: two road turbos: EPA's maps |
| a 1978 2.0 engine: bar with the pedal shut at 2500; 4000 rpm | -1.144; -1.802 | -1.23 to -0.73; -2 to -1.7 | proxy: a 1963 V8 on Webers lifting off without a fuel cut: kegelman-2017-revs-database |
| a 1978 2.0 engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 24.5; 21.68 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles: motor-idle-map; gears-idle-map; the Tuning School |
| a 1978 2.0 engine: bar at 2500 rpm with 90 kPa in the manifold | 7.854 | 7.8 to 9.3 | proxy: three road engines: EPA's maps |
| a 1978 2.0 engine: bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm | **1.576**; **2.447** | 1.6 to 2.6; 2.45 to 2.75 | proxy: road engines of 1975-2000: Patton et al. figs 15-19; Heywood eq 13.6 |
| a 1978 2.0 engine: share of the pistons' work at the crank at full pedal at 2000 rpm; at the most power | 0.8898; **0.8077** | 0.85 to 0.95; 0.7 to 0.8 | proxy: typical road engines: Heywood p. 49 |
| a 1978 2.0 engine: air at the most power over the air idling | 67.63 | 30 to 70 | proxy: road engines: Heywood p. 287 |
| a 1993 2.0 turbo engine: kPa in the manifold idling; pulling nothing at 2500 rpm | 25.27; 18.75 | 22.3 to 50; 18.5 to 27.2 | proxy: road engines: EPA's maps; tuners' idles: motor-idle-map; gears-idle-map; the Tuning School |
| a 1993 2.0 turbo engine: share of the fuel's energy on the pistons at 4000 rpm | 0.3852 | 0.32 to 0.4 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 |
| a 1993 2.0 turbo engine: torque at 2500 rpm with 50 kPa in the manifold over 100 kPa's | 0.3903 | 0.27 to 0.42 | proxy: two road turbos: EPA's maps |
| rally-tarmac-dry: braking at slip 0.02; 0.05; 0.1; 0.3 | **0.5905**; 1.142; 1.39; 1.291 | 0.6 to 0.95; 0.92 to 1.3; ?; ? | inferred: crews' braking g by slip in Germany 2019 and Spain 2021-22: harness/rally_wot.py slip; a GT86 on semi-slicks: libxrk-toyota-86-fuji-2025 |
| rally-gravel-hard: braking at slip 0.02; 0.05; 0.1; 0.3 | 0.2879; 0.548; 0.7327; 0.8048 | ?; 0.31 to 0.57; 0.44 to 0.75; 0.64 to 0.9 | inferred: crews' median braking g by slip on five gravel rallies of 2022-23 with 0.04 either way for the channels' delay: ~/rerbr-dev/hunt-analysis/scripts/brake_slip.py |

**Set from**

| Outcome | Ours | Real | Evidence |
| --- | --- | --- | --- |
| a dry tarmac tyre at 30 deg over its side peak | 0.827 | 0.73 to 0.9 | proxy: road Magic Formula sets 0.73-0.83; locked road tyres 0.73-0.82 (TRL PPR496); a rally car's 0.71-0.83 (Croft-White 2006 figs 4.29-4.30); WRC cars in Spain 2021 0.80-0.90 (harness/rally_wot.py sideslip) |
| a dry tarmac tyre at 15 deg over its side peak | 0.9284 | 0.89 to 0.99 | proxy: a racing slick at 14 deg (Richardson 2017); a GT86's track tyres at 13-20 deg (m3rlin45-gt86-track-logs-2025-26); a shaved road radial falls further (SAE 2006-01-0559) |
| a dry tarmac tyre's side grip in the wet over the dry | 0.752 | 0.73 to 0.77 | proxy: a GT86's track tyres in its own logs: m3rlin45-gt86-track-logs-2025-26 |
| a dry tarmac tyre's side grip at 1 kN over 4 kN | 1.127 | 1.06 to 1.14 | proxy: TNO 205/60R15; Continental 225/50R18; the MF 6.1 and MF 5.2 examples |
| a dry tarmac tyre's side grip at 280 kPa over 220 | 0.9886 | 0.91 to 1.033 | proxy: fitted sets of TNO; MF 6.1 and Continental for 50 kPa more, which disagree in sign; racing slicks lose 5-9 %: Avon and Hoosier |
| a gravel tyre's side grip on gravel | 0.9979 | 0.97 to 1.01 | inferred: WRC cars' g in slides at 60-160 km/h in Finland 2021: harness/rally_wot.py sideslip |
| a gravel tyre at 45 deg over its side peak | 1 | 0.96 to 1.06 | inferred: a WRC car at 28-32 deg: Croft-White, Cranfield 2006 |
| damp gravel's side grip over dry | 0.9904 | 0.92 to 1.03 | proxy: tyres of 1933 towed at 15 deg over a sprinkled gravel road: Moyer, HRB Proc. 13 |
| a studded tyre's side grip on packed snow | 0.8834 | 0.69 to 0.98 | inferred: WRC cars' corners in Sweden 2022-23 and the Arctic 2021: ~/rerbr-dev/hunt-analysis/scripts/snow_places.py; harness/rally_wot.py sideslip |
| a studded tyre locked over braking on packed snow | 1 | 0.93 to 1 | proxy: winter tyres on hard packed snow: VTI's trailer; Hjort et al., AVEC'24 |
| a dry tarmac tyre from 2 to 6 kN: power of the load in its side peak; in its cornering stiffness | 0.8744; 0.6157 | 0.68 to 0.94; 0.45 to 0.91 | proxy: road tyres: Goodyear arXiv 2305.18422 figs 9, 15; fitted sets of MF 6.1, TNO and Continental; Milliken RCVD fig 2.9; racing slicks on Avon's drum, 2.9-5.9 kN |
| a dry tarmac tyre: deg at its side peak; slip at its braking peak | 8; 0.1 | 5.6 to 8.5; 0.08 to 0.18 | proxy: fitted sets of road and racing tyres; Milliken RCVD fig 2.9 |
| a dry tarmac tyre from 2 to 6 kN: power of the load in its greatest aligning moment | 1.839 | 1.6 to 1.95 | proxy: fitted sets of TNO; MF 6.1 and Continental, the contact from their MF-Swift |
| a dry tarmac tyre locked over its braking peak at 32; 64; 100 km/h | 0.8076; 0.7408; **0.6845** | 0.73 to 0.82; 0.66 to 0.76; 0.59 to 0.67 | proxy: a road tyre 195/55R15 on a trailer, two asphalts: TRL PPR496 figs 6-9 |
| a dry tarmac tyre locked over its braking peak on wet tarmac at 32; 64; 100 km/h | **0.6898**; **0.5748**; **0.5204** | 0.64 to 0.67; 0.52 to 0.57; 0.49 to 0.52 | proxy: the same under 1 mm of water: TRL PPR496 figs 10-13 |
| a dry tarmac tyre's braking peak at 50 km/h: damp over dry; damp over wet | 0.8067; **1.1** | 0.7 to 0.85; 1 to 1.06 | proxy: new road tyres: Bachmann, Darmstadt 1998; ASTM STP 793 (Liedl & Köhler, Williams & Evans); SWOV R-73-08 |
| a gravel tyre at walking pace on 25 mm of stones: side at 5; 10; 20 deg over its peak | 0.503; 0.7555; 0.9451 | 0.4 to 0.6; 0.65 to 0.85; 0.88 to 0.97 | proxy: an all-terrain road tyre on wet gravel and pea stone: SAE 2010-01-0374 fig 15, 0.05 up for a stiffer rally tyre |
| a gravel tyre at walking pace on 25 mm of stones: deg at 90 % of its side peak | 16.25 | 12 to 22 | proxy: an all-terrain road tyre on wet gravel and pea stone: SAE 2010-01-0374 fig 15; a WRC tyre from 12: Croft-White, Cranfield 2006 |
| a gravel tyre at walking pace on 25 mm of stones: cornering stiffness over the load | 6.62 | 2.8 to 7 | proxy: an all-terrain road tyre: SAE 2010-01-0374 fig 15, 7 for a stiffer rally tyre ours |
| a gravel tyre from 2 to 6 kN: power of the load in its cornering stiffness | 0.616 | 0.47 to 0.81 | inferred: an ATV tyre on 25-50 mm of loose limestone: Krueger, Auburn 2007, fig 3.32 |
| a studded tyre on packed snow: deg at 90 % of its side peak; slip at its braking peak | 8.5; 0.32 | 7 to 9; 0.28 to 0.5 | proxy: road winter tyres: SAE 2010-01-0374 fig 8; VTI's trailer (Baliga & Hiregoudar, Chalmers 2018; Hjort et al., AVEC'24) |
| a studded tyre on packed snow: braking stiffness over the load; braking at slip 0.4 over slip 0.1 | 14.2; 1.208 | 9 to 14.4; 1 to 1.25 | proxy: road winter and studded tyres on VTI's trailer: Svendenius, Lund 2007, table 7.1; Baliga & Hiregoudar, Chalmers 2018 |
| a studded tyre on packed snow: cornering stiffness over the load; side at 17; 30 deg over its peak | 10.51; 1; 1 | 5 to 12; 0.95 to 1; 0.9 to 1 | proxy: road tyres: SAE 2010-01-0374 fig 8; CRREL TR0713 fig 13 |
| a studded tyre on 30 mm of loose snow over packed snow: side; braking | **0.92**; **0.92** | 0.73 to 0.83; 0.55 to 0.7 | proxy: the same road tyres without studs on both snows: CRREL TR0713 |
| locked at 50 km/h over braking at slip 0.15: a gravel tyre on thin gravel; a studded tyre on packed snow | **1.114**; 1.101 | 1.12 to 1.59; 1 to 1.18 | proxy: road cars locked and with ABS: NHTSA DOT HS 808 875; Macnabb, ESV 1998; studded road tyres: Ichihara & Mizoguchi, HRB SR 115 |
| a dry tarmac tyre on ice: cornering; braking stiffness over the load | 5.129; 6.608 | 3.7 to 5.5; 3.6 to 6.7 | proxy: road tyres: CRREL TR0713; Svendenius, Lund 2007, table 7.1 |
| a 2012 1.6 engine: bar with the pedal shut at 2000; 4000 rpm | **-1.636**; **-2.187** | -1.48 to -1.27; -2 to -1.74 | proxy: four road engines with the fuel cut: EPA's maps |
| a 2012 1.6 engine: bar with the pedal shut at 5000 rpm | **-2.571** | -2.4 to -2.16 | proxy: four road engines with the fuel cut: EPA's maps |
| a 2012 1.6 engine: share of the fuel's energy on the pistons at 4000 rpm | 0.419 | 0.32 to 0.42 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 |
| a 2023 1.6 turbo engine: share of the full torque with 0.2; 0.4; 0.6 of the pedal at 5000 rpm | 0.1431; 0.5042; 0.7482 | -0.04 to 0.29; 0.34 to 0.57; 0.51 to 0.94 | inferred: WRC cars' g by pedal over 4000 rpm on 17 rallies of 2017-21 with a shut pedal's pull of 7 %: harness/rally_wot.py pedal |
| a 2023 1.6 turbo engine: bar with the pedal shut at 2000; 4000 rpm | **-1.616**; **-2.063** | -1.48 to -1.27; -2 to -1.74 | proxy: four road engines with the fuel cut: EPA's maps |
| a 2023 1.6 turbo engine: bar with the pedal shut at 5000 rpm | -2.335 | -2.4 to -2.16 | proxy: four road engines with the fuel cut: EPA's maps |
| a 2023 1.6 turbo engine: bar at 2500 rpm with 100 kPa in the manifold | **13.08** | 10 to 13 | inferred: a restricted rally turbo by a balance: a C3 R5's logged boost (feup-2020-citroen-c3-r5-dynamics) and the makers' torque |
| a 2023 1.6 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | 1.328 | 0.54 to 1.98 | simulation: road turbos in GT-Power where they first make boost: chalmers-turbo tables 13 to 17 |
| a 2023 1.6 turbo engine: share of the turbo's speed left 0.5; 1 s after anti-lag is switched off | 0.677; **0.4767** | 0.65 to 0.81; 0.48 to 0.65 | proxy: a C3 R5's log read off plots: feup-2020-citroen-c3-r5-dynamics; another turbo of the class may be of another size |
| a 2023 1.6 turbo engine: s flat out from 3000 rpm for the turbo to go from 43 to 92 % of its speed | **0.7819** | 0.8 to 1.15 | proxy: a C3 R5's log read off plots: feup-2020-citroen-c3-r5-dynamics; another turbo of the class may be of another size |
| a 2023 1.6 turbo engine: C in the exhaust idling; at the most power | 528.8; 923.4 | 296 to 657; 828 to 954 | proxy: road engines: EPA's maps |
| a 2023 1.6 turbo engine: C in the exhaust at 13 bar at 2500 rpm | 724.2 | 684 to 811 | proxy: four road turbos: EPA's maps |
| a 2023 1.6 turbo engine: bar at 1500 rpm with 100 kPa in the manifold | 9.644 | 8.5 to 12 | inferred: a restricted rally turbo by a balance: a C3 R5's logged boost (feup-2020-citroen-c3-r5-dynamics) and the makers' torque |
| a 1978 2.0 engine: share of the fuel's energy on the pistons at 4000 rpm | 0.414 | 0.32 to 0.42 | proxy: road engines: EPA's maps; the fuel-air cycle at most: Heywood fig 5-9 |
| a 1993 2.0 turbo engine: bar with the pedal shut at 2000; 4000 rpm | **-1.589**; **-2.054** | -1.48 to -1.27; -2 to -1.74 | proxy: four road engines with the fuel cut: EPA's maps |
| a 1993 2.0 turbo engine: bar with the pedal shut at 5000 rpm | -2.336 | -2.4 to -2.16 | proxy: four road engines with the fuel cut: EPA's maps |
| a 1993 2.0 turbo engine: bar at 2500 rpm with 100 kPa in the manifold | 12.49 | 10 to 13 | inferred: a restricted rally turbo by a balance: a C3 R5's logged boost (feup-2020-citroen-c3-r5-dynamics) and the makers' torque |
| a 1993 2.0 turbo engine: s from 5 bar to 90 % of the full torque at 3000 rpm | 1.947 | 0.54 to 1.98 | simulation: road turbos in GT-Power where they first make boost: chalmers-turbo tables 13 to 17 |
| a 1993 2.0 turbo engine: C in the exhaust idling; at the most power | 520.5; 912.7 | 296 to 657; 828 to 954 | proxy: road engines: EPA's maps |
| a 1993 2.0 turbo engine: C in the exhaust at 13 bar at 2500 rpm | 728.6 | 684 to 811 | proxy: four road turbos: EPA's maps |
| a 1993 2.0 turbo engine: bar at 1500 rpm with 100 kPa in the manifold | 9.723 | 8.5 to 12 | inferred: a restricted rally turbo by a balance: a C3 R5's logged boost (feup-2020-citroen-c3-r5-dynamics) and the makers' torque |
| rally-snow: braking at slip 0.02; 0.05; 0.1; 0.3 | 0.2632; 0.5147; 0.6692; 0.8085 | ?; 0.45 to 0.56; 0.58 to 0.68; 0.73 to 0.81 | inferred: crews' median braking g by slip in Sweden 2022-23 with 0.04 either way for the channels' delay: ~/rerbr-dev/hunt-analysis/scripts/brake_slip.py |
| the Golf rolling from 60 km/h on tarmac; gravel; snow: resistance over its weight | 0.0127; 0.0206; 0.0172 | 0.009 to 0.017; 0.017 to 0.028; 0.01 to 0.03 | proxy: road cars on Swedish roads: VTI 748A; CRREL TR-10-11's free wheels on rally gravel; both with 24 to 40 N of the car's transmission and bearings (TNO 2016 and VTI); VTI 971A and CRREL 95-7 on packed snow, where the range is ours |
<!-- outcomes:end -->

## Misses no row holds

What the replays of real drives show and a locked outcome cannot. The car is a GT86 on track tyres, on dry tarmac
([the logs and what they can say](../harness/gt86_replay.py)); its scores are kept in
[data/gt86-replay.csv](../data/gt86-replay.csv) and `./dev gt86` fails when one gets worse.

| What | Ours | The real car | What is known of the cause |
| --- | --- | --- | --- |
| Yaw rate from the driver's steering, days not fitted on | 14.0 % off outside slides, 45.4 % in them | | Boosted trees on the same inputs still miss by 10.8 %, so about a third can be won. In slides nobody catches our car |
| The same within a second of being let go from the real yaw rate | 10.3 % off, where a car exactly right would be 6.5 to 8 | | Over 0.8 g on the throttle ours turns 5 to 8 % too little on both sets of seven days. When the throttle opens there, the real car has 316 (standard error 69) and 140 (62) N m more turning moment than ours a second later, on the two sets. Not the differential or the driven wheels' slips, the driver's hands, the inner rear wheel's load, the load transfer, the prop shaft (the same in right and left turns), nor the chassis's give at published sizes. Two race cars with a measured sideslip show none on average, too widely spread to clear the physics. Open |
| Front side force over load at 3-5, 5-7 and 7-9° | 1.10, 1.25, 1.31 | 1.03, 1.15, 1.17 | Its track tyre may grip less than our rally tyre, at both ends alike |
| Rear side force over load at 3-5 and 5-7° | 1.18, 1.33 | 1.07, 1.15 | More than the front's surplus, but that is mostly how the moments are picked: our own car put in as the real one reads so too. Compare the axles by the next row |
| Front and rear side force over load at 1.0-1.2 g, the same moments | 1.19, 1.14 | 1.10, 1.04 | Both axles alike: a track tyre with about 0.9 of our rally tyre's side grip on these roads. The rear's surplus is 0.02 less than the front's on one set of seven days and 0.03 more on the other |
| The same while countersteering, front and rear | 0.97, 1.19 | 0.85, 1.01 | The force is 29 and 28 % off. Sideslip is known in 30 of 115 slides |
| Side force over load gained with over 30 bar of brake at the same side acceleration, front and rear | 0.02, 0.19 | -0.03, 0.10 | Most of ours over the real car's on the brakes is there without them too. Put right with the real wheels' forces, the real front gains -0.04 and the rear 0.10 to 0.12, whatever unit brakes our car. Open for the rest: the GPS's delay, 0.03 at each axle for 8 ms more on the brakes than off them, and our tyre's side force under half braking, at the top of the published sets |
| Extra steering at 0.6 g | 3.5° of wheel on rigid mounts | 7.2° | Bushes give. [Two other cars](../harness/revs_replay.py) disagree on how much, so compliance stays experimental |
| Slowing after a lift in 3rd and 4th, 58-145 km/h | 20 and 18 % less | | The engine's own drag, next row. An A052's rolling resistance is of our tyre's class (`mytyres-yokohama-a052-eu-label`), and EPA's coast-down of a stock BRZ asks for 8-67 N more than ours, about a fifth of it. The logs hold no roll out of gear longer than 1 s |
| Pull under 15 % of the pedal on straights with the plate on the car's own pedal map (`libxrk-toyota-86-fuji-2025`; the check drives the plate by the pedal) | 35 to 47 N·m more | | From 25 % up there is no fault. The manifold's pressure comes right from 20 % up and not below. Guess: this engine moves its cams with the load, ours does not. One session's map |
| Crank drag with the pedal shut at 3000, 4000, 5000 and 6000 rpm (`m3rlin45-gt86-track-logs-2025-26`, 464 s in 68 sessions) | 35, 40, 46, 52 N·m | 40, 44, 49, 62; a second engine 41, 42, 52, 58 | The gears' loss is in both. Track tyres that roll 0.008 harder than the road car's would take 5-6 N·m off. `FALLBACK_BRAKE_COEFFICIENT` 0.25 would have to be about 0.28-0.30 at 6000 |
| Tread surface after five minutes | 35 °C | 72-76 °C | The road takes the skin's heat too easily. Nothing reads the skin, and the [paths tried](../harness/gt86_trials.py) cost yaw |

What holds there: the rear axle's cornering stiffness, the split of the drive between the rear wheels (within 1 point of slip)
and the side force lost to moderate braking or power in a turn (within 0.05).

Other cars, held against a single real reading each:

| What | Ours | The real thing | What is known of the cause |
| --- | --- | --- | --- |
| Resistance out of gear at 20 m/s without the part that grows with v², over the weight; and what of it the tyres do not take, their share put at 0.0090 of the weight (road cars of 2012-14, `epa-2012-test-car-list-road-load`, `epa-2013-2014-test-car-list-road-load`) | 0.0125-0.0154; 33-38 N with two driven wheels, 40-43 with four | 0.0113; 32 N front, 0.0120; 58 rear, 0.0134; 90 four-wheel drive | The real cars weigh 1600-2000 kg, so over the weight ours come out high. 0.0005 more or less for their tyres moves the rest by 8-11 N. Ours have no drag in a transfer case or a propeller shaft and one size of final drive |
| Slip of a World Rally Car's wheels on gravel straights with the brake pedal at 40-70 % and over 70 %, Finland 2021 ([rally_replay.py](../harness/rally_replay.py)) | 4.6 and 10.7 % | 8.0 and 19.8 % | On 13 more rallies of 2021-23 the crews slip 1.6 to 2.5 times ours at the same braking. Most of it is each rally's grip level, 0.70 to 0.86 of our 15 mm gravel's where it is left free; the tyre's stiffness is then right within 15 %. Depth, grip and stiffness cannot be told apart by slip alone |
| The same on packed snow, Sweden 2022 and 2023 | 7.7 and 13.8 %, 6.4 and 13.1 % | 14.2 and 22.9 %, 13.1 and 27.3 % | The grip level again, the upper half of the crews' by the owner's decision: at 0.84 of it our stiffness fits Sweden 2022 |
| World Rally Cars off the pedal in third to sixth over 60 km/h, 2018-21 (`harness/rally_wot.py lift`, 1119 windows on eight tarmac rallies) | 0.085 g, the i20 Coupe WRC | 0.092 g | The engine's drag, and aero that is one car's |
| Share of a full pull at a held linkage, a throttle per cylinder ([runner_check.py](../harness/runner_check.py)) | Corvette Grand Sport .81 at 45-60 % open and .93 at 60-80; Ferrari 250 LM .33 at 12-20 | .69 and .83; .20 | How the shafts follow the linkage is a guess |
| Rear slip in trail braking on gravel, Group A Impreza (`velenis-2007-med`, fig. 3) | 8° | 42° | Ours brakes at 0.38 g, the paper's near 0.5; its friction and control scales are not stated. Brakes 1.5-2 times stronger give 20-32°, a pull of the handbrake 44°, no chassis number more than 3.4° |
| Lancia 037 from 70 km/h in fifth over 300 m, full pedal ([chassis 316's test](https://www.lanciarally037.com/corsaprova.htm)) | 9.27 s, 160.2 km/h at 1129 kg | 9.5 s, 161.2 km/h | Crew and gearing of the test car are not known; the sheet's power curve is where ours comes from |
| A World Rally Car's idle on a stage (telemetry 2017-21) | 1200 rpm, the i20's file | 2250-2750, the Fords 1750-2000 | Probably a stage mode of its own. It keeps braked wheels turning |
| A five-link front axle on a rig, pushed 1 kN back at the ground: hub movement along the car (Knapczyk & Maniowski 2010, Fig. 5b) | 0.7 mm forward with the spring held, 1.0 mm back with it free | 3 to 4 mm back | Not known: how the rig held the wheel is not stated. Bush rates and points are the paper's, read by eye ([`benchmarks.rs`](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs)) |
| The rear axle of the published Golf in roll | 0.08° of steer out of the turn per degree at rest, the roll centre 31 mm up | Roll centres of 100 to 150 mm are usual, and a beam open downwards steers in by 0.11° (`wu-li-jing-2019-torsion-beam-kc`) | The height of the car's shear centre, 50 mm under the bushes, is a guess of its file. 15 to 55 mm over them gives those roll centres, and 0.10 to 0.20° into the turn. Which way [the one measured axle](../crates/rerbr-car-physics/src/kinematics.rs) steers, its paper does not say. Bushes that give and turn the outer wheel out (patent EP1541393B1) are not modelled |
| Spin of a car rolling at 72 km/h | 560 to 740 °/s (`roll_runs`) | plateaus of 400 °/s and more (`rose-beauchamp-2009-variable-deceleration-rollover`) | Not known. The slowing is right: 0.39 g on gravel and 0.44 g on tarmac against the 0.33 to 0.57 g of `arndt-2011-rollover-drag-factors` |

## What would settle it

The open points of the physics, in one place: the ones that matter most in a drive first. Guessed numbers are ranked in
[data/physics-guesses.csv](../data/physics-guesses.csv). A car's own open values are in rerbr-cars, in its `sources.md`.

| Open | What is missing | What would settle it |
| --- | --- | --- |
| The rally tyre on tarmac | Any force curve of one. Its level comes from telemetry, its shape from road and track tyres. Its aligning moment and what leaning does are weaker than racing slicks' | Side and braking force, aligning moment and lean on a rig at 2-6 kN |
| The rally tyre on gravel | The same, and a locked wheel at speed. Telemetry mixes grip with how much of it the crew used; the whole car stands 2-3 % under the band stage times give | A rally tyre braked and steered on a known layer at stage speed. Closest known: Harned et al., SAE 690214, a road tyre |
| Studs on ice | The grip of 0.77 is inferred. VTI's law for road studs (`vti-rosengren-1974-dubbar`) put on a rally stud gives 0.47-0.78 by three routes, 0.63 in the middle | A 7 mm stud's force on ice. Rantonen, Tuononen & Sainio 2012 may have it, behind a login |
| Fresh, wet and loose snow | The snow calibration is packed snow. 30 mm loose on top takes 8 % from our studded tyre and 17-45 % from road tyres without studs (`crrel-2007-lateral-tire-winter`): whether studs reach through is not known | A studded tyre's stops on the three |
| A tyre without studs sliding on ice | Ours keeps nearly all its grip, road tyres lose 10-50 % | |
| Braking and turning at once | Only the crews' whole g, a lower bound. On gravel the [law](../crates/rerbr-tyre-model/src/loose.rs) shares the braking force as Sato & Tajiri's tyre does, within 0.02 at slip 0.2 and that tyre's own levels. The braked miss in the table above is the levels': at 2.6 kN our rally tyre grips 1.23 times harder sideways than braking, theirs 1.06 times harder braking. Driving, it is within 0.04 at slip 0.2 only with their force already past its peak (0.42 to 0.39), a fall ours does not have, and 0.1 off at slip 0.1 and 5°. The trail-braking paper (Velenis, Tsiotras & Lu, MED 2007) states neither its friction nor its control scales | One rally car's logged brake pressures, steering and sideslip on a known road |
| The body of a rally car | Any inertia or roll gradient. The centre of gravity (208 R2, 0.51 m), a damper, a camber curve and a wind tunnel sheet are single readings of different cars | One car weighed, swung and logged at its dampers over a stage |
| Understeer | The Golf's gradient is 0.85° per g and the bicycle model's 0.51; with speed, roll steer and aligning moments in it, 8 % of the yaw gain stays unexplained. Of the axles' bump and roll steer only a twist beam's was held against a measured one | The same car on a steady circle |
| Turning on power near the limit | Why the real GT86 turns in more than ours once the throttle is open ([the miss above](#misses-no-row-holds)). Its logs give no more: what is left is near their own error | A third car's logs with a measured sideslip and its pedal; that GT86's ride height and a pull and bump-steer test of its rear axle; a semi-slick's combined slip at 1.5-5 kN |
| The pedal at part throttle | The real pedal and spark maps, and the torque just after a lift | Pedal, plate, pressure, spark and torque together through a lift and pickup |
| Part pedal of imported turbos | R5 and World Rally Cars are probably too strong. At 30 % pedal and 4000 rpm the C3 R5's import gives 226 N·m and our Fabia R5 147, by the throttle: 2070 mm² read from `InletPipeArea_NGP` against 1385 (row below). At 2000 rpm the turbine decides. The file's 336 N·m there, without a source, pushes the nozzle down to the limit the fit sets for the pressure before the turbine, `DRIVE_RATIO_MAX`, as on 26 of 66 turbos: 168 mm² for 380 on the Fabia. Its shaft takes 0.42 s from 43 to 92 % of its speed where the real car's log shows 0.8-1.15, the Fabia's 0.80 | A Rally2 car's throttle bore, then its torque or boost from 2000 rpm or its turbine wheel |
| A rally turbo under 2500 rpm | No torque or boost of one is public. The nearest engine is a road 1.6 (`sae-2018-1423`, fig. 23): 8, 12.5, 16-17 and 20 bar at full load at 1000, 1250, 1500 and 1750 rpm | A dyno sheet or a log with boost from 1000 rpm |
| Fuel coming back over 2 % pedal | One step of 46 N·m on the Sierra and 30 on the Saxo, not measured on any car | Torque or acceleration as the pedal leaves its stop |
| A turbo's exhaust at little flow | EPA's road engines read 270 to 900 °C there, so the flow alone does not set it. A C3 R5 with its anti-lag off and the pedal shut stays at about 815 °C for 9 s (`feup-2020-citroen-c3-r5-dynamics`, figs. 42 and 47), ours idles at 520: a slow probe, a hot manifold or late spark may explain it. The boost after a long lift hangs on it | A rally engine's exhaust temperature, spark and flow through a lift without anti-lag |
| Turbos of the 1980s | The charge cooler (0.7) and the rotor follow the modern rule | A log with charge temperature and boost through a lift |
| Viscous couplings | The curve has no temperature and no hump, which real ones have (`mdpi-2021-viscous-coupling`, `vw-kern-visco-kupplung`) | A rally coupling's torque over speed difference and heat |
| Active centres | Maps are guesses. The one known capacity is Mitsubishi's, 2000 N·m (`sawase-2001-active-centre-differential-mmtr13`). Simulated on gravel, three limited-slip differentials are quickest through a corner and fishtail out of it; an open centre costs 0.1 s in 3.1 and comes out straight (`croft-white-2006-cranfield`, table 5.1) | A car's centre map with its clutch's capacity |
| `AWD_LOSS` 0.17 | The driveline itself takes 14-17 %, median 14.5: that is the [wheel power behind it](../crates/rerbr-car-physics/src/defaults.rs) in sea level's air. 0.17 is what the cars had at the 50-540 m they were driven at. Our air thins with a stage's height too, but no stage says how high it lies and most stand near zero, so there 0.17 gives the power of those rallies and 0.145 would give 3 % more | The owner, or crank and wheel torque measured together |
| Brakes on a mixed stage | The Lancer Evo II's files give 2581 and 549 N·m on tarmac, 1438 and 510 on gravel. With the tarmac's, the inside wheels lock on gravel from 0.75 pedal and the car stops turning | The owner: which variant a mixed stage takes |
| Aero of a rally car | Public are a 20 % model of a World Rally Car ([aero.rs](../crates/rerbr-car-physics/src/aero.rs)) and one sheet of a Lancia 037 prototype, Cx 0.558 without its frontal area (`wrcwings-2024-lancia-037-pininfarina-tunnel`). Ours does not change with yaw, pitch or ride height | A coast-down and axle loads over speed |
| The front end of imported Rally2 cars | Three run onto both front extension stops on gravel: the Fiesta in a held turn from about 0.73 g, the i20 N and Fabia RS near the limit, about 0.84 g. The side force lifts the body there, up to 72 mm on the Fiesta at 80 km/h and 11 on an R5: the Rally2s' front lower arms fall 20 to 24°, the R5s' 12 to 13°. The makers' books differ from the packs: the [i20 N's](https://hyundairacingparts.com/wp-content/uploads/2026/01/User-Manual-v4-v2-i20n-Rally2.pdf) front springs carry 3446 N at rest (3865 imported) and its camber arm is 376 mm (410), the Fiesta's front helper is 4 N/mm (`scribd-ford-fiesta-rally2-mk2-parts-manual`; every pack has 75 % of the main spring) | Front wheel spacing, camber and toe at ride height and 20 mm either side |
| A long lift in a Rally2 car | No coast is among the held WRC recordings. In third from 92 km/h the imports lose 11.6-12.4 km/h in 3 s on gravel, on NGP 13.8 | A logged lift of an R5 or Rally2 car |
| A lift on snow | The imports lose yaw where they gain it on NGP; with 60 N m of preload at the front and rear they gain it on both | A rally car's yaw through a lift on snow |
| `InletPipeArea_NGP`, taken as the throttle's area | What the key measures: 2070 mm² on the R5 packs, 1740 on the Rally2s | A Rally2 car's throttle bore |
| Heat on gravel | How the friction heat splits between rubber and stones. Ours follows the surface, not the layer's depth, so 9 mm of firm gravel has no temperature in its grip | Tread temperatures and force on a shallow layer |
| Wear | What a worn rally tyre grips, and one compound's wear beside another's. How fast a front-drive car wears its fronts under a person's foot | The same tyre new and after stages |
| Pressure and tread depth | 2 % less peak per 10 % of pressure over the best and water cleared by groove depth (8 mm for every tyre here) have one source each | Hot pressure sweeps at one load; wet stops by depth |
| Rolling resistance on loose ground | No term with speed, and snow's value is a guess | A rally car's coast from stage speed |
| Road position | On gravel the first car loses 1.0 % of the time, the second 0.8, the third 0.6, the seventh none; on Sweden's second pass the first loses 1.9 %; tarmac's first passes gain 0.6 % (Rally1 2022-26, `wrc-stage-times-start-order`). Our driving has none | The owner: whether a drive should have it |
| The road's own shape | A rally stage's profile at the wheel's scale. Playground's washboard is 25 mm at 2 m, measured corrugation 17 mm at 0.8-0.9 m (`paige-green-1989-gravel-wearing-course`) | A profile of a stage's gravel; the washboard is rerbr-tracks' |
| Height above the sea | No stage states it, so a high rally (up to 30 % less air) has the air of its own heights only | A height for each stage |
| Breaking parts | How often a rally car's arms, mounts and shafts break, and any crash data of one | Component load tests, instrumented crashes |

Numbers the held sources do not bear out. The comment beside each names them. Nothing changes without the owner:

| Number | Ours | Evidence | What speaks for ours |
| --- | --- | --- | --- |
| `DOWNSHIFT_OF_PEAK`, automatic gears | 0.6 | 0.9 | Works drivers, mostly braking; more shifts for a player |
| `STALL_SPEED_FRACTION`, of the idle | 0.4 | 0.25 | A 10 Hz log hides the lowest speeds; anti-stall software; no carburettor engine measured |
| `T_EM_MAX`, anti-lag's hottest exhaust | 1150 °C | 990 °C | A probe reads under the gas's peaks; a thesis has 1100 |
| `OIL_COOLER_CONDUCTANCE` | 1 | 0.5 | `OIL_SHARE` may be the wrong one instead |
| `STARTER_TORQUE_FRACTION` | 0.4 | 0.2 | It is right for small engines, and no share gives the real time without compression strokes |
| `INNER_OVER_OUTER`, a brake disc's ring | 0.65 | 0.69 | Inside the makers' 0.65-0.73, and the pad's radius goes with it |
| `GROOVE_SHARE`, void of the tread | 0.17 | 0.31 tarmac, 0.39 gravel | It moves the tread by 1-2 °C and the grip by 0.3 % |
| `DISPLACEMENT_DRAG` and `DRAG_FROM`, water's drag | 0.75 from 0.5-1.5 mm | 1.2 from 0-0.2 mm | About 25 N a wheel at 1 mm |
| `RUT` on tarmac, only in the wet | 4 mm | 7-10 mm | A UK rally road's scan has 4.5, a German road 1.0 |

Numbers that came from NGP, with no published replacement found:

- The world's friction of every material (dry tarmac 1.30 static, 1.04 kinetic). The tyres' levels sit on top of it and are
  set so that the grip at the wheel fits [published ranges](../data/tyre-ranges.csv).
- How the grip on loose ground falls with load, up to 1.5 times the reference load, in `data/tyres/rally-gravel-*.json` and
  `rally-snow.json`.
- The peak force's load exponents 0.87 and 0.93 and the tyre types' factors per surface class, partly.
- What cars from NGP packs weigh and measure: mass, inertia, geometry, springs, dampers, brakes, ratios, differentials.
