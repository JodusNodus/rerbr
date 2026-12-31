# The data hunt of 2026-12: what it was worth

Eleven searches for rally data (about 1250 readings), sorted by what they change in Physical, with the checks run on
them, and [where each source went](#where-each-source-went). Reports and readings:
`~/rerbr-dev/references/hunt-2026-12/<area>/`; sources beside our own in `~/rerbr-dev/references/sources/`. Our analysis scripts: `~/rerbr-dev/hunt-analysis/scripts/`.

## Where Physical agrees with the new data

| What | Real | Ours |
| --- | --- | --- |
| Gravel braking force against slip, Finland 2022 at 3-6 / 6-10 / 10-15 % | 0.49 / 0.61 / 0.68 g | 0.45 / 0.60 / 0.72 g (three cars, RSF 524) |
| Its shape past that | no peak, no fall to 65 % of slip (ten gravel rallies) | none (loose-v1) |
| Tarmac braking at 3-6 % of slip | 0.92-1.06 g (Catalunya 2022) | 0.95 g (three cars, RSF 504) |
| Tyre's vertical stiffness | two rallycross tyres on a plate (KTH 2015) | 9 % under to 2 % over |
| CG height, cars on their gravel setups | 0.51-0.54 m (208 R2, Starlet, Favorit) | the packs' 0.47-0.55 |
| Weight in front, Fabia RS Rally2 with crew | 56.1 %, 55.4 with 35 l of fuel | the pack's 55.5 |
| Gravel springs, front / rear N/mm | i20 R5 23 / 20, Polo R5 22 / 18, Fiesta Rally2 29 / 23 | packs at the wheel 28.5 / 24.5, 28.5 / 24.5, 25.7 / 21.1 |
| Tarmac springs | 46 / 43, 55 / 47.5, 60 / 60 | 49.8 / 38.9, 50.2 / 38.8, 51.7 / 57.6 |
| Bump force of the i20 R5's gravel damper at 0.4 m/s | 1.67-1.93 kN on a dyno | 1.9 kN |
| Total size of NGP's bumps under 2 m, as a road's IRI | graded gravel 4-6, used 8, rough 12-16; minor tarmac roads 2.7 | gravel shallow 6, Hassi's (49) 11, deeper 18-21; tarmac 2-4 |

The packs' springs are 10-36 % off their makers' base sheets either way, inside what a crew changes: no correction.

## What was wrong and is changed

- The rim of a squeezed tyre was met at the bead seat, not at the flange 17.5 mm above it (`flat.rs`): the measured tyre
  bottoms at 57-62 mm, ours did at 78, now at 59. Hard hits cut tyres sooner and a flat runs on its rim. RSF 524 at three
  paces with two cars: none cut at the slow pace before or after, 3 against 6 over the six runs.
- One rolling radius for every tyre: now by type (`data/tyres/SOURCES.md`). Gravel gearing is 1.4 % shorter, tarmac 0.8 %
  longer.
- Studded tyres on snow: 20 % more since 0.1.49, in the upper half of Sweden's corners and brakings (`notes/tyre-realism.md`,
  "Studded tyres on snow"). They stood under the lower quartile in corners.
- The force feedback's own road texture (ISO 8608) is gone: Physical's wheels ride NGP's bumps since 0.1.48, so it counted the
  ground twice, an IRI of 13 by itself on gravel where a graded to used road has 4 to 8 (`docs/force-feedback.md`).
- Our cars (rerbr-cars, their `sources.md`): the 205 T16 stands on Peugeot's 1984 sheet (camber, toe, caster, bump steer,
  pressures), the Saxo's differential has Citroën's ramps (no lock on the overrun but the preload), the Golf's dampers are
  Bilstein's rated ones.

## Tried or read, and left

- Tread depth and groove share by type (makers: tarmac 5.5-5.8 mm, gravel 11-12): 1-2 °C and 0.3 % of grip.
- A peak in gravel's braking force, a locked wheel under the rolling one (Sato, Harned): walking speed, not rally tyres.
- Softer gravel slip stiffness: the wheel's curve is steep against the crews', the car's on a stage is not.
- Pad friction at 900 °C (0.91 on Hawk's chart, ours 0.70): the discs reach 330-400 °C on the stages run.
- Fallback damper, linear bump stop: only cars that state none.
- Rejected sources: Gerotek's "class H" rally track, the Fabia Rally2's 622 / 826 mm CG, the Octavia WRC's CG arithmetic,
  the "i20 Rally2 bumpy tarmac" sheet (generated text), Group B "2.1-2.5 s on gravel".

## Open, for the owner

1. **Studs on ice, 0.77.** VTI's road stud law put on a rally stud gives 0.47-0.78 by three routes, the middle 0.63; low
   confidence.
2. **Road position.** Rally1 times 2022-26 (8300, places 8 and later as the base): on gravel the first car loses 1.0 % of the
   time, the second 0.8, the third 0.6, the seventh none; Sweden's second pass 1.9 % for the first; on tarmac the first
   passes gain 0.6 %. Ours has none in the driving.
3. **NGP's bumps are one wave each** (0.35-1 m). Ours are spread over 2 m to 0.12 m since 0.1.52, the gravels 40 % lower
   (`notes/physical-car.md` "The ground's bumps"); the feel is the user's to judge.
4. **Our cars** (rerbr-cars):
   - Lancia 037: Pininfarina's tunnel, a prototype with a wheel on its roof: Cx 0.558, lift 0.244 front and 0.109 rear. Ours
     has no lift; for the Evolution's spoiler there is no figure.
   - Playground's washboard is 25 mm at 2 m; measured corrugation is 17 mm (mean) at 0.8-0.9 m (Paige-Green 1989).
   - The Sierra's and the Volvo's dampers are guesses, and Bilstein rates rally dampers for both
     (`bilstein-racing-stotdampare-forza-list`). Rebound / bump at 0.52 m/s, N, ours on tarmac against theirs: Sierra front 2130 / 1380
     against 3250 / 1500 (Group N), rear 1810 / 1170 against 2600 / 1750; Volvo front 2300 / 1380 against 3000 / 2000, rear 1320 / 790
     against 2750 / 2000.
5. Leaning a tyre and its aligning moment: racing slicks put both far over ours (`physical-realism.md`, "Out of band and why").
   Is a slick's lean near enough a rally tyre's to take?
6. Loose snow over packed costs our studded tyre 8 % of its grip, road tyres without studs 17-45 % (CRREL). Whether studs reach
   through is not measured.
7. Smaller terms with one source each: 2 % less peak per 10 % of pressure over the best, water clearing by groove depth (8 mm for
   every tyre), a gravel tyre's heavier carcass (`data/tyres/SOURCES.md`).

## Values evidence puts elsewhere

Checked twice against the held sources (2026-12-31). Nothing is changed: each is the owner's to decide, the most felt
first. "Tried" is the change on Physical 0.1.69 in the [guesses' runs](physics-numbers.md#reading-the-guesses).

| Number | Ours | Evidence | For it | Against it | Tried |
| --- | --- | --- | --- | --- | --- |
| `PATCH_FILL`, how much of its geometric length the contact patch has | 0.65 | about 0.8 | All eleven tyres held are shorter: a 205/60R15 60 mm half length at 4 kN and 2.2 bar, ours 80 (Pacejka eq. 9.207) | The aligning arm is a third of it and is already under the slicks' 29-66 mm; it would need a trail of its own. The GT86's gentle turns fit worse (yaw error 10.2 to 11.0 %) | Steering 18 % lighter; aligning arm at 0.5° 24.4 to 19.8 mm; no time |
| `V_IM_SINGLE`, a single throttle's manifold over the displacement | 0.8 | 1.3-2.5, 2.1 | A GT86's logged pressure; a 2.8 V6 | One car at 20 Hz with an unknown lag; a small old manifold may be near 1 | Lift-off yaw 1-2 % less |
| `START_RPM`; `START_RIM`, `START_BODY`: launch revs, and where that mode ends | 0.6; 0.5, 1 m/s | 0.78; 2.8 m/s | 1,722 WRC starts at 0.72-0.79 of the top revs; two Fabia R5 manuals end it a second after 10 km/h | An earlier trial won 0.02 s to 100 km/h; the cabin's sound reads both | Peak pull 3-4 % off, near the noise |
| `DOWNSHIFT_OF_PEAK`, automatic gears | 0.6 | 0.9 | 2016 Polo R WRC: 4600 rpm in the median of 5,000, torque peak at 5000 | Works drivers, mostly braking; more shifts for a player | No effect without automatic gears |
| `STALL_SPEED_FRACTION`, of the idle | 0.4 | 0.25 | WRC engines came back from 79 dips to 300-900 rpm and died from 160-350 | 10 Hz hides the bottom; anti-stall software; no carburettor engine measured | Not reached |
| `T_EM_MAX`, anti-lag's hottest exhaust | 1150 °C | 990 °C | An i20 R5 stops at 990, a DS3 R3T at 950; a C3 R5 never passed 975 | A probe reads under the gas's peaks; a thesis has 1100 | Nothing past 0.3 % |
| `OIL_COOLER_CONDUCTANCE` | 1 | 0.5 | Two Rally2 makers run 105-135 °C, ours 95-97 | `OIL_SHARE` may be the wrong one instead; a long climb would near the 140 °C alarm | Nothing past 1 % |
| `STARTER_TORQUE_FRACTION` | 0.4 | 0.2 | 1.1-1.4 kW starters give 40-70 N m at the crank; Rally1 engines take 0.2-0.4 s | Right for the small engines; no share gives the real time without compression strokes | Not reached |
| `INNER_OVER_OUTER`, a brake disc's ring | 0.65 | 0.69 | The disc its comment cites; AP's 295-356 mm discs 0.65-0.73 | Inside the makers' spread; the pad's radius goes with it | Not run |
| `VENT_FACTOR` on solid discs | 2 | 1 | A solid disc has two faces; the Golf's and the Escort's rears are solid | Each car would have to say which it has | Every disc at 1: braking into a turn turns the car 3 % less |
| `GROOVE_SHARE`, void of the tread | 0.17 | 0.31 tarmac, 0.39 gravel | Pirelli's drawing; Michelin's and Bridgestone's patents | | Earlier trial: 1-2 °C, 0.3 % of grip |
| `DRAG_FROM`, `DISPLACEMENT_DRAG`: water's drag | 0.5-1.5 mm; 0.75 | 0-0.2 mm; 1.2 | Tyres in 0.2-2 mm (VTI 971A) | About 25 N a wheel at 1 mm | Nothing in the wet drive |
| Tarmac `RUT`, only in the wet | 4 mm | 7-10 mm | Finnish minor roads, Nottinghamshire's A roads | A UK rally road's scan has 4.5, a German road 1.0 | Not run |

The nine cars' own values stand in rerbr-cars, in each car's `sources.md`.

## Still missing

A rally tyre on any rig; a 7 mm stud's force on ice; a locked rally tyre on gravel at speed; any rally car's inertia; damper
travel logged on a stage; a rally stage's height profile. Closest known sources, all behind a login or a robot check: SAE
690214; Rantonen, Tuononen and Sainio 2012 (stud force, ResearchGate 264819084); Pegram 2025 (10.1080/00423114.2025.2501989)
and O'Neill 2021 (10.1080/00423114.2021.1893766), both open access; Poiret, KTH 2017 (Peugeot DKR).

## Where each source went

Every source of the hunt, by its folder there. **Result**: a range in `data/physics-outcomes.csv` or a comparison above. **Input**:
it set or bounds a number of ours. **Left**: not used by the hunt, with the reason; some bound a
number since ([numbers](physics-numbers.md)).

Fifteen readings carry no source id, most from forums and abstracts. One is worth finding: Oago's thesis (Tallinn 2018, only its abstract is
public) drove one amateur rally car on a rally and a road tyre. The rally tyre's grip over the road tyre's: gravel 1.06 braking and 0.93
sideways, tarmac 1.09 and 0.98. So a road tyre may stand in for a rally tyre within about 10 %.

- **tarmac-force.** Result: `avon-racing-tyre-data-2001-2003`, `harsh-shyrokau-2019`. Input: `github-race-tyre-tir-2026`,
  `surrey-fina-2016-friction-of-racing-tyres`, `mavros-2018-flash-temperature-tyre`. Left: `djeumou-2023-drift-learned-tyres` (a drift
  car's whole axle keeps 0.84-0.98 of its peak; ours is inside, on better rows), `lu-2020-temperature-cornering-stiffness` (one unnamed
  tyre, a term left out on purpose), `goodyear-1999-fsae-tyre-data` (loads far too light),
  `farroni-2020-applsci` (demand and grip mixed), `sharp-2016-circuit-racing-rubber-friction` and
  `tolpekina-persson-2019-three-tread-compounds` (rubber blocks, no tyre).
- **telemetry.** Result: `wrc-2022-rally1-telemetry`, `wrc-2023-rally1-telemetry`, `revs-yf219gg2055`, `revs-tt103jr6546`,
  `revs-hd122pw0365` (side force by slip, the throttle's share), `libxrk-toyota-86-fuji-2025`. Left: `wrc-2016-telemetry`,
  `wrc-2022-26-positions` and `zenodo-2026-extremedrivingirl` (g the crews used, a bound on one side; the second also has Rally2
  against Rally1 cars).
- **loose-force.** Result: `sato-tajiri-2006-gravel-tyre`. Left: `canudas-tsiotras-velenis-2001-vsd` (a 1969 car tyre with a braking peak
  at slip 0.10 and less when locked, against every gravel rally), `kraft-1974-turned-tire` (aircraft tyres; on sand the side force acts
  ahead of the axle, ours keeps a trail), `nasa-tnd6813-tire-soil-high-speed` (aircraft tyre on clay),
  `abdolmaleki-2018-lateral-rsm`, `bialczyk-2010-forest-road-surfaces` and `bialczyk-2010-forest-road-loads` (farm tyres at walking pace),
  `yamashita-2015-ash-sand-on-asphalt` and `ljubljana-2020-gravel-arrester-bed` (ash, sand, a deep bed: on no stage),
  `sea-2018-atv-groomed-dirt` (ATVs).
- **snow-ice.** Result: `crrel-2007-lateral-tire-winter`, `chalmers-baliga-2018-snow-brush`, `vti-nordstrom-1990-vaggrepp-is`,
  `vti-nordstrom-1997-nya-dack`, `traficom-2019-nastarenkaat`, `vti-hjort-2024-korrelation`. On the rally stud on ice (item 1
  above): `vti-rosengren-1974-dubbar`, `dirtfish-studded-tires`, `vti-hjort-2006-suv-is`. Left, older or fewer tyres on the same
  question: `vti-ohlsson-1975-vinterdack`, `vti-nordstrom-1987-dubbutredning`, `vti-kullberg-1960-slirskydd`,
  `hrr136-miller-1966-winter-stud`, `hrr136-002-1966`, `vt-bhoopalam-2015-tire-ice`, `crrel-1986-highway-allseason-traction-aids`,
  `crrel-1993-three-approaches-winter-traction`, `crrel-1983-ice-allseason`, `vti-nordstrom-1997-tunga` (lorries). Left, deep snow and slush, on
  no stage: `uaf-lee-2010-testing-system`, `vti-carlson-2018-rullmotstand-sno`, `chalmers-gudmundsson-2019-arctic-trucks`,
  `crrel-1990-validation-shallow-snow`, `crrel-1990-second-validation-shallow-snow`, `nasa-1963-wet-runway-slush-drag`,
  `nasa-faa-1961-slush-papers`.
- **theses-retry.** Result: `ilmenau-2020-acosta-phd`. Input: `lut-2017-mattila-rally-damper-model` (the Fabia). Left:
  `lboro-2024-furlan-mf-scaling-road-roughness` (a belt test reads 5-10 % over the road: our levels come from stops and stages),
  `rmit-2024-hartman-friction-speed-temperature-rain` (one road tyre's stops, TRL holds the claim), `erdc-sr-17-1-landing-zone-criteria`
  (aircraft), `coventry-2018-acosta-teaching-drift` and `krakow-2012-kluziewicz-racing-vs-rally-cornering` (assumed tyres),
  `krakow-2016-maniowski-rwd-driver-thermo` (fitted lumps), `krakow-2012-maniowski-fwd-setup-cornering`,
  `itu-2014-karaokay-race-damper-traction`, `tuwien-2023-gram-electric-rallycross-awd`, `tue-2007-pinxteren-dakar-truck`,
  `upc-2026-fuertes-rally-raid-mcpherson`, `kutyna-2018-clio-rallycross`, `tul-2010-cvrcek-octavia-wrc-kinematics` (cars we do not make).
- **car-tests.** Input: `teamoneil-2024-rally-tire-test` (gravel tyres' temperatures; its lap times are makes, not types). Left:
  `carwow-quarter-mile-leaderboard`, `bilsport-2020-01-corolla-2wd-rally-test`, `bilsport-2021-08-gr-yaris-i20n-test`,
  `racecar-engineering-2011-2025-rally-excerpts`, `robson-1983-given-the-works-description` (cars we do not make).
- **rally-tyres.** Input, rolling radius: `pirelli-ms-rally-catalogue-rallysport-ca`, `bfgoodrich-competition-catalogue-2009`,
  `michelin-rallye-range-catalogue-2017`. Input, tread depth and grooves (tried, left as they were):
  `hankook-motorsports-rally-r213`, `mrf-zdm3-rally-specs`, `yokohama-advan-a053-sizes`, `yokohama-advan-a035-sizes`,
  `ep4605249b1-michelin-rally-block`, `ep2671731a1-yokohama-rally-tarmac`, `ep1992503b1-sumitomo-rally-asymmetric`,
  `ep3708387a1-sumitomo-rough-terrain`, `jph082213a-bridgestone-rally-tyre`, `jph0820207a-bridgestone-rally-tyre`,
  `pirelli-citroen-racing-trophy-2011`, `rallye-magazin-gravel-9`, `fia-2027-wrc-sporting-regulations`. Input, weight, pressure and
  temperature (`data/tyres/SOURCES.md`): `michelin-recommendations-2018-03`, `versenyabroncs-hankook-rally-weights`,
  `dmack-2011-wrc-technical-information`, `dmack-2011-product-list`, `michelin-rallye-catalogue-2026`, `hoosier-gravel-rally-use-guide-fr`,
  `pirelli-rally-brochure-2023-fr`. Input, the rim and the vertical spring: `kth-2015-rallycross-jump-simulation`. Left:
  `dmack-ter-2018-catalogue` and `nova-avon-tyre-brochure-2025-26` (windows like Pirelli's, whose tables we use),
  `dmack-2012-competition-range`, `dmack-2015-competition-range`, `michelin-customer-racing-dealer-book-2025` (sizes, stud counts),
  `ep4472845b1-michelin-fast-warm-up`, `ep3517322a1-sumitomo-dirt-trial`, `jph0446801a-bridgestone-rally-belt`,
  `jps63275408a-bridgestone-studless-rally` (patents' own test tyres).
- **road-surface.** Input, our bumps' size and their fall with length (`physical-car.md`, "The ground's bumps"):
  `worldbank-tp45-irre-1986`, `worldbank-tp46-roughness-guidelines-1986`. Read beside them:
  `intrans-2021-quarry-fines-unpaved`, `mdpi-2021-gravel-pavement-roughness`, `vayla-ptm-100m-2026`, `asam-opencrg-samples`,
  `mit-laser-profiles-2019`, `uk-27km-3d-road-topography`. Input, the washboard (item 4): `paige-green-1989-gravel-wearing-course`. Road
  position (item 2): `wrc-stage-times-start-order`, `diomedes-wrc-road-position`. Left: `vu-2020-dual-track-coherence` (how alike the two
  wheels' tracks are: not checked on ours), `vu-1997-bruscella-road-roughness`, `pretoria-2009-becker-profiling-rough-terrain`,
  `pretoria-2014-tyre-offroad-terrain`, `pretoria-2022-offroad-terrain-classification` (test tracks), `gravel-road-profiles-figshare-33252830`,
  `vayla-gravel-road-geometry-2026`, `intrans-2015-aggregate-rejuvenation` (a stage's own shape and gravel, not the physics'),
  `nottingham-2018-skid-local-roads-uk`, `slovak-45-asphalt-friction-texture` (skid testers), `crrel-1990-snow-roads-runways`.
  A bound for the road's temperature, which is the air's plus 10 K here where a stage gives none:
  `antwerp-cypats-asphalt-temperature` (by day 12 K over the air in June, 8 in April, 1 under in November).
- **Hardware** (`chassis-aero`, `suspension`, `driveline-brakes`). Input, in the cars' own files (rerbr-cars) or our notes:
  `pts-1984-205-t16-technical`, `citroen-sport-c2-s1600-manual`, `vsb-2014-peugeot-208-r2-assembly`,
  `tul-vehicle-moments-of-inertia`, `feup-2020-citroen-c3-r5-dynamics`, `feup-2023-vehicle-dynamics-competition`,
  `bilstein-2019-klassik-katalog`, `scribd-i20-r5-tb007-damper-ride-height`, `scribd-fabia-r5-evo-setup-sheet-gravel-2021`,
  `scribd-skoda-fabia-r5-user-manual-2017`, `scribd-hyundai-i20-r5-user-manual`, `scribd-skoda-fabia-r5-evo-user-manual`,
  `scribd-vw-polo-gti-r5-user-manual`, `hancock-2006-active-differentials-thesis`.
  Open: `wrcwings-2024-lancia-037-pininfarina-tunnel`, the Bilstein list (item 4). Left, about dampers in general, which ours do not
  model (heat, friction, blow-off) or that only give a curve's shape: `vgtu-2015-reiger-group-n-impreza-damper-dyno`, `polito-12808-damper-dyno-thesis`,
  `kramar-motorsport-suspension-part-1`, `resuspension-bilstein-motorsports-2017`, `scribd-maniowski-2014-offroad-rally-dampers`,
  `scribd-ligier-js-p325-dampers`, `vut-2020-rally-damper-limits`. Left, `vut-group-b-suspension` (a Sierra's centre of gravity at 0.543 m, ours
  0.481: a student's statement without its source). Left, pads past the heat our discs reach: `hawk-performance-motorsports-friction-chart`.
  Left, `grp4-escort-front-strut-assembled` (a seller's stiffer tarmac insert; the Escort has Bilstein's own rating). Left, cars we do not
  make or other versions of ours, to be read when we make them:
  `citroen-racing-2011-ds3-r3t-manual`, `peugeot-sport-106-kit-maxi-manual`, `peugeot-sport-106-gra-manual`,
  `peugeot-sport-306-grn-manual`, `citroen-sport-c2-challenge-rallycross`, `citroen-sport-saxo-challenge-t4-grn-rallycross`,
  `tul-2010-octavia-wrc-suspension-kinematics`, `vsb-2015-favorit-gra-front-suspension`,
  `belunek-vut-skoda-fabia-vehicle-model`, `vut-weight-parameters-measurement`, `vut-race-car-suspension-kinematics`,
  `upv-2026-peugeot-205-front-axle`, `vsb-2018-hillclimb-car-dynamics`, `feup-2009-rio-competition-car-dynamics`,
  `sportauto-supertest-lift-values-golf-focus-m3-rs3`, `wrcwings-rally-aero-articles`,
  `chalmers-body-torsional-stiffness-validation`, `renault-sport-clio-williams-gra-1997`,
  `renault-sport-r5-gt-turbo-r21-turbo-preparation`, `pts-205-rallye-gra-preparation`, `citroen-sport-c2-r2-manual`,
  `vut-autocross-buggy-kinematics`, `citroen-racing-ds3-r3t-manual`, `citroen-sport-saxo-kit-car-manual`,
  `citroen-sport-c2-r2-s1600-manual`, `renault-sport-rally-parts-books`, `peugeot-sport-1997-306-maxi-group-a-manual`,
  `peugeot-sport-106-maxi-kit-car-manual`, `peugeot-sport-306-maxi-v1-suspension`,
  `scribd-fiesta-r5-conversion-kit-tarmac-gravel`, `scribd-208-r2-tarmac-setup-2014`,
  `scribd-bos-clio-rally5-damper-notice`, `scribd-citroen-c3-rally2-user-guide-e`,
  `scribd-ohlins-peugeot-208-r2-damper-notice`, `scribd-ohlins-supercar-lites-rx2-manual-2017`,
  `scribd-citroen-ds3-r5-tarmac-kit`, `scribd-ford-fiesta-rally2-mk2-parts-manual`, `scribd-renault-clio-group-n-catalogue`,
  `scribd-ford-fiesta-st-group-n-build-manual`, `rally-factory-manuals-citroen-peugeot-renault`,
  `sawase-2001-active-centre-differential-mmtr13`, `mitsubishi-2003-lancer-evo-viii-technical-information`,
  `mitsubishi-2001-lancer-evo-vii-workshop-manual`, `fia-historicdb-homologation-forms`, `inagaki-2002-lancer-wrc-mmtr14`,
  `mdpi-2019-electromagnetic-torque-coupling-hysteresis`, `subaru-2002-impreza-sti-service-manual-supplement`,
  `subaru-2011-impreza-wrx-sti-service-manual`.
