# A real GT86's track logs on the physical car

The [calibrated GT86](#calibrated-track-car) follows a track car's steering and speed. Compare yaw rate
with the gyro and tyre temperatures with the logs. Two historic race cars also test steering compliance. Scripts
`harness/gt86_replay.py` (makes the cars, each value graded), `harness/gt86_heat.py`, `harness/revs_replay.py`; replay
`crates/rerbr-car-physics/examples/replay.rs`.

**Why this car:** the most openly measured one found: 125 logged sessions of one Toyota GT86 (MIT licence), damper travel,
published CG height, weight split, tracks, ratios and steering ratio, and a published vehicle model on the same logs to
compare with. A road car on track tyres on tarmac: it says nothing of loose ground or rally tyres.

The [Fuji pressure check](part-throttle.md#electronic-throttle-on-a-road-car) uses measured pedal, plate and manifold pressure separately from the yaw replay.

## Method

- 41 dry sessions, 14 days, 4,128 turns, 2025-06 to 2026-01, four named tyres and unnamed ones; one engine, before the crash of 2026-04-06.
- The steering goes in as recorded. Speed is held to the log's by the pedals, so this tests steering to yaw, not pace.
- Tyre: the catalogue's `rally-tarmac-dry` in 255/40 R17, not adapted to the real tyres. Road: the flat plane.
- **What another tyre allows.** The real car ran Yokohama A052 and A050, Bridgestone RE-71RS and NS-4A, not rally tyres.
  Held on the real motion its front axle levels off well under ours ([1.15 against 1.30](#held-on-the-real-motion)). The free drive
  does not see that: scaling the grip by 0.9, 0.95, 0.975, 1, 1.025, 1.05 and 1.1 gives a yaw error outside slides of 17.4, 15.5, 15.3, 15.3, 15.3, 15.4 and
  15.5 % (the 21 development sessions, 0.1.69), in slides 68-74 % at every level. So it is not scaled there, and its level is
  not what the slides miss. Read from these logs how force builds and falls, the car's balance and one axle against the
  other, which share a tyre. Never a rally tyre's grip level, its best temperature or loose ground: those stand on
  [rally data](tyre-realism.md#strongest-evidence).
- **No single guess of ours explains what is missed.** At either end of its [range](physics-numbers.md#reading-the-guesses), none of the 52
  guesses that could act here moves the 15.3 % outside slides by more than 0.15, or the 70 % in slides by more than 0.3. So look in
  how the model is built or in this car's own numbers.
- Suspension roll uses the wheel centres' height difference in body axes. The former projection onto a world axis
  varied by 2.7° in a steady circle. `harness/test_gt86_replay.py` checks both axles as the heading changes.
  The correction changes only the two roll channels.
- Roll stiffness from the damper travel of 2025-11-01, a day that is not scored.
- Error 100 sqrt(sum of squared yaw error / sum of squared yaw) over the turns, the logs' project's measure. Its simple
  formula, fitted here to the other days' logs, and bare geometry stand beside it.
- The gyro reads 0.874 of the truth: 471 laps, each of which turns the car 360 degrees. Steering zero is each log's own.

## Calibrated track car

Physical 0.1.63, the same to the last digit on 0.1.69; 0.1.71 moves no yaw error by more than 0.2 points. `./dev gt86` holds the validation days to `data/gt86-replay.csv` in
every daily check. `harness/gt86_replay.py` builds the logged car by default. This changes only
the replay harness. `--bushing-trial` retains the earlier pair. To reproduce the calibration and yaw comparison
with the local [session logs](https://github.com/m3rlin45/motorsports_data_notebook) and [Fuji damper log](https://github.com/m3rlin45/libxrk/blob/master/tests/test_data/86/fuji_a_2248.csv),
use NumPy, DuckDB and, for the damper filters, SciPy.

```sh
cargo build --release -p rerbr-car-physics --example replay
python3 harness/gt86_calibration.py
python3 -B -m unittest discover -s harness -p test_gt86_replay.py
scripts/heavy.sh python3 harness/gt86_replay.py --compare
```

- **Steering.** [Toyota](https://jdmfsm.info/Auto/Japan/Toyota/86/ZN6%2086%20GT86%20Scion%20FR-S%20%282012-2021%29/2012-2016%2086%20ZN6%20Service%20Manual%20Europe%20%28RM2094E%29/rm2094e/ncf/repair2/html/contents/rm000004mjr00ex.html) gives 149 mm of rack travel in 2.48 turns and an overall ratio of 13.1.
  At walking speed the front wheels describe different radii. Their speed ratio, corrected on straights,
  gives the path curvature independently of the gyro. At 3–6 m/s and 60–200° handwheel, the median
  effective ratio across 18 earlier sessions (March–May 2025) was 15.12, middle half 14.87–15.56.
  Use 15.1 to place the tie rod at the known rack travel. The estimate includes tyre scrub and steering
  geometry. No separate column stiffness or steering delay was identified. As a cross-check at 9–10 m/s,
  60–110° handwheel, below 20°/s and 1.6 m/s², eight development sessions with at least ten qualifying
  samples gave median handwheel / atan(wheelbase × yaw / speed) of 15.22–17.45. At 9.5 m/s and 100°
  the original bushing trial gave 13.53 and the calibrated car 15.45.
- **Lift.** Mean damper travel per axle on 14 flying laps at Fuji, adjusted for motion ratio. Fit travel
  against speed squared on smooth straights, allowing for thrust, lateral acceleration and its square,
  and vertical acceleration. At 100 km/h the spring loads imply 33/63 N of front/rear lift
  (odd flying laps 30/61, even 36/66), rounded to 35/65 N. The earlier 190/0 N estimate attributed
  pitch to speed. These are equivalent loads under assumed wheel rates and drag height.
- **Brakes and shifts.** The 76% front share is a hard-braking estimate. Around 1.15 g the front carries
  about 72% of the weight and engine braking acts at the rear. [Toyota's electronic distribution](https://www.jdmfsm.info/Auto/Japan/Toyota/86/ZN6%2086%20GT86%20Scion%20FR-S%20%282012-2021%29/2012-2019%2086%20ZN6%20Service%20Manual%20General%20%28N00274%29/N00274/manual/ncf/contents/NM1000000011BJ9.html)
  varies the split. During the development days the engine and driven wheels agreed within 2.2% a median
  0.46/0.56 s before the new gear was reported (1,677 upshifts and 1,200 downshifts). Allow 0.325 s to
  mid-engagement and request the gear 0.84 s early, bounded by the gap between distinct gears.
  The [nominal throttle bore](part-throttle.md#electronic-throttle-on-a-road-car) is 65 mm.
- **Estimates.** Use 230 kN/m at 2 bar for the 255/40 R17, guided by [road tyre measurements](vehicle-dynamics-evidence.md)
  including [Lee et al., equation 5](https://doi.org/10.3390/electronics10111359) on a narrower 225/45 R17
  (204 kN/m). This also changes how much load transfer the measured roll implies at each axle.
  CG height 0.43 m, yaw inertia 2,300 kg m² and a front yaw spring of 30 kN m/rad per hub with 20 ms
  damping time are guesses selected on the development days. The spring responds to hub moment, so
  falling pneumatic trail can ease the steer loss. No individual rubber rate follows from this.
  A 25 m/s circle at 30° handwheel still gives 1.03/1.38° per g of suspension roll against 0.95/1.29
  inferred from the Fuji pots. The roll split is better constrained than individual spring and bar rates.
- **Comparison.** Alternate whole dates in chronological order, 21 development sessions and 20 validation
  sessions. Earlier work used all 41, including for the gyro scale. The validation dates were held out of
  this parameter search. Each column uses the same recorded steering, turn boundaries and yaw targets.
  First change only gear timing and speed control (proportional/integral gains 0.25/0.15 to 0.8/0.25),
  then the car. The controller reads the speed error only.

| Yaw error, % | Validation turns | Earlier front bushes | Same car, revised inputs | Calibrated car | Days improved vs earlier |
| --- | ---: | ---: | ---: | ---: | ---: |
| Gentle | 124 | 19.04 | 19.11 | 15.02 | 5/6 |
| Medium | 309 | 13.04 | 12.98 | 9.16 | 7/7 |
| Near the limit | 992 | 17.35 | 16.96 | 14.80 | 7/7 |
| Direction change | 255 | 18.99 | 18.79 | 17.00 | 7/7 |
| Slides | 80 | 47.32 | 47.07 | 46.58 | 7/7 |
| All but slides | 1,680 | 17.82 | 17.52 | 15.46 | 7/7 |
| All | 1,760 | 23.43 | 23.17 | 21.71 | 7/7 |

- Validation speed RMS error over the turns fell from 0.96 to 0.58 to 0.52 m/s. At the same non-slide
  moments above 0.95 g, yaw error fell from 17.49% to 15.08%, under braking from 17.15% to 14.40% and
  at half pedal or more from 20.11% to 17.58%. These groups overlap.
- Over all 14 days, non-slide error fell from 17.44% to 15.38% (14/14 days), all turns from 22.09%
  to 20.79% (13/14). Slides worsened from 52.07% to 52.91%. Speed losses fell from seven to five
  while spins rose from one to three. Both extra spins are in the development session Sodegaura
  `a1329` at 314 and 523 s, after countersteer reaching 662 and 937°/s. The driver corrects the
  real car's yaw while the simulated car can already be rotating the other way. Keep both in the score.
  The setup notes suggest a front bar change but supply no rates. Rear toe with travel remains unmeasured.

## Component trials

Physical 0.1.63, experimental replay only. Use the same [logs and build](#calibrated-track-car).
Any one group runs separately.

```sh
scripts/heavy.sh python3 harness/gt86_trials.py suspension tyres weather targets fill
```

### Steering and rear toe

One change at a time to the calibrated car. Yaw error (%) on the same seven validation days, 1,760 turns.
The last column counts spins and departures from target speed by more than 8 m/s.

| Change | Gentle | Medium | Near limit | Direction changes | Slides | Outside slides | All | Spins / losses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Current front hub yaw spring | 15.02 | 9.16 | 14.80 | 17.00 | 46.58 | 15.46 | 21.71 | 1 / 2 |
| Rigid front | 27.10 | 11.12 | 15.00 | 16.72 | 46.39 | 15.59 | 21.74 | 2 / 7 |
| Earlier [lateral front mode](#front-bushing-trial) | 12.64 | 10.49 | 16.56 | 18.54 | 46.67 | 17.10 | 22.79 | 1 / 1 |
| Arm for 13.1 at the same rack travel | 29.41 | 16.40 | 14.88 | 17.38 | 47.29 | 15.99 | 22.22 | 1 / 6 |
| Rear toe-in +0.10° per 25 mm bump | 14.02 | 9.26 | 15.21 | 17.38 | 46.55 | 15.85 | 21.95 | 1 / 2 |
| Rear toe-in −0.10° per 25 mm bump | 25.05 | 9.62 | 14.47 | 16.73 | 46.65 | 15.24 | 21.59 | 1 / 5 |

- The hub yaw spring earns its place in gentle and medium turns. Its pooled advantage over rigid mounts
  is small and rigid mounts win outside slides on five days. Keep the GT86 estimate local.
- The rear uses the existing wishbone approximation. Raising or lowering the rear rod's inner
  joint by about 4.12 mm changes the toe slope at rest. Holding the five lengths fixed at +25 mm
  gave toe-in 0.208° or 0.010° against 0.109° (all 0.100° static). Lowering the joint helps
  direction changes on all seven days but hurts gentle turns on all six days with those turns and saves no spins. Measure the actual toe curve before changing it.

### Temperature and pressure

`tyres` starts warm at 75 °C. With variable pressure, non-slide yaw error rose on all seven validation
days, from 15.46% to 15.96% pooled. `weather`, `targets` and `fill` use the 32 sessions with infrared, valve,
pressure and weather data, including 16 validation sessions on six days. All 3,536 turns count even
after a spin. The temperature trials were informed by earlier work on these logs.

- `weather` keeps the assumed 2.0 bar setting. The gas trial treats it as gauge pressure at 75 °C.
  `fill` starts each trial at the measured pressure per wheel (median over the first ten seconds
  after first exceeding 9 m/s, speed corrected). The initial temperature is the four-valve mean,
  bounded below by the air temperature. The held control keeps the initial pressure as the tyre warms. The other trials follow
  the carcass. The spring stays rated at 2.0 bar. Later readings are used only for scoring. [Gas and leak model](tyre-catalogue.md#replay-pressure-trial).
- Thermal errors use minutes 5–10 from first departure on the same 27 sessions for each variant,
  including resets. Mean absolute error over time, then averaged equally per wheel and session.
  Pressure uses the 13 cold starts (valve within 12 K of ambient). The rise compares the first
  ten seconds to the 95th percentile of absolute pressure over ten minutes, median over 52 tyres.
  The earlier [heat check](#tyre-heat) starts at the first qualifying uninterrupted stint, sometimes later.
- `road` lowers road conduction from 12 to 1.2 kW/m²K. `skin` also shortens the effective
  rubber conduction distance from 4 to 0.67 mm. Both are guesses from the earlier surface study.
  `both` combines the latter with varying pressure. Grip still follows the tread.

| Starting condition and trial | Skin error (K) | Pressure error (kPa) | Absolute rise (real 10.35%) | Non-slide yaw, validation | All yaw, validation | Spins / losses, 32 sessions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.0 bar fixed | 37.80 | 17.49 | 0% | 15.85% | 21.26% | 6 / 10 |
| 2.0 bar warm, varying | 38.73 | 20.17 | 7.51% | 16.03% | 21.37% | 10 / 5 |
| 2.0 bar fixed, road | 24.33 | 17.49 | 0% | 15.78% | 21.22% | 7 / 6 |
| 2.0 bar fixed, skin | 18.61 | 17.49 | 0% | 16.97% | 22.04% | 14 / 16 |
| 2.0 bar warm, both | 20.65 | 20.36 | 7.17% | 17.75% | 22.84% | 23 / 9 |
| Measured fill held | 39.07 | 21.23 | 0% | 16.02% | 21.36% | 12 / 4 |
| Measured fill varying | 38.76 | 5.70 | 7.70% | 16.23% | 21.50% | 9 / 6 |
| Measured fill varying, road | 26.30 | 4.81 | 8.52% | 16.34% | 21.58% | 7 / 3 |
| Measured fill varying, both | 20.90 | 5.85 | 7.44% | 17.43% | 22.45% | 18 / 9 |

- With measured fill, varying pressure and reduced road conduction improved pressure tracking
  over holding the initial fill on all 13 cold starts across nine dates. Error fell from 21.00 to
  5.33 kPa on the development split and from 21.42 to 4.36 on validation. For the five starts
  that ran ten minutes without a reset in any fill trial, error fell from 20.90 to 4.78 kPa.
  Non-slide yaw error increased on all six validation days. That trial alone did not justify changing the game.
- As a sensitivity check, all four sensor pairs refreshed before the midpoint of the ten-second
  window on six of those starts. Compare raw packets before speed correction or interpolation.
  Require a pressure or temperature change, and wait for the pressure update if it first jumps
  by at least 78 mbar within 60 s on the first lap (logger documentation §1.0a′). This screen
  only selects a second score. Pressure error falls from 18.66 to 5.17 kPa with gas, to 4.43 kPa
  with gas and reduced road conduction. One included front left (`a1599`) has a possible leak
  or sensor drift flagged by the logger project. The primary score keeps all starts.
- Front surface cooling over 779 matched exits in `fill` gives a separate check on the transient.
  Median recorded drop 7.29 K, simulated 2.28 / 2.61 / **6.98** / 4.04 K in table order,
  mean absolute error 4.76 / 4.44 / **1.46** / 3.11 K. Take the first four seconds above 20 m/s,
  |lateral g| below 0.25 and brake below 2 bar following at least 0.9 g in the preceding three
  seconds. Require no resets over those seven seconds in any trial. Compare the first and last
  0.4 s of the two undriven tyres' mean. Gas plus reduced road conduction beats the held
  control on all 12 days with exits. The surface still averages 26.30 K absolute error.
- Reducing road conduction alone cuts surface error by 36%. Yaw improves on three of six validation
  days and one more spin occurs in development. On 778 matched exits the cooling error falls
  from 3.76 to 1.56 K. The shorter path improves absolute surface readings further but adds spins.
  The [warm Corvette](#pressure-and-heat-on-the-revs-cars) also regresses with the road change alone.
  On Fuji session `a3985`, 254 s after departure under braking, the trial front skin reached 56 °C against 56 °C
  recorded (36 °C before), while yaw magnitude went from 31 to 33°/s against 20°/s. The driver
  steered the real car, so a replay cannot establish the cause of the loss of control.

### What temperature does a setup pressure mean?

`targets` assumes the same 2.0 bar gauge at different gas temperatures. The tread grip curve
and the 230 kN/m tyre spring at 2.0 bar are unchanged. Compare departure error on 16 cold
starts, then minutes 5–10 on 13 of them (six development, seven validation). Errors in kPa.

| Reference | Departure | Minutes 5–10 | Development | Validation | Non-slide yaw, validation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fixed | 35.37 | 17.49 | 26.51 | 9.75 | 15.85% |
| 75 °C | 18.81 | 20.17 | 17.42 | 22.53 | 16.03% |
| 60 °C | 17.77 | 18.81 | 22.70 | 15.47 | 16.06% |
| 55 °C | 18.42 | 19.22 | 25.33 | 13.98 | 16.02% |
| 45 °C | 22.49 | 22.27 | 33.20 | 12.90 | 16.15% |

All four assumptions help gentle turns on all five validation days with them and hurt direction
changes on all six. The apparent best temperature for pressure differs between splits.
The 55 °C value is a guess in the log project's illustrative range. A Fuji note for 2026-01-05
gives hot targets of 2.0 bar and 45 °C without identifying the temperature sensor. It also mentions
a conflicting cold pressure of 2.13 bar. These validation days have informed the trials.

Fuji `a3716` has 590 s after departure, just short of the ten-minute sample. All four sensors
updated before departure. At 11.75 °C the 45 °C assumption predicts 168.5 kPa against 169–172
recorded. From five minutes until the end, pressure error is 6.50 kPa fixed, 30.38 at the assumed
75 °C, 5.24 at 45 °C and 3.25 combining 45 °C with reduced road conduction. With measured fills
and reduced road conduction it is 3.09 kPa. Every variant spun once. This one session cannot
justify using the driver's target across dates.

Rally starting and running pressures also need separate evidence. The
[Michelin rally catalogue](https://pneu-sport.cz/download/catalog-michelin-rallye.pdf) distinguishes
a 1.65 bar dry tarmac start from a 2.3 bar finish maximum, and 2.2 from 2.6 on gravel. These are
guidelines for its tyres. Neither maximum specifies a gas temperature for our [setups](physical-setup.md).

### Starting pressures for rally cars

Physical 0.1.65 sets [gauge pressure after warmers](tyre-catalogue.md#starting-pressure) on
each wheel. With a measured fill, varying pressure alone cut the GT86 pressure error from
21.23 to 5.70 kPa in the [comparison above](#temperature-and-pressure). It did not improve
yaw consistently. Keep the existing heat transfer, friction and bushing calibrations.

The [Michelin rally guide, pp. 30 and 72](https://www.ranksport.racing/WebRoot/Store25/Shops/11546804/MediaGallery/Michelin_Broschuere_2022_komplett.pdf#page=30)
distinguishes service, stage start and hot pressures. At 15–30 °C air it suggests 170–180 kPa
for dry asphalt and 180–190 for gravel at the line. The Classic recommendation is 180 cold.
[Pirelli asphalt](https://www.pirelli.com/tires/en-us/motorsport/car/rally/catalog/p-zero-ra)
and [gravel](https://www.pirelli.com/tires/en-us/motorsport/car/rally/catalog/scorpion-k)
also distinguish cold and hot. The cars’ source sheets record model-specific evidence and
estimates. Temperatures for period settings are uncertain.

Stage checks at 7 ms, Safe damage, seed 79, new tyres on the car’s usual set, 20 °C air,
30 °C road and 35 °C start. Per car, three starts 10 kPa apart on both axles on dry and wet
RSF 504 (kinds 0 and 2) and dry gravel 345 (kind 3). Also checked other 037 splits, the
Volvo at 200 dry and a slower wet Volvo. The chosen starts are front/rear gauge kPa.
Dry finish is the axle means. Circuit uses the tarmac setup's pressures. Snow retained
its existing values in 0.1.65. See the [cooler stage comparison](#cold-and-35-c-starts) for the next revision.

| Car | Tarmac start | Dry finish | Gravel start |
| --- | ---: | ---: | ---: |
| Alpine A110 | 180/180 | 180/183 | 200/200 |
| Saxo | 160/160 | 168/162 | 170/190 |
| Escort Mk II | 190/190 | 195/194 | 190/190 |
| Sierra | 190/190 | 196/195 | 200/200 |
| 037 | 190/190 | 193/194 | 190/200 |
| 205 T16 E2 | 180/200 | 184/205 | 200/220 |
| Fabia | 180/180 | 187/184 | 200/200 |
| Volvo 242 | 180/180 | 185/185 | 200/210 |
| Golf | 190/170 | 199/170 | 210/190 |

No cuts in 103 runs. All dry choices within 0.36 s of the fastest tried over 255–271 s.
Gravel runs were limited to 364 s, within 3 m of the furthest at 4.5–4.8 km. Wet times
include scenery contacts. The Volvo hit props at all three pressures and got stuck twice
around 3.1 km. At a 20 m/s limit all three finished in 319.0–319.3 s. Many pressures
finished below the manufacturers’ hot ranges at this pace. There are no matching real
stage logs. These are starting points, with no established fastest setting for a driver.

The [landing check](#rim-strikes) at 35 °C reached the nominal Realistic threshold on 232 of
504 gravel drops against 209 on the old fixed model. Safe crossings were three on each.
On the Volvo, 200/210 instead of 200/200 reduced the latter from eight to three of 56
drops at all three temperatures. The first severe crossing moved from 2.30 to 2.90 m.

**037 steering response.** The [Evolution 1 sheet](https://www.lanciarally037.com/corsaprova.htm)
gives 170/190 kPa without a temperature. The former playable trial started at 163/172 kPa
with 35 °C warmers. On a dry flat pad at 720 Hz on Classic, coast from 80 km/h with
clutch down for 0.5 s, apply 12% of lock over 0.1 s, unwind from 1.0 to 1.1 s. Decay is
time from starting to unwind until yaw falls to 10% of its mean over the last 0.2 s held.
The lateral peak is a separate 12 s steering ramp at the same rate of simulation.

| Starting kPa | Peak sideslip | Peak roll | Yaw decay | Peak lateral g |
| --- | ---: | ---: | ---: | ---: |
| Old 163/172, former spring calibration | 3.37° | 2.33° | 250 ms | 1.111 |
| 170/190 | 3.77° | 2.42° | 281 ms | 1.115 |
| 185/190 | 3.52° | 2.33° | 261 ms | 1.109 |
| 190/190 | 3.44° | 2.30° | 257 ms | 1.107 |
| 200/200 | 3.55° | 2.28° | 264 ms | 1.105 |

190/190 kept the rear more settled than the period split, within 0.35 s of 185/190 on dry
504. Braking distances from 100 km/h differed by under 0.11 m across the table.
The old run also used a different spring calibration. The measurements do not establish
what caused the driver's impression of a loose car.

### Cold and 35 °C starts

Physical 0.1.66, nine cars on their usual sets. Same step, seed and damage as above,
10 °C air, 13 °C road. Pro used soft on dry roads and Classic its single dry compound.
Pressure at the line was the same after either start. Below are front/rear gauge kPa
for the chosen setups and the axle means at the finish on dry RSF 504.

| Car | Tarmac and Circuit | Cold finish | 35 °C finish | Gravel | Snow |
| --- | ---: | ---: | ---: | ---: | ---: |
| Alpine A110 | 190/180 | 198/191 | 184/177 | 200/200 | 210/210 |
| Saxo | 170/170 | 186/179 | 173/167 | 170/190 | 200/210 |
| Escort Mk II | 190/190 | 202/202 | 189/188 | 190/190 | 190/190 |
| Sierra | 180/180 | 193/191 | 180/179 | 200/200 | 210/210 |
| 037 | 190/190 | 200/201 | 187/188 | 190/200 | 200/210 |
| 205 T16 E2 | 180/200 | 191/212 | 178/199 | 200/220 | 200/220 |
| Fabia | 180/180 | 194/190 | 182/178 | 200/200 | 210/210 |
| Volvo 242 | 180/180 | 192/193 | 179/179 | 200/210 | 200/200 |
| Golf | 190/170 | 207/177 | 193/165 | 210/190 | 210/190 |

All 60 dry and 79 of 80 wet 504 runs finished. The pilot got stuck on the wet road at
3.1 km in the Sierra at 170/170. All 44 wet runs limited to 20 m/s finished. No cuts on
tarmac or in 36 partial runs on gravel 345 (364 s). Small time differences and scenery
contacts limit the comparison. The defaults are estimates shared across weather conditions.

The [Pirelli P7 Corsa Classic guide, p. 8](https://reifen-technik.eu/wp-content/uploads/2020/02/P7CorsaClassic_EN.pdf#page=8)
lists dry starts of 170/160 for the Escort and 180/160 for the 037 with 210/210 at the
finish. At those starts after 35 °C warmers both finished near 159 rear in the dry and
152 on the wet tyre at the lower pace. Our sizes and heat gain differ. Keep 190/190.
The [Saxo manual, p. 173](https://lr-competition.fr/wp-content/docs/saxo-super1600.pdf#page=173)
gives 160 dry and 170 wet. At 170 the peak pinch ratio on dry 504 from 35 °C fell
from 0.42 to 0.27. The Sierra at 180 retained its braking distance within 0.03 m of
190 on the dry pad at 35 °C and reduced the [severe landing count](#rim-strikes) from two to zero.

On the Alpine's equal-width Classic tyres, 190/180 gave less peak sideslip than 180/180
in all 22 pairs with steady entry. Dry pad, 720 Hz, `lift-in-turn` at 75, 80 and 85 km/h,
8–12% lock in 1% steps, both starts. Median reduction over the first four seconds was
0.30°. At 80 km/h and 10% lock from 35 °C it fell from 52.3° to 4.1°, an outlier near
the limit. Spin flags fell from seven to three of 15 warm trials, all with unstable
entry. No spins from Cold. In the separate dry steering ramp from 35 °C the peak fell
from 1.138 to 1.133 g. This is a handling estimate for our car.

Snow holds one pressure unless damaged. On 615 at −6 °C air and −4 °C road, nine cuts in
28 partial runs at normal pilot pace clustered at the same obstacle. None in 28 runs at a
20 m/s limit. Compare 238 s and 336 s respectively. In the matched landings, reducing
pressure by 10 kPa on the Saxo and Volvo left the nominal Realistic crossing counts at
19 and 38 of 56. The Golf went from 31 to 32 at 210/190 with the same first crossing
at 1.40 m. All three kept their severe counts. The Alpine, Sierra and Fabia had fewer
nominal crossings at 210 than at 200. Snow settings are estimates of running pressure.

### Playable pressure trial

The retired 0.1.64 trial compared fixed pressure to each running setting interpreted at the
compound reference capped at 55 °C, a guess from [stage sensitivity](#rim-strikes). Only
the reference was capped. The carcass stood in for the gas. Dynamic used a separate
`-pressure1` version. [Physical 0.1.65](#starting-pressures-for-rally-cars) removes this
switch and sets the gauge pressure at departure.

Playground verification, Physical 0.1.64, installed defaults, autopilot limited to 20 m/s,
air 20 °C, road 30 °C, start 35 °C, Safe damage. Both setups used the same mixed course.
Gauge kPa from `RERBR_TRACE_WHEELS=1`, fixed / dynamic start → final range across the four wheels.

| Car and set | Dry tarmac, kind 0 | Gravel, kind 3 |
| --- | --- | --- |
| Volvo 242 VOC, Classic | 200 / 181.6 → 183.7–185.0 | 200 / 181.6 → 183.6–184.3 |
| Escort Mk II RS1800 Group 4, Classic | 200 / 181.6 → 183.4–184.4 | 190 / 172.2 → 173.9–174.6 |
| Fabia R5 evo, Pro | 200 / 181.6 → 183.3–186.0 | 210 / 191.0 → 191.9–194.8 |

All 12 drives finished. Fixed held all four pressures throughout. The starting difference
exceeded the subsequent rise on every tyre. There are no matching real pressure traces for these cars.

At the live 720 Hz (`RERBR_DRIVE_HZ=720`), same starting conditions and default autopilot
limit of 30 m/s on dry RSF 504, all six tarmac drives finished without a cut. Paired times
were within 0.04 s. Dynamic increased RMS steering column torque above 5 m/s by 5.5% on
the Volvo, 6.2% on the Escort and 3.9% on the Fabia. Averaging the signed torque over
non-overlapping 100 ms intervals wholly above 5 m/s before taking RMS gives 5.7%, 6.2%
and 4.0%. The trace's `ffb` precedes wheel settings and clipping. The controller adjusted
its inputs during each drive. These comparisons cannot establish a pace or realism gain.

On dry gravel RSF 345 at the same rate, all six runs reached the 500,000-step limit
(694 s, part of the stage) without a cut. RMS column torque above 5 m/s increased by
1.7%, 1.6% and 0.5% respectively. Both rear tyres finished the sample warmer than
the fronts on the Volvo and Escort. On the Fabia the front pair rose from 191 to
209 kPa, the rear pair to 196 kPa. Fixed held 210 kPa on all four.

### Rally car sensitivity

Nine tarmac defaults from rerbr-cars `4f8faa7`, resolved setups with the source axle bushings, dry Pro
or Classic per car. Flat road, 10 s at constant target speed, zero pedal input before speed control
(0.8/0.25), steer from 1 to 2 s and hold, mean final 2 s. The two trials each change one thing.
With trials off, all 18 output traces match the fixed-pressure build with the same telemetry byte for byte.

- At 9.5 m/s in second, steer 100° on reference-temperature tyres. Effective ratio is handwheel angle
  divided by atan(wheelbase × yaw rate / speed). Replace just the front mounts with the GT86 hub yaw
  spring for the second column of ratios. Tyre slip contributes to this ratio.
- At 22 m/s in third, start at 35 °C, air 20 °C and road 30 °C. Steer the file ratio times
  atan(wheelbase × 0.65 g / speed²). Compare lateral acceleration with the front spring substitution
  and, separately, interpreting the setup as a warm pressure. Pressures are front left at departure.

| Car | Effective ratio | With spring | Lateral g change, spring | Pressure, fixed → varying (bar) | Lateral g change, pressure |
| --- | ---: | ---: | ---: | ---: | ---: |
| Alpine A110 | 13.70 | 13.75 | −0.73% | 2.00 → 1.77 | +0.80% |
| Saxo | 16.34 | 16.56 | −3.86% | 2.00 → 1.65 | +0.68% |
| Escort | 14.45 | 14.57 | −2.15% | 2.00 → 1.77 | +0.44% |
| 037 | 13.85 | 13.97 | −2.90% | 1.80 → 1.59 | +0.70% |
| 205 T16 E2 | 16.58 | 16.73 | −2.92% | 1.80 → 1.59 | +0.05% |
| Sierra | 14.28 | 14.47 | −4.04% | 2.00 → 1.65 | +2.36% |
| Fabia | 11.38 | 11.58 | −5.07% | 2.00 → 1.65 | +1.05% |
| Volvo | 17.15 | 17.31 | −3.04% | 2.00 → 1.77 | −0.09% |
| Golf | 19.20 | 19.54 | −5.24% | 2.20 → 1.96 | +0.59% |

No matching real circles establish an improvement on these cars. Check steering near centre against
wheel-angle measurements first. The Golf's outer tie rod was located to reproduce full lock and the
Fabia's ratio came from the Fiesta S2000 (the cars' `sources.md`).

### Rim strikes

`cargo run --release -p rerbr-car-physics --example tyre_pinch -- CAR.json [tarmac|gravel]`
drops the resolved car onto a rigid plane. For the GT86, use the JSON printed by
`python3 harness/gt86_replay.py --spec`. The two surfaces select the car setup and dry or hard
tyre. All 56 heights from 0.25 to 3 m in 5 cm steps have matched impact speeds. Count drops
where any wheel reached the nominal [pinch energy](physical-damage.md) in the first 0.4 s.
No random damage threshold, cuts, body strikes or terrain. Each car repeated a 2.5 m drop
exactly after other heights. A single crossing depends on step phase.

| 35 °C start | Running pressure | Gas at tread reference | Gas reference capped at 55 °C |
| --- | ---: | ---: | ---: |
| Nine tarmac setups, 504 drops | 298 | 305 | 305 |
| Nine gravel setups, 504 drops | 209 | 241 | 228 |
| GT86, 56 drops | 34 | 38 | 37 |

All nine gravel setups crossed the nominal limit more often under both conversions.
At 20 °C the gravel counts were 209 / 253 / 243, at 60 °C 209 / 211 / 207. With a 35 °C
start the median elastic work to reach the rim fell 9.9% or 8.0% across the 18 gravel axle
values. Only the Volvo reached the nominal Safe threshold on gravel (3 / 7 / 8).
These are sensitivities to controlled landings. They cannot estimate stage puncture rates.

A separate headless check used a locally instrumented Physical 0.1.63 Fiesta Rally2, default
autopilot and Safe damage. RSF 504 dry at 20 and 35 °C, soft and wet at 35 °C, 179 dry, 345
hard and soft gravel, 180 hard gravel (all 35 °C). Six trials each covered fixed pressure, gas
at the tread reference, a 55 °C cap, treating setup as departure pressure, reduced road conduction
alone and with the cap. No cuts in 48 runs. Only the departure interpretation got stuck on 180.
The 55 °C cap ended 504 and 179 dry at 189 and 199 kPa mean from a 35 °C start (172 and 182
at the tread reference, 200 fixed). The cap plus reduced road conduction cost 13.4 s on wet 504
where every variant hit scenery. No measured stage pressures or matching real drives.

On 180 the peak pinch ratios on Safe were 0 / 3.68 / 0.71 / 0.39 / 0 / 0.51 in that order.
With Realistic damage the 75 °C trial started at 183 kPa for a 220 kPa setting, cut the front
left tyre (peak 3.67) and finished on the rim. The other five, including the control, got stuck
near 7,432 m after a body strike. Different trajectories and damage prevent attributing the
outcome to the pressure alone.

## Original result

These original runs use rigid suspension mounts. Here “compliance” means a loss at the steering input
in the replay harness. The [front bushing trial](#front-bushing-trial) below compares the physical
suspension response with a fresh rigid run.

| Yaw error, % | Turns | Physical, from specs | Formula fitted to the logs | Geometry | Physical, compliance 0.05 |
| --- | --- | --- | --- | --- | --- |
| Gentle | 279 | 28.3 | 8.3 | 42.5 | 20.7 |
| Medium | 711 | 20.2 | 10.6 | 51.8 | 14.8 |
| Near the limit | 2,591 | 17.6 | 17.6 | 69.7 | 16.4 |
| Direction change | 432 | 17.8 | 19.3 | 68.0 | 17.2 |
| **All but slides** | 4,013 | **18.0** | 17.8 | 68.1 | 16.6 |
| Slides | 115 | 52.5 | 54.5 | 103.7 | 51.8 |

| Steering past geometry, deg of wheel | 0.2 g | 0.4 g | 0.6 g | 0.8 g | 1.0 g | 1.2 g |
| --- | --- | --- | --- | --- | --- | --- |
| Real | 2 | 5 | 7 | 10 | 16 | 29 |
| Physical, from specs | 1 | 2 | 3 | 7 | 15 | 31 |
| Physical, compliance 0.05 | 2 | 4 | 6 | 10 | 19 | 36 |

- **Near the limit the mechanics and the tyre hold**: as good as the fitted formula, with nothing fitted to these logs.
- **Below 0.8 g it understeers too little: the steering gives nothing.** Real racks, columns and bushes yield to the side
  force. This baseline stays rigid. 0.05-0.075 deg of road wheel per kN of front axle force closes the gap up to 0.8 g; 0.15 is taken as
  typical of a small strut car (doi.org/10.3390/wevj17120668, section 2.5). A slower steering ratio (14.5 for 13.1) scores
  the same, so the logs do not tell the two apart. [Two other cars](#two-revs-cars-does-the-steering-give) disagree
  on the effect of steering loss, which remains a replay-only option.
- With compliance the car then understeers too much at 1.0-1.2 g (19 and 36 deg for 16 and 29): front grip or the front's
  share of the load transfer is a little off. Not resolved.
- **Anti-lock matters.** Without it 38 of 39 big slides began on the brakes and the error was 19.9 %. The real
  car's works: in 757 s over 60 bar its worst wheel is past 10 % slip a tenth of the time, past 30 % for 0.4 %. The replay
  eases the pedal past 10 %; 5 slides are left, all on the brakes.
- No guess carries the result: over its range each leaves the total at 18.3-20.3 % (`--sweep` on every fourth session, base
  18.8 %; CG height moves it most), but for the steering ratio's 17.5 %.

## Front bushing trial

`cargo build --release -p rerbr-car-physics --example replay`, then
`scripts/heavy.sh python3 harness/gt86_replay.py --bushing-trial` with the local logs, NumPy and DuckDB.
The two runs below use the same car and 41 sessions with the recorded steering unchanged. The earlier
“compliance 0.05” column subtracts steering input. This trial instead uses a guessed [wheel mode](../docs/cars.md#experimental-suspension-bushings)
on each front corner, 0.5 mm/kN and −0.10°/kN lateral at the hub, damping time constant 20 ms.
The choice follows the earlier trial at equal wheel loads without moments. These logs informed the choice.

| Yaw error, % | Turns | Rigid mounts | Front bushings | Days improved |
| --- | --- | --- | --- | --- |
| Gentle | 279 | 27.99 | 20.24 | 12/12 |
| Medium | 711 | 19.27 | 13.58 | 12/14 |
| Near the limit | 2,591 | 17.86 | 17.39 | 7/14 |
| Direction change | 432 | 17.92 | 18.08 | 5/14 |
| Slides | 115 | 53.15 | 52.07 | 9/12 |
| All but slides | 4,013 | 18.09 | 17.44 | 8/14 |
| All | 4,128 | 22.76 | 22.09 | 9/14 |

The last column counts days with lower error among days containing that type of turn. Both
runs use the same turns. The improvement is most consistent in gentle and medium turns.
Spins fell from 6 to 1, losses of speed from 21 to 7. Extra steering wheel angle at 0.6 g went from
3.5° to 6.4° against 7.2° measured. At 1.0 g it went from 16.8° to 22.9° against 15.8° measured.
The trial improves low-load understeer and overstates it at high load. It gives no independent estimate
of the GT86's bush rates. Steering ratio, tyre response and column flexibility remain confounded.

To inspect the trial's left wheel without the logs, run the following with NumPy installed.
The inward test should give 0.5 mm inward travel and +0.10° yaw.

```sh
mkdir -p target
python3 harness/gt86_replay.py --bushing-trial --spec > target/gt86-bushings.json
cargo run --release -p rerbr-car-physics --example handling_probe -- target/gt86-bushings.json figures
```

## Tyre heat

`harness/gt86_heat.py` on the calibrated car, 27 drives of ten minutes or more, 13 from cold tyres.
The first uninterrupted stint that qualifies depends on replay stops. The earlier car gave 25 drives,
so the two temperature summaries cover different samples.
Real surface: infrared on the tread's middle, 10 Hz; on cold mornings it reads the valve's temperature within 2 K. Real
inside: the gas temperature the pressure gives. Session means after five minutes, °C:

| | Front left | Front right | Rear left | Rear right |
| --- | --- | --- | --- | --- |
| Real surface | 72 | 73 | 76 | 76 |
| Tread (grip, wear and the HUD read this) | 70 | 62 | 61 | 57 |
| Skin (nothing reads this) | 35 | 34 | 33 | 32 |
| Real inside, cold starts | 69 | 62 | 66 | 60 |
| Carcass, cold starts | 64 | 57 | 55 | 52 |

| Rise from a cold start, K | 1 min | 3 min | 6 min | 9.5 min |
| --- | --- | --- | --- | --- |
| Real surface | 5 | 11 | 18 | 18 |
| Tread | 3 | 10 | 17 | 20 |
| Real inside | 2 | 7 | 16 | 23 |
| Carcass | 2 | 7 | 13 | 17 |

- **Warm-up.** Tread and carcass rises are within 6 K of the surface and gas rises. Absolute carcass
  temperatures are 5 K cold at the front and 8–11 K cold at the rear.
- **The working window holds**: a lap's cornering stays within 2 % from 50 to 100 °C of surface (387 laps) and is 2-3 % less at
  40-50 (8 laps). No loss shows at 90-100 °C, where ours takes up to 3 %.
- **The skin is wrong by 40 K.** The road takes its heat too easily and the tread gives it too little: a tenth of
  `ROAD_CONDUCTION` and 0.67 mm of rubber to the tread for 4 mm put it at 50-66 °C, its warm-up and swings nearer the real
  ones. Fitted on half the drives in a copy of the heat step, the road's coefficient alone halves the error on the others
  (35 to 18 K). That isolated fit missed the [cold replay regressions](#temperature-and-pressure). Keep the original heat paths pending better evidence.
- **Real absolute pressure rises 10%** over these stints (previous sample 13%). This earlier build held the hot value. From a stage's 35 °C to a
  70 °C carcass the gas law gives 0.33 bar: by the pressure terms ([physical-setup.md](physical-setup.md)) our cold tyre's
  cornering stiffness is 7-9 % low (worked out, not measured). The carcass it would follow warms as the real gas does.
- Track tyres on a road car: warm-up and window carry over as mechanisms, not as a rally tyre's temperatures.

## Grip against slip angle

Sideslip is not logged; it is the GPS course rate less the gyro's (over 0.874), zeroed on the straights, moved to the axles from the
antenna (2.15 m ahead of the rear axle, fitted). Scripts and README: `~/rerbr-dev/hunt-analysis/scripts/slip-curve/`.

- **Can it be trusted?** The same method on the Revs cars, whose slip was measured: within 0.5° (250 LM) and 0.7° (Corvette) 90 % of
  the time, 0.2-0.3° low, up to 7° only. Beyond 8° only the GT86 itself: Doppler against positions 0.6° apart (median), against the
  accelerometer over 1.5 s slope 0.98, r 0.88.

| Front axle, side force over load | 2° | 4° | 6° | 8° | 10° |
| --- | --- | --- | --- | --- | --- |
| Real | 0.63 | 1.00 | 1.14 | 1.16 | 1.15 |
| Physical 0.1.57 | 0.77 | 1.07 | 1.17 | 1.18 | 1.13 |

| Rear axle in slides, total force over the same corner's at 5.5-8° | 8-10° | 10-13° | 13-20° |
| --- | --- | --- | --- |
| Real (80 % range; corners) | 1.00 (0.99-1.01; 74) | 0.97 (0.96-1.00; 34) | 0.97 (0.90-0.99; 9) |
| Physical 0.1.57, `slide_slip` 0.2 | 0.98 | 0.94 | 0.91 |
| 0.1.58, 0.3 | 0.99 | 0.97 | 0.93 |

- **Neither axle's peak height holds** ([below](#held-on-the-real-motion)). The real front here agrees with that check (1.14 at 5-7°, 1.15
  at 7-9°), but ours was worked out from the car's side acceleration, which on 0.1.71 reads 0.05-0.08 under its tyres' own force (1.20 and 1.29 at 6
  and 8° in the same samples).
- **Past the peak ours fell too early.** The real rear keeps more than 0.2 gives in all eight variants of the
  uncertain inputs and all six of slip source and scale (1-6 points; three of the six leave room for none). Changed in 0.1.58
  ([tyre-evidence.md](tyre-evidence.md#the-fall-past-the-side-peak)).
- Below 5° the real front is softer: partly its steering and suspension giving, not told apart, so left alone.
- The replay on 0.1.58: gentle 28.1 %, medium 19.8, near the limit 17.6, direction change 17.8, all but slides 17.9, slides 52.4.

## What 10 % would take

The logs do not allow it. Turns but slides, days not used for the fit (2026-12-29, Physical 0.1.58):

| Yaw error, % | Gentle | Medium | Near the limit | All but slides |
| --- | --- | --- | --- | --- |
| Physical, from specs | 27.8 | 17.6 | 17.0 | 17.7 |
| Physical, 26 values fitted to the free drive | 16.7 | 12.4 | 14.5 | 15.2 |
| Boosted trees on the same inputs' last 2 s | 8.3 | 8.6 | 10.8 | 10.8 |

- Gentle and medium turns reach 9-10 % with steering give and a slower ratio (15.2), at a point's cost near the limit.
- Near the limit 8 % of the time holds 41 % of the error: the tail steps out, or the wheel moves fast. Little is won by the road's bank
  and crests (0.2), the best grip per session (0.3) or faster steering logging (about 1 at most).
- **The free drive cannot judge the rear.** Nobody catches the car, so it favours a rear that grips too well: with one set of values
  5 % less rear side grip takes it from 4 spins to 367. A better score is not a better tyre.

## Held on the real motion

The car is kept on the real yaw rate and [sideslip](#grip-against-slip-angle) by side forces at its axles, on the ground; what
they have to be is our error in axle force, at the real state, with nothing building up. `./dev gt86` does it beside the free
drive and keeps both in `data/gt86-replay.csv`: the calibrated car, all 41 sessions, 60 % of the driving over 12 m/s (elsewhere the
sideslip is not known). Coasting at steady yaw rate and slip, Physical 0.1.71:

| Side force over load | Real | Ours | Corners |
| --- | ---: | ---: | ---: |
| Front, 3-5° | 1.02 | 1.08 | 784 |
| Front, 5-7° | 1.14 | 1.24 | 570 |
| Front, 7-9° | 1.15 | 1.30 | 188 |
| Rear, 3-5° | 1.05 | 1.19 | 1,040 |
| Rear, 5-7° | 1.12 | 1.33 | 200 |
| Rear, 7-9°, shown only | 1.18 | 1.38 | 6 |
| Front, countersteering in slides, any pedal | 0.84 | 0.95 | 30 slides |
| Rear, the same | 0.98 | 1.17 | 30 slides |

- **How to read it.** The real force is ours and the push together, less the road's slope. Coasting is the brakes off and both axles' drive
  under 0.12 of their load; steady is the slip changing by less than 3 deg/s for 0.1 s of a corner or more. The front's slip is read with
  the steering at 15.1, so the steering's give counts as slip. All days, because the held-out ones have only 95 of the rear's 200
  corners at 5-7° and 16 of the 30 slides, and bins compare only over the same days. The check fails when a row moves away from the real
  car by more than 0.01, the slides' error half a point. A bin under 100 corners cannot fail it.
- **The road's bank is not grip.** These tracks lean into their turns, by 1.5° in the middle (10/90 % of 839 places: -0.3 to 4.0; the accelerometer's
  vertical reading alone gives 1.5° too), and the held car stands on a flat plane, where speed times yaw rate all counts as tyre force: 0.05-0.07 too much in these rows. So the real
  car's whole side force over its load is the direction of the force its accelerometer feels, less the body's lean of 1.7° per g, zeroed on each
  log's straights. That it can be trusted: between passes of 781 places at different speeds the reading grows by 1.030 (80 % range 1.028-1.033) of
  the path's side acceleration, and the lean alone gives 1.030; left and right turns agree within 0.02; the bank of each place taken out
  instead, from the GPS's course, gives the rows within 0.025.
- **What it can tell.** Our own free drive put in as the real car comes back within 0.01, on a flat road and on one leaning
  1.5°, wherever a row has over 60 corners. 5 or 10 % less grip moves the real rows by 0.006 at most (0.008 in the rear's last). Closing the
  hold's gap in 0.02 or 0.05 s for 0.03 moves them by 0.007 (0.011), the slides' error by 0.2 points. The GPS's delay, 0.08 s, is known to
  0.01-0.02 s: 0.07 or 0.09 s takes the front's surplus at 3-5° from 0.06 to 0.09 or 0.03, the rear's from 0.13 to 0.16 or 0.12, the rest by
  0.02 at most. A change of the physics reads finer than that: the delay is the same before and after.
- **Both axles grip too much, the rear more**: the front by 0.06, 0.10 and 0.15, the rear by 0.13 and 0.22, at 5-7° on every one of the 14 days.
  With 10 % less grip the front is within 0.03 everywhere and the rear still 0.06-0.10 over. The real car wears
  [track tyres](#method), ours a rally tyre, so what both axles have too much says nothing sure of the rally tyre. The rear's extra is no
  such matter: the real axles level off nearly alike; ours part, because the rear carries less of the load transfer (the front 64 %,
  from the damper pots) and our tyre gains grip as its load falls.
- **In the slides the front is wrong too.** Within 0.25 s of countersteering ours is 0.11 too strong at the front and 0.18 at the rear, and the
  force error is 33 and 29 % (root mean square, as the yaw error). Near the limit it is 21 and 23 %. So
  held, slides are 1.3 to 1.6 times as wrong as other fast turns; driving freely three times (47 against 15 %), the rest being nobody catching
  the car. Judged over the whole turns that hold them it would be 23 and 26 %, but only 14 % of that time is near countersteering. Part of the
  error is the method's (4-8 % with our own car as the real one) and part the logs' noise, not known how much. Sideslip is known in
  30 of the 115 slides.
- The figures below are an earlier study's (scratch, the car from its specs), read on a flat road: their differences stand, their levels do not.
- **A light wheel gripped too well; changed in 0.1.59.** `N_MU_Y` 0.87 is fitted over 2-6 kN and ran on below: 1.20 of the 4 kN level
  at 1 kN, 1.31 at 0.5. Four published road sets, linear in load, give 1.06-1.14 and 1.06-1.17. Below the reference load the
  friction now goes straight on (`brush::load_factor`): 1.10 and 1.11, braking 1.05 and 1.06. Above it the
  power stays: the Goodyear sweep follows it to 10 kN (0.88), and a straight line would take 5 % from a wheel at 8 kN.
  - Held, steady slip of 4-9°, real less ours: front coasting -0.019 → -0.005, rear -0.150 → -0.131, rear on the power -0.180 → -0.160.
    The free drive is no better: all but slides 17.9 → 18.1 %, spins 4 → 6.
  - Scorecard 77 → 78 rows in band: `tarmac-peak-fx-load-exponent` 0.933 → 0.943 (band from 0.94), the side's 0.850 → 0.868.
  - Eight cars: cornering peak 0 to -1.3 %, stop from 100 km/h 0.13-0.33 m longer, 0-100 the same, speed gained out of tight
    1 g corners 0 to -1.2 %, the Peugeot 205 T16 E2 -2.4 % (sixteen radii). The grip level was not raised to make up for it.
  - Nothing was retuned after it: the grip rows are stated at 4 kN, where the factor is 1, and wet, locked and sliding shares are ratios at
    one load. The eight cars' tarmac setups (`./car drive`) behave as before on their own tyres, 22 clean runs of 32 for 23. Their grips
    on NGP rank the same before and after on the four cars tried both ways.
- The rest of what the rear has over the front is not explained: a more even transfer (0.55) helps the rear by 0.04 and spoils the front by 0.07. The
  rear suspension is guessed, so it says nothing sure of the tyre.
- **The rear's stiffness holds.** Bank taken out, on 0.1.71, the real rear slips 0.12 and 0.18° more than ours at 0.6 and 0.8 of its load, the
  front 0.26 and 0.30°; at 1.0 0.49 and 0.39°, where the level tells.
- **The differential and the drive split hold**: each rear wheel's slip under power is within 1 point of the real one's nearly
  everywhere, 1.6 at worst.
- **Drive and braking in a turn: no fault found.** The real tyres lose up to 0.05 more side force than ours on moderate brakes or
  power at steady slip. A friction shape that takes part of this away (exponent 1.7 for the ellipse's 2) breaks three measured rows that hold
  now. Under hard braking the front is 0.2 low, on guessed brake balance and few corners: open.
- Of 1,626 moments where the tail steps out, 82 % come on the throttle, 11 % under braking, after no more bump than elsewhere.
- Fitting the car to this error alone gives one that loses the tail in 12 % of one-second free runs (1 % before): rejected.
- The study's scripts: `~/rerbr-dev/hunt-analysis/scripts/gt86-held/`.

## Two Revs cars: does the steering give?

`harness/revs_replay.py`: a 1963 Corvette Grand Sport (5 outings, 102 min, Palm Beach and Laguna Seca) and a 1965 Ferrari
250 LM (3 outings, 55 min, Palm Beach) of Stanford's Revs database, ODC-BY 1.0. Their steering was measured at the wheel
against the road wheels, so no steering ratio is guessed. Tyre: the catalogue's `classic-tarmac` in their sizes.

The rule, set before the first run: steering give goes into the physics only if both cars understeer too little below 0.8 g
without it. **It fails: the 250 LM does, the Corvette understeers slightly too much.** Front less rear axle slip at steady g,
deg (steering less wheelbase x yaw / speed; needs no sideslip sensor):

| | 0.2 g | 0.4 g | 0.6 g | 0.8 g | 1.0 g |
| --- | --- | --- | --- | --- | --- |
| Corvette, real | 0.05 | 0.09 | 0.32 | 0.54 | 1.44 |
| Physical | 0.07 | 0.19 | 0.40 | 0.74 | 1.95 |
| Physical, compliance 0.05 | 0.10 | 0.31 | 0.60 | 0.94 | 2.12 |
| Physical, compliance 0.15 | 0.19 | 0.49 | 0.93 | 1.39 | 2.58 |
| 250 LM, real | 0.09 | 0.32 | 0.61 | 1.28 | 2.40 |
| Physical | 0.02 | 0.10 | 0.23 | 0.36 | 1.08 |
| Physical, compliance 0.05 | 0.05 | 0.26 | 0.30 | 0.44 | 1.26 |
| Physical, compliance 0.15 | 0.12 | 0.38 | 0.51 | 0.85 | 1.66 |

- **The guesses do not turn it** (`--sweep`): the 250 LM stays under the real car over every range; the Corvette falls under
  its own at 0.6-0.8 g only with 270 mm front tyres for 230 or 45 % of the load transfer in front for 60, and then by 0.01-0.09 deg.
- **The tyres' stiffness is the bigger unknown.** At 0.6 g the Corvette's axles both slip 0.8 of ours, which leaves nothing for
  the steering; the 250 LM's 1.4 (front) and 1.2 (rear). Nobody published either car's tyres.
- **The yaw error is no judge here**: 54 % (Corvette) and 49 % (250 LM), because the car spins 41 and 15 times where the
  driver caught it. All that adds understeer lowers it, compliance too, also on the Corvette whose balance it spoils. A tenth more grip
  leaves 7 and 2 spins; the Corvette without its differential's lock under power 5.
- **Grip: the first real check of `classic-tarmac`'s level**, front axle side force over load at the same slip angle, 4 / 6 / 8°:
  Corvette 0.96 / 1.07 / 1.14 (Laguna Seca alone 1.07 at 8°), ours 0.94 / 1.05 / 1.07; 250 LM 0.79 / 0.92 / 1.00, ours 0.99 / 1.11 / 1.14
  and still climbing at 10° where ours is past its peak. Right for one, about 15 % high for the other. Race tyres, not named: no
  reason to move it. (Until 2026-12-28 this said 10-15 % low for the Corvette, from the most g held for 1 s, 1.19-1.24 against
  ours 1.04: a best moment, not the tyre's level. So low grip does not explain its spins.)
- **Power and brakes in a turn: no common error.** Extra rear slip at the same lateral g, scratch analysis, 80 % range by bootstrap:
  on power (0.25-0.5 g) Corvette 25 % (18-39), ours 28; 250 LM 2 % (-4-6), ours 26, and still 10 with a fifth more grip and no
  differential lock. On the brakes 8 % (1-19) and 14; -4 % (-8-2) and 10. The 250 LM's is not explained.
- **The answer to the wheel is on time**: steering to yaw at 0.8-1.3 Hz and 15-35 m/s takes 60-100 ms in all three cars, ours
  within about 20 ms of each.
- The first run had the Corvette's rear springs at 22 kN/m, stiffer than its measured roll allows; at 18 the result is the same.
- Estimated: springs, CG height, yaw inertia, load transfer split, tyres, camber, brakes. The gear is read from engine speed.

### Pressure and heat on the Revs cars

`scripts/heavy.sh python3 harness/revs_replay.py --thermal` repeats the eight outings on Physical
0.1.63. Compare with the fixed control in each row. The original steering study above used an
earlier build. The warm start uses 60 °C, the cold one 20 °C. Both weather and setup are assumed.
The gas trial interprets 2 bar at 60 °C. Cells give non-slide yaw error (%) and spin count.

| Car, start | Fixed | Road conduction ÷ 10 | Gas | Gas and road |
| --- | ---: | ---: | ---: | ---: |
| Corvette, warm | 74.83 / 77 | 83.28 / 117 | 76.40 / 80 | 90.13 / 133 |
| Corvette, cold | 77.97 / 83 | 79.32 / 91 | 75.03 / 77 | 78.37 / 89 |
| 250 LM, warm | 50.31 / 16 | 50.33 / 18 | 50.70 / 16 | 53.87 / 22 |
| 250 LM, cold | 50.61 / 17 | 49.62 / 16 | 47.99 / 14 | 48.31 / 14 |

Lower road conduction regresses the warm Corvette severely. Gas alone helps both cold starts
but neither warm start. At 0.8 g the warm Corvette still has too much front minus rear slip and
the 250 LM too little across the four trials. Neither log measures temperature or pressure.
Frequent simulated spins limit the handling comparison.

## Limits

- Anti-lock and compliance were added after seeing the first results. The original baseline has rigid mounts.
- Guessed, for want of data: suspension points, camber, tyre spring rate, differential, damping, mass with driver.
- The baseline omits banking, crests, track-specific grip, measured tyre charges, initial wear and stability control.
- The logs' project reports 14.0 % for its own fitted model on other sessions and turns: not comparable directly.
