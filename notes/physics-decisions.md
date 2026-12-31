# Physics decision register

[Player guide and current version](../docs/experimental-physics.md#recent-changes) ·
[Engineering reference](../docs/physical-reference.md) · [Protected outcomes](#protected-outcomes) ·
[Full wets](#full-wets-on-damp-tarmac)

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
| Size one catalogue to the car. Owner, 2026-12-10 and 16 | [Construction](../docs/physical-reference.md#from-file-to-wheel) keeps the tyre independent of a particular chassis tune. The car still supplies dimensions, pressure and wheel loads. | Same-compound tests across widths, rims and loads that contradict the size response |
| Offer Pro and Classic to any car. Owner, 2026-12-26 | [Classic levels](tyre-catalogue.md#the-classic-set-2026-12-26) are estimates from sparse period evidence. A single modern curve would lose the gentler post-peak behaviour. [Paired rig tests](../crates/rerbr-car-physics/tests/tyre_ranges.rs) protect the intended shares. | Comparable period tyre curves, particularly for gravel and ice |
| Keep peak adhesion independent of inflation pressure. 2026-12-17 | Three published datasets disagree on the sign. [Pressure](../crates/rerbr-tyre-model/src/pressure.rs) changes stiffness, which can still move a measured peak. | Controlled hot pressure sweeps at fixed load, wear and temperature |
| Set gauge pressure at departure after warmers. Owner, 0.1.65 | [GT86 trials](gt86-replay.md#temperature-and-pressure) tracked pressures better given a measured fill. Use carcass temperature for the gas and keep the spring rated at catalogue pressure. A guessed running temperature shifted the start and [rim exposure](gt86-replay.md#rim-strikes). Keep heat transfer unchanged given the mixed yaw results. | Matched rally runs with starting fills, gas temperatures, hot pressures, impacts and steering |
| Offer Cold and 35 °C only. Owner, 0.1.66 | Apply the [rally heating limit](tyre-catalogue.md#stage-temperatures-0133) in every playable mode, including school. [Warmers](../crates/rbr-launcher/src/settings/tyres.rs) never cool a tyre below ambient. Older 60 °C choices use 35 °C. | Different starting rules or measured tread and carcass temperatures at stage start |
| Faster wear for soft and wet tyres. Owner, 2026-12-24 | [Wear model](physical-realism.md#tyre-catalogue-temperature-wear-pressure) uses friction work. The soft multiplier and extra wear above the window are estimates. Equal fresh grip on dry gravel leaves wear as the cost of choosing soft. | Paired compound runs including work, temperature and tread depth over several stages |

## Tarmac

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Retain about 83% of peak at 30° and delay the initial fall. Owner, 2026-12-27 and 28 | [Rolling-tyre tests](tyre-evidence.md#the-fall-past-the-side-peak) superseded the November high-grip choice. The level is towards the upper end of measured proxies. Moving the 15° shoulder in 0.1.58 preserved the 30° constraint. | Rolling rally-tyre sweeps beyond peak with slip angle, wheel speed and temperature |
| Separate medium, soft and wet. Owner, 2026-12-13 and 23 | The two dry compounds share the warm force curve. [Tyre evidence](../data/tyres/SOURCES.md) supports different temperature windows and a wet pattern with a different speed loss. A blanket wet multiplier would also change sliding and braking. | Same-road tests of the three patterns over speed and water depth |
| Raise dry-pattern side grip in rain. 0.1.57 | [GT86 data and slide limits](tyre-realism.md#not-at-the-middle-and-why) support a wet/dry ratio near three quarters. More grip would widen the mismatch with fully sideways sliding. Road tyres are a proxy. | Rally data for both the peak and the locked or broadside force at the same speeds |
| Limit the gain as a wheel unloads. 0.1.59 | The old power law extrapolated too far below its fit. [Four road sets](gt86-replay.md#held-on-the-real-motion) support a linear continuation at low load. Keeping the high-load power law preserves the heavy-wheel sweep. The rear of the GT86 still has residual error. | Low-load measurements on rally tyres or independent axle force estimates |

[Inspect the load calculation and separate tyre from chassis](../docs/physical-reference.md#tyre-and-road).
The damp transition is recorded [below](#full-wets-on-damp-tarmac).

## Gravel, snow and ice

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Set loose-surface levels from rally telemetry. Owner, 2026-11-08 to 13 | [Finland and other stages](tyre-realism.md#strongest-evidence) constrain whole-car force. Road tyres on loose stone gave much lower grip and supply shape evidence instead. | A comparable rally-tyre rig with controlled material, depth and speed |
| Let gravel force plateau. Scale shear displacement with load. 2026-11-08, 0.1.12 and 0.1.21 | [Croft-White](physical-realism.md#tyre-on-gravel) shows no fall to 32°. The measured load exponent of 0.65 takes precedence over matching a single-load pea-stone test. Larger angles remain an extrapolation. | Stage-speed sweeps at several loads and angles past 32° |
| Allow extra braking on locked gravel with little steering. 0.1.20–21 | Force follows the slide and a ridge builds ahead of the tyre. A large independent turning force would violate the [locked-wheel comparison](physical-realism.md#tyre-on-gravel). | Combined braking and steering measurements on the same loose layer |
| Damp gravel stays close to dry. Owner, 2026-11-09 | Lightly sprinkled stone can grip as well as dry. The [depth and wetness model](../crates/rerbr-tyre-model/src/loose.rs) still allows a loss on thoroughly wet gravel. | Controlled moisture and compaction sweeps |
| Apply tread-temperature grip to the rubber share. 0.1.21 | The [shear plane is in the soil](physical-car-validation.md#gravel-heating-and-temperature-grip-0121-follow-up) on loose ground. Heating the tread cannot raise the soil's shear strength. The split between rubber and soil remains uncertain. | Measured force and heat partition on shallow loose layers |
| Raise studded snow grip 20%. Owner, 2026-12-27, 0.1.49 | [Sweden telemetry](tyre-realism.md#studded-tyres-on-snow) favoured the upper half of the crew distribution. Further increases would overshoot braking. No extra locked-wheel ridge on packed snow, following trailer tests (2026-11-14). | Independent snow braking and cornering data with known base and snow condition |
| Use a separate stud contribution on ice. 0.1.44 | [Stud forces and lap times](tyre-realism.md#strongest-evidence) support a broad interval. Scaling rubber alone misses the stud force. Exact rally stud penetration is unknown. | Stud count, protrusion, ice temperature and matched stopping tests |

## Road and water

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Resolve each material's share of a contact. 0.1.51–53 | [Boundary tests](tyre-realism.md#where-two-grounds-meet) showed why one dominant material or an averaged coefficient gives the wrong transition at an edge. | Contact data from a tyre crossing two surfaces at known load |
| Spread roughness across wavelengths. Owner, 2026-12-27, 0.1.52 | A single repeated wavelength gives a fixed pitch. [Measured road spectra and estimated amplitudes](../crates/rbr-world/src/bumps.rs) give a range of lengths, smoothed over the patch. Gravel height is scaled to 0.6. | Rally road profiles and wheel loads at speed |
| Share one water map with the renderer. 2026-12-21, 0.1.46–47 | [Water](water.md) separates wetness from puddle depth. Displaced water slows the car directly. The following wheel sees less depth in the leading wheel's track. The wake fraction is an estimate. | Tandem wheel tests with measured depth, drag and lift |

## Chassis and controls

| Choice | Why and evidence | Revisit with |
| --- | --- | --- |
| Build linkage geometry and allow car-specific setup ranges. 0.1.23 onward | [Setup effects](physical-setup.md) and [validation](physical-car-validation.md) distinguish wheel rate, spring rate and linkage travel. Class defaults can misrepresent a specific axle. | Measured motion ratios, alignment through travel or damper curves |
| Hold the first lower joint's height while steering a [multilink](physical-car.md#multilink). | Holding the hub height would suppress steering jacking. The [Audi study](physical-car-validation.md#published-five-link-suspensions) puts the spring on link one. Equating constant outer joint height to constant spring length remains a guess. | Spring attachment points or measured wheel lift through lock at fixed spring length |
| Keep suspension compliance experimental and require axle data. | [Wishbone checks](physical-car-validation.md#suspension-bushing-trial) need coupled pivots. A universal steering loss hides load paths. The [GT86 tests](gt86-replay.md#steering-and-rear-toe) favour different modes by corner type and cannot identify individual bush rates. Five-link recession remains unresolved. | Matched wheel loads, hub motion, toe and camber at known spring and rack constraints, plus rate-dependent measurements |
| Keep pack brake torques and bias. 0.1.21 | Homologated Impreza calipers of 38.1 and 41.3 mm (`fia-1993-homologation-a5480-impreza-555`) and the area ratio of Alcon's gravel pair, 1.56 (`alcon-2017-catalogue`), match the packs'. Raising torque to match one gravel turn would also move lockup and heat. Pad fade at extreme temperature is uncertain. | Matched hydraulic pressure, rotor temperature, bias and deceleration |
| Derive feedback from front forces and steering geometry. 0.1.47 onward for bore torque | [Steering moment](physical-realism.md#body-suspension-and-steering) depends on the moving steering axis. [Feedback](../docs/force-feedback.md) filters what the driver feels independently of car motion. | Rack torque traces with speed, steering and wheel loads |

## Power and air

[How it works](../docs/physical-reference.md#engine-driveline-brakes-and-air).

| Choice | Why and evidence | Revisit with |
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

## Full wets on damp tarmac

Physical 0.1.60 adds 7.5% to full-wet lateral adhesion at wetness 0.25, fading
to zero at both endpoints. That magnitude is a guess. At 50 km/h and 4 kN the Pro wet's damp
side peak rose from 0.962 to 1.015 of its saturated peak. A global increase would also change
the saturated calibration. The lateral correction alone retained straight braking and moved combined forces.

Physical 0.1.61 uses that same factor for braking and drive. Full wets previously lost 7% of
their saturated braking peak on damp tarmac at 50 km/h. The shared correction puts them within
1% of parity there, close to new road treads. A separate longitudinal setting would need better
evidence. The sliding coefficient stays fixed because the measurements concern peak braking.
The wet tyre now keeps about 91% of its dry braking peak on damp tarmac, above the generic
road-tyre range. Its existing saturated peak already exceeds that range relative to dry.

The four simulated wet maps moved from 1.029 to 1.042 for the median wet-tyre advantage ratio
at 69 km/h, outside Spain's 0.99–1.03 comparison. Some crews' tyres and the actual water depth
are unknown. Widening the speed-loss difference improves the fast comparisons on those maps
but increases the 69 km/h miss. Keep the existing speed losses. Revisit with a constant-temperature
comparison of both forces on the same rally tyre at several water depths.
See the [method](tyre-realism.md#speed-wetness-and-standing-water), [rig results](../data/tyre-damp.csv)
and [map comparisons](../data/tyre-rain.csv).

Keep the dry-pattern tarmac and gravel tables at 0.1.61. In [matched WRC runs](tyre-realism.md#checking-the-road-assumption)
the 4% dry-pattern trial removed one of eleven damp cornering discrepancies and widened the
braking discrepancy. Two crews exceeded the flat wet-gravel estimate at Puhoi. [Both terrain
surveys](tyre-realism.md#banking-at-puhoi) show enough inward slope on the matched lines to
remove the repeatable excess in a steady-turn check. Other lines run too close to steep verges
to tell. Seek measured crossfall and surface condition on the driven line before changing the
catalogue, since even a small gravel side adjustment moves straight-line force.
