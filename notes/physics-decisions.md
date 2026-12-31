# Physics decision register

Why the physics is as it is, one row a decision, and what was tried and dropped. "Owner" marks the owner's own choice; a
version or date says when it was taken or last looked at. What a number rests on stands beside it in the code, how the
model works in the [engineering reference](../docs/physical-reference.md), how it compares with the real thing in
[physical-realism.md](physical-realism.md), what is open under
["What would settle it"](physical-realism.md#what-would-settle-it). Change a row by the
[way of working](../docs/development.md#working-on-the-physics).

## Profiles and records

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Freeze NGP 7.4.778. Keep new forces in Physical. Owner, 2026-12-22 | [Recorded drives](verification.md#original-recorded-drive) test reproduction of the original. Improving NGP's grip would invalidate that comparison. | A mismatch needs a recorded case and a port review. A better physical measurement belongs in Physical. |
| Physical is a car of its own, on the spec's core and our own engine and tyre models. Owner, 2026-12-10 and 11 | A car built inside NGP's step can change only what that step leaves open, and moves the frozen port with it. [`rust-check.sh`](../scripts/rust-check.sh) keeps the two [apart](../docs/physical-reference.md#crates-and-what-they-may-use). | NGP's port leaving the game |
| Judge Physical by real cars and by the game around it. Closeness to NGP is a cross-check. Owner, 2026-12-17 | NGP is a simulation too. Where the two part, measured data decides and a [locked outcome](verification.md#locked-outcomes) holds the result. | A quantity nobody has measured, where NGP may be the only guide |
| Run Physical without NGP's files. Owner, 2026-12-18 | A player needs only a stage and a car. The world's materials and solids are [generated tables](../crates/rbr-formats/src/world_tables.rs) of NGP's values. | Real data that contradicts a material's or a solid's value |
| Give each physics its own setups. Owner, 2026-12-22 | An `.lsp` names parts of NGP's suspension, so its numbers mean something else on our links and tyres. | |
| The world names the material, the tyre its grip on it. Owner, 2026-12-10 | The same ground gives a studded tyre and a slick different friction. The world's own friction only tells grounds of one kind apart. | |
| Keep the driver aids in front of the car. Owner, 2026-12-10 | The tests then drive the car as it is. NGP's gear guard and neutral lock are left out. | |
| Take maths from one library. 0.1.43 | A system's own `sin` or `powf` differs in the last digit, and a replay is the inputs stepped again. Six Playground drives of 9000 frames came out equal on glibc, musl and ARM. | |
| Separate gameplay from the frozen simulation. Owner, 2026-12-24 | [Named gameplay decisions](status.md#decisions) allow fixes such as timing while preserving the original reference at `ngp-frozen`. | Document the affected mode and add a behavioural check when the gameplay rule changes. |
| Separate records by physics and tyre set. Owner, 2026-12-26 | [Versioning](../crates/rbr-recording/src/physics.rs) retains times within a major/minor line. Replays resimulate inputs and therefore require an exact version. | If performances cease to be comparable, review the records line. Retest old replay rejection whenever version rules change. |

## Catalogue and condition

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Size one catalogue to the car. Owner, 2026-12-10 and 16 | A tyre grips the same on every car, and the car supplies dimensions, pressure and wheel loads. A tyre's grip and stiffness then follow its size by [ETRTO's load law](../crates/rerbr-tyre-model/src/catalogue.rs). Left out: NGP's tuning factor per car, a competition load factor and a rule for width on loose ground, none with data behind it. | Same-compound tests across widths, rims and loads |
| Put every tyre on every ground at the middle of its believable range or a little above. Owner, 2026-12-26 | The ranges are published ones ([tyre-ranges.csv](../data/tyre-ranges.csv)), mostly of road tyres, and a rally tyre is unlikely to be the worst of them. | A force curve of a rally tyre |
| Offer Pro and Classic to any car. Owner, 2026-12-26 | Each Classic tyre is its Pro one with a [share of the grip](../data/tyres/SOURCES.md#the-classic-set), a softer carcass and a gentler fall. No tyre of the period has a published grip test. [Paired rig tests](../crates/rerbr-car-physics/tests/tyre_ranges.rs) hold the shares. A car names its set by hand, because a class can keep an old car on current tyres. On Pro tyres three tall narrow cars of 102 tip over on flat tarmac by grip alone, the Escort Mk II Grp4 and the Trabant P 800 RS at 1.27 g and the Wartburg 353 at 1.18. On Classic none does. | Period tyre curves, above all for gravel and ice |
| Two dry tarmac compounds, one full wet, no damp tyre. Owner, 2026-12-13 | Rallies run a softer and a harder dry tyre and one full wet, and the wet data are of those. The medium is Pirelli's RA7 and the soft its RA9. The RA5, whole from 70 °C, never wins here, where a hot tarmac stage takes the tread to 87 °C. The RA7+ wins or ties everywhere, which would leave no choice. | Measured grip of two compounds on one road |
| Keep peak grip independent of inflation pressure | Three published sets disagree on the sign and Goodyear finds no trend (arXiv 2305.18422). [Pressure](../crates/rerbr-tyre-model/src/pressure.rs) moves stiffness and the patch, which can still move a measured peak. | Hot pressure sweeps at fixed load, wear and temperature |
| Set gauge pressure at departure, after the warmers. Owner, 2026-12-30 | A GT86's logged pressures are followed better from a measured fill (`harness/gt86_pressure.py`). The carcass's temperature stands for the gas. A guessed running temperature shifts the start and how often the rim strikes. | Rally runs with starting fill, gas temperature, hot pressure and impacts |
| Offer a cold start and 35 °C only. Owner, 2026-12-30 | Article 13.1.3 of the FIA's 2026 WRC and regional rules limits heating of tyre and rim to 35 °C. It holds in every mode, the school too. [Warmers](../crates/rbr-launcher/src/settings/tyres.rs) never cool a tyre below ambient. | Different starting rules, or carcass temperatures measured at a stage start |
| Soft and wet tyres wear faster. Owner, 2026-12-24 | New, the soft gravel tyre grips like the hard one in the dry, so wear is the cost of choosing it. The factor of 1.5 and the wear above the window are [guesses](../data/tyres/SOURCES.md#tyre-wear). | Paired compound runs with work, temperature and tread depth over several stages |
| Temperature moves grip and leaves the stiffness alone | The one published figure, -0.45 % per °C, is a passenger tyre's. It would make a cold hard compound 1.9 times as stiff. | A rally tyre's cornering stiffness, cold and warm |

## Tarmac

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Keep about 83 % of the side peak at 30° and start the fall late. Owner, 2026-12-27 and 28 | [Measured rolling tyres](../data/tyres/SOURCES.md#stiffness-and-slide) keep 0.73 to 0.90 at 30°, WRC crews 0.80 to 0.83 at 30 to 40°. 0.83 is the upper end. A GT86's rear axle, the only one read on a car, keeps 0.97 at 10 to 20°. The fall follows the slip angle, because side force past 4° does not change from 10 to 121 km/h (SAE 760029). Against it: a bias tyre at 1.0 at 30° (`bergman-1977-trr621`). A wheel locked in the dry then keeps 0.02 more than TRL's band at 100 km/h. | Rolling rally-tyre sweeps beyond the peak |
| Side grip of the dry tyres in rain is three quarters of the dry. Owner, 2026-12-28 | A GT86's logs give 0.77 falling to 0.73 with speed. More grip would take a tyre slid fully sideways under 0.60 of its wet peak, where a bias tyre keeps 0.67 (`bergman-1977-trr621`). | A rally tyre's wet peak and its locked force at the same speeds |
| The wet pattern loses less with speed. Owner, 2026-12-13 | In Spain's rain of 2018 crews on full wets held their grip to 140 km/h and the others lost 10 % from 69 to 138 km/h. A wider gap between the two comes nearer to Spain's fast corners and widens the miss at 69 km/h. One factor for the whole wet curve would change sliding and braking too. | One road, three patterns, several speeds and water depths |
| Full wets gain 7.5 % of adhesion on a damp road | A guess, on both axes, fading out toward dry and saturated. Without it a full wet corners at 0.96 and brakes at 0.93 of its saturated peak on damp tarmac at 50 km/h, where road tyres are level: 1.00 to 1.01 sideways at 50 to 60 km/h (SWOV R-73-08; ASTM STP 793) and 0.99 to 1.03 in braking at 50 to 100 (SWOV R-73-08, 7 mm of tread). Sliding stays, because those tests measure the peak. It leaves the full wet at 0.91 of its dry braking on damp, over the road tyres' 0.70 to 0.85, and 1.042 of a dry tyre in the same rain at 69 km/h, over Spain's 0.99 to 1.03. ([rig](../data/tyre-damp.csv), [maps](../data/tyre-rain.csv)) | The same rally tyre at a constant temperature and several water depths |
| Leave the dry tyres' damp grip and the gravel tables where they are | On Spain's drying road of 2018, 4 % more grip on damp removes one of eleven corners above the model and widens the braking miss (damp over wet 1.14, road tyres 1.00 to 1.06). A search over 2,401 changes to the wet, damp and gravel side rows found none that met every check. The wet gravel excess at Puhoi goes away on the [surveyed inward slope](../harness/tyre_bank.py). | Crossfall, water and surface measured on the driven line |
| Limit the gain as a wheel unloads. Owner, 2026-12-29 | The power law of the heavy wheel runs away below its fit. [Four road sets](../crates/rerbr-tyre-model/src/brush.rs) support a straight line there. | Rally tyres at low load |

[Inspect the load calculation and separate tyre from chassis](../docs/physical-reference.md#tyre-and-road).

## Gravel, snow and ice

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Set loose levels from rally telemetry. Owner, 2026-11-08 to 13 | Whole-car force in Finland 2021's slides and saturated braking (`harness/rally_wot.py`). Road tyres on loose stone read 0.55 to 0.77, far under what crews hold, and give the curve's shape only. Finland is the grippiest of six rallies, the others 5 to 14 % lower. [The depth law](../crates/rerbr-tyre-model/src/grip.rs) puts the loosest gravel 7 % under the firm one. | A rally tyre on a rig with controlled material, depth and speed |
| Let gravel force rise to a plateau | [Croft-White's](../crates/rerbr-tyre-model/src/loose.rs) WRC telemetry has no fall to 32°. Tried and left: a peak and fall, by 12 to 20 % over 20 to 45°, which damps a slide less; the brush's own stiffness under the same curve; one shear length for both axes; a force that leans along the wheel as NGP's does. The one gravel tyre measured braked and driven at an angle (`sato-tajiri-2006-gravel-tyre`, walking pace) leans 2 to 3° that way on average: a lean of that size mends its driven side force and spoils its braked one. | Sweeps at stage speed, several loads and past 32° |
| Hold the force from sweeping gravel aside above 8 m/s | NGP's grows with the square of the speed, and slides then gain grip with angle. Crews' whole g is level from 15 to 40° of sideslip (`harness/rally_wot.py sideslip`). The hold is a calibration. | A side force measured on gravel at 10 to 20 m/s |
| Extra braking on gravel only near lock | A ridge builds ahead of a locked tyre (NHTSA DOT HS 808 875). Tried and left: a ridge from full sliding, which holds the wheels at half slip under a full pedal, and one that builds over the sliding distance. A large turning force of its own would contradict the [locked wheel's side force](../crates/rerbr-tyre-model/src/loose.rs) on pea stone. | Braking and steering together on one loose layer |
| Damp gravel grips like dry. Owner, 2026-11-09 | The one road measured both ways holds as much sprinkled (`moyer-1933-hrb13`). Thoroughly wet gravel keeps 0.76 to 0.90. | Controlled moisture and compaction sweeps |
| Tread temperature acts on the rubber's share alone | On loose ground the shear plane lies in the soil, and a warm tread cannot raise a soil's strength. How much of a thin layer's contact is rubber is not known. | Force and heat measured on shallow loose layers |
| Studded snow grip from the upper half of the crews. Owner, 2026-12-27 | Crews at their limit are the upper half: Sweden 2022 and 2023 (`~/rerbr-dev/hunt-analysis/scripts/snow_places.py`). More would brake past the top tenth. No ridge ahead of a locked wheel on packed snow, which holds 0.93 to 1.00 of its peak (`ichihara-mizoguchi-1970`). | Braking and cornering on snow of known base and state |
| Loose grip does not change with speed | On snow a level 0.001 lower for each km/h under 145 was tried and left. Crews do brake harder at speed, but they press harder too, and their whole g in a slide stays level. Open: with the pedal at 97 % or more they still gain 13 % on snow, 19 on gravel and 5 on tarmac from 60-90 to 120-165 km/h, where our car gains 9 to 10. | Braking at a known pedal and several speeds on one loose road |
| Build snow's braking in [two stages](../crates/rerbr-tyre-model/src/loose.rs) | One patch reaches its peak at 13 % of slip, where measured tyres and the crews are still rising. | A studded rally tyre on snow by slip |
| Studs add their own force on ice | Scaling rubber alone misses it. [Stud forces and lap times](../data/tyres/SOURCES.md#grip) leave a wide interval. | Stud count, protrusion and ice temperature with matched stops |

## Road and water

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| A wheel on two materials is two tyres side by side | Each takes its share of the load on its own ground alone. One dominant material or one averaged friction puts some mixes over the better ground or under the worse. That the shares add is ours. | A tyre measured across an edge at known load |
| Spread roughness across wavelengths, on every stage, with no switch. Owner, 2026-12-27 | One repeated wavelength hums at a fixed pitch. [Road spectra](../crates/rbr-world/src/bumps.rs) give a range of lengths, smoothed over the patch. Gravel's height is scaled to 0.6. | Rally road profiles and wheel loads at speed |
| Share one water map with the renderer | [Water](water.md) keeps wetness apart from puddle depth. Displaced water slows the car. The wheel behind meets less of it, by a share that is a guess. | Tandem wheel tests with measured depth, drag and lift |
| Roads of one surface differ little, as the game has them | Its clean, sprinkled and covered tarmac span 5 % of grip and its gravels 4 %. What crews corner at differs by 12 % either way between rallies: 1.17 to 1.49 g on tarmac (the fastest tenth of the corners at 60 to 80 km/h), 0.73 to 0.96 on gravel (the fastest quarter). Not all of that is grip: crews brake in Germany as they do in Spain. | One tyre's grip measured on several rally roads |
| Leave "Sprinkled" and "Covered" tarmac near clean tarmac | The game's hold 0.95 to 0.98 of clean, real loose layers on tarmac 0.35 to 0.60. A stage may use them for its whole road. | A survey of the stages that use them, and the owner |

## Chassis and controls

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Solve each axle's own points once, with rigid joints, into a table. 0.1.23 onward | Camber gain, roll centre and bump steer then belong to the car and not to its class. A car of free bodies on joints moves and pushes [the same](../crates/rerbr-car-physics/tests/validation_multibody.rs), so simulating the links each step buys nothing. The rubber of a top mount, 700 to 900 N/mm in series, takes under 10 % off a 30 to 60 N/mm spring (`uspto-2021-mcpherson-strut-top-mount-stiffness`). | Camber and toe through travel, measured on a car whose points we have |
| Let the road's force work along the path of the contact point, not along the strut as NGP does | That path gives the roll centre of the SAE construction (`chen-tsai-lai-2012-strut-sla-roll-centre`). NGP's strut leans in, so its roll centre comes out below the ground. The same pack cars roll 1.0 to 1.9°/g here and 1.9 to 3.2 there, and ours put more of the load transfer on the front. Their lower arms fall 7 to 13° to the outside, which puts most roll centres at 0.12 to 0.24 m. An average road strut has 25 to 75 mm (same source). | The arm angle or roll centre of a rally strut at ride height |
| Hold the first lower link's outer height while a [multilink](../docs/physical-reference.md#how-an-axle-is-built) steers | Holding the hub instead would take away the lift from steering. One published front axle, [an Audi A4's](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs), has its spring on that link. That a constant height is a constant spring length is a guess. | Where the spring stands on the car, or its wheel's lift through lock |
| Keep suspension compliance experimental: only for an axle with data of its own | A front mode guessed for the GT86 costs our cars 6 to 11 % of side acceleration at the same steering, a milder one 1 to 2 %, so no single value fits all. A measured axle gave 0.16 mm/kN sideways (`jing-2017-kinematic-compliance-test`), and its toe depended on the steering assistance. A WRC car's rear wheel turned less than 0.1° under 5 kN (`croft-white-2006-cranfield`, fig. 4.23). The two legs of a wishbone share its ball joint: as separate rods they miss the toe of [two simulated axles](../crates/rerbr-car-physics/tests/bushings/race.rs) by four times. The five-link rig stays [unexplained](physical-realism.md#misses-no-row-holds). | Hub movement, toe and camber against load on one car, with its spring and rack held in a known way |
| Keep pack brake torques and bias. 0.1.21 | Group A hardware matches them: Impreza calipers of 38.1 and 41.3 mm (`fia-1993-homologation-a5480-impreza-555`), and Alcon's WRC gravel pair has their area ratio of 1.56 (`alcon-2017-catalogue`). Raising the torque to match one gravel turn would also move lockup and heat. | Hydraulic pressure, disc temperature and deceleration logged together on one car |

## Power and air

[How it works](../docs/physical-reference.md#engine-driveline-brakes-and-air).

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Simulate air, boost and friction, and calibrate them on the car's torque table | The table scaled by the pedal has no spool, no engine braking and no lag. The simulated engine gives the table back at full pedal and falls short of it only where a turbo has no boost yet. A mean torque at the limiter was dropped: it holds the revs still, a real one bounces. | A rally engine's torque, boost and pedal together |
| State the engine's hardware in our cars' files, guess it for imported cars. Owner | Group and year gave the Lancia 037 four throttles it never had and the Sierra 8.5 : 1 for its 7.2. A known bore does not say how the pedal moves it: the Golf's and Volvo's linkages change half pedal more than their bores do. | For any car, a source for a field its `sources.md` marks a guess |
| Draw through a throttle per cylinder in pulses, shafts straight on the pedal | A held linkage against a full pull in [two race cars' logs](../harness/runner_check.py) is missed by 0.09 (Corvette Grand Sport) and 0.07 (Ferrari 250 LM); a steady draw with the shafts at pedal^1.6 misses by 0.17 and 0.13. Both together count the effect twice. A throat as a second restriction takes up to 9.5 % of the full charge (Saxo) that no source says is lost. Replacement Weber plates are marked 78°, so shut at 12°; the logs do not favour that over 7. | Runner pressure over the crank's turn, or pedal, shaft, rpm and torque together |
| Let the charge of an engine without a turbo go with 1/√T at fixed pressure | Constant filling gives about twice the power that cold air gives on test benches (EEC 80/1269, NACA 190). | A rally engine tested over intake temperatures |
| Rescale the pressures when a turbo's charge changes temperature, so that the stored air keeps its mass | Solving the flows on the old temperature makes or loses air on every lift and pickup, up to 8.6 N·m at 5000 rpm, at any step rate. One temperature for pipe and manifold is an estimate. | Temperature and pressure on both sides of the throttle through a lift |
| Fill, cool and spin a modern turbo as one C3 R5's log shows (`feup-2020-citroen-c3-r5-dynamics`) | It runs 2.28, 2.09 and 1.78 bar at 4000, 5000 and 6000 rpm on a charge of 25-30 °C; ours 2.24, 2.21 and 1.86 on 32-33. The log also set the rotor's weight, the anti-lag's plate and the missing blow-off valve. Dropped: exhaust drawn back over the valve overlap, as no car states its cams; a rotor sized by volume behind the restrictor, as it spools slower than any simulated turbo. | A Rally2 log with 2.45 bar at 4000-5000 rpm or a charge near 60 °C would show it wrong |
| Keep the tables of the modern turbos though they ask 4-26 % more work of the fuel than the fuel-air cycle gives. Owner | The makers claim that torque: Fiesta R5 475 N·m and 290 bhp (`msport-2019-fiesta-r5-technical-specification`), [Fabia R5 evo](https://cdn.skoda-storyboard.com/2019/12/MOTORSPORT_Technical_specification.pdf) 425 N·m and 212 kW, Polo R WRC 425 N·m and 232 kW (`volkswagen-2012-polo-r-wrc-press-kit`). Moving compression, cooler, restrictor and filling to the best values defended closes a few per cent. Dropped: filling that takes the excess (1.25, held up by the restrictor), a cap on the work per kg (never reaches 90 % of its torque in 5 s), restricted speeds raised to full choke (spools faster than any simulated turbo). | A dyno sheet with boost |
| Give a turbo the published friction, not the stated engine braking | A pack's braking grows with the boosted torque and asks for 2 to 4 times the friction, more than the restrictor's air can pay for. | A motored rally engine |
| Race cars' electronic pedal: soft to 80 %, the rest of the plate over the last fifth | Fitted to the pedal of World Rally Cars over 4000 rpm (`harness/rally_wot.py pedal`). A table that makes torque even with the pedal at every speed was built and not taken: no rally table shows one. | A rally car's pedal table, or its pedal and plate logged under 4000 rpm |
| Let the anti-lag's air go from 10 % pedal and hold the spark back by the charge left over | With the spark back at once a slow pickup surges. Taking the air away before 10 % empties the manifold (188 to 53 kPa) and costs the boost; holding it to 20 % adds 12 N·m the driver did not ask for; waiting one more step deepens the dip; giving the spark back over 0.2 s costs a Fabia R5 43 N·m over a pickup's first 0.2 s, and holding the plate a fifth of its travel open 51; a spark limit whenever the anti-lag is armed changes a steady 20 % pedal. | Pedal, plate, spark, both pressures and torque on one stage map through a lift |
| Arm launch control once per standing start, by the stage's countdown. Owner | By speed and pedal alone the lower limit came back after a spin. Link has a launch mode of its own; the crews' revs on the line are in the [comment](../crates/rbr-engine/src/ecu.rs). | A car's launch switch logic, start-line revs, wheel speed and boost |
| Lose 17 % between engine and road on four-wheel-drive cars from NGP files. Owner | The World Rally Cars' [wheel power](../crates/rerbr-car-physics/src/defaults.rs) against their sheets. Other cars lose what they state, or the parts' bench figures. | Crank and wheel torque measured together |
| Halve an NGP file's downforce and add its devices' drag. Owner | [Braking against speed and full-throttle runs](../crates/rerbr-car-physics/src/defaults.rs) of World Rally Cars show less load and more drag than the files. Another source's drag is measured with its devices on. | A coast-down and axle loads over speed of one car |
| Take the larger of preload and ramp torque in a plate differential, not their sum | [The published envelope](../crates/rerbr-car-physics/src/driveline/diff.rs). | A differential's bench map |
| Hold what sticks rigidly: no springy driveshafts | Shafts of 15-250 kN·m/rad (`mdpi-2019-dry-clutch-thermal-dynamic`) swing at 10-30 Hz, which is judder and clunk, not how the car drives. | A shift or a launch that needs them |
| Thin the air with the height in the stage and the race's temperature | A restrictor at its choke passes air with the pressure, so the engine and the drag both feel it. | A height above the sea for each stage |

## Force feedback

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Send the front tyres' torque alone, as a straight line without a road texture. Owner, 2026-12-11 and 27 | The [ground's bumps](../crates/rbr-world/src/bumps.rs) reach the wheel through the tyres' loads. A texture would add them twice. | |
| Leave out the drive shafts' torque. Owner, 2026-12-28 | A real front-drive car has it: by the shaft, a drive force's lever is about 69 mm on the Golf, not the scrub's 3 mm. In nine player drives rerun with it, the force told the front slip angle no better (R² 0.01 to 0.04 lower). On the throttle in corners the Saxo's pull to straight fell from 5.5 to 2.3 N·m, and shaking at 3 to 30 Hz rose by 25 to 50 %. | Rim torque logged on a front-drive rally car under power |
| Leave out the front wheels' gyroscopic torque. Owner, 2026-12-28 | It adds 3 to 29 % to the force. What it tells is the body's lean and one-sided bumps, nothing of the grip. | |
| Add no steering friction or column give. Owner, 2026-12-28 | A wheel base has friction of its own. A rack's 1.5 N·m over 0.5° of rim buzzed at 7 to 10 Hz on a simulated wheel base whose force comes 10 ms late. | A trial on a real wheel base |
| Take each wheel's lever at the lowest point of a thin disc. 2026-12-19 | A sphere's contact moves sideways with every tilted ground triangle, 18 mm at 3.5° against a scrub of 3 mm. On gravel the disc raised the R² of the Golf's torque on its front side force from 0.35 to 0.90 (0.3 to 10 Hz). On tarmac it gained nothing (0.88 to 0.85). | A tyre's contact patch measured on a cross slope |
| Let the wheel go light once the front tyres slide. 2026-12-27 | Four published tyre sets (TNO 205/60R15, Continental 225/50R18, the examples of the Magic Formula 6.1 and 5.2; 3 and 5 kN) keep 0.38 to 0.76 of their 1° trail at 4°, cross zero at 7 to 13° and go negative past it. Ours falls to zero where the whole patch slides. A small trail kept past that point was considered for a steadier wheel and contradicts all four. | A rally tyre's aligning moment past its peak |
| One level of 1.15 for every car. Owner, 2026-12-19 | Against the force rebuilt from the front tyres of NGP's car on our brush tyre, stage drives ask for 1.08 and pad peaks for 1.25. Cars and surfaces spread over 0.82 to 1.14 of it at this level, so no single number fits all. Each car has a sensitivity for the rest. | Rim torque measured on a rally car |
| Accept that the force lags the steering by 20 to 50 ms | That is the tyre's relaxation, whose length sits inside [published ones](../data/tyres/SOURCES.md). NGP's own force lags as much. A length taken from the force curve's slope saved 3 ms and cost the Golf 0.05 g in a steady circle, unexplained. | A rally tyre's relaxation length at small slip |

## Contacts and damage

| Choice | Why and evidence | What would change it |
| --- | --- | --- |
| Find and solve contacts with our own code | NGP's solver works on state in its memory image. A second car there would need changes to the frozen port. | |
| Collide as the hull of the car's own model, where the model stands | A box with its floor at 0.14 m scraped the road on a third of RSF 504's steps, and a hull placed too low makes a false impact before any threshold is reached. | A body with a hollow that one hull fills |
| Let the body [give where it is hit](../crates/rerbr-contacts/src/give.rs). 0.1.42 | Barrier tests state the force by depth. A rigid corner stops in one step of 1.4 ms, which turned a rolling car by up to 391°/s at once. | Crush tests of a side, a roof or a floor. The front's law stands for them |
| Work overlap off on the pose, never as speed | As speed it stayed with the car: up to 1 m/s out of a deep hit, and 16 mm/s on a car standing 6 mm deep. | |
| Meet a wall, a trunk or a ceiling only from its front. 0.1.50 | Many stage solids are one-sided or inside out. Taking them from behind pulled standing cars in and rolled them over. | |
| One separating direction for props, the hull's own points for fixed scenery | One direction keeps stacks and logs steady. In a thin wall it could let the car out on the far side. | A car seen resting badly on a scenery edge |
| Leave the game's damage rules where they are not real, keep its state, tables and links. Owner, 2026-12-23 | One strength a level for body, suspension and tyres, in place of the game's softer wheel shares: Realistic is close to reality, Safe and Reduced break the same things later. [How it works](../docs/physical-reference.md#damage) | Break rates of real suspension parts; crash data of a rally car |
| Size a hit by its crush, not by the impulse at a point. 0.1.28 | A full wall gave the same strongest impulse at 10 and at 20 km/h, because the faster hit was shared by three points of the body. [Crush](../crates/rerbr-contacts/src/crush.rs) follows barrier and pole tests of road cars, sides and rear by the front's law. Weighting the game's events by our step's length was tried and dropped: a hit in one step wore the parts five times too little. | Instrumented impacts, side and rear tests |
| Let wheels hit rocks and kerbs, and arms bend and break. 0.1.28, 0.1.46 and 0.1.47 for walls, slabs and slopes | The body alone let a wheel pass through a 15 cm rock. A face met at an angle pushes along its own normal, or the wheel climbs the wall. Past a wheel's width onto a slab its top carries the wheel, or a slide ends with more energy than it had. The [strengths](../crates/rerbr-car-physics/src/obstacle.rs) are guesses beside calculated Group A arms. | Component load tests |
| Cut tyres by impacts only, never at random. Owner, 2026-12-18 | The pinch counts no more than the wheel's own mass brings at its closing speed: without that cap a jump in the ground's plane cut two to four tyres a gravel stage. | Measured cuts and leak times |
| Read the top mount's load as NGP's sum. 0.1.55 | Damping counts off while the strut compresses. Read as the force through the mount, clean landings wore the mounts out. Scaling the input to hide it was rejected. | Mount loads through repeated landings |
| Keep a broken driveshaft's stub in the differential. 0.1.54 | The other wheel then gets what the lock holds against it: nothing through an open one, all through a locked one. | |
| Leak a radiator past a damage of 0.3. Owner | A bent core runs hot and holds, as NGP's does; a split one loses its water, which NGP's never does. No value of the heat model is fitted to NGP. | A holed radiator's time to overheat |
| Mend the gearbox whole at a service. | The original leaves its worn factor, so a gearbox worn out by a crash would stay dead after its repair. Only on the physical car. | |

## Protected outcomes

These outcomes carry limits of their own: the [test](../crates/rerbr-car-physics/tests/outcomes.rs) fails past them, and
only the owner moves them. Side grip is force over load of one tyre. The reasons are in the
[rows](../data/physics-outcomes.csv), the rules in [verification.md](verification.md#locked-outcomes).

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
