# Part throttle in Physical

Physical 0.1.62–0.1.69, 2026-12-31. **Keep the nonlinear air path. Confidence in any one car's pedal travel
is low.** Three things can make a car pull hard on a small input. The linkage or ECU can open the
plate quickly, that opening can already pass most of the air at low rpm, and the engine can make too
much torque for the measured pressure. A full-power curve alone cannot separate them.

## Decisions for the nine ReRBR cars

**Keep the three cable updates. No further pedal remap is justified by these data.**
The 2001 Saxo has four throttles where Physical selected one. Since 0.1.68 it, the Escort and the
Alpine have [their own runners](#individual-throttles-since-0168). The Fabia surge came from
[anti-lag control](#anti-lag-release-in-0167), revised in 0.1.67. Since 0.1.69 every car
[states its hardware](#the-037s-slides-since-0169) and none takes it from its group and year.

Physical 0.1.66 (`80467cf02`), car specs `e5a8aae`. The Saxo, Escort and Alpine are at 0.1.68, the 037 at 0.1.69. The table uses **30% pedal** throughout.
The first two numbers are simulated crank N·m at 4000 rpm [on the bench](#what-the-cars-do).
The last two are km/h **added over continued coasting** in one second in third, from the indicated
rpm. In `rerbr-cars` run `target/release/examples/pedal_response --road --full-approach` on each
spec, read the `realistic` rows. Accelerate to 1500 rpm above target on level tarmac, lift and
reapply as the car crosses the target. Each car has its own gearing and time off throttle.

| Car | Held | First 200 ms | 3000 | 5000 | Decision |
| --- | ---: | ---: | ---: | ---: | --- |
| Sierra RS Cosworth | 273.7 | 189.5 | 11.93 | 10.51 | Keep 56 mm. Treat direct travel and spring-only boost control as separate estimates. |
| Golf II GTI | 92.6 | 77.9 | 7.28 | 5.41 | Keep staged 35/52 mm. The second plate's 20° start remains an estimate. |
| Volvo 242 VOC | 85.1 | 71.3 | 5.86 | 4.01 | Keep the 54 mm drum and rod estimate. The near-stop check supports progression. |
| Fabia R5 evo | 150.6 | 190.4 | 9.02 | 6.96 | Keep the pedal map. Change how anti-lag releases the stored charge. |
| 205 T16 Evo 2 | 148.2 | 145.1 | 9.49 | 7.60 | One 48 mm plate, a guess for the 60.1 mm plate behind the regulator, until inlet regulation is represented. Reject the bore-only change. |
| Rally 037 Evo 1 | 240.3 | 231.8 | 15.38 | 15.12 | Two plates of the slides' area before one plenum. Their travel is a guess. Keep the blower implicit in the torque curve: a slide alone cannot represent bypass flow. |
| Saxo Super 1600 | 107.6 | 104.7 | 11.16 | 10.90 | Four 47.5 mm throttles, each on its own runner. The 34 mm restrictions are left out. |
| Escort RS1800 | 113.2 | 107.1 | 8.65 | 8.96 | Four 48 mm throttles, each on its own runner. Direct travel is a guess. |
| Alpine A110 | 96.9 | 92.1 | 10.53 | 10.13 | Four 45 mm throttles, each on its own runner. Direct travel is a guess. |

Removing only `engine.cable_throttle` in copies with the **same current setup** gives 8.17,
7.49 and 4.73 km/h at 5000 rpm on the Sierra, Golf and Volvo. The changes are +2.35, −2.08
and −0.72 km/h. Maximum held full-pedal difference across speeds is 0.38 N·m. The
[sampling checks](#sensitivity-to-the-same-curve-sampled-differently) on current specs move
30% and full torque by at most 1.09 and 1.58 N·m. The larger sensitivity on imports remains
a calibration problem. It cannot explain these three changes.

### Individual throttles since 0.1.68

[The model](engine-model.md#individual-throttles) lets each cylinder draw through its own throttle during its intake
stroke and moves the shafts straight with the pedal. **Light pedal pulls more than before and the middle of the pedal less.** Full
pedal is the same. Held crank torque in N·m from closed, before → after, at the bores above.

| Car | 4000 rpm, 10% | 20% | 30% | 50% | 6000 rpm, 10% | 30% | 50% |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Saxo | 18 → 43 | 75 → 75 | 117 → 108 | 142 → 138 | −6 → 43 | 87 → 94 | 159 → 150 |
| Escort | −1 → 44 | 66 → 77 | 134 → 113 | 162 → 152 | −22 → 48 | 106 → 105 | 216 → 172 |
| Alpine | −1 → 39 | 59 → 66 | 121 → 97 | 145 → 134 | −17 → 35 | 96 → 79 | 158 → 129 |
| 037 | −5 → 68 | 60 → 98 | 171 → 137 | 253 → 212 | −27 → 40 | 101 → 109 | 246 → 177 |

- The Saxo went from one inlet of 1800 mm² to four throttles, the others from `pedal^1.6`. The 0.1.66 pickup figures
  in the table above were 11.75 / 11.34 (Saxo), 9.63 / 9.94 (Escort), 12.18 / 11.97 (Alpine) and 12.43 / 9.62 (037) km/h.
- No ramp of [the sweep](#picking-up-the-pedal-in-our-cars) or on the road loses force while pressing, before or after. The
  Saxo's fuel still returns in one step just above 2% pedal. In the slow sweep the step grew from 36 to 46 N·m.
- **The 037 moved without better evidence**, as its class gave it a throttle per cylinder. It has had
  [its own intake](#the-037s-slides-since-0169) since 0.1.69.
- Of the 102 RSF packs 19 without a turbo and with a throttle per cylinder move, the other 83 keep every figure. At 4000 rpm the
  median share of full torque at 10, 20, 30 and 50% pedal goes from −2, 28, 72 and 97% to 25, 38, 56 and 85%. Full pedal
  moves by at most 0.06 N·m and torque never falls as the pedal opens.

#### Individual throttles against the race logs

[The comparison](../harness/runner_check.py) sets the live engine against the [eight Revs files](#individual-throttles-and-restrictions-in-series),
the recorded linkage as shaft travel. Mean absolute error in share of a full pull at 0.4 g and ±250 rpm.

| Car | Windows | 0.1.66 | 0.1.68 | 12–20% open | 20–30% | 30–45% | 45–60% | 60–80% |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Corvette Grand Sport, 8 × 58 mm | 274 | .173 | .088 | .038 | .041 | .032 | .123 | .097 |
| Ferrari 250 LM, 12 × 38 mm | 73 | .129 | .066 | .131 | .043 | .019 | .023 | .025 |

Every band improved on both cars. What is left has a sign: the Corvette pulls less than ours from 45 to 80% (.69 against .81
and .83 against .93) and the Ferrari less at 12–20% (.20 against .33). The same logs led to
this choice of pulses and travel, so they are no independent proof, and they never saw the pedal. The bands' windows overlap
and some hold two runs.

### The 037's slides since 0.1.69

[B-210, 06/01 ET, p. 57](https://historicdb.fia.com/car/lancia-lancia-rally-151-aro-1995) gives two slide openings of
50.9 × 57.6 mm, and its blower's two outlets measure 50 × 57 mm (p. 64). The slides stand
[downstream of the blower](https://www.lanciarally037.com/corsatecnica.htm), before one plenum. The car now has two plates of that area, 61.1 mm each, in place of the four 45 mm runners its group gave it. **The
size and the layout are the form's. How far the slides open for a given pedal is a guess.** Held crank torque in N·m:

| Layout, 4000 rpm | 10% | 20% | 30% | 50% | 100% |
| --- | ---: | ---: | ---: | ---: | ---: |
| Four 45 mm runners, 0.1.68 | 68 | 98 | 137 | 212 | 263 |
| **Two plates, straight with the pedal, 0.1.69** | 71 | 195 | 240 | 259 | 263 |
| Slide area straight with the pedal | 227 | 254 | 259 | 261 | 263 |
| Slide area with pedal^1.6 | 70 | 206 | 246 | 260 | 263 |
| Slide area with pedal² | 11 | 128 | 220 | 258 | 263 |

- The plates follow the pedal as on our other cars whose linkage is unknown. They open like a slide on a mildly
  progressive linkage. A slide moved straight by the pedal would work almost as a switch.
- The trials ran at 11 : 1. The chosen row has the car's own 7.5 : 1, which takes 11 N·m at 10% and 12 at 20%.
- The blower stays in the full-load curve, and the relief valve on the manifold is left out.
- **The car is harder to hold on a narrow road.** The game's autopilot (`./car drive` in rerbr-cars) takes the open
  stages 178 and 179 about 1% quicker than at 0.1.68, clean at 0.7 and 0.85 of the grip. On the narrow 159, tarmac, it spins in both
  versions, but at 0.8, 0.85 and 0.9 it now gets stuck or rolls, and at 0.1.68 it finished all three. It presses the same
  pedal for a corner's exit and gets more torque. That shows what the guess costs, not whether it is right.
- The other eight cars state what their group used to give them, with better numbers where a source had one. Across 2000 to
  8000 rpm and every pedal position their held torque moves by at most 5.8 N·m, and by 0.4 at full pedal. The Golf's does not move.
  Compression changed on the Sierra (8.5 to 7.2), Saxo (11 to 12.5), Alpine and Escort (11 to 11.5) and Volvo (11 to 10).

A pressure on both sides of the slides at part load, or the linkage's drawing, would settle the opening.

### Anti-lag release in 0.1.67

Compare 0.1.66 and 0.1.67 with the same specs and [third-gear test](#picking-up-the-pedal-in-our-cars).
A pedal map cannot tell how much charge is left from the lift. The [controller](../crates/rbr-engine/src/ecu.rs)
keeps the kick through 10%, hands air and cuts back over two pedal points and uses spark timing to
limit work from surplus charge. [Control assumptions](engine-model.md#ecu-ecurs) and
[real ECU comparisons](#what-a-real-anti-lag-comparison-can-decide) leave the actual stage map unknown.

| Fabia R5 evo, simulated | 0.1.66 | 0.1.67 |
| --- | ---: | ---: |
| Largest loss while opening to 40% over 2 s, 50 ms mean wheel force | 1070 N | 0 N |
| Same over 0.4 s | 241 N | 0 N |
| Mean crank torque on [9.99 / 10.01% lifts](#a-short-lift-and-a-slow-return) | −29.5 / +51.4 N·m | −29.5 / −29.4 N·m |
| First 200 ms returning to 40% from those lifts | 151.9 / 73.5 N·m | 147.2 / 147.1 N·m |
| First 200 ms back at full after 0.3 s at 9%, 5000 rpm | 309 N·m | 309 N·m |

The [single low sample](#a-short-lift-and-a-slow-return) changes the next 50 ms by less than
0.01 N·m. The other eight cars give byte-identical `--road` traces. Across our Fabia and the
imported Fabia, Fiesta Rally2, i20 Coupe WRC 2020, Celica ST185 and Lancer Evo IX N4, the
[24 slower openings per engine](#a-mass-error-and-a-separate-control-effect) give **80 → 0** drops
over 10 N·m in 144 cases. A wider air release to 20% added 12.2 N·m at the median on the
recorded inputs. Limiting spark whenever armed also changed a steady 20% hold approached from
full. Require a recent air request instead. The [regressions](../crates/rbr-engine/tests/model.rs)
check the steady hold, a slow return, boost after a partial lift and the handover to overrun fuel cut.

On [230 recorded Fabia pedal inputs](#how-often-the-pedal-moves-this-slowly) with one second of
history at 5000 rpm, the median paired change over 200 ms is +2.3 N·m (−46.1 to +22.7).
The two largest losses remove the old surges. The largest dip within a pickup falls from
26.6 to 6.0 N·m. Anti-lag off gives identical results. These are simulated torques at fixed speed.

**Limits.** Use `--balance` after full load at 3500–7000 rpm every 500 rpm. Hold zero for
0.1, 0.3, 1, 2, 2.5 or 2.8 s, then open to 40% at 5, 10, 20, 40, 60, 80, 100, 150 or 200
percentage points per second. Take whole 50 ms means starting at the first increase.
Drops above 10 N·m fall from 309 to three in 432 runs. All three are at 6000–7000 rpm after
2.8 s at the slowest rate. Fuel returns around 2%, followed by a loss of up to 12.53 N·m by
6%. This separate overrun effect also occurs with anti-lag disabled. For the four shorter lifts,
step to either side of 10, 11, 12, 20 and 30% by 0.01 percentage point. The largest split over
200 ms falls from 134.33 to 3.04 N·m across 160 pairs.

### What distinguishes the cable estimates

- **Golf.** [The staging range](#cable-linkage-trials) is easier to distinguish at the shafts.
  With the assumed 83° sweeps, rotate the primary 47° from its closed stop. The 20°, 35° and
  50° schedules predict 35.6°, 20.8° and 0° secondary rotation. This test removes the unknown
  pedal-to-primary ratio and idle air.
- **Volvo.** Differentiate the [fixed rod constraint](#volvo-drum-and-rod) at the illustrated
  position. Project the pin velocities onto BC. The shaft/drum speed ratio is about 0.406.
  Using approximate drum-stop and screw moment arms of 158 and 90 pixels, a 1 mm tangential
  stop gap gives 0.23 mm at the screw, inside [AR4's 0.1–0.3 mm](https://www.240.se/litteratur/tp30162_2.pdf#page=100).
  A constant 83/103.1 ratio gives 0.46 mm. This assumes negligible play and one drawing scale.
  It only checks the local slope.
- **Sierra.** [A-5414 §f2](https://historicdb.fia.com/sites/default/files/car_attachment/1601033401/homologation_form_number_5414_group_a.pdf#page=18)
  describes engine management of the wastegate. [CAR's 1991 works drive](https://www.carmagazine.co.uk/features/car-culture/off-his-trolley-shopping-in-a-ford-sierra-cosworth-rally-car-car-archive-march-1991/)
  reports selectable boost. In isolated builds keep the cable and refit with the electronic
  gate command and base duty in `engine::step` and `calibrate`. At 4000 rpm and 35% pedal,
  spring, electronic with full aim and electronic with the existing throttle-dependent aim
  give 372, 375 and 316 N·m held, yet 210, 215 and 211 in the first 200 ms. Neither control
  table is measured on the Ford. Obtain boost setting, gate duty and pressure either side of
  the plate before attributing the middle of the curve to the linkage.

### A short lift and a slow return

In 0.1.66 the Fabia loses **1070 N slow and 241 N fast** in the [third-gear ramps](#picking-up-the-pedal-in-our-cars).
Measure the fall from the previous peak in successive 50 ms means while the pedal opens.
Every other car loses under 5 N. The separate 1.99/2.01% fuel-return test at 5000 rpm gives
46 N·m on the Sierra and 30 on the Saxo. These are first-200-ms differences between steps
from the same lift. They do not measure a fall while opening.

For `--balance` at 5000 rpm start the Fabia at full pedal, ramp down over 72 ticks, hold
360 ticks, ramp to 40% over 72 ticks, hold 72 more. Use zero history ticks and include each
ramp endpoint once. At 9.99 versus 10.01% the 0.5 s lift averages −29.5 versus +51.4 N·m.
The 200 ms starting with the rise average 151.9 versus 73.5 N·m. With anti-lag disabled the
pickup difference falls below 0.05 N·m. Substitute 9.99% for just tick 180 of the 10.01%
hold and the **following** 50 ms mean goes from +21 to −7 N·m. A single tick resets spark fade.

Requiring two successive eligible ticks in `AntiLag::step` in isolation rejects that pulse
but a two-tick pulse restores the error. Slow and fast road losses grow to 1127 and 253 N.
Keep the [rejected taper](#physical-0164-and-a-separate-anti-lag-trial) out too. A release
strategy must preserve both partial-lift engine braking and fast boost recovery. The [manual's
shaft-speed check](#fabia-and-205) also rules out treating simulated shaft rpm as calibrated.

On the **205**, repeat `--balance` at 4000 rpm with 216 ticks at 0 versus 15% after a full pull.
A step to full gives 279 versus 272 N·m over 200 ms. A 72-tick rise followed by 72 ticks
flat gives 217 versus 236. The ordering reverses with how the pedal returns. The nominal 60.1 mm
direct-bore trial raises third-gear pickup at 5000 rpm from 7.60 to 11.01 km/h without modelling
[pre-rotation](https://www.motorsportmagazine.com/archive/article/august-2003/84/205-t16-vs-delta-s4/).
Require the vane command or a paired shaft-speed trace through partial lifts.

On the **037**, the [rolling test](#rolling-full-pedal-in-the-037) repeats in 9.27 s. For the
loaded exit at 160.24 km/h, scaling the published top-speed pair gives 6748 rpm. Direct fifth
and 5.25 final drive give 6919 rpm on nominal 645 mm, 7126 with the
[Classic rolling factor](../data/tyres/classic-tarmac.json) of 0.971 and 7304 with 2.50%
additional driven wheel speed inferred from the locked engine. The test car's fifth and
effective rollout are uncertain. Keep gearing and pedal separate from this discrepancy.

### Do separate runners improve the prediction?

**A 180° intake pulse improved both historic proxies with direct shaft travel.** Adding
pulses to the current progressive law hurts the Ferrari. The same change helps the Corvette
overall but hurts it between 20 and 45% linkage. A universal correction on top of the current
linkage would therefore be a poor choice.

The comparison (`harness/runner_check.py` at `95f84b417`) uses the [eight Revs files](#individual-throttles-and-restrictions-in-series)
and the existing replay specs, including their default cylinder count. Use 12 × 38 mm total
area for the Ferrari, 8 × 58 mm for the Corvette. Keep the same full-pedal charge within each
trial. Use the steady charge-to-torque relation at that rpm to read off torque for a given
fraction of full charge. This estimated the effect on torque before 0.1.68 took on
[direct travel with the 180° pulse](#individual-throttles-since-0168). Both half-sine durations and the runner volumes are guesses.

Mean absolute error in share of full pull. Lower is better. Current uses continuous demand and progressive linkage.
Direct treats the recorded linkage as shaft travel.

| Car, linkage | Windows | Current | Progressive 180° | Direct continuous | Direct 180° |
| --- | ---: | ---: | ---: | ---: | ---: |
| Corvette, 12–80% | 274 | .174 | .072 | .230 | .089 |
| Ferrari, 12–80% | 73 | .132 | .211 | .341 | .072 |
| Corvette, 20–45% | 42 | .140 | .200 | .453 | .036 |
| Ferrari, 20–45% | 26 | .154 | .307 | .262 | .019 |

Use 15 samples at 50 Hz every 100 ms. Require one identified gear from second up, under three
points linkage spread, brake below 3%, lateral acceleration within 0.4 g. Compare drag and
rolling-corrected acceleration to at least five full-pull windows in **other runs**, same gear
within 250 rpm. Overlapping windows are dependent. Giving each run equal weight, direct 180°
versus current still improves .180 → .093 on the Corvette and .124 → .059 on the Ferrari.
The pooled ordering holds at 0.25 or 0.6 g, at 125 rpm tolerance and excluding negative pulls.
Direct 288° gives .147 on each, worse than current on the Ferrari. These logs informed the
earlier linkage estimate, so this is a comparison of assumptions on reused data. A different
car, valve event, throttle sensor mounting or pedal ratio could reverse the result.

At 4000 rpm and 30% input the same calculation with the [individual runner trials](#alpine-escort-and-saxo)
and no separate choke gives the following **estimates** in N·m. The individual inlet trial
uses the current progressive travel and continuous flow. The last column changes both.

| Car | Current spec | Individual inlet | Progressive 180° | Direct 180° |
| --- | ---: | ---: | ---: | ---: |
| Alpine, 45 mm | 120.5 | 120.5 | 54.4 | 98.0 |
| Escort, 48 mm | 133.8 | 139.8 | 69.9 | 116.9 |
| Saxo, 47.5 mm | 117.0 | 129.6 | 63.6 | 109.4 |

On the Escort and Saxo, the bore and intake trials alone increase the 5000 rpm third-gear
gain to 10.77 and 13.32 km/h. The change of sign in the 4000 rpm estimates shows why larger
bores alone cannot decide the correction. Fitting the 2002 single 60 mm inlet gives
106.7 N·m at 20% and 4000 rpm versus 80.1 with the 2001 plate trial. It is the wrong year.

Reproduce at `95f84b417` with `cargo build --release -p rerbr-car-physics --example part_load` and
`scripts/heavy.sh python3 -B harness/runner_check.py` with NumPy, SciPy and the Revs logs.
For the three source-car estimates use its `part_load --runner-map` on the same temporary
specs as `--runner`. At 4000 rpm interpolate the pulse charge by pedal or plate, normalise
to the steady full charge, then interpolate torque by steady charge on the fuelled branch
(omit the zero-pedal fuel cut).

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
native specs had at least 7200 recorded polls and ten seconds of live analogue input.
Repeat each [poll](../crates/rbr-recording/src/input.rs)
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
- Among the original 3473 pickups, require 100 ms below 2% before the last upward
  crossing of 2%. The median time from there to 10% was 15.3 ms on the Saxo (182 cases) and
  13.9 ms on the Sierra (259). Only two on each took at least 50 ms. This selection misses
  feathering that stays below 10% and cannot tell us whether fuel cut was active.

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

## What supplies the torque after a lift

The [air balance](../crates/rerbr-car-physics/examples/part_load/balance.rs) compares stock with
anti-lag disabled before the pull. Both use the same calibration, rpm and pedal samples. At fixed
speed, K (J/kg of fresh air) times air flow (kg/s) divided by crank speed (rad/s) gives potential
indicated torque. Measure the compressor inflow and signed blow-off flow. Add the decrease in
[stored air mass](https://www.grc.nasa.gov/www/k-12/airplane/eqstat.html) in each volume, pV/(RT),
divided by elapsed time. Flow through the throttle cancels. Compare the sum to cylinder flow.
The residual is the discrepancy in equivalent N·m before combustion. The remaining columns account
for spark retard, cut or absent fuel, pumping and friction. Only their sum with the air terms gives
net torque.

**The 83 N·m depends on how much driving precedes the pickup.** On the same 230 inputs at
5000 rpm the median paired gain over 200 ms is 83.0, 96.8, 97.3 and 97.2 N·m using the last
0.3, 1, 3 and 6 s respectively after the full pull. Two drops exceed 10 N·m in every case.
With one second of history, mean manifold pressure at pickup is 169 kPa against 25 with
anti-lag disabled. Mean crank torque is 202.9 N·m against 113.1. The components below are
differences of means in N·m, so they add. Most of the advantage over 200 ms comes from continuing to move air
through the compressor. The stored air matters most in the first 50 ms.

| Interval | Compressor | Vent | Pipe | Manifold | Residual | Combustion | Pumping | Friction | Net |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0–50 ms | 227.5 | −115.5 | 27.2 | 61.5 | 5.0 | −155.3 | 3.0 | −1.8 | 51.6 |
| 0–200 ms | 176.0 | −56.8 | 1.6 | 16.2 | −0.2 | −43.5 | −2.2 | −1.3 | 89.8 |

**Check against ten local Fabia drives on five stages.** Replay Physical 0.1.59 (`bbb4ee092`)
with each saved setup. Six runs on one stage warned of changed car files. All 1,818,695 frame
checks matched. Three independent engines followed the same inputs as the car after shift handling,
including speed, oil temperature and air conditions, with the same resets. The stock copy matched
torque on every one of 1,857,310 engine calls. The others disabled anti-lag or used the alternative
air calculation below. Only the original engine drove the car. This isolates torque at a given speed.
It cannot predict how the driver or the car would respond to a different engine.

Match 200 ms of rising pedal input exactly to the 230 traces above, requiring anti-lag active before
the crossing. From −100 to +300 ms require one gear (2–5), speed ≥10 m/s, clutch engagement ≥98%,
no shift cut and engine throttle within 0.1 percentage point of the pedal. 119 qualify.

- The median gain in the first 200 ms is **90.4 N·m** (10th–90th percentile 38–122). Omit one
  drive at a time and the median spans 86–92. Exclude the six with file warnings and the other
  58 pickups give 96.9. The alternative air calculation changes stock torque by a median −0.3 N·m,
  at most 3.5 either way.
- At fixed 5000 rpm on 0.1.63 with one second of input history the same 119 give 98.9 N·m.
  For the 57 starting at 4500–5499 rpm the replay gives 96.8 against 99.9 fixed. Above that
  band the 48 give 76.0 against 93.3. Holding 5000 rpm can overstate pickup at high revs.
- Seven lose more than 10 N·m in the 50 ms averages while pressing. Four of eight that reach
  the limiter band (7300 rpm) do so with or without anti-lag. Of 111 below it, three lose 31.4,
  26.2 and 10.3 N·m. None of those three loses torque with anti-lag off. The air trial leaves
  the two large drops intact. At 4792–5050 rpm, for instance, mean pedal rises from 14.5 to
  19.5% and torque falls from 114 to 88 N·m. Without anti-lag torque rises from 31 to 43.

**Boost limit.** On those drives above 10 m/s in gear 2 or higher, with ≥98% clutch engagement
and no shift cut, manifold pressure peaked at 249.97 kPa absolute. Pressure before the plate
peaked at 253.9 kPa and exceeded 250 for at most 303 ms continuously. The
[calibration](../crates/rbr-engine/src/calibrate.rs) caps a pressure ratio at 2.5. At reference
pressure that already allows 253.3 kPa. The [FIA Rally2 rule, art. 261](https://www.fia.com/sites/default/files/261_2024.pdf#page=4)
specifies 250 kPa absolute and a pop-off valve on the FIA pipe. Its
[1.65 bar opening test, §5–6](https://www.rfeda.es/docs/2026/reglamentos/00_PCCCTCE/12.1.%20SP_Pop-Off%20valve_V00.pdf#page=4)
uses gauge pressure with tolerance included. The model has a wastegate and a throttle differential
blow-off valve. The model does not simulate the FIA valve separately. These peaks alone cannot validate the control.

### A mass error and a separate control effect

**Through 0.1.63 the turbo intake lost or gained air as temperature changed.** The pipe solve
used the old temperature for both volumes. The engine then solved the manifold again at the
new temperature. The two throttle flows could differ, and the same pressure now represented
a different stored mass. On our Fabia at 5000 rpm after 0.3 s closed, step to 10% and the first 50 ms
residual is 3.26% of cylinder flow, equivalent to +8.59 N·m before combustion. Double and quadruple
the engine rate during lift and pickup with the same 720 Hz pedal input and it is +8.61 and +8.62.

In an isolated trial, take the intercooled temperature from the shaft speed and pressure at the
start of the step, multiply both pressures by new / old absolute temperature to preserve mass,
then use one temperature throughout the solve. Keep the calibration. The absolute residual falls below
0.02 N·m across seven turbos. Net torque in those first 50 ms changes from 75.1 to 74.2 N·m.
This trial also changes temperature timing and the pressures seen by the valves. The net torque
difference measures sensitivity to that choice. It does not measure error against a real engine.

**Controls.** At 4000, 5000 and 6000 rpm, lift from full for 0.1, 0.3, 1 or 2 s. Step to 10, 15, 30
or 100%, or open at 20, 100, 500 or 1000 percentage points/s. Include a lift alone at each speed.
The mass column is the largest absolute change in mean torque in the first 200 ms of these 99 cases
per car, from the step or the upward crossing of 10%. For dips, use the 24 slower openings that
keep rising throughout the next 400 ms. Count falls over 10 N·m from a previous peak in successive
50 ms means. No dip qualifies with anti-lag off.

| Turbo | Mass trial, N·m | Dips, stock | Dips, mass trial | Dips, taper | Fast pickup change with taper, N·m |
| --- | ---: | ---: | ---: | ---: | ---: |
| ReRBR Fabia R5 evo | 2.8 | 20 | 20 | 0 | −7.2 |
| ReRBR Sierra Cosworth | 1.5 | 0 | 0 | 0 | 0 |
| ReRBR 205 T16 Evo 2 | 3.5 | 0 | 0 | 0 | 0 |
| Imported Fabia R5 evo | 3.2 | 19 | 20 | 0 | −7.6 |
| i20 Coupe WRC 2020 | 2.4 | 15 | 15 | 0 | −8.5 |
| Lancer Evo IX N4 | 13.4 | 5 | 5 | 0 | −5.0 |
| Celica ST185 | 1.9 | 4 | 4 | 0 | −4.2 |

**Taper** is a test of the extra throttle opening alone. Multiply the positive difference between
the anti-lag plate minimum and the normal plate target by a fraction falling linearly from one at
closed pedal to zero at 10%. Leave the cut, boost target and spark schedule alone. The last column
gives the median paired change over 200 ms on the 24 faster openings. The Sierra and 205 have
no anti-lag in Physical. On the Lancer the mass trial matters most at 4000 rpm, a 2 s lift and the fastest
opening. Its later overshoot at full pedal survives the taper.

On the 230 Fabia inputs with one second of history the taper removes both dips. The loss of mean
torque over 200 ms ranges from 4.0 to 61.2 N·m with a median of 9.7. The mass trial leaves both
dips and changes torque by a median +0.2 N·m. Doubling spark recovery to 200 ms removes both
but costs 43.0 N·m at the median. Reducing the minimum to 20% of plate travel costs 50.8 N·m. Reducing
the fraction of unburnt fuel burned in the exhaust from 60% to 40% leaves all 99 Fabia outputs
unchanged at the precision reported. The exhaust temperature cap limits the effect on skipped
events. These are sensitivity tests. We have no measured Fabia map to choose among them.

### Physical 0.1.64 and a separate anti-lag trial

Physical 0.1.64 [conserves air](engine-model.md#intake-temperature) and retains the previous anti-lag control.
Compare `c5fc56856` with `fdad200e7`, each with its own fresh calibration. For the third run,
apply only the plate taper above to the corrected engine. Use the same cars, air and pedal inputs.

- Across the seven turbos the largest absolute air discrepancy in a 50 ms window fell from
  30.28 to 0.030 N·m before combustion. The remaining maximum was on the 205, 0.043% of
  cylinder flow. The Fabia’s 8.59 N·m case fell below 0.00001.
- In the 99 cases above the largest change in mean net torque over 200 ms was 2.84 N·m on
  our Fabia, 1.54 on the Sierra, 1.56 on the 205 and 13.37 on the imported Lancer. In the
  steady sweep the three ReRBR turbos changed by at most 0.35 N·m at full pedal and 0.61
  across all positions. The six other ReRBR cars gave identical sweep and third-gear traces.
- On the 230 Fabia inputs with one second of history at 5000 rpm, the correction alone changed
  mean torque over 200 ms by a median +0.16 N·m (range −2.17 to +2.89). Both dips over
  10 N·m remained. Adding the taper removed both, at a median cost of 9.77 N·m and a
  maximum of 59.04. It removed all 64 dips on the 120 slower openings across the five
  anti-lag cars. All anti-lag-off controls and direct steps from fully closed were unchanged.
- In the Fabia [third-gear test](#picking-up-the-pedal-in-our-cars) the largest force drop
  over the slow opening was 1102 N on 0.1.63, 1082 on 0.1.64 and 32 with the taper.
  The fast opening gave 250, 250 and 0 N respectively.

**Partial lifts expose a cost.** After full pedal, hold 9% at 5000 rpm for 0.3 s, then
reopen fully. On the Fabia the taper lowers manifold pressure at reopening from 188 to 53 kPa
and mean torque over the next 200 ms from 309 to 263 N·m. The 9.99 versus 10.01% step after
0.3 s fully closed still splits by 89 N·m with the taper. It leaves the firing cut and spark
switch intact. Across 4000, 5000 and 6000 rpm, 0–9.99% holds (0, 2, 5, 9 and 9.99%) of
0.1, 0.3, 1, 2 and 3.2 s, the largest loss on the Fabia was 121 N·m at 4000 rpm after 2 s at 9.99%.
These are stress cases. Validate the release against paired pedal, plate, spark and pressure
measurements before trading away torque across ordinary pickups.

**Shift check.** Start each ReRBR turbo at full pedal for six seconds at 5000 or 6000 rpm.
Apply the shift cut for 50 or 100 ms while reducing rpm linearly by 20%, with pedal at 0, 5,
20 or 100%. Restore full pedal at the new speed. At 101.325 kPa and 20 or 35 °C, and 80 kPa
and 2 °C, the largest changes from the air correction in the first 200 ms after the cut
were 3.23 N·m in mean torque and 2.41 kPa in peak pipe pressure across 144 simulated shifts. On the Fabia with
5% pedal through the cut, the taper cost a further 13.0 N·m at the median and up to 26.5.
Other shift pedal positions gave identical results with and without taper.

### External check on fast pickup

The [Link example](https://forums.linkecu.com/topic/30814-g5-anti-lag-help/#comment-156082) distinguishes
pedal travel from plate position and blends cut and retard over a short pedal range. A quoted 20–50%
rally throttle position cannot validate a 20% **area** minimum. Our minimum corresponds to 36.7%
of plate travel. A [Volvo S80 study, §6.2 Fig. 27](https://publications.lib.chalmers.se/records/fulltext/143275.pdf#page=52)
found at least 160 kPa absolute before the plate and 0.3 s earlier pressure recovery with torque
reserve during an upshift. Neither gives the Fabia’s calibration or time to torque.

Use the three [WRC archives](#wrc-stage-data) below. Between sustained pulls, require two readings
below 10%, a prior reading over 30% in the second before the lift, 90% within 0.55 s of the last low,
then four readings ≥90% at roughly 100 ms spacing. Require 5000–7499 rpm at pickup, one gear (3–5),
no brake, at least 60 km/h, gaps ≤210 ms and lateral acceleration ≤1.3 g from the last two low readings
through the fourth high. The low spell may span at most 1.5 s. Only **16** qualify on 11 stages,
none below 0.8 g throughout. The separate Finland and Portugal 2016 set yields just one after rejecting
drives whose 16 longest brake events averaged under 0.3 g.

Subtract mean longitudinal g at the last two low readings. Across the 16, divide the mean rise in
the first two high readings by that in the last two. The share is 0.95 (90% interval 0.68–1.45
resampling whole stages). Feed linearly interpolated throttle through the 2020 i20 Coupe WRC at
pickup rpm rounded to 250, using 50 ms averages centred on those readings. The corresponding
torque share is 0.84, 0.69 with anti-lag disabled. Move the model windows by ±100 ms and stock
spans 0.62–0.91. Timing uncertainty exceeds the differences between release strategies. The stage
data cannot establish the strategy or whether the throttle channel reports pedal travel or plate angle.

### What a real anti-lag comparison can decide

**A dip alone cannot decide it.** [Urbański, pp. 48, 60–61 and 82–85](https://bip.polsl.pl/nadania_dr/bartlomiej-urbanski/rozprawa-doktorska_b-urbanski_2024-09-30#page=82)
averaged ten dyno cycles on a Fiesta ST Rally3 engine. Compare the baseline and anti-lag alone,
with the electric compressor off. At 2 s **into the cycle** torque was 206 and 276 N·m respectively,
both peaking at 320 (table 27). At about 1.56 and 1.77 s the orange curves in figures 33–34 give
roughly 283 → 249 N·m as manifold pressure **rises** from 205 to 220 kPa. In our
[slow Fabia pickup](#picking-up-the-pedal-in-our-cars) pressure **falls** through the dip.
The dyno cycle approximates figure 14's rapid opening to full throttle and 3000–5000 rpm rise.
It gives no paired pedal and plate trace through a partial lift.

**Keep the engine map in the comparison.** The [2021 Fabia evo manual, pp. 20, 49 and 52–53](https://www.scribd.com/document/695366440/EVO-User-Manual)
lists sensors for both pressures and turbo speed. In stage mode MAP SW 1 disables anti-lag and
2–5 increase its strength. Hold the separate boost setting fixed. Road mode also changes the pedal
map, fuelling and boost. Check for changes even within stage mode. On the
[i20 N Rally2, pp. 62 and 90](https://hyundairacingparts.com/wp-content/uploads/2026/01/User-Manual-v4-v2-i20n-Rally2.pdf#page=63)
maps 2 and 3 share the stated pedal and cut-off settings with anti-lag off and gentle respectively.
Maps 4 and 5 also change both settings.

**Airflow and delivered torque can be controlled separately.**
[MoTeC GPRP Pro, pp. 59–62](https://assets.motec.com.au/strapi/GPRP_Pro_Setup_and_Tuning_Guide_V1_4_309021de69.pdf#page=60)
can keep enough air flowing for a quick return to power while using cut and ignition timing to
follow pedal demand. [MoTeC GPRP-DI Pro 01.06.1182](https://moteconline.motec.com.au/package/ViewVariant?PackageVariantId=3514&ShowReleaseNotes=False&version=01.06.1182)
can retain more reserve on a short partial lift than on a full lift. This is a strategy to test.
The [Fabia uses Magneti Marelli](https://cdn.skoda-storyboard.com/2019/12/05_Press_Kit_SKODA_Motorsport_SKODA_FABIA_R5_EVO.pdf#page=2).
Its release map remains unknown.

## Two controlled checks

**Anti-lag release before 0.1.67.** From the same half-second lift, compare 9.99 and 10.01% pedal. At 6000 rpm the
Fiesta Rally2's mean torque over the first 200 ms changes from −52 to +47 N·m. Disable anti-lag before
the pull and it changes from 20.38 to 20.43. On the i20 Coupe WRC 2020 the corresponding pairs are
−46 to +61 and 32.05 to 32.11. Across 407 car/rpm pairs on 52 cars with anti-lag active before pickup
the median jump is 24.2% of the held closed-to-full range (10th–90th percentile 17.1–31.3%).
It rounds to 0.0% with anti-lag disabled and on the 850 inactive pairs.

The earlier controller ended its kick and firing cut at 10% while spark retard faded.
The two inputs left it in different states.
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

These comparisons use the original `rerbr-cars` `4f8faa7` baseline. At `abac8b7` the source cars
adopted the Golf's 20° staging, Sierra's 56 mm direct cable and Volvo's estimated drum and rod.
Their travel curves remain estimates. See [the other six cars](#the-other-six-cars) for the next checks.

- **Early saturation is plausible.** [Khalaf et al., Fig. 2b](https://journal.ump.edu.my/ijame/article/download/5457/2637/32798#page=5)
  measured 904 versus 940 kPa brake mean effective pressure at 50 and 100% opening on a 1.49 L
  Mitsubishi at 2500 rpm, a torque ratio of 96%. Our single cable group gives 99% median (94–99%).
  [Yontar and Doğu](https://www.sciencedirect.com/science/article/abs/pii/S0016236118310019) report
  74% at 25% opening on a Honda at 2800 rpm in a test and modelling study. The same group gives
  83% (48–90%) at 3000. Neither measures pedal travel on a rally car.
- **The linkage matters.** The [Golf A-5295, p. 4](https://historicdb.fia.com/sites/default/files/car_attachment/1601060101/homologation_form_number_5295_group_a.pdf#page=4)
  lists 35 and 52 mm butterflies. The original Golf used one 1800 mm² inlet. At 20% pedal and 2000 rpm it
  makes 84% of full torque. With the combined 3086 mm² area it makes 94% if both open together,
  61% if the secondary waits. At 30% and 4000 rpm the three results are 69, 87 and 36%.
  For the staged trial the primary followed the pedal. The secondary opened linearly from 30, 50
  or 70% pedal to fully open. Sum `plate_area` weighted by bore area and use `plate_lift` to drive
  the combined inlet. All three schedules agree up to 30% pedal. [Appendix J §255.5.1.8](https://historicdb.fia.com/sites/default/files/regulations/1439544291/appendix_j_1987.pdf#page=38)
  allowed a replacement linkage. The actual cam is unmeasured.
- **Nominal bores.** The [Alpine's two Weber 45 DCOEs](https://historicdb.fia.com/sites/default/files/car_attachment/1759327201/homologation_form_number_624_group_4.pdf#page=16)
  agree with four 45 mm butterflies. The [Escort BDG build](https://www.myvintage.be/wp-content/uploads/2016/03/Fiche-technique-Escort.pdf)
  supports 48 mm instead. Neither gives the pedal linkage.
- **Geometry errors need not point the same way.** All nine original cars used 1800 mm² before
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

### Hardware checks on the nine ReRBR cars

The [bores above](#mechanical-throttles) describe the passage at the plate. A choke in series, a
second plate in parallel and the pedal linkage have different effects. Evidence by car follows.

- **Golf.** [Pierburg SI 0072, p. 2](https://www.lott.de/media/documents/tecdoc_service_informationen/20323990_service_information_15457638601181.pdf#page=2)
  distinguishes simultaneous from staged plates. A staged secondary starts after 20–50° of primary
  opening across applications. Neither the engagement angle nor the cable travel is known on the
  works Golf. On an [Audi 35/52 mm body](https://20v-sauger-tuning.de/drosselklappenbearbeitung.htm)
  Mt-tec reports 399 kg/h at 1 kPa pressure drop with the primary wedge and 444 without. At reference
  air, assuming full opening, the same nominal bores with our 0.80 discharge coefficient pass 303 kg/h.
  The [linear approximation](../crates/rbr-engine/src/gas.rs) above a pressure ratio of 0.98 matters
  here. Continuing the isentropic equation gives 434 kg/h. Bench air, opening and the Golf casting
  are unconfirmed. This cannot set the Golf's coefficient.
- **Volvo.** [Volvo TP 30162/2, AR1–4](https://www.240.se/litteratur/tp30162_2.pdf#page=99)
  shows a cable, drum and adjustable rod. The two stop checks and the 0.1–0.3 mm gap with a 1 mm
  gauge at the drum constrain setup. [Drawing 33396, pp. 419–421](https://www.volvo240-260.com/Part%20catalog/Volvo-240-260-1979-1984-parts-catalog.pdf#page=420)
  shows drums 1219574 and 1306959 with the same rod 944728. Neither source gives angle halfway through pedal travel.
- **Alpine and Escort.** [Alpine B-14](https://www.loutrel.org/Bibliographie_files/MR_Alpine_Renault_A110.pdf#page=23)
  gives 38 mm chokes for the 1596 cm³ Group IV 1600 GS, a comparison for our 45 mm Webers.
  [The works tarmac Escort](https://www.motorsportmagazine.com/archive/article/january-1976/43/timo-makinens-tarmac-devoloped-escort-rs-1800/)
  supports 48 mm Webers. See also the 42 mm choke evidence and adjustable linkage in
  `rerbr-cars/cars/ford-escort-mk2-rs1800-gr4/sources.md`. Replacement
  [45 DCOE](https://www.vgs-motorsport.com/files/45-DCOE-152-2021-web.pdf#page=3) and
  [48 DCO](https://www.vgs-motorsport.com/files/48-DCO-2SP-2021-web.pdf#page=3) plates marked
  78° suggest testing a 12° closed angle in our convention against the assumed 7°. Neither kit establishes a works linkage.
- **Saxo.** [A-5564, §327p](https://historicdb.fia.com/sites/default/files/car_attachment/1601045701/homologation_form_number_5564_group_a.pdf#page=112)
  constrains each runner to 34 mm maximum over at least 3 mm through 2001. Keep that restriction
  separate from the four 47.5 mm plates. The 2002 single plate belongs to a different kit.
- **Sierra and 205.** [A-5414, pp. 4, 18 and 20](https://historicdb.fia.com/sites/default/files/car_attachment/1601033401/homologation_form_number_5414_group_a.pdf#page=18)
  distinguishes the 56 mm plate from the 35.5 mm compressor outlet and 55 mm intercooler connections.
  [Motor Sport on the 205](https://www.motorsportmagazine.com/archive/article/august-2003/84/205-t16-vs-delta-s4/)
  describes the pre-rotation regulator changing from a pedal link to electronic control by throttle
  angle and charge temperature on the E2. This does not establish an electronic main throttle.
  [Boudy's patent](https://patents.google.com/patent/US4471616A/en) describes reducing compressor
  work by swirling the incoming air at low load. Measure shaft speed as well as boost on a partial lift.
- **037.** [B-210, pp. 63–67](https://www.kitsdefibra.com/pdf/ficha-homologacion-fia-lancia-037-rally-grupo-b-numero-210.pdf#page=64)
  also shows rounded 50 × 57 mm blower outlets. Keep these apart from the two slide windows and
  the later 1984 variant. Changing the opening law alone leaves the blower unmodelled.
- **Fabia.** The [evo manual, pp. 66–67 and 85](https://www.scribd.com/document/695366440/EVO-User-Manual)
  identifies body 6VT 133 062 and warns of substitute values on sensor faults. No verified bore
  or stage pedal table. Check fault status alongside the [selected map](#what-a-real-anti-lag-comparison-can-decide).

### Cable linkage trials

**Measure the Golf at two loads.** At 20% pedal and 4000 rpm every staged trial keeps the second
plate shut. At 50% and 6000 rpm the early and late trials separate, though the middle trial overlaps
both. The table gives simulated steady manifold absolute pressure in kPa at reference conditions.
Ranges show the spread across the assumed linkages and effective areas below.

| Golf linkage | 20% at 4000 rpm | 50% at 6000 rpm |
| --- | ---: | ---: |
| Current 1800 mm² | 48.5 | 84.9 |
| 35 and 52 mm together | 55.3–82.9 | 91.7–97.0 |
| Second starts after 20° of primary travel | 23.1–38.3 | 81.0–93.3 |
| After 35° | 23.1–38.3 | 57.4–83.5 |
| After 50° | 23.1–38.3 | 51.5–70.7 |

First record pedal and both shaft angles stop to stop, opening and closing. Check for slack and
hysteresis. Use those curves to predict the loaded holds before inspecting pressure or torque.
Record barometric pressure, air temperature, rpm, MAP and crank torque together. If the linkage
matches but pressure misses, check effective area and intake losses. A torque miss with matching
pressure points further downstream. Reserve a pickup after a lift as an independent test.

On temporary copies at `rerbr-cars` `4f8faa7`, set primary travel at 30% pedal to 25, 30 or 35%
and interpolate linearly to both stops. Assume 83° total travel. The secondary opens linearly in
primary travel from engagement to full opening. Apply 90, 100 or 110% of nominal flow area by
scaling every diameter by the square root of that factor. Both sweeps are guesses. The effective
area sweep tests uncertainty in a common discharge coefficient. It cannot represent a wedge
on the primary alone. Recalibrate each spec.

At nominal area and 30% pedal, the three torque columns use the 4000 rpm bench. The 200 ms
mean follows a half-second lift. Road force is the four tyres' longitudinal sum averaged over ticks
199–234 of the [fast pickup](#picking-up-the-pedal-in-our-cars) in third, near 30% pedal at
5056–5156 rpm. The Golf primary follows the pedal directly here.

| Case | Held, % of full | Held, N·m | First 200 ms, N·m | Road force, N |
| --- | ---: | ---: | ---: | ---: |
| Golf current | 69 | 127 | 112 | 1488 |
| Golf together | 87 | 160 | 150 | 2520 |
| Golf after 20° | 50 | 93 | 78 | 731 |
| Golf after 35° | 36 | 66 | 54 | 511 |
| Golf after 50° | 36 | 66 | 54 | 506 |
| Volvo current | 50 | 107 | 91 | 833 |
| Volvo 54 mm, 25% travel | 47 | 101 | 85 | 756 |
| Volvo 54 mm, 30% travel | 62 | 135 | 118 | 1228 |
| Volvo 54 mm, 35% travel | 74 | 160 | 144 | 1714 |

The Volvo's estimated bore with a slower linkage can cancel the expected gain. Measure pedal,
drum and shaft together before changing the car. Neither car supplies a measured travel curve.
The [trial generator](../harness/cable_throttle.py) leaves the source cars untouched.

**Keep idle control fixed.** The [checks' Golf](../docs/cars.md#the-checks-car) 1.0.0 lacks the
source Golf's `engine.idle_control = stop`. Removing only that field selects ECU control on
our car. The imported Golf has a separate [folder rule](../crates/rbr-engine/src/class.rs).
At 20% pedal and 4000 rpm with the original inlet, held torque moves from 65.9 to 67.4 N·m
but the first 200 ms after a lift move from 54.1 to 77.5 N·m. With direct primary travel and
20° staging the same change moves that pickup from 17.0 to 40.5 N·m and reproduces the checks'
car's staged bench CSV exactly.

Across 54 trials and 10,080 holds, pressure and held, 200 ms and first-second torque rose with
pedal at every sampled speed. Full held torque matched the original to 0.001 N·m. Closed torque
changed by at most 0.052 N·m. Simultaneous plates and one equal-area bore gave identical bench
and road CSVs. Without the new field all 20,112 fleet rows and 34,992 road rows for our nine
cars matched the previous engine byte for byte.

### The competition Golf

The [VW Motorsport Group A kit, pp. 20–21](https://www.type17.net/type17_infos/doc/golf_2/Golf_2_Group_A.pdf#page=20)
lists a lever 532 250 00 and a twin cable bracket 027 103 573 SP, items 14–15. Two cable seats
do not establish independent operation of the butterflies. The [1986 road KR catalogue](https://oemwolf.com/volkswagen/local_market/golf/1986/engine/intake_system_and_fuel_rail_page_3.html)
lists body 027 133 063 BA and switch 027 133 061 A. Neither source gives secondary engagement.

Mechanical injection alone cannot decide idle control. [Haynes 1081, 4C fig. 1.0b and §§3–6](https://files.samantaz.fr/useful_knowledge/car_repair_manuals/VW/revue-technique-volkswagen-golf-jetta.pdf#page=123)
shows both overrun valve 18 and idle stabiliser 20 on the road KR. The idle hose goes to the
cold-start injector adapter. In the competition kit the injector remains but flange 26 has no
visible hose branch. A fixed stop is plausible. This later kit, with 1989 technical memos, cannot
confirm deletion of either valve on the 1987 car. Keep the two questions separate.

Repeat the [linkage trials](#cable-linkage-trials) with both `engine.idle_control` settings on
the source Golf. Across 37 matched pairs both pressure tests still separate the extremes.
At 4000 rpm and 20% pedal the staged bodies give 23.05–39.02 kPa, original 48.46–49.15
and simultaneous 55.28–83.15. At 6000 rpm and 50%, the 20° and 50° schedules still differ
by at least 10.0 kPa.
Check the last 50 ms of the 0.3 s lift too. In third near 5050 rpm with the original inlet,
`stop` gives 6.8 kPa with fuel and `ecu` 20.3 kPa with fuel cut. The two simulated modes combine
idle, fuel and bypass behaviour. Log pressure and fuelling independently before attributing a
pickup error to the linkage.

### Volvo drum and rod

[Volvo AR4, p. 98](https://www.240.se/litteratur/tp30162_2.pdf#page=100) shows the drum pivot,
drum pin, throttle pin and shaft in one elevation. With `pdftoppm -scale-to 5000 -x 315 -y 455
-W 1450 -H 925 -f 100 -l 100`, centres in pixels right and down are approximately A (305,385),
B (406,493), C (928,766), D (880,605). Rotate B clockwise about A. Locate C by intersecting
circles about B and D with radii BC and DC, following the lower intersection continuously.
An assumed 83° shaft sweep needs 103.1° drum rotation. Assuming pedal drives drum linearly,
sample shaft travel every 1% of pedal. At 10/20/30/40/50% it gives 6.1/14.0/23.0/32.8/43.2%.

With the estimated 54 mm bore at 4000 rpm and 30% pedal, this gives 39% of full torque, against
62% with direct travel and 50% on the original spec. Fast pickup force falls from 833 to 546 N.
Varying all eight coordinates independently by ±5 pixels gives 19.7–26.2% shaft travel over
256 combinations. The two extreme curves give 28 and 51% of full torque. The illustration has
no scale and shows a 1 mm service gap. Starting the drum 3° earlier as a sensitivity check gives
36%. The [B23E bulletin](https://www.240.se/litteratur/sm20-10-1.pdf#page=1) also distinguishes
its air metering cone from the B21E's. Confirm drum travel and metering losses before changing the Volvo.

### Individual throttles and restrictions in series

**Start with the linkage and closed angle at small openings.** Compare four butterflies per
car at 20% pedal, 4000 rpm, same `pedal^1.6` linkage. All torques in N·m. The last column changes
only the angle in the opening law using the [replacement Weber indication](#hardware-checks-on-the-nine-rerbr-cars).
The Saxo has no such angle evidence.

| Car | Plate / restriction, mm | Current | Plate alone, 7° | Add restriction, 7° | Plate alone, 12° |
| --- | ---: | ---: | ---: | ---: | ---: |
| Alpine | 45 / 38 | 58.7 | 58.7 | 58.5–58.7 | 85.6 |
| Escort | 48 / 42 | 65.9 | 77.5 | 77.2–77.4 | 105.8 |
| Saxo 2001 | 47.5 / 34 | 75.2 | 80.1 | 79.6–80.0 | — |

Temporary specs as [above](#mechanical-throttles), using Group A7 to select individual throttles
on the Saxo. Calibrate once per plate size. At each held point solve for pressure between two
[orifices](../crates/rbr-engine/src/gas.rs) passing equal mass flow at 293.15 K. Match that flow
by varying the engine's effective area at the resulting steady MAP. Include idle air in the
plate opening. Try both orders and fixed restriction coefficients 0.6, 0.85 and 1.0 as guesses.
At 10, 15, 20, 25 and 30% pedal at 3000, 4000 and 6000 rpm the largest loss is 1.4 N·m.
As a sensitivity check reduce both open areas and the plate-only control to ½ or ¼ to stand in
for fewer runners flowing at once. Loss through 30% stays below 1.1 N·m but at full pedal and
6000 rpm can reach 26.6 N·m on the Saxo. This steady calculation misses pressure recovery,
runner pulses and fuel metering. Full-load losses would also affect calibration.

**The historic logs cannot select the closed angle.** Compare [three Ferrari 250 LM](https://purl.stanford.edu/hd122pw0365)
and five Corvette Grand Sport runs ([Florida](https://purl.stanford.edu/yf219gg2055),
[California](https://purl.stanford.edu/tt103jr6546)). The [sensor](https://ddl.stanford.edu/sites/g/files/sbiybj25996/files/media/file/kegelman_harbott_gerdes_2017_0.pdf#page=5)
measured the linkage. Use the [replay specs](../harness/revs_replay.py) with Group 4 and the
same total areas as the [earlier comparison](engine-model.md#real-cars-on-track-2026-12-28-scratch-analysis-nothing-changed).
These are proxies, including the default cylinder count. Keep the 1.6 exponent fixed.

Smooth 100 ms and sample at 20 Hz. Across seven samples require linkage span under three
percentage points, brake below 3%, lateral acceleration below 0.4 g in magnitude and one
gear from second up within 6% of the speed ratio. Use 12–80% linkage above 10 m/s from 3000
to 7000 rpm (6500 Corvette). Add rolling resistance of 0.015 g and the replay's aero drag to
longitudinal acceleration. Divide by the median from other files at over 90% throughout,
same gear within 250 rpm, at least ten samples. Compare to simulated held torque divided by
full at that rpm. At 7° vs 12° mean absolute errors are 0.135 vs 0.125 (Ferrari, 1.8 s)
and 0.169 vs 0.175 (Corvette, 26.4 s). The Ferrari ordering reverses with a 0.25 g limit.
Only one second combined lies below 20%. The samples overlap and the force sensors can miss
braking. These logs give no reason to adopt 12° across cars.

### Separating opening from boost and pickup

At 4000 rpm and 30% pedal, refit the [nominal bores](#mechanical-throttles) with the same
direct linkage. Then use `plate_lift(old_cda / new_cda × plate_area(pedal))` on that refit
at pickup and during the hold. Keep the prior full pull and half-second lift unchanged.
This last control matches effective opening at each test point. It is a calculated control,
with no evidence that either cable follows that curve.

| Net torque, N·m | Current | Nominal | Matched opening |
| --- | ---: | ---: | ---: |
| Sierra held | 155 | 274 | 154 |
| Sierra first 200 ms | 156 | 189 | 155 |
| 205 held | 148 | 236 | 147 |
| 205 first 200 ms | 145 | 191 | 144 |

Matched shaft travel is 24.6% and 22.5% respectively. At 20, 30 and 50% pedal every 1000 rpm
from 3000 to 6000, matching area keeps held torque within 3.1 N·m and the first 200 ms within
1.6 N·m of current. The apparent gains from bore alone mainly reflect assumed opening. For
the 205 the real pre-rotation mechanism remains an additional unknown.

On the **Fabia**, independently vary target and anti-lag at the same point. For a direct
30% plate target supply 35% pedal to the present table, leaving its actuator and boost control
intact. Held torque increases from 151 to 208 N·m with either anti-lag setting. First 200 ms
torque goes from 190 to 216 N·m after a lift with anti-lag and from 101 to 113 N·m with
anti-lag disabled throughout. Record both pressures and ECU mode before changing either control.

On the **037**, repeat the [slide trial](#mechanical-throttles) at 20% pedal and 4000 rpm
with the idle passage held constant in m². First 200 ms torque goes from 57 N·m today to
50 with only the nominal opening area, 206 with a progressive slide and 253 with a direct
slide. Full held torque changes by under 0.2 N·m here. A real slide travel curve and
the blower's pressure ratio are needed to separate these effects.

## The other six cars

Physical 0.1.64 at `6657bd32b`, `rerbr-cars` at `abac8b7`. All results below are experiments
with [part_load](../crates/rerbr-car-physics/examples/part_load.rs). They left the cars unchanged. Since 0.1.68
the Alpine, Escort and Saxo have [their own runners](#individual-throttles-since-0168).

### Alpine, Escort and Saxo

**Separate the runners before inferring pedal travel from torque.** On the 2001 Saxo,
[FIA A-5564, 19/01 KS, pp. 109–113](https://historicdb.fia.com/sites/default/files/car_attachment/1601045701/homologation_form_number_5564_group_a.pdf#page=109)
shows four 47.5 mm plates and separate 34 mm restrictions. The change to one 60 mm plate,
[22/02 ER, pp. 135–137](https://historicdb.fia.com/sites/default/files/car_attachment/1601045701/homologation_form_number_5564_group_a.pdf#page=135),
took effect in January 2002. The single inlet fallback misses the earlier layout. The shared
plenum assumption in `cable_throttle` would also miss the pressure recovery between intake strokes.

At 4000 rpm and 30% pedal the table gives **air mass per cycle as a percentage of full pedal**
under each flow assumption. Each row keeps the same linkage, calibration and hardware throughout.
The last two columns span a flat pulse and a half-sine. Neither is a measured valve event.

| Car, plate / throat in mm | Continuous | Draw over 288° | Draw over 180° |
| --- | ---: | ---: | ---: |
| Alpine 45 / 38 | 84 | 55–61 | 48–51 |
| Escort 48 / 42 | 87 | 61–66 | 53–56 |
| Saxo 47.5 / 34 | 90 | 62–68 | 53–57 |

At `95f84b417` pass `part_load --runner` the throat/plate diameter ratio then the spec. Use the
Alpine as supplied. In temporary copies set `engine.inlet_area` to π times the squared plate diameter in metres for the four bores on the other
two. Set only the Saxo's group to Group A7 to select individual throttles. Keep the 2001 ECU idle.
These [bore and choke choices](#hardware-checks-on-the-nine-rerbr-cars) are better supported
than the assumed pedal exponent of 1.6.

Use the live orifice and cylinder flow laws, the held exhaust pressure at each pedal and 293.15 K.
Normalise demand to the same integral at constant pressure. Balance runner mass every 1.5° until
the cycle repeats. At 30% the pulses reduce the charge fraction at 3000, 4000 and 6000 rpm even
when runner volume varies from 0.15 to 0.6 times swept volume (table uses 0.3). Adding an upstream
throat with the plate's discharge coefficient costs under 0.7% of absolute charge through 30%
pedal but up to 9.5% at full pedal on the Saxo. Real pressure waves, overlap, reversion and fuel
metering are absent. [Akama et al.](https://global.yamaha-motor.com/jp/design_technology/technical/pdf/all/YMC-TR50_ALL.pdf#page=99)
give a precedent for resolving valve events on short individual intakes. The direction is worth
testing with crank-synchronised runner pressure and measured shaft angle. The [historic log fit](#individual-throttles-and-restrictions-in-series)
can already absorb some of this effect in the linkage. Adding the whole reduction risks counting it twice.

### Fabia and 205

**The Fabia passes the shaft-speed minimum in the power check but exceeds the separate maximum
earlier in the pull.** The [2021 Škoda manual, pp. 43, 47–48 and 56](https://www.scribd.com/document/695366440/EVO-User-Manual)
checks full pedal and throttle above 5500 rpm in fourth or fifth in stage mode. Across both entries
below, the plate is fully open there and the shaft runs at 150–188 thousand rpm, above the 135
thousand minimum. The ECU pressure and wastegate targets cannot be verified here. All four pulls
exceed the 190,000 rpm protective threshold for 1.23–2.38 s between 4226 and 5400 engine rpm,
peaking at 198,317 in fourth. A steady 5000 rpm hold gives 197,459.

Boost and pickup alone cannot set absolute shaft speed. Scale the turbo's design speed by 0.9
and divide inertia by 0.9². The [compressor](../crates/rbr-engine/src/turbo.rs) sees the same
normalised speed and the [rotor](../crates/rbr-engine/src/engine.rs) the same energy and losses.
The sample turbo's 50 ms means differ by under 0.01 N·m and boost by under 1 Pa on a lift and
pickup. Check real turbo speed alongside boost before changing the rotor or imposing a cap.

**Anti-lag makes the lift itself sensitive to the 10% switch.** After six seconds at full pedal,
hold the indicated pedal 0.3 s at 5000 rpm, then request 40%. Use `--balance` with history length
zero and 216 + 144 pedal samples. Means are net crank torque in N·m.

| Fabia lift | During lift | First 200 ms back | Same pickup with the other shaft speed |
| --- | ---: | ---: | ---: |
| 9.99%, anti-lag active | −28.9 | 186.6 | 159.2 |
| 10.01%, inactive | 133.1 | 118.6 | 156.7 |

With anti-lag disabled the two pickups differ by 0.02 N·m. Using 9 and 11% with anti-lag enabled
still gives 187 and 120 N·m. At 3000 rpm neither arms. [`--shaft`](../crates/rerbr-car-physics/examples/part_load/balance.rs)
exchanges only shaft speed at pickup, leaving pressures, temperature and controls in their own states.
This artificial control isolates sensitivity. The rest of the difference depends on more than shaft
speed. Match lift torque and pickup on one [logged ECU map](#what-a-real-anti-lag-comparison-can-decide).

**On the 205, distinguish the plate from compressor inlet control.** At 4000 rpm after 0.3 s at
0 vs 15% pedal, shaft speed is 80,245 vs 75,548 rpm and the first 200 ms at full pedal give 279 vs
272 N·m. Exchange speeds and they give 269 vs 283. Holding a little pedal can therefore cost
pickup in this model. In a copy set `engine.inlet_area` to π × 0.0601² / 4 m² and retain direct
travel. Lifting to 15% gives 158 vs 112 N·m during the lift but only 276 vs 272 on full pickup.
The [E2 regulator](#hardware-checks-on-the-nine-rerbr-cars) is absent from both. [Boudy's patent](https://patents.google.com/patent/US4471616A/en)
allows pre-rotation even during recovery. Measure shaft speed through a partial lift before choosing
a linkage from recovery alone.

### Rolling full pedal in the 037

[`--pull`](../crates/rerbr-car-physics/examples/part_load/modulation.rs) uses level dry tarmac,
the default setup and the car's tyre set, kind 1. Select fourth or fifth at 55 km/h and hold
60% pedal. At 70 km/h step to full, or first reach 80 and coast back to 70. Tick zero is the
last sample before the step. Stop at 300 m or 96% of the rev limit. The clutch must stay engaged.

The [037 Evolution 1 chassis 316 test](https://www.lanciarally037.com/corsaprova.htm) reports
9.5 s and 161.2 km/h from 70 km/h over 300 m in fifth. Both simulated entries give 9.27 s
and 160.2 km/h at 1129 kg. The test lists a 958 kg car with two seats and a special exhaust.
Changing only simulated mass to 1038 or 1118 kg to represent one or two 80 kg occupants gives
9.07 or 9.25 s and 164.9 or 160.7 km/h. Crew and pedal history are unknown. The source also
supplied the power curve from 4000 to 8250 rpm. The measured 197.08 km/h at 8300 rpm implies
about 6750 rpm at 160.2 km/h at constant rolling radius and slip. The simulation exits near
7300 rpm under power. Check gearing, tyre growth and slip before interpreting the time difference.
The roll-on checks overall acceleration, with limited
independent evidence for the engine. It cannot validate the [slide downstream of the blower](https://www.lanciarally037.com/corsatecnica.htm).
Measure slide position and pressure on both sides at partial load before choosing its opening law.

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

## What further measurements could resolve

1. For the [Fabia comparison](#what-a-real-anti-lag-comparison-can-decide), match full and partial
   lifts by initial load, rpm, duration and gear. Check engine braking during the lift and the first
   200 ms of pickup together. For slow openings through 10–20%, compare pedal, plate, both pressures,
   spark, cut and acceleration on the same clock. On the Saxo and Sierra check how quickly fuel returns.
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

For `--balance` each line gives rpm, initial pedal fraction, number of history ticks, then one
pedal fraction per tick including the history. After six seconds closed and six at the initial
pedal, play the history, then report successive 36-tick means for stock and anti-lag off. The
first command below the cache setup gives a 0.3 s lift then 200 ms at 10% pedal. Use the same
input rows across cars. The example uses the current engine. For the original measurements use
`c5fc56856` with its corresponding vent temperature. The anti-lag taper was an isolated experiment.

~~~bash
source scripts/dev-env.sh
cargo build --release -p rerbr-car-physics --example part_load --example spin_lift
export out=$(mktemp -d /tmp/rerbr-pedal-XXXXXX)
export RBR_ENGINE_CACHE="$out/cache"
python3 -c 'print(5000, 1, 216, *([0]*216 + [0.1]*144))' |
  target/release/examples/part_load --balance ~/Projects/rerbr-cars/cars/skoda-*/car.json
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

For the [linkage trials](#cable-linkage-trials) use the same release build, fresh `out` and cache
as above. File names give area percentage, primary travel percentage at 30% pedal, and secondary
engagement in degrees. Compare `single` with `start0` as a control.

~~~bash
python3 -IB harness/cable_throttle.py ~/Projects/rerbr-cars/cars/vw-golf-*/car.json "$out/golf" 35 52 --starts 0 20 35 50 --areas 90 100 110
python3 -IB harness/cable_throttle.py ~/Projects/rerbr-cars/cars/volvo-*/car.json "$out/volvo" 54 --areas 90 100 110
printf '%s\0' "$out"/{golf,volvo}/*.json | scripts/heavy.sh xargs -0 -P 8 -n 1 bash -ec '
  target/release/examples/part_load --csv "$1" > "${1%.json}.csv"
  target/release/examples/part_load --road "$1" > "${1%.json}.road"
' trial
~~~
