# Tyre catalogue: sources and grades

Types in `data/tyres/*.json`, built into `rerbr-tyre-model` (`catalogue.rs`); design and size law in `notes/tyre-catalogue.md`. Grades: **D** published or derived from published values by a stated rule; **G** guess with the reasoning. A value marked **G (NGP-fit)** is one the brush carried before the catalogue and that was fitted in part to NGP's tables (user decision 2026-12-16: carried unchanged into the first types, flagged; no new value was fitted to NGP). Library sources are in `~/rerbr-dev/references/vehicle/sources/` (not in git).

Every type states its curves at its **reference size** and **reference load** (`fz0`); another size scales from them by the size law below (`Type::build`). Rated load is `2 fz0` (TMeasy's P_N = 0.5 L_max).

## The size law (all types)

| Quantity | Value | Unit | Source / derivation | Grade |
|---|---|---|---|---|
| fz0(size) | `fz0_ref (V / V_ref)^0.8`, V = π W (R² − r_rim²) | N | ETRTO load formula, capacity ∝ volume^0.8 (`etrto-2015-malinverni-standardisation` §8); `notes/tyre-catalogue.md` (a) | D |
| Cα at fz0 | `c_alpha · fz0`; Cα(Fz) = Cα(fz0)(Fz/fz0)^0.6 | N/rad | TMeasy states slip stiffness as multiples of P_N (`chrono-2023-tmeasy-guess-pars`); 0.6 is the brush's `M_CY` (Goodyear sets 0.47 / 0.69, open) | D form; level G (below); `M_CY` 0.6 G |
| Cx0 | 1.4 × Cy0 (`catalogue::CX_OVER_CY` = `KX_OVER_KY`) | | mean of the MF and TMeasy sets' 1.62 and 1.15; Kx/Fz 32, inside the slick's measured 29-36 (`notes/tyre-model.md`); was the brush's NGP-fit 1.54 | D |
| peak μ load sensitivity | `(Fz/fz0)^(n−1)`, n_y 0.87, n_x 0.93 (`N_MU_Y`, `N_MU_X`) | | brush constants, partly fitted to NGP's load tables (`notes/tyre-model.md` "Candidate") | G (NGP-fit) |
| vertical stiffness | `4.3 · 2 fz0 / h`, h = R − r_rim, a linear spring; the spec's `vertical_stiffness` replaces it | N/m | three MF sets: k_z h / L_max 4.3 / 4.2 / 4.5 (`notes/tyre-catalogue.md`); slick 221-251 N/mm (`hoosier-2023-formula-atlantic-tire-spring-rates`) | D |
| rim radius, if the spec has none | R − (h/W)_ref · W | m | type's reference proportion | G |
| tread width, if none | 0.85 W | m | type's `tread_ratio` (tread narrower than the section) | G |
| half length at fz0 | `fz0 / (2 w_tread f p)`, f = 0.65 | m | pressure balance, contact pressure ∝ p; f from 0.07 m at 4 kN, 0.20 m tread, 2.2 bar (the old default); half length ∝ sqrt(Fz/fz0) (`tn:pacejka-book` 4.E1) | D form, G f |
| lateral carcass stiffness | `Cα(fz0) / (1.5 R)` | N/m | relaxation length σ = R at nominal (Pacejka), MF-Swift 1.0-1.8 (mean 1.43), car tyre bench 0.3-0.9 m (`tyre-model.md` relaxation row); 1.5 kept, its settling length 0.38 m at 4 kN is inside the bench band; follows Cα | G |
| rolling resistance per class | `wheel::ROLLING_RESISTANCE` | | published figures of the old default compound | D (see `wheel.rs`) |
| temperature, wear, pressure in the force | none: the physical car's wheel tyre runs the calibration point's temperature and a new tread (factor 1) | | unchanged from the brush on the physical car | |

## Values common to the five types (brush on hard ground)

| Field | Value | Unit | Source / derivation | Grade |
|---|---|---|---|---|
| `c_alpha` | 22.9 | per rad | Cα/Fz between the car-mounted slick's front axle 30-32 and the radial rows; the rally tyre's 22.9 (`notes/tyre-model.md`); Cy0 91.6 kN/rad at 4 kN. Not `CORNERING_OVER_NGP`; was 21.25 (the old default) | G (bracketed by published rows, no measured rally tyre) |
| `mu_ys`, `mu_xs` | 1.15 | | the old default compound's static level on the world's dry tarmac (1.15), so factor 1 there | G (NGP-fit: the world's tarmac level is NGP's material table) |
| `mu_yk`, `mu_xk` | 0.95 | | the old default compound's kinetic level | G (NGP-fit) |
| `surface_static`, `surface_kinetic` | 1.15 / 0.95 | | the world's dry-tarmac levels the set is normalised to | G (NGP-fit) |
| Stribeck/speed/lateral-fall constants | `brush.rs` (`V_S`, `LATERAL_FALL`, ...) | | unchanged | as in `notes/tyre-model.md` |
| reference load | 4000 | N | the old default's `fz0`; at the reference size | G |

## Per type

| Type | Kinds | Reference size (W, R, rim) | Pressure | Thin-film loss | Design wetness | Class factors, wet slope |
|---|---|---|---|---|---|---|
| `rally-tarmac-dry` | 0, 1 | 0.235, 0.3226, 0.2286 m (235/40R18, Rally2 tarmac: `rallystore-pirelli-ra-235-40r18`, `rallystore-pirelli-sottozero-235-40r18`) | 220 kPa G | 0.0050 per m/s (user decision 2026-12-13, Rally de España 2018 rain) D | 0 | [0.9, 0.9, 1.0, 0.55, 0.9, 0.95]; slope −0.075 (not snow) |
| `rally-tarmac-wet` | 2 | as dry | 200 kPa G | 0.0014 (Reimpell & Sponagel's 0.2 mm curve, user decision 2026-12-13) D | 1 | [0.95, 0.95, 1.0, 0.6, 0.95, 1.0]; slope −0.075 |
| `rally-gravel-hard` | 3 | 0.205, 0.33, 0.1905 m (205/70R15 class, 660 mm: `hoosier-2023-gravel-rally-tyre-sizing`; the Golf's gravel reading) | 160 kPa G | 0.0037 | 0 | [1, 1, 0.86, 0.6, 1, 1]; slope −0.04 (not snow) |
| `rally-gravel-soft` | 4, 5 | as hard | 150 kPa G | 0.0037 | 0.6 | as hard |
| `rally-snow` | 6 | as gravel | 120 kPa G | 0.0037 | 0 | [0.95, 0.95, 0.75, 1.0, 0.95, 1.0]; slope 0; studded (class 5 = ice above tarmac's) |

Notes: the class factors of the tarmac and snow types, the −0.075 tarmac slope and the gravel types' class 2 (0.86) and class 3 (0.6) are the old brush-ngp values for kinds 0, 2, 3-5 and 6 (NGP's tyre presets) rounded: **G (NGP-fit)**. The wet slope's sign and size are bounded from below by Veith's rough-road data (`notes/tyre-model.md`, "No damp tarmac tyre"). The three-digit pressures, `reference_load` and the tread ratio are guesses (no rated load or hot pressure of a rally tyre found). The snow type is data only: the physical car refuses snow stages (ice under snow needs the studded level and the low-friction stiffnesses the wheel tyre does not have).

## Loose-v1 (gravel and snow types)

| Field | Value | Source / derivation | Grade |
|---|---|---|---|
| levels, load `x` as a share of fz0 | x = 0.5, 0.75, 1, 1.25, 1.5, 2.25, 5 | the old calibration's load axis (2, 3, 4, 5, 6, 9, 20 kN) over 4 kN | G (NGP-fit) |
| peak μ_y, μ_x per x (gravel) | 1.048 / 1.006 / 0.975 / 0.943 / 0.909 / 0.802 / 0.395 and 1.041 / 1.006 / 1.002 / 1.000 / 0.997 / 0.995 / 0.991 | what `rbr_tyre::fit::loose` gave for kind 4 on a reference car (mass ratio 1), rounded to 3 digits: NGP's free-rolling peak friction on a unit surface. Kinds 3 and 5 differ by ≤ 0.003 (x 0.75: 1.006 each, kind 0-2 1.018), so one table serves both gravel types | G (NGP-fit) |
| peak μ per x (snow) | kind 6's: μ_y 1.048 / 1.018 / 0.975 / ... as gravel's but 1.018 at 0.75; μ_x 1.047 / 1.018 / 1.002 / ... | same fit | G (NGP-fit) |
| `c_alpha` loose | gravel 10.2, snow 10.9 per rad | the loose tyre's solved Cy0 (40 793 and 43 773 N/rad at 4 kN, kinds 4 and 6) over 4000: it is solved so its slope at 15 m/s equals NGP's | G (NGP-fit) |
| gravel's shear law, snow, berm, damp, depth constants | `loose.rs` | `notes/tyre-model.md` "Loose surfaces: loose-v1" (WRC gravel and snow telemetry, Coutermarsh, Svendenius) | as there |
| width term on loose ground | none | user decision 2026-12-16: not yet; direction only (Wong Bekker, narrower sinks): grade G, unbuilt | |

These tables are the only place NGP-derived curves enter the catalogue. They are carried at the user's decision (2026-12-16, decision 7) and are to be replaced by a published load sensitivity of a rally tyre on gravel when one is found.

## Gravel hard against soft (user decision 2026-12-16: two types, kind 3 hard, kinds 4 and 5 soft)

Same tread (same sizes, class factors, loose levels); the compound differs by one thing the brush models and the physical car's tyre runs: the **design wetness**, with the wet slope of −0.04 per unit wetness, so a type's friction factor on a surface of wetness w is `base − 0.04 |design − w|`: hard (design 0) 1.000 / 0.980 / 0.960 at w 0 / 0.5 / 1, soft (design 0.6) 0.976 / 0.996 / 0.984. They cross at w 0.3: hard is ahead on dry gravel by 2.4 %, soft on damp and wet by 1.6-2.4 %. The pressures differ by 10 kPa (160 / 150, G).

Sources for the direction: a team's tyre choice at Rally Mexico 2017 (`toyota-2017-rally-mexico-day-three`: soft chosen for forecast rain and damp, "too soft" when it stayed dry: wear) and general rally-tyre guidance (Grassroots Motorsports "Rally Rubber", a buying guide fc-tyre.com: soft for cold, wet, muddy, loamy, loose stages at roughly 20-45 °C tread temperature; hard for hot, dry, abrasive, rocky ones, roughly 30-65 °C). No source gives a magnitude: ±4 % per unit wetness and the 0.6 design are **G**. The temperature-grip window and wear, where the real difference lies (soft overheats and wears on hot abrasive gravel), are not in the physical car's tyre (temperature at the calibration point, a new tread), so in our model **the soft type wins whenever the road is damp or wet and loses by 2.4 % on dry gravel**: it does not always win, but nothing makes it lose on hot or abrasive stages.
