# Part throttle in Physical

Physical 0.1.62, 2026-12-30. **Keep the nonlinear air path. Confidence in any one car's pedal travel
is low.** Three things can make a car pull hard on a small input. The linkage or ECU can open the
plate quickly, that opening can already pass most of the air at low rpm, and the engine can make too
much torque for the measured pressure. A full-power curve alone cannot separate them.

## What the cars do

The [bench](../crates/rerbr-car-physics/examples/part_load.rs) uses the car importer, gravel defaults,
warm oil, 20 °C, 101325 Pa and a rolling signal to exclude launch control. It steps the engine at 720 Hz
with rpm fixed. At each speed start closed for six seconds. Compare a step from there with a step after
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
  the combined inlet. All three schedules agree up to 30% pedal. The actual cam is unmeasured.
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
  were on the linkage. The pedal exponent remains an estimate.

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

1. Make the calibration insensitive to redundant trailing rows. Keep the knot needed for interpolation
   near the limit. Check peak power, part load, spool and braking before adopting a revised fit.
2. Record slow pedal crossings and holds near 10% after lifts at several rpm, with anti-lag state,
   throttle position and boost. Compare acceleration over the first 200 ms and first second separately.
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
