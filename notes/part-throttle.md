# Part throttle in Physical

Physical 0.1.62–0.1.63, 2026-12-30. **Keep the nonlinear air path. Confidence in any one car's pedal travel
is low.** Three things can make a car pull hard on a small input. The linkage or ECU can open the
plate quickly, that opening can already pass most of the air at low rpm, and the engine can make too
much torque for the measured pressure. A full-power curve alone cannot separate them.

## What the cars do

The original fleet survey used 0.1.62. The [bench](../crates/rerbr-car-physics/examples/part_load.rs)
uses the car importer, gravel defaults, warm oil, 20 °C, 101325 Pa and a rolling signal to exclude
launch control. It steps the engine at 720 Hz with rpm fixed.
At each speed start closed for six seconds. Compare a step from there with a step after
six seconds flat out and a half-second lift. Clone the same starting state for every pedal. Average the
first 200 ms, first second and final half-second of a six-second hold separately. These are crank
torques. Wheel slip, load, shifts and driver inputs can change the result in a corner.

102 installed RSF packs and all nine ReRBR specs at `rerbr-cars` `9309c94`. 16 pedal positions,
2000 to 8000 rpm in 500 rpm increments, above idle and at least 250 rpm below the limit.
The table gives **median net torque at 30% pedal as a percentage of full torque at that rpm** after
the closed start. The last column also gives the 10th–90th percentile across cars.

| Model classification | Cars | 2000 rpm | 3000 | 4000 | 6000 |
| --- | ---: | ---: | ---: | ---: | ---: |
| No turbo, cable, one plate | 15 | 97 | 90 | 76 | 45 (14–63) |
| No turbo, cable, individual throttles | 22 | 96 | 86 | 73 | 43 (33–58) |
| No turbo, electronic | 8 | 94 | 83 | 68 | 35 (22–41) |
| Turbo, cable | 20 | 80 | 53 | 37 | 19 (9–35) |
| Turbo, electronic | 46 | 81 | 65 | 49 | 35 (17–38) |

At 6000 rpm the groups have 14, 22, 8, 18 and 44 eligible cars respectively. The 037's supercharger is
implicit in its torque curve. The Clio Rally5 falls through to the unknown turbo rule. The four
usable slots in the local NGP archive also lack group metadata and were checked separately.
Their 30% shares at 4000 rpm were 56, 75, 48 and 45% (`mg_zr`, `p_206`, `s_i2003`, `t_coroll`).
Unknown hardware limits what those comparisons mean.

Across 20,112 fleet points torque never fell as pedal increased in the held, 200 ms or one-second
averages. After six seconds the largest residual from the two starting conditions was 2.14% of the
closed-to-full range (Fiesta Mk VIII R2, 3500 rpm, 30%). Short holds differ materially. Our Fabia R5
evo at 3000 rpm and 30% gives 158 N·m in the first second after the lift and 201 held. At 5000 rpm
it gives 130 and 116. The three Physical drives in `rerbr-cars/docs/pedal-response.md` put 220 of
289 pickups at or above 4500 rpm. That describes one driver's use.

The nine ReRBR cars at the same 30% pedal show why both tests matter. The final two columns give
net torque at 5000 rpm, first after a short lift and then held from closed.

| Car | % of full at 2000 rpm | At 4000 | At 6000 | First second, N·m | Held, N·m |
| --- | ---: | ---: | ---: | ---: | ---: |
| Alpine A110 1600S | 97 | 81 | 58 | 111 | 112 |
| Citroën Saxo Super 1600 | 97 | 79 | 46 | 110 | 107 |
| Ford Escort RS1800 | 97 | 81 | 45 | 127 | 129 |
| Ford Sierra Cosworth 4×4 | 87 | 36 | 25 | 127 | 119 |
| Lancia Rally 037 | 92 | 65 | 37 | 134 | 135 |
| Peugeot 205 T16 Evo 2 | 89 | 40 | 19 | 128 | 114 |
| Škoda Fabia R5 evo | 89 | 36 | 28 | 130 | 116 |
| Volvo 242 VOC | 87 | 50 | 29 | 74 | 76 |
| VW Golf II GTI 16V | 95 | 69 | 40 | 103 | 105 |

## Picking up the pedal in our cars

Physical 0.1.63 and all nine specs at `rerbr-cars` `4f8faa7`. **The steady holds missed a surge
when easing back onto the pedal.** The [sweep](../crates/rerbr-car-physics/examples/part_load/modulation.rs)
takes the closed and full holds above, then lifts for 0.3 or 4 s. The shorter time is one driver's median
of 76 coasts in `rerbr-cars/docs/overrun.md`. Raise the pedal input from 0 to 40% in 2 or 0.4 s, then
reverse. Test 2500, 3000, 4000, 5000 and 6000 rpm. The table gives the largest fall from an earlier
peak **while pressing** after the short lift, in N·m. The control disables anti-lag before the pull
with the same engine calibration.

| Fabia R5 evo | Slow, peak → low | Drop | Fast drop | Slow drop with anti-lag off |
| --- | ---: | ---: | ---: | ---: |
| 4000 rpm | 150.6 → 66.4 | 84.2 | 20.3 | 0.2 |
| 5000 rpm | 112.2 → 44.0 | 68.2 | 17.8 | 2.1 |
| 6000 rpm | 86.3 → 28.9 | 57.4 | 14.7 | 2.9 |

At 5000 rpm the slow rise leaves anti-lag at 10% pedal with 182 kPa absolute in the manifold.
As the plate closes and spark recovers over 100 ms, torque peaks near 11% pedal at 103 kPa and
bottoms near 15% at 41 kPa. The four-second lift lets anti-lag expire first. There is no comparable
surge then. This is a history effect. It does not imply less settled torque at 15% than at 11%.

**Fuel returning on overrun** is a separate switch. At 5000 rpm the slow rise from 2.00 to 2.03%
takes the Saxo from −30 to +3 N·m and the Sierra from −36 to +13 in a single tick. MAP changes
by under 0.03 kPa and fuel flow resumes. Hold 1.99 and 2.01% from identical short lifts for 200 ms
and the means differ by 30 and 45 N·m respectively. The Fabia with anti-lag running gives no jump
here and 39 N·m with it disabled. The six fixed-stop cars differ by under 0.1 N·m at this speed.
[Haltech](https://support.haltech.com/portal/en/kb/articles/decel) describes spark retard to smooth
the return from fuel cut. [Link](https://www.akao.co.uk/manuals/Link%20G4%2B%20Manual/antilagretardtable.htm)
allows anti-lag retard to vary with actual throttle position and rpm. These are control options.
Neither threshold nor the size of either transient is measured on these cars.

**On the road** accelerate to 65 km/h on level tarmac, pull in third at 60% to at least 5200 rpm
with the clutch locked, lift for 0.3 s and run each ramp on soft Pro tyres. Average the sum of the
four tyres’ longitudinal forces in successive 50 ms windows from pickup. The Fabia starts at 5062 rpm.
During the slow rise it pulls with 1890 N at 11.5% pedal and 787 N at 15.5%. Clutch torque falls
from 93 to 43 N·m. The car keeps accelerating. The fast ramp cuts the largest force drop to 250 N.
With anti-lag suppressed throughout a separate drive, pickup starts at 5068 rpm and neither ramp
loses force while opening. The largest drop on any other ReRBR car is 16 N on the Sierra.

### How often the pedal moves this slowly

Local [replays](../crates/rbr-recording/src/replay.rs) across Physical versions give device inputs.
Engine speed, boost and torque in this test are simulated. Of 745 files, 117 last starts on the nine
native specs gave at least ten seconds of live analogue input. Repeat each [poll](../crates/rbr-recording/src/input.rs)
by its logged substeps at 720 Hz. Skip the first 10 s. Count upward crossings of 10% preceded by
100 ms below it and over 30% in the preceding second. Require 200 ms at or above 10%, no manual
shift command and brake, clutch and handbrake ≤5% from −100 to +300 ms. Keep 500 ms of follow-up,
spacing crossings by at least 600 ms. This misses brief corrections and hovering across 10%.

- Of 3473 pickups in 114 drives, 30 took at least 50 ms to reach 15% pedal and six took at least
  250 ms, the two ramp times. On the Fabia (441 pickups, 17 drives), nine and two respectively.
  The Fabia median was 9.7 ms. The slow ramp is a stress test.
- Feed the current Fabia engine the last 300 ms of each input before the crossing and the next
  200 ms, after six seconds closed and six at full pedal. Hold 5000 rpm throughout. Of 230 inputs
  ending over one point higher and never falling more than one point from their running maximum,
  199 exceed 50% pedal at 100 ms. Average torque in successive 50 ms windows. Only two inputs
  show a drop over 10 N·m from a preceding peak. The same two do at 4000 and 6000 rpm. Neither
  does with anti-lag disabled.
- The median paired gain from anti-lag over the first 200 ms is **83 N·m** at 5000 rpm. With
  strictly nondecreasing input (174 pickups), 83 N·m and the same two drops. Starting the pull
  at 60% gives 94 N·m on the 230. This compares two simulated histories. The
  strength of ordinary pickup deserves a measured check even when the surge itself is rare.

### Long coasts and steady pressure

For the road columns repeat `rerbr-cars/checks/examples/pedal_response/road.rs` with the realistic
engine only, pedal 0 to 40% in 2.5 point steps. Pull in third to 1500 rpm over target, lift to the
target, then hold for one second on level tarmac with soft Pro tyres. The last 1000 rpm of the coast
alone took 3.1–8.6 s. The first sampled pedal that gained speed brackets the crossover with the preceding
sample. Speed gain rose with pedal in all 18 series (306 runs). Gearing and road load matter here.

| Car | First gain at 3000 rpm | At 5000 | Speed change at 30%, 5000 rpm (km/h) | BMEP at 2500 rpm (bar) |
| --- | ---: | ---: | ---: | ---: |
| Alpine | 10% | 17.5% | +8.44 | 7.8 |
| Saxo | 5% | 10% | +7.72 | 8.1 |
| Escort | 10% | 17.5% | +6.64 | 7.4 |
| Sierra | 5% | 12.5% | +4.97 | 12.8 |
| 037 | 12.5% | 20% | +6.00 | 13.1 |
| 205 | 7.5% | 17.5% | +4.65 | 12.2 |
| Fabia | 5% | 12.5% | +4.14 | 14.1 |
| Volvo | 12.5% | 25% | +1.38 | 9.1 |
| Golf | 10% | 17.5% | +4.39 | 8.5 |

The last column is an independent [engine scorecard](../crates/rbr-engine/examples/engine_scorecard/bench.rs)
test at fixed pressure. At 90 kPa MAP four of the five naturally aspirated engines are close to
the [EPA road range](engine-model.md#against-measured-engines) of 7.8–9.3 bar. The Escort is lower.
Exclude the 037 from that comparison because the curve includes blower work and boost while the
air path does not. At 100 kPa the three turbos all exceed the road range of 7.6–9.3 bar. Their
50/100 kPa torque ratios (Sierra 39%, 205 36%, Fabia 41%) are within the road range of 27–42%.
Check absolute torque per unit air before reshaping a pedal curve. The road data alone cannot
set a rally engine's efficiency or cylinder filling.

## Two controlled checks

**Anti-lag release.** From the same half-second lift, compare 9.99 and 10.01% pedal. At 6000 rpm the
Fiesta Rally2's mean torque over the first 200 ms changes from −52 to +47 N·m. Disable anti-lag before
the pull and it changes from 20.38 to 20.43. On the i20 Coupe WRC 2020 the corresponding pairs are
−46 to +61 and 32.05 to 32.11. Across 407 car/rpm pairs on 52 cars with anti-lag active before pickup
the median jump is 24.2% of the held closed-to-full range (10th–90th percentile 17.1–31.3%).
It rounds to 0.0% with anti-lag disabled and on the 850 inactive pairs.

[The controller](../crates/rbr-engine/src/ecu.rs) ends its kick and firing cut at 10% while spark retard
fades. The two inputs leave it in different states.
[Haltech](https://support.haltech.com/portal/en/kb/articles/anti-lag) documents configurable
arming and air control. The threshold and size of the jump in the rally cars remain guesses. The
[previous WRC ramp check](engine-model.md#open) crossed that region too quickly to resolve the step.

A [moving-car check](../crates/rerbr-car-physics/examples/spin_lift.rs) keeps the tyre forces and
driveline in the loop. Launch in first on flat tarmac, lift fully at 3 s, pick up at 3.5 s, and
hold either side of the threshold. On the Fiesta the two speeds at pickup are both 12.32 m/s.
One second later they are 11.03 and 12.60 m/s, **5.7 km/h apart**. The ReRBR Fabia R5 evo splits
by 4.5 km/h and the ReRBR Golf by under 0.1. These deliberately precise inputs isolate the switch.
In the WRC data below, 8112 upward crossings of 10% met a loose pickup screen. Only 12 stayed
at 9–11% for 0.2 s and none for 1 s. The speed split is an extreme hold. A normal ramp can
traverse the same region between samples.

**Turbo calibration.** The [engine-only RSF reader](../crates/rbr-engine/tests/rsf/mod.rs) drops
zero-torque rows after the first knot. Physical keeps increasing-rpm rows. The
[calibration](../crates/rbr-engine/src/calibrate.rs) uses the knots and intermediate speeds in its
turbine fit without stopping at the limiter. Removing only zeros above the limit touched all 102 imports.
At one or more sampled speeds 32 cars changed by over 10 N·m at 30% pedal. On 27 cars this happened
with a full-power change under 1 N·m at the same speed. Removing the first such zero can also change
the interpolated curve near the limit, so this alone is a poor test of the fit.

**Keep the first zero above the limit and remove only later zeros.** This leaves the input curve
unchanged throughout the usable range. Of 89 imports with such rows, 27 change by over 10 N·m
at 30% pedal, including 23 with less than 1 N·m change at full pedal at the same speed. Four
imports also change by over 10 N·m at full pedal somewhere in the sweep. The most extreme
part-load cases include the following at 4000 rpm. Each pair is stock then refitted.

| Import | 30% pedal, N·m | Full pedal, N·m |
| --- | ---: | ---: |
| Mitsubishi Lancer Evo II Group A | 191.4 → 125.4 | 445.55 → 445.52 |
| Toyota Celica GT-Four RC ST185 | 172.2 → 111.8 | 460.05 → 460.03 |
| Subaru Impreza GC8 555 | 176.7 → 117.6 | 440.05 → 440.05 |

The Evo's fitted turbine area changes from 202 to 450 mm². The [fit](../crates/rbr-engine/src/calibrate.rs)
minimises variation in energy per unit charge over the supplied speeds. This disproves the assumption
that unreachable rows are harmless. Neither calibration has measured turbine area or part-load torque
to decide which is closer to reality. The ReRBR specs had no such zeros.

## Sensitivity to the same curve sampled differently

The [knot check](../crates/rerbr-car-physics/examples/part_load/knots.rs) compares piecewise linear
input curves at the union of their knots plus idle and the limiter. This bounds the difference over
that interval, including float rounding. Refit each time. Count a car if any tested rpm changes by
over 10 N·m. The last column requires a change under 1 N·m at full pedal at the same rpm.

| Trial on 102 imports | Largest input change (N·m) | Cars at 30% | At full | At 30% with full nearly unchanged |
| --- | ---: | ---: | ---: | ---: |
| Shift every interior point by −0.01 or +0.01 rpm | 0.0144 or less | 8 | 1 | 8 |
| Split each segment at its midpoint | <0.00002 | 11 | 6 | 6 |
| Keep through the first point at or above the limit | 0 | 31 | 5 | 27 |

On the nine ReRBR cars (106 speed pairs), either shift changed output by under 0.003 N·m at
both pedals. Even the largest effects of splitting and trimming were only 1.16 and 1.21 N·m.
The Fabia retained 1 or 14 exact knot speeds on the fitting grid depending on shift direction,
yet its fitted turbine area barely moved. Counting missing knots alone overstates the problem.

Two controls on the [calibration](../crates/rbr-engine/src/calibrate.rs) at 3000 rpm and 30% pedal
separate different causes. Both used isolated builds with their own caches.

- Fiesta Mk VIII R2, +0.01 rpm. The 250 rpm grid keeps the lower of two points less than 1 rpm
  apart. A retained point can lose exact knot membership. In `size_turbine` alone, accept a knot
  within 1 rpm instead. The fitted area then stays at 246 mm² and the change from 115.9 to 168.1 N·m
  falls below 0.001 N·m. Changing only `hold_off_boost` leaves the jump intact.
- Audi quattro A1, −0.01 rpm. Neither change, even together, prevents the shift from 92.2 to 134.1 N·m.
  Moving **only** the knot exactly at idle just below it reproduces the shift and the change in fitted
  turbine area from 224 to 187 mm². The fit samples from idle up. Full torque moves less than 0.03 N·m.
  A tolerance on exact membership alone leaves this boundary sensitive.

## Mechanical throttles

- **Early saturation is plausible.** [Khalaf et al., Fig. 2b](https://journal.ump.edu.my/ijame/article/download/5457/2637/32798#page=5)
  measured 904 versus 940 kPa brake mean effective pressure at 50 and 100% opening on a 1.49 L
  Mitsubishi at 2500 rpm, a torque ratio of 96%. Our single cable group gives 99% median (94–99%).
  [Yontar and Doğu](https://www.sciencedirect.com/science/article/abs/pii/S0016236118310019) report
  74% at 25% opening on a Honda at 2800 rpm in a test and modelling study. The same group gives
  83% (48–90%) at 3000. Neither measures pedal travel on a rally car.
- **The linkage matters.** The [Golf A-5295, p. 4](https://historicdb.fia.com/sites/default/files/car_attachment/1601060101/homologation_form_number_5295_group_a.pdf#page=4)
  lists 35 and 52 mm butterflies. Our Golf uses one 1800 mm² inlet. At 20% pedal and 2000 rpm it
  makes 84% of full torque. With the combined 3086 mm² area it makes 94% if both open together,
  61% if the secondary waits. At 30% and 4000 rpm the three results are 69, 87 and 36%.
  For the staged trial the primary followed the pedal. The secondary opened linearly from 30, 50
  or 70% pedal to fully open. Sum `plate_area` weighted by bore area and use `plate_lift` to drive
  the combined inlet. All three schedules agree up to 30% pedal. [Appendix J §255.5.1.8](https://historicdb.fia.com/sites/default/files/regulations/1439544291/appendix_j_1987.pdf#page=38)
  allowed a replacement linkage. The actual cam is unmeasured.
- **Nominal bores.** The [Alpine's two Weber 45 DCOEs](https://historicdb.fia.com/sites/default/files/car_attachment/1759327201/homologation_form_number_624_group_4.pdf#page=16)
  agree with four 45 mm butterflies. The [Escort BDG build](https://www.myvintage.be/wp-content/uploads/2016/03/Fiche-technique-Escort.pdf)
  supports 48 mm instead. Neither gives the pedal linkage.
- **Geometry errors need not point the same way.** All nine ReRBR cars default to 1800 mm² before
  the individual-throttle minimum. On temporary specs set `engine.inlet_area` to the sum of circular
  bore areas in m² and recalibrate. At 30% pedal and 4000 rpm the [Sierra 4×4, 56 mm](https://historicdb.fia.com/sites/default/files/car_attachment/1601033401/homologation_form_number_5414_group_a.pdf#page=4)
  goes from 36 to 63% and the [205 T16 Evo 2, 60.1 mm](https://historicdb.fia.com/sites/default/files/car_attachment/1611151201/homologation_form_number_262_group_b.pdf#page=58)
  from 40 to 63%. This changes the whole calibration. Nominal bore alone cannot establish effective
  flow, linkage or boost control. An imported `InletPipeArea_NGP` is also only a proxy.
- **Hardware can change within a class.** [Saxo A-5564, pp. 109–113, 135–137](https://historicdb.fia.com/sites/default/files/car_attachment/1601045701/homologation_form_number_5564_group_a.pdf#page=109)
  shows four 47.5 mm throttles with a further restriction in 2001 and one 60 mm throttle in 2002.
  Our 2001 car uses one fallback inlet. At the same point the default, four unrestricted bores
  (2001 Group A7 as a proxy to select individual throttles) and one 60 mm give 79, 88 and 90%.
  The [two historic race logs](engine-model.md#real-cars-on-track-2026-12-28-scratch-analysis-nothing-changed)
  support a progressive linkage with the right area, with appreciable misses below 15%. Their sensors
  were on the linkage. The pedal exponent remains an estimate. At 20% pedal and 4000 rpm the Saxo
  gives 51%. Scaling effective flow area by the ratio of four 47.5 mm bores to 1800 mm² gives 95%,
  adding the progressive cable law gives 65%, and changing only the linkage gives 5%. All three
  controls keep the original calibration and omit the 34 mm runner restrictions.
- **The Volvo is the closest bore test.** [VOC §3.2](https://vocautoexpertenrly.se/wp-content/uploads/2026/03/Basreglemente-VOC-Autoexperten-Rally-2026-2027-FEB-2026-WEBB2.pdf#page=11)
  requires standard induction. [Volvo's parts list, 1-F01 item 24](https://www.volvo240-260.com/Part%20catalog/Volvo-240-260-1979-1984-parts-catalog.pdf#page=98)
  gives B21E and B23E the same plate 419758-8. [A-5115, p. 4](https://historicdb.fia.com/sites/default/files/car_attachment/1601068501/homologation_form_number_5115_group_a.pdf#page=4)
  lists 54 mm for the smaller engine. Refitting the B23E from 1800 to 2290 mm² with the same linkage
  raises the 30% share at 4000 rpm from 50 to 62%. The shared plate supports the estimate of bore.
  Effective flow and pedal travel are still unknown.
- **The 037 needs a different opening law.** [B-210, 06/01 ET, pp. 57 and 62–65](https://historicdb.fia.com/car/lancia-lancia-rally-151-aro-1995)
  shows two 50.9 × 57.6 mm slide openings and the belt-driven R18 blower. Physical uses four progressive
  45 mm butterflies and includes the blower only in the full-load curve. At 20% pedal and
  4000 rpm the current share is 23%. Scale effective area by the ratio of nominal openings alone and
  it becomes 20%. If slide area instead follows pedal travel to the power 1.6 it becomes 80%, or 97%
  for a direct slide. Feed the chosen fraction through `plate_lift` and undo the model’s progression.
  These isolate geometry with the same calibration. Both slide linkages are guesses.
- **The 205 has another air control.** B-262 pp. 58 and 63 show a regulator upstream of the compressor.
  [André de Cortanze](https://www.motorsportmagazine.com/archive/article/february-2006/60/grand-designs-1986/)
  describes pre-rotation with some throttle under braking and no effect with the throttle fully shut.
  Test a partial lift separately from a full lift. The car's real response cannot be inferred by enabling
  the generic anti-lag system.

## Electronic throttle on a road car

One [GT86 at Fuji](https://github.com/m3rlin45/libxrk/tree/main/tests/test_data/86) logged accelerator
position, throttle position, manifold absolute pressure (MAP) and barometric pressure together.
[The test](../harness/gt86_pressure.py) runs the existing approximate FA20 spec through Physical's
electronic race pedal table, then bypasses only the pedal control by supplying measured plate travel
without adding idle air twice. The Group R2 label selects that table for the trial. The actual car is a
road GT86. Predictions use steady reference air. Errors are mean absolute differences in MAP/barometer,
with one vote per run, at 27.5–42.5% pedal.

| rpm | Runs | From pedal | From plate | Best pedal vs worst plate across assumptions |
| --- | ---: | ---: | ---: | ---: |
| 4500–5999 | 14 | 0.142 | 0.008 | 0.115 vs 0.024 |
| 6000–7299 | 36 | 0.198 | 0.013 | 0.163 vs 0.036 |

The pedal model underpredicts pressure. The airflow calculation with measured plate position works
well here. Use [65 mm nominal](https://www.toda-racing.co.jp/en/new/pdf/1211204fa20bigthrottle_e.pdf)
and sweep 62–68 mm in 3 mm steps. Assume linear travel from 15.98 to 96.35 on the sensor, also try
13 and 19 as zero. Neither the sensor calibration nor the fitted throttle is known. At 5–25% pedal
the zero assumption matters enough to lose the separation. Only two qualifying runs below 3000 rpm.

Use the end of each 0.5 s window at 20 Hz with pedal spread ≤4 points, same gear from second up,
brake and clutch switches off. Take channel medians per run within each bin, splitting on gaps over
four sample indices. At ≤2 points the higher-speed bin retains 11 runs and errors of 0.192 and 0.017.
This tests transfer of the pedal map and pressure prediction. It gives no crank torque measurement.

## WRC stage data

The [electronic pedal table](engine-model.md#throttle-enginers-ecurs) was fitted to 2017–21 WRC acceleration.
This is a consistency check on overlapping data. The [archive](https://rallydatajunkie.com/visualising-wrc-telemetry-data/telemetry-data-along-a-stage.html)
calls the channel `throttle`. Treating it as pedal travel is an assumption. España 2018 and 2019 plus
Finland 2021 give 393 driver-stage files. Use 0.45–0.62 s windows with gaps ≤0.35 s, one gear, no brake
and throttle spread ≤6 points. Restrict comparisons to the interval between the first and last sustained
pulls (≥97%, gears 2–5, over 80 km/h, 1800–8700 rpm, lateral acceleration ≤1 g in magnitude).

- Below 4000 rpm (2000–3999, gears 2–5, ≥30 km/h, 5–<95%, lateral ≤0.5 g), only **14 of 32,457**
  samples fall inside. 32,211 follow the last pull. The [Fabia R5 evo manual, pp. 49, 52–53](https://www.scribd.com/document/695366440)
  distinguishes road and stage pedal response and anti-lag. The [i20 R5 manual, pp. 32, 37, 40](https://www.scribd.com/document/745337316)
  describes pedal, throttle and boost targets separately. Neither identifies the WRC cars' mode here.
  Exclude the tails from calibration.
- For the pickup screen count rises from below 10 to at least 10% between pulls, from 4500 to
  7499 rpm, ≥50 km/h, gears 2–5, same gear and brake off at pickup, at least 30% within the
  previous 3 s. Follow the same gear without braking, allowing sample gaps up to 0.21 s.
  All readings in this screen are integer percentages. The channel cannot distinguish 9.99 from 10.01%.
- At or above 4000 rpm retain the [existing references](../harness/rally_wot.py) in gears 3–5, ≥70 km/h,
  lateral ≤0.5 g. Require 40 closed samples per gear and 40 full samples per gear and 250 rpm band.
  Only fourth and fifth qualify. Normalise acceleration between those means. Compare against
  `(T − Tclosed)/(Tfull − Tclosed)` at each observed rpm and throttle on the 2020 i20 Coupe WRC.
  Interpolate the shares by pedal or by plate for the 1:1 alternative.

| 5500–7499 rpm | Files / samples | Observed | Physical | Linear torque | 1:1 plate | Observed − Physical, 90% interval |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 5–<25% | 8 / 13 | .351 | .192 | .184 | .200 | +.037 to +.396 |
| 25–<45% | 15 / 35 | .462 | .491 | .371 | .614 | −.193 to +.151 |
| 25–<75% | 72 / 177 | .773 | .728 | .559 | .858 | −.063 to +.160 |

The 25–75% mean absolute errors are 0.613, 0.654 and 0.610 for Physical, linear torque and direct
plate. Physical minus linear is −0.040 (90% interval −0.060 to −0.021), versus direct plate +0.003
(−0.011 to +0.017). The data favour a nonlinear response and leave both plate maps plausible.
Means weight samples. Resample whole files 2000 times with the endpoints fixed. Acceleration includes
slope, changing load, wheel slip, timing errors and different cars. Values can fall outside 0–1.
Files share roads and drivers. The lightest bin is too small to settle the 10% transition.

## What to resolve first

1. On our Fabia measure the handover from anti-lag to normal spark and airflow. Compare both pedal
   rates with plate, boost, manifold pressure and acceleration through 10–20%. On the Saxo and Sierra
   check how quickly fuel returns. A smooth steady map cannot settle either transient.
2. Make the turbo fit insensitive to sampling and redundant trailing rows. Keep the knot needed for
   interpolation near the limit. Check peak power, part load, spool and braking before adopting a fit.
3. For each car establish the fitted throttle count, effective area and linkage or ECU mode. A sweep on
   load with pedal, plate, rpm, MAP, boost and torque together would distinguish errors in each step.
   Include 1500–3500 rpm. The [EPA pressure comparison](engine-model.md#against-measured-engines)
   flags excessive torque per unit pressure on road-turbo evidence. On the Physical Fiesta Rally2 at
   2500 rpm and 100 kPa the scorecard method gives 14.0 bar mean effective pressure against 7.6–9.3
   on road turbos. It cannot by itself establish the right value for a rally engine.

## Reproduce

Run from the repository root in Bash with the local RSF install, ReRBR car sources, NumPy and the
named public logs available. Each fleet CSV holds one car. `--sensitivity` recalibrates from temporary
in-memory copies. The summary checks the original full and 30% values match across both passes.
The other outputs are separate CSV tables. Pair each `--knots` trial with stock at matching rpm.
For `--modulation` and `--road` tick 1 starts the pedal movement at 720 Hz. Use the first half of each
ramp for pickup and compute the largest fall from the running maximum. Pressure is absolute.

~~~bash
source scripts/dev-env.sh
cargo build --release -p rerbr-car-physics --example part_load --example spin_lift
export out=$(mktemp -d /tmp/rerbr-pedal-XXXXXX)
export RBR_ENGINE_CACHE="$out/cache"
printf '%s\0' "$RBR_RSF"/rsfdata/cars/*.zip ~/Projects/rerbr-cars/cars/*/car.json |
  scripts/heavy.sh xargs -0 -P 8 -n 1 bash -ec '
    key=$(basename "$1")
    if [ "$key" = car.json ]; then key=$(basename "$(dirname "$1")"); fi
    target/release/examples/part_load --csv "$1" > "$out/$key.csv"
    target/release/examples/part_load --sensitivity "$1" > "$out/$key-fit.csv"
    target/release/examples/part_load --knots "$1" > "$out/$key.knots"
    if [ "$(basename "$1")" = car.json ]; then
      target/release/examples/part_load --modulation "$1" > "$out/$key.mod"
      target/release/examples/part_load --road "$1" > "$out/$key.road"
    fi
  ' run
python3 -IB harness/part_load.py "$out"/*.csv
python3 -IB harness/rally_wot.py pedal ~/rerbr-dev/wrc-telemetry/{espana-2018,espana-2019,rdj-finland-2021/x/2021_secto_Rally_Finland} \
  --model "$out/Hyundai_i20_Coupe_WRC_2020_ngp6.zip.csv"
python3 -B harness/gt86_pressure.py
python3 -B harness/gt86_pressure.py --span 2
for pedal in 0.0999 0.1001; do
  target/release/examples/spin_lift "$RBR_RSF/rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip" realistic 0 "$pedal" |
    awk '$1 == 3.50 || $1 == 3.70 || $1 == 4.50'
done
~~~
