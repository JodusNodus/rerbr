# Tyre grip against reality (ours)

See the [current rig chart](../docs/tyre-model.md#how-much-grip) and [decisions](physics-decisions.md#tarmac).
Historical tables below retain their test versions.

Where Physical's grip sits against published data, for every tyre on every ground it meets. The aim (owner,
2026-12-26): each combination at the middle of a believable range, or a bit above.

- Our grip: one table a tyre, the `grip` of `data/tyres/*.json` ([SOURCES.md](../data/tyres/SOURCES.md) "Grip").
- Ranges: `data/tyre-ranges.csv`, 238 rows over 119 combinations (tyre, material, `side` / `brake` / `locked`, low,
  likely, high, kind, basis). At one wheel: 4 kN, 60 km/h, a new tyre at its working temperature.
- Check: `crates/rerbr-car-physics/tests/tyre_ranges.rs` runs each row through the real wheel and fails outside its
  range. The table, in seconds: `cargo test -p rerbr-car-physics --test all tyre_ranges -- --nocapture`.
- Evidence: 381 readings with links in `~/rerbr-dev/references/sources/grip-ranges-2026-12/`, sources in the
  `INDEX-grip-*.md` beside it. WRC telemetry: [tyre-evidence.md](tyre-evidence.md).
- **We found no published full rally-tyre force curve.** Almost every range is inferred from WRC telemetry or
  taken from road, semi-slick, off-road and truck tyres.

## Where each tyre sits (0.1.44)

Peak side grip, ours (range). Soft types equal their medium or hard one within 0.02.

| Ground | Tarmac dry | Tarmac wet | Gravel | Snow, studded |
| --- | --- | --- | --- | --- |
| Tarmac, dry | 1.36 (1.15-1.55) | 1.21 (1.00-1.35) | 1.08 (0.90-1.25) | 0.95 (0.75-1.10) |
| Tarmac, damp | 1.10 (0.90-1.25) | 1.03 (0.95-1.25) | | |
| Tarmac, wet | 1.02 (0.70-1.15) | 1.10 (0.85-1.20) | 0.84 (0.65-0.95) | 0.81 (0.65-0.90) |
| Gravel, thin layer, dry | 0.85 (0.65-0.92) | 0.85 (0.65-0.92) | 0.99 (0.85-1.10) | |
| Gravel, deepest, dry | | | 0.96 (0.77-1.00) | |
| Gravel, thin layer, wet | | | 0.82 (0.65-0.98) | |
| Packed earth, dry | | | 0.92 (0.80-1.10) | |
| Packed earth, wet | 0.24 (0.10-0.35) | 0.35 (0.20-0.50) | 0.63 (0.35-0.70) | |
| Grass, dry | 0.53 (0.40-0.62) | 0.51 (0.40-0.62) | 0.64 (0.50-0.75) | 0.64 (0.50-0.75) |
| Grass, wet | 0.21 (0.12-0.27) | 0.27 (0.20-0.38) | 0.40 (0.28-0.50) | 0.40 (0.28-0.50) |
| Packed snow | 0.27 (0.15-0.32) | 0.28 (0.15-0.32) | 0.32 (0.22-0.40) | 0.88 (0.69-0.98); over ice 0.94 |

Ice: studs 0.77 static (inferred 0.45-0.95, likely 0.65); unstudded tyres near 0.12 (road tyres 0.09-0.17).

## Strongest evidence

| Ground | Evidence | Kind |
| --- | --- | --- |
| Dry tarmac | Semi-slick stops, mean 1.27-1.37 g (Auto Bild 2026); WRC apex g p90 1.49 España, 1.40 Corsica, 1.17 Ypres, downforce included | proxy; measured on cars |
| Gravel tyre on dry tarmac | 0.79-0.82 of tarmac tyres (España 2018-19 telemetry) | inferred |
| Tarmac tyre on unpaved ground | Monza 2021 SS15/16, 11 passes at [Rondò della Stella](#tarmac-tyres-at-monza), 0.57–0.74 g | GPS, whole cars |
| Wet tarmac | WRC full wets 0.87-0.92 of the dry passes (España 2018); semi-slicks 0.54-0.66 of their own dry stops; sport road tyres cornering 0.77 falling to 0.73 with speed (GT86 logs) | measured on cars; proxy |
| Gravel | WRC Finland 2021; level unchanged | inferred |
| Snow, studded | WRC Arctic 2021 and Sweden 2017-23, below. In the upper half since 0.1.49 (user): 1.2 on the studded types, deep snow 0.79 (0.40-0.86) | inferred |
| Deep gravel | WRC saturated braking on Estonia, Portugal, Sardegna, Acropolis and Safari 5-14 % under Finland. Road and all-terrain tyres on loose stone read 0.55-0.77: not a rally tyre's level, so not used | inferred |
| Snow without studs | Summer over winter tyres 0.40-0.63 | proxy |
| Studs on ice | 90-100 N a road stud (VTI 966) × 20-25 studs; one car's laps 33.1 s on 7 mm studs, 51.0 s on road studs | inferred |
| Grass | NHTSA SAE 1999-01-1287, very wet: ABS 0.27, locked 0.19; Cenek 2005; DeLeys 1986 | proxy |
| Wet clay | Smooth over treaded tyre 0.20-0.25 (WES 3-703) | proxy |

## Tarmac tyres at Monza

- WRC GPS (Monza 2021 SS15/16 via [rally_wot.py](../harness/rally_wot.py)), excluding
  [Rovanperä on snow tyres](https://www.rallylink.it/cms20/index.php/monza-2021). The southern arc of
  [Rondò della Stella](https://www.openstreetmap.org/way/43560381) (200–340° anticlockwise from east around
  45.62425 N, 9.28623 E) gave 0.57–0.74 g across 11 passes, median 0.63 g at about 48 km/h. For each pass,
  v²/(R g) uses GPS path length over elapsed time for v and a circle fit for R. The map says `ground`.
  The material, depth and how close the drivers were to the limit are unknown.
- Physical 0.1.59, 2021 i20 Coupe WRC, tarmac setup with two dry and two soft tyres on flat dry 15 mm gravel
  (material 49, assumed). All four steering controller settings held all 11 mean speeds and fitted radii for 140°
  within 0.8 km/h and 0.7 m. At 28 m the highest speeds held in 0.5 km/h steps were 52.5–53 km/h, or 51–51.5 with
  the tyre's lateral peak lowered from 0.857 to 0.800 (dry gravel `side` × 0.92958). Both held Sordo's 0.70 and 0.63 g.
- Katsuta's 51.1 km/h at 27.6 m (0.74 g) on the 2018 Yaris WRC as a proxy for 2021, soft tarmac tyres. At 0.857
  all four settings held it with about 6° of body sideslip, at 0.800 three did with about 10°. The speed and line
  alone cannot establish the peak of one tyre.

## Cornering across the catalogue (Physical 0.1.59)

[Tyre and car results](../data/tyre-corners.csv) cover the ten Pro and Classic types on 34 materials, including
every reference in `Ground::reference` and every material in the range table. At 4 kN and 60 km/h, all 238 bounds
on 119 pairs held. A blank in `metrics_in_range_table` means no published range here. Even the ten rows called
measured are summer tyres on ice. None measures a WRC tyre directly.

The car columns give the highest lateral g found with a 2021 i20 Coupe WRC over 140° at 28 m. The car took the
tyre family's default setup, new tyres and a flat pad of that material. Two steering controllers used radial error
and yaw rate, one also correcting sideslip. A speed search to 1 km/h required the car to hold within 0.8 km/h and
0.7 m for the arc after settling for at least 2.5 s. Low grip needed longer settling and slower steering. Slides count.
On 49, the 0.80 g run with dry tarmac tyres took 33° of body sideslip. These are speeds a driver held in the model.

[WRC comparisons](../data/tyre-wrc-corners.csv) cover all six Pro types. The GPS logs in `~/rerbr-dev/wrc-telemetry`
and `~/rerbr-dev/references/datasets/wrc-*-rally1-telemetry` carry no tyre, water depth or road material channel.
Event reports below identify the tyre family and conditions. Individual compounds, depth and the game's material
remain assumptions. Alternative rows reuse the same bends. Classic tyres, bare ice, grass and specific earth or
stone depths lack an identified WRC comparison. Monza's winter tyres were [unstudded](https://press.pirelli.com/wrc-champions-to-be-crowned-on-home-ground-for-pirelli/).

- Around local peaks of heading change over 1.6 s, fit 140° and 90° arcs separately within 6% of the angle,
  at 35–100 km/h and 15–100 m radius. Reject GPS gaps over 0.61 s, radial scatter over 0.46 m, speed deviations
  over 22.5% in fifths of the arc, and disagreement over 20% between v²/R and v times mean heading rate.
  Group by event, conditions, turn direction and centres of the time windows within 25 m. Take one pass per
  drive and the median per bend. The 119 long arcs and 944 shorter arcs overlap.
- For each bend the pass nearest median g supplies the speed and radius. The i20, 2018 Yaris and 2019 Fiesta WRC
  are proxies, including for Rally1. Apply the same pad tolerances as above. The second test changes speed to
  give the heading estimate at that radius. The body channel is the absolute mean of accx/100 taken 0.2 s earlier.
  The median maximum speed difference from the mean in fifths was 7.3 km/h over 140° and 6.5 over 90°. None of
  the representative passes held both pad tolerances. The counts measure how hard a steady circle is for the model.
  Real drivers change speed and line, and the flat pad lacks camber, cuts and crests.
- [Spain, wet against dry](../data/tyre-spain-wet-dry.csv). Pair [Toyota's full wets in 2018](https://toyotagazooracing.com/release/2018/wrc/rd12-day3/)
  with [2019 asphalt](https://toyotagazooracing.com/release/2019/wrc/rd13-day2/) by turn direction and nearest
  midpoint within 25 m, once per bend. Compare the Yaris on 39 with wets and 37 with dry tyres at the wet pass's
  radius. Median wet/dry g was 0.89 vs 0.80 in the model over 40 bends of 90°, 0.89 vs 0.81 over ten of 140°.
  Tightening the match to 10 m gave 0.89 for the crews (35 bends). Latvala alone gave 0.90 (30 within 15 m).
  Two dry years, 2019 and [2022](https://press.pirelli.com/rally-catalunya-domination-of-ogier-and-hard-tyres/),
  gave 1.00 over 48 bends. Water depth and how near the limit each pass was remain unknown.
- Spain 2019, gravel tyres on [La Fatarella's paved sections](https://www.rallyracc.com/2019/en/ss_la-fatarella.html).
  The 25 bends of 90° gave 0.86 of the dry asphalt stages' median g by circle, 0.84 by heading and 0.82 by body
  channel. The Yaris gave 0.79 over the same 25 radii. Roads differ between the crews' two sets. The surface split
  uses [OpenStreetMap](https://www.openstreetmap.org/copyright) in `wrc-espana-2018-2019-mixed-asphalt/osm.json`
  in the source library, requiring 95% agreement along the arc and 60 m beyond each end.
- On the same assumed wet gravel (51), soft tyres held 2 of 43 [New Zealand](https://press.pirelli.com/new-zealand-rally-rovanpera-becomes-world-champion-on-scorpion-soft-tyres/),
  1 of 13 [Estonia](https://press.pirelli.com/terenzio-testoni-the-versatility-of-the-soft-gravel-tyres-confirmed-on-the-first-day-of-rally-estonia/)
  and 17 of 47 [Sardinia](https://press.pirelli.com/soft-scorpions-tame-the-mud-and-unexpected-water-splashes-at-the-sardinia-rally/)
  90° targets. The heading test gave 6, 4 and 32. A single wet-gravel correction cannot be inferred.
- [Sweden](https://press.pirelli.com/sweden-rally-studded-tyres-unique-choice-for-the-northernmost-race-of-the-season/)
  gave 0.83 g by circle and 0.70 by heading across 52 bends of 90°. The i20 held 0.77 g on 101 and 0.81 on 117
  at 28 m. The faster turns and braking below give a separate check.

Other stage and tyre reports used in the table include [Finland](https://press.pirelli.com/scorpion-kx-soft-stars-on-opening-day-of-rally-finland/),
[Sardinia 2022](https://press.pirelli.com/terenzio-testoni-the-tyre-strategy-aligns-with-the-days-expectations-excellent-reliability-proven-for-both-the-hard-and-soft-scorpions/),
[Estonia on Saturday](https://press.pirelli.com/pirelli-imposes-the-soft-five-rule-on-rally-estonia/),
[Ypres](https://press.pirelli.com/ypres-rally-belgium-saturday-under-the-banner-of-the-hard/),
[Japan](https://press.pirelli.com/testoni-satisfactory-2022-season-for-pirelli-we-are-already-working-on-the-next-championship/),
[Monte Carlo](https://press.pirelli.com/rallye-monte-carlo-ogier-and-soft-tyres-dominate-an-unprecedented-race/)
and [Spain 2018](https://news.motorsport.michelin.com/en/articles/Loeb-Citroen-and-Michelin-return-to-their-winning-ways).

## Tyre utilisation on the car (Physical 0.1.59)

[Per-wheel results](../data/tyre-utilisation.csv) for the same 340 pairs as [the rig](../data/tyre-corners.csv).
The rig's `rig_side` isolates the reference tyre. Here the 2021 i20 Coupe WRC keeps its tarmac variant, sizes and
default setup throughout. A left steering ramp at 60 km/h adds 8% lock per second to 65%. Each row averages
the six samples spanning 0.49 s with the highest absolute mean body lateral g, chosen before CSV rounding.
Slides count. The WRC GPS passes lack wheel loads and forces for a direct comparison.

- Every 98 ms, `rig::capacity` takes the brush just before contact with that wheel's load, camber, speed, surface,
  pressure, temperature and wear. On fresh copies it sweeps slip ratio from −1 to +1 and slip angle through ±45°.
  Each held slip gets 2 s of the exponential carcass solution in one step, before heat updates. Intersect the
  49 × 49 grid of force vectors with the ray through the actual (forward, left) force. The furthest crossing
  estimates the peak for that mix of drive or braking and cornering. Includes gravel displacement, excludes
  rolling moment and water drag. All 340 side peaks matched the held rig at 4 kN and 60 km/h within 0.64%.
  A 97 × 97 grid shifted peaks by at most 0.65% across seven force directions per pair there.
- `force_per_load` and `peak_per_load` sum actual magnitudes and directional peaks respectively over summed load.
  The percentages divide summed actual by summed peak for each wheel, axle and car. Airborne wheels contribute
  neither. Transients and grid resolution can put a reading above 100%. Low use can mean little demand or a slide
  past the peak. Check slip and `slide` (whole patch sliding from 1). The four peaks need not be attainable together.
- With dry tarmac tyres the i20 used 99% front and 79% rear on dry tarmac (37), 99% and 95% on shallow dry
  gravel (49). On 49 the 0.801 g peak took 13.6° body sideslip. The checks' Golf on its own tarmac setup used
  98% and 82% there at 0.778 g. Changing only the i20's front diff to open raised its peak on 37 from 1.182
  to 1.222 g and lowered it on 49 to 0.778 g. Disconnecting only the front bar gave 1.211 and 0.806 g.
  A wheel's spare capacity alone cannot identify the part causing the split.
- Wet tyres on 39 against dry tyres on 37 gave 0.803 of the reference side peak and 0.818 of the i20's lateral g.
  Total utilisation barely changed (88.9% wet, 88.7% dry). In this test most of the gap is already in the tyres
  and ground. The Spanish passes above differ in speed, line and water.

Run `cargo run --release -p rerbr-car-physics --example tyre_use -- --summary "$(scripts/checks-car.sh)/car.json" tarmac rally-tarmac-dry 49 ramp-steer,60,0.08,0.65`.
Omit `--summary` for the trace. Substitute a spec or unpacked NGP pack directory and optionally append a setup
name. The family selects the car variant independently of the tyre and material.

## Searching the lateral grip tables (Physical 0.1.61)

Run `python3 scripts/tyre-calibrate.py /tmp/rerbr-tyres CAR [CAR ...]` with specs or unpacked NGP pack directories.
[Search summary](../data/tyre-calibration.csv) uses the 2021 i20 Coupe WRC, 2018 Yaris WRC and 2019 Fiesta WRC
in that order. Each uses the tyre family's variant and default setup. Only the probe's copies of the tables change.

- Try dry and soft tarmac tyres together and full wets separately on wet tarmac (0 to +3% in 0.5% steps),
  both gravel tyres on wet gravel (0 to +6%) and all three tarmac tyres on dry gravel (0 to −6%, both in 1% steps).
  These are search choices. Each flat-pad measurement depends on at most one change. Combine the 24 trials with
  the baseline, recalculate ratios across tyres and check any winning combination by measuring it directly.
- Compare the median across cars at 60 km/h, four upright fitted wheels each at a quarter of weight plus aero load,
  each at its pure side peak. No load transfer, steering, diff or suspension. The separate `pad_` results use the
  actual steering ramp above. Neither test knows the stage's water, banking, tyre condition or line.
- Score the sum of relative misses. Spain uses the interval between the two GPS medians on odd 90° pairs.
  New Zealand on 51 counts only a shortfall against both medians, Monza on 49 only a shortfall against 0.74 g
  on either dry or soft tyres. Spare grip costs nothing there. Ties take the smallest sum of percentage changes.
  Even Spanish pairs, Estonia and Sardinia are cross-checks. The Spanish halves share roads and crews.
- Keep the 238 range checks, 15 bounded outcomes and Classic shares. As a conservative search rule also require
  unchanged straight rig forces. Count a second result excluding wider misses against the tyre tests' wet slide
  and speed bands, [wet gravel shapes](../data/tyre-targets.csv) and [Spain's same-rain comparison](tyre-evidence.md)
  at 49 and 69 km/h. These are proxies. Some crews' tyres are unknown and the slide data are generic.
- `grid.csv` lists all combinations. `effects.tsv` gives the baseline and changed readings per trial, including
  per-wheel use, loads, speed, pressure, heat, wear and combined slip. Car indices follow argument order.
  `straight_mu`, `mixed_mu` and `stop_m` are maximum absolute shifts, `shape_fraction` the largest shift in
  the fraction of peak side force on the 0–90° sweep. Speed columns give full wet over dry tyre peaks on 39.

All 2,401 combinations met the ranges and decisions, 63 also kept Classic shares and three also kept straight
rig forces. Both gravel edits move longitudinal force before saturation because the gravel shear scale takes
the ratio of longitudinal to lateral grip (`loose.rs`, `s0x`). Wet gravel gave 0.880 g against New Zealand's
0.877 by heading and 1.008 by circle fit, dry gravel 0.892 g against Monza's 0.74. Neither establishes a correction.

Full wets alone at +1% moved the ideal wet/dry ratio from 0.799 to 0.804 (pad 0.817 to 0.822, Spanish check
pairs 0.892 by circle, 0.906 by heading). The largest stop change was 2.5 mm. At 69 km/h the same-rain ratio
of full wet to dry tyre peaks rose from 1.077 to 1.084 against crews at 1.01 (0.99–1.03). Even +0.5% widened
that miss. Only zero cleared both screens. Keep the dry and saturated rows.

### Speed, wetness and standing water

[Wet and damp maps](../data/tyre-rain.csv), normal wear. Sample 0.8 m either side of the drive line every
0.5 m or less, weight by distance and use their wetness (nearest 0.05) and extra water (nearest depth in
`tyre_rain`, capped at 20 mm) on **one** road family, fine clean tarmac. Divide mean side peaks at 4 kN by
the dry tyre on dry (`over_dry`) or the dry tyre in the same conditions (`over_other`). No wake or car dynamics.
These four stages illustrate the game's rain. We don't know the water on the Spanish bends.

- [Full wets on damp tarmac](../data/tyre-damp.csv), Physical 0.1.60. At 50 km/h on 38 the Pro and Classic
  side peaks were both 0.962 of saturated (`uncorrected`), now 1.015 and 1.019. At 60 the Pro peak went from
  1.051 to 1.108 against an inferred 1.10. Road tests in [tyre-targets](../data/tyre-targets.csv) put lateral
  damp/wet near 1.00–1.01 at 50–60. No equivalent rally-tyre measurement.
- **Guess** for both full wets. Add 7.5% to lateral adhesion at wetness 0.25, fading as the mean of the shared
  damp weight and its square. Smallest half-point step tried with this shape that kept the reference peak
  falling in 0.05 wetness steps at 4 kN, 49–138 km/h without standing water. At 69 km/h and 2 or 6 kN neither
  tyre dipped below saturated. At 6 kN the Pro regained up to 0.031% in a step. No change to dry or saturated
  curves, other tyres or other grounds.
- Of the 340 tyre/material pairs only these two on 38 moved. At 60 km/h the Pro's side force as a fraction
  of peak moved up to 0.040, mixed friction by 0.058 and aligning torque by 6.3 N m. On the three cars above
  the median ideal peak went from 1.089 to 1.148 g and the steering ramp from 0.922 to 0.967 g. Straight rig
  forces held. The largest stop change was 28 mm.
- Full wet over the dry tyre in the same rain on wet maps, medians at 49 / 69 / 98 / 138 km/h, went from
  1.022 / 1.029 / 1.053 / 1.088 to 1.035 / 1.042 / 1.067 / 1.103. Closer to Spain except at 69 (crews
  0.99–1.03). Raising only peaks below saturated in bins without extra water already gives 1.036 at 69
  (`floor_over_other`). The crews' tyres are partly unknown. The saturated comparison above is unchanged.
- At 69 the full wet over the dry tyre on dry went from 0.794 to 0.805 (median), 0.809 with a further 1% on
  the wet row. Standing water costs under 0.002 of the dry peak on average on each wet map even at 138.
  Locally at 138, 10 mm on saturated tarmac takes the ratio from 0.780 to 0.545. Film speed loss starts at 60.
  Dry tyres in rain over dry still give 0.779 at 49 and 0.748 at 98 km/h, near the GT86's 0.77 and 0.73.
- [Speed trials](../data/tyre-film.csv) change the dry tyre's thin-film loss from 0.005 to 0.006 per m/s or
  the full wet's from 0.0014 to 0.0007 (`film`). Together they raise the wet maps' median advantage to
  1.082 at 98 and 1.136 at 138. The saturated ratios then exceed both Spanish bands at 1.129 and 1.205.
  Either change alone widens the miss at 69. Only five bends at 138. Keep both losses.

**Braking on full wets, Physical 0.1.61.** Compare peak braking at wetness 0.25 with 1 on fine clean
tarmac at 4 kN without extra water. These road tyres give the scale of the effect. The water settings
and tread patterns differ from ours.

- [SWOV R-73-08, appendix 8](https://swov.nl/system/files/publication-downloads/R-73-08.pdf#page=249),
  7 mm tread. Divide mean peak braking at 0.3 mm sprayed by that at 0.6 mm, 32 runs per depth and speed
  across sites, makes, pressures and loads. About 0.99 at 50 and 1.03 at 100 km/h (400 kgf alone 0.98
  and 1.03). Use the scan for runs 31 and 184, 0.95 and 0.82. At 120 on a drum
  [Löwer et al., Fig. 19](https://www.mdpi.com/2624-8921/3/1/6) give 0.92–1.00 for damp over 1 mm
  depending on pattern. Temperature may contribute. No matched full-wet rally test.
- In [the sweep](../data/tyre-damp.csv) `lateral` holds the 0.1.60 fit. `x4` through `x10` add 4–10%
  to longitudinal adhesion alone at damp. At 50 the Pro ratio rises from 0.927 to 0.982 with 6% and
  1.000 with 8%. Using the same 7.5% as lateral gives 0.995 / 1.007 / 1.012 at 50 / 100 / 120.
  Classic is within 0.001. Keep one estimate for both axes. The small loss at 50 remains below the
  generic 1.00–1.06 band. The full wet's damp/dry rises from 0.852 to 0.915, above the generic 0.70–0.85.
  Its saturated/dry is already 0.919. The dry tyre stays at 0.807 damp/dry and 1.100 damp/wet.
- Compared with 0.1.60 only the two full wets on 38 moved among 340 pairs. At 60 km/h Pro braking
  rose from 1.054 to 1.130 and drive from 1.053 to 1.129. The largest mixed-force change was 0.071
  times wheel load. Pure side force, aligning moment and ideal cornering peaks held. The three cars
  gained about 0.003 g in the steering ramp. Full-pedal stops from 100 km/h shortened by 0.28 m
  (i20), 0.28 m (Yaris) and 0.24 m (Fiesta). Across the 0.05 wetness steps from damp to saturated,
  both braking peaks stay within 1% of saturated at 50 km/h. The Pro minimum is at 0.55.
- Locked force changed by at most 0.006% across the water sweep. Its damp/wet ratio is still 1.12 / 1.17
  at 50 / 100 km/h against roughly 1.01 / 1.03 in the same SWOV groups (`U-BLOK`). At 100 on saturated
  tarmac the Pro locked/peak ratio of 0.523 is close to TRL's 0.49–0.52 on a different surface and
  water depth (`brush::wet_coulomb_loss`). Changing the sliding law would also affect cornering past the
  peak. Keep it and the shared 9.8% damp loss pending a matched sliding test.
- `half` and `off` remove half or all that loss. `q60` to `q100` replace it and the intermediate material scaling
  with 60–100% of each tyre's dry-to-wet change by damp (0.25), linear either side. Film and slip keep the actual
  wetness. At 90% both damp/wet braking ratios enter the generic 1.00–1.06 band, but the dry tyre's damp/dry
  braking falls from 0.807 to 0.760 and wet-tyre forces shift up to 9%. These comparisons start from
  `uncorrected` (0.1.59). In the CSV the ratios without a speed use 50 km/h. `max_shift` is the maximum
  absolute fractional change from `uncorrected` across speeds and wetness at 4 kN without standing water.

Reproduce with `cargo build --release -p rerbr-car-physics --example tyre_rain` and the retail maps
(`source scripts/dev-env.sh`). In one `scripts/heavy.sh` run, save `target/release/examples/tyre_rain` to
`curves.csv` and the same command with `"$RBR_DATA"/Maps/track-{41_M,42_M,43_N,44_E}.col` to `maps.csv`.
Run `python3 scripts/tyre-rain.py curves.csv maps.csv OUT` on those files. For the before/after car
checks compare `target/release/examples/tyre_score 0 0 0 0 CAR1 CAR2 CAR3` on the two versions with
the same three cars and order as the search above.

### Same driver in Spain

[Latvala at Querol and El Montmell](../data/tyre-spain-driver.csv), 2018 SS9/10 on Toyota's full wets against
2019 SS8/9 assumed dry, 2019 SS11/12 as a dry control. Pick Sordo's 2019 morning speed minima (40–170 km/h,
3 m/s slower than 3 s either side, at least 0.8 g). Take the nearest point within 10 m turning the same way
on each pass. Smooth GPS at 10 Hz over 0.5 s, reject gaps over 0.61 s, measure path speed times course rate over
1.0 and 1.6 s. Bin by Sordo's speed. Each column gives its own median. Speed squared assumes equal radius.
Compare with the ideal 2018 Yaris above at each pass's speed on 39 and 37. These ratios compare demand
with a flat-road estimate. The logs contain no wheel force measurements.

- At 41 matched bends the 1 s wet/dry ratios are 0.909 by heading and 0.876 by speed squared against 0.793
  ideal. Median demand is 1.014 g wet and 1.169 g dry against 1.132 and 1.427 g ideal. The median fractions
  are 90% and 81%. Matching the ratio alone would assume equal fractions. At the 33 with a repeat the two
  dry runs give 0.988 and 1.017. These estimates reuse the same rally as the earlier comparison.
- [Three bends](../data/tyre-spain-checks.csv) exceed the wet estimate in both windows by both heading and
  circle fit (radial scatter ≤0.46 m), all on El Montmell at 55–60 km/h. Ogier also exceeds the same car model's
  dry estimate at two of them in 2019. His actual car differed. Lappi's usable wet pass at the third stays
  below it. Check banking, cuts, line and repeatability before attributing these to the tyre. No measured
  bank or water depth here. Prioritise same-car, same-surface damp and wet tyre tests at controlled temperature.

Use `scripts/heavy.sh cargo run --release -p rerbr-car-physics --example tyre_score -- --speeds YARIS_DIR`
on the unpacked 2018 Yaris, saving stdout to `ideal.csv`. Run
`python3 harness/tyre_wet.py ~/rerbr-dev/wrc-telemetry ideal.csv --checks checks.csv` for the table and
the cross-checks. The GPS logs stay local.

### Checking the road assumption

[Ideal peaks](../data/tyre-wrc-ideal.csv), Physical 0.1.61. Use the same three cars and load assumptions as
the lateral search, interpolating each car's ideal at the group's median speed from a 1 km/h grid before
taking the median across cars. Each case names a tyre and material. A third field replaces the tarmac
wetness, a fourth sets a trial adhesion gain on both axes. Lateral g is positive in either turn direction.
The 63 original groups include alternative surfaces and overlapping 90° and 140° samples. Eleven more
rows change one assumption. They reuse observations.

[Same-driver repeats](../data/tyre-wrc-repeats.csv) use the independent speed minima and 10 m match above.
Require radial scatter ≤0.46 m for both passes and both windows. Each pass gets its own ideal at its own
speed in each window. Ratios are medians of first over repeat. Counts require **both** heading and circle
to exceed the ideal in **both** windows. Counts repeat across the two window rows. For the strongest
discrepancy take the smallest excess over all three cars, both methods, windows and passes at each bend,
then the largest of those minima. The sample index is on the reference pass at 10 Hz. The 0.05 g column
shows sensitivity to a margin, with no claim about GPS accuracy.

- **Spain, drying asphalt.** [Michelin](https://news.motorsport.michelin.com/en/articles/Loeb-Citroen-and-Michelin-return-to-their-winning-ways)
  identifies Loeb's hard tyres and [Toyota](https://toyotagazooracing.com/wrc/report/2018/12/summary/)
  describes the drying roads. Model the hard with our dry-pattern tyre. Across 37 bends his 1.202 / 1.380 g
  by heading / circle compares with 1.165 on 38, 1.215 at wetness 0.20 and 1.417 on 37. The same-day repeat
  assumes dry. On Sordo's 14 and 15 matched bends Loeb's median first / repeat speed squared was 0.995
  and 1.001 over 1 s. The damp assumption gives 11 first-pass excesses, wetness 0.125 gives five, dry one.
  No excess on the later passes against dry. Neither pass measures local wetness or the limit.
- **Trial.** Adding 4% at damp gives 1.203 g for the 37 bends, just enough for the lower estimate, but
  still leaves ten of those eleven excesses. The [rig](../data/tyre-damp.csv) at 50 km/h gives damp/wet
  braking 1.142 instead of 1.100 against the road-tyre proxy 1.00–1.06. The 6% trial also takes damp/dry
  to 0.854, past 0.85. Keep the existing transition.
- **Spain, rain.** Ogier's SS9 and SS10 files share 3,976 of SS9's 3,982 valid timestamp and position
  pairs on Querol. The historical table counts overlapping files as repeats. Its 13 bends provide no
  independent repeat evidence. Use SS9 only against 2019 SS8. On 12 matches the 1 s medians are 1.049 /
  1.100 g against 1.050 assuming a soft on saturated tarmac. Four exceed the estimate in both windows,
  two at wetness 0.75. Ogier's exact compound and water depths are unknown. Our soft and medium differ
  in temperature and wear, with identical reference grip.
- **New Zealand, rain.** [Toyota](https://newsroom.toyota.eu/rally-new-zealand-day-3/) reports changing grip
  in heavy rain and the [FIA](https://api.fia.com/news/wrc-repco-rally-new-zealand-fia-preview) describes
  cambered corners. On Breen's selection of SS8/11 and SS9/12 bends, Rovanperä exceeded the soft tyre's
  wet-gravel estimate on both passes at 9/17 bends. Eight exceeded all three cars, two by over 0.05 g.
  Selecting bends on Solberg or Bertelli instead gives 9/21 and 3/10 above the median. These sets overlap.
  On SS9/12, both Rovanperä and Neuville exceed every car by at least 0.12 g at Breen sample 5329, also
  seen with Solberg sample 5566. At that bend the damp-gravel row 50 covers the smaller estimates.
  The [terrain check](#banking-at-puhoi) below tests the flat-road assumption.

Run `python3 -B harness/tyre_conditions.py OUT ~/rerbr-dev/wrc-telemetry ~/rerbr-dev/references/datasets/wrc-2022-rally1-telemetry/Zealand I20_DIR YARIS_DIR FIESTA_DIR`.
The harness queues the sweep, using the unpacked packs in the search order. The `both2`, `both4` and
`both6` rows use the separate water-map command above.

### Banking at Puhoi

**Keep wet gravel at 0.1.61.** At Breen sample 5329, the road falls toward the inside of the
right turn in surveys on either side of the 2022 rally. A constant inward slope of 6.4% would
erase the smallest of the repeat discrepancies. The centred 3 m profiles give 10–14% across
the four passes, two windows and two surveys. The [per-bend results](../data/tyre-wrc-bank.csv)
give the following margins over the strongest car at each measured speed. A positive margin
means **every** estimate exceeded that car. A negative margin means at least one did not.

| SS9/12, Breen 5329 | Flat wet | 2016–18 profile | 2024 profile | Largest individual excess with banking |
| --- | ---: | ---: | ---: | ---: |
| Rovanperä | +0.122 g | −0.120 g | −0.076 g | +0.077 g |
| Neuville | +0.122 g | −0.114 g | −0.114 g | +0.064 g |

The three reference selections give 59 bend comparisons with overlap. Only 13 have usable
centred profiles. Of the 11 comparisons over +0.05 g on flat wet gravel, four pass that check,
all at this same bend (Breen 5329 and Solberg 5566). Both surveys remove the repeatable excess
on the centred lines. Shifting and widening the strips leaves at most +0.039 g there.
The other seven remain open. On Kaipara Hills at Breen 2965, for instance, the ground rises
by 1.06 m in one metre beside the GPS line. Counting the roadside as adverse camber would
exaggerate the shortfall.

**Method.** Keep the same GPS measurements and the same three speed-dependent ideals. Convert
the smoothed positions to NZTM2000, sample each survey bilinearly across the heading chord
every 0.1 s and average the outside-to-inside drop divided by width over each GPS window.
For flat ideal `f` in g and inward slope `b`, rotating the normal and lateral forces gives
`(f + b) / (1 − f b)` in g at a constant effective force ratio. The slope needed for a reading
`a` is `(a − f) / (1 + a f)`. Take the minimum over passes, windows and methods for
`break_even_pct` (signed, so a negative value means spare capacity on the flat). This
sensitivity calculation holds the flat ratio fixed, ignoring changes
in tyre load sensitivity, downforce direction, grade and vertical acceleration. Neither survey
gives the 2022 surface, water depth, exact wheel paths or a tyre force.

The centred results use a 3 m strip about each pass. Screen out a strip if any 1 m lateral
step exceeds 0.25 m in either survey or pass. This is a guessed verge check. Keep `max_step_m`
even for rejected strips. Blank estimates mean insufficient coverage. Try widths of 2, 3 and
4 m at offsets of 0, ±1 and ±2 m, holding the choice across passes and surveys. The last three
columns count passing strips out of 15 and give the smallest and largest repeat margins across
those strips and surveys. At least one strip passes in 44 comparisons. These ranges show how
much the result depends on placement. They do not measure statistical confidence.

Derived from the 1 m terrain models distributed by Toitū Te Whenua Land Information New Zealand
under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [Auckland North 2016–18](https://data.linz.govt.nz/layer/106410-auckland-north-lidar-1m-dem-2016-2018/)
by Aerial Surveys for Auckland Council, [Auckland 2024 Part 1](https://data.linz.govt.nz/layer/121990-auckland-part-1-lidar-1m-dem-2024/)
and [Part 2](https://data.linz.govt.nz/layer/122580-auckland-part-2-lidar-1m-dem-2024/) by Woolpert,
Regional Software Holdings Limited and Auckland Council. Both vintages specify ±0.2 m vertical
accuracy at 95%. This is an absolute specification, so it gives no direct bound on local crossfall.

To reproduce, use the [LINZ public bucket](https://registry.opendata.aws/nz-elevation/) under
`s3://nz-elevation/auckland/COLLECTION/dem_1m/2193/`. Put the GeoTIFFs in `DEM/COLLECTION/`
for `auckland-north_2016-2018`, `auckland-part-1_2024` and `auckland-part-2_2024`. Take
`AZ30_10000_0305` and `AZ31_10000_` with suffixes `0202 0301 0302 0402 0403 0404 0501 0503`
where present. With NumPy, SciPy, Rasterio and affine 3, run
`python3 -B harness/tyre_bank.py OUT ZEALAND DEM I20_DIR YARIS_DIR FIESTA_DIR`
using the same telemetry and unpacked cars as above.

## Studded tyres on snow

Rally1 cars in Sweden 2022 and 2023 (`~/rerbr-dev/hunt-analysis/scripts/snow_places.py`), with the drivers' and the
positions' scatter taken out: the median driver of each corner, the mean of each saturated braking of 0.8 s or more. Ours: three
World Rally Cars on the pads, snow over gravel / over ice, downforce in both.

| g | Quartile / median / quartile / top tenth, 2022 | 2023 | Ours at 1.0 | 1.2 |
| --- | --- | --- | --- | --- |
| Corners, 80-130 km/h | 0.77 / 0.85 / 0.91 / 0.97 | 0.77 / 0.85 / 0.92 / 1.02 | 0.71 / 0.75 | 0.84 / 0.88 |
| Braking, 60-100 km/h | 0.66 / 0.71 / 0.80 / 0.92 | 0.70 / 0.75 / 0.80 / 0.84 | 0.70 / 0.74 | 0.82 / 0.86 |

- More would put the brakes past the top tenth. By the same measure snow holds 0.85-0.95 of Finland's gravel; ours 0.89 (0.74 before).
- As a range for one tyre on packed snow, braking: 0.66 (the lower quartile of 2022) to 0.92 (its top tenth), likely 0.80 (the
  upper quartile of both years, as few brake at the tyres' limit). Ours 0.81 over gravel, 0.86 over ice.
- 1.0 was fitted to the middle of the Arctic's crews of 2021 (`notes/tyre-evidence.md`): 1.2 stops and starts quicker than they did.

## What 0.1.44 changed

- Dry tarmac types: 1.15 → 1.25 static, stiffness 22.9 → 24.5 /rad; the wet type 1.15 → 1.20. Tarmac tyres' grip on snow, grass and wet earth falls to a
  smooth tyre's, and on loose ground they now run the gravel tyre's soil law.
- Gravel and snow tyres: less on wet grass and wet earth; gravel tyres less on snow (0.72 of what it was).
- A locked wheel gains 5 % on earth (was gravel's 30 %) and loses 10 % on dry, 30 % on wet grass.
- Loose dirt 0.80 of packed; deep snow 0.92 of packed.
- Two owner decisions were overridden for this: studs on ice 0.85 → 0.77 (2026-11-10), and a tarmac type having no
  loose tyre (2026-12-16).

Fiesta Rally2 on flat pads, before → after:

| Pad | Before | After | Reference |
| --- | --- | --- | --- |
| Tarmac, threshold stop from 100 km/h | 31.6 m | 29.4 m | semi-slicks 28.8-31.0; NGP 30.3 |
| Tarmac, steering ramp peak | 1.18 g | 1.27 g | Rally2 1.0-1.2 on narrow roads, 1.3-1.4 on wide (inferred); NGP 1.25 |
| Gravel, ramp peak / threshold stop | 0.83 g / 46.9 m | the same | |
| Snow, ramp peak / threshold stop | 0.66 g / 56.8 m | the same | |
| Dry grass, full pedal from 100 km/h | 45.9 m | 64.4 m | NGP 69.5 |

## Not at the middle, and why

- Gravel braking 0.81 against a likely 0.90: the owner's fit to Finland's braking.
- Deepest gravel: dry cornering 0.96 against a likely 0.89, wet braking 0.61 against 0.75. One depth law serves both.
- Loose dirt's and deep snow's fall against packed is a ratio from road tyres; a blocky rally tyre may lose less.
- Damp over wet on the dry type is 1.10; the rig scorecard's band is 1.00-1.06. That band is new road tyres; a tyre
  with little tread loses more to standing water, so the wet level stays by the semi-slick stops.
- A dry tyre on a wet road corners at 0.75 of its dry peak at 60 km/h and 0.71 at 100 (0.1.57; 0.73 and 0.69 before),
  a little under the GT86's 0.77 and 0.73. More would take a tyre slid fully sideways under 0.60 of its wet peak
  (Bergman 0.67), since that slide is the locked wheel's and that one is at the top of TRL's range. Braking stays: the
  GT86's dry stops do not reach the tyre's limit, so they give no ratio.

## Whole-car findings

- The ramp's low peak on gravel is the car's balance, not the tyre: at the peak the outer front holds 0.98 of its load
  and the outer rear 0.75 at 5° of slip. Sideways slides of 30-45° read 0.92-0.98 g (0.1.16). Open: the same ramp read
  0.908 g at 0.1.21.
- Tipping over on grip alone, flat dry tarmac, 80 km/h steering ramp, all 102 installed RSF cars: none at 0.1.43, three
  at 0.1.44, as both inside wheels lift: Escort Mk II Grp4 (1.27 g), Trabant P 800 RS (1.27), Wartburg 353 (1.18); the
  Lada VFTS lifts them and stays up. The median car peaks at 1.25 g (was 1.15). On RSF 504 (plan 10,8) the Trabant and
  Wartburg finish and lean no further than before (14°, 13°), and the Escort gets stuck on both. Kept: a current rally
  tyre on a narrow, tall car. On the Classic set none of the four lifts both inside wheels (`tyre-catalogue.md` "The Classic set").

## Where two grounds meet

A wheel on two materials is two tyres side by side (`Brush::contact`, since 0.1.53), each with its share of the load and
its own ground's friction, grip row, wetness, soil depth and force law. No tyre straddling an edge has been measured: that
the shares add is ours. So a mix never holds more or less than its two grounds do alone
(`on_two_grounds_at_once_a_tyre_is_between_what_it_is_on_each`: every type, every pair).

Before, one blended friction scaled both rows, which put a tenth of the mixes over the better ground or under the worse one.
At half and half, sliding at 8° or braking at 15 % slip, the change is: a tarmac tyre on a grass verge +5 to +13 %, a gravel
tyre half on tarmac −1 to −3 %, gravel to dirt or grass +1 to +4 %, studs between snow and ice +1 to +2 % (locked +9 %),
a tarmac tyre between ice and snow or soil up to −52 %. On one material nothing changed.

## Not covered

- Tarmac "Sprinkled" and "Covered" materials hold 0.95-0.98 of clean; real loose layers on tarmac read 0.35-0.60. Left,
  since a stage may use them for its whole road: a stage survey and the owner's decision come first.
- Snow tyre on gravel (no evidence found); small rock (shares dirt's class).
