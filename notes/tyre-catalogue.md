# Tyre catalogue (ours, design)

One tyre catalogue for the physical car: a few types (rally tarmac dry and wet, gravel, snow; road and rallycross later) that
grip the same on every car, sized by the car's stated tyre (width, radius, rim) and nothing else. Replaces the per-car
tyre fitted to NGP's tables (`car_tests::prepare_tyres` `brush-ngp`, `rbr_tyre::pack::wheel_from_tables`), removed with the
experimental profiles (2026-12-22). NGP's own physics is unchanged. Grades: **D** published or derived from published, **G** guess.
Sources are in `~/rerbr-dev/references/sources/` (not in git); `tn:` marks one gathered by the tyre research.

**Built (v1, 2026-12-16, `physics/tyre-catalogue`):** the data is `data/tyres/*.json` with `data/tyres/SOURCES.md`
(per value, grade, what was carried from NGP-fitted brush values), the code `rerbr-tyre-model/src/catalogue.rs`
(`Type::build(Size)` → `BrushCompound` + loose tyre; the data is built into the binary), the physical car's default
(`physics/physical/build.rs` `build`, `car_tests::catalogue_tyres`), `--ct-tyre catalogue` for the closeness runs
(`catalogue` is the closeness default; `brush-ngp` was removed 2026-12-22). "Built" below the decisions list; the sections after are the design.

## Before the catalogue — the brush ignored size (2026-12-16)

`crates/rerbr-tyre-model/tests/size_response.rs` (ignored, print-only; `cargo test -p rerbr-tyre-model --test all size_response -- --ignored --nocapture`):
default compound, 15 m/s, dry tarmac, widths 0.16/0.20/0.25 m, radii 0.28/0.31 m. Every column but trail is identical
across all six size pairs at a load:

| Load | peak μ_y | peak μ_x | Cα, N/rad | trail at 0.16 / 0.20 / 0.25 m |
| --- | --- | --- | --- | --- |
| 2 kN | 1.223 | 1.184 | 49 102 | 13.7 / 17.1 / 21.4 mm |
| 4 kN | 1.111 | 1.133 | 76 162 | 17.7 / 22.1 / 27.6 mm |
| 6 kN | 1.050 | 1.103 | 98 268 | 20.5 / 25.6 / 32.0 mm |

Grip and slip stiffness depend only on `Fz / fz0` of the compound (`brush::stiffness_at`, `mu_axis`); radius enters the
kinematics and the loaded radius; width scales only the half length (`wheel.rs` `width_scale`), which only the trail reads.
That scaling points the wrong way: at a fixed load a wider patch is shorter (below). Loose-v1 ignores both as well.
NGP's per-car tyre scales only with the car's mass (its load axis and stiffness tables by `0.000714/InverseMass`, and
`Performance_NGP`, 0.95-1.0 in the 102 packs); the packs' widths and radii do nothing there (`tyre-evidence.md` brake test).

## (a) The size law

Quantities: W section width, R outer radius, h = R − r_rim the sidewall with tread, V = π/4·W·((2R)² − (2 r_rim)²) the
annulus volume (m³), x = Fz / L_max the load as a share of the tyre's rated load.

**Verdict on the hypothesis:** confirmed. Real tyres of one compound and construction family scale with a size-dependent
rated (nominal) load: TMeasy states every force and slip stiffness as a multiple of P_N = 0.5·L_max with L_max from size
and load index (`chrono-2023-tmeasy-guess-pars`); Pacejka scales the MF by the nominal load, `λ_Fz0`, and takes the half
contact length ∝ sqrt(Fz/Fz0) (`tn:pacejka-book` eq. 4.E1, 4.9, 4.14). So a tyre sized for a heavier car does the same at
proportionally larger load. The nominal load comes from the tyre's size (volume), not from the car's mass; the two
correlate (97 packs: ln mass against ln V slope 0.65, r 0.66) but not tightly.

| Quantity | Law | Grade | Evidence |
| --- | --- | --- | --- |
| Rated load | L_max = 79.4 kN · V^0.8 (V in m³) | D | ETRTO's load formula: capacity ∝ volume^0.8, pressure term linear (`etrto-2015-malinverni-standardisation` §8); constant from 205/60R15 LI 91 = 615 kg (`chrono-2023-tmeasy-guess-pars` table; LI 91 per `tn:pacejka-book` Table 9.4). Check: 225/50R18 set's Fz0 6762 N against 6675 (+1.3 %) |
| Competition capacity | L_max × c_comp, c_comp ≥ 1 for rally and race tyres | G | the road law rates 235/40R18 at 5.8 kN and a 20/65-18 at 5.2 kN, under a rally car's 3.4 kN static and 5-6 kN cornering; no rated load published for competition tyres (the Michelin and Hankook rally sheets state none). Open question 1 |
| Reference point | brush `fz0` = 0.5 L_max (TMeasy's P_N). MF sets put Fz0 at 0.66 (205/60R15) and 0.69 (255/55R20) of the law's L_max, Continental 225/50R18 at 1.01: authors differ, so the type states its curves over x, not over one convention | D | `tn:tno-205-60r15`, `tn:mf61-example`, `tn:continental-225-50r18`, TMeasy |
| Peak μ, load sensitivity | μ(x) a type value, size-neutral; load sensitivity is the brush's `(Fz/fz0)^(n−1)`, straight on below fz0 (`load_factor`), so a bigger tyre at the same Fz sits lower in x and grips slightly more | D | TMeasy (forces ∝ P_N); the three sets over x 0.25 → 1: μ_y −8 / −21 / −13 % (brush n 0.87: −17 %). No set varies width at one compound; tyre-width tests searched for, none open |
| Slip stiffness | Cα = c_α · Fz^0.6 · fz0^0.4, i.e. Cα(fz0) = c_α0 · fz0 with c_α0 a type value; Cx = type ratio × Cα | D scaling, G level | TMeasy dFy0 16.0 P_N, dFx0 18.4 P_N; the three sets at x 0.5: Cα/Fz 15.0 / 21.5 / 21.7 per rad (scatter is aspect ratio, construction and compound; R888R 22, slick 27: `tyre-evidence.md` stiffness against the library). No correction for profile h/W: G |
| Vertical stiffness | k_z = 4.3 · L_max / h, a linear spring at the working pressure; the spec's `tyres[a].vertical_stiffness` where stated (no pack states one) | D | the three sets: k_z·h/L_max 4.3 / 4.2 / 4.5 (deflection at L_max = 0.23 h); Hoosier 23.0x9.5R15 slick 221-251 N/mm against 241; rallycross 240/640R17 320 N/mm against 260 (−19 %). TMeasy uses 0.16 h (6.25 L/h, 45 % stiffer than the sets). Pressure: +0.71 kN/m per kPa on a 225/45R17 (`lee-yoon-kim-2021-tire-stiffness-pressure`) |
| Half length (trail, twist and heat) | a(Fz) = a0 (Fz/fz0)^0.6 (sqrt until 0.1.46, and not applied), a0 = fz0 / (2 · w_tread · f · p), f = 0.8 | D form, measured f | pressure balance (contact pressure ∝ p) and Pacejka's sqrt; f the middle of eleven measured road tyres' 0.67-0.95. Gives a0 nearly width-free (V^0.8 / W ∝ W^−0.2) and growing with diameter. The trail is 0.43 of it, a bending carcass's (`TRAIL_OVER_HALF_LENGTH`), for the brush theory's 1/3 |
| Lateral carcass stiffness | c_y = Cα(fz0) / σ, σ = 1.5 R at fz0 | D rule, G factor | Pacejka's σ ≈ R at nominal load; three MF-Swift sets σ/R0 0.9-1.8 near half the rated load |
| Relaxation, thermal, rolling resistance | brush's own; not size dependent in v1 | G | |
| Loose surfaces | width acts through load per width (Fz/W) on soil: narrower sinks and cuts, wider floats | G | direction only (Wong Bekker sinkage, `tn:wong-theory-ground-vehicles`); loose-v1 has no width term now |

Not size laws, kept out of the catalogue's size terms: pressure (type reference, open question 3), temperature, wear,
camber stiffness (brush's 0.05 of Cα).

Searched and not found (2026-12-16): an open dataset varying width at one compound for peak μ or Cα (rim width: +10 %
Cα for a wider rim, Rubber & Plastics News 2018, not fetched); an open NHTSA copy of the TRA load-formula derivation (the
Akron host gates it behind a browser check; not bypassed); published rated loads of rally tyres.

## (b) The catalogue

Types, mapped from the game's kind (`boot::Race::tyre`, `StartGame`'s `TyreType04`: 0-2 tarmac dry/intermediate/wet, 3-5
gravel dry/damp/wet, 6 snow; default tarmac 0, gravel 4, snow 6):

| Type | Takes kinds | Brush | Loose-v1 | Sourcing |
| --- | --- | --- | --- | --- |
| `rally-tarmac-dry` | 0, 1 (damp tyre dropped, `tyre-evidence.md` 2026-12-13) | yes | no | D: tarmac targets, stage telemetry, implied grip (`tyre-evidence.md` "Racing and rally targets", "Implied grip") |
| `rally-tarmac-wet` | 2 | yes, design wetness | no | D: TRL, Veith, wet stage data |
| `rally-gravel` | 3, 4, 5 (one type, wetness from the surface) | yes | gravel | D: Coutermarsh, WRC gravel telemetry (`tyre-evidence.md` "Loose surfaces: loose-v1") |
| `rally-snow` | 6 (studded a flag of the type) | yes | snow | D weak: WRC snow telemetry, Svendenius |
| `road-*`, `rallycross-*` | later | | | MF 6.1 and 5.2 road sets; the rallycross slick has a measured k_z |

Each type states, over x = Fz/L_max: peak μ_y and μ_x per surface class and their static/kinetic ratios, Stribeck and
speed terms (the brush's constants), c_α0, Kx/Ky, load exponents, thin-film wet loss and design wetness, rolling
resistance per class, a reference pressure and vertical-stiffness slope, and the loose-v1 levels. No width, radius or
mass. Existing brush constants (`N_MU_*`, `M_CY`, `CORNERING_OVER_NGP`) were fitted to NGP in part (`tyre-evidence.md`); a type
takes only the values that have a source and re-states the rest as G, with the `CORNERING_OVER_NGP` 1.3 dropped for the
published Cα/Fz (open question 6).

Home: `data/tyres/<type>.json` with `data/tyres/SOURCES.md`, as rerbr-cars' `cars/` has its sources file; our own values, no NGP
numbers. Loader and size law in `rerbr-tyre-model` (`catalogue.rs`: pure, `Type` + `Size` → compound and loose tyre),
not in `rbr-tyre`.

## (c) How the physical car builds its tyre

1. The type from the race's kind by the table above (`physics/physical/build.rs` `build`, today `race.tyre` into
   `prepare_tyres`); a `--tyre-type` override later.
2. The size per axle from the spec: `tyres[a]` width, radius, rim_radius, tread_width (fall back to width), and
   `vertical_stiffness` where stated. For NGP packs, use the fitted surface tyre and infer section width
   from tread width and the type's tread ratio. On gravel and snow with a missing rim, scale the
   reference rim by outer tyre diameter and round to whole inches. Round the minimum up to clear the
   larger disc on the axle by 15 mm radially (**G**, barrel and caliper allowance). The disc uses the
   brake model's stated radius or effective pad radius divided by 0.83. This keeps the rim independent
   of studded tread width (`rerbr-car-physics/src/catalogue.rs`).
3. `Type::compound(size)`: L_max, `fz0` = 0.5 L_max, `cy0` = c_α0·fz0, `cx0`, `half_length`, `carcass_y`, `Vertical::spring`
   from the law above; the loose tyre likewise. Rear and front axles can differ.
4. A car with no spec size runs the default size of the type (no `Prepared::Default` split).
5. `brush-ngp` (`prepare_tyres`) stays as a closeness-test choice (`--ct-tyre brush-ngp`), reading NGP's tables at run time.

## (d) Closeness against NGP

- Per kg, the size law's L_max against the mass scaling: −13 % to +44 % over the 97 packs (p10/p90 −6 % / +21 %; lowest
  the Rally3 Fiestas, highest the Group B and Trabant sizes). Peak μ at a fixed Fz moves as fz0^0.13 (+5 % / −2 % at the
  extremes), Cα as fz0^0.4 (+16 % / −5 %). The 12 packs with `Performance_NGP` under 1 (0.95-0.99) lose that 1-5 %. So tarmac peak
  g moves little; cornering stiffness, steering response and trail move more, and the closeness bands for the tyre-driven
  metrics (pad steer gain, yaw response, FFB) will change once.
- Keep tyre and chassis separable with three runs of the same pads: (1) NGP's car on NGP's tyre (reference), (2) our car on
  `brush-ngp` (today: chassis only, tyre as close as the brush gets), (3) our car on the catalogue. (3) − (2) is the
  tyre difference, (2) − (1) the chassis and the known brush difference. Add an NGP car on the catalogue tyre (the `ngp-brush`
  hook given a compound, not a `Wheel` from tables) so the chassis difference reads without the tyre: not built, needs a
  hook that takes a `BrushCompound` directly.
- Tyre-only checks need no car: sweeps of the catalogue brush against NGP's curves at the car's own Fz0 and size (now the
  [locked outcomes](verification.md#locked-outcomes)).
- Report catalogue rows with their own floors; do not move existing bands until (3) is run.

## (e) Decisions (user, 2026-12-16) and what was built

1. No competition factor: each type states its curves at its own reference load (4000 N) on a reference size
   (tarmac 235/40R18: 0.235 × R 0.3226, rim 0.2286; gravel and snow 0.205 × R 0.33, rim 0.1905); another size scales by
   `fz0 = fz0_ref (V/V_ref)^0.8`, then `Cα(fz0) = c_α · fz0`, `k_z = 4.3 · 2 fz0 / h`, `a0 = fz0 / (2 w f p)`, `c_y = Cα(fz0) / (1.5 R)`.
2. Gravel is two types, `rally-gravel-hard` (kind 3) and `rally-gravel-soft` (4, 5), the same tread; the compound differs
   by design wetness (0 / 0.6) and a −0.04 wet slope: hard is 2.4 % ahead on dry gravel, soft 1.6-2.4 % on damp and wet,
   crossing at wetness 0.3. Changed with the wear in 0.1.33 (owner, 2026-12-24): alike on dry gravel when new, the soft ahead
   in the wet, and its faster wear costs it the dry ("Tyre wear" below). The temperature window is ("Tyre temperature" below), where soft's window is 20-60 °C and hard's 50-100 °C.
3. Tarmac `rally-tarmac-dry` (0, 1), `rally-tarmac-wet` (2); `rally-snow` (6), studded on the ice under snow stages (`notes/physical-car.md` "Snow").
4. Pressure is a type value (220 / 200 / 220 / 220 / 230 kPa, G; gravel inside the real hot range and at the NGP packs' median, snow a studded tyre's hot pressure): the reference at which the type's data hold. [The starting pressure](#starting-pressure) and temperature set the current pressure on each wheel.
5. `Performance_NGP` is not used: every car grips the same.
6. No loose-surface width term.
7. The brush's NGP-fitted constants (`N_MU_*`, `M_CY`, the default compound's levels, loose-v1's levels from today's
   calibration) are carried unchanged and graded G (NGP-fit) in `SOURCES.md`; `CORNERING_OVER_NGP` does not enter (the
   types take the default compound's `c_α` 21.25). The only intended behaviour change is the size law, plus what the
   types state (dry and wet tarmac thin-film loss and grip per ground; a tarmac type has no loose tyre, so soil on a tarmac
   stage runs the flat brush; since 0.1.44 it has the gravel types' loose tyre, `notes/tyre-realism.md`).
8. `BrushCompound.half_length_width` (0 for catalogue tyres): the input width no longer rescales the half length (the
   old scaling went the wrong way, a wider patch longer at a fixed load).
9. A `--car-spec` car now drives gravel (`physical::drivable`): the catalogue covers it.

Closeness numbers and the tyre-driven metrics that moved are in `notes/physical-car.md` "Tyre catalogue". Size bench
(`size_response`, rim 0.19 m, 15 m/s) on `rally-tarmac-dry`: peak μ_y at 4 kN 1.041 / 1.067 / 1.094 for widths 0.16 / 0.20 /
0.25 at R 0.28 (1.082 / 1.109 / 1.137 at R 0.31); Cα 63 957 / 68 359 / 73 046 N/rad at R 0.28; trail at 4 kN 24.1 / 21.6 /
19.3 mm (the wider patch is shorter, as the pressure balance says); k_z 239 / 286 / 341 kN/m (R 0.28).

## Tyre temperature (2026-12-16, `physics/tyre-temp`)

**Original temperature trial (2026-12-17).** See [stage temperatures](#stage-temperatures-0133) for current starts.
With the grip effect on, the brush's grip is the type's curve of the
tread's temperature (`tread::GRIP_FROM_TEMPERATURE`, true; off 2026-12-16 until the heating matched Pirelli's window and
pressure rise, "Tread deformation" below). The tyre starts preheated through to its type's reference temperature (grip
factor 1): Pirelli's rally tables run tyres "preheated or used cold", Michelin's warmers to 80 °C at most; NGP starts its
tyres warm too (65 °C dry tarmac, 70 hard gravel, `SOURCES.md` start row). A cold start (30 °C tread, grip 0.90) cost the
closeness 21 passes (281 → 260) for a start NGP does not have. Results, preheated (Fiesta Rally2 autopilot, 0.5 g): tarmac
tread at least 51-59 °C on RSF 179, 225, 504 (5-12 minutes), grip 1.000; hard gravel 345 1.000; soft gravel 345 56-72 °C, mean
0.991 (above its 20-60 window on dry gravel). Closeness (8 cars, plain, flat, noise 0, catalogue): 280/512 off and on, no
flip, 493 values identical, the rest under 3 % but one (Evo II lift `db1` +12 %, failing either way). A stage long or cool
enough to bring the RA7 tread under 50 °C loses grip at 0.5 %/K: the one dry tarmac type is the medium; a softer one
(RA7+ 30-70, RA9 20-60) is not in the catalogue.

The physical car's tyre has a temperature: `rerbr-tyre-model/src/tread.rs` per wheel a skin (0.5 mm), the tread under it and
the carcass, on `thermal`'s conduction, convection and heat-share functions, with its own capacities (rubber density and
specific heat, the size's tread band and sidewalls), the road coupling of West & Limebeer and no NGP number. The grip is
the catalogue type's curve of the tread's temperature (not the skin's: Pirelli's windows are probe readings in the tread), normalised to 1 at the temperature the type's levels
stand for (`reference_c`: tarmac dry 75 °C, wet 30, gravel hard 75, soft 60; evidence and grades per type in `SOURCES.md`): the compound's
grip is 1 inside its working window (Pirelli's tables, `pirelli-ra-asphalt-pdf` and `pirelli-rally-2016-ivalto`: tarmac
dry RA7 50-90 °C, wet 20-60, gravel hard K4/AT6 50-100, soft K6/AT8 20-60; snow none), −0.5 %/K below it and −0.3 %/K
above, floor 0.6. Values, sources, grades and the NGP cross-check per value: `data/tyres/SOURCES.md` "Tyre
temperature". `Brush::with_thermal` (the catalogue's `Built.thermal`), `Tyre::tread_report`, `Car::tread_reports`; the
physical autopilot prints the range.

Not in it: wear (a separate model, "Tyre wear" below); a stiffness factor by temperature (the
published −0.45 %/K is a passenger tyre's, and normalised to a 100 °C window it would stiffen a cold hard compound 1.9
times; the types' `c_alpha` stands for 75 °C, MegaRide's R888R fit); the carcass hysteresis beyond the rolling resistance (West & Limebeer's fitted deflection term p2 is 0.006, 0, 0.0125 and 0 for their four tyres, so none is added); NGP's air temperature
and weather (ours: "Stage temperatures" below, with the start's).

### Stage temperatures (0.1.33)

`--air-temp`, `--road-temp` and `--tyre-temp` (`boot::Race`; 20, air + 10 and 35 °C unless given) reach the tyres
(`tread::Params::on_stage`), the brakes and the engine's cooling (`Car::set_air`), and since 0.1.48 the engine's power and
the aero; the closeness tests keep 20 °C and tyres at their type's reference.

- **Start** (owner, 0.1.66). The default is 35 °C. Both the [WRC](https://www.fia.com/system/files/documents/2026_wrc_sr_2026_published_25_november_2025.pdf#page=26)
  and [regional rally rules](https://www.fia.com/system/files/documents/251210_2026_fia_regional_rally_sporting_regulations.pdf#page=22)
  limit artificial tyre and rim heating to 35 °C (2026, art. 13.1.3). Rally and Circuit also offer Cold
  (ambient). Championships, school and setup test drives use 35 °C. Older `preheated` settings load as
  Heated. `Prepared::on_stage` limits even a saved warmer request to `tread::START_C` before applying
  the ambient floor. Starting pressure is set after warming. The 60 °C rows below are historical tests.
- **Air** (`rbr-launcher` `air.rs`): the climate of the stage's nearest rally region (NASA POWER normals 2001-2025, a yearly
  cosine within 2.5 °C of every month but Mexico's), by the date and hour the sun is drawn at; heavy cloud or a damp road
  halves the day's range (G); a snow stage -2 °C at most (G). Or set by hand on the Drive page.
- **Road**: over the air's by 24.4 °C times the sine of the sun's height, SHRP's clear-day pavement model (Huber 1994, in
  FHWA/TX-02/1710-1 eq. 1; 22 °C at latitude 45 in June), a quarter of it under heavy cloud (Kasten & Czeplak 1980). The road is the
  tread's main heat path. Not in it: the road's heat after sunset, shade, a wet road's evaporation.

### Two dry tarmac tyres (0.1.33)

Soft (`rally-tarmac-soft`, kind 1: Pirelli's RA9, 20-60 °C) and medium (`rally-tarmac-dry`, kind 0: the RA7, 50-90 °C), alike but
for the window. The WRC allows two dry compounds too (13.2.2). Fiesta Rally2, autopilot plan 10,8, RSF 179, mean grip factor:

| Air / road, °C | Start | Distance | Soft | Medium |
|---|---|---|---|---|
| 5 / 15 | 35 | 5.2 km | 1.000 | 0.942 |
| 15 / 33 | 35 | 5.2 km | 1.000 | 0.963 |
| 32 / 54 | 35 | 5.2 km | 0.999 | 0.982 |
| 15 / 33 | 35 | 9.0 km | 0.997 | 0.974 |
| 32 / 54 | 35 | 9.0 km | 0.988 (fronts 0.92 at the end) | 0.990 |
| 5 / 15 | 60 | 5.2 km | 1.000 | 0.999 |
| 15 / 33 | 60 | 5.2 km | 0.996 | 1.000 |
| 32 / 54 | 60 | 5.2 km | 0.981 | 1.000 |

So the soft is the tyre of cool roads and cold starts, the medium of hot roads and long stages. Auto takes the soft
where start + road is under 90 °C (`command::soft_grips`) and on a damp road. Pirelli's own chart has the RA9 at -5 to 10 °C of air and
the RA7 at 10 to 20: from a 35 °C start ours favours the soft in warmer air than that. The chart also weighs wear;
Auto does not (over 60 km at a person's twice plan 10,8's work it costs the soft 0.3 % more grip than the medium on the mean and 1.0 % at the
end at 15 / 33 °C, 0.5 and 1.4 % at 32 / 54).

**Auto on dry gravel** (0.1.44): the same limit takes the soft (kind 4) in place of the hard (3), which works from 50 °C.
Fiesta Rally2, autopilot plan 9,7, RSF 158 from 35 °C, hard's mean grip factor with the soft's at 1.000: 0.984 at 5 / 15 °C of
air / road, 0.975 at 15 / 33 (the first 14 600 steps: both stick there), 0.995 at 32 / 54. RSF 524's hard reads
0.993-1.000. The soft's 1.5 times the wear costs under 0.1 % over a stage (about 2 % worn on 524).

**No hard tyre** (RA5, 70-110 °C): with equal peak grip it never wins (tread 87 °C at the most above). Wear does not change that: from
35 °C on the hottest stage it would lose about 5 % over 9 km warming to 70 (estimated from the medium's 1 % to 50), and wear at two thirds
of the medium's would give back under 0.5 % at the end of a 60 km loop.

### Heat budget (`physics/tyre-heat`, 2026-12-16)

Superseded in part by "Tread deformation" below: the tread blocks' deformation heat was the missing source, so the
brakes' share is 0.4 now (was 1.0), and driving harder does heat the tread.

Why the tread ran 30-50 °C on RSF 504 (302 s) against RA7's 50-90 °C, path by path (per tyre, mean over the run; the
autopilot prints the budget; before = `physics/tyre-temp`):

| Path | Before, RSF 504 | Literature | Verdict |
|---|---|---|---|
| Friction in (0.5 of slip power) | 528 W (of 1055: 802 longitudinal, 253 lateral) | share 0.5 (Kobayashi), West & Limebeer's fits 0.51-0.73, Persson's effusivity split of an interface at one temperature 0.38 (rubber 794, asphalt about 1300 W s^½/(m² K), asphalt textbook, G) | kept; the autopilot rounds corners with little slip (lateral 253 W of 1055) |
| Rolling resistance in | 746 W | the wheel's own coefficient × Fz × v | kept; West thesis fits the carcass deflection term p2 at 0.006 / 0 / 0.0125 / 0 (Table B.5), so no hysteresis beyond it is added |
| Brake disc into rim, carcass, gas | none | Pirelli's cold 1.6 to hot 2.0-2.3 bar on a tarmac stage is a gas at 66-97 °C (`pirelli-ra-asphalt-pdf`); 160-1000 W of radiation per disc | **added**: the disc's radiation onto the rim, `Tyre::rim_heat` |
| Road conduction out | 381 W, the biggest sink of the skin | 12 kW/(m²·K) over 0.55 of the patch is 185 W/K; first principles, contact of two half-spaces over the 7 ms dwell, e_eff 490: 47 J/(m²·K) a pass, 190 W/K over a revolution | kept (two routes agree), though a real track car's surface runs 40 K hotter than the skin ([gt86-replay.md](gt86-replay.md)); it holds the skin near the road's temperature, and the skin's coupling to the tread was the error below |
| Skin to tread | 203 W/K (k A / 0.5 mm) | the nodes' centres are half the tread's depth apart, 4 mm | **fixed** to k A / (depth / 2), 25 W/K: the tread no longer rides the skin |
| Tread to carcass | 13 W/K (k A / depth) | West & Limebeer's fitted `p3` 252.5 / 263.5 / 174.9 / 181.4 W/(m²·K) over the tread's area | **taken**: 218.1 W/(m²·K), 88 W/K here |
| Air convection out (tread, sidewalls) | 329 + 304 W | West & Limebeer eq. 10 and Farroni eq. 13 (open wheel; the same correlation); Harsh & Shyrokau's FSAE tread loss 2 V + 10 = 50 W/K at 20 m/s against 26 W/K here | kept; a wheel arch's shielding has no published factor, left at 1 |
| Grip temperature | was 0.5 skin + 0.5 tread | Pirelli: "temperatures measured on the tread" at inner, centre and outer points (a probe, `pirelli-ra-asphalt-pdf`); Farroni ties the grip to the tread core | **changed** to the tread node alone (user decision 2026-12-16): the skin's slide spikes (47-222 °C over the runs) pulled the factor down to 0.843 (0.765 with heavier slip power) where the tread alone floors at 0.900 |

Energy: 1274 W in per tyre over 302 s is 385 kJ, 24 K at best on the tyre's 16 kJ/K from a 30 °C start, so no sink coefficient
alone makes a five-minute stage warm it into the window; the window is a 10-20 minute stage's (Pirelli's hot pressures are
read at a stage's end). The missing source was the brakes. One unpublished coefficient remains, the share of the disc's
radiation that reaches the rim (`tread::RIM_SHARE`, standing for the whole disc-to-wheel path), **set to match Pirelli's
measured pressure rise** (gas 81 °C ± 15 after a stage from a cold start) and the window's middle: share 0: carcass 38 °C,
tread 40; 0.5: 60 and 55; 1: 82-84 and 71-72 on RSF 159 and 179 (563 and 695 s). The wet factor
`WET_COOLING` 0.8 fits a proxy. Ejsmont et al. measured **sidewall** cooling of about 6–7 K on a wet
road (Figs. 14–16 at 50 km/h). The 80 km/h test gives 6.7 K in the **bulk tread**.

Fiesta Rally2, `--physics physical --autopilot`, 7 ms; tread / carcass / skin °C at most, and the grip curve's factor over the
run (min / mean; **not applied**) with the corrected heating; before in brackets:

| Run (steps) | Tread | Carcass | Skin | Grip curve min / mean | Heat in, W (friction + rolling + rim) |
|---|---|---|---|---|---|
| RSF 504 tarmac, kind 0 (302 s) | 45 (38) | 50 (36) | 108 (90) | 0.900 / 0.927 (0.913) | 528 + 746 + 443 |
| RSF 159 Swiss Tarmac (563 s) | 71 (49) | 84 (36) | 222 (156) | 0.900 / 0.943 (0.923) | 1006 + 383 + 1001 |
| RSF 179 Northumbria Tarmac (695 s) | 72 (40) | 82 (36) | 106 (83) | 0.900 / 0.948 (0.914) | 625 + 477 + 918 |
| RSF 225 Falstone Tarmac (430 s) | 57 | 64 | 47 | 0.900 / 0.939 | 465 + 587 + 746 |
| RSF 345 gravel, kind 4 soft (696 s) | 72 (35) | 81 (38) | 58 (53) | 0.964 / 0.997 | 737 + 806 + 977 |
| RSF 345 gravel, kind 3 hard (696 s) | 72 | 81 | 59 | 0.900 / 0.960 | 708 + 806 + 982 |
| RSF 504, kind 2 wet tyre on dry (295 s) | 44 | 49 | 52 | 1.000 / 1.000 | 410 + 757 + 442 |

With the grip on, the cold start costs 10 % (30 °C against RA7's 50) for the first minutes of a stage and the factor reaches 1.0
once the tread passes 50 °C (about 4 minutes of a tarmac stage): the mean is 0.93-0.95, 0.960 on hard gravel; a tyre that
has run a liaison (start nearer 50 °C) would not pay it. Stage times and closeness are unchanged (grip off): RSF 504 43 282 steps
both ways.

Driver intensity did not heat the tread before the deformation heat (2026-12-16, test-only knobs, removed): the autopilot plans 0.5 g lateral and 0.4 g braking
(RSF 504 total |a| p95 0.69 g); at 1.0 and 1.2 g (p95 1.04, 1.16 g) its slip power is 1606 and 1946 W per tyre (1055) and the tread 41-42 °C,
and at 3.4 times the slip power (the level below) 40 °C against 38 (RSF 179 46 against 40, RSF 159 52 against 49): the skin's heat leaves through the
road (road out 1316 W against 381 W) because rubber carries the surface heat 0.1 mm a revolution; with the brake heat and 3.4 times, RSF 179 reaches 78 °C.
NGP's tyre on a recorded person's drive (drive1/2, Fiesta Rally3, stage 176, |a| p95 1.03 g) reads 3606 W of slip power per tyre (force times slip velocity),
3.4 times the autopilot's and 1.9 times the hard autopilot's at the same g: a cross-check, and a reason to look later at the brush's slip stiffness.
Which temperature: Pirelli's table is "temperatures measured on the tread" (inner, centre, outer: a probe, `pirelli-ra-asphalt-pdf`), so the grip reads the tread node alone.
`RIM_SHARE` was 1.0 here; 0.4 since the deformation heat (below). The same sheet's text, "hot working pressures are usually
2.2-2.5 bar", is the alternative reading (86-119 °C) that would put it higher.

### Tread deformation (`physics/tyre-heat2`, 2026-12-16)

The heat budget sent the whole slip power to the patch's surface (half of it into the 0.5 mm skin, which the road cools
at 185 W/K against the tread's 25 W/K), so the tread under it barely felt the driving: a rally tread is 8 mm against a
slick's 1-2 mm, and rubber carries surface heat about 0.1 mm a revolution. But rubber friction is the rubber's own
deformation loss (Persson, `persson-2006-arxiv`, `persson-2010-arxiv`), and a tread block is sheared through every pass
of the patch: the brush's adhering bristles store F²/C a unit length rolled and give it up at the patch's end, which in
the linear range is the whole slip power (Pacejka ch. 3). A released block keeps as heat what its rebound does not give
back, 1 − exp(−π tan δ), 0.54 at a tread's tan δ 0.25 (patents: 0.23-0.29 at 60 °C for a "moderate" compound, 0.06-0.15
for low rolling resistance); the rest stays surface friction (`tread::deformation_heat`, `tread::elastic_power`: the
cycle `vr (Fx²/Cx + Fy²/Cy)` at the steady patch's stiffnesses, never more than the slip power). It warms the tread from
inside, so harder driving warms it, as rally crews report (`rallye-magazin-hankook-rennreifen`: extra sipes cut so cold
tyres warm faster, and a tyre "too warm" after a 12 km stage; more sipes, a softer block, more F²/C). Kelly & Sharp's
carcass deflection terms (`harsh-shyrokau-2019`, West & Limebeer's Q2) are the carcass's, not this, and stay out.

With the new heat the brakes' share (`RIM_SHARE`) was set again to Pirelli's pressure rise, now under a driver at a
person's intensity (the autopilot's plan 10, 8 m/s², |a| p95 1.04 g; a recorded person 1.03 g): on RSF 179 the carcass
reaches 68 / 79 / 87 °C at 0.25 / 0.4 / 0.5 against the middle gas temperature 81, so 0.4, a view factor's size (the rim
barrel sees part of the disc).

Fiesta Rally2, `--physics physical --autopilot`, tread / carcass °C at most, the grip curve's mean (not applied then; a start at 30 °C), and the
heat in per tyre (deformation + surface friction of the slip power, rim):

| Run | Autopilot (0.5 g) | Driven at a person's 1 g (plan 10,8; test-only, removed) |
|---|---|---|
| RSF 179 tarmac (691 s) | 62 / 64, 0.956; 286 + 506 of 1298, rim 427 | 75 / 79, 0.967; 501 + 971 of 2443, rim 684 (572 s, stuck at the end) |
| RSF 159 tarmac (552 s) | 58 / 61, 0.948 | stuck at 354 s |
| RSF 225 tarmac (448 s) | 47 / 47, 0.941 | 61 / 61, 0.962 (334 s, stuck) |
| RSF 504 tarmac (301 s) | 45 / 45, 0.937 | 47 / 44, 0.944 (257 s) |
| RSF 345 gravel, hard tyre (835 s of the stage) | 68 / 69, 0.977 | 87 / 84, 0.988 |
| RSF 345 gravel, soft tyre | 67 / 68, 0.998 | |
| RSF 504, wet tyre on dry | 45 / 45, 1.000 | |

Inside RA7's 50-90 °C on the long tarmac stages, near the bottom at the autopilot's pace and in the middle at a person's;
a 4-7 minute stage does not reach the window from a 30 °C start (the tread's and carcass's 20 kJ/K take some 600 W more
for 4 minutes to gain 7 K). Gravel's hard tyre sits in K4/AT6's 50-100; the soft one runs above AT8's 20-60 on a long
stage, as the hard one does on a short tarmac one (the compound choice's direction). Before (`physics/tyre-heat`, share
1.0, no deformation heat): 179 72 °C at the autopilot's pace, 504 45. Open: the start (30 °C, a guess; preheated tyres are
an option in Pirelli's and Michelin's sheets, up to 80 °C in a warmer), and the grip effect (off).

Earlier results (`physics/tyre-temp`, before the heat budget):

| Run | Tread | Skin max | Carcass max | Grip factor min / max / mean |
|---|---|---|---|---|
| RSF 504 tarmac, kind 0, start +10 K | 30-50 | 86 | 36 | 0.900 / 1.000 / 0.926 |
| same, start +30 K (50 °C) | 34-50 | 133 | 50 | 0.914 / 1.000 / 0.934 |
| RSF 345 gravel, kind 4 (soft, 20-60), 36000 steps | 30-35 | 53 | 35 | 1.000 / 1.000 / 1.000 |
| RSF 345 gravel, kind 3 (hard, 50-100), 36000 steps | 30-36 | 54 | 35 | 0.900 / 0.960 / 0.917 |
| RSF 504, kind 2 (wet tyre on a dry road, 20-60) | 30-41 | 92 | 35 | 0.984 / 1.000 / 1.000 |

Finding then (answered above): the tyre ran cold against the makers' windows. The tarmac tyre never reaches the RA7 window (50 °C at
most, whatever the start: the tread settles at 35-50 °C), so it loses 7 % of its grip on average; real tarmac stages read
50-90 °C in the window and up to 140 °C (Rally de España 2021). The cause is the heat input, not the cooling's
coefficients (the cited lumped model of Gent & Walter gives the same 15 K rise at 80 km/h): friction power and rolling
resistance only. A real tyre's tread and carcass also take the flexing carcass's hysteresis in cornering and braking, the
brake discs' radiation and the gas's warming, none of which has a published coefficient to take. The level of grip on
tarmac with this tyre is therefore a lower bound set by what is modelled; a stage's finish time is within the 4003 m
stuck spot's variance (43 482 steps without the temperature, 46 944 with start +10 K, 43 331 with +30 K).
Cross-check: NGP's tyre on the same stage, tread 46-61 °C, surface mean 48 °C (`tyre-evidence.md` "Tyre temperatures").

### Thermal audit (0.1.21, `physical/tyre-energy`)

- Energy: conserved by construction and by the budget (`tread::tests::the_energy_balances`); the slip power in
  `wheel.rs` is |F| × slip velocity per axis on the dynamic forces, the deformation heat capped at the slip power,
  the remainder split surface/road, so nothing is counted twice (rolling once, as moment power into heat). At the
  scorecard's limit point (7°, 21.7 m/s, 4 kN, first minute): slip 12.9 kW, kept deformation 3.0 kW, surface friction
  to the tyre 5.0 kW, road 4.9 kW, rolling 0.8 kW: 61 % of the slip power to the tyre, inside West & Limebeer's fitted
  p1 0.49-0.68 (thesis 0.51-0.73), against Persson's 0.38 effusivity split for interface heat alone (D, diagnostic).
- The 600 s limit point (bulk 112 °C, skin 56 °C, carcass 95 °C, grip 0.934, still rising ~0.7 K/min) is past the
  RA7 window 50-90 °C and at the RA5 hard compound's top (70-110 °C, Pirelli sheet): a tyre held at 1.2 g for ten
  minutes is beyond stage duty, and no measured rally equilibrium at that duty exists. Kept constants: the generation
  path is what warms a stage tyre into its window (above), and the road's sink acts on the skin, so the bulk runs
  hotter than the skin at the limit (a lumped-node artefact of the profile, not of the total; the grip reads the
  probe/bulk temperature as Pirelli measures it).
- Stage duty (autopilot, 0.1.21): RSF 504 tarmac tread 62-75 °C, wet 53-75 °C, grip 1.000 (RA7 50-90 °C, in window);
  RSF 345 gravel soft: Fiesta fronts to 82 °C (grip mean 0.977), Lancer fronts to 89 °C (0.974), above the soft
  window's top 60 °C on a long stage (K6 20-60 °C, Pirelli gravel sheet): the compound choice's direction, kept.
- Wet cooling: the lab rig now runs 1800 s (equilibrium), reading 6.0 K on Physical (was 8.3 K at 600 s from the
  preheated start, still cooling faster wet than dry). The road
  conduction on soil keeps the asphalt value (12 kW/m²K): unverified, no published gravel contact conductance found;
  on RSF 345 it holds the skin near 37 °C while the bulk reaches 82 °C.
- Loose-surface heat partition (0.1.21 gravel-heat follow-up): on soil the shear plane is in the soil (Janosi's law
  is the force law's own), so the surface friction's return to the tyre scales with the rubber-contact share
  (`tread::Input::surface_share`, 0 at full gravel/snow share; the blocks' kept deformation heat stays, the force
  still passes through the blocks) and the rolling power enters at its hysteresis share (the hard coefficient over
  the loose surface's own: gravel 0.0095/0.018, the rest is soil compaction work, Wong). RSF 345 budgets: surface
  friction to the tyre 662→3 W and rolling 757→397 W on the Fiesta; front tread ends 81→71 °C (Lancer 89→78 °C).
- Loose-surface temperature grip: `grip_factor` now applies only to the rubber share (`wheel.rs`: the loose call's
  `temp_grip` blended by 1−gravel−snow shares), not to the soil shear strength or the berm, which do not read the
  rubber's temperature (Janosi τmax = c+σtanφ; `gravel_drag` already unscaled). On a full gravel share the force is
  temperature-independent (test: a 110 °C tread keeps its gravel force, loses tarmac force by the grip factor);
  pad ramp peak g fresh against dutied (300 s, 93 °C) converges: Fiesta 0.864/0.820 → 0.908/0.908, Lancer
  0.854/0.800 → 0.890/0.890. Compound choice on gravel is durability- and cold-grip-led where the rubber share is
  real (Pirelli: hard = durability, soft = grip in cool/damp; Hankook via DirtFish: windows overlap widely,
  compounds diverge at temperature extremes), which the share blend keeps.

## Tyre wear (2026-12-17, `physics/tyre-wear`)

Per wheel, kept with the thermal state (`tread::Tread::worn`, m of depth; `Tyre::tread_report().worn`, the share of the type's
tread depth, 0 new to 1): abrasion in the Archard / Schallamach form, the volume worn proportional to the frictional work of
the patch (Grosch: abrasion per distance a power law of the dissipated energy, taken at exponent 1; Heinz & Grosch, Rubber
Chem. Technol. 80 (2007) 580, `heinz-grosch-2007-rct`), spread evenly over the tread band: `d(worn) = abrasion · P_slip · dt / (π D W)`,
P_slip the slip power the heat budget already has (force times slip velocity, both axes; on soil loose-v1's own force
times the same slip velocity, so its berm and shear work wear too). Free rolling has no slip power, so no wear. The tread
stays at its depth for the heat capacities.

- **Coefficient** `thermal.abrasion` of each type (0.1.38, owner 2026-12-24): 0.6e-10 m³/J, **set to match a published figure**: Hankook's WRC tyre
  chief on Rally Italia Sardegna's abrasive gravel, "tire wear is usually around 13 to 14 percent per stage" (Steven Cho, Messe
  Frankfurt Automotive 2025), Sardinia 2025's stages averaging 20.0 km (320.24 km in 16 stages, Wikipedia): 13.5 % of the tread
  per 20 km, the mean of four tyres under the owner's gravel drives in 4WD rally cars ("A person's drives" below), taken to work the tyres as
  a crew does (G). It was 1.9e-10 until 0.1.32 and 1.2e-10 until 0.1.37, matched under the autopilot (0.5 g plan, then 8,6), which slides
  far less. No surface's abrasivity is in it: the world has none.
- **Compounds**: the soft types and the wet one wear 1.5 times as fast (0.9e-10; G, no figure found).
- **Heat** (0.1.34, owner 2026-12-24): 2 % more per °C of tread over the window's top (`tread::HOT_WEAR`), so an overheated soft wears
  out in a loop and the hard types, which stay inside their windows, keep the rate above. A guess: two road treads
  gain 1.5 and 2.4 % of their wear at 75-80 °C per kelvin (Gent & Walter, Fig. 13.45). The coefficients hold inside the
  window, so none there. Hankook on Paraguay 2026's softs in heat: "all worn down and there wasn't anything left"
  (https://sports.yahoo.com/articles/high-tyre-wear-blamed-wrc-235526511.html).
- **Wet road**: 30 % less at wetness 1 (`tread::WET_WEAR_RELIEF`, G: a search excerpt of Tribology International S0301679X25002476
  quotes it, not read whole; Persson, arXiv 2503.19494: friction lost in a lubricant film wears little). Without it wet gravel wore more than
  dry, by the longer slides.
- **Grip** (0.1.33, user 2026-12-24; G): times `1 - 0.10 worn²` (`tread::wear_grip`), on every surface: 0.2 % off after a stage, 2 % at
  45 % worn, a tenth worn out. The shape stands for a tyre that holds and then goes off. The published evidence is of road and semi-slick
  tyres, whose dry grip rises a little or holds as they wear, and of a racing compound, a fifth under its best
  worn out (`notes/physical-damage.md` "Phase 5", 3), so the brush has no dry or stiffness term
  for wear. Its wet term does follow the wear (`EvalInput::groove_remaining`): nil in a film under half worn, more in standing water.
- **Gravel soft against hard**: the soft's 2.4 % less on dry gravel stood for wear (a team's "too soft" in the dry), so it is gone (owner,
  2026-12-24, over the 2026-12-16 decision): new, they grip alike in the dry and the soft is 1.2 / 2.4 % ahead at wetness 0.5 / 1 (`data/tyres/SOURCES.md`).
- **Carried** between a championship's stages until a service, which fits new tyres (`notes/physical-damage.md` "Phase 5", 4).

**A person's drives** (the owner's replays, each run on its own version and equal to the drive frame by frame), dry, per tyre and 20 km, front / rear;
wear at 0.6e-10 and 0.9e-10. The 0.1.7-0.1.26 gravel work is 5-8 % under today's (the autopilot on two of the stages, both versions).

| Drive | km | Work, MJ | Worn, % |
|---|---|---|---|
| GR Yaris Rally2, RSF 532, gravel, hard (0.1.14) | 5.3 | 8.1 / 7.4 | 12 / 11 |
| Lancer Evo II, RSF 371, gravel, hard (0.1.7) | 5.5 | 9.4 / 8.4 | 15 / 13 |
| Lancer Evo II, Playground, gravel, hard (0.1.26) | 9.3 | 9.4 / 5.7 | 18 / 11 |
| Golf, RSF 547 and 644, gravel, hard (0.1.14, 0.1.16) | 4.4, 2.6 | 9.0 / 2.4, 10.1 / 2.9 | 20 / 5, 22 / 6 |
| Fiat 131, Falstone and RSF 547, gravel, hard (0.1.7, 0.1.14) | 6.7, 4.3 | 4.6 / 8.4, 3.1 / 5.6 | 7 / 11, 5 / 7 |
| Lancia 037, Joux Verte and RSF 402, tarmac, soft (0.1.37) | 20.2, 15.3 | 3.9 / 6.1, 2.9 / 5.5 | 13 / 15, 10 / 14 |
| Alpine A110, RSF 427 and Theux, tarmac, soft (0.1.37) | 7.0, 9.4 | 2.1 / 3.1, 2.1 / 2.4 | 9 / 13, 8 / 10 |
| Golf, RSF 427, tarmac, soft (0.1.37) | 2.8 | 6.5 / 1.4 | 22 / 5 |

The autopilot at plan 8,6 does 3.7 MJ on RSF 371 against the Evo II's 8.9 there. The 28 tyres of a Rally1 car for Sardinia's 320 km (a search
excerpt) ask at least 46 km of each: a third worn at this rate. No tarmac wear figure was found.

The autopilot, Fiesta Rally2, % worn front / rear at the end of each stage, on the wear of the ones before and from 35 °C each time (driven at
0.1.33 and 0.1.34's twice the coefficient, halved here):

| Stages | Tyre | After each stage | Per 20 km |
|---|---|---|---|
| RSF 345 twice, dry gravel, 15 / 25 °C, plan 8,6 | hard | 7 / 6, 14 / 11 | 7.5 / 5.9 |
| | soft (tread to 79 °C) | 13 / 9, 26 / 17 | 13.3 / 8.9 |
| RSF 345 three times, 32 / 54 °C (the second taken as the first) | soft (to 101 °C) | 16 / 10, 32 / 20, 49 / 30 | 16.7 / 10.2 |
| the same, once | hard (to 101 °C) | 7 / 6 | 7.5 / 5.9 |
| RSF 345 once, wet gravel, plan 8,6 | hard | 8 / 7 | 8.5 / 7.5 |
| | soft | 12 / 10 | 12.2 / 10.4 |
| RSF 179, 504, 179 (23.5 km), tarmac, 32 / 54 °C, plan 10,8 | medium | 2.5 / 1.4, 4 / 2, 6 / 3 | 5.4 / 3.0 |
| RSF 179 once, 15 / 33 °C | soft (to 73 °C) | 4 / 2 | 8.8 / 4.5 |
| RSF 179 once, 32 / 54 °C | soft (to 87 °C) | 4.5 / 2 | 9.9 / 4.6 |

A person at twice the autopilot's work: over 60 km without a service a front tyre is about 45 % worn on the hard gravel type, 80 % on the soft
and on a hot day all of it: 2, 6 and 10 % of its grip (estimated from both tables).

- **Results to 0.1.32** (1.9e-10 on every type), Fiesta Rally2 on the physical autopilot (`--physics physical`), per tyre front left / right, rear left / right,
  % of the tread worn, and its tread °C at the end; NGP's at its own finish beside it as a cross-check only:

| Run | Distance | Ours worn % (per 20 km) | Ours tread °C | NGP worn % (tread °C) |
|---|---|---|---|---|
| RSF 345 gravel, hard (kind 3), 0.5 g plan | 19.2 km | 13.9 / 13.9 / 12.0 / 12.1 (14.5 / 14.5 / 12.5 / 12.6) | 78 / 79 / 57 / 57 | 0.23 / 0.23 / 0.25 / 0.25 (52 / 52 / 53 / 52) |
| RSF 345 gravel, soft (kind 4) | 19.2 km | 15.0 / 15.0 / 13.3 / 13.4 (15.6 / 15.6 / 13.8 / 13.9) | 77 / 77 / 56 / 57 | |
| RSF 504 tarmac (kind 0), 0.5 g plan | 5.4 km | 1.50 / 1.50 / 1.17 / 1.22 (5.6 / 5.6 / 4.3 / 4.5) | 65 / 66 / 61 / 61 | 0.75 / 0.74 / 0.49 / 0.50 (56 / 56 / 51 / 52) |
| RSF 504, a person's intensity (plan 10, 8 m/s², test-only build) | 5.4 km | 4.18 / 3.24 / 2.24 / 2.41 (15.5 / 12.0 / 8.3 / 9.0) | 69 / 69 / 64 / 65 | |

  The frictional work per tyre was 2.5-2.9 MJ over RSF 345, 0.2-0.25 MJ over RSF 504 (0.37-0.70 at a person's intensity). So
  the wear is set by the gravel and the tarmac follows from the same coefficient: about 5 % per 20 km at 0.5 g, 8-15 % at a
  person's pace, against 13.5 % on Sardinia's gravel: the right order, not validated (no tarmac figure). NGP's wear is a
  third of a percent to three quarters over a stage (its own scale, no source): the cross-check says nothing about ours.
- **Not counting twice**: the catalogue's levels and stiffnesses stand for a new tread (`SOURCES.md`: "wear: none, a new
  tread"), so the tyre starts at depth 1 and a new tyre (a service, a quick rally) is exactly
  the catalogue's.
- **HUD** (CAR1's `car::Tyre`, from `Car::tread_reports`): NGP's displayed temperature is the one its grip follows (0.6 of the contact sector's surface and 0.4 of
  the tread, its tyre step's weights; its sector surface ends within 2 K of its tread on RSF 345 and 504, above).
  Ours follows the tread node alone (`Tread::grip_temperature`, the makers' windows are tread probe readings), so both
  record temperatures carry the tread's: the HUD shows what the grip reads. The skin would swing 30 to 150 °C in
  a stage and sit at 32 °C at a finish after a braking zone. The record's grip is our factor, its optimum the middle of the
  compound's window (the HUD's cold / hot side), its wear the share worn. It is filled in
  `physical/state.rs`.

## Sliding level (2026-12-20)

- Formula (`brush.rs` `mu_axis`, `friction_at`): μ = [μ_k + (μ_s − μ_k)·s]·exp(−0.008 v_s)
  · `load_factor` ((Fz/Fz0)^(n−1), straight on below Fz0): μ_s and μ_k are the grip row's `side` or `brake` and its `locked`, at the
  material's friction. The static share s is exp(−(v_s/7)³) braking and, since 0.1.47,
  exp(−(sin α / `slide_slip`)²) sideways (`lateral_static_share`; wet 0.6 of the lead). `slide_slip` is a dry and a
  wet value: 0.3 and 0.5 on the two dry tarmac types, 0.2 and 0.5 on the others, 0.3 and 0.75 on the Classic set.
  A locked wheel slides at v_s = vehicle speed; a rolling tyre above 16.7 m/s takes v_s scaled by 16.7 / v_r. The constants 7 m/s, 3, 0.8 (μ_C/μ_S) and 0.008 are fitted to TRL PPR496 in the brush, not
  to the catalogue.
- `side` is above `brake` on tarmac (0.1.47) so the fall, which starts under the peak, leaves the dry side peak where it was;
  one `locked` serves both axes, so a tyre slid sideways grips as a locked one.
- Physical 0.1.16 uses `Tyre::kinetic_level` on hard ground. On pad tag 37 the tyre gets
  1.30 × 0.95 / 1.15 = 1.074 kinetic. The old diagnostic fed it the material's raw 1.04.
  `cargo test -p rerbr-tyre-model --test all sliding_level -- --ignored --nocapture` measures the reference
  size at 4 kN and fixed reference temperature, with the same mapping as the car.
- At 32 / 64 / 100 km/h the pad's locked μ_x is 1.132 / 1.029 / 0.950. Locked over peak is
  0.807 / 0.741 / 0.685 vs [TRL PPR496](https://www.trl.co.uk/publications/ppr496) dry road-tyre
  bands 0.73–0.82 / 0.66–0.76 / 0.59–0.67. The last is 0.015 above the band. At 15 m/s, lateral
  force over peak at 10.5° and 30° rolling is 0.978 and 0.831, sideways locked 0.772.
- Dry Fiesta probe (0.1.16, track 85, wheel 1, step 8000, static 1.290), physical reference size / NGP /
  experimental. At 60 km/h
  and 4.8 kN, 6 / 1 / 9 of the ten `tarmac-brake-in-turn-*` and `tarmac-slide-direction-*` bands
  hold (5 / 1 / 9 at 15 m/s; the bands: `rerbr-tyre-model`'s `tests/sliding_level.rs` and the locked outcomes). At 5° and half peak
  straight braking the tyres retain 94 / 83 / 91% of their lateral force vs 89 ± 3% measured.
  [Xia, Lu & Tong](https://doi.org/10.4271/2020-01-0896) tested a road tyre on a belt.
  The ratios constrain the shape, with no direct rally calibration. See
  [the car comparison](physical-car-validation.md#dry-tyre-force-direction-under-braking-0116).

## The Classic set (2026-12-26)

The table records the initial comparison, before the snow change in 0.1.49.
See [locked outcomes](../data/physics-outcomes.csv) for the current peaks.

A second set of tyres beside today's (Pro), like the rally tyres of the 1970s and 80s, for any car (`Type::set`, `catalogue::of`).
Each is its Pro tyre with less grip, softer and gentler past the peak; one compound a surface, so kinds 0 and 1, and 3 to 5, run one tyre.

| Type | Kinds | Grip over the Pro tyre's | Peak side grip |
| --- | --- | --- | --- |
| `classic-tarmac` | 0, 1 | 0.85 | 1.16 dry, 0.85 wet |
| `classic-wet` | 2 | 0.90 | 0.99 wet |
| `classic-gravel` | 3, 4, 5 | 0.90 | 0.89 firm, 0.87 deepest, 0.73 wet |
| `classic-snow` (rally studs) | 6 | 0.95 | 0.70 packed snow, 0.72 ice |

- The levels are the owner's (2026-12-26). **No period rally tyre has a published grip test.** Dry tarmac rests on two
  semi-slick tests on different cars, 1.11 g (2005) against 1.30 (2026); two 1960s race cars' logs, at the same slip
  angle, put it right for one and about 15 % high for the other ([gt86-replay.md](gt86-replay.md)); the rest are estimates. Values and grades:
  `data/tyres/SOURCES.md` "The Classic set".
- Check: `the_classic_tyres_hold_their_share_of_the_pro_ones` (`rerbr-car-physics`, `tyre_ranges.rs`).
- A profile of its own (`--physics physical-classic`, `PHYSICAL_CLASSIC`) on the physical car's version, so records, ghosts, times,
  replays and championships are kept apart with nothing else to tell them. The launcher's Tyre set picks it for the car and keeps
  a pick that differs from the car's own (`classic_cars`, `pro_cars`); a season keeps the set it started on, and the school always drives Pro. Championship rivals' pace takes no account of it.

- **A car's own set** (owner, 2026-12-26) is `car.json`'s `tyre_set`, Pro without one: the period's tyres for an old car, by hand, not by its
  year (the Volvo 242 of the Volvo Original Cup is an 80s car whose class runs today). Classic: the Alpine A110, Lancia 037, Peugeot
  205 T16 E2 and Golf II GTI 16V. Every installed car is on Pro.

Pads, warm tyres, Pro → Classic (`--car-tests --ct-tyre catalogue|classic`):

| Fiesta Rally2 | Tarmac | Gravel | Snow |
| --- | --- | --- | --- |
| Threshold stop from 100 km/h | 29.4 → 33.9 m | 46.9 → 51.8 m | 56.8 → 60.8 m |
| Steering ramp peak | 1.27 → 1.10 g | 0.83 → 0.76 g | 0.66 → 0.63 g |
| Body slip at the peak | 2.3 → 3.0° | 3.2 → 3.9° | 5.0 → 6.7° |

The cars that tip over on Pro's tarmac ramp stay flat: Escort Mk II Grp4 1.07 g, Trabant P 800 RS 1.05, Wartburg 353 1.05,
and none lifts both inside wheels (nor does the Lada VFTS, 1.05, which does on Pro).

## Slip stiffness and relaxation (2026-12-16)

The catalogue's turn-in values come from published data, not from NGP (`crates/rerbr-tyre-model/tests/slip_stiffness.rs` prints them).

| Quantity | Value | Evidence | Grade |
|---|---|---|---|
| Cα/Fz at fz0 (nominal `c_alpha`) | 22.9 per rad (was 21.25); at 4 kN the secant at 1° reads 20.3 (was 19.0) | `tyre-evidence.md` "Racing slick on a car: lateral" (front 30-32 /rad) and the radial rows (34, slicks 31-39); a treaded rally tyre sits between, so the brush's earlier 22.9 stands | G (bracketed by published rows, no measured rally tyre) |
| Cα load exponent | 0.6 kept (`M_CY`) | Goodyear sets 0.47 and 0.69; the slick's front axle 0.9 is confounded with speed; sources leave it open | G |
| Cx/Cy at fz0 | 1.4 (was 1.54), `catalogue::CX_OVER_CY` | mean of the MF and TMeasy sets' 1.62 and 1.15; gives Kx/Fz 32 at Cα/Fz 22.9, inside the slick's 29-36 | D |
| σ/R | 1.5 kept (σ = 0.48 m nominal; carcass stiffness follows Cα, so σ does not move with it); measured settling 0.38 m at 4 kN, 15 m/s | three MF sets 0.9 / 1.4 / 1.8 near half the rated load; car tyre bench 0.3-0.9 m | G, inside the band |

Relaxation against the steering force's lag (2026-12-18, `tyre-gravel-slip`; no change): Higuchi's 205/60R15 on the flat plank (Pacejka, Tyre and Vehicle Dynamics, Fig 7.8, read off ±0.03 m) has σα 0.62 m at 4 kN, 0.5° of slip, falling to 0.55 / 0.34 / 0.20 / 0.12 / 0.07 m at 1 / 1.5 / 2 / 3 / 4° and rising with load (0.38 m at 2 kN, 0.87 m at 6 kN): the catalogue's 0.5 m at 4 kN (secant, falling as the patch slides) is inside it, and Pacejka's text puts it at about the wheel radius. The steering force's lag after the steering at 1 Hz, 80 km/h, tarmac, Fiesta Rally2: catalogue 28 ms, `brush-ngp` 7, NGP's own filtered torque 26, the benchmark (experimental brush with the tyre force's levers) 10-14. The catalogue's lag is what published σ/V gives (0.5 m / 22 m/s = 23 ms) and NGP's own; the 7-10 ms are the short end (σ about 0.2 m), so the base length stays; its fall with slip follows the force's tangent (Pacejka eq. 7.36), `physical-car.md` FFB item 4.

Left open: the bench's speed dependence, σ_y = -0.14 + 0.021 V + 1.9e-4 Fz - 1.6e-8 Fz² (0.68 m at 15 m/s and 4 kN, 1.0 m at 30), needs a speed-dependent σ in the brush's equations; a per-axle Cα is a car-spec decision. The loose types' `c_alpha` (10.2, 10.9) stay NGP-solved (G, NGP-fit).

## Pressure (2026-12-17, `phys-tyre-pressure`)

`Type::build_at(size, Some(p_kpa))` moves a type's tyre to a running pressure for fixed-pressure rig comparisons; `build` and `None` are the type's reference, bit-identical to before (test). MF 6.1 example set's pressure terms (`crates/rerbr-tyre-model/src/pressure.rs`, values, cross-check sets and grades per term in `data/tyres/SOURCES.md` "Running pressure"): half length ∝ 1/p, k_z `1 + 0.88 dpi`, Cα the load-dependent PPY1/PPY2 form read at the brush's fz0, Kx `1 - 0.87 dpi + 0.70 dpi²`, c_y `1 + 0.70 dpi`, the peak frictions held (the three sets disagree in sign; Goodyear no clear trend); `dpi` held to ±0.5. Tarmac dry, 4 kN, 1.6 → 2.8 bar (lab: `cargo test -p rerbr-tyre-model --test all pressure -- --ignored --nocapture lab_sweep`): Cα/Fz 23.9 → 17.9, Kx/Fz 36.3 → 24.0, peak μ_y 1.120 → 1.108 (the patch alone), half length 96 → 55 mm, k_z 278 → 454 kN/m, σ_y 0.72 → 0.35 m. +0.5 bar from 2.2: Cα -10 %, Kx -16 %, c_y +16 %, σ -22 %, peak μ_y -0.5 %, k_z +20 %, half length -18 %. Soil: the loose tyre keeps its slip stiffnesses and levels (no pressure data on soil; the vertical and lateral carcass stiffness move). Not in: the longitudinal carcass (`brush::carcass_x` is a constant, +4.2 % per PCFX3 would need a compound field), the Goodyear rise of Cα past ~150 % of nominal load. Before 0.1.65 the game passed the NGP setting directly to `build_at`. Today the gravel and snow types' reference pressures are 220 / 220 / 230 kPa (G: gravel inside the real hot range and at the packs' median, snow a studded tyre's hot pressure, the packs' 280 above it; a gravel patch at the reference is 27 % shorter than at the old 160, a snow patch 48 % shorter than at 120), tarmac 220 / 200 stay.

- Since 0.1.47 the cornering stiffness's factor is read at the wheel's load (`pressure::cornering_at_load`), not at `fz0` alone: 150
  against 220 kPa gives 1.25 / 1.12 / 0.99 at 4 / 6 / 8 kN, so a soft tyre no longer turns in sharper under a loaded
  outer wheel. The rolling resistance follows MF's `(p/p0)^-0.4`: +17 % at 150 kPa.

### Starting pressure

Physical 0.1.65 builds the sized tyre at its catalogue reference. A stated vertical rate
is calibrated there too. The [setup](physical-setup.md) sets the wheel’s gauge pressure
at departure after the warmer and ambient temperatures are applied. `Inflation::FromStart`
estimates the gas temperature from the carcass and assumes constant volume. In kPa and K,

`p = ((p_start + 101.325) × T_carcass / T_start − 101.325) × (1 − deflation)`.

The gauge shows the resulting pressure even when the force factors reach their fit limits.
`Flat` keeps leak progress separate from the intact pressure. Only a leak changes deflation,
rolling radius and soil slip slopes. `Brush` derives stiffness and patch length from the
original calibration on each change. The crushed layer stays at its rated stiffness.
A restart restores the fill. Snow keeps its starting pressure until a leak.
[Stage and landing checks](gt86-replay.md#starting-pressures-for-rally-cars).

In 0.1.65 on Côte d’Arbroz (41, dry, 10 °C air, 13 °C road), the installed 037 on Classic dry tyres
started at 190 kPa all round. The 720 Hz autopilot finished with these front/rear axle means
in gauge kPa. The runs used the same conditions, new tyres and damage off. Each touched
a prop. Small time differences cannot establish a faster setup.

| Start temperature | After 60 s | Finish | Elapsed s |
| --- | ---: | ---: | ---: |
| Ambient, 10 °C | 191.6 / 191.9 | 200.6 / 201.8 | 324.39 |
| 35 °C | 189.1 / 189.5 | 187.4 / 188.6 | 322.52 |
| 60 °C | 187.1 / 187.5 | 176.1 / 177.5 | 322.31 |

At the same initial gauge reading a hotter tyre contains less air. In this model the
carcass cooled from 60 °C to 44–46 °C on this stage. The [earlier trial](gt86-replay.md#playable-pressure-trial)
instead began at 163/172 kPa on the 037 at 35 °C because it interpreted the old settings at 55 °C.

### Replay pressure trial

In the [GT86 component trials](gt86-replay.md#temperature-and-pressure), `tread::Inflation` defaults to
`Fixed` for the control. `AtStart` and `Carcass` specify the charge by a gauge pressure and a gas
temperature. The assumed temperature for a running setting defaults to the compound reference in the
replay and can be changed independently with `gas_ref`. The two references need not coincide. With
measured initial pressure the charge uses the starting temperature directly. In either case the
vertical spring stays rated at the car's setup pressure. Earlier measured-fill trials moved that
rating as well as the charge. `AtStart` holds the initial pressure, while `Carcass` scales absolute
pressure with absolute carcass temperature at constant volume (atmosphere 101.325 kPa).
The carcass as gas temperature is an estimate.

The [former playable trial](gt86-replay.md#playable-pressure-trial) interpreted the old setting
at a guessed gas temperature. This sometimes increased [rim strikes](gt86-replay.md#rim-strikes).

### Free rolling warm-up

[TNO 2015 R10955, Appendix F.7 and F.9](https://climate.ec.europa.eu/system/files/2016-11/wltp_correction_algorithms_en.pdf)
reports a typical 8–10% gauge pressure rise after warm-up. The rolling part is 25 min at 117 km/h.
Using the reference 205/55 R16, 210 kPa and 1,443 kg, `tread` predicts 9.0% from the carcass
temperature. Reducing road conduction tenfold gives 8.7%, also shortening the skin path gives 7.1%.
The 6–12% test bounds are estimates. Equal wheel loads, 20 °C air and start, 30 °C road, 175 mm
tread width, 8 mm depth, load divided by cold pressure for patch area and 0.0084 rolling resistance
are guesses. At 0.011 the reduced road trial gives 11.4%. This checks the heat balance without slip,
braking, gauge losses or pressure feedback. TNO gives a typical rise across tests, so the agreement
cannot identify a road coefficient.

## Open

- The loose levels and several brush constants are NGP-derived (G, NGP-fit) until published rally-tyre load
  sensitivities replace them; the size law's peak-μ and Cα exponents are not validated by an open width test.
- A braking stop on the catalogue is shorter than NGP's (Fiesta Rally2, 100 km/h, experimental pairing: 11.6 against
  9.3 m/s², 33.3 against 41.4 m). The default compound's kinetic level is 0.95 over a 0.95 calibration surface, so
  a locked or slipping tread keeps the surface's whole kinetic level (1.04 on the pad); `brush-ngp`'s solved kinetic
  level is 0.81 of it (0.84). Carried unchanged (decision 7), not fitted to NGP.
- Gravel grip after minutes of driving (0.1.21): resolved in the thermal follow-up — the temperature factor
  applied to the whole loose force including soil shear; it now applies only to the rubber share, and the
  surface/rolling heat inputs take the soil's share out, so the ramp peak no longer fades with tread temperature
  (Fiesta 0.908, Lancer 0.890 fresh or dutied; `notes/physical-car-validation.md` "Gravel heating and temperature
  grip (0.1.21 follow-up)"). Pirelli's K6/K4 windows are tread-probe temperatures (the sheet's "Tread
  temperatures" heading), so the type windows stand; the soft-on-dry design-wetness −2.4 % was a grade-G user
  decision (direction sourced, magnitude not); gone in 0.1.33 with the wear ("Tyre wear" above).
- Road and rallycross types are later (snow and the studded tyre on ice: `notes/physical-car.md` "Snow").

## Sources

`etrto-2015-malinverni-standardisation` (load formula, volume^0.8), `chrono-2023-tmeasy-guess-pars` (size to parameters,
LI table), `wikipedia-cold-inflation-pressure` (pressure exponent 0.8 / 0.65), `tn:pacejka-book`, `tn:tno-205-60r15`,
`tn:continental-225-50r18`, `tn:mf61-example`, `hoosier-2023-formula-atlantic-tire-spring-rates`,
`kth-2015-rallycross-jump-simulation`, `lee-yoon-kim-2021-tire-stiffness-pressure`, `hoosier-2023-gravel-rally-tyre-sizing`.
