# Tyre catalogue: sources and grades

Types in `data/tyres/*.json`, built into `rerbr-tyre-model` (`catalogue.rs`); design and size law in `notes/tyre-catalogue.md`. Grades: **D** published or derived from published values by a stated rule; **G** guess with the reasoning. A value marked **G (NGP-fit)** is one the brush carried before the catalogue and that was fitted in part to NGP's tables (user decision 2026-12-16: carried unchanged into the first types, flagged; no new value was fitted to NGP). Library sources are in `~/rerbr-dev/references/sources/` (not in git).

Every type states its curves at its **reference size** and **reference load** (`fz0`); another size scales from them by the size law below (`Type::build`). Rated load is `2 fz0` (TMeasy's P_N = 0.5 L_max).

## The size law (all types)

| Quantity | Value | Unit | Source / derivation | Grade |
|---|---|---|---|---|
| fz0(size) | `fz0_ref (V / V_ref)^0.8`, V = π W (R² − r_rim²) | N | ETRTO load formula, capacity ∝ volume^0.8 (`etrto-2015-malinverni-standardisation` §8); `notes/tyre-catalogue.md` (a) | D |
| Cα at fz0 | `c_alpha · fz0`; Cα(Fz) = Cα(fz0)(Fz/fz0)^0.6 | N/rad | TMeasy states slip stiffness as multiples of P_N (`chrono-2023-tmeasy-guess-pars`); 0.6 is the brush's `M_CY` (Goodyear sets 0.47 / 0.69, open) | D form; level G (below); `M_CY` 0.6 G |
| Cx0 | 1.4 × Cy0 (`catalogue::CX_OVER_CY` = `KX_OVER_KY`) | | mean of the MF and TMeasy sets' 1.62 and 1.15; Kx/Fz 32, inside the slick's measured 29-36 (`notes/tyre-evidence.md`); was the brush's NGP-fit 1.54 | D |
| peak μ load sensitivity | `(Fz/fz0)^(n−1)`, n_y 0.87, n_x 0.93 (`N_MU_Y`, `N_MU_X`); below fz0 `1 + (1−n)(1 − Fz/fz0)` | | brush constants, partly fitted to NGP's load tables (`notes/tyre-evidence.md` "Candidate"); below fz0 four published road sets (`notes/gt86-replay.md`) | G (NGP-fit); D below fz0 |
| vertical stiffness | `4.3 · 2 fz0 / h`, h = R − r_rim, a linear spring; the spec's `vertical_stiffness` replaces it | N/m | three MF sets: k_z h / L_max 4.3 / 4.2 / 4.5 (`notes/tyre-catalogue.md`); slick 221-251 N/mm (`hoosier-2023-formula-atlantic-tire-spring-rates`) | D |
| rim radius, if the spec has none | R − (h/W)_ref · W | m | type's reference proportion | G |
| tread width, if none | 0.85 W | m | type's `tread_ratio` (tread narrower than the section) | G |
| half length at fz0 | `fz0 / (2 w_tread f p)`, f = 0.65 | m | pressure balance, contact pressure ∝ p; f from 0.07 m at 4 kN, 0.20 m tread, 2.2 bar (the old default); half length ∝ sqrt(Fz/fz0) (`tn:pacejka-book` 4.E1) | D form, G f |
| lateral carcass stiffness | `Cα(fz0) / (1.5 R)` | N/m | relaxation length σ = R at nominal (Pacejka), MF-Swift 1.0-1.8 (mean 1.43), car tyre bench 0.3-0.9 m (`tyre-model.md` relaxation row); 1.5 kept, its settling length 0.38 m at 4 kN is inside the bench band; follows Cα | G |
| rolling resistance per class | `wheel::ROLLING_RESISTANCE` | | published figures of the old default compound | D (see `wheel.rs`) |
| temperature, wear in the force | temperature: the grip factor of the tread's temperature ("Tyre temperature" below), stiffness at the calibration point; wear: the grip factor of the tread worn ("Tyre wear" below), 1 on a new tread | | | |

## Running pressure (all types)

`Type::build_at(size, Some(p))` (`rerbr-tyre-model` `pressure.rs`): the type's data hold at its `pressure` (the table above, G); at that pressure the built tyre is bit-identical to `build`'s (test `the_reference_pressure_is_bit_identical_to_the_unpressured_build`). Physical 0.1.65 applies these factors at the current pressure from [the starting fill and carcass temperature](../../notes/tyre-catalogue.md#starting-pressure). A stated spring is rated at the type’s reference pressure. `dpi = (p − p0)/p0`, held to ±0.5 (`DPI_LIMIT`). Terms are the MF 6.1 example set's (`mf61-example/source.tir`, 255/55R20, nominal 2.6 bar; the formulas: Besselink, Schmeitz & Pacejka, VSD 48 S1 (2010); MF 6.1 manual); the TNO 205/60R15 (`tno-205-60r15`) and Continental 225/50R18 (`continental-225-50r18`) sets are the cross-check. NGP's factor table (0.5/0.9/1.1/1.2 at 0/1.5/3/5 bar) is a cross-check only and is not used here.

| Quantity | Value | Per +0.5 bar from 2.2 bar (tarmac) | Source / derivation | Grade |
|---|---|---|---|---|
| contact half length | `fz0 / (2 w f p)` with the running p | −18 % (× p0/p) | the pressure balance already used for the reference | D form, G f |
| vertical stiffness | `× (1 + PFZ1 dpi)`, PFZ1 0.88241; a stated `vertical_stiffness` is at p0 and scales the same | +20 % | MF 6.1 example (the other sets 0.71, 0.85); Lee, Yoon & Kim 2021 225/45R17 +0.71 kN/m per kPa (+15 %); Richardson 2017 slick 1.9 → 2.1 bar 239 → 262 kN/m (+9.7 %, MF +9.3 %) | D |
| cornering stiffness `cy0` | `× (1 + PPY1 dpi) sin(PKY4 atan(x / (PKY2 (1 + PPY2 dpi)))) / (same at dpi 0)`, PPY1 0.34039, PPY2 1.1056, PKY2 3.313, PKY4 2.7364, x = fz0/Fz0_set = 0.5/0.69 | −10 % (the load-dependent form, read at the brush's fz0; since 0.1.47 the wheel's load over fz0 corrects it, `cornering_at_load`) | MF 6.1 example; TNO −13.6 %, Continental −6.1 % at 4 kN; Goodyear (arXiv 2305.18422 Fig 9) falls at light loads and rises past ~150 % of nominal, op het Veld −4 %: the set's form is load-dependent and gives the fall below nominal; the rise is not in it | D (one set; sets spread −6 to −14 %); x G (the set's Fz0 over the law's rated load, 0.69, `notes/tyre-catalogue.md`) |
| longitudinal slip stiffness `cx0` | `× (1 + PPX1 dpi + PPX2 dpi²)`, PPX1 −0.8733, PPX2 0.7035 | −16 % | MF 6.1 example; Continental −15.8 %, TNO −6 % | D (one set) |
| lateral carcass `carcass_y` | `× (1 + PCFY3 dpi)`, PCFY3 0.69715, on the reference `cy0 / (1.5 R)` (not on the pressure-moved `cy0`), so σ = Cα/c_y shortens ~−21 % | +16 % | MF 6.1 example (TNO 0.25: +5.7 %, Continental 0); op het Veld 2008 measured +9.5 % (σ −12 %); race tyre 325/660R13 d ln k/d ln p lateral 0.36 | D (one set) |
| peak friction lateral and longitudinal | held (× 1) | 0 | the sets disagree in sign at +0.5 bar: μ_y MF 6.1 example +1.5 % (PPY3 0.098508, PPY4 −0.10018), TNO −2.3 %, Continental +3.3 %; μ_x −1.9 / −1.9 / +2.4 %; Goodyear: no clear trend | G (held for want of agreement) |
| loose tyre (soil) | levels and slip stiffnesses unchanged; the vertical and the lateral carcass stiffness are the compound's and move | | MF 6.1 is a hard-road model; no published pressure term for a tyre on soil (Wong: lower pressure floats better, no figure to apply) | G (left) |
| rolling resistance | `× (p/p0)^QSY8`, QSY8 −0.4 | −8 % | MF 6.1 example | D (one set) |
| rolling radius | the free radius × `rolling_over_free`: gravel and studded 0.957, rally tarmac 0.979, classic tarmac 3.05/π = 0.971 (`wheel::ROLLING_OVER_FREE`), not moved by pressure | 0 | Rolling circumference over π × diameter: Pirelli about 2008 gravel 0.953-0.957 (205/65R15 1951 mm on 649), studded 0.957-0.961, tarmac 0.980-0.983 (`pirelli-ms-rally-catalogue-rallysport-ca`); BFGoodrich 2009 0.954-0.958, 0.957-0.960, 0.974-0.978 (`bfgoodrich-competition-catalogue-2009`); Michelin 2017 0.954-0.958, 0.950-0.960, 0.974-0.980 (`michelin-rallye-range-catalogue-2017`). Classic tarmac: ETRTO manual 2005, a radial car tyre's 3.05 × its diameter at 60 km/h. Measured −0.9 % for −46 % pressure | maker; the classic gravel and studded types taken as the modern ones (G) |
| longitudinal carcass | not moved: `brush::carcass_x` is a constant (450 kN/m) and `BrushCompound` has no field for it | would be +4.2 % (PCFX3 0.21776) | MF 6.1 example | open |


**Gravel and snow references (2026-12-18).** Gravel 220 kPa: inside the real hot range of rally gravel tyres (at least 1.6 bar cold, 1.7-1.8 on rough gravel, 2.0-2.4 bar hot at the end of a stage: Pirelli Rally brochure 2024; Michelin Motorsport pressure recommendations, December 2023) and the installed NGP packs' median (RSF, 97 cars; `setups/d_<surface>.lsp` `Tyre{LF,RF,LB,RB} Pressure`, Pa: tarmac 200-260, median 200; gravel 200-250, median 220; snow 260-310, median 280; garage range 150-350 kPa on every car). Snow 230 kPa: Pirelli's studded Sottozero Ice J1 hot pressure (1.6 bar cold, 2.3 hot); the packs' 280 is above the real range, so a pack car on snow runs its 280 as a setting over the reference. **G** for both: no pressure-tied data for these types; the reference is where the type's data are taken to hold (previously guesses of 160 / 150 / 120). The half length scales with 1/p0: a gravel tyre at its reference has a patch 27 % shorter than at the old 160 (Golf on the hard plane: step-steer peak lateral g at the 0.06 / 0.12 steer +1.4 %, braking stop unchanged), a snow tyre's 48 % shorter than at the old 120.

## Camber and peak friction (all types, brush on hard ground)

`rerbr-tyre-model` `camber.rs`, `BrushCompound::camber_mu` = [PDY3, PDX3]: MF 6.1's peak frictions `μ_y ∝ 1 - PDY3 γ²`, `μ_x ∝ 1 - PDX3 γ²` (γ the tyre's inclination to the road in rad, held to 10°, the factor to ≥ 0.5; static and kinetic levels alike; the loose tyre on soil is left alone). **G (one set)**: the MF 6.1 example (`mf61-example/source.tir`, 255/55R20) PDY3 2.4957, PDX3 0.94173 (-0.7 % μ_y, -0.26 % μ_x at 3°). Cross-check: TNO 205/60R15 and Continental 225/50R18 state both 0; the MF 5.2 truck example (`mf52-example`) -7.088 and -8.768 in the book's older form `1 + P γ²` (Pacejka, eq. 4.E23 as extracted in `pacejka-book`: the same direction, 1.9 % and 2.4 % at 3°, three to nine times the 6.1 example's). The 6.1 form's sign and the formula itself are from the Delft-Tyre MF 6.1 manual, not in the local library (the library's 6.1 .tir files state only the parameters), consistent with the example's positive values. The NGP-facing tyre (`rbr-tyre`) has 0 for both.

## Values common to the six Pro types (brush on hard ground)

| Field | Value | Unit | Source / derivation | Grade |
|---|---|---|---|---|
| `c_alpha` | 24.5 dry tarmac types, 22.9 others | per rad | Cα/Fz between the car-mounted slick's front axle 30-32 and the radial rows; the rally tyre's 22.9 (`notes/tyre-evidence.md`); Cy0 91.6 kN/rad at 4 kN. Not 1.3 times NGP's slope's 17.6; was 21.25 (the old default) | G (bracketed by published rows, no measured rally tyre) |
| `slide_slip` | dry 0.3 on the dry tarmac types, 0.2 on the others; wet 0.5 | sin α | rolling tyres past the peak, `notes/tyre-evidence.md` "The fall past the side peak" | proxy (no measured rally tyre in full; a WRC rear in the band) |
| Stribeck, speed and wet-slide constants | `brush.rs` (`V_S`, `WET_LEAD_LOSS`, ...) | | unchanged | as in `notes/tyre-evidence.md` |
| reference load | 4000 | N | the old default's `fz0`; at the reference size | G |

## Grip (`grip` in each file; `rerbr-tyre-model` `grip.rs`)

One row a ground, dry and wet where the ground is both, and every number is the friction (force over load) of a new, warm tyre at its reference load: `side`, `brake`, `drive` (where it is not `brake`) and `locked` (the wheel locked). A row is stated on one material of the world, and other materials of the ground scale from it by their own friction (NGP's) and their loose layer (`Ground::layer`):

| Ground | Row's material, dry / wet | Levels rest on | Grade |
|---|---|---|---|
| `tarmac` | 37 / 39 | semi-slick stops, WRC apex g; wet: TRL, Veith, wet stages; the dry types' wet side by a GT86's logs, 0.77 of dry (`notes/tyre-evidence.md`, "A dry tyre's cornering in the wet"). Locked over braking 0.85 (0.826 on the gravel and snow types): 0.83 of the side peak at 30° (user decision 2026-12-27). Side over braking 1.04-1.06 keeps the side peak where it was before `slide_slip`'s fall (0.1.47) | proxy |
| `gravel` | 49 / 51 (15 mm deep) | WRC Finland 2021: slides (side) and saturated braking (user decisions 2026-11-11 and 12, `notes/tyre-evidence.md`). Locked 1.09 of braking here, 1.3 on 5 cm (NHTSA), by the depth between | inferred |
| `dirt` (small rocks too) | 133 / 135 | `data/tyre-ranges.csv`; locked 1.05: a locked car tyre on dry dirt holds or gains (Cabrera et al. 2018, Fig. 7c), no stop compares it with ABS | proxy, G |
| `grass` | 97 / 99 | road tyres on grass; locked 0.9 dry and 0.7 wet: NHTSA (SAE 1999-01-1287) 0.70 of ABS on very wet grass, about ABS's on dry | proxy |
| `rough` | 129 / 130 | between dirt and grass | G |
| `other_hard`: rocks, trunks, poles, an unnamed material | 0 / 157 | none | G |
| `snow` | 101 | studded: WRC Sweden 2022-23 and the Arctic 2021, the upper half (user, 2026-12-27); others: truck tyres on packed snow. `drive` 0.85 of braking (the crews' starts). Locked as braking: 0.93-1.00 on hard packed snow (VTI, Hjort et al.) | inferred, proxy |
| `ice` | 116 | road tyres without studs 0.09-0.12; studs 0.77: 90-100 N a road stud (VTI 966) times 20-25, one car's lap times, and a WRC engineer who puts it over a gravel tyre's on gravel | inferred |

- `tarmac_damp_adhesion_gain` (G) adds to adhesion on both axes on partially wet tarmac. Both full wets take 0.075 at damp, a guess from the cornering dip and near-equal damp and wet braking peaks on road tyres. Sliding friction stays fixed (see [the rig and map checks](../../notes/tyre-realism.md#speed-wetness-and-standing-water)).
- `studded`: the ice row is the studs' for the most part, so an ice of another friction adds only what it gives the rubber.
- Where two materials meet, each has its own row and friction for its share of the load (`notes/tyre-realism.md` "Where two grounds meet").
- On hard ground a row is where the friction law starts; the peak a sweep reads is a few per cent under it (`tests/tyre_ranges.rs` prints the peaks).
- Until 0.1.49 the same levels were a base friction times a factor per NGP class times corrections in `loose.rs` (`GRAVEL_LATERAL` 1.10, `GRAVEL_LONGITUDINAL` 0.9, `SNOW_LATERAL` 0.878, `SNOW_LONGITUDINAL` 0.782, `SNOW_DRIVING` 0.85, `PLOUGH` 1.3); the rows are their product, so older notes name those.

## Per type

| Type | Kinds | Reference size (W, R, rim) | Pressure | Thin-film loss |
|---|---|---|---|---|
| `rally-tarmac-dry` (the launcher's Tarmac medium) | 0 | 0.235, 0.3226, 0.2286 m (235/40R18, Rally2 tarmac: `rallystore-pirelli-ra-235-40r18`, `rallystore-pirelli-sottozero-235-40r18`) | 220 kPa G | 0.0050 per m/s (user decision 2026-12-13, Rally de España 2018 rain) D |
| `rally-tarmac-soft` | 1 | as dry | as dry | as dry; only the window and the wear differ, no maker or test gives a compound's grip or wear against another's |
| `rally-tarmac-wet` | 2 | as dry | 200 kPa G | 0.0014 (Reimpell & Sponagel's 0.2 mm curve, user decision 2026-12-13) D |
| `rally-gravel-hard` | 3 | 0.205, 0.33, 0.1905 m (205/70R15 class, 660 mm: `hoosier-2023-gravel-rally-tyre-sizing`; the Golf's gravel reading) | 220 kPa G (real hot range, above) | 0.0037 |
| `rally-gravel-soft` | 4, 5 | as hard | 220 kPa G (real hot range, above) | 0.0037 |
| `rally-snow`, studded | 6 | as gravel | 230 kPa G (studded hot pressure, above) | 0.0037 |

Notes: since 0.1.44 the grip rows are set so each combination sits inside its published range (`notes/tyre-realism.md`, `data/tyre-ranges.csv`; kinds there); the gravel and snow types' rows on tarmac kept their NGP-fitted level, which already sat there. The loss from dry to wet is bounded from below by Veith's rough-road data (`notes/tyre-evidence.md`, "No damp tarmac tyre"). The tarmac pressures (220 dry, 200 wet) are the MF 6.1 example's nominal order; the gravel and snow references are above. The `reference_load` and the tread ratio are guesses (no rated load or hot pressure of a rally tyre found). Ice stages (material 116) take the studded level.

## The Classic set (user decision 2026-12-26; `classic-*.json`)

Each is a Pro type (`rally-tarmac-dry`, `rally-tarmac-wet`, `rally-gravel-hard`, `rally-snow`) with these changes; everything else is the Pro type's.

| Field | Value | Source / derivation | Grade |
|---|---|---|---|
| `grip`, `side` and `brake` | × 0.85 tarmac, 0.90 wet, 0.90 gravel, 0.95 snow | tarmac: semi-slicks' 100-0 stops 1.11 g in 2005 (AUTO BILD TEST & TUNING, five tyres) against 1.30 in 2026 (Auto Bild, five tyres on a BMW M2), 0.85 on different cars; 1.20 in 2018 on an M2. Gravel, wet and snow: the user's estimate, smaller where the tread's blocks and studs do the work | proxy (tarmac), G |
| `grip`, `locked` on tarmac | 0.864 of `brake` (Pro 0.84 on the dry tarmac types, 0.85 on the wet one, 0.826 elsewhere) | a gentler loss past the peak | G |
| `slide_slip` | 0.3, wet 0.75 | a later, gentler fall: bias tyres hold their peak to about 30° (Bergman, TRR 621) | G |
| `c_alpha`, brush and loose | × 0.78 (19.1, 17.9; 8.0, 8.5) | a cross-ply's typical 0.12 per degree over a radial's 0.16 is 0.75 (typical values quoted in FME Transactions 41/1, `https://www.mas.bg.ac.rs/_media/istrazivanje/fme/vol41/1/08_gvorotovic.pdf`; only an extract read); rally tyres turned radial in the period. The carcass stiffness follows it (the size law) | proxy |
| `thermal.window_c`, `reference_c` | [35, 80], 60 °C on tarmac and gravel; the wet type's as Pro | one compound for cool and warm roads, full grip from the stage's 35 °C start | G |

## Loose-v1 (every type; the tarmac types carry the gravel table since 0.1.44)

| Field | Value | Source / derivation | Grade |
|---|---|---|---|
| levels, load `x` as a share of fz0 | x = 0.5, 0.75, 1, 1.25, 1.5, 2.25, 5 | the old calibration's load axis (2, 3, 4, 5, 6, 9, 20 kN) over 4 kN | G (NGP-fit) |
| peak μ_y, μ_x at each x over the peak at x 1 (gravel) | 1.075 / 1.032 / 1.000 / 0.967 / 0.932 / 0.884 / 0.797 and 1.039 / 1.004 / 1.000 / 0.998 / 0.995 / 0.993 / 0.989 | what `rbr_tyre::fit::loose` gave for kind 4 on a reference car (mass ratio 1): NGP's free-rolling peak friction on a unit surface. Kinds 3 and 5 differ by ≤ 0.003, so one table serves both gravel types. The level at x 1 is the grip row's (above) | G (NGP-fit) |
| μ_y at x 2.25 and 5, every type | 0.884 / 0.797 | since 0.1.46: the table's own load exponent over x 0.5-1.5 (0.87, as the tarmac peak's) carried on. The fit fell much faster: the side force itself fell with load past about x 3.5, where a soil's shear strength rises with the load on it. No measured rally tyre on gravel at these loads | G |
| the same (snow) | kind 6's: μ_y as gravel's but 1.044 at 0.75; μ_x 1.045 / 1.016 / 1.000 / ... | same fit | G (NGP-fit) |
| `c_alpha` loose | gravel 10.2, snow 10.9 per rad | the loose tyre's solved Cy0 (40 793 and 43 773 N/rad at 4 kN, kinds 4 and 6) over 4000: it is solved so its slope at 15 m/s equals NGP's | G (NGP-fit) |
| gravel's shear law, snow, berm, damp, depth constants | `loose.rs` | `notes/tyre-evidence.md` "Loose surfaces: loose-v1" (WRC gravel and snow telemetry, Coutermarsh, Svendenius) | as there |
| width term on loose ground | none | user decision 2026-12-16: not yet; direction only (Wong Bekker, narrower sinks): grade G, unbuilt | |

These load curves are the only place NGP-derived curves enter the catalogue. They are carried at the user's decision (2026-12-16, decision 7) and are to be replaced by a published load sensitivity of a rally tyre on gravel when one is found.

## Gravel hard against soft (user decision 2026-12-16: two types, kind 3 hard, kinds 4 and 5 soft)

Same tread (same sizes, dry grip, load curve). The compounds differ by three things: the **wet rows** on gravel and tarmac, the hard type's gravel 2.4 % and its tarmac about 2 % under the soft's; the working window; and the wear. Until 0.1.32 the soft type lost 2.4 % on dry gravel by a design wetness of 0.6; the source of that loss is wear ("too soft" when it stayed dry, below), which the tyre now has, so it is gone and the soft's fully wet level kept. The two gravel types share one pressure (220 kPa: the packs state none per compound).

Sources for the direction: a team's tyre choice at Rally Mexico 2017 (`toyota-2017-rally-mexico-day-three`: soft chosen for forecast rain and damp, "too soft" when it stayed dry: wear) and general rally-tyre guidance (Grassroots Motorsports "Rally Rubber", a buying guide fc-tyre.com: soft for cold, wet, muddy, loamy, loose stages at roughly 20-45 °C tread temperature; hard for hot, dry, abrasive, rocky ones, roughly 30-65 °C). No source gives a magnitude: both are **G**.

## Tyre temperature (physical car; `rerbr-tyre-model/src/tread.rs`, `Type.thermal`)

**The grip effect is on** (`tread::GRIP_FROM_TEMPERATURE`, user decision 2026-12-17, off 2026-12-16 until the heating matched Pirelli's window and pressure rise under a person's driving intensity: `notes/tyre-catalogue.md` "Tread deformation"), with the tyre preheated at the start (the start row).

Per wheel a skin of the tread, the tread under it and the carcass, driven by the tread blocks' deformation heat, the surface's friction, the rolling resistance and the brake disc's radiation, cooled by the air and the road; the grip is a curve of the tread's temperature (the tread node alone). Temperature only here (wear: "Tyre wear" below), no pressure change, and no stiffness factor by temperature: the published −0.45 %/K is a passenger tyre's, and normalised to a 100 °C window it would stiffen a cold hard compound 1.9 times. The type's values are `thermal` in each JSON (window, reference, slopes, floor, depth); the rest are constants in `tread.rs`. The grip factor is raw(T) / raw(reference): 1 at the temperature the type's levels stand for, so the catalogue's levels are not counted twice. Local library names (`~/rerbr-dev/references/sources/`) are cited as the notes do. NGP's own values are listed only as a cross-check (user decision 2026-12-16: a reference, never the source, never graded D).

| Value | Used | Source / derivation | Grade | NGP cross-check |
|---|---|---|---|---|
| working window, `rally-tarmac-dry` | 50-90 °C tread | Pirelli P Zero RA, the medium RA7: `pirelli-ra-asphalt-pdf` (RA9 20-60, RA7+ 30-70, RA7 50-90, RA5 70-110; the maker's current page reads RA5 70-130, RA7 the same); the medium is the pick | D table, G pick | `RubMyFct` flat 1.0 near 65-85 °C: inside |
| window, `rally-tarmac-soft` | 20-60 °C | the same table's RA9; the RA7+ (30-70) wins or ties everywhere in this model and the RA5 (70-110) never wins, so neither is a type (`notes/tyre-catalogue.md` "Two dry tarmac tyres") | D table, G pick | |
| window, `rally-tarmac-wet` | 20-60 °C | Pirelli P Zero RW on the maker's page (rain, 20-60); `pirelli-rally-2016-ivalto` RKW/S 20-60 | D | |
| window, `rally-gravel-hard` (kind 3) | 50-100 °C | Pirelli K4 / Scorpion AT6 (packed gravel): `pirelli-rally-2016-ivalto` K4 50-100 (K2 90-120), the maker's current page AT6 50-100 (AT4 90-130) | D table, G pick | |
| window, `rally-gravel-soft` (kinds 4, 5) | 20-60 °C | Pirelli K6 / Scorpion AT8 (soft and sandy, wet-rated): `pirelli-rally-2016-ivalto` K6 20-60 (K8 10-40, KM6 10-50), current page AT8 20-60 | D table, G pick | |
| window, `rally-snow` | none (grip whole) | no window found for studded winter rally tyres (Pirelli's Sottozero pages carry a surface rating, no °C); the physical car refuses snow | | |
| **reference temperature** (grip factor 1), `rally-tarmac-dry` | 75 °C tread | what the levels stand for: the c_alpha 22.9 is bracketed by the R888R fit at a fixed 75 °C and 2.2 bar (`megaride-2024`, flat-track conditions, D); the μ was the old default compound's 1.15 / 0.95, fitted at NGP's best-grip temperature (350 K = 77 °C, `rbr_tyre::fit` `setup`; NGP-derived, cross-check only); the WRC stage telemetry and the implied grip from stage times are warmed-tyre in-use values (no temperature stated). The sliding level checked against TRL PPR496 and TRR 621 is a ratio to the peak, which a common factor leaves alone (their tyres were at road temperature, not stated). Inside the window, so the factor is the curve's | D (75) with NGP at 77, G where a source is silent | NGP 77 °C |
| reference, `rally-tarmac-soft` | 50 °C | inside its window, so a warm soft tyre has the medium's levels | G | |
| reference, `rally-tarmac-wet` | 30 °C | the wet levels are TRL, Veith and wet-stage values with no tyre temperature stated; a tyre runs about 30 °C on a wet road against 60 on a dry one (Persson et al. 2005, `persson-2005-prb`, a calculation); Ejsmont's wet-road tyres 6-7 K cooler | G (D direction) | |
| reference, `rally-gravel-hard` | 75 °C | the loose levels are NGP's free-rolling peak at its best-grip temperature (77 °C), with WRC gravel telemetry (in-use, no temperature stated); inside AT6's window | G (NGP-fit) | NGP 77 °C |
| reference, `rally-gravel-soft` | 60 °C | as hard, but 77 °C lies above the soft compound's window (20-60): the reference is the highest temperature at which it still gives its whole grip, so a tyre inside its window gets the catalogue's level, not more | G | |
| grip below the window | −0.5 %/K, floor 0.6 | one passenger tyre measured warming 0.7 → 1.05 over about 70 K (Sensors 22 (2022) 6380, Fig. 16: 0.5 %/K); bracketed by a GT tyre's 1.1 %/K (Farroni et al., read off a figure ±0.1) and a super-soft race tyre's 0.18 %/K (West & Limebeer, VSD 2022, Fig. 2a) | G (bracketed by D) | `RubMyFct` 0.838 at 20 °C (−0.4 %/K to 65 °C), the same order |
| grip above the window | −0.3 %/K, floor 0.6 | West & Limebeer 0.15 %/K (Fig. 2a, to 160 °C); Farroni's GT tyre falls to 0.85 past its optimum | G | `RubMyFct` 0.85 at 130 °C (−0.25 %/K from 85 °C): the same order |
| tread depth | 8 mm tarmac, 10 mm gravel | FIA rule: grooves 5.5 mm deep at least (2006 copy). Makers since found: dry tarmac 5.5-5.8, wet 5.8-6.5, gravel 11-12 mm (Hankook, MRF, Yokohama, Michelin). Tried on 2026-12-27 with the groove shares below: the tread runs 1-2 °C cooler and the grip's mean moves 0.3 %, so not changed | G | NGP 10 mm |
| rubber density | 1052 kg/m³ | measured, carbon-black NR/SBR tread compound (Polymers 15 (2023) 4503, recipe 1; web, no local copy) | D | |
| specific heat | tread 2400, carcass 1600 J/(kg·K) | West & Limebeer Table 2 (a race tyre's fit); Gent & Walter give 1300 for a whole passenger tyre | D | |
| groove share | 17 % | FIA tread rule (at least 17 % grooves, 2006 copy). Makers' treads: dry tarmac 31 % (Pirelli RX), gravel 39 % by volume (Michelin R15), 40-48 % by area | D | |
| carcass mass | band 20.2 kg/m² and sidewall 5.9 kg/m² of area, less the tread rubber | Gent & Walter ch. 10 (a car tyre's bands) | D, G (one tyre) | |
| tread conductivity | 0.25 W/(m·K) | `thermal::RUBBER_CONDUCTIVITY` (Gent & Walter 0.2-0.3; a filled compound measured 0.56, Polymers 15 (2023) 4503) | D | |
| skin thickness | 0.5 mm | the depth heat reaches in a corner (√(α t) with α 1e-7 m²/s, t 2.5 s) | G | NGP 0.5 mm |
| skin to tread | k A / (depth / 2): 25 W/K on the reference size | rubber conduction across the nodes' centres, 4 mm apart (was k A / 0.5 mm, 203 W/K: the layer's own thickness, which tied the tread to the skin) | D (geometry) | NGP 198 W/K (its layer's thickness) |
| tread to carcass | 218.1 W/(m²·K) × the tread area (88 W/K on the reference size) | mean of West & Limebeer's four fitted `p3` (252.5, 263.5, 174.9, 181.4; `west-e-thesis-2020` Table B.5) over the tread area πDW; a fit to race-car telemetry (was k A / depth, 13 W/K, G) | D (fitted, race tyre) | NGP 613 W/K: 7 times ours |
| air convection | `thermal::convection` (West & Limebeer eq. 10): 44 / 75 / 104 W/(m²·K) at 10 / 20 / 30 m/s | D | NGP 45 above 10 m/s |
| road conduction | 12 kW/(m²·K) over 0.55 of the patch | Kelly & Sharp as West & Limebeer Table 2; the share is the mean of their non-sliding shares 0.3 and 0.8 | D, G share | NGP 1500-6000 W/(m²·K) × a factor 1.1 over the whole patch: 0.25-1.0 of ours |
| road over the air | +10 K | West & Limebeer (25 °C air, 35 °C track) | D | NGP +9.9 K |
| heat share into the tyre | 0.5 of the surface's friction (the slip power less the kept deformation heat) | `thermal::TYRE_SHARE` (Kobayashi et al. 0.5, West & Limebeer 0.49-0.68) | D | |
| tread deformation heat | the share 1 − exp(−π tan δ) = 0.54 of the blocks' elastic cycle `vr (Fx²/Cx + Fy²/Cy)`, at most the slip power, into the tread | the brush's own split: its adhering bristles store F²/C a unit length rolled and give it up at the patch's end, the whole slip power in the linear range (Pacejka ch. 3); a released block keeps what its rebound does not return, R = exp(−π tan δ) (a lightly damped body over a half cycle; rebound and tan δ at 60 °C are the tread's rolling-resistance indicators) | D (form), G (tan δ) | NGP sends 81 % of the slip power past its surface layer |
| tread tan δ | 0.25 | tread compounds at 60 °C: 0.06-0.15 low rolling resistance (US 8,071,668: 0.063-0.102; US 5,239,009 under 0.15), 0.23-0.29 "moderate" (US 12,371,552); a grip compound at the moderate band or above | G inside a D band | |
| rolling resistance heat | `coefficient × Fz × v`, split by heat capacity between tread and carcass | the wheel's own rolling coefficient; the split G | G | |
| wet cooling | road conduction and convection × (1 + 0.8 wetness) | Ejsmont et al. report about 6–7 K of sidewall cooling (`ejsmont-2015-road-wetness-rolling-resistance`, Figs. 14–16 at 50 km/h). The test fits the bulk tread at 80 km/h to that range | fitted proxy | NGP (1 + 3 wetness) on the road only |
| brake disc heat into the tyre | the disc's radiation (ε σ (T⁴ − T_air⁴) over its cooling surface) times 0.4, into the carcass | no published split of the disc's heat between air, rim and gas (Stefanelli et al., Vehicles 6 (2024) 77, fit a disc-wheel coefficient); **set to match** Pirelli's pressure rise (RA7 1.6 bar cold to 2.0-2.3 hot, gas 66-97 °C, 81 in the middle, `pirelli-ra-asphalt-pdf`) under a driver at a person's intensity (|a| p95 1.04 g): RSF 179 carcass 68 / 79 / 87 °C at 0.25 / 0.4 / 0.5; a view factor's size (was 1.0, set before the deformation heat) | set to match a measurement | |
| air temperature | 20 °C | the contract carries none (as the brakes) | G | |
| start | on a stage 35 °C through (since 0.1.33, `notes/tyre-catalogue.md` "Stage temperatures"); on the test pads preheated to the type's reference temperature (grip factor 1) | Pirelli's rally tables run tyres "preheated or used cold" (`pirelli-ra-asphalt-pdf`, `pirelli-rally-2016-ivalto`); Michelin's heaters and warmers 80 °C at most, 45 minutes to stabilise (`michelin-pressure-2024`): every reference (30-75 °C) is under it; the liaison's cooling is not modelled | S (D that both are run) | NGP starts warm, every layer at its kind's start (NGP.dll's table, `rbr_formats::ngp` `tyre_ambient`): kinds 0-6 at 65, 55, 45, 70, 60, 50, 60 °C, each its best-grip band's (the softer kinds' band moved down 10 or 20 K with the start); its pad tyres read 337 K |
| grip temperature | the tread node alone (was 0.5 skin + 0.5 tread) | Pirelli's windows are "temperatures measured on the tread", inner, centre and outer (`pirelli-ra-asphalt-pdf`); Farroni et al. 2020 tie the grip to the tread core | D | NGP 0.6 surface / 0.4 tread |

Grip factor on the catalogue's levels, Fiesta Rally2 autopilot (0.5 g), preheated start: tread at least 51-59 °C on tarmac (RSF 179, 225, 504), mean 1.000; hard gravel 345 58-75 °C, 1.000; soft gravel 345 56-72 °C, mean 0.991 (0.964 at worst: above the soft window's 60 on dry gravel). From a cold start (air + 10 K = 30 °C tread), before 2026-12-17: 0.90 at a dry tarmac or hard gravel start (30 °C under the windows' 50); over a stage the mean is 0.94-0.96 on tarmac and 0.98-1.00 on gravel at the autopilot's 0.5 g, 0.94-0.97 on tarmac at a person's 1 g (`notes/tyre-catalogue.md` "Tread deformation"); wet 1.00. Caveat: the implied-grip anchors average over real stages, warm-up included, so a cold-start penalty on top counts part of it twice there; the WRC peak telemetry and the track-tyre fits are warm values.

Checks against published tyre temperatures: Pirelli's hot pressures at the end of a stage (2.0-2.3 bar from 1.6 cold at 20 °C) give a mean gas temperature of 66-97 °C (52-83 from 1.8 cold); WRC readings reach 140 °C on tarmac (Rally de España 2021, hard compound) and above 150 °C on gravel (Rally Latvia), single peaks.

## Tyre wear (2026-12-17)

Per wheel the tread's worn depth, from the patch's frictional work (`tread.rs`: `Tread::worn`, `Data::abrasion`), reported as the share of the type's depth (the HUD's wear); the grip falls with it (0.1.33). The levels above stand for a new tread. Grades as above; NGP's values are a cross-check only.

| Value | Used | Source / derivation | Grade | NGP cross-check |
|---|---|---|---|---|
| law | worn volume = `abrasion` × frictional work (the whole slip power `F · v_slip` of both axes), even over the tread band | Archard's wear law as Schallamach and Grosch have it for rubber: abrasion per distance a power law of the dissipated energy (`heinz-grosch-2007-rct`, Rubber Chem. Technol. 80 (2007) 580, eqs. 1-5: U = F · slip, A = A₀ (U/U₀)ⁿ, n of the compound and the surface); exponent 1 here (no n found for a rally compound) | D (form), G (n = 1) | NGP wears with sliding past the peak and speed, its own table |
| abrasion coefficient, medium tarmac and hard gravel | 0.6e-10 m³/J | **set to match** Hankook's WRC gravel figure: tyre wear "usually around 13 to 14 percent per stage" (Steven Cho, Hankook Competition CEO, at Rally Italia Sardegna 2025: https://automotive.messefrankfurt.com/global/en/news-insights/industry-insights/hankooks-path-to-the-pinnacle-of-motorsport.html, web, no local copy; tread height 8 mm, groove 13 mm), the 2025 rally's 16 stages averaging 320.24 / 16 = 20.0 km (Wikipedia, 2025 Rally Italia Sardegna): 13.5 % of the tread per 20 km, the mean of four tyres under the owner's gravel drives in 4WD rally cars (GR Yaris Rally2, Lancer Evo II: 7.6-8.9 MJ per tyre per 20 km, 11.8-14.3 %; `notes/tyre-catalogue.md` "Tyre wear"), taken to work the tyres as a crew does (1.9e-10 until 0.1.32 and 1.2e-10 until 0.1.37, under the autopilot). Ambiguity: "percent" is read as the share of tread depth; the stage lengths of other rallies and the surface's sharpness are not in it | set to match a measurement (one coefficient) | NGP wears 0.2-0.75 % over RSF 345 and 504 |
| abrasion coefficient, soft and wet types | 0.9e-10 m³/J | 1.5 times the hard ones'; the makers and teams say softs wear faster (`toyota-2017-rally-mexico-day-three`), none by how much | G | |
| one value for all surfaces | no abrasivity per surface | Pirelli (`pirelli-ra-asphalt-pdf`, `pirelli-rally-2016-ivalto`) and Michelin (`michelin-pspro-rally-sheet`) rate surfaces smooth / medium / abrasive for the compound's choice and give no wear figure; Grosch's coefficient depends on the surface's sharpness | G | |
| tread over its window's top | × (1 + 0.02 per °C over) | "about 2 % per °C" of rubber temperature, quoted in Tribology International S0301679X25002476 (Zhang, Unrau, Gießler & Gauterin 2025) from its ref. 6, with refs. 14, 54, 55 for a least wear at a middle temperature (search excerpts, the paper not opened); from the window's top because the coefficients hold inside it | G (D direction) | |
| wet road | × (1 − 0.3 wetness) | "about 30 %" less tread wear on wet roads, quoted in Tribology International S0301679X25002476 from earlier work (a search excerpt, the paper not opened); friction lost in a lubricant film wears little (arXiv 2503.19494); Veith is quoted with the opposite sign | G | |
| grip against wear | × (1 − 0.10 worn²) | no source for a rally tyre; road and semi-slick tyres gain a little dry grip as they wear (`notes/physical-damage.md` "Phase 5"), the direction is a team's "too soft" once it stayed dry (`toyota-2017-rally-mexico-day-three`) | G | grip × (1 − 0.025 to 0.05 × wear) |
| wet grip against wear | the brush's partial hydroplaning at the groove left | TRR 621 (`veith-1977-trr621`), as `wet_loss` | D | |
| start | new tread (0), or what a championship's stages since the last service wore (`--tyre-wear`) | the types' levels are a new tyre's | G | NGP's tread starts new too |
| tread depth | the type's (8 mm tarmac, 10 mm gravel, above) | the share is of it | G (above) | |
| searched, nothing found | wear per stage for tarmac, Pirelli's or Michelin's figure, a rally tyre's measured abrasion coefficient, a tread depth measured after a stage | | | |
