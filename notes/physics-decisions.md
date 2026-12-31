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
| Apply tread-temperature grip to the rubber share. 0.1.21 | On loose ground the shear plane lies in the soil (`wong-theory-ground-vehicles`, ch. 2). Heating the tread cannot raise the soil's shear strength. The split between rubber and soil remains uncertain. | Measured force and heat partition on shallow loose layers |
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
| Solve each axle's own points once, with rigid joints, into a table. 0.1.23 onward | Camber gain, roll centre and bump steer then belong to the car and not to its class. A car of free bodies on joints moves and pushes [the same](../crates/rerbr-car-physics/tests/validation_multibody.rs), so simulating the links each step buys nothing. The rubber of a top mount, 700 to 900 N/mm in series, takes under 10 % off a 30 to 60 N/mm spring (`uspto-2021-mcpherson-strut-top-mount-stiffness`). | Camber and toe through travel, measured on a car whose points we have |
| Let the road's force work along the path of the contact point, not along the strut as NGP does | That path gives the roll centre of the SAE construction (`chen-tsai-lai-2012-strut-sla-roll-centre`). NGP's strut leans in, so its roll centre comes out below the ground. The same pack cars roll 1.0 to 1.9°/g here and 1.9 to 3.2 there, and ours put more of the load transfer on the front. Their lower arms fall 7 to 13° to the outside, which puts most roll centres at 0.12 to 0.24 m. An average road strut has 25 to 75 mm (same source). | The arm angle or roll centre of a rally strut at ride height |
| Hold the first lower link's outer height while a [multilink](../docs/physical-reference.md#how-an-axle-is-built) steers | Holding the hub instead would take away the lift from steering. One published front axle, [an Audi A4's](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs), has its spring on that link. That a constant height is a constant spring length is a guess. | Where the spring stands on the car, or its wheel's lift through lock |
| Keep suspension compliance experimental: only for an axle with data of its own | A front mode guessed for the GT86 costs our cars 6 to 11 % of side acceleration at the same steering, a milder one 1 to 2 %, so no single value fits all. A measured axle gave 0.16 mm/kN sideways (`jing-2017-kinematic-compliance-test`), and its toe depended on the steering assistance. A WRC car's rear wheel turned less than 0.1° under 5 kN (`croft-white-2006-cranfield`, fig. 4.23). The two legs of a wishbone share its ball joint: as separate rods they miss the toe of [two simulated axles](../crates/rerbr-car-physics/tests/bushings/race.rs) by four times. The five-link rig stays [unexplained](physical-realism.md#misses-no-row-holds). | Hub movement, toe and camber against load on one car, with its spring and rack held in a known way |
| Keep pack brake torques and bias. 0.1.21 | Group A hardware matches them: Impreza calipers of 38.1 and 41.3 mm (`fia-1993-homologation-a5480-impreza-555`), and Alcon's WRC gravel pair has their area ratio of 1.56 (`alcon-2017-catalogue`). Raising the torque to match one gravel turn would also move lockup and heat. | Hydraulic pressure, disc temperature and deceleration logged together on one car |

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
