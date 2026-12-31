# Physics decision register

[Player guide and current version](../docs/experimental-physics.md#recent-changes) ·
[Engineering reference](../docs/physical-reference.md) · [Protected outcomes](#protected-outcomes)

This register explains why the active model behaves as it does. Dates and versions identify the
decision or its last review. The [evidence notebook](physical-realism.md#evidence-kinds) distinguishes
measurements, proxies, inference, fits and guesses. An owner choice can use any of them.
The [way of working](../docs/development.md#working-on-the-physics) applies when revising a decision.

[Profiles](#profiles-and-records) · [Tyres](#catalogue-and-condition) · [Tarmac](#tarmac) ·
[Loose ground](#gravel-snow-and-ice) · [Road](#road-and-water) · [Chassis](#chassis-and-controls) ·
[Power](#power-and-air) · [Damage](#contacts-and-damage)

## Profiles and records

| Choice | Why and evidence | What could change it |
| --- | --- | --- |
| Freeze NGP 7.4.778. Keep new forces in Physical. Owner, 2026-12-22 | [Recorded drives](verification.md#original-recorded-drive) test reproduction of the original. Improving NGP's grip would invalidate that comparison. | A mismatch needs a recorded case and a port review. A better physical measurement belongs in Physical. |
| Separate gameplay from the frozen simulation. Owner, 2026-12-24 | [Named gameplay decisions](status.md#decisions) allow fixes such as timing while preserving the original reference at `ngp-frozen`. | Document the affected mode and add a behavioural check when the gameplay rule changes. |
| Separate records by physics and tyre set. Owner, 2026-12-26 | [Versioning](../crates/rbr-recording/src/physics.rs) retains times within a major/minor line. Replays resimulate inputs and therefore require an exact version. | If performances cease to be comparable, review the records line. Retest old replay rejection whenever version rules change. |

## Catalogue and condition

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Size one catalogue to the car. Owner, 2026-12-10 and 16 | A tyre grips the same on every car, and the car supplies dimensions, pressure and wheel loads. A tyre's grip and stiffness then follow its size by [ETRTO's load law](../crates/rerbr-tyre-model/src/catalogue.rs). Left out: NGP's tuning factor per car, a competition load factor and a rule for width on loose ground, none with data behind it. | Same-compound tests across widths, rims and loads |
| Offer Pro and Classic to any car. Owner, 2026-12-26 | Each Classic tyre is its Pro one with a [share of the grip](../data/tyres/SOURCES.md#the-classic-set), a softer carcass and a gentler fall. No tyre of the period has a published grip test. [Paired rig tests](../crates/rerbr-car-physics/tests/tyre_ranges.rs) hold the shares. A car names its set by hand, because a class can keep an old car on current tyres. On Pro tyres three tall narrow cars of 102 tip over on flat tarmac by grip alone, the Escort Mk II Grp4 and the Trabant P 800 RS at 1.27 g and the Wartburg 353 at 1.18. On Classic none does. | Period tyre curves, above all for gravel and ice |
| Two dry tarmac compounds, one full wet, no damp tyre. Owner, 2026-12-13 | Rallies run a softer and a harder dry tyre and one full wet, and the wet data are of those. The medium is Pirelli's RA7 and the soft its RA9. The RA5, whole from 70 °C, never wins here, where a hot tarmac stage takes the tread to 87 °C. The RA7+ wins or ties everywhere, which would leave no choice. | Measured grip of two compounds on one road |
| Keep peak grip independent of inflation pressure | Three published sets disagree on the sign and Goodyear finds no trend (arXiv 2305.18422). [Pressure](../crates/rerbr-tyre-model/src/pressure.rs) moves stiffness and the patch, which can still move a measured peak. | Hot pressure sweeps at fixed load, wear and temperature |
| Set gauge pressure at departure, after the warmers. Owner, 2026-12-30 | A GT86's logged pressures are followed better from a measured fill (`harness/gt86_pressure.py`). The carcass's temperature stands for the gas. A guessed running temperature shifts the start and how often the rim strikes. | Rally runs with starting fill, gas temperature, hot pressure and impacts |
| Offer a cold start and 35 °C only. Owner, 2026-12-30 | Article 13.1.3 of the FIA's 2026 WRC and regional rules limits heating of tyre and rim to 35 °C. It holds in every mode, the school too. [Warmers](../crates/rbr-launcher/src/settings/tyres.rs) never cool a tyre below ambient. | Different starting rules, or carcass temperatures measured at a stage start |
| Soft and wet tyres wear faster. Owner, 2026-12-24 | New, the soft gravel tyre grips like the hard one in the dry, so wear is the cost of choosing it. The factor of 1.5 and the wear above the window are [guesses](../data/tyres/SOURCES.md#tyre-wear). | Paired compound runs with work, temperature and tread depth over several stages |
| Temperature moves grip and leaves the stiffness alone | The one published figure, -0.45 % per °C, is a passenger tyre's. It would make a cold hard compound 1.9 times as stiff. | A rally tyre's cornering stiffness, cold and warm |

## Tarmac

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Keep about 83 % of the side peak at 30° and start the fall late. Owner, 2026-12-27 and 28 | [Measured rolling tyres](../data/tyres/SOURCES.md#stiffness-and-slide) keep 0.73 to 0.90 at 30°, WRC crews 0.80 to 0.83 at 30 to 40°. 0.83 is the upper end. A GT86's rear axle, the only one read on a car, keeps 0.97 at 10 to 20°. The fall follows the slip angle, because side force past 4° does not change from 10 to 121 km/h (SAE 760029). Against it: a bias tyre at 1.0 at 30° (`bergman-1977-trr621`). A wheel locked in the dry then keeps 0.02 more than TRL's band at 100 km/h. | Rolling rally-tyre sweeps beyond the peak |
| Side grip of the dry tyres in rain is three quarters of the dry. Owner, 2026-12-28 | A GT86's logs give 0.77 falling to 0.73 with speed. More grip would take a tyre slid fully sideways under 0.60 of its wet peak, where a bias tyre keeps 0.67 (`bergman-1977-trr621`). | A rally tyre's wet peak and its locked force at the same speeds |
| The wet pattern loses less with speed. Owner, 2026-12-13 | In Spain's rain of 2018 crews on full wets held their grip to 140 km/h and the others lost 10 % from 69 to 138 km/h. A wider gap between the two comes nearer to Spain's fast corners and widens the miss at 69 km/h. One factor for the whole wet curve would change sliding and braking too. | One road, three patterns, several speeds and water depths |
| Full wets gain 7.5 % of adhesion on a damp road | A guess, on both axes, fading out toward dry and saturated. Without it a full wet corners at 0.96 and brakes at 0.93 of its saturated peak on damp tarmac at 50 km/h, where road tyres are level: 1.00 to 1.01 sideways at 50 to 60 km/h (SWOV R-73-08; ASTM STP 793) and 0.99 to 1.03 in braking at 50 to 100 (SWOV R-73-08, 7 mm of tread). Sliding stays, because those tests measure the peak. It leaves the full wet at 0.91 of its dry braking on damp, over the road tyres' 0.70 to 0.85, and 1.042 of a dry tyre in the same rain at 69 km/h, over Spain's 0.99 to 1.03. ([rig](../data/tyre-damp.csv), [maps](../data/tyre-rain.csv)) | The same rally tyre at a constant temperature and several water depths |
| Leave the dry tyres' damp grip and the gravel tables where they are | On Spain's drying road of 2018, 4 % more grip on damp removes one of eleven corners above the model and widens the braking miss (damp over wet 1.14, road tyres 1.00 to 1.06). A search over 2,401 changes to the wet, damp and gravel side rows found none that met every check. The wet gravel excess at Puhoi goes away on the [surveyed inward slope](../harness/tyre_bank.py). | Crossfall, water and surface measured on the driven line |
| Limit the gain as a wheel unloads. Owner, 2026-12-29 | The power law of the heavy wheel runs away below its fit. [Four road sets](../crates/rerbr-tyre-model/src/brush.rs) support a straight line there. | Rally tyres at low load |

[Inspect the load calculation and separate tyre from chassis](../docs/physical-reference.md#tyre-and-road).

## Gravel, snow and ice

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Set loose levels from rally telemetry. Owner, 2026-11-08 to 13 | Whole-car force in Finland 2021's slides and saturated braking (`harness/rally_wot.py`). Road tyres on loose stone read 0.55 to 0.77, far under what crews hold, and give the curve's shape only. Finland is the grippiest of six rallies, the others 5 to 14 % lower. [The depth law](../crates/rerbr-tyre-model/src/grip.rs) puts the loosest gravel 7 % under the firm one. | A rally tyre on a rig with controlled material, depth and speed |
| Let gravel force rise to a plateau | [Croft-White's](../crates/rerbr-tyre-model/src/loose.rs) WRC telemetry has no fall to 32°. Tried and left: a peak and fall, by 12 to 20 % over 20 to 45°, which damps a slide less; the brush's own stiffness under the same curve; one shear length for both axes; a force that leans along the wheel as NGP's does, for which no gravel data exists. | Sweeps at stage speed, several loads and past 32° |
| Hold the force from sweeping gravel aside above 8 m/s | NGP's grows with the square of the speed, and slides then gain grip with angle. Crews' whole g is level from 15 to 40° of sideslip (`harness/rally_wot.py sideslip`). The hold is a calibration. | A side force measured on gravel at 10 to 20 m/s |
| Extra braking on gravel only near lock | A ridge builds ahead of a locked tyre (NHTSA DOT HS 808 875). Tried and left: a ridge from full sliding, which holds the wheels at half slip under a full pedal, and one that builds over the sliding distance. A large turning force of its own would contradict the [locked wheel's side force](../crates/rerbr-tyre-model/src/loose.rs) on pea stone. | Braking and steering together on one loose layer |
| Damp gravel grips like dry. Owner, 2026-11-09 | The one road measured both ways holds as much sprinkled (`moyer-1933-hrb13`). Thoroughly wet gravel keeps 0.76 to 0.90. | Controlled moisture and compaction sweeps |
| Tread temperature acts on the rubber's share alone | On loose ground the shear plane lies in the soil, and a warm tread cannot raise a soil's strength. How much of a thin layer's contact is rubber is not known. | Force and heat measured on shallow loose layers |
| Studded snow grip from the upper half of the crews. Owner, 2026-12-27 | Crews at their limit are the upper half: Sweden 2022 and 2023 (`~/rerbr-dev/hunt-analysis/scripts/snow_places.py`). More would brake past the top tenth. No ridge ahead of a locked wheel on packed snow, which holds 0.93 to 1.00 of its peak (`ichihara-mizoguchi-1970`). | Braking and cornering on snow of known base and state |
| Loose grip does not change with speed | On snow a level 0.001 lower for each km/h under 145 was tried and left. Crews do brake harder at speed, but they press harder too, and their whole g in a slide stays level. Open: with the pedal at 97 % or more they still gain 13 % on snow, 19 on gravel and 5 on tarmac from 60-90 to 120-165 km/h, where our car gains 9 to 10. | Braking at a known pedal and several speeds on one loose road |
| Build snow's braking in [two stages](../crates/rerbr-tyre-model/src/loose.rs) | One patch reaches its peak at 13 % of slip, where measured tyres and the crews are still rising. | A studded rally tyre on snow by slip |
| Studs add their own force on ice | Scaling rubber alone misses it. [Stud forces and lap times](../data/tyres/SOURCES.md#grip) leave a wide interval. | Stud count, protrusion and ice temperature with matched stops |

## Road and water

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| A wheel on two materials is two tyres side by side | Each takes its share of the load on its own ground alone. One dominant material or one averaged friction puts some mixes over the better ground or under the worse. That the shares add is ours. | A tyre measured across an edge at known load |
| Spread roughness across wavelengths. Owner, 2026-12-27 | One repeated wavelength hums at a fixed pitch. [Road spectra](../crates/rbr-world/src/bumps.rs) give a range of lengths, smoothed over the patch. Gravel's height is scaled to 0.6. | Rally road profiles and wheel loads at speed |
| Share one water map with the renderer | [Water](water.md) keeps wetness apart from puddle depth. Displaced water slows the car. The wheel behind meets less of it, by a share that is a guess. | Tandem wheel tests with measured depth, drag and lift |
| Roads of one surface differ little, as the game has them | Its clean, sprinkled and covered tarmac span 5 % of grip and its gravels 4 %. What crews corner at differs by 12 % either way between rallies: 1.17 to 1.49 g on tarmac (the fastest tenth of the corners at 60 to 80 km/h), 0.73 to 0.96 on gravel (the fastest quarter). Not all of that is grip: crews brake in Germany as they do in Spain. | One tyre's grip measured on several rally roads |
| Leave "Sprinkled" and "Covered" tarmac near clean tarmac | The game's hold 0.95 to 0.98 of clean, real loose layers on tarmac 0.35 to 0.60. A stage may use them for its whole road. | A survey of the stages that use them, and the owner |

## Chassis and controls

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Build linkage geometry and allow car-specific setup ranges. 0.1.23 onward | [Setup effects](physical-setup.md) and [validation](physical-car-validation.md) distinguish wheel rate, spring rate and linkage travel. Class defaults can misrepresent a specific axle. | Measured motion ratios, alignment through travel or damper curves |
| Hold the first lower joint's height while steering a [multilink](physical-car.md#multilink). | Holding the hub height would suppress steering jacking. The [Audi study](physical-car-validation.md#published-five-link-suspensions) puts the spring on link one. Equating constant outer joint height to constant spring length remains a guess. | Spring attachment points or measured wheel lift through lock at fixed spring length |
| Keep suspension compliance experimental and require axle data. | [Wishbone checks](physical-car-validation.md#suspension-bushing-trial) need coupled pivots. A universal steering loss hides load paths. The [GT86 tests](gt86-replay.md#steering-and-rear-toe) favour different modes by corner type and cannot identify individual bush rates. Five-link recession remains unresolved. | Matched wheel loads, hub motion, toe and camber at known spring and rack constraints, plus rate-dependent measurements |
| Keep pack brake torques and bias. 0.1.21 | [Homologated dimensions](physical-realism.md#brakes) support the hardware. Raising torque to match one gravel turn would also move lockup and heat. Pad fade at extreme temperature is uncertain. | Matched hydraulic pressure, rotor temperature, bias and deceleration |
| Derive feedback from front forces and steering geometry. 0.1.47 onward for bore torque | [Steering moment](physical-realism.md#body-suspension-and-steering) depends on the moving steering axis. [Feedback](../docs/force-feedback.md) filters what the driver feels independently of car motion. | Rack torque traces with speed, steering and wheel loads |

## Power and air

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Conserve air in the turbo intake. 0.1.64 | [Mass balance](part-throttle.md#a-mass-error-and-a-separate-control-effect) failed even at four times the engine rate. Rescale pressures at fixed mass, then use one temperature in both volumes. Their common instantaneous temperature is an estimate. | Simultaneous charge temperature, pressure and flow on both sides of the throttle through a lift and pickup |
| Arm launch control once per standing start. Owner, 0.1.63 | Speed and pedal alone reapplied the lower rev limit after a spin. [Link and the WRC data](engine-model.md#launch-control) support a separate launch mode. Automatic arming at countdown is our driving rule. The class proxy and 78% cap remain guesses. | Per-car ECU switch logic and synchronised start-line rpm, pedal, wheel speed and boost |
| Account for intake heating without a simulated turbo. 0.1.62 | [Engine tests](engine-model.md#intake-temperature) support cylinder air mass varying as 1/√T at fixed pressures. Constant volumetric efficiency gave about twice the expected cold-weather power gain. Part load and extreme cold are extrapolations. | Matched rally engine tests across intake temperatures at fixed pressure, speed, mixture and throttle |
| Draw through individual throttles in pulses, with direct shaft travel. 0.1.68 | [Two historic race cars](part-throttle.md#individual-throttles-against-the-race-logs) follow it about twice as closely as a continuous draw with `pedal^1.6`, in every band of opening. Pulses on top of that exponent count the effect twice. The [runner's volume and the half-sine draw](engine-model.md#individual-throttles) are guesses, and so is the pedal's travel to the shafts. Restrictions in the runner are left out: without their recovery they cost full torque no source supports. The 037 moved with its class until 0.1.69. | Crank-synchronised runner pressure, or pedal, shaft angle, rpm and torque together, on one car with a throttle per cylinder |
| State the engine's hardware in our cars' files. Owner, 0.1.69 | The [group and year rules](engine-model.md#class-classrs) gave the 037 four runner throttles it never had and the Sierra 8.5 : 1 for its 7.2. They stay for imported cars, which do not say. A value without a source is chosen per car and marked a guess. The [037's two slides](part-throttle.md#the-037s-slides-since-0169) follow the pedal as plates of their area, a guess that brings its torque in early. | A pressure on both sides of the 037's slides at part load, or its linkage. For any car, a source for a field marked a guess |
| Control the work from stored charge on anti-lag release. 0.1.67 | [Third-gear ramps and input replays](part-throttle.md#anti-lag-release-in-0167) exposed a surge as spark returned with the manifold still full. Releasing extra air above 10% and limiting spark by cylinder flow keeps braking and boost on a partial lift. Removing air earlier cost boost. Delaying activation by one tick worsened the dip. The control bands and flow reference are guesses. | Pedal, plate, cut, spark, pressure on both sides of the plate and torque on the same stage map during lift and pickup |
| Fill, cool and spin a turbo's charge as logged. 0.1.70 | [A C3 R5's log](engine-model.md#boost-against-a-c3-r5s-log) runs a charge near the outside air's and less boost than ours made for the same torque. EPA's engines fill less at low speed and more from 4000 rpm. Part load on road turbos is no yardstick: they phase their cams. The log's [turbo and anti-lag](engine-model.md#anti-lag-and-the-turbo-against-the-same-log) set the rotor, the plate and the missing blow-off valve. | A Rally2's torque and boost from 1500 to 3000 rpm; a charge temperature on a WRC or an older turbo |
| Model transient airflow and boost. Physical engine | [Bench tests](engine-model.md#against-measured-engines) constrain the full-load curve. Scaling it by pedal alone misses spool and overrun. [Part-throttle checks](part-throttle.md) support a nonlinear response. [Resampling the input curve](part-throttle.md#sensitivity-to-the-same-curve-sampled-differently) changes some imported turbo fits. [Golf and Volvo trials](part-throttle.md#cable-linkage-trials) show why a known bore alone cannot set pedal response. The source Golf, Volvo and Sierra use estimated linkages. [Checks on all nine](part-throttle.md#decisions-for-the-nine-rerbr-cars) separate lift history, linkage, runner pulses and boost control. Low-rpm gain and control thresholds remain uncertain. | Simultaneous pedal, plate, pressure and torque through pickup and lift, with rpm and ECU mode |
| Use source-specific losses and wheel-side differential coupling. Owner, 2026-11-11 for AWD losses | [Driveline evidence](physical-realism.md#driveline-and-engine) supports 17% loss on NGP-derived AWD cars. Component estimates cover missing values. Locking depends on differential type. | Measured crank and wheel torque together, or a differential bench map |
| Halve NGP downforce and add device drag. Owner, 2026-11-11 | [Braking versus speed and full-throttle data](physical-realism.md#aerodynamics) suggest less load and more drag than the files imply. The drag increment depends on lift area. Applying it to independently sourced cars would double count their measured drag. | Coast-down and axle load against speed from the same car |
| Use stage height and temperature for air density. 0.1.48 | [Air model](../crates/rerbr-car-physics/src/air.rs) adjusts engine and drag together. The stage datum can miss an entire rally's elevation. | Surveyed absolute altitude or stage metadata |

## Contacts and damage

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Use crush and wheel contact geometry for impacts. 0.1.28 and 0.1.56 | [Damage rules](physical-damage.md#decisions) separate a hard strike from a scrape. An incorrectly placed hull can produce a false impact before any threshold is reached. Strengths include guesses. | Component load tests, measured hull clearances and instrumented impacts |
| Model leaks and broken parts over time. 0.1.54–55 for driveshafts and mounts | [Failure mechanisms](physical-damage.md) leave a broken shaft's stub turning in the differential. Normal landings no longer accumulate spurious mount damage. [Review](physical-damage-review.md) lists the evidence gaps. | Measured puncture leak times and mount loads through repeated landings |

## Protected outcomes

The [outcomes test](../crates/rerbr-car-physics/tests/outcomes.rs) compares every baseline row.
The following subset also has explicit limits. Ratios are dimensionless. A single tyre's side
grip is force divided by load. The final column gives the date or version of the decision.
The [source rows](../data/physics-outcomes.csv) retain the original reasons and the
[verification rules](verification.md#locked-outcomes) explain how to review a change.

<!-- outcomes:start -->
| Quantity | Result | Allowed | Decided |
| --- | ---: | --- | --- |
| a dry tarmac tyre at 30 deg over its side peak | 0.8270 | 0.81–0.85 | 2026-12-27 |
| a dry tarmac tyre at 15 deg over its side peak | 0.9284 | 0.91–0.95 | 2026-12-28 |
| a dry tarmac tyre's side grip in the wet over the dry | 0.7520 | 0.73–0.77 | 2026-12-28 |
| a dry tarmac tyre's side grip at 1 kN over 4 kN | 1.1265 | 1.06–1.14 | 2026-12-29 |
| a dry tarmac tyre's side grip at 280 kPa over 220 | 0.9886 | 0.98–1.02 | 2026-12-17 |
| a gravel tyre's side grip on gravel | 0.9979 | 0.98–1.03 | 2026-11-08 to 11-13 |
| a gravel tyre at 45 deg over its side peak | 1.0000 | 0.99–1.001 | 2026-11-08 |
| a locked gravel wheel's side force at 6 deg over a rolling one's | 0.1310 | 0.1–0.16 | 0.1.20 |
| damp gravel's side grip over dry | 0.9904 | 0.98–1.02 | 2026-11-09 |
| a gravel tyre from 10 C over 60 C on gravel | 1.0000 | 0.999–1.001 | 0.1.21 |
| a soft gravel tyre over a hard one | 1.0000 | 0.999–1.001 | 2026-12-24 |
| a soft gravel tyre's wear over a hard one's | 1.5232 | 1.45–1.6 | 2026-12-24 |
| a studded tyre's side grip on packed snow | 0.8834 | 0.86–0.91 | 2026-12-27 |
| a studded tyre locked over braking on packed snow | 1.0000 | 0.93–1.001 | 2026-11-14 |
| the share of an NGP file's downforce | 0.5000 | 0.5 | 2026-11-11 |
<!-- outcomes:end -->
