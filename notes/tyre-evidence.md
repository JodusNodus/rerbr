# Tyre evidence (ours)

The evidence Physical's tyre cites, moved here from `tyre-model.md` when the NGP-based experimental
profiles were retired (2026-12-22); the rest of that research note went with them. Results are
summarised in [physical-realism.md](physical-realism.md); method and per-rally numbers are below.

Since 0.1.51 a tyre's levels are the rows of its grip table ([SOURCES.md](../data/tyres/SOURCES.md) "Grip"). The constants named
below went into them: `GRAVEL_LATERAL`, `GRAVEL_LONGITUDINAL`, `SNOW_LATERAL`, `SNOW_LONGITUDINAL`, `SNOW_DRIVING`, `PLOUGH`,
`SNOW_PLOUGH`, `STUDDED_ICE`. The depth and damp laws are in `grip.rs`.

## Ice (material 116)

- Where: the RSF stages 565/614 (Legazpi-Gabiria winter, tarmac), 3 % of each `.mat` entry's cells, long stretches
  of the second half (614: all four wheels on 116 at steps 137000-140000 of an autopilot run); 563 Toivonvaara's
  damp-new entry blends it 0.77 into soil 103 (snow, NGP's soil path). 124/156's wet entries list it, but 60000
  autopilot steps on them met none. Scan: `.mat` class bytes; runs: `--tyre-probe` `block_tags` (2026-11-08).
- Tyre and factor: 565/614 run the tarmac tyre (type 0, the stage's surface). 116's surface class is 5 (`materials`
  example's `class` column, `+0x148`), whose base factor is 0.95 on the tarmac tyre and 1.0 on the gravel and snow
  tyres (probe `tyre_classes`). In the run, static 0.0896 = 0.10 · 0.95 · temperature grip 0.946 (cold tyre, 316 K).
  The scorecard's "factor taken as 1" is replaced by this run.
- Tooling: `--stage pad-116 --surface tarmac` (a pad of material 116 on the tarmac tyre and set-up) for the probe
  circle, the brake (45000 steps: the run-up on ice takes 27 s to 50 km/h) and the coast. Before the pad every
  material took 116's values (`--material-as 116`, removed): map 85 for the probe, RSF 504 from the brake onset
  (rising 6.6 %, decel taken on the flat: ngp 0.096 g at K 0.1, raw 0.162), RSF 568 for the coast. The pad's best
  threshold is 0.095 g.
- The brush on ice: below NGP's grip 0.55 its slip stiffnesses, on the Cy and Cx of NGP's own slope, scale with
  grip/0.55 (`brush::low_mu_stiffness_factor`; the 1.3 over NGP's slope fades out from ~0.75;
  no tarmac material reaches it: the lowest hard surface, 0.68 class 2, is 0.57 on a cold tarmac tyre; a snow tyre on
  wet low-grip tarmac can reach 0.43). Evidence: Svendenius Table 7.1 brush fits at 4 kN, winter tyre C0x 25-27.6 on
  asphalt (μ 1.0-1.2; wet stiffer than dry), 16 on wet basalt (μ 0.27), 6.25 on ice (μ 0.078): knee 0.55 with an
  exponent 0.76 through all three; summer tyre 0.09 of asphalt's on ice (exponent 1.2); 1 is ours, between (was the
  tarmac tyre's stiffness, sliding whole at 0.75-1°); the peak level stays NGP's (0.0948
  against 0.0938 at 4 kN).
- Trade-off: with NGP's level (0.094, the data 0.15-0.18) the peak slip angle and the initial slope cannot both
  match (the brush slides whole at tan α = 3 μ/(C/Fz)): exponent 0.76 gives 2.75° and a 0-2° slope 3.2 /rad, 1.0 gives
  4.25-4.5° and 2.4-2.5 /rad, 1.2 gives 5.75° and 1.9 /rad (lab, the probed wheel, 4 kN, on the friction curve before the TRL refit; 1.0 gives 4.5° and 2.43 /rad on the
  current one). The peak angle was kept; the
  model's own Cx/Fz at zero slip is about 4.3 (Svendenius 3.6-6.7), the scorecard's κ 0.02-0.04 fit (2.5) lies past the
  linear part on ice.
- By tyre (2026-11-10, a user decision): ice is class 5 with grass, and NGP gives 116 the same 0.10 on every tyre
  (class factor 0.95 tarmac, 1.0 gravel and snow: probe `tyre_classes`), studs or not. The unstudded tyres keep it
  (road tyres at 0 °C 0.09-0.12). The brush gives the studded tyre (`Wheel::is_studded`, kind 6: the only one better
  on snow than on tarmac) `brush::STUDDED_ICE` 0.85 (0.77 since 0.1.44, [tyre-realism.md](tyre-realism.md)) on the hard ice share, its own level on snow (guess: rally studs
  "at or above a gravel tyre on gravel", no μ open; road studs 0.21-0.30 are the floor). Iced pad, Fiesta Rally2 ramp
  steer at 40 km/h: tarmac tyre 0.082 g ngp / 0.095 brush, snow tyre 0.091 / 0.767. Not covered: 116 blended into
  snow soil (563 Toivonvaara damp-new, the soil path, where class 5 is also grass). Snow needs no such split: NGP's
  class-3 factors (tarmac 0.525-0.575, gravel 0.60-0.65, snow tyre 1.0) match Ichihara's rib / snow / studded
  traction peaks (0.28-0.32 / 0.34-0.41 / 0.57-0.60: 0.5 / 0.65 / 1).

## Loose surfaces: loose-v1

`rbr_tyre::loose` (in development, `--physics experimental-brush` only): the car model (`car.rs`) takes it on every soil
wheel (`soil_thickness > 0`: gravel and snow) in place of NGP's tyre; NGP's soil lateral force (∝ v_lat², on gravel held
at its value at 10 m/s of sideways speed) stays on top (`model::apply`), the carcass dynamics (`brush::step_dynamic`)
are the brush's and keep their state across a change between soil and hard surface. Lab: `loose` example (a probe frame
on soil, NGP's sweep against it).

- Model: the brush's patch (`brush::patch`, combined slip unchanged) with a flat friction (no fall with sliding speed;
  on gravel the shear law below in place of the brush's cubic), plus a berm: from a braking slip of `BERM_FROM` 0.8 (or
  the longitudinal full slide, |sx| = 3 μ_x Fz/Cx, if later) to lock the braking force rises by a smoothstep to `PLOUGH`
  1.3 times the free rolling peak (on gravel `gravel_berm`'s share of the rise, the layer's depth over 5 cm: 1.05 at 9
  mm, 1.09 at 15 mm, 1.18 at 30 mm), against the sliding velocity (with the friction); between the full slide and 0.8 it
  stays at the peak. The braking slip takes the speed floored at 0.5 m/s, so the berm fades out at standstill. No berm
  when driving. On snow (surface class 3) none (`SNOW_PLOUGH` 1.0,
  "Snow's berm on the rally roads" in [Real stage telemetry (WRC, snow)](#real-stage-telemetry-wrc-snow)); on two
  materials at once each has its own rise. The force along the wheel on
  snow builds in two stages
  (`loose::SNOW_HELD_LEVEL`, "Snow's shape along the wheel" in [Real stage telemetry (WRC,
  snow)](#real-stage-telemetry-wrc-snow)).
- Evidence: lateral saturation without a fall to 38° (Coutermarsh & Shoop, SAE 2010-01-0374, Fig. 15); locked over
  ABS decel 1.25 laden / 1.30 light (NHTSA DOT HS 808 875, table), the berm "ahead of a locked tyre" (quoted); the
  locked tyre's side force PLOUGH μ sin α against Coutermarsh's 0.72 sin α over a free rolling 0.55 (1.31 sin α, Fig.
  16); their locked μ_x 0.85 is 1.5 times the lateral max, above PLOUGH.
- Gravel's shape (2026-11-08, `loose::shear`): on NGP's gravel materials (surface class 1, `Gravel_*` ids 1-51 and 153-199, by
  their share in the wheel's two-material blend; the class reaches the model through `ForceInput::surface_classes`,
  read by the host from the wheel's last `blend_tags`, `wheel::layout::surface_classes`) the patch's force is μ Fz (1 -
  exp(-u)) along the theoretical slip, u = |(sx/s0x, sy/s0)|, s0 = tan 6.3°, s0x keeping the brush's Cx/Cy 1.4 at the
  axes' levels: Janosi-Hanamoto's soil shear law with the shear displacement the slip times a fixed length (form via
  Senatore & Sandu, J. Terramech. 48 (2011); Wong's K values not read). α0 from Coutermarsh & Shoop Fig. 15 (fig
  ±0.004): pea stone 6.28° (rms 0.0012 over 1-38°; the brush's cubic 0.0165, the law integrated over a uniform patch
  0.0098), wet gravel 9.7° (0.0015); in K terms, about the half patch times tan α0 (~11 mm at a 0.2 m patch,
  inferred). α0 follows the surface's WaterFactor (`ForceInput::water_factor`; NGP's wet gravel materials carry 1,
  damp 0.25, dry 0: `materials` example, ids 2-51), linear from 1 to 9.7/6.3 times the dry α0
  (`loose::gravel_alpha0_deg`; ours: the form, and Fig. 15's wet gravel is another soil, a silty sand, standing in for
  wet gravel). The dry α0 follows the loose layer's depth (2026-11-09,
  [below](#the-soils-depth-ngps-materials-and-the-surface-across-the-road)): 6.3° is pea stone's and NGP's deeper
  gravel's (25-30 mm). The slope follows the level
  (μ Fz/tan α0: 6.0 /rad at 6.7 kN, NGP 6.6); the level is approached, never peaked (0.995 at 30°, 0.973 wet). Snow (class 3: SnowOnGravel/SnowOnIce 101-103, 117-119, snowwalls), grass (5), rock (4) and
  rough (0) keep the flat brush: packed snow's own α0 is 3.6° (Fig. 8, rms 0.0042), which at NGP's snow level doubles
  NGP's slope (snow-calpha-per-fz 8-12 would miss), while the brush at NGP's slope passes α90 (9.0 in 7-9°).
- Firm gravel (context, 2026-11-09): Hindiyeh & Gerdes 2014 (JDSMC 136 051015, §2; Stanford's P1, RWD, 1724 kg) fit
  Fiala per axle from steady cornering on a gravel lot, μ 0.55, highly variable: C_α/Fz 15.4 front / 19.2 rear per rad,
  full slide at 6.1 / 4.9°, 90 % at 3.3 / 2.6° (an exponential law's α0 ~1.1-1.4°; axle-lumped, so a tyre's own is
  stiffer). Ours at 4 kN, 15 m/s, dry (`gravel-firm-*`, context, the probe's 9 mm): ngp 9.1 per rad, α90 7.5°; brush
  11.2, 8.0° (was 6.6, 14.25°). Gravel's shape spans about 5x between a firm lot and loose pea stone (α0 6.3°); the
  brush follows the layer's depth (α90 8.0° at 9 mm to 14.25° from 25 mm; 2026-11-09, `GRAVEL_DEPTH_ALPHA0_DEG`: shallow
  `Gravel_*` firmer), NGP is 7.5° on every depth. Their drift held β 20° at 8 m/s with 12° of countersteer for 30 s
  within 3-5° (the controller's equilibrium: rear drive 0.46 of the rear's μ Fz, the front near saturation). Velenis,
  Tsiotras & Lu (ECC 2007) is simulation only: its MF (Table I: B 7, C 1.6, D 0.52) is the "Velenis MF" model input of
  `gravel-peak-slip-angle` and `gravel-mu-y30-over-peak`.
- Metz's gravel (context, 2026-11-09; Metz SAE 930765 pp. 69-71, via Allen, Rosenthal & Chrstos SAE 970559 Table 2 and
  eq. 17): an exponential fit Fy/Fz = A (1 - exp(-B α)), B falling with load (`gravel-metz-*`): gravel μ 0.52, α90 12.1°
  at the rated load and 7.5° at half of it, C_α/Fz 5.7 / 9.1 per rad. Weak for a rally tyre: the off-highway rows are a
  Terra Tire 12.5-18 (low-pressure flotation tyre) on undriven, angled wheels, scaled from Schwanghart & Rott's plots
  (ISTVS 1984), the load exponent 0.14 borrowed from a 17.5-25 loader tyre, whose manufacturer's data are the pavement
  row (so no gravel-over-pavement ratio on one tyre). The fit's B = (C (F_ZT/Fz)^m - D)/A (the printed +D/A gives none
  of the table's B; -D/A gives all five). With Croft-White's WRC on a gravel road (~12°, p75 9-11°) a gravel road sits
  at α90 ~8-12°: NGP (7.5°) a little stiff, the brush 8.0-14.25° by the layer's depth (14.25° on every depth before
  2026-11-09), the firm lot (2.6-3.3°) and loose pea stone (14.5-21°) either side. Allen's reading of Christoffersen et
  al. (SAE 950139, towed at 0.2 m/s, Fig. 7): on ploughing soils the free-rolling side force at 90° exceeds the locked
  wheel's (sand 1.41 against 1.0), coastal grass did not plough: context for the berm (`PLOUGH`). The rally-road
  evidence for α90 is Croft-White alone; Metz's flotation tyre and the firm lot bracket it.
- Fit: NGP's free rolling peaks μ_y, μ_x (driving) at each load of the wheel's axis on the unit surface (`fit::loose`),
  linear between, times NGP's grip; the flat brush's peak is μ Fz, so the level needs no solve. On the gravel share the
  level takes `gravel_depth_level` (both axes: 1 to 15 mm, 0.96 at 30 mm), `GRAVEL_LONGITUDINAL` 0.9 along the wheel,
  `GRAVEL_LATERAL` 1.10 across it and `gravel_damp_level` (user decisions 2026-11-09 and 2026-11-11: "Damp gravel at
  the dry level" below, "Gravel's level by axis and by depth"; the 1.10 the user's of 2026-11-12, "Gravel's sideways
  level"). The cornering stiffness is re-solved under the flat friction to NGP's slope (0-2°, 4 kN); Cx = 1.4 Cy as
  the brush's. Gravel's shear law rises to its level over a slip of its own, so both slopes go with the sideways
  level (1.06 of NGP's).
- Snow's berm (2026-11-08): studded snow tyres on normal compacted snow, 20 km/h (Ichihara & Mizoguchi, HRB SR 115,
  Fig. 3, fig ±0.02): 0.36-0.42 at 15-20 % slip, peak 0.42-0.445 at 40-60 %, locked 0.40-0.43, so locked over the 15-20 %
  value 1.02-1.08 and over the peak 0.95-0.97 (snow tyres 0.74-0.95 of the 20 % value); 1.05 is the studded middle.
  In game (Fiesta Rally2 / Escort, map 10, declutched, locked over ABS K 0.15): 50 km/h 1.05 / 1.28 (was 1.17 /
  1.42), 80 km/h 1.09 / 1.07 (was 1.27 / 1.13; ngp 0.98-1.06); Rally2 locked 0.95 g (50; was 1.06), 0.92 g (80;
  was 1.08); ABS,
  threshold and the snow circle (0.554 g) unchanged. The Escort's 50 km/h ABS run is its weakest (0.68 g, best single
  target 0.71). Scorecard: only `snow-car-locked-decel-50` moves (0.952, was 1.059, PASS); every gravel, tarmac, ice and
  ngp row bit-equal. Pace, autopilot to the finish (Fiesta Rally2): track-10_O 385.48 s (was 385.36; ngp 393.53), RSF 111
  (gravel) 287.08 s unchanged. None on 2026-11-13 (`SNOW_PLOUGH` 1.0): the trailer's locked tyre holds 0.93-1.00 of
  its peak, and snow's two stages give SR 115's locked over the 15-20 % value without a berm. 1.05 again the same day
  on the crews' braking towards lock, 1.02 once the speed fall went, none again on 2026-11-14 (those windows are
  brake onsets: "Snow's berm on the rally roads").
- Ours: the smoothstep and its start at 0.8 (no intermediate slips are published; chosen on the trade-off below: a berm
  from the full slide holds the wheels off lock at the Fiesta's full-pedal brake torque), no berm when driving (the data
  are braked; a spinning tyre's sinkage resistance is unmeasured), the berm on gravel linear in the loose layer's depth
  to PLOUGH at 5 cm (`gravel_berm`, 2026-11-11: the data are 5 cm layers, NGP's gravels 9-30 mm; 1.09 at 15 mm, where
  Finland's braking past 50 % slip is 1.07-1.14 of its force at 22-32 %; other soils keep PLOUGH), PLOUGH independent of
  speed (no trend at 40-80 km/h), NGP's soil lateral force kept to 10 m/s of sideways speed on gravel and held there
  (`gravel_soil_share`, 2026-11-11, "Slides on gravel": NGP's lateral ploughing is 3-4 % of the peak at 30° and 15 m/s,
  ~10 % at 25 m/s, out of reach of Coutermarsh's 1-1.5 m/s, and the real cars' whole g does not rise with sideslip).
- Carcass at the limit (`brush::step_dynamic`, both surfaces): sliding at the limit, the deflections take the steady
  force's direction (was: a locked wheel's deflection integrated the sliding velocity weighted by c_x/c_y, so its
  side force at 20° was 0.197 against the steady 0.37; in game it moved RSF 111 by 0.02 s and the gravel locked
  decel by 0.001 g).

Lab, RSF 345 frame (Fiesta Rally2, wheel 1, gravel 17, static 0.847 after the temperature grip, 4 kN, 15 m/s; NGP /
loose-v1; NGP's soil force left out of both):

| Property | Published | NGP | loose-v1 |
| --- | --- | --- | --- |
| μ_y/peak at 5/10/20/30° | pea stone 0.56/0.81/0.96/1.00, wet gravel 0.40/0.64/0.87/0.96 | 0.74/0.98/0.99/0.96 | 0.73/0.98/1.00/1.00 |
| μ_y at 40° over peak | ~1 (no fall to 38°) | 0.913 | 1.000 |
| Peak μ_y, slip angle | 0.54-0.55 (road AT tyre) | 0.829 at 13.75° | 0.829 at 16.5° |
| μ_x at κ 0.05 / driving peak | none | 0.335 / 0.850 (κ 0.24) | 0.504 / 0.850 (κ ~0.3) |
| Braking μ_x over peak at κ 0.3/0.5/0.7/0.9/1 | locked 1.25-1.30 (car) | 0.99/0.95/0.88/0.83/0.82 | 1.00/1.00/1.00/1.15/1.30 |
| Locked μ_y over free rolling peak at 5/10/20/35° | 1.31 sin α: 0.11/0.23/0.45/0.75 | 0.18/0.33/0.46/0.54 | 0.12/0.23/0.46/0.76 |
| Peaks μ_y / μ_x at 2/4/6 kN | | 0.889/0.864, 0.829/0.850, 0.774/0.846 | 0.888/0.882, 0.829/0.850, 0.774/0.846 |

The table is before gravel's shear law (2026-11-08): it gives μ_y/peak 0.55/0.80/0.96/0.995 at 5/10/20/30° and 1 - 5e-4
at 40° (scorecard probe, wheel 0). The 2 kN μ_x is 2 % above NGP's: the fit sweeps at stiffness factor 1, the frame's pressure moves NGP's light-load
longitudinal peak. Snow (map 10, SnowOnGravel_Shallow 101, wheel 1): the same shape, peaks 0.834/0.854 against NGP's
0.844/0.864 (1 % low, the same cause), not tuned.

In game (2026-11-08, Fiesta Rally2, declutched `harness/brake_test.py`, slip targets 0.2-0.7; ngp traces
byte-identical with and without loose-v1; experimental-brush before loose-v1 was NGP's tyre on gravel, within 1 % of
ngp declutched; RSF 111 287.42 s, 112 437.28 s, circle 0.725 g). Trade-off for the berm (local builds, the committed
default marked; "best" is the best single-pedal slip target; wheel slips FL/FR/RL/RR of the full-pedal run above 3
m/s):

| Variant | 50 km/h: full / best g, full ÷ best, ÷ K 0.2 | wheel slips | 100 km/h: full / best g, full ÷ best, ÷ K 0.2 | wheel slips | snow full g | circle g | RSF 111 / 112 s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ngp | 0.628 / 0.732 (K 0.5), 0.86, 1.18 | 1.00 all | 0.771 / 0.847 (K 0.5), 0.91, 1.30 | 0.99 | 0.791 | 0.571 | 290.32 / 441.72 |
| PLOUGH 1.0 (flat) | 0.773 / 0.767 (K 0.7), 1.01, 1.19 | 1.00 all | 0.914 / 0.883 (K 0.7), 1.04, 1.24 | 0.91-0.93 | 0.924 | 0.609 | 286.45 / 435.50 |
| PLOUGH 1.15 from full slide | 0.873 / 0.829, 1.05, 1.34 | 0.93-0.95 | 0.976 / 0.926, 1.05, 1.32 | 0.87/0.62/0.86/0.61 | 1.017 | 0.670 | 286.42 / 434.96 |
| PLOUGH 1.3 from full slide | 0.911 / 0.876, 1.04, 1.40 | 0.70-0.73 | 0.995 / 0.961, 1.04, 1.34 | 0.80/0.49/0.79/0.47 | 1.072 | 0.605 | 286.38 / 435.33 |
| **PLOUGH 1.3 from 0.8** | 0.892 / 0.768, 1.16, 1.37 | 0.93-0.94 | 0.979 / 0.884, 1.11, 1.32 | 0.90/0.81/0.89/0.80 | 1.059 | 0.609 | 286.43 / 435.45 |
| peaks × 0.75, PLOUGH 1.3 from full slide | 0.742 / 0.684, 1.08, 1.42 | 1.00 all | 0.872 / 0.805, 1.08, 1.42 | 0.99 | 0.874 | 0.547 | 288.00 / 441.69 |
| peaks × 0.75, PLOUGH 1.3 from 0.8 | 0.734 / 0.570 (K 0.5), 1.29, 1.40 | 1.00 all | 0.860 / 0.696, 1.24, 1.40 | 1.00 all | 0.866 | no latch | 288.10 / 479.29 |
| peaks × 0.75, flat | 0.554 / 0.570 (K 0.5), 0.97, 1.06 | 1.00 all | 0.696 / 0.695, 1.00, 1.13 | 1.00 all | 0.691 | no latch | 288.11 / 481.93 |

Published: locked 0.47-0.66 g (gravel), 0.31-0.35 g (snow); locked over ABS 1.12-1.59 per car; circle 0.43-0.7 g.

- Default (2026-11-08): PLOUGH 1.3 from 0.8; since 2026-11-11 gravel builds `gravel_berm`'s share of it (1.05-1.1 at
  345's 9-17.5 mm) on 0.9 of NGP's level along the wheel, so the gravel figures of the two tables above are before both
  (not re-run). It keeps the published ratio's 1.3 and is the only NGP-level variant whose full pedal locks the wheels
  (the left/right difference at 100 km/h is the brake equilibrium, 0.80-0.90); against the best single-pedal target it
  gives 1.16 / 1.11, against K 0.2 1.37 / 1.32. From the full slide the berm's force past the peak exceeds the brake
  torque: the wheels settle at slip 0.5-0.8, one side locks, the autopilot steers against the yaw (full lock below 7 m/s
  at 100 km/h), and the deepest target is the best (1.04).
- K 0.2 is not an ABS: the one pedal holds the most-slipping wheel at 0.2 and under-brakes the rest, so NGP, with no
  berm, also scores 1.18 / 1.30 locked over K 0.2. The scorecard's locked-over-ABS rows now take the per-wheel ABS
  at K 0.15 ([A per-wheel ABS in the brake test](#a-per-wheel-abs-in-the-brake-test)); K 0.2 and the best target
  stay as context.
- Level: every NGP-level variant brakes 0.77-1.0 g on gravel and 0.92-1.07 g on snow, against 0.47-0.66 / 0.31-0.35 g:
  NGP's loose peak is already 1.3-1.5 times the published gravel peaks. Peaks × 0.75 (gravel peak ≈ 0.62, inside
  0.54-0.67) with the berm brakes 0.73-0.87 g and locks every wheel, the ratio 1.24-1.29 against the best target; flat
  at 0.75 brakes 0.55-0.70 g, inside the band, with no ploughing. The cost: the circle at 0.547 g or no latch (the
  autopilot never settles on the circle), RSF 111 +0.6 %, RSF 112 +1.4 % (berm from the full slide) to +10 % (berm from
  0.8 or flat: splits 107.7 / 292.0 against 105.9 / 273.8, time lost in the second section; the autopilot is not tuned
  to the grip). The grip level is the user's decision (2026-11-08: NGP's; since 2026-11-11 gravel's is 0.9 of it along
  the wheel and falls to 0.96 of it by 30 mm of depth, "Gravel's level by axis and by depth"; the gravel braking and
  road-tyre rows are lower bounds for a rally tyre, [Car-level targets](#car-level-targets-on-loose-surfaces)).
- Standstill (berm from 0.8, Fiesta Rally2, RSF 345 gravel): no creep, no movement after 1 s. After a stop from 50
  km/h, the peak speed per half second is 0.292/0.015/0.006/0 m/s at full pedal (NGP 0.293/0.014/0.001/0) and
  0.296/0.029/0.003/0 at a 0.35 pedal (NGP 0.296/0.043/0.001). From the full slide it rang to 0.061/0.019.
- Snow (lab, map 10 wheel 1, static 0.852, 4 kN, 15 m/s): μ_y over peak at 5/10/20/30/40° is NGP
  0.800/0.998/0.980/0.955/0.922 and loose-v1 0.721/0.972/1.000/1.000/1.000. Peak μ_y: NGP 0.844 at 11°, loose-v1
  0.834 at 17.5°. Braking over the driving peak at κ -0.5/-0.9/-1: loose-v1 1.000/1.150/1.300, NGP 0.959/0.854/0.844.
  Locked side force over peak at 5/10/20°: loose-v1 0.116/0.231/0.454, NGP 0.152/0.288/0.442.
- Soil↔hard in game (RSF 469/473, tarmac and gravel mixed, soil 0-30 mm, Fiesta Rally2, the autopilot): there are
  9-22 changes per run above 2 m/s, most at road edges or bumps, where Fz jumps. Where Fz is steady (< 20 %), μ steps
  by -0.057 to +0.070 at the change: loose-v1's flat friction against the brush's fall with sliding speed, plus the
  surface's grip. At the changes |ΔF|/Fz stays within the run's spread (p99 0.18 elsewhere). No oscillation: 0-1
  reversals over 0.01 in 40 steps, except in sideways crashes at 10-18 kN, which come from the terrain. Stage times:
  469 eb 274.26 s against ngp 285.09 s. On 473 eb finished in 294.43 s; ngp ended on its roof at 257 m (the autopilot).
- Robustness (2026-11-08, the autopilot to the finish, 5 cars × 5 stages, ngp and eb): Golf II (FWD), 131 Abarth and
  M3 E30 (RWD), Fiesta Rally2 and Celica ST185 (AWD), on RSF 104 and 111 (gravel), track-11_O (snow under NGP 7:
  SnowOnGravel 101-103, probe 2026-11-08), track-10_O (snow) and RSF 389 (snow). 24/25 finish under both. No NaN. Recoveries are alike (track-10_O: eb 6, ngp 5). eb is
  faster everywhere: 1.1-2.3 % on RSF and 1.8-4.3 % on retail. Split on track-10/11_O with `experimental` (NGP's
  tyre, ReRBR's engine), M3 / 131 / Golf: ngp → experimental -3.2/-3.0, -3.6/-3.0, -3.0/-4.1 %, the engine model;
  experimental → eb -0.5/-0.2, +1.9/-0.2, -1.0/-0.2 %, loose-v1. The gap is the engine's, as on tarmac.
- The one DNF is the Golf on RSF 104 under eb, stuck at 4488 m: braking at a 0.8 pedal at full lock (4450 m,
  12 m/s), the fronts creep at 0.4-0.9 m/s (slip 0.93-0.96) and the engine in fourth follows them down to 0 and
  stalls; the autopilot has no restart. ngp and experimental lock both fronts at the same corner and finish
  (282.12 / 277.27 s). The creep is loose-v1's flat friction, not the berm: no fall from the peak to sliding, so a
  brake torque near the peak does not run the wheel into lock (NGP's force falls past its peak; a berm from slip
  0.99 creeps the same and DNFs at the same step). Fixed in the autopilot (2026-11-08): neutral while the braked
  wheels drag the engine under 89 rad/s for 4 steps, plus restarting a stalled engine on the ignition. The Golf now
  finishes RSF 104 under eb in 275.34 s; all 27 ngp sweep runs keep their times, eb moves only on the Golf
  track-10_O (+1.21 s, neutral at a front lock in first) and the Celica RSF 104 (+0.06 s).
- Not adopted (2026-11-08, prototype): a berm built over sliding distance (per-wheel state growing over the patch
  length 2a of sliding past the ramp's start, washing out over 5 cm of rolling). Its steady state s / (s + 3.6(1 - s))
  (0.79 at slip 0.93 against the ramp's 0.72) behaves like the ramp: the Golf on RSF 104 DNFs at the same step (washout
  5 cm, 1 cm, or building only from slip 0.99); Fiesta 345 from 50 km/h, full pedal 0.870-0.889 g against the ramp's
  0.892 g (locked over best 1.13-1.16), no variant locks every wheel; Golf and Celica stage times on RSF 104/111/389
  within 0.05 s. It fixes nothing and adds a state.
- Scorecard (experimental-brush, [Scorecard](#scorecard), 2026-11-08 after gravel's shear law; main 4bb4c042 52/103,
  this 61/103): passes the pea-stone μ_y over max at 2.5/5/10/15° 0.327/0.547/0.798/0.912 (was 0.40/0.68/0.95/1.00),
  the rally ratios at 5/10/20° 0.547/0.798/0.964 (was 0.68/0.95/1.00), α90 14.25° (was 8.5), the slope at 6.7 kN
  6.04 /rad (was 7.37), gravel peak κ 0.58 (was 0.23), circle 0.664 g (was 0.620), locked over ABS K 0.15
  1.53 / 1.34 (was 1.38 / 1.20), locked
  over lateral max 1.458, locked over traction 1.305, gravel over tarmac braking 0.748, the snow rows (unchanged);
  newly misses gravel-peak-slip-angle (11-16°, Croft-White's ~12° saturation, inferred): the curve has no peak, so the
  0-40° argmax is 40°, against the pea-stone curve still rising at 38° (that row and pea-peak-alpha ≥ 15 conflict).
  Still misses locked decel 0.882 / 0.908 g (0.47-0.66), locked side force at 30° (0.33-0.39), μ_y(30°) over peak 0.995
  (rally 0.63-0.85, against the pea stone's ≥ 0.97), snow peak κ, and every absolute gravel and snow level (NGP's).
  Both conflicting rows were split by speed on 2026-11-08 (Gravel at stage speed, below): ngp / eb now pass
  gravel-cw-mu-y30-over-peak 0.956 / 0.973, gravel-cw-alpha90 7.5 (MISS) / 21.0°.
- Gravel's shear law in game (2026-11-08, main 4bb4c042 → this, experimental-brush; ngp unchanged by construction):
  Fiesta Rally2 RSF 345 from 50 km/h declutched, full pedal 0.882 g (was 0.892), wheel slip 0.946 (was 0.943;
  the wheels still do not lock fully, as before); ABS K 0.15 0.576 g (was 0.645; its wheels' mean slip 0.08-0.13:
  below the slower rise's plateau), locked over ABS 1.53 (was 1.38). r40 circle 0.664 g (was 0.620). Standstill after
  the stop, peak speed per half second: full pedal 0.347/0.031/0.008/0 m/s (was 0.345/0.055/0.016/0.006/0.002/0),
  0.35 pedal 0.347/0.031/0.008/0 (was 0.346/0.029/0.008/0); no drift after 1 s either. Soil↔hard RSF 469 / 473
  (Fiesta): 274.59 s (was 274.52); 473 now finishes 274.40 s (main rolled at 22 s, autopilot); wheel-speed reversals (> 0.01 m/s, over 2 m/s) 0.023-0.034 of
  steps on 469 both, 0.022-0.037 on 473 (main 0.05-0.12 in its crash). Stage times, ngp / main eb / this eb (s):

  | Car | RSF 104 | RSF 111 | RSF 389 (snow) | track-11_O (snow) |
  | --- | --- | --- | --- | --- |
  | Fiesta Rally2 | 268.55 / 263.82 / 265.68 | 290.32 / 286.61 / 287.06 | 178.68 / 176.75 / 176.75 | 648.88 / 636.60 / 636.60 |
  | Golf II GTI 16V | 282.12 / DNF / DNF | 302.62 / 297.04 / 298.19 | 187.14 / 183.42 / 183.42 | 681.71 / 652.44 / 652.44 |
  | Celica ST185 | 267.54 / 263.27 / 264.82 | 289.08 / 285.66 / 286.38 | 179.41 / 177.40 / 177.40 | 652.11 / 640.27 / 640.27 |

  On gravel the law costs 0.45-1.85 s (0.2-0.7 %), eb stays 1.0-1.3 % ahead of ngp; snow is byte-for-byte main's. The
  Golf's RSF 104 DNF is the autopilot's (stuck at 4488 m in both, above). These runs used α0 6.28°; 6.3° moves the
  scorecard rows by ≤ 0.002.
- Gravel at stage speed (2026-11-08, `tyre/gravel-speed`): Croft-White's WRC curves (PhD, Cranfield 2006, Figs
  4.29-4.33; rear tyre, static Fz 3 kN, full stage speed, wet loose gravel and dry tarmac), digitised by pixel, the
  scatter folded by sign, percentiles per 2° bin (fig ±0.05, inferred). Gravel, 28-32° over the 10-24° maximum,
  p50/p75/p90: 0.96/1.06/0.97 and 1.05/1.06/1.05 (two runs); 90 % reached at 9-11° (p75) to 15-21° (median). Tarmac by
  the same method: Correvit (Fig. 4.29) 0.76/0.77/0.74 at 28-32°, β sensor (Fig. 4.30) 0.71/0.83/0.82 at 26-28°,
  against the bench data's 0.73-0.90 (tarmac-mu-y30-over-peak; NGP 0.865, the brush 0.833): the method does not
  overstate the fall. The text's "1250 N at 30°" (0.63) is outside the figures' envelope (a few sparse traces). So the
  stage-speed rows (`gravel-cw-*`, at 20 m/s, 4 kN, WaterFactor 1) are 0.93-1.00 and 9-22°, the argmax and Velenis
  rows context. The saturation angle is the first slip angle at 90 % of the maximum (lab `alpha90`, maximum over
  0-40°; figures, of the 10-32° plateau). CW's median rise fits the shear law with α0 8-12° at stage speed, as
  Coutermarsh's wet gravel does (9.7°) at 1-1.5 m/s: the rise shows little speed dependence, so α0 follows the water
  and not the speed. The gravel shape rows are taken at their rig's 1.5 m/s (`gravel-1.5`, `gravel-wet-1.5`). No other
  gravel tyre force against speed was found (two searches; Krueger, Auburn MSc, an ATV tyre on a towed gravel rig, not
  read).
- Not adopted (2026-11-08, `tyre/gravel-speed`): a peak with a fall toward stage speed: CW's digitised p75/p90
  envelope stays flat from 12° to 32°, and his text's 0.63 lies outside it; the shear law passes both ends. Wet α0 on the lateral axis only
  (longitudinal kept dry): wet 345 locked over ABS K 0.15 1.651 against 1.894 both axes (main 1.648); no wet-gravel
  braking data choose between them, both axes keep the law's one K.
- Wet gravel (2026-11-08, `tyre/gravel-speed`, main 8e65298c → wet α0, experimental-brush; dry gravel and snow
  byte-identical, traces compared on RSF 104 for all three cars, ngp identical): scorecard 80/112 (was 76; ngp 37/112),
  the four wet-gravel rows MISS → PASS (0.227/0.404/0.648/0.797 at 2.5/5/10/15°, was 0.327/0.547/0.798/0.912),
  CW rows 0.973 (was 0.995) and 21.0° (was 14.25°). Fiesta Rally2 RSF 345 `--wetness wet` from 50 km/h declutched:
  locked 0.815 g (was 0.820), ABS K 0.15 0.430 g (was 0.497; locked over ABS 1.894, was 1.648), K 0.2 0.388 g
  (was 0.479); r40 circle wet 0.415 g (main: no latch; dry 0.664 both). Standstill after the stop, peak speed per
  half second, wet: full pedal 0.068/0.011/0.003/0 m/s (was 0.112/0.026/0.008/0.003/0), 0.35 pedal
  0.094/0.024/0/0 (was 0.097/0.020/0.010/0.005/0.004/0.011/0.087/0.012). Stage times (s), wet: ngp / main eb / eb; dry eb as main (RSF 111 287.08/286.37/298.19, 389
  176.75/177.40/183.42, track-11_O 636.60/640.27/652.44 for Fiesta/Celica/Golf):

  | Car | RSF 104 wet | RSF 111 wet |
  | --- | --- | --- |
  | Fiesta Rally2 | 326.73 / 323.70 / 326.46 | 358.89 / 352.46 / 354.62 |
  | Celica ST185 | 326.72 / 324.40 / 328.15 | 360.57 / 355.63 / 357.91 |
  | Golf II GTI 16V | 341.95 / 336.43 / 339.42 | 375.50 / 366.33 / 368.72 |

  Wet α0 costs eb 2.2-3.7 s (0.6-1.2 %); eb stays 0.1-1.8 % ahead of ngp on wet, except the Celica on 104 (0.4 % behind).
- Dry, damp, wet gravel in game (2026-11-09, main 6258bd51, no model change; RSF 345 `--wetness`, from 50 km/h
  declutched, `harness/brake_test.py`, raw decel g; "level" = the best threshold run; circle `--circle 1051,-166,40
  --circle-ramp 0.4`, 40000 steps, the car_pace first-hold read and the best 1 s steady hold, |off| < 3 m, before the
  first stop; ngp / eb):

  | Car, wetness | Locked | Level (best K) | ABS K 0.15 | ABS K 0.2 / 0.3 / 0.5 | Locked / ABS 0.15 | Locked wheel slip | Circle first-hold / best steady |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | Rally2 dry | 0.628 / 0.882 | 0.732 (0.5) / 0.754 (0.7) | 0.573 / 0.577 | 0.637 / 0.683 / 0.720; 0.635 / 0.711 / 0.766 | 1.095 / 1.529 | 1.00 / 0.946 | 0.571 / 0.664; 0.706 / 0.692 |
  | Rally2 damp | 0.582 / 0.880 | 0.692 (0.5) / 0.729 (0.7) | 0.553 / 0.523 | 0.602 / 0.636 / 0.679; 0.579 / 0.655 / 0.733 | 1.054 / 1.684 | 1.00 / 0.966 | 0.580 / 0.689; 0.709 / 0.704 |
  | Rally2 wet | 0.494 / 0.815 | 0.601 (0.5) / 0.645 (0.7) | 0.504 / 0.430 | 0.540 / 0.580 / 0.575; 0.496 / 0.565 / 0.625 | 0.980 / 1.894 | 1.00 / 0.992 | late latch / 0.415; 0.743 / 0.632 |
  | Escort dry | 0.612 / 0.763 | 0.653 (0.5) / 0.694 (0.7) | 0.605 / 0.611 | -, 0.717, 0.734; -, 0.725, 0.757 | 1.011 / 1.249 | 1.00 / 0.889 | no latch both (weak, as before) |
  | Escort damp | 0.552 / 0.761 | 0.610 / 0.675 | 0.480 / 0.544 | -, 0.661, 0.692; -, 0.660, 0.731 | 1.150 / 1.399 | 1.00 / 0.934 | |
  | Escort wet | 0.474 / 0.723 | 0.550 / 0.603 | 0.291 / 0.432 | -, 0.337, 0.602; -, 0.583, 0.632 | 1.629 / 1.675 | 1.00 / 0.982 | |

  The Escort ngp wet ABS K 0.15 / 0.3 rows are the rig's: its rears sit at slip 0.33 without cycling. eb's level wet
  over dry 0.855 (ngp 0.82), damp 0.97 (ngp 0.95); the shear law has no peak below lock (95 % of the level at a
  braking slip of 0.20 dry, 0.22 damp, 0.27 wet; s0x 0.081 / 0.092 / 0.125), the force's maximum is the berm at lock;
  ngp peaks at K 0.5 and locked is 0.82 of it.
- Why wet locked over ABS is 1.894 (2026-11-09, before the berm by depth; eb, Rally2; the two factors measured): locked
  / ABS = (locked / level) × (level / ABS K 0.15) = dry 1.170 × 1.307 = 1.529, damp 1.207 × 1.394 = 1.684, wet 1.264 ×
  1.500 = 1.894. (a) The fixed slip target on the slower rise: the ABS wheels hold a mean slip of 0.12-0.14 from free
  rolling at K 0.15, where the law gives 0.84 of the level dry and 0.70 wet (measured ABS over level 0.765 / 0.667, the
  cycling below the steady curve); the same fraction on wet needs K ≈ 0.23 (0.15 × s0x wet / dry), which measures ~1.55
  (K 0.2 1.642, K 0.3 1.443), dry's value. (b) The berm reached in full: the wet wheels lock (slip 0.992 against dry
  0.946: the lower wet force no longer holds them off lock against the full-pedal torque), so the locked run reaches
  PLOUGH's 1.3 (1.26 over the level) where dry stops at 1.17. Neither is a defect of the law; (a) is the test's fixed K,
  (b) the berm's dependence on whether the wheel locks. The published 1.12-1.59 are dry; no wet gravel locked/ABS data
  exist.
- Why the wet circle is 0.63 of dry (eb, Rally2): the first-hold read stops at the first slide, and on wet that slide
  comes at 0.40-0.46 g (launch +12 to +15 s): under the hold's throttle 0.3-0.5 the wheels turn at 1.13-2.0 times the
  car's speed (dry 0.9-1.2 outside short spikes), the rear slip angles pass the fronts' (18-27° against 10-15°), and
  the car spins (both axles past 40° by +14.5 s): power oversteer, the rear axle saturating first under combined slip.
  The same run then holds 0.63 g steady (0.91 of dry's 0.69 by the same read). The wet tyre's cornering slope is 0.65 of dry (tan 6.3° / tan 9.7°) and its driven slip for a given force 1.55
  times dry's, so the autopilot's line holding wanders (off -3 to +4 m in the first hold against ±1 m dry): the 0.63
  is the read's first slide and the autopilot, not the wet lateral level (0.855 of dry). ngp's wet first hold latches
  late; its best steady hold 0.743 is above dry's 0.706 (single runs, the autopilot's wander; weak).
- Moisture against the data (2026-11-09, T57, `research/gravel-moisture`, no model change; sources in [Published
  targets](#published-targets)). The one road measured both ways (Moyer's Iowa gravel, a sprinkled surface) skids locked
  at 1.06-1.18 of dry and sideways at 0.97-0.98: no loss; the reconstruction table agrees (loose gravel wet 0.45-0.75
  against dry 0.40-0.70, basis unknown) and NHTSA's one wet-gravel car stops locked at 0.95 of the dry fleet (weak). The
  loss comes with a saturated, fines-rich road: Team O'Neil's silty-sand hard-pack after 3.3 cm of rain drives at 0.70
  of dry (one site, two days), and road authorities rate gravel slippery when wet only with excess fines or loose
  material on top. Soil data put the moisture optimum in the middle (traction ±7 %, cohesion from suction), so a damp
  bound road can match or pass a dry loose one; nothing measures damp gravel itself, and nothing ties moisture to the
  loose layer's depth (only the fines). Against the game, locked wet over dry from 50 km/h (RSF 345, Fiesta Rally2,
  `gravel-car-wet-over-dry-locked-50`, context: Moyer's 1.06-1.18 against CRREL's 0.70): ngp 0.787 (0.494 / 0.628 g),
  brush 0.922 (0.822 / 0.892 g); damp ngp 0.928, brush 0.968; best threshold wet / damp over dry ngp 0.821 / 0.944,
  brush 0.848 / 0.931 (context). NGP's × 0.925 / × 0.85 fit a saturated silty road (0.70) more than a wetted well-graded
  one (~1.0); both are real gravels, and the data cannot pick one level for "wet". The brush's wet α0 (9.7°) compounds
  the level at the side: by the law, μ_y at 15° wet over dry is 0.81 / 0.78 / 0.74 at 9 / 17.5 / 25 mm (shape 0.95 /
  0.92 / 0.87 × 0.85; inferred), against Moyer's 0.97 at 15° on a sprinkled road; the slower rise rests on Coutermarsh's
  wet gravel (another site and soil) and Croft-White's wet stage (α0 8-12°). Proposal (the user's decision): the
  evidence supports a smaller wet loss on well-graded gravel, damp × 1.0 and wet × 0.95 (Moyer's locked and sideways
  means, NHTSA's 0.95), keeping × 0.85 only if "wet" means a saturated silty road; and, if wet keeps × 0.85, the brush's
  wet α0 could go to dry's. Decided 2026-11-09 ("Damp gravel at the dry level" below): damp at the dry level, wet kept
  at NGP's × 0.85. Two more sources (T58, 2026-11-09): Warner 1983 prints Baker's table first-hand (Ref. 1 p. 210, basis
  still unknown; loose wet ≥ dry) and has no gravel tests of its own. González 2015 sprinkles MgCl-treated roads: wet
  over normal 0.78 well-graded, 0.77 loose on a hard base, 0.60 sealed (fines crust; same section, inferred), and their
  review gives Paige-Green's gravel roads 0.90 wet over dry (different sections). Both keep T57's picture: no loss on
  clean wetted gravel (Moyer), ~0.9 on ordinary gravel roads tested wet (Paige-Green), 0.6-0.8 where water makes a
  slurry of the fines (CRREL, MgCl); damp × 1.0 is unaffected (no damp test; the MgCl humidity loss is the salt's), and
  wet × 0.85 sits inside the 0.76-0.90 of the two gravel-road data sets (× 0.95 would sit above both).
- Damp gravel at the dry level (2026-11-09, T59, `tyre/gravel-damp`, a user decision, experimental-brush only):
  `loose::gravel_damp_level` scales the loose level by 1 + (1/0.925 - 1) times the damp tent (`brush::damp_weight`: 1
  at W 0.25, 0 dry and wet, linear between) times the gravel class's share; grass, rock, snow, tarmac, the tyre's own
  wet slope and the wet α0 unchanged. Materials (`materials` example, every class-1 id: 1-51, 153-155, 177-199): damp
  is the dry static and soil static × 0.9250 (±0.0001, the print's rounding), wet × 0.850 fine, 0.845 medium, 0.8525
  coarse. Evidence: Moyer's sprinkled gravel locked 1.06-1.18 of dry, no damp loss measured, wet roads 0.76-0.90 of dry
  (above). Fiesta Rally2, RSF 345 from 50 km/h declutched, brush, damp at the dry level (was: locked 0.863 g,
  best threshold (K 0.7) 0.714, ABS K 0.15 0.560; dry 0.892 / 0.767 / 0.624): locked 0.897 g, best threshold (K 0.7)
  0.784, ABS K 0.15 0.618; ngp, brush dry and wet, `experimental` damp traces bit-equal. Flat gravel circle
  (map 85 under 17 / 18, tyre 3, r 40, ramp 0.4), kin g damp 0.979 (was 0.888; dry 0.987). Scorecard:
  `gravel-car-damp-over-dry-locked-50` 1.006 (was 0.968), `-best-50` 1.022 (was 0.931; context; the threshold's best K
  is a single run each); no other row moves.
- Not adopted (2026-11-08): the exponential approach on the brush's own stiffness (NGP's slope, u = 3ψ, the brush's
  adhesion/sliding split): pea stone 0.38/0.61/0.85/0.95 at 6.7 kN and 0.98 at 20°, all four pea rows still miss; one
  isotropic s0 on both axes (the soil's K alike, Cx/Cy = μx/μy): locked over ABS K 0.15 1.67 at 50 km/h (band ≤ 1.59),
  1.44 at 80, everything else as adopted.

### Gravel on the pad against measurements (2026-12-18, `tyre-gravel-slip`; no model change)

A force-feedback comparison (`notes/physical-car.md` "Force feedback against the reference") read the physical car's gravel
front force peaking at 3.1° of slip against NGP's 7.1°. That run never used loose-v1: the pad's ground ray missed
(`bench_stage_world`, x = 0 is a mesh edge), so `PadPlane.soil` was 0 and the car ran the hard brush on gravel-class
friction; the ray is nudged 0.3 m now (only the ffb test started on the edge; the other closeness tests were unaffected, their gravel-pad metrics equal before and after). With soil on (Fiesta Rally2, catalogue
tyre, pad-gravel = material 17, 9 mm, ramp 100 km/h, left front, tyre μ_y = Fy/Fz in 1° bins from 1°): 0.36 / 0.52 / 0.65 /
0.73 / 0.80 / 0.84 / 0.87 / 0.89 at 1.5-8.5°, 0.91 plateau at 10-14°, 0.88 at 18°; NGP 0.23 / 0.39 / 0.54 / 0.65 / 0.75 /
0.82 / 0.86 / 0.88 (peak 0.90 at 12°); the experimental brush 0.33 / 0.50 / 0.62 / 0.71 / 0.78 / 0.83 / 0.86 / 0.89.
- Against the data: Hsu's P1 on a loose gravel lot (Stanford PhD 2009 Fig 4.21, ramp steer at 8 m/s, axle level, front
  actual slip, read off the figure: ±0.3 m/s² lateral acceleration, ±1°) reaches 0.30 / 0.68 / 0.89 / 1.0 of its peak
  lateral acceleration at 1.2 / 3.8 / 6.5 / 11° (peak about 0.54 g, the front saturating first); loose-v1 at 9 mm over its
  plateau 0.40 / 0.71 / 0.92 / 1.0 at 1.5 / 3.5 / 6.5 / 12° (inferred). Hsu & Gerdes (IEEE TCST 18:4, 2010, §II-A): on dry
  gravel the curve "does not reach a distinct peak and simply levels off" (cited from experiments, no numbers), as the shear
  law does. The stage-speed 90 % angles stay as in [Gravel at stage speed](#loose-surfaces-loose-v1): firm lot 2.6-3.3°,
  CW's WRC 9-22°, Metz 7.5-12.1°, pea stone 14.5°; the car-level ramp reads 90 % of the plateau at 5-6°
  (the outer wheel's load transfer sharpens it against the 7.8° of the tyre alone at one load).
- Aligning moment: no measured Mz or pneumatic trail on gravel exists in the library (Hsu & Gerdes: the trail falls to 0
  at the full-slide angle, a model; El-Razaz ch. 7: a computed Mz that peaks and falls on soil). loose-v1's Mz is the
  brush's at the loose cornering stiffness (a/3 trail, 0 near 8-10°), Fy the shear law's; the tyre's Mz is 0.75-0.8x the
  experimental brush's at the same slip (the catalogue's patch against NGP's) and its torque peak sits at 5.2° against the
  brush's 4.9°. Nothing measures it, so it stays.

### The soil's depth: NGP's materials and the surface across the road

2026-11-08. NGP's soil materials (lab `materials`, NGP 7.4.778's stage init, dry; damp / wet take μ × 0.925 / 0.845-0.8525,
WaterFactor 0.25 / 1 and SoilDensity +100 / +200; names from `lsp_keys.rs`):

| Ids (dry) | Materials | μs / μk | soil μs / μk | Thickness | SinkFactor | Class |
| --- | --- | --- | --- | --- | --- | --- |
| 17, 21, 49 | Gravel Fine / Medium / Coarse Shallow | 0.900 / 0.895 / 0.8925, μk 0.75 | 0.855 / 0.664 (17) | 9 / 9 / 15 mm | 1.5-2e-7 | 1 |
| 9, 13, 41 | Gravel Fine / Medium / Coarse Deep | 0.885 / 0.880 / 0.8775 | 0.832 / 0.646 (9) | 17.5 / 17.5 / 22.5 mm | 2e-7 | 1 |
| 1, 5, 33 | Gravel Fine / Medium / Coarse Deeper | 0.8725 / 0.8675 / 0.865 | 0.811 / 0.631 (1) | 25 / 25 / 30 mm | 2.5e-7 | 1 |
| 153, 177-199 | `Gravel_Fine_Shallow_Dry_Clone`, `US2_` (fine) and `BR2_` (coarse) Shallow / Deep / Deeper | within 0.015 of the base names | | the base names' (US2 9/17.5/25, BR2 15/22.5/30 mm) | 1.5-2.5e-7 | 1 |
| 133, 141, 149, 161 | Dirt Hard / Medium / Soft, Dirt_Hard clone | 0.84 / 0.80 / 0.76 | | 9 (damp 12, wet 15) / 15 / 20 mm | 2-3e-7 | 4 |
| 56, 97-115 | Rock_Small; Grass Hard / Medium / Soft | 0.795; 0.65 / 0.675 / 0.70 | | 20; 20 / 25 / 30 mm | 3-8e-7 | 4; 5 |
| 101-103, 117-119, 62, 88 | SnowOnGravel / SnowOnIce Shallow / Medium / Deep; Snowwall, its bottom | 0.86-0.84 / 0.91-0.87; 0.87 | | 13 / 20 / 30 mm; 30 mm | 1.5-2e-7 | 3 |
| 129-139 | Rough, VeryRough | 0.65-0.70 | | 30 mm | 2-4e-7 | 0 |

Gravel's level falls 3 % from shallow to deeper and its RollingResistance rises 0.060 / 0.065 / 0.070. Class 1 is
every gravel above (1-51, 153-155, 177-199), so the shear law covers RSF 104's BR2 gravels. In NGP the thickness
already acts: thin layers are sunk through (the hard values), 30 mm layers blend toward the soil friction, and the
soil's lateral force grows with the sink ([Loose surfaces: NGP](#loose-surfaces-ngp-against-published-data)).

Under the path (Fiesta Rally2 autopilot under `ngp`, `.mat` new dry; lab `surface_across` every 2 m at 0, ±1, ±2,
±3 m from the car's path, thickness the blend's, linear in its weight as the probe's `surface:` line shows to 5e-7;
the ±1 m mean is within 0.4 mm of the probe's wheel mean on every stage; RSF 345 its first 10.2 km of 19.5):

| Stage | Under the line (share) | Line mean, p10-p90 | Gravel only ±2 / ±3 m | 100 m means along |
| --- | --- | --- | --- | --- |
| RSF 104 | BR2 Deeper 34 %, Deep 27 %, Coarse Shallow 18 %, BR2 Shallow 13 % | 22.5 mm, 15-29.5 | 23.1-23.4 / 24.4-24.5 mm (gravel 20-23 % of ±3 m, the rest grass 30 mm) | 17.7-28.6 mm |
| RSF 111 | Fine Shallow 86 %, Medium Shallow 14 % | 9.0 mm, 9-9 | 9.0 / 9.8-9.9 mm | 9.0-11.0 mm |
| RSF 345 | Fine Deep 63 %, Fine Shallow 37 % | 14.3 mm, 9-17.5 | 17.8-19.7 / 21.6-22.4 mm (Fine Deeper; gravel 35-47 % of ±3 m) | 9.0-17.5 mm |
| RSF 389 (snow) | SnowOnIce Shallow 100 % | 13 mm | 13 / 13 mm (all materials) | 13 mm |
| track-11_O (snow) | SnowOnGravel Medium 76 %, Shallow 21 % | 18.6 mm, 14.5-20 | 19.5-24.1 / 23.4-28.8 mm (all materials; Snowwall_Bottom 30 mm) | 13.3-21.7 mm |

- Across: the stages make the verge deeper than the line (gravel at ±3 m 2-8 mm deeper on 104/345, 1 mm on 111),
  and RSF 345 changes the depth along the road (Fine Deep and Fine Shallow alternate, 9 against 17.5 mm).
- Passes: nothing changes in a run. NGP's sheet lookup reads the `.mat` cells loaded at the start
  (`stage::layout::material::sample_slot`); the only variant is the entry the wear word picks at the load (new, normal,
  worn; a season draws normal or worn, `rbr_gameplay::weather`). Worn moves the line on 104 22.5 → 19.4 mm (wheel
  tracks ±1 m 17.5 mm, centre 19.5, verge 24), on 111 9.0 → 13.6 mm (deeper), on track-11_O 18.6 → 14.6 mm; 345's
  entries are one map. The direction is each stage author's, not a scraped line.
- Published depth dependence (earlier research, TR-10-11, SAE 2010-01-0374, a 2026-11-08 search): no depth law for the
  shape (α0, initial slope) or the berm on gravel. What exists is the level: pea stone traction 0.58-0.68 "depending
  upon the depth of stone", higher where little stone (Coutermarsh & Shoop, quoted, depth not measured); braking
  0.50 → 0.57 → 0.60 as the ruts deepen 1.9 → 3.4 cm (TR-10-11 Table 3, table); the scraped line 0.68-0.74 against
  the windrow 0.56-0.59 (Fig 13, quoted; ratio 0.80 inferred); deep pea stone over 20 cm rolling resistance 0.16
  (quoted). A rigid wheel in dense sand over a rigid base: drawbar pull at high slip non-monotonic in the layer's
  thickness (J. Terramech. 1994, "Travelling performance of a wheel on a finite thickness ground", abstract only;
  longitudinal, not a tyre). Snow's 0.5 cm of fresh snow halving the initial slope (SAE 2010-01-0374) is snow.
- Decision (2026-11-08): the level and the berm independent of the thickness. Superseded: the shape went by depth on
  2026-11-09 (below), the level and the berm on 2026-11-11 (user; `loose::gravel_depth_level`, 1 to 15 mm and linear to
  0.96 at 30 mm, and `loose::gravel_berm`, linear to PLOUGH at 5 cm; [Real stage
  telemetry](#real-stage-telemetry-wrc-gravel), "Gravel's level by axis and by depth"). Published: a windrow 0.80 of the
  line; NGP's deeper against shallow 0.97.

Gravel's shape by the depth (2026-11-09, `loose::GRAVEL_DEPTH_ALPHA0_DEG`). Evidence for the build-up against the
loose layer (labels as above):

- No source measures C_α/Fz or α90 against a gravel layer's depth. The direction, firmer builds faster: loam bin at
  cone index 150-900 kPa, initial slope B·LFCmax = 2.18 + 0.38 EMOB (significant at 2 %, ~2.3 → 10 /rad), LFCmax no
  significant trend (Gee-Clough & Sommer 1981 via El-Razaz, Leeds PhD 1988, Fig 2.5; quoted, fig ±0.3); McAllister's
  38 field soils the same sign (ibid., quoted); Metz's B gravel 0.19, meadow 0.15, ploughed 0.07 per deg (table);
  pea stone α0 ~6° against loose wet gravel ~11° (Coutermarsh Fig. 15, confounded with moisture and site).
- The layers: TR-10-11's pea stone (Coutermarsh's curve) is 0.64 cm stone on recycled asphalt, its layer depth not
  stated; repeated hard turns built it up to 10 cm (slalom spots 4-9.5 cm), over 20 cm in places; Clegg CBR 4-15 loose
  against 67-188 for the exposed competent layer (p. 18, Table A2; quoted, table). Hindiyeh's lot is "a layer of gravel
  with asphalt underneath", swept bare in places (quoted; α90 2.6-3.3° per axle). Krueger's ATV tyre on 25-50 mm loose
  limestone over a very stiff base: C_α/Fz 4.6 / ~2.8 / 2.4 /rad at 50 / 185 / 320 lbf (Fig 3.32, p. 101, fig ±0.5
  lbf/deg). El-Razaz's Schwanghart (7.50-16 tractor tyre) on gravel: 0.33-0.50 peak at 15-25°, ~3-3.5 /rad (Fig 2.7, fig
  ±0.05). Holloway 1989 (via McIntyre Fig 52): an ATV tyre on clay/gravel still rising at 15° (fig ±0.03). Croft-White,
  Roodt, SATC, McIntyre's clay, CRREL 95-1, ERDC 3-666: no depth or firmness link to the build-up (Roodt: more and
  coarser loose chips on a sealed road give a lower locked μ, level only). Macnabb (ESV 98, ABS on a recently graded
  loose gravel road, silty sand with gravel): braking only, no lateral curve and no layer depth (its depth column is the
  tread's).
- Physical 0.1.12 uses the depth law at calibration load. Away from it, small-slip stiffness follows the
  brush exponents (lateral 0.6, longitudinal 1.2) with the same force limits. Krueger’s ATV endpoints imply
  about 0.65 laterally. The longitudinal exponent is an assumption on gravel. The NGP hook keeps fixed scales.
- Model: dry α0 3.4° at 9 mm, 4.8° at 17.5 mm, 6.3° from 25 mm, linear between, the ends held, on NGP's blended
  `SoilThickness` (`ForceInput::soil_thickness`, scratch `+0x258`, already in the model's input: no new layout), times
  the wet ratio 9.7/6.3 by the WaterFactor. Anchors (ours, the direction from the evidence above): 9 mm α90 8° between
  the firm lot (3°) and Croft-White's stage road (~12°, very wet: ~8° dry by the wet ratio), 17.5 mm 11° that road,
  25 mm pea stone (its layer is deeper than NGP's deepest). Fitted with `force_sweep --soil` on the scorecard's gravel
  probe (4 kN, 15 m/s): α90 / C_α/Fz dry 8.0° / 11.2, 10.25° / 9.1 (15 mm), 11.0° / 8.4, 13.25° / 7.2 (22.5 mm),
  14.25° / 6.6; wet (WaterFactor 1) 12.0° / 7.8, 15.25° / 6.2, 16.75° / 5.8, 19.75° / 4.8, 21.0° / 4.5; ngp 7.5° / 9.1
  on every depth. Caveat: Croft-White's ~12° is a wet road, ~8° dry by our weak wet/dry ratio, so a dry gravel
  road's α90 is 8-12° and the anchors inside that span are ours. A gravel edge blended with grass keeps
  its own thickness (since 0.1.53).
- Depth shares along the driveline (lab `surface_across DATA STAGE driveline`, every 2 m, the blend's weights, `.mat`
  new dry; the driveline gives RSF 345 40/60 % shallow/deep, 14.1 mm against the autopilot line's 37/63 %, 14.3 mm),
  shallow 9-15 / deep 17.5-22.5 / deeper 25-30 mm of the gravel: retail 24 gravel stages (133 km) 33 / 48 / 19 %
  (UK 20-25 mostly deeper, means 19-25 mm; Australia 31-36 deep, 16-18 mm; Japan 51-56 mixed, 17-18 mm; USA 61-66
  shallow, 9-14 mm); RSF 146 installed gravel stages (802 km) 46 / 35 / 19 %, 67 stages mostly shallow, 52 deep, 27
  deeper (10 over half non-gravel). So under the line two thirds of the gravel driven is firmer than pea stone.
- In game (Fiesta Rally2, experimental-brush, single runs): scorecard (gravel, `--jobs 6`) 33/35 PASS both, ngp
  rows bit-equal; flat r40 circle (map 85) under 17 (9 mm) 0.994 g (was 0.955), under 9 (17.5 mm) 0.986 (was 0.978),
  under 1 (25 mm) 0.972 (unchanged); RSF 345 circle 0.667 (was 0.664); locked over ABS K 0.15 on 345 50 / 80 km/h
  1.442 / 1.292 (was 1.529 / 1.340); `gravel-peak-kappa` 0.42 (was 0.58; band 0.4-0.7, the 9 mm probe);
  `gravel-cw-alpha90` 12° (was 21). Brake test from 50 km/h, RSF 111 (9 mm): ABS 0.845 g (was 0.760), locked
  0.955 (was 0.948), locked over ABS 1.130 (was 1.247; band 1.12-1.59); RSF 105 (17.5 mm): ABS 0.677 (was 0.703),
  locked 0.944 (was 0.957), locked over ABS 1.394 (was 1.361; its K 0.3 run 0.64 g, was 0.80, ends on grass 97:
  the approach, not the law, which is at its level by κ 0.3).

Physical path's load scaling, decomposed (0.1.21, `~/rerbr-dev/gravel-grip-0.1.21/`): on the physical car
(`loose::physical`) gravel's shear displacement scales with load (lateral exponent 0.6, longitudinal 1.2, by the
brush laws), anchoring the depth law at the tyre's fz0; Experimental keeps the displacement fixed at every load.
At the pea-stone point (25 mm, 6.7 kN, 1.5 m/s) the scale is 1.115 (fy ratios 0.508/0.760/0.886 at 5/10/15°
against the fixed scale's 0.548/0.798/0.912, analytic to 0.001; levels, pressure, carcass and relaxation swapped
alone give nil), which is the whole of Physical's scorecard miss there. Which the evidence supports splits by
question: the shape at 6.7 kN is Coutermarsh & Shoop's AT road tyre at 1-1.5 m/s, Experimental's fit point; the
small-slip slope's load exponent is measured at about 0.65 on loose limestone (Krueger 2007 Fig 3.32, fig ±0.5,
derived band 0.47-0.81; Metz's fit 0.68), where the fixed scale gives the level's exponent (Physical 0.659,
Experimental 0.878 on the 2-6 kN grid). No rally-tyre gravel lateral curve with a load series or at stage speed
is open; Croft-White's WRC saturation (9-22°) bounds both. Kept: the scaling is the 0.1.12 design, pinned by a
regression test in `loose.rs`; the pea rows keep their bands and Physical's miss on them. The 4 kN deep-gravel
alpha90 gap (17.75° against 14.25°) is the wheel rig's peak inflated by the displacement force at 40°, not the
shear shape (scale 1.0 at fz0 = 4 kN).
- Combined slip on gravel (0.1.21): at 6° and 4 kN the soft catalogue tyre retains 70/39/24/11% of its free
  path-normal turning force at 10/20/30/50% brake slip, about 0 at lock; Experimental within 0.02, NGP
  85/63/44/28%. At a braking force of 57% of the free side force the retention is 0.85 (Physical) and 0.84
  (Experimental) against about 0.86 on Janosi's soft-soil curves (El-Razaz Fig 6.40, fig ±0.07; scorecard row
  `gravel-combined-turn-fx57`): the moderate-slip ellipse shape is the soil shear law's and agrees there.
  Locked, the force lies along the sliding velocity, so the path-normal part vanishes while the wheel-frame
  locked/free ratio stays in Coutermarsh & Shoop's band (0.43 against 0.42-0.70).

## Real stage telemetry (WRC, gravel)

Research (2026-11-08); raw files outside the repository, derived figures per drive in `data/rally-telemetry-gravel.csv`,
`harness/rally_gg.py` (definitions in its docstring).

- Data: WRC+ merged telemetry as RallyDataJunkie republished it (the code MIT, the data with no stated licence; 2022 and
  2023 to the Safari in June since found, item "Braking against slip, 2022-23" below). `df_telemetrymergeddata_SS<n>_<driver>.csv`: 10 Hz (15 % of steps 0.2 s), rows newest first;
  `speed` km/h (integrates to the GPS path within 0.3 %), `accx` lateral +left and `accy` longitudinal
  +deceleration, both read as 0.01 g (inferred), `brk`/`throttle` 0-100, `rpm`, `gear`, `kms` 0.1 km, GPS. Single
  samples reach 10 g (a 3-sample median takes them out). Used: Rally Finland 2021 SS7 Kakaristo-Hassi 1 (18.17 km;
  Yaris WRC ×5, i20 Coupe WRC, Fiesta WRC ×2) and Wales Rally GB 2017 SS10 Gartheiniog 1 (12.61 km; C3, Fiesta, Yaris,
  i20 WRC, 10 drives); cars from the entry lists (memory, not in the data). Monte-Carlo 2018 exists (tarmac/snow);
  no open Rally2/R5 file with acceleration (WRC2's are 6.4 s GPS points).
- Unit checks over 1 s: `accx` against v times the GPS course's rate, slope 0.77-0.85 (Finland) / 0.59-0.75 (Wales),
  r 0.85-0.92: the 0.01 g lateral unit holds within the GPS's smoothing. `-accy` against the speed's rate, slope
  0.49-0.74, and it lags the speed by about 0.5 s: read then as a channel that reads low, so braking was taken from
  the speed. Wrong (2026-11-10, "Straight braking, the level" below): the speed is the wheels', which slow ahead of the
  car, and `-accy` matches the positions' deceleration.
- Figures (medians over the drives, range): 16 longest braking events 0.60 g from the speed (0.41-0.73 Finland,
  0.44-0.90 Wales), 0.54 / 0.53 g from `accy`, peak 0.5 s mean 1.00 / 0.83 g. Lateral 1 s p50 / p90 / p99 0.40 /
  0.89 / 1.25 g Finland (mean 125 km/h), 0.30 / 0.74 / 1.02 g Wales (97 km/h). g-g p95 over 0.5 s means, \|lat\|
  / decel, per 30-60/60-90/90-120/120-150/150+ km/h: Finland 0.96/1.04/1.07/1.14/1.04 and 0.78/1.11/1.10/1.00/0.47;
  Wales 0.90/0.95/0.94/0.90/0.73 and 0.85/0.93/0.89/0.64/0.45. The lateral level is flat with speed from 30 km/h
  (where aero is small) to 150 km/h, so most of it is not downforce; specific force includes road camber and roll.
- ReRBR (`rally_gg.py run`, RSF 524 Hassi, 7.78 km, Finnish gravel; trace columns `glong glat`, the specific force on
  the body axes): i20 Coupe WRC 2020, Fiesta WRC 2019, Fiesta Rally2, ngp / experimental-brush: 346-353 s, mean 80-82
  km/h, top 108-111 (the autopilot's 30 m/s), braking 16 longest 0.40-0.44 g, lateral p50 / p90 / p99 0.23-0.25 /
  0.37-0.40 / 0.43-0.48 g, g-g p95 \|lat\| 0.44-0.51 / 0.40-0.44 / 0.32-0.35 g. These are the autopilot's plan
  (`BRAKING` 4 m/s², `LATERAL` 5 m/s²), equal across cars and physics: the stage runs cannot rank the tyre until a
  driver runs at the limit. Against the telemetry the real WRC drives brake 1.4 times and corner 1.9-2.3 times (p90)
  harder.
- Full throttle on straights (2026-11-10; `harness/rally_wot.py`, the samples and the fit in its docstring; the
  2017-21 World Rally Cars from the WRC's archive: Rally de España 2021, tarmac, 104 drives; Rallye Deutschland 2019,
  tarmac, 140; Rally Finland 2021, gravel, 112). Median level acceleration, g, España / Finland / the game's i20
  Coupe WRC 2020 flat out on pad-tarmac under ngp / experimental: 4th 110-120 km/h 0.384 / 0.334 / 0.457 / 0.492; 5th
  130-140 0.296 / 0.263 / 0.385 / 0.424; 6th 150-160 0.214 / 0.182 / 0.314 / 0.342; 170-180 0.143 / 0.108 / 0.243 /
  0.267; 180-190 0.072 / 0.053 / 0.210 / 0.231; 190-200 0.056 / 0.014 / 0.178 / 0.199 (pad-gravel, experimental, 6th:
  0.323 / 0.244 / 0.212 / 0.098 at 150 / 170 / 180 / 190). The real models agree (tarmac, 4th 110-120: Yaris 0.385,
  Fiesta 0.384, i20 0.384); the game's cars pull 1.2-1.3 times as hard at 115 km/h and 3 times at 185.
  - Fit (1390 kg, Crr 0.015, ρ 1.17): España CdA 1.76 m² (5-95 % 1.69-1.82), wheel power 219 / 224 / 231 / 219 / 196 kW
    at 6500 / 7000 / 7500 / 8000 / 8500 rpm; Deutschland 1.71 (1.67-1.77), 230 / 233 / 229 / 232 / 196; per model
    1.55-1.83. España with 1350 kg, ρ 1.12, Crr 0.010 or only above 130 km/h: CdA 1.72-1.85, power 213-235. Finland (Crr
    0.018, ρ 1.24): 1.56 (1.44-1.69), 205 kW at 7000, its drag not separated from its rolling loss. Five more tarmac
    events by the same fit (CdA m², wheel power at 6500-7500 rpm): Corsica 2019 1.63 (1.51-1.75), 228-232 kW; Catalunya
    2019's tarmac days 1.61 (1.55-1.68), 221-229; Croatia 2021 1.74 (1.62-1.85), 226-228; Ypres 2021 1.66 (1.60-1.73),
    225-227; Monza 2021 1.47 (1.39-1.56), 212-224 (the circuit's straights, less wing).
  - The 2014-16 cars (Deutschland 2016: Polo R, i20, Fiesta RS WRC, 107 drives; no altitude, and without the grade
    term Deutschland 2019 reads 0.044 / 0.024 / 0.026 / 0.013 / 0.003 g low at the speeds below, more time being
    spent uphill: added here; the fit on the raw data, 0.83 m², is not usable). 4th 110-120 / 5th 130-140 / 6th
    150-160 / 160-170 / 170-180 km/h: 0.347 / 0.267 / 0.200 / 0.166 / 0.134 g (Deutschland 2019: 0.408 / 0.307 /
    0.228 / 0.195 / 0.155); the game's Fiesta RS WRC 2014 on pad-tarmac, ngp 0.395 / 0.322 / 0.259 / 0.230 / 0.201,
    experimental 0.442 / 0.354 / 0.283 / 0.251 / 0.221. With the 2019 cars' wheel power × 315 / 380 (the 33 mm
    restrictor's cars; assumed) the 2016 thrust leaves a drag area of 1.16 (at 115 km/h) to 1.34 m² (175); the file's
    is 0.66. At 115 km/h the wheel power reads 191 kW real, 200 ngp, 221 experimental.
  - The game by the same fit: ngp CdA 0.79 m² (the file's `Cd * A` 0.9725 is 0.81 m² in SI: NGP's drag factor is
    0.5 ρ / 1.204), wheel power 225-237 kW; experimental 0.88, 249-258 kW.
  - So the 2017-21 cars' drag area is 2.1 times their files'; their wheel power is 3-7 % under ngp's (the file's
    380 PS less 12 % over 1.05 = 234 kW) and 9-16 % under the experimental engine's whole torque (at 1390 kg; the
    power read scales with the mass): the real loss from the sheet's power to the road is 17-20 %, not the file's
    12. Gears 2-5 hold within 2 % (rpm per km/h, real i20 88.5 / 72.6 / 60.1 /
    50.7 / 44.5, file 88.8 / 71.8 / 58.8 / 49.1 / 41.7), 6th is 5 % tall. Top speed 196-202 km/h in both: the real
    cars against their drag (0.056 g left at 195 km/h, 8350 rpm), the game's on the limiter with 0.2 g in hand.
  - Every file's `Cd * A` / 1.204 is 0.60-1.0 m² whatever its downforce (Golf II GTI 0.68, Escort Cosworth 0.78,
    Fiesta Rally2 0.65 with 3100 N, the WRC 2019 cars 0.81 with 3700 N: downforce over drag 3.8 and 3.6; 2.0 with the
    measured drag). Dominy & Richardson's 2004 model: 0.85 m². No Rally2 / R5 data (WRC2's are 6.4 s GPS points).
- Standing starts (2026-11-10; `rally_wot.py launch`: time to 10 / 25 / 50 / 100 m of path, medians, with the
  drivetrain's speed there, km/h). Tarmac, España 2021 (94 starts): 1.39 / 2.22 / 3.26 / 4.90 s at 55 / 75 / 94 / 118;
  Deutschland 2019 (113): 1.38 / 2.23 / 3.28 s to 50 m. The game's i20 Coupe WRC 2020 on pad-tarmac (the autopilot's
  flat-out start): ngp 1.40 / 2.24 / 3.27 / 4.88 at 56 / 78 / 98 / 121, experimental 1.38 / 2.20 / 3.22 / 4.81. Gravel,
  Finland 2021 (103): 1.66 / 2.63 / 3.76 / 5.47 s at 79 / 83 / 99 / 119 (the wheels at twice the car's speed at 10 m);
  pad-gravel ngp 1.69 / 2.64 / 3.74 / 5.42 at 78 / 74 / 95 / 120, experimental 1.66 / 2.63 / 3.73 / 5.39. As read the
  launch holds on both surfaces within 0.05 s to 50 m; past 50 m the game gains (the drag, above). But the telemetry's
  positions run behind its own channels (0.2 s behind the accelerometer, "Sideslip in corners" below; behind the speed,
  which gives the start, by an unknown part of that), so the real times may be up to 0.25 s shorter, all of it in the
  first 10 m. Free of the positions (scratch: the drivetrain's speed scaled to the road's, the channel reading 0.95 of
  GPS speed at part throttle, the trace's wheels 0.97 / 0.93 of the car's when coasting on tarmac / gravel): tarmac 80 /
  100 / 120 km/h after 2.21 / 3.25 / 4.51 s (España; Deutschland 2.22 / 3.24 / 4.60), ngp 2.33 / 3.28 / 4.46,
  experimental 2.25 / 3.17 / 4.28: holds from 80 km/h, where little slip is left. Off the line the real wheels pass 40
  km/h after 0.8-0.9 s on tarmac (launch control, near the car's own speed), the game's after 0.2-0.3 s (the autopilot's
  start spins them up at once). On gravel both spin up at once (60 km/h after 0.44 s real, 0.3 s game); the real wheels
  pass 80 km/h after 0.72 s, the game's after 1.4-1.5 s (brush 2.4), and 100 / 120 km/h after 3.44 / 4.72 s against 3.72
  / 4.88 ngp, 3.62 / 4.74 experimental, 3.41 / 4.55 brush. From 10 to 50 m, where the positions' lag cancels: Finland
  2.10 s, Estonia 2.15, Sardegna 2.12, Portugal 2.02, Acropolis 2.30, Safari 2.24, Wales 2019 2.24 (79-133 starts each);
  the i20 on the 9 / 17.5 / 25 mm pads: ngp 2.05 / 2.10 / 2.12 (experimental 2.07 at 9 mm), the brush 1.93 / 1.96 /
  1.99, and 2.08 at 17.5 mm with `--tyre-tuning gravel=0.85`: NGP's tyre launches as the real cars do, loose-v1 0.1-0.3
  s sooner. The level does that, not a fall with wheelspin: the drive test's fall (to 0.85 / 0.75 at full spin, a test hook since removed,
  17.5 mm) gives 1.98 / 1.99 s; it acts in the first 10 m (1.53 → 1.62 / 1.69 s), inside the 0.25 s the positions leave
  open there, so the real starts give no verdict on it. The i20's thrust per tick at 45-70 km/h and 22-50 % of spin:
  loose-v1 0.84-0.94 g, 0.69-0.76 at gravel=0.85, ngp 0.86-0.92.
- Throttle lifted in gear (2026-11-10; `rally_wot.py lift`, level deceleration, g, on straights; tarmac, Deutschland
  2019 / España 2021, 533 and 140 windows): 4th 60-80 km/h 0.094 / 0.089 (3900 rpm), 5th 60-80 0.085 / 0.085 (3400),
  5th 80-100 0.105 / 0.132 (4500-4800), 6th 80-100 0.090 / 0.101 (3500-4000), 6th 100-120 - / 0.145 (4700). The
  game's i20 Coupe WRC 2020 lifting from 160 km/h on pad-tarmac, ngp / experimental: 4th 60-80 0.099 / 0.064, 5th
  60-80 0.089 / 0.061, 5th 80-100 0.095 / 0.064, 6th 80-100 0.090 / 0.064, 6th 100-120 0.107 / 0.075. NGP's holds,
  the experimental engine's is 30 % under: with the file's drag (0.013 g at 70 km/h; the telemetry's drag area gives
  0.029, which leaves the real engines and drive lines about 30-50 N·m at 3400-4800 rpm).
- Full-throttle upshifts (2026-11-10; scratch: the accelerometer's samples from 0.2 s before to 0.4 s after the gear
  channel changes, against a line through the levels 0.85-0.25 s before and 0.45-1.05 s after; the deficit over the
  levels' mean is the drive time a shift costs). Deutschland 2019, 2→3 / 3→4 / 4→5 / 5→6 (472-678 shifts each): 0.11 /
  0.07 / 0.06 / 0.05 s (± 0.01-0.02), the dip within 0.1 s of the change, the rpm falling 840-950 from 7600; España 2021
  0.03-0.11 s (± 0.03-0.05). The i20 Coupe WRC 2020 flat out on pad-tarmac (the trace's speed, same windows): ngp 0.02 /
  0.02 / 0.05 / 0.05 s, experimental 0.09 / 0.08 / 0.08 / 0.08 s (0.07 s without drive in both; after it ngp is back at
  once, experimental runs 0.03-0.04 g under its level for 0.25 s). Holds within 0.03 s a shift under experimental; ngp's
  shifts cost 0.05-0.09 s less than the real ones in 2nd and 3rd. The boost's response cannot be read from these files:
  the real pedal takes 0.3-1.6 s from 30 to 90 % (median 0.7 s, corner exits), and a pedal shut for 0.75 s and then
  opened within 0.35 s comes 4 times in 40 drives.
- Tarmac (2026-11-10; `rally_gg.py stats`, España 2021 SS2 / 5 / 9 / 12 / 15 / 17, 35 drives of the 2017-21 cars,
  medians, 10-90 % of the drives in brackets): lateral 1 s p50 / p90 / p99 0.61 / 1.21 / 1.48 g (unit check 0.96, GPS
  p90 1.26); 16 longest braking events 0.72 g from the speed, peak 0.5 s 1.15 (0.97-1.30); g-g p95 per 30-60 / 60-90
  / 90-120 / 120-150 / 150+ km/h: \|lat\| 1.43 / 1.45 / 1.40 / 1.28 / 1.20, decel 0.81 / 1.11 / 1.26 / 1.30 / 1.10.
  The game's i20 Coupe WRC 2020 on pad-tarmac from 155 km/h (`brake_test.py`, threshold at slip 0.15, declutched): ngp
  1.32 g (1.25 / 1.30 / 1.38 through 32 / 64 / 100 km/h), experimental-brush 1.42 (1.33 / 1.37 / 1.47); the Fiesta
  Rally2's flat r40 circle 1.28 / 1.33 g. So on tarmac the game brakes 5-15 % over the real p95 and its flat circle
  is 8-12 % under the real lateral p95 at 30-90 km/h (cambers and cuts in the real one): no case to move the tarmac
  level either way. The real lateral p95 falls with speed (1.45 at 60-90 km/h, 1.28 at 120-150) where the files'
  downforce would raise the limit by about a fifth: the drivers' margin in fast corners or less downforce, not
  separable here. Hard straight braking against the dynamic pressure (0.5 s windows, brake channel 80 % up, 60-160
  km/h; scratch analysis) rises 1.6-2.9e-4 g/Pa on the 2017-21 cars (España, Deutschland 2019), 2.1-3.0e-4 on the
  2016 cars and 2.8-3.4e-4 in the game's i20 threshold runs: it does not tell the generations apart, so it gives no
  downforce figure. Less each one's own drag (1.3e-4 g/Pa at the measured 1.75 m², 0.6e-4 at the file's 0.81) the
  2017-21 slope leaves 0.3-1.6e-4 for downforce and the game's 2.2-2.8e-4; the 2016 cars' 1.1-2.1e-4 (drag area
  1.16-1.34) shows the method's spread.
- Sideslip in corners (2026-11-10; `rally_wot.py sideslip`: the angle between the accelerometer's vector and the GPS
  path's over 2 s windows with 0.6 g up on both laterals, + = nose into the corner, free of the channels' gain;
  medians, a window's quartiles lie 6-9° either side). Timing first: the positions run 0.19-0.20 s behind the
  accelerometer (per driver 0.15-0.26; the shift that lines up the two vectors' sizes, which sideslip does not touch);
  unshifted, a corner's braking-to-power sequence reads as 3-8° more under 100 km/h. Shifted, per 40-60 / 60-80 /
  80-100 / 100-130 / 130-160 / 160-200 km/h: Finland 2021 (gravel, 0.85 g, 8.6k windows) 22 / 15 / 13 / 9 / 7 / 6°;
  España 2021 (tarmac, 0.93-1.18 g, 10.4k) 3.4 / 1.7 / 1.4 / 0.3 / 0.4 / 0.9°; Deutschland 2019 (0.9 g, 3.6k) 2.0 /
  1.8 / 1.3 / -0.4 / -0.5 / -0.6°. The makes sit 2-5° apart (i20 over Fiesta over Yaris on tarmac, i20 over both on
  gravel from 80 km/h): the sensor's place, not known, moves the figure by 3° per metre from the centre of gravity at
  50 km/h and 1 g, 0.7° at 100 km/h. So the level holds to about 3°, and gravel over tarmac per make is 12-17 / 10-14
  / 8-10 / 7-9 / 4-6° from 60-80 km/h up; every driver's gravel median at 80-100 km/h is 10-16°. The rear axle's slip
  angle is the body's plus 0.4-2.3° here (1.3 m from the centre of gravity over the radius): gravel 17 / 14 / 9 / 7°
  at 60-80 to 130-160 km/h with a quarter of the windows over 25 / 21 / 17 / 15°, at and past the peak angles
  (published ~12°, NGP 11-13.5°, loose-v1 17.5°), which pays only on a curve that stays flat past its peak, as both
  models' do (0.96-1.0 at 30°); tarmac 4 / 2.5 / 1° at 60-80 / 80-100 / 100-130 km/h, under the tarmac peaks
  (published 6.5-8.5°, NGP 9.5°, brush 7-8.75°), a rear cornering stiffness of about 17 per rad at 1.18 g (NGP 17.6 at
  4 kN, brush 22.9; within the level's 3°). The cars' whole g against the sideslip (p90 per sideslip bin of the path's
  vector / the accelerometer's, which the estimate's noise pulls opposite ways and blurs across bins; 60-100 km/h):
  Finland rises from 0.97 / 0.92 under 5° to 1.04 / 0.97 at 15-20° and holds 1.06 / 1.00 at 30-40° and 1.05 / 0.90
  past 40° (100-160 km/h: 1.06 / 1.01, then 1.04 / 0.92 and 0.98 / 0.83); España falls from 1.43 / 1.29 under 5° to
  1.29 / 1.17 at 20-30° and 1.15 / 1.07 at 30-40° (0.80 / 0.83 of its best, 67 windows), Deutschland from 1.15 / 1.05
  to 1.12 / 1.00 at 20-30°. So real gravel keeps its grip to 40° (the 30° row of the loose table: NGP's 0.96 and
  loose-v1's 1.0 stand, the quoted 0.63 and the 0.85 do not show), and tarmac loses up to a tenth by 20-30° and a
  fifth by 30-40°: the sets' 0.73-0.83 at 30° rather than NGP's 0.865, as far as 67 windows and the blur go. In the
  game the method reads the true sideslip (heading against velocity) within 3° on six of seven bands' medians (the
  seventh 5° over, 23 windows), and its lag reads 0.000 s: the user's two hand drives of 524 Hassi
  (experimental-brush, 2026-11-09, Fiesta Rally2 and GR Yaris Rally2, 90 and 66 windows at 0.70-0.81 g) give 8-13°
  where the true one is 7-11°. Their true medians, 11 / 8-10 / 8-11 / 7-8° at 60-80 / 80-100 / 100-130 / 130-160 km/h,
  are the real gravel figure from 100 km/h up and two thirds of it below. The autopilot's clean runs of that stage
  keep their sideslip's p99 at 4-5° ([Race autopilot](#race-autopilot)): no measure of this.
- Wheel slip against the wheels' force (2026-11-10; `rally_wot.py slip`, the windows and the force in its docstring; the
  real cars at their fitted drag area, España 1.76, Deutschland 1.71, Finland 1.56 m², the other gravel rallies of 2021
  at 1.6; the game's i20 Coupe WRC 2020 on the pads at the file's 0.81, flat out and then braked at eleven pedal and
  slip levels). The telemetry's `speed` is the drivetrain's, on the accelerometer's clock: at one force the slip holds
  across the speed bands (Deutschland at 1.0 g of braking -2.5 / -3.1 / -2.5 / -2.8 % at 60-80 to 130-160 km/h, where
  0.1 s would add 3 % per g at 100 km/h and half that at 200). Tarmac, median slip in % at 0.6 / 0.8 / 1.0 / 1.2 g of
  braking, then at 0.4 / 0.6 g of drive from 100 km/h up (the range over the speed bands): Deutschland 2019 -0.5..-1.1 /
  -1.3..-2.3 / -2.5..-3.1 / -3.4..-4.3 and +0.9..1.3 / +1.2..1.4; España 2021 -0.9..-2.0 / -1.6..-2.6 / -3.0..-3.5 /
  -4.2..-4.5 and +0.7..1.1 / +0.9..1.3; experimental-brush -1.2..-1.7 / -1.9..-2.8 / - / -4.2 and +0.1..1.0 / +1.6..2.3;
  ngp -3.8..-4.3 / -5.0..-5.3 / -6.7 / -8.6 and +1.1..2.3 / +3.3. On tarmac the brush's slip is the real cars' within
  the method's 1 % (2.6 % per g under 0.5 g) and NGP's tyre slips 2 to 3 times as far for the same force (7.2 % per g).
  Corsica 2019, Catalunya 2019's tarmac days and Croatia 2021 read as the two: -1.0..-4.0 % at 1.0 g of braking,
  -2.5..-3.4 at 1.2 g (Ypres 2021's ratio at no force does not fit, left out). The method's floor: under 0.5 g of
  braking the real slip reads within 0.4 % of none, which no tyre gives, and the ratio at no force rises 0.5 % from 50
  to 115 km/h (the tyres growing, inferred). Past 1.3 g the real cars stay at -3 to -5 %; the brush runs to -8..-10 at
  its limit. Gravel under power (both axles turn together), 0.4 g at 100-130 / 130-160 km/h: Finland +6.2 / +2.6,
  Estonia +5.3 / +2.5, Sardegna +4.1 / +1.5, Acropolis +3.8 / +0.6, Portugal +3.1 / +0.6, Safari +2.5 / +0.6; loose-v1
  on the 9 / 17.5 / 25 mm gravels (pads 17, 9, 1) +2.7 / +1.6, +4.6 / +2.6, +6.4 / +4.4; ngp +5.8 / +4.2, +5.9 / +3.8,
  +7.4 / +6.0. At 0.6 g, 80-100 / 100-130 km/h: the six rallies +5.8..11.0 / +2.9..5.4; loose-v1 +6.0 / +4.4, +7.5 /
  +5.7, +11.3 / +8.6; ngp +8.2..9.6 / +6.9..8.6. loose-v1's depths cover the real rallies under power (its 9 mm the four
  stiffer ones, its 17.5 mm Finland and Estonia; its 25 mm is softer than any of the six); NGP has 1.5 to 2 times the
  real slip from 130 km/h whatever the depth. Gravel braking by force, the six rallies alike: -1.4..-4 % at 0.2 g,
  -9..-12 at 0.4 (Finland -4..-10), -15..-23 at 0.6, -20..-32 at 0.8, -23..-34 at 1.0, the same in the windows whose
  force lies within 5 deg of the car's axis (not a yawed car); loose-v1 9 / 17.5 / 25 mm -2.0 / -2.8 / -3.8 at 0.4 g,
  -3.7 / -6.0 / - at 0.6, -8.7 / - / -13.5 at 0.8; ngp -5 at 0.4, -9.3 at 0.6. Binned the other way (scratch: the median
  force per slip, at 3-6 / 6-10 / 10-15 / 15-22 / 22-32 / 32-50 %): the six 0.24-0.53 / 0.44-0.65 / 0.54-0.68 /
  0.62-0.73 / 0.67-0.78 / 0.72-0.82 g; loose-v1 17.5 mm 0.45 / 0.67 / 1.02 / 0.97 / 0.95 / -, 25 mm 0.37 / - / 0.86 /
  1.02 / 0.93 / -; ngp 0.31 / 0.49 / 0.81 / 0.91-0.96 / 0.95 / -. The two binnings bracket the curve: to 10 % slip the
  real braking force builds as both models' deep gravels do; past it the real cars sit at 20-40 % slip for a force the
  game has by 10-20 %, which is the lower real level ("Straight braking" below) and a deep slip that costs nothing: the
  real force does not fall to lock (0.72-0.89 g past 50 %; the published locked over ABS, 1.25-1.30, agrees), as
  loose-v1 holds it (1.00-1.04 g locked) and NGP does not (its best at 19 %, 13-19 % less locked). Driving bins under
  100 km/h show the real wheels spinning 2 to 3 times as far as the game's (Finland flat out at 80 / 100 km/h 19-23 /
  12-15 % against ngp 10 / 8, experimental 12 / 9, loose-v1 on 9 mm - / 4.4), partly the selection the docstring names.
  Not known: which shafts the channel reads, and the real cars' brake balance. The pad of `pad-gravel` is the shallowest
  gravel (17, 9 mm): its braking slip is a fifth to a half of Finland's at equal force.
- Straight braking, the level (2026-11-10). Saturated (`rally_wot.py slip`, last line: the wheels 22 % or more under the
  car's speed), the tyres' force over the weight, median, at 60-80 / 80-100 / 100-130 / 130-160 km/h: Finland 0.69 /
  0.76 / 0.84 / 0.90, Estonia 0.65 / 0.75 / 0.80 / 0.87, Portugal 0.65 / 0.72 / 0.79 / 0.83, Sardegna 0.67 / 0.72 / 0.79
  / 0.79, Acropolis 0.66 / 0.69 / 0.75 / 0.80, Safari 0.64 / 0.67 / 0.72 / 0.74 (2021, 55-440 windows a cell; three such
  windows in a row, brake 92-100 %, read 0.01-0.07 higher; the accelerometer within 0.05). The i20 on the 17.5 and 25 mm
  pads at 22-50 % slip: 0.89-0.92 at 70-100, 0.95-0.99 at 100-130, 1.01-1.03 at 130-160, loose-v1 and NGP alike
  (loose-v1 takes NGP's level); locked, loose-v1 1.00-1.04 and NGP 0.70-0.89. These runs are on the tyre the boot picks
  for gravel (4, damp); the dry gravel tyre (`--tyre 3`) reads 0.02-0.04 g higher on the 17.5 mm pad. Read so, the
  game's gravel carries 0.11-0.19 g more than Finland's and Estonia's roads (12-26 %) and 0.16-0.31 g more than the
  other four. The bound the other way: with the fronts locked and the rears under-braked a real car reads below its
  tyres' level, and Finland's windows past 50 % mean slip, where all four must be deep, read 0.86 / 0.96 at 100-130 /
  130-160 km/h (60 windows): 4-14 % under loose-v1 and near NGP's locked 0.84-0.89 at 100-130 km/h. So the game's gravel
  level is 5 to 25 % above Finland's by the two readings, more above the other rallies': a weak case, not a
  recommendation (the earlier "no case to lower the level" rested on a peak read from the wheels' speed). Sliding agrees
  in direction: the i20 held past the limit on the 17.5 mm pad's 40 and 65 m circles (`--circle-past`, 70-95 km/h)
  carries a whole g of 0.90-1.00 along its path at 20-30 deg of sideslip and 0.97-1.06 at 30-45 (loose-v1; ngp 0.87-0.98
  and 0.89-1.01), where the real cars' 2 s windows at those angles have medians of 0.80-0.85 (Finland), 0.73-0.82
  (Estonia, Portugal, Sardegna, Acropolis) and 0.64-0.68 (Safari) at 60-100 km/h: a lower bound, a real window at that
  angle need not be saturated. Traction agrees too (scratch: driving windows by slip, 45-70 km/h, where the thrust
  exceeds the grip): at 22-50 % of wheelspin the real force is 0.65-0.66 g in Finland, 0.59-0.63 in Estonia, Portugal
  and Wales 2019, 0.55-0.59 in Sardegna and Acropolis, 0.43-0.48 on the Safari; the i20 0.75-0.87 with loose-v1 (25 to 9
  mm), 0.73-0.79 with NGP. From 15-22 to 50-80 % of spin the real force falls 5-24 % (an upper bound: a wheel flaring
  over a crest reads as spin at a low force), between loose-v1's none and NGP's 18 % at full spin: no verdict on the
  driven fall, and no large one. With `--tyre-tuning gravel=0.85` the i20's braking at 22-50 % slip reads 0.79 / 0.84 /
  0.92 at 70-100 / 100-130 / 130-160 km/h, Finland's and Estonia's within 0.06, and locked stays 0.96-0.99 (0.90: 0.83 /
  0.89 / 0.96): the factor to try on the tuning panel if the level is to be driven. The force gains with speed as the
  game's does (100-130 to 130-160 km/h: the six +0.00..0.07, the game +0.05; 80-100 to 100-130: +0.05..0.08, the game
  +0.06): no sign there that the files' downforce is high. Earlier in this note the game's best braking was set against
  the real p90: p90 less p50 of 1 s windows is 0.2 g, the windows' own noise (the positions' force against the
  accelerometer's, sd 0.2 g), so the p90 flatters the game; the medians, brake channel at 50 % or more (scratch), p50 /
  p90 at 70-100 / 100-130 / 130-160 km/h: Finland 0.72 / 0.90, 0.82 / 1.05, 0.92 / 1.16; Deutschland 0.97 / 1.16, 1.02 /
  1.23, 1.08 / 1.31; España 0.98 / 1.17, 1.05 / 1.25, 1.11 / 1.30, against the i20's best on the pads, gravel ngp 0.93 /
  1.00 / 1.09, loose-v1 0.96 / 1.04 / 1.08, tarmac ngp 1.42 / 1.52 / 1.66, brush 1.42 / 1.53 / 1.66. On tarmac the real
  cars brake at 3 % slip, short of saturation, so the 0.45-0.55 g between their medians and the game's best is no
  verdict. The accelerometer reads as the positions do (p50 within 0.04 g), so `-accy` does not read low: the earlier
  slope of 0.49-0.74 was against the wheels' speed, and the older braking figures taken "from the speed" (16 longest
  events, peak 0.5 s) read the wheels, 15-30 % slower than the car at 0.6-1.0 g on gravel.
- Tarmac sideslip against lateral g (2026-11-10; scratch: `rally_wot.py`'s sideslip windows by the path's lateral g, the
  i20 Coupe WRC 2020 on pad-tarmac circles of 40 to 160 m with the target speed ramping). The real medians sit at 0 to
  +2 deg nose in from 0.6 to 1.4 g in every band (España at 1.0-1.2 g, 60-80 / 80-100 / 100-130 / 130-160 km/h: +1.7 /
  +1.0 / 0.0 / 0.0; Deutschland +0.9 / +0.8 / -0.5 / +1.3), a rise with g not resolved (each window's own spread is 7
  deg, the sensor's place worth 0.6 deg a metre at 115 km/h). The game at the same speeds and g: experimental-brush +1.1
  / +1.5 / +1.8 / +1.9, ngp +2.3 / +2.8 / +3.0 / +3.1 (at 0.6-0.8 g -0.5..+0.8 and +0.2..+1.5). The brush is within a
  degree or two of the real cars, NGP 2 to 3 deg more nose in from 100 km/h: weak, and the same way as the wheel slip
  above (NGP's tarmac tyre softer than the real one, the brush's about right).
- Gravel sideslip against lateral g (2026-11-10; the same windows, medians, the bins 0.35-0.5 and 0.8-0.95 g of the
  path's lateral g; the windows' quartiles lie ± 10° about them and the zero is open by 2°, so only the rise is read).
  The rise from 0.42 to 0.87 g at 80-100 / 100-130 / 130-160 km/h: Finland 6.1 / 4.4 / 6.7°, Estonia 6.6 / 5.6 / 7.0,
  Portugal 3.5 / 7.4 / 7.5, Sardegna 6.4 / 7.7 / 6.8 (median 6.6°; at 130-160 km/h Finland reads -2.0 / +1.6 / +3.2 /
  +5.5 / +8.3 / +9.6° at 0.28 / 0.42 / 0.57 / 0.72 / 0.87 / 1.0 g). The i20 on the pads' 160 m circle (ramp, 92 km/h at
  0.42 g, 134 at 0.87; the trace's sideslip, medians in the same bins): ngp 2.0 → 6.6° on every depth, a rise of 4.6;
  loose-v1 9 mm 1.4 → 5.9 (4.5), 17.5 mm 2.2 → 8.3 (6.1), 25 mm 3.3 → 9.9 (6.6). The real rise is the 17.5 and 25 mm
  pads'; NGP's gravel and the 9 mm pad are a third stiffer than the rallies' median (two of the twelve readings are
  below them). No pad's limit is on this circle: the engine holds every one at 154 km/h and 1.13-1.16 g. A real slide
  set up on purpose adds to the real figure, so this is the loosest reading; with the wheel slip under power (above)
  loose-v1's depths bracket the real roads both ways.
- Wet gravel, the same reading (2026-11-10): Wales Rally GB 2019, wet and muddy throughout by the teams' reports
  (Toyota, Škoda, Hyundai), saturated braking 0.64 / 0.69 / 0.74 / 0.77 at 60-80 / 80-100 / 100-130 / 130-160 km/h; GB
  2018 (mixed) 0.61 / 0.69 / 0.74 / 0.78, GB 2017 0.57 / 0.64 / 0.69 / 0.74. The wet rally reads as the two lower dry
  ones of 2021 (Acropolis, Safari) and 0.88-0.94 of Finland's and the dry six's median at 100-130 km/h: other roads and
  another tyre maker, so a bound only. It leaves room for NGP's wet gravel (0.845-0.8525 of dry) and shows no loss that
  would argue against damp gravel at the dry level.
- Gravel's level by axis and by depth (2026-11-11, user decisions; `loose::GRAVEL_LONGITUDINAL`,
  `loose::gravel_depth_level`, on the gravel share of the soil under loose-v1: grass, rock and snow keep NGP's,
  `--tyre-tuning gravel=F` multiplies on top, and the figures above this item are at NGP's level). Along the wheel 0.9
  of NGP's and sideways NGP's on firm gravel (1.06 of it since the drives of the evening, "Gravel's sideways level"
  below); both fall with the loose layer's depth, 1 to 15 mm and linear to 0.96 at
  30 mm. The 0.9: Finland, the grippiest of the six dry gravel rallies, is the ceiling, on the material of RSF 524 Hassi
  (49, 15 mm, 99 % of its driveline by `surface_across`). With the profiles' aero the i20 Coupe WRC 2020 on pad-49
  brakes at κ 0.3 with 0.99 / 0.90 / 0.84 / 0.79 g over 160-130 / 130-100 / 100-70 / 70-40 km/h, where Finland's cars
  (their saturated tyre force with a drag of 1.74 m²) give 1.02 / 0.92 / 0.78 / under 0.72, and its start's 10 to 50 m
  take 2.05 s (Finland 2.10, the other five 2.02-2.30). The depth: NGP's dry gravel materials' static friction runs from
  0.9000 (9 mm) to 0.8625 (30 mm; `materials`, ids 1-51 and 153-197), 6 % at the car with the deeper layers' slower
  rise, where the rallies' saturated braking is 5 to 14 % under Finland's; 0.96 puts the loosest 9 % under the firm (the
  user's limit is 10 %, to keep the stages near their authors' design). By hand on RSF 524 against the eight World Rally
  Cars of Finland 2021's SS7 (the user, i20; the game's path laid on the GPS path, 11-14 apexes and 10-13 braking zones
  shared; NGP's tyre / 0.85 / 0.9): apex speed over the real median 0.89 / 0.88 / 0.89 (p90 0.96 / 1.01 / 0.96), peak
  deceleration in the shared zones 0.94 / 0.82 / 0.78 g against the real 0.89, recoveries a run 4 / 5 and 4 with neither
  run to the finish ("harder to drive") / 3 and to the finish ("easier, still not as easy as NGP"); a sim driver is
  11-12 % under the crews at the apex and should stay under them on the brakes, and the driven braking does not separate
  0.85 from 0.9, which rests on the pad. Ours, not measured: the split by axis (a real road's ruts and camber are in its
  lateral side, and soil rigs give a tyre's longitudinal peak at or above its lateral), the depth as the road's
  looseness (a stage's materials are its author's) and the fall's size. Wales (2017-19, wet or mixed) is no dry anchor.
- Gravel's berm by depth (2026-11-11; `loose::gravel_berm`: the rise to PLOUGH linear in the loose layer's depth up to
  the published layers' 5 cm, 1.05 at 9 mm, 1.09 at 15 mm, 1.18 at 30 mm). With the whole 1.3 the user's pad run (i20,
  material 49, `harness/pad_drive.py`) had the locked tyres at 1.02 of their load against 0.79-0.85 rolling at 10-80 %
  of slip and the car at 1.00-1.09 g locked from 72 to 45 km/h, where Finland's braking past 50 % of slip is 1.07-1.14
  of its force at 22-32 % (0.72-0.89 g). By depth the autopilot's full pedal from 166 km/h on material 49 gives 0.90 g
  over 100-70 km/h and 0.88 over 70-40 (1.05 / 1.03 with the whole berm) and stops in 115 m (108; κ 0.3 0.85 / 0.80 g
  and 120 m), the 30 mm pad's full pedal 0.89 over 100-70 (0.97). Scorecard: on the probe's 9 mm the lab's two pea-stone
  rows miss, `gravel-locked-over-lat-max` 1.063 (1.45-1.6) and `gravel-locked-over-traction` 1.054 (1.25-1.47), the
  source's stone being deeper; the car's locked over ABS stays in band (1.37 / 1.28 at 50 / 80 km/h, 1.12-1.59).
  Finland's 1.07-1.14 is a 1 s windows' figure, which blends the slips inside a window: level by samples (next item).
- Gravel's braking against slip on seven rallies, and the side force under braking (2026-11-12; scratch: the crews'
  straight braking, brake on, |path lateral| under 0.2 g, over 14 m/s, the slip 1 - speed channel / GPS speed / 0.95
  with the channels 0.2 s behind the GPS; the game's i20 on RSF 524's race line, 29 / 31 finished runs for loose-v1 /
  NGP's tyre, and on material 49's pad at fixed pedals, its four wheels' mean over 0.943; `force_sweep` on the
  scorecard's gravel frame at 15 mm, 20 m/s, 4 / 6 kN). Two readings: 1 s windows (the GPS speed's fall against the
  window's mean slip) and samples (0.1 s, the accelerometer against the slip, both over 0.3 s). The windows blend:
  inside one the crews' slip ranges over 0.26-0.29 at the median (the autopilot's 0.06), so a window sits under the
  curve at its mean slip. Finland by windows 0.70 / 0.75 / 0.81 / 0.86 / 0.94 g at 10-15 / 15-22 / 22-32 / 32-50 / over
  50 % of slip (the last over 22-32 %: 1.11-1.21 on five rallies), by samples 0.78 / 0.84 / 0.89 / 0.92 and 0.92 at
  50-80 %. By samples each rally (Finland, Estonia, Portugal, Sardegna, Acropolis, Safari, Wales 2019) rises to its
  32-50 % bin (10-15 % is 0.79-0.85 of it, 22-32 % 0.95-0.97) and is level to 80 % (50-80 % 0.96-1.08 of it; 50-65 %
  with the pedal over 0.9 1.00-1.05), where tarmac is at 0.90-0.93 of its peak by 32-50 % (Germany 2019, España). Past
  80 % with the pedal held a rally has under 25 samples (the rest have 0.2-0.3 of the pedal and 0.04-0.22 g: a handbrake
  or a stopped channel): no reading of a locked tyre, so the crews neither show nor refute the berm, whose evidence
  stays the published locked stops. The slip's error: 0.014 at 0.9 g and 110 km/h per 0.05 s of the channels' delay
  (0.15-0.25 s by drive, p25-p75) and 0.01 on the coasting level. The game's car on the stage by samples: loose-v1 0.46
  / 0.68 / 0.81 / 0.84 / 0.87 / 0.89 g at 3-6 / 6-10 / 10-15 / 15-22 / 22-32 / 32-50 % and 0.91 locked, Finland's crews
  0.58 / 0.68 / 0.78 / 0.84 / 0.89 / 0.92: within 0.03 g from 6 to 50 % (the first bin's gap is 0.02 of slip, inside the
  error). NGP's tyre 0.35 / 0.55 / 0.73 / 0.86 / 0.95 / 0.97 and 0.79 locked, 0.81 of its peak where no rally falls to
  80 %. By windows the game's car reads on the stage as on the pad (0.6-0.7 g at 7 % of slip, 0.7-0.8 g at 10 %) where
  the crews' windows have 13 and 16 %: the blend, not the road. Left: loose-v1 has 0.91 of its 32-50 % figure at 10-15 %
  of slip where the rallies have 0.79-0.85. Side force: loose-v1's over NGP's at slip angles of 2-12° is 0.92-1.06 at κ
  -0.2, 0.80-0.97 at -0.3, 0.60-0.76 at -0.5, 0.51-0.65 at -0.7 and 0.49-0.61 locked. loose-v1's force lies along the
  sliding velocity (μ sin θ, tan θ = tan α / |κ|; locked 0.83 sin α), NGP's locked tyre's 24-25° off the wheel's heading
  at a slip angle of 12°. At κ -0.5 to -0.7 and 8° loose-v1 keeps 0.20-0.30 of its free-rolling side force, NGP's tyre
  0.37-0.44: the difference of "Braking in a turn" from 0.75 of the pedal.
- Braking against slip, 2022-23 (2026-12-27; `~/rerbr-dev/hunt-analysis/scripts/brake_slip.py`: the samples' method of the
  item above on 16 events, 42-103 drives each, drag 1.75 m², 1430 kg, the pedal over 20 %). Median force over the weight at
  3-6 / 6-10 / 10-15 / 15-22 / 22-32 / 32-50 / 50-65 % of slip: Finland 0.49 / 0.61 / 0.68 / 0.79 / 0.85 / 0.89 / 0.87,
  Estonia 0.50 / 0.71 / 0.72 / 0.78 / 0.83 / 0.88 / 0.91, Portugal 0.45 / 0.56 / 0.64 / 0.71 / 0.78 / 0.82 / 0.82, Sardegna
  0.45 / 0.55 / 0.61 / 0.68 / 0.72 / 0.76 / 0.79, Safari 0.33 / 0.44 / 0.53 / 0.60 / 0.67 / 0.73 / 0.77; Acropolis, New
  Zealand and Mexico between. Studded tyres on Sweden's snow 0.48-0.50 / 0.58-0.61 / 0.66-0.68 / 0.72 / 0.77 / 0.79 / 0.80,
  and 0.76 at 65-80 %. So no peak and no fall to 65 % on gravel or to 80 % on snow; past that there are no samples of a
  locked wheel, and the berm stays neither shown nor refuted. ± 0.05 s of the channels' delay moves a bin by 0.04 at most.
  Physical (0.1.48, the i20, Fiesta Rally2 and C3 on RSF 524, the same binning) reads 0.45 / 0.60 / 0.72 at 3-6 / 6-10 /
  10-15 %: Finland's within 0.04. Its studded wheel on NGP's snow, at 4 kN, holds 0.67 / 0.64 / 0.61 of its load by depth
  (20 % more since 0.1.49)
  where Sweden's cars hold 0.70-0.74 g at 60-100 km/h, downforce included. Walking-speed rigs show a peak on thin or
  hard-packed gravel and a locked wheel under it (Sato, Harned): not a rally tyre at speed, so not taken. Tarmac is not
  read past 6 % of slip: coasting cars scatter by ± 1.0-1.8 % (p16-p84) and up to 8 % (p95).
- Setup's reach on the pad readings (2026-11-12; scratch: the i20's default gravel and tarmac setups with one change at
  a time, 22 changes: roll bars × 0.5 / 2, springs × 0.8 / 1.25, dampers × 0.7 / 1.4, the front brakes' share of the
  pressure ± 8 points, the centre differential's maps zeroed under braking and throughout, the axle differentials'
  torque × 0.1 / 3, tyres at 180 / 260 kPa, front camber × 0.5 / 1.5, rear camber -3°, struts +20 mm, front toe ± 2 mm
  of rod; pad 49 with loose-v1 and with NGP's tyre, the tarmac pad with brush-v1). The level moves little. The 100 m
  circle's limit: -1.4 to +0.9 % on gravel (0.918 g; NGP's tyre -2.6 to +1.0 %), ± 2.3 % on tarmac (1.345 g); the 200 m
  circle's within 0.7 % (NGP's tyre 1.2 %). Straight braking at 0.8 of the pedal: within 0.7 % on gravel and 1.5 % on
  tarmac, but for tarmac's front toe +2 mm (-4.6 %), front camber × 1.5 (-3.8 %) and centre differential open under
  braking (the fronts lock, -31 %; on gravel the front / rear slips go from 0.28 / 0.26 to 0.22 / 0.33 at the same 0.87
  g). The brakes' share alone does nothing while the centre differential locks under braking (the default map is at 1
  from its eighth point of eleven). The balance moves a lot. Braking in the 100 m turn, the largest sideslip at 0.75 /
  0.9 of the pedal: gravel from 0.6 g 24 / 29° by default and 15-45 / 25-36° over the changes; tarmac from 0.9 g 11 /
  21° and 5-43 / 10-37° (the open centre runs straight on, 1.4°); NGP's tyre on gravel 8 / 11° and 7-16 / 9-13°, so at
  0.9 of the pedal the two tyres' ranges do not meet and at 0.75 they touch. Readings of level (grip, braking, the
  crews' g) hold for any setup near the default; readings of balance (the turn under braking, sideslip, the catch) are
  the default setup's.
- `WheelAxisInclination` runs against the camber (2026-11-12; i20, scratch setups; the tyre probe's inclination at rest
  and on the 100 m circle, whose outside wheels, the faster and lower ones, lean out with the roll, 2.3° at 0.9 g on
  gravel): a more negative value stands the wheel up. At rest the fronts stand at -4.9 / -2.9 / -0.9° with 0 / -2.09 /
  -4.19° on gravel and at -6.7 / -4.4 / -2.0° with 0 / -2.01 / -4.02° on tarmac, the rears at -1.1 / +1.2° with -0.73 /
  -3° on gravel. So the defaults stand at -0.9° front, -1.1° rear on gravel and -2.0 / -2.2° on tarmac, the item above's
  "front camber × 0.5" is 2° more camber and its × 1.5 and "rear camber -3°" stand the wheels past upright. The loaded
  outside front at the limit, value × 1 / 0.5 / 0: gravel +1.3 / -0.6 / -2.8° (0.9 g), tarmac -0.2 / -2.2 / -4.3° (1.3
  g). The 100 m circle's limit by the front value × 1 / 0.75 / 0.5 / 0.25 / 0: gravel 0.918 / 0.924 / 0.925 / 0.935 /
  0.935 g (NGP's tyre 0.916 / 0.916 / 0.926 / 0.928 / 0.936), tarmac 1.345 / 1.361 / 1.376 / 1.382 / 1.394 (NGP's tyre
  1.312 / 1.324 / 1.337 / 1.346 / 1.355), no peak inside the range: NGP's inclination scale
  (`tyre::inclination::grip_scale`, 1 % of grip per degree leaning in to 5°, under both tyres and in a straight line too:
  gravel's full-pedal braking +2.1 % at × 0.5) pays for camber past the 2° Michelin gives its tarmac rally tyre
  (`michelin-pressure-2024`), where the tarmac default stands. The launcher's setup page words the value as the camber
  itself (`setup_page/editor.rs`, "Negative leans the wheel's top inward").
- Pedal overlap in a turn (2026-11-12; crews: the telemetry's throttle and brake channels with over 0.5 g of path
  lateral; game: the i20, default setups, the 100 m circle under the pursuit's steering, `--brake-from` with
  `--brake-throttle`, the pedal and the throttle held). Crews overlap: throttle over 20 % in 86 / 70 / 38 % of the
  samples at a light / medium / hard brake in Finland (its p50 55 / 43 / 36 %), Sardegna 74 / 48 / 23 %, España's tarmac
  51 / 19 / 7 %, Ypres 69 / 36 / 17 % (the channel is the driver's: the item below). In the game a held throttle takes
  brake off and no more: on gravel from 0.6 g, 0.9 of the pedal with 0.3 throttle is 0.45 of the pedal alone (0.61
  against 0.58 g, slips 0.12 / 0.10 against 0.11 / 0.09, sideslip 7.0 against 6.4°), and at 0.75 of the pedal the
  largest sideslip is 23.8° alone and 5.3° with 0.3 throttle (NGP's tyre 8.1 and 4.4°). From 0.85 g on gravel: 0.5
  throttle alone runs 2.9 m outside in 3 s; with 0.2 / 0.3 / 0.45 / 0.6 of the pedal on it 0.6 m outside, then 0.4 / 1.1
  / 1.5 m inside, the sideslip staying at 9°; the pedal alone gives 13 / 18 / 29° and a spin (NGP's tyre 12 / 18° and
  spins from 0.45); with both pedals on the two tyres agree within 1°. On tarmac from 1.2 g the pedal alone spins both
  tyres' cars from 0.45; 0.6 of the pedal holds with 0.5 throttle (10°, NGP's tyre 17°) and spins with 0.3. The setup's
  left-foot maps (`LeftFootBrakeThreshold` 0.2 against 0, 24 runs with 0.3 / 0.5 throttle) move the largest sideslip by
  over 2° in one (NGP's tyre on tarmac, 0.45 of the pedal with 0.3 throttle: 8 against 14°). So the pad's brake-in-turn
  figures without throttle (the items above and below) are the lifted driver's case, the least common one in the crews'
  gravel braking.
- Pedal overlap by time, and whose it is (2026-11-12; the telemetry over 40 km/h, overlap: throttle over 20 with the
  brake over 5, a run the samples in a row; the user: three replays at 10 Hz, throttle over 0.2 with the pedal over
  0.05). The throttle channel follows the driver, not the engine's off-pedal opening: under a hard brake (60 up) on
  España's tarmac it reads 0-5 in 89 / 83 / 88 % of Evans's, Rovanperä's and Katsuta's samples and in 27 % of Ogier's in
  the same car (10-40 in 47 %); Evans's and Rovanperä's own share over 20 falls from 35 / 31 % in Finland to 2 / 2 %;
  within 0.3 s of a downshift the overlap is lower than away from one (Finland's hard brake over 0.5 g: 19 against 40
  %); and it rises with the cornering in Finland (hard brake, path lateral under 0.2 / 0.2-0.5 / over 0.5 g: 15 / 19 /
  34 %) and not in España (6 / 6 / 7 %). The brake channel sits at 100 in 60-70 % of the hard samples, so the item
  above's light and medium rows are largely the pedal on its way on or off. By time: Finland 12.1 % of the driving
  (drivers 5.1-18.7), held 0.5 s or more 5.4 % (Fourmaux 0.6, Rovanperä 1.6, Ogier 2.0, Breen 9.4, Evans 9.6, Lappi
  11.7), 1 s or more 2.4 %; Sardegna 10.6 % (6.9-17.8), 3.2 % and 0.9 %; España 6.8 % (1.8-12.2), 1.8 % and 0.4 %; the
  brake is on 29 / 36 / 33 % of the time. The user (experimental-brush, 2026-11-12): i20 Coupe WRC 2020 on RSF 524 3.0
  %, held 0.5 s 0.3 %, the Lancer Evo II there 5.2 % and 0.5 %, the i20 on RSF 476 2.7 % and 0.0 %, the brake on 22 / 30
  / 22 %: the low end of the crews' range. Published: Paddon aims never to have both pedals on (Hyundai i20 WRC,
  Practical Motoring 2016-12); no figures found.
- The experimental profiles' aero (2026-11-11, user decisions: the brush profile, then `experimental`;
  `Profile::EXPERIMENTAL.aero` is `wings+downforce`, `--aero ngp` gives the files' back; the model in
  `rbr_step::car_body::aero_model`, its fit in "The files' downforce against these" below). The i20 on material 49 on
  loose-v1, the files' aero / the profiles': the circles' limit at r 40 / 100 / 200 m 0.86 / 0.95 / 1.11 g at 68 / 112 /
  170 km/h against 0.83 / 0.88 / 0.90 at 67 / 108 / 153 (at NGP's sideways level, the soil force held from 6 m/s; now
  "Gravel's sideways level"), where Finland 2021's p90 of cornering on its cambered road is 1.17 / 1.06 / 0.99 and its
  median best 2 s falls from 1.38 at 60-80 km/h to 1.09 at 160-180; on the files' aero the user's best 2 s on the level
  pad rose from 0.93 to 1.35 over the same speeds. Braking at κ 0.3 over 160-130 / 130-100 / 100-70 / 70-40 km/h 1.01 /
  0.92 / 0.85 / 0.80 against 0.99 / 0.90 / 0.84 / 0.79 g. On pad-tarmac the threshold braking (κ 0.15-0.2) is 1.33-1.40
  g at 40-100 km/h, 1.42 at 100-120 and 1.51 at 140-160, against España 2021's p90 of hard straight braking 1.37 / 1.36
  / 1.43 at 100-120 / 120-140 / 140-160: 4-6 % over the crews' best tenth, the tarmac level stays. Left over: gravel
  braking under 100 km/h 8-10 % above Finland's, and the flat pad's limit under the crews' below 120 km/h (their road's
  camber). Not driven.
- Slides on gravel, loose-v1 against NGP's tyre (2026-11-11; i20 Coupe WRC 2020, material 49). At the same grip
  loose-v1's slides run deeper and longer. The user's Hassi runs, slides past 12 deg of sideslip after a brake
  application: peak median 15-16 deg on NGP's tyre, none past 35; 17-20 on loose-v1, 1-3 a run past 45 without an
  impact, 1.1-1.3 s past 12 deg against 0.8-0.9, the yaw rate going in the same (40-45 deg/s). `handling.py --material
  49`, experimental / experimental-brush: the sine dwell's yaw rate left 1.75 s after the steering 12-19 / 25-34 % at 80
  km/h and 10-36 / 45-52 % at 110; brake in turn at the medium pedal 1 / 3 spins of 3; in the dwell's slide (30-50 deg,
  no pedals) the yaw rate falls 26 / 19 deg/s². The cause is the force along the wheel (`--tyre-probe`): off the
  throttle the axles turn locked, so in a slide the outer wheels run 3-5 % slow and the inner 6-10 % fast, and at 35-45
  deg of slip angle NGP's tyre answers that with 0.07-0.09 of the load on the outer wheels and 0.11-0.21 on the inner,
  loose-v1 with 0.03-0.04 and 0.06-0.13: the sliding velocity's own share, a friction circle's. A test build that leans
  loose-v1's force twice as far along the wheel gives NGP's figures (11-12 % at 80 km/h, 31-35 % at 110; brake in turn
  then spins 3 of 3 at every pedal). Kept: no gravel data gives the direction, the one measured tarmac tyre leans 10-30
  % (Open, `tarmac-combined-a4`), and the crews corner at more sideslip than the user does on either tyre (Finland 2021
  SS7, `rally_wot.py sideslip`, 2 s windows: median 14.8 deg at 80-100 km/h and 7.5 at 100-130, p75 20.8 and 14.9; the
  user 10-12 and 7-9). None measures a real car's yaw damping. Without effect on the slide figures: stiffness 0.7 and
  1.3, response 0.5 and 2, the files' aero; worse: a friction that falls 12-20 % from 20 to 45 deg of slip angle (38-53
  % left at 80 km/h).
- A driver's catch (2026-11-11; `handling.py --only catch --material 49|37`, `--manoeuvre catch,KMH,AMP,REACTION`,
  `autopilot/pad.rs`; i20 Coupe WRC 2020 and Fiesta Rally2, experimental / experimental-brush, 384 runs a surface): the
  sine dwell to the end of its dwell, then a driver who turns the wheels 1 of lock per rad towards where the car is
  going, on the slide he saw 0.2 or 0.4 s before carried forward by that time, at most 3 locks per s, pedals released.
  On gravel (49) no caught run swings to the other side, and he catches the same dwells on both tyres: the i20 to full
  lock at 80 km/h and to 0.55 at 110, the Fiesta to 0.55 and 0.4; the reaction time moves the settling by 0.3-1.6 s and
  no outcome. Peak sideslip at 0.2 s, NGP's tyre / loose-v1: i20 at 110 km/h 16 / 21 deg at 0.4 and 39 / 52 at 0.55
  (settled in 3.3 / 3.8 s, at 53 / 36 km/h), at 80 km/h 38 / 39 at 0.75 and 41 / 52 at full lock; Fiesta at 110 km/h 35
  / 29 at 0.4 (4.0 / 3.1 s), at 80 km/h 33 / 30 at 0.55. Past those the i20 at 110 km/h and 0.75 turns 63 / 100 deg, the
  Fiesta at 80 km/h and 0.75 87 (0 of 3 caught) / 59 (2 of 3). So under a driver the tyres part by car: the i20 slides a
  quarter to a third deeper on loose-v1 at 110 km/h, the Fiesta a tenth to a fifth less. On tarmac (37) the i20 is
  caught at every amplitude on both (peak 43 deg on NGP's tyre at 110 km/h and 0.55, 11 on the brush), and the driver is
  not valid for the Fiesta at 110 km/h: his correction spins it from 0.4 (NGP's tyre) and 0.3 (brush), dwells it
  survives with the steering let go (`--only sine`: 45 and 41 deg at 0.4, the brush no spin at any amplitude). The
  driver's values are ours, by trial on the i20 on gravel: 1.5 of lock per rad swings it at 0.4 s from 110 km/h (7-8
  swings from 0.2), 2 without the lead swings it at 0.2 s, and holding the start heading at the pursuit's 3 of lock per
  rad on the heading seen spins it from the smallest dwell at 110 km/h. Open: a driver who unwinds early enough for
  tarmac.
- NGP's soil lateral force held on gravel (2026-11-11, user decision; `loose::gravel_soil_share`,
  `ForceOutput::soil_lateral`: past a sideways speed of the contact point the force keeps its value there, 6 m/s in this
  item and 10 m/s since the next; snow, and NGP's tyre, keep NGP's). NGP's force grows with v_lat² (0.03 g of the i20 at
  6 m/s, 0.16 g at 14, 0.3 g at 19), so held past the limit on material 49's circles (`--circle-past`, r 65 / 100 / 200
  m, 2 s windows) the car's whole g rose with the sideslip: median 0.87 / 0.95 / 1.00 at 20-30 / 30-40 / 40-60 deg at
  60-100 km/h and 0.95 / 1.01 / 1.06 / 1.07 from 10-20 to 40-60 deg at 100-160. The real cars' does not (Finland, every
  stage; the path's / the accelerometer's p90 from 15 / 30 / 40 deg up): 1.04 / 1.06 / 1.05 and 0.97 / 1.00 / 0.90 at
  60-100 km/h, 1.06 / 1.04 / 0.98 and 1.01 / 0.92 / 0.83 at 100-160, level to 14 m/s of sideways speed and 5-13 % down
  at 18-23, their sliding windows' median 0.80-0.85. Held from 6 m/s: 0.84 / 0.85 / 0.84 and 0.92 / 0.88 / 0.87 / 0.85.
  With it the ramp peak is 0.870 g (0.878), and the slides damp less: the sine dwell's yaw rate left 30-41 % at 80 km/h
  and 61-69 % at 110 (the force grew fastest at the rear axle's sideways speed); brake, lift and power in turn as
  before. The `yaw` aero on top moves the whole g 0.01-0.04 and is left out.
- Gravel's sideways level (2026-11-11; `loose::GRAVEL_LATERAL` 1.06 of NGP's on the gravel share, `GRAVEL_SOIL_SPEED` 10
  m/s; the values ours, both in place of user decisions of the same day, NGP's level and 6 m/s). The user drove the item
  above on RSF 524 ("The user's evening drives by hand") and found the gravel "quite a bit less grippy in the corners".
  The i20 Coupe WRC 2020 on material 49, NGP's tyre / loose-v1 before / now: the ramp steer's peak at 80 km/h 0.905 /
  0.871 / 0.912 g; the circles' limit at r 65 / 100 / 200 m 0.92, 0.93, 0.99 / 0.89, 0.89, 0.89 / 0.92, 0.93, 0.98
  (Finland's p90 on its cambered road 1.17 at 40 m, 1.06, 0.99); the whole g held past the limit, p90 from 15 / 30 / 40
  deg of sideslip at 60-100 km/h, 1.01, 1.02, 1.02 / 0.88, 0.87, 0.86 / 0.94, 0.92, 0.89 and from 15 deg at 100-160 1.07
  / 0.94 / 0.98 (Finland's accelerometers 0.97, 1.00, 0.90 and 1.01). By part: the level alone (hold at 6 m/s) gives the
  ramp 0.908, the circles 0.93 / 0.93 / 0.93 and the slides 0.91, 0.90, 0.87 and 0.94; a hold at 14 m/s 0.99, 0.99, 0.95
  and 1.03, over the real cars'. Straight braking 0.70 g at 0.6 of the pedal (0.68) and 0.89 at full (0.90). Sine dwell,
  yaw rate left 1.75 s after the steering and peak sideslip: at 110 km/h 35 / 60 / 70 % and 22 / 55 / 118 deg at 0.30 /
  0.40 / 0.55 with 0, 0, 3 spins of 3 (before 48 / 60 / 69 %, 26 / 59 / 115 deg, 0, 1, 3; NGP's tyre 35 / 33 / 24 %, 24
  / 39 / 63 deg, 0, 0, 3). The user's 8 gravel spins from the drive's own state, past 45 deg from 1.5 / 0.5 s before: 3
  and 6 (before 5 and 6, NGP's tyre 2 and 4). Scorecard, the 36 gravel rows: 32 PASS before and after, `-car-lateral-g`
  0.916 → 0.956, `-car-lateral-rally2` 0.871 → 0.907 (0.93-1.15), `-peak-mu-y` 0.829 → 0.878, `-lat-slope` 5.880 → 6.233
  (2.8-7), `-peak-kappa` 0.420 → 0.400 (0.4-0.7), `-locked-lat-over-rolling` 0.447 → 0.427 (0.42-0.7),
  `-locked-over-lat-max` 1.063 → 1.003. Not measured: the real cars' whole g from 30 deg above 100 km/h falls (0.92 /
  0.83) where the held force is level. Open: brake in turn at the medium pedal spins 3 of 3 as before (r1/r0 1.80, 87
  deg; NGP's tyre 1.63, 55 deg, 0 of 3). Not driven.
- Gravel's sideways level at 1.10 (2026-11-12, a user decision; `loose::GRAVEL_LATERAL`, was 1.06; i20 Coupe WRC 2020
  and Lancer Evo II GrpA on material 49, before / after). The target: the whole g Finland's crews hold in a slide, 0.97
  g from 15 deg of sideslip at 60-100 km/h and 1.01 at 100-160 (the item above): 0.94 / 0.96 and 0.98 / 1.00; from 30
  and 40 deg 0.92 / 0.92 and 0.89 / 0.90 (theirs 1.00 and 0.90). The ramp steer's peak at 80 km/h 0.912 / 0.942 g
  (Lancer 0.892 / 0.915), the circles' limit at r 65 / 100 / 200 m 0.92, 0.93, 0.97 / 0.94, 0.97, 0.99. Straight
  braking, lift and power in turn as before. Braking in a turn (`brake_turn.py`, 72 runs): 21 / 20 past 45 deg, from
  0.6-0.7 g the largest sideslip at 0.45 / 0.6 / 0.75 of the pedal 8, 11, 28 / 7, 10, 25 deg. Sine dwell: the i20 at 110
  km/h and 0.40 spins 1 of 3 (was 0), the Lancer at 80 km/h and 0.75 2 of 3 (was 3), the rest as before. Scorecard, the
  36 gravel rows: 32 / 31 PASS; `-car-lateral-rally2` 0.907 → 0.942 into its band (0.93-1.15), `-peak-kappa` 0.400 →
  0.390 (0.4-0.7) and `-locked-lat-over-rolling` 0.427 → 0.414 (0.42-0.7) out of theirs: the shear law's longitudinal
  slope follows the lateral one, and a locked tyre's side force does not rise with the rolling one. `-peak-mu-y` 0.878 →
  0.911, `-lat-slope` 6.233 → 6.468. `cargo test -p rbr-tyre` passes. Not driven.
- Cornering against the crews, corner by corner (2026-11-11; `harness/corner_limit.py`, the autopilot's `--speed-zone`;
  i20 Coupe WRC 2020, NGP's tyre / loose-v1 at "Gravel's sideways level"). One reading for both: per corner the peak 0.5
  s mean of the body's lateral g with under 0.3 g along the car (a real car's accelerometer, the trace's `glat`); at the
  limit it is the tyres' share nearly whatever the banking, which the path's lateral g includes. The crews: Finland 2021
  SS7's eight drives laid on RSF 524 (the paths fit at 2.0 m median, 3.4 m p90; 55 corners of the driveline of R 20-250
  m). In the 38 where their median is 0.8 g or more it is 0.92 / 0.97 / 0.97 g taken under 90 / at 90-120 / over 120
  km/h (n 3 / 9 / 26; the path's 1 s lateral 1.04 / 0.98 / 0.98). The car on pad-49's circles of 65 / 100 / 200 m, read
  alike (`corner_limit.py circle`): 0.88 / 0.91 / 1.02 g at 90 / 108 / 158 km/h and 0.91 / 0.93 / 1.03, so 0.96 / 0.94 /
  1.05 and 0.99 / 0.96 / 1.06 of the crews'; loose-v1 at NGP's sideways level 0.86 / 0.87 at 90 / 108 km/h, 0.93 / 0.89.
  On the stage each corner is held at one speed (`--speed-zone`: sqrt(level g x radius), 14 levels from 0.7 to 1.5), and
  its figure is the fastest pass that held it (within 1.5 m of the driveline, under 15 deg of sideslip) where a faster
  one did not: the limit from below, a level's step (5 % of g) under the first pass that lost it; 35 / 29 corners have
  one. In the 12 / 11 of them that turn 30 deg or more and where the crews' median is 0.8 g up the car holds 0.86 g at
  84-85 km/h on either tyre against the crews' 0.97-0.98 at 102-106: 0.88 / 0.92 of theirs corner by corner (p25-p75
  0.79-0.95 / 0.78-0.98), at 0.83 / 0.82 of their slowest speed in the corner. The 16 / 12 shorter kinks read 0.79 g,
  0.82 / 0.78 of theirs, at 0.74 / 0.70 of their slowest speed: the crews straighten them ("The crews' line" below). The
  highest 0.5 s mean of any pass under 45 deg of sideslip, this reading at first, gave 0.94 / 0.95 g in the long
  corners: a car past its limit slides, and its drag reads as the body's lateral. So the sideways level is within 6 % of
  the crews' by the pad's reading and 8-12 % under by the stage's from below, whose quartiles from corner to corner (a
  corner's own banking, crest or dip, the stage's against the road's) leave about 6 % either way on 12 corners: the
  reading tells loose-v1 at NGP's level (7-11 % under on the pad) from now, not 1.06 from 1.00 or 1.10. Not measured:
  the real sensor's place and roll.
- The crews' line (2026-11-12; `corner_limit.py demand` and `run --race`, `--speed-zone` under `--race`; the same car,
  tyres and drives). `demand` drives a path at each crew's own speed by driveline distance and reads it by the same 1 s
  fit: the g the path asks at their speeds over the g they pulled, 1 on their line. The driveline (the plain autopilot's
  path) asks 1.27 (p25-p75 1.16-1.48 over the 46 corners where they pulled 0.8 g up; 1.22 in the 17 turning 30 deg or
  more, 1.43 in the 29 shorter), the [race autopilot](#race-autopilot)'s line (the least bend inside the road's edges
  less 1.4 m; road p50 5.3 m, the line p50 / p90 0.6 / 1.2 m off the driveline) 1.08 (1.03-1.20; 1.07 / 1.08). So the
  crews' line is the least-bend line to 8 % of g, 4 % of speed, and a car on the driveline needs a quarter more grip
  than theirs for their speeds. The corners on that line (`run --race 5,4,0.3`: the plain plan's level and the default's
  steering law on the line; a car that loses the line there rolls or leaves the road, so each of the 49 corners has its
  own run, 10 levels from 0.65 to 1.1, 980 runs; a limit in 28 / 24): in the 14 / 12 that turn 30 deg or more the car
  holds 0.89 / 0.93 g at 88 / 87 km/h against the crews' 0.97 at 111, 0.90 / 0.93 of theirs corner by corner (p25-p75
  0.81-1.02 / 0.79-0.96), at 0.84 / 0.83 of their slowest speed in the corner (0.81-0.87 / 0.81-0.88); in the 7 / 6
  shorter 0.87 / 0.89 g, 0.90 / 0.96 of theirs, at 0.84 / 0.83 of their speed (the driveline's 0.74 / 0.70). The speed's
  16 % under theirs is, by (speed)² = g x radius, the path's 1 s g 15-17 % under theirs (the body's 0.5 s g is 7-10 %
  under: a crew holds its peak for the second, body 0.97 and path 0.98, and the autopilot's pass does not) on a path 16
  % tighter, 8 % of it the line's and the rest the pass's own at its limit. What the passes cannot show: a fast kink at
  the crews' speed (the approach is the plain plan's: the kink at 2972 m is reached at 125 km/h at most for the crews'
  154), the two tyres apart (most corners hold the same level on both, a step of 2.5 % of speed), and loose-v1 past 6062
  m. There both cars leave a left-hander at full throttle 0.7-0.8 m wide of the line (1.54 / 1.58-1.64 m right of the
  driveline, the line at 0.85 m and the road's edge at 2.25 m: the default's law aims the nose at the line, and the car
  travels 4.3 / 5.4 deg outside its nose) into the end of a ridge of the ground 0.25-0.7 m over the road, 0.35 m past
  its edge: NGP's tyre's car loses 3.3 m/s in a step, spins and drives on, loose-v1's 4.1 m/s, and it is thrown up and
  rolls, in each of the 130 runs to a corner past it. The steering law's and the stage's, not the tyre's: over the stage
  at the plan's 0.4-0.5 g the two cars' sideslip is alike (p50 / p90 2.6 / 4.5 and 2.4 / 5.4 deg with the throttle over
  half, 1.7 / 2.5 and 1.3 / 2.3 braking). Not done: a margin under 1.4 m, limit driving along the whole stage (the stage
  time).
- Braking in a turn under a steering driver (2026-11-11; `harness/brake_turn.py`: pad-49's circles of 65 / 100 / 200 m,
  the pedal put on at 0.6 / 0.7 / 0.8 / 0.88 g of lateral and held at 0.3 to 1 while the pursuit steers the circle, 72
  runs a tyre; i20 Coupe WRC 2020, NGP's tyre / loose-v1). Past 45 deg of sideslip: 5 / 21 runs; more than 2 m wide
  without it: 27 / 16. From 0.6-0.7 g the largest sideslip is 7-12 / 8-18 deg at 0.6 of the pedal (0.68-0.71 g), 8-13 /
  19-45 at 0.75 (0.78-0.83 g) and 10-16 / 24-48 at 0.9-1. From 0.8 g up NGP's tyre spins at the middle pedal alone
  (0.45-0.6) and runs 2-11 m wide at more, where loose-v1 turns 38-89 deg. Both keep one friction circle: the first 0.5
  s on the pedal (deceleration / lateral g, 100 m from 0.7 g) 0.68 / 0.59 at 0.6 of the pedal on either, 0.87 / 0.39 and
  0.87 / 0.26 at full, the whole 0.90-0.95 g. The crews (`brake_turn.py real`, Finland 2021, 89 drives): of the 0.5 s
  means braking at 0.7-1.1 g above 60 km/h the lateral's p50 / p75 / p90 is 0.22 / 0.44 / 0.70 g, 14.6 % over 0.6 g and
  6.7 % over 0.8. Over `rally_wot.py sideslip`'s 2 s windows with 0.3 g of path lateral up: braking at 0.5-0.7 g their
  sideslip's p25 / p50 / p75 / p90 is 4 / 14 / 23 / 30 deg and the path's whole g 0.74 / 0.82 (p50 / p90; 0.92 / 1.08
  with 0.6 g of lateral up), at 0.7 g up 5 / 11 / 18 / 27 deg and 0.92 / 1.05 (1.05 / 1.17, 61 of the 3008 windows). The
  pad's runs by the same windows, either tyre: whole g 0.77 / 0.83-0.84 (0.87-0.88 / 0.92-0.93) at 0.5-0.7 g and
  0.88-0.89 / 0.94-0.96 at 0.7 g up, with no window of 0.7 g of braking and 0.6 g of path lateral at once; the estimate
  reads the game's sideslip 4-6 deg over the true one. So the car's whole g, not its stability, keeps it from the crews'
  hardest braking in a turn (their middle reached, their top tenth 9-14 % above, a flat pad against their road), and
  loose-v1's car turns 2-3 times as far as NGP's from 0.75 of the pedal: to the crews' p75-p95 where NGP's stays at
  their p50-p75. From the pedal's onset (2026-11-12, the runs' traces, 0.6-0.7 g before the pedal): at 0.3 s both cars
  yaw over the circle's rate at their speed, 1.2-1.4 / 1.3-1.6 times it; from 0.75 of the pedal NGP's is back at 0.9-1.5
  times by 1-1.5 s and loose-v1's stays at 1.7-2.9 times against the countersteer, a yaw rate that does not fall with
  the speed. The wheels' slip at 0.5 s is alike at 0.75 of the pedal (the least 0.20-0.26 / 0.21-0.41, the most
  0.29-0.64 / 0.29-0.51); at 0.9 loose-v1 holds all four at 0.44-0.71 where NGP's range from 0.24-0.39 to 0.45-0.92. So
  the brakes are not the difference, which leaves the side force and the yaw damping the tyre keeps at a braking slip of
  0.3-0.7 (not read per wheel). Open: which of the two is the real car's (no channel gives the wheels' slip in a turn or
  the steering). loose-v1's side force at those slips is 0.51-0.97 of NGP's, its force along the slip ("Gravel's
  braking against slip on seven rallies").
- Braking in a turn with the throttle shut, the crews against the pads (2026-11-12; the item above's windows with the
  pedals: the brake on over 0.6 of the 2 s, the throttle over 20 in under a tenth of its samples; scratch. The pads:
  `brake_turn.py` on material 49 as above and on pad-37 from 0.8 / 1.0 / 1.15 / 1.25 g, 72 runs a tyre, each by the
  deceleration and lateral g of its first 0.5 s on the pedal, its largest true sideslip to 30 km/h; NGP's tyre / the
  brush). Sideslip p50 / p75 / p90 of the crews' windows, an estimate that spreads ± 7° on tarmac: Finland 2021 at
  0.5-0.7 g of braking and 0.3-0.6 g of lateral 13 / 21 / 27° (n 113), 0.7-0.9 g 10 / 15 / 23° (53), 0.9 g up 8 / 12 /
  16° (23), whole g 0.90 / 1.00 (p50 / p90) at 0.7-0.9; España 2021 at 0.7-0.9 g and 0.6-0.9 g of lateral 3 / 14 / 19°
  (147), 0.9 g up 3 / 9 / 16° (36), Deutschland 2019 -1 / 11 / 17° (34) and Croatia 2021 1 / 11 / 20° (29) at 0.7-0.9, 8
  windows each at 0.9 up; at 0.9 g up and 0.3-0.6 g of lateral 7 / 15 / 24°, 7 / 11 / 17° and 5 / 7 / 16° (131, 52, 34).
  With the throttle held under the brake the crews' sideslip is the same or larger (Finland 0.7-0.9 g: 14 / 27 / 34°),
  the pedals of a wanted slide. The pads, gravel: 0.5-0.7 g and 0.3-0.6 g of lateral 6° (5-12) / 13° (6-18), none past
  45°; 0.7-0.9 g 15° (7-32), 0 of 26 past 45° and 14 over 2 m wide / 42° (8-69), 9 of 22; 0.9 g up 14° (12-37), 0 of 7 /
  56° (37-78), 6 of 7; by the crews' windows 0.7 g up reads 17 / 21 / 26° and 21 / 25 / 28°. Tarmac: 0.7-0.9 g with
  0.6-0.9 g of lateral 3.5° (3-7) / 2° (2-2), none past 45°; 0.9-1.1 g with 0.6-0.9 g 7° (4-28), 0 of 5 / 35° (3-88), 3
  of 7; 1.1 g up with 0.3-0.6 g 9° (4-18), 0 of 17 and 8 wide / 34° (6-59), 2 of 6. So to 0.7 g of braking on gravel and
  0.9 g on tarmac both tyres' cars keep the crews' attitude; above, the real cars stay at 3-10° where NGP's tyre keeps
  7-15° and runs wide and the brush turns 34-56° and spins in a third to nine tenths of the runs: which read as the open
  point of the item above falling on NGP's side. It does not: a pad run holds its pedal to a standstill and locks its
  wheels, the crews' wheels in these windows turn at a slip of 0.02-0.13 (the item below); the user's own drives hold
  under 20 such windows.
- The wheels' slip in those windows (2026-11-12; the crews: the speed channel over the path's speed over a coasting
  0.95, the 2 s mean, as "Gravel's braking against slip on seven rallies" reads it; the pads: the four wheels' mean over
  a coasting 0.943, the first 2 s on the pedal; scratch). The crews braking in a turn with the throttle shut, p10 / p50
  / p90: Finland 2021 at 0.5-0.7 g and 0.3-0.6 g of lateral 0.02 / 0.10 / 0.21, at 0.7-0.9 g 0.05 / 0.12 / 0.23, at 0.9
  g up 0.06 / 0.10 / 0.28; Sardegna 2021 0.01 / 0.11 / 0.27 and 0.08 / 0.13 / 0.23; España 2021 from 0.5 g up -0.03 to
  -0.01 / 0.01-0.04 / 0.05-0.11 in every cell (a slide's cosine reads as slip, 0.06 at 20°: upper bounds). The pads on
  gravel from 0.6-0.7 g, NGP's tyre / loose-v1, the slip and the largest sideslip: at 0.45 of the pedal 0.10 / 0.09 and
  6° / 8°, at 0.6 0.17 / 0.18 and 9° / 11°, at 0.75 0.42 / 0.45 and 10° / 28°, at 0.9 0.69 / 0.71 and 12° / 34° (the
  inside wheels locked from 0.75). All 144 gravel runs by the slip: to 0.25 (0.3-0.6 of the pedal) 5-12° / 6-20° and
  none past 45° on either, at 0.25-0.6 5 of 17 / 6 of 18 past 45°, over 0.6 18° and 0 of 27 / 46° and 15 of 28. Tarmac
  from 0.8-1.0 g: at 0.6 of the pedal 0.19 / 0.04 and 6° / 5°, at 0.75 0.51 / 0.71 and 6° / 15°, at 0.9 0.81 / 0.87 and
  8° / 24° (in the 100 m run from 1.0 g the brush's four wheels lock by 0.75 s). So at the slip the crews brake at
  (under 0.3 on gravel, 0.1 on tarmac) both tyres' cars keep the crews' attitude, and the brush's larger turn is a car
  on locked wheels, which no crew's window holds: the telemetry does not choose between the tyres there. The tyre data
  do. At 30 % of slip the measured force lies along the sliding velocity ("Combined slip against a measured road tyre")
  and a locked tyre on gravel gives 0.72 sin α (Coutermarsh, 0.15 at 12°); at 12° and 3.5 kN the side force over the
  load at 0.5 of slip / locked is loose-v1's 0.31 / 0.18 and the brush's 0.37 / 0.18 against NGP's tyre's 0.46 / 0.33 on
  gravel and 0.75 / 0.57 on tarmac, 1.5-3 times the sliding velocity's share. NGP's car stays pointed on locked wheels
  by a side force no locked tyre has. The brush is not changed. The user's seven drives: 4-18 braking windows a band,
  the wheels' mean slip p50 0.01-0.09, no window past 45° but one.
- Tarmac's cornering by speed (2026-11-12; the crews: the accelerometer's lateral g, 0.5 s means with under 0.3 g along
  the car, over 0.5 g, by the speed channel, 240-20000 samples a band; the game: `handling.py --only ramp --speed`,
  pad-37, i20 Coupe WRC 2020). The crews' p95 at 60-80 / 100-120 / 140-160 / 160-180 km/h: España 2021 1.54 / 1.49 /
  1.45 / 1.42 (p99 1.72 / 1.71 / 1.65 / 1.63), Catalunya 2019 1.48 / 1.44 / 1.37 / 1.36, Corsica 2019 1.42 / 1.38 / 1.34
  / 1.30, Deutschland 2019 1.31 / 1.35 / 1.36 / 1.31, Croatia 2021 1.25 / 1.34 / 1.31 / 1.30: 0.92-1.05 of the 60-80
  band at 140-160, per driver 0.83-1.10 (140-180 over 60-100). The ramp steer's peak at 60 / 90 / 120 / 150 / 175 km/h:
  experimental-brush 1.16 / 1.20 / 1.29 / 1.36 / 1.42 (1.22 times), ngp on the file's aero 1.17 / 1.28 / 1.38 / 1.49 /
  1.58 (1.35 times). A band's quantile is what the crews use, a lower bound of the limit, so the rise is not ruled out,
  but no tarmac rally shows it, and España's 1.5 g at 190 km/h on RSF 476's road is its level at every speed, not its
  downforce. Not changed.
- The brake pedal on tarmac (2026-11-12; `handling.py --only brake`, pad-37, i20 Coupe WRC 2020, experimental-brush; the
  user's replays of the same day). Straight from 80 / 150 km/h: 0.92 / 0.98 g at 0.5 of the pedal, 1.07 / 1.13 at 0.6,
  1.24 / 1.30 at 0.7, 1.32 / 1.46 at 0.8, then the wheels lock: 1.03 / 1.17 at 0.9 and 1.01 / 1.00 at full (gravel,
  material 49: 0.70 g at 0.6, 0.85 at 0.8, 0.89 at full, no fall). The user's pedal where it holds within 0.05 for 0.7 s
  reads the same (RSF 1976965: 0.92 g at 0.5, 1.20 at 0.6, 20 windows), and it reaches 1.00, so neither a curve nor the
  pedal's travel is in the way; the braking events' peak pedal is p50 / p90 0.56 / 0.65 on RSF 476 (max 0.73), 0.55 /
  0.66 on 1976965, 0.63 / 0.75 on RSF 524: the car's best stop lies 0.15-0.25 of the pedal further, 0.1 short of the
  lock.
- Lateral g at the apexes, tarmac and gravel by one reading (2026-11-10; scratch: the path's speed minima, 3 m/s under
  the speed 3 s either side, lateral g = speed × course rate over ± 0.5 s; p50 / p75 / p90 at 60-80 km/h apexes,
  151-2116 apexes each). Tarmac: España 2021 1.26 / 1.39 / 1.49, Catalunya 2019's tarmac days 1.25 / 1.35 / 1.43
  (Michelin then, Pirelli in 2021: the road, not the maker), Corsica 2019 1.12 / 1.29 / 1.40, Monza 2021 0.99 / 1.24 /
  1.37, Deutschland 2019 0.95 / 1.08 / 1.20 (2018 0.94 / 1.07 / 1.18), Croatia 2021 0.86 / 1.03 / 1.20, Ypres 2021 0.89
  / 1.00 / 1.17. Gravel: Portugal 0.82 / 0.96 / 1.07, Finland 0.78 / 0.92 / 1.06, Estonia 0.72 / 0.87 / 0.99, Sardegna
  0.69 / 0.83 / 0.95, Acropolis 0.68 / 0.83 / 0.95, Safari 0.59 / 0.73 / 0.84. The p90 holds to 130 km/h; the lower
  quantiles fall with speed as fewer speed minima are grip's. Finland's median is its sliding windows' whole g
  (0.80-0.85, above). The game's limits at 80 km/h (ramp steer, Fiesta Rally2: tarmac 1.25, gravel 0.92-0.95) sit at
  Spain's median and above the p90 of Deutschland, Croatia and Ypres on tarmac, at Finland's and Portugal's p75 on
  gravel: gravel over tarmac is 0.74-0.76 in the game, 0.62-0.71 for Finland over España and 0.82-0.88 over Deutschland,
  so this reading neither adds to nor takes from the gravel case above. What it does show: rallies on one surface differ
  by ± 12 % (tarmac p90 1.17-1.49, gravel p75 0.73-0.96; Deutschland brakes as España does, "Straight braking" above, so
  not all of it is grip), where the game's materials span 5 % on tarmac (clean, sprinkled, covered) and 4 % on gravel
  (μs 0.865-0.90).
- Wet tarmac against dry, the same road (2026-11-10; scratch: a drive's positions laid on another drive of the same
  road, the path speed at the first drive's apexes, squared for the lateral grip's ratio; under 50 / 50-80 / 80-120 km/h
  apexes). Deutschland 2017's Friday: "changing grip levels during the morning stages and heavy rain in the afternoon",
  the morning part dry and part damp, the afternoon "very wet and very muddy" (Toyota's release, read; full wets in the
  afternoon by wrc.com's report, quoted by a search, not read). The winners' times: Mittelmosel 13:00.3 → 13:31.5,
  Grafschaft 10:50.3 → 11:15.4, Wadern-Weiskirchen 5:12.2 → 5:54.9 (Wikipedia). Same drivers, afternoon over morning:
  Mittelmosel 0.96 / 0.86 / 0.90 (6 drivers, 139 apexes), Grafschaft 0.89 / 0.85 / 0.91 (4, 81); the path's braking p50
  0.94 and 0.98 of the morning's. Against the mostly dry 2018 afternoon pass of Mittelmosel, same drivers (3): 0.87 /
  0.86 / 0.85, braking 0.87; the 2017 morning against 2018 0.95. Second passes of dry stages (2018, 2019, 16 pairs):
  0.94-1.15, median 1.03. So wet-weather tyres on a wet and muddy road hold 0.8-0.9 of the dry road's cornering grip to
  120 km/h, with little fall across the apex speeds: NGP's wet tyre on its wet tarmac (0.85 of the dry tyre on dry,
  flat) and the brush's (0.85 / 0.82 at 50 / 100 km/h by its formulas) are inside. Wadern-Weiskirchen's third pass,
  soaked with mud dragged on: 0.76 / 0.46 / 0.48 of the morning's and braking 0.84; the game's wet has no such state.
  Cross-year pairs of different drivers scatter 5-10 % and were not used.
- The same pairs by apex speed, apexes cornered hard (2026-11-11; scratch: as above per apex of 30-190 km/h, those with
  0.8 g or more on the first pass's accelerometer; medians of the grip ratio). The wet afternoon over its morning
  (Mittelmosel, Grafschaft): 0.877 at 50-90 km/h apexes (58; 62 km/h on the wet pass) and 0.877 at 90-130 (17; 101
  km/h), no fall (bootstrap 0.87-1.08 of the slower apexes'), or 0.95 with a dry second pass's gain in fast corners
  taken off (2018 and 2019, 11 pairs, 571 and 217 apexes: 1.003 → 1.052). Over other years' dry passes of Mittelmosel
  by the same drivers (2018 twice, 2019; cars one and two years newer): 0.795 (60) → 0.732 (25), 0.92 (0.78-1.06).
  Without the 0.8 g cut the ratio rises with speed (0.86 / 0.84 / 0.90 / 0.97 at 50-70 / 70-90 / 90-110 / 110-130
  km/h, 294 apexes): the fast apexes of a first pass are not at the limit. So the stage puts the wet grip's fall from
  62 to 101 km/h between none and 8 %; the drums' curves give 1.5 % on a 0.2 mm film and 8 % on the game's 0.7 mm,
  and the brush takes 4 %.
- The game's wet tarmac at the car (2026-11-11; `handling.py --only ramp --speed 60|110|150`, i20 Coupe WRC 2020,
  pad-39 (Tarmac_Fine_Clean_Wet) with `--tyre 2 --wetness wet` over pad-37 dry, peak g, at 60 / 110 / 150 km/h): NGP's
  tyre 0.978 / 1.146 = 0.85, 1.044 / 1.272 = 0.82, 1.097 / 1.334 = 0.82; the brush 0.981 / 1.160 = 0.85, 1.020 / 1.264
  = 0.81, 1.062 / 1.363 = 0.78, its thin film at half the 0.7 mm curve's loss (the user, 2026-11-11: raised as "more
  realistic for actual modern rally", then set in the middle of the stage's reading; at 110 km/h it held 0.968 /
  1.264 = 0.77 on the 0.7 mm curve and 1.052 / 1.264 = 0.83 on the 0.2 mm one). A dry-weather tyre on a wet road took
  the same loss until 2026-12-13 (the next items).
- Full wets against the others in the same rain (2026-12-13; scratch: as "Wet tarmac against dry, the same road", the
  reference the median over 2019's dry passes at the same apexes, 13 drives a road, apexes cornered at 0.8 g up dry;
  `rally_wot.py fetch 2018|2019 Espa`). Rally de España 2018's Saturday morning, heavy rain on Querol 1 and El
  Montmell 1: Toyota's three crews on full wets (Toyota's release, read), Ogier on none (quoted), Al Qassimi on soft
  slicks (quoted), Mikkelsen crossed (stage-end comment, quoted; left out); what Loeb, Sordo, Evans and Suninen fitted
  is not stated, only that the full wets were Toyota's call. Grip against the dry reference at 49 / 69 / 98 / 138 km/h
  on the wet pass (29 / 85 / 55 / 5 apexes): full wets (Latvala on both roads, Lappi) 0.91 / 0.89 / 0.87 / 0.92; the
  others (Loeb, Ogier, Suninen, Evans, Sordo) 0.85 / 0.87 / 0.80 / 0.78; the full wets over the others at the same
  apex 1.05 (1.00-1.08) / 1.01 (0.99-1.03) / 1.10 (1.07-1.12) / 1.19 (0.92-1.20) (medians, 5-95 % bootstrap over
  apexes). 2019's drives against their own reference read 0.97-1.04. So the full wet holds its grip to 140 km/h and
  the other tyres lose 10 % from 69 to 138 km/h (0.0054 per m/s); under 80 km/h the two are within 5 %. Weak: one
  morning; the second group's tyres partly unknown; the reference cars a year newer (cancels in the same-apex ratio);
  Al Qassimi, off the limit, falls 0.79 → 0.47 with speed, so part of a fall is the driver's; the archive numbers
  some crews' 2018 files one stage off (told apart by their positions), which leaves Querol 1 three drives; Tänak's El
  Montmell 1 (wheel change) left out. The afternoon (rain and mud, tyres mixed and mostly unstated): Querol 2
  0.80-0.91, El Montmell 2 0.77-0.84 over all apexes. Both levels read above the game's (wet tyre 0.85, dry tyre 0.79
  under 60 km/h); not changed on one rally.
- A dry tyre's cornering in the wet (2026-12-28, scratch; `m3rlin45-gt86-track-logs-2025-26`: one GT86, Sodegaura and
  Tsukuba, sport road tyres (A052, RE-71RS) or unnamed). The p90 of lateral g in the 25 m squares the dry sessions
  corner at over 1 g, in sessions its notes call wet over the dry ones' median: 0.77 under 68 km/h, 0.73 over 90, single
  sessions 0.69-0.86; damp mostly 0.90-1.02; one soaked day 0.46-0.55. Weak: one car, the water unmeasured, no
  semi-slick known among them. Its wet stops with the anti-lock working hold 0.62-0.78 g; its dry ones only 0.73-0.84,
  not the tyre's limit. Set by it: the dry types' wet `side` 1.10 → 1.16 (0.1.57), +3.4 % at the peak and 2.5-3 % at
  six of our cars on the pad. Full wets then hold 1.07 / 1.11 / 1.16 of a dry tyre's wet side peak at 60 / 100 / 140
  km/h (was 1.11 / 1.15 / 1.20), against España's 1.01-1.05 / 1.10 / 1.19 above.
- AC EVO's rain, a wet tyre and a slick on one car (2026-12-13; another simulator, context only; the user's laps, its
  shared memory logged at the physics rate, `~/acevo-telemetry`). Mazda MX-5 ND Cup, Nordschleife, static rain preset,
  green track: one lap on "Wet (W)", then 6 min on "Slicks (S)"; the dry reference the same car on slicks, 2026-11-13.
  Tyre μ_y (fy over load, free rolling, slip angle 3.5-9°, 1.8-4.2 kN, p50) over the dry run's at 67 / 98 / 125 / 153
  / 185 km/h: wet tyre 0.87 / 0.86 / 0.84 / 0.83 / 0.81, slick 0.81 / 0.80 / 0.75 / 0.64 / 0.60, the wet tyre over the
  slick 1.07 / 1.08 / 1.13 / 1.29 / 1.35 (p90 1.12 / 1.09 / 1.13 / 1.24 / 1.24). The dry slick peaks at 5-7° (μ_y
  1.32-1.34 at 2.2-3.4 kN) and holds its level from 70 to 190 km/h. EVO scales the whole curve in the rain: the
  slick's force at 1-2° is 0.77 / 0.77 / 0.68 / 0.55 of dry at 50-90 / 90-130 / 130-170 / 170 km/h up. Measured wet
  stiffness holds (Svendenius 2007, Table 7.1), so the brush keeps its own.
- The loss by the tarmac tyre's type, at the car (2026-12-13, `tyre/wet-speed-by-tyre`; the pad runs of "The game's
  wet tarmac at the car", experimental-brush, peak g at 60 / 110 / 150 km/h, the dry pad 1.144 / 1.248 / 1.351 before
  and after). Wet tyre on wet (`--tyre 2`): 0.969 / 1.039 / 1.113 = 0.85 / 0.83 / 0.82 (was 0.967 / 1.006 / 1.052 =
  0.85 / 0.81 / 0.78). Dry tyre on wet (`--tyre 0`): 0.892 / 0.913 / 0.944 = 0.78 / 0.73 / 0.70 (was 0.893 / 0.930 /
  0.978 = 0.78 / 0.75 / 0.72). Wet tyre over dry tyre 1.09 / 1.14 / 1.18 (was 1.08 at each), against España's 1.01 /
  1.10 / 1.19 at 69 / 98 / 138 km/h and EVO's 1.07 / 1.13 / 1.29 at 67 / 125 / 153.
- The files' downforce against these (2026-11-10). No published downforce of a 2017-21 World Rally Car or a Rally2 found
  (searches; wrcwings.tech describes the devices without forces). Five indications that the real cars gain less grip
  with speed than the files' 3700 N at 150 km/h gives, none of them a measure: the tarmac lateral p95 falls with speed
  (above); the braking slope less the drag (above) is 0.1-0.7 of the game's; and Finland's whole g while sliding
  (`rally_wot.py sideslip`, p90 at 20° up, path / accelerometer) is 1.05-1.06 / 0.90-1.00 at 60-100 km/h and 0.98-1.06 /
  0.83-0.99 at 100-160, no gain where the file's downforce on NGP's load exponent (0.875) gives 8 % between the bands'
  middles (85 and 125 km/h; by 20 km/h bands, scratch: +3-10 % from 60-80 to 140-200 km/h against +17-25 %). The fourth,
  the apexes' lateral g ("Lateral g at the apexes" above): its p90 is flat from 40-60 to 130-170 km/h on all seven
  tarmac rallies (España 1.46 / 1.49 / 1.45 / 1.40 / 1.44, Catalunya 2019 1.42 / 1.43 / 1.47 / 1.36 / 1.41, Corsica 1.33
  / 1.40 / 1.37 / 1.34 / 1.44, Deutschland 1.12 / 1.20 / 1.16 / 1.20 / 1.20), where the i20's limit on the tarmac pad's
  circles is 1.26 g at 81 km/h, 1.34 at 106, 1.41 at 135 and 1.51 at 176 (ngp; brush 1.25 / 1.35 / 1.47 / 1.63): Spain's
  p90 is 18 % over the game's limit at 70 km/h and level with it at 150. The fifth, the same on gravel: the i20 on the 9
  mm pad's 40, 70 and 100 m circles (ngp), running wide at the steering's lock while the ramp goes on, holds 0.88 g at
  70 km/h, 0.95 at 100, 1.0 at 125 and 1.07-1.12 at 150 (the path's, v² over the distance to the centre), a gain of
  22-27 %, where the gravel apexes' p90 from 60-80 to 130-170 km/h gains 7 % in Finland (1.06 → 1.13), 4 % in Portugal,
  8 % in Sardegna, 1 % in Estonia and falls 8 % on the Acropolis: Finland's p90 is 20 % over the game at 70 km/h and
  level with it at 150. Against them, gravel's saturated braking gains with speed as the game's does ("Straight braking,
  the level"), though a loose road may give that by itself. Fast corners are rarer and friction may fall with speed, so
  the level stays open: possibly half. By efficiency: the measured drag area is 0.9 m² over the 2004 model's (0.85 m²,
  ClA 0.75, Dominy & Richardson), so the file's 3.54 m² needs all of that drag to come from devices at lift over drag 3.
  Where a road car's figures are published the files follow them: Alpine A110, Cd 0.32 on 1.94 m² (0.62 m²) and 141 kg
  at 275 km/h with the aero kit (411 N at 150 km/h;
  [wrcwings.tech](https://www.wrcwings.tech/2022/05/03/aerodynamics-of-the-alpine-a110-rally-rgt/), Alpine's figures),
  the Rally RGT file 0.67 m² and 100 + 400 N; Escort RS Cosworth, Cd 0.38 with the wing
  ([wrcwings.tech](https://www.wrcwings.tech/2017/04/01/ford-escort-rs-cosworth-the-rally-car/)) and 45 + 190 N at 180
  km/h (Ford's figures by [Wikipedia](https://en.wikipedia.org/wiki/Ford_Escort_RS_Cosworth), uncited: 163 N at 150
  km/h), the Group A file 0.78 m² (Cd 0.38 on 2.05 m²) and 50 + 200 N. So the files' drag is a road car's in every class
  (0.60-1.0 m²), right for the production-based cars and half the measured figure for the 2017-21 cars.
- At the car's limits (`harness/limit_pace.py`, `rbr-standalone --autopilot --plan LAT,BRAKE --top-speed 60`;
  2026-11-08, after T18's loose-v1 merge, which leaves these dry runs byte-identical). Limits on RSF 345, r40 circle
  lateral g / best threshold braking g from 80 km/h (slip 0.5, the top target tried, best on every car) / locked g:
  ngp Fiesta Rally2 0.571/0.826/0.708, i20 0.587/0.819/0.709, Fiesta WRC 0.749/0.820/0.709; experimental-brush
  0.664/0.840/0.908, 0.739/0.838/0.909, 0.423/0.837/0.908 (the brush stops shorter locked than at slip 0.5; the brush
  Fiesta WRC circle reads low, so its search held braking at 0.9 and scaled the lateral alone). Plan = factor ×
  limits, factors 0.8-1.2 by 0.1 and 0.05 next to the edge, single runs; clean = finished, no recovery, the trace's
  `off` under 3 m all the way (the default runs keep under 1 m). Fastest clean (factor, plan lat/brake m/s², time s;
  default autopilot): ngp Rally2 1.0, 5.60/8.10, 314.9 (353.5); i20 1.1, 6.33/8.84, 301.0 (350.1); Fiesta WRC 0.95,
  6.98/7.64, 291.9 (350.1). Brush Rally2 0.9, 5.86/7.41, 310.4 (349.1); i20 0.85, 6.16/6.99, 304.5 (346.4); Fiesta WRC
  1.45 (braking 0.9), 6.01/7.39, 304.7 (346.4). The next factor up runs 3-6 m off the line (a slide wide or a spin);
  neighbouring factors differ by 5-15 s, so these times do not rank ngp against the brush. Under ngp the plan holds
  1.0-1.1 of the circle, under the brush 0.85-0.9.
- At-limit statistics (`rally_gg.py stats`, the six chosen runs; telemetry Finland medians in brackets): top 145-156
  km/h (196-202), mean 90-97 (125); braking 16 longest 0.58-0.62 g (0.60), peak 0.5 s 0.74-0.79 (1.00); lateral 1 s
  p50 / p90 / p99 0.28-0.34 / 0.49-0.57 / 0.64-0.74 g (0.39 / 0.89 / 1.25); g-g p95 \|lat\| per 30-60 / 60-90 /
  90-120 / 120-150 km/h 0.65-0.86 / 0.63-0.74 / 0.45-0.56 / 0.35-0.45 g (0.96 / 1.04 / 1.08 / 1.14), decel 0.59-0.86
  / 0.71-0.76 / 0.74-0.79 / 0.68-0.78 g (0.78 / 1.11 / 1.10 / 1.01). Braking now matches the real mean; lateral p90
  is 0.55-0.64 of the real one and falls with speed, where the real level is flat.
- RSF 524 is SS7's road from 10.24 km to the finish: the run's path fits the 2021 GPS track (rigid fit, no scale or
  mirror) at 8-9 m RMS per driver (the best fit anywhere else 160 m); the first ~70 m of RSF 524 are off the GPS
  track (a start spur), the finish within 3-7 m; the speed profiles line up corner by corner (the 25 km/h hairpin at
  4.95 km in both). Real drivers over that part (from the spur's junction, flying, entry 40-100 km/h): 206.7-216.0 s
  (Evans 206.7, Breen 206.9, Rovanperä 207.7, Ogier 209.1, Lappi 209.2, Katsuta 211.6, Greensmith 215.4, Fourmaux
  216.0); the at-limit runs about 287-310 s over the same part (race time less ~5 s to 70 m), 1.4 times slower; the
  default autopilot about 1.65 times.
- What still limits the comparison: the line (the autopilot follows the driveline, the road's centre, where drivers
  cut and widen corners: the same lateral g at a larger radius is a higher speed); the speed plan (one lateral and one
  braking value, separate, no friction circle: braking runs to the corner's limit speed, and a downshift under
  braking slips the driven wheels and breaks traction in the turn, where a driver blips); its steering (pure pursuit
  at a fixed gain, no counter-steer, so a slide ends the run: the next factor up runs wide or spins); the cars' circle
  limits (0.57-0.75 g against 0.9-1.1 g real: the physics, not the driver); aero (the real 150-200 km/h sections are
  not reached here); and the driver, a WRC driver on a recce'd stage against a controller.
- The r40 circle (Fiesta Rally2, RSF 345, ramp 0.4, `--tyre-probe-every 10`, 1 s means; experimental-brush, ngp the
  same pattern; superseded: the circle lies on an 11.9° slope and its hold ends running downhill — see the flat
  circle in [Car-level grip in the same terms](#car-level-grip-in-the-same-terms), which saturates all four tyres.
  At
  ramp 0.25 the "slide" is the autopilot weaving inward (4 m inside, steering crossing over) at 0.44 g, not grip: the
  circle row reads the car and the controller together.

## Real stage telemetry (WRC, snow)

Research and snow's levels (2026-11-13, branch `tyre/snow-data`; the user's direction of that day: closer to the
Arctic's stages, 5 % above them at most, gravel and tarmac untouched; the values ours, not driven by hand yet). Raw
files outside the repository; per drive, one stage a rally, in `data/rally-telemetry-snow.csv` (`rally_gg.py stats`).
Every reading is gravel's ([Real stage telemetry (WRC, gravel)](#real-stage-telemetry-wrc-gravel): `rally_wot.py`, the
items named below), run again on Finland 2021 as the gravel reference (it gives that section's figures).

- Data: the WRC archive's merged telemetry of the 2017-21 World Rally Cars (`rally_wot.py fetch`): Arctic Rally Finland
  2021 (69 drives, 10 stages; SS9/10 Aittajärvi is RSF 531, SS4/7 Kaihuavaara RSF 615) and Rally Sweden 2017 / 2018 /
  2019 / 2020 (96 / 184 / 181 / 75 drives; 2018's Torsby is RSF 422). Sweden 2020 ran on frozen gravel with little snow
  (memory; its figures sit between snow and gravel): not a snow anchor. Unit checks as gravel's (lateral slope 0.75-0.84,
  longitudinal 0.43-0.64). Some files carry rows stamped 0 or 5 s and one has no drive in it (`rally_gg.py` drops both
  since). The data file: Aittajärvi's two passes, Sweden 2017's Knon 1 and 2018-20's Hof-Finnskog 1 (49 drives; cars
  from the entry lists, memory), and the plain autopilot on RSF 531 (three cars, ngp / experimental-brush: 929-955 s,
  lateral p90 0.29-0.30 g, its plan and no measure of the tyre, as on gravel).
- Stage figures (`rally_gg.py stats`; medians over the drives of 200 s or more):

  | Rally | Drives | Mean km/h | 16 longest brakings, `accy` / peak 0.5 s, g | Lateral 1 s p50 / p90 / p99, g | g-g p95 \|lat\| at 30-60 / 60-90 / 90-120 / 120-150 / 150+ km/h | g-g p95 deceleration, same bins |
  | --- | --- | --- | --- | --- | --- | --- |
  | Arctic 2021 | 69 | 127 | 0.51 / 0.89 | 0.28 / 0.73 / 1.01 | 0.84 / 0.89 / 0.91 / 0.96 / 0.84 | 0.81 / 0.92 / 0.98 / 0.93 / 0.56 |
  | Sweden 2017 | 84 | 114 | 0.47 / 0.83 | 0.28 / 0.71 / 0.95 | 0.82 / 0.87 / 0.88 / 0.86 / 0.79 | 0.79 / 0.91 / 0.94 / 0.82 / 0.43 |
  | Sweden 2018 | 158 | 111 | 0.45 / 0.80 | 0.27 / 0.69 / 0.93 | 0.79 / 0.87 / 0.86 / 0.84 / 0.77 | 0.81 / 0.89 / 0.91 / 0.80 / 0.44 |
  | Sweden 2019 | 146 | 114 | 0.50 / 0.85 | 0.29 / 0.74 / 1.00 | 0.83 / 0.90 / 0.93 / 0.91 / 0.80 | 0.77 / 0.90 / 0.94 / 0.92 / 0.50 |
  | Sweden 2020 (frozen gravel) | 57 | 121 | 0.49 / 0.92 | 0.35 / 0.80 / 1.10 | 0.86 / 0.97 / 1.02 / 0.99 / 0.91 | 0.73 / 0.97 / 1.01 / 0.99 / 0.49 |
  | Finland 2021 (gravel) | 100 | 123 | 0.54 / 0.97 | 0.36 / 0.86 / 1.22 | 0.91 / 1.00 / 1.06 / 1.16 / 1.02 | 0.88 / 1.09 / 1.10 / 0.99 / 0.55 |

- Braking against the wheels' slip by samples ("Wheel slip against the wheels' force"; deceleration, g, near 115 km/h):

  | Rally | 3-6 % | 6-10 | 10-15 | 15-22 | 22-32 | 32-50 | 50-80 |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | Arctic 2021 | 0.53 | 0.61 | 0.68 | 0.74 | 0.80 | 0.82 | 0.81 |
  | Sweden 2017 | 0.37 | 0.49 | 0.58 | 0.66 | 0.73 | 0.77 | 0.76 |
  | Sweden 2018 | 0.36 | 0.48 | 0.58 | 0.66 | 0.72 | 0.76 | 0.77 |
  | Sweden 2019 | 0.47 | 0.58 | 0.67 | 0.74 | 0.79 | 0.81 | 0.76 |
  | Sweden 2020 (frozen gravel) | 0.44 | 0.62 | 0.73 | 0.80 | 0.86 | 0.89 | 0.81 |
  | Finland 2021 (gravel) | 0.58 | 0.68 | 0.78 | 0.84 | 0.89 | 0.92 | 0.92 |

  The force is level from 32-50 to 50-80 % of slip (0.91-1.01 of it on snow): no rise towards lock in the range, none
  refuted past 80 %. At one car speed it rises at 65-80 %, in brake onsets ("Snow's berm on the rally roads"). It
  builds slowly: 0.83
  of the level at 10-15 % on the Arctic's snow (Finland 0.85).
- Saturated braking by speed ("Straight braking, the level": the tyres' force with the wheels 22 % or more under the
  car, g):

  | Rally | 60-80 | 80-100 | 100-130 | 130-160 | 160-200 km/h |
  | --- | --- | --- | --- | --- | --- |
  | Arctic 2021 | 0.65 | 0.68 | 0.70 | 0.78 | 0.83 |
  | Sweden 2017 | 0.58 | 0.61 | 0.67 | 0.75 | - |
  | Sweden 2018 | 0.55 | 0.61 | 0.68 | 0.75 | 0.80 |
  | Sweden 2019 | 0.61 | 0.66 | 0.72 | 0.77 | 0.85 |
  | Sweden 2020 (frozen gravel) | 0.61 | 0.70 | 0.75 | 0.86 | - |
  | Finland 2021 (gravel) | 0.69 | 0.76 | 0.84 | 0.90 | - |

  With the drag of 1.74 m² the Arctic's cars slow at 0.92 / 0.79-0.82 / 0.73 / 0.67 g over 160-130 / 130-100 / 100-70 /
  70-40 km/h.
- Slides and corners ("Sideslip in corners"; whole g, p90, from 15° of sideslip, by the path / the accelerometers, at
  60-100 and 100-160 km/h): Arctic 0.85 / 0.82 and 0.88 / 0.84; Sweden 2017 0.85 / 0.77 and 0.87 / 0.83; 2018 0.84 /
  0.81 and 0.84 / 0.80; 2019 0.88 / 0.83 and 0.88 / 0.84; 2020 0.97 / 0.92 and 0.95 / 0.90; Finland 1.04 / 0.97 and
  1.06 / 1.01. The Arctic's accelerometers read 0.81 / 0.82 / 0.80 / 0.86 from 5 / 15 / 20 / 30°: flat with sideslip,
  as gravel. Its sideslip medians are gravel's (13.4 / 11.9 / 9.1 / 6.6 / 6.5° at 60-80 / 80-100 / 100-130 / 130-160 /
  160-200 km/h; Finland 15.3 / 12.6 / 8.8 / 7.0 / 6.3), the cornering windows' path g 0.74-0.77 (Sweden 2017-19
  0.72-0.77, Finland 0.83-0.87), and from 0.42 to 0.72 g the sideslip grows 4.2° at 100-130 and 3.8° at 130-160 km/h.
- Starts and traction ("Standing starts"; 10 / 25 / 50 / 100 m, s): Arctic 1.95 / 3.08 / 4.31 / 6.12 (10 to 50 m 2.36);
  Sweden 2017 2.11 / 3.31 / 4.59 / 6.54, 2018 1.99 / 3.20 / 4.55 / 6.63, 2019 1.78 / 2.83 / 3.99 / 6.20, 2020 1.65 /
  2.61 / 3.75 / 5.53; Finland 1.66 / 2.63 / 3.76 / 5.47. Thrust at 22-50 % of wheelspin, 45-70 km/h: Arctic 0.56-0.57
  g, Sweden 2017-19 0.55-0.60, Finland 0.65-0.66; over the saturated braking at 60-80 km/h (below) the Arctic 0.87,
  Sweden 2017-19 about 1 (0.51-0.60 against 0.55-0.61 at 15-80 % of spin), Finland 0.94. Above 70 km/h the thrust
  falls with speed (0.53 at 70-100, 0.44 at 100-130 on the Arctic): the engine's power, not the grip.
- Reading: studded on snow the cars have 0.85-0.9 of Finland's gravel (braking at the plateau 0.89, saturated by
  speed 0.83-0.94, slides 0.84, thrust 0.86, lateral p90 0.85), the Arctic the grippiest of the four snow rallies:
  Sweden 2017 and 2018 are 6-7 % under it at the plateau, 2019 level with it (NGP's 101 against 117: 0.945, 0.955 at
  the car). This replaces the level inferred from stage times (Sweden over
  Finland 0.74, [Implied grip from real stage times](#implied-grip-from-real-stage-times)) and the "studded on snow at
  or above gravel" quotes of [Loose levels](#loose-levels-rally-data-against-the-game-2026-11-08). NGP gives snow
  gravel's level (static friction 0.84-0.91 against gravel's 0.86-0.90), and the brush profile lowered gravel's along
  the wheel and kept snow's.
- The game against it (i20 Coupe WRC 2020, default snow set-up, the pads of material 117, SnowOnIce_Shallow, 98 % of
  RSF 531's driveline, and 101, SnowOnGravel_Shallow, Torsby's; `--brake-slip 0.3 --brake-declutch`, `--circle` ramped
  and held past the limit, readings as the crews'):

  | Reading | Arctic 2021 | ngp, 117 | experimental, 117 | brush at NGP's level, 117 | brush with the levels, shape and driving level below (0.782 and 0.878, the soil force held from 6 m/s, driving 0.85), 117; 101 |
  | --- | --- | --- | --- | --- | --- |
  | Braking at 5 / 11 / 16 / 26 / 47 % of wheel slip, 130-100 km/h, g | 0.53 / 0.68 / 0.74 / 0.80 / 0.82 (3-6 / 10-15 / 15-22 / 22-32 / 32-50 %, near 115 km/h) | 0.41 / 0.76 / 0.95 / 1.07 / 1.06 | 0.46 / 0.79 / 0.95 / 1.04 / 1.03 | 0.55 / 0.93 / 1.06 / 1.07 / 1.07 | 0.49 / 0.70 / 0.77 / 0.85 / 0.85; 0.48 / 0.67 / 0.74 / 0.81 / 0.81 |
  | Braking at κ 0.3 over 160-130 / 130-100 / 100-70 / 70-40 km/h, g | 0.92 / 0.79-0.82 / 0.73 / 0.67; the pedal from 90 % 0.92 / 0.85 / - / - (Sweden 2017-19 0.93 / 0.85 / 0.74 / -) | 1.15 / 1.07 / 1.00 / 0.94 | 1.13 / 1.04 / 0.98 / 0.94 | 1.16 / 1.07 / 1.00 / 0.96 | 0.93 / 0.85 / 0.79 / 0.74; 0.88 / 0.81 / 0.75 / 0.71 |
  | Full pedal, same bands, g | - | 1.17 / 0.98 / 0.87 / 0.82 | 1.11 / 0.92 / 0.85 / 0.81 | 1.17 / 1.09 / 1.05 / 1.01 | 0.93 / 0.85 / 0.79 / 0.75; 0.89 / 0.81 / 0.75 / 0.71 (locked) |
  | Start, 10 to 50 m, s | 2.36 (Sweden 2017-19 2.21-2.56) | 2.00 | 2.00 | 1.96 | 2.27; 2.34 |
  | Thrust at 22-50 % of wheelspin, 45-70 km/h, g | 0.56-0.57 | 0.93-0.96 | 0.92-0.93 | 0.96-0.97 | 0.63; 0.60 |
  | Circles of 65 / 100 / 200 m, the body's g (`corner_limit.py circle`) | cornering windows 0.74-0.77 (path) | 0.99 / 1.04 / 1.22 | 0.94 / 0.96 / 1.06 | 0.94 / 0.96 / 1.02 | 0.80 / 0.82 / 0.84; 0.77 / 0.78 / 0.81 |
  | Whole g in a slide from 15°, p90, 60-100 / 100-160 km/h | 0.82 / 0.84 (path 0.85 / 0.88); accelerating 0.79 / 0.75, braking 0.83 / 0.88 | 1.06 / 1.16 | 1.04 / 1.12 | 1.08 / 1.14 | 0.77 / 0.87; 0.74 / 0.83 (all under power; at 15-30° 0.79 / 0.88; 0.71 / 0.83) |

  So the game's snow is 1.3 times the Arctic's on the brakes and in slides and 1.6 times in thrust under all three
  profiles. Sideslip from 0.42 to 0.72 g: NGP's tyre 2.0-2.3°, the brush at NGP's level 3.1-3.3°, at 0.75-0.80 of it
  sideways 4.6-5.2° (the crews 3.8-4.2°). With the levels below, 101 against Sweden read alike (saturated force plus the
  drag: 2017 0.89 / 0.76 / 0.66 / 0.60, 2018 0.89 / 0.77 / 0.66 / 0.57, 2019 0.91 / 0.81 / 0.71 / 0.63): 0.92-0.94 of
  them over 160-130 km/h and 1.06-1.18 over 70-40. The crews' tyre force grows 20 % from 70 to 145 km/h on snow (30 % on
  Finland's gravel), the car's 9 % (10 % on pad-49): the profiles' aero, as on gravel ("The files' downforce against
  these"), so one level sits over the crews at low speed and under them at high speed.
- Snow's level by axis (`loose::SNOW_LONGITUDINAL` 0.782, `SNOW_LATERAL` 0.878, `SNOW_SOIL_SPEED` 6 m/s (10 to
  2026-11-13), `loose::snow_soil_share`; on the snow share of the soil under loose-v1, as gravel's: `--tyre-tuning
  snow=F` multiplies on top; ngp and `experimental` run NGP's tyre and keep its snow). Untouched, byte-identical traces
  before and after: gravel (pad-49) and tarmac (pad-37) under the brush, 24 runs each, and snow (pad-117) under ngp and
  `experimental`, 48. The level alone is not enough: at 0.75 on both axes with NGP's soil force as it is the braking
  fits (0.90 / 0.82 / 0.76 / 0.72 g; the start 2.14 s) and the slides still read 0.91 / 0.96 g, the soil force (∝ the
  sideways speed squared) carrying them, so it is held from 10 m/s as gravel's (from 6 m/s at 0.75 the slides fall to
  0.74 at both speeds). Sideways with the hold, level 0.70 / 0.75 / 0.80 / 0.82 / 0.85 / 0.90: circles of 65 / 100 / 200
  m 0.66 / 0.68 / 0.74, 0.71 / 0.73 / 0.79, 0.75 / 0.77 / 0.83, 0.77 / 0.79 / 0.84, 0.80 / 0.82 / 0.87 and 0.84 / 0.86 /
  0.92 g; slides 0.74 / 0.78, 0.77 / 0.82, 0.80 / 0.87, 0.80 / 0.88, 0.83 / 0.90 and 0.87 / 0.95. Along the wheel, level
  0.73 / 0.75 / 0.78: braking at κ 0.3 0.88 / 0.80 / 0.74 / 0.70, 0.90 / 0.82 / 0.76 / 0.72 and 0.93 / 0.85 / 0.79 /
  0.75 g. The user's direction, twice that day: the upper end, a tad more forgiving than the real cars (0.78 and 0.90: 1
  to 12 % over the Arctic's crews on the brakes, 2 to 13 % in slides), then closer to the Arctic's stages, 5 % above at
  most: 0.73 and 0.82. The car is then, over the Arctic's crews, at -4 / -2 to +1 / +1 / +5 % on the brakes over 160-130
  / 130-100 / 100-70 / 70-40 km/h (one level cannot do better: the car gains less with speed than they do) and at -2 /
  +5 % in slides at 60-100 / 100-160 km/h by their accelerometers (-6 / 0 % by their path). Over 5 % then: the thrust
  and the start (the model's thrust equaled its braking; "Snow's driving level" below, since); the full pedal's locked
  wheels at low speed (0.73 g over 70-40 km/h with the berm's 1.05; 0.70 without it, the crews' 0.67). Against Finland's
  gravel the crews' snow reads 0.84 (slides), 0.85 (lateral p90), 0.89 (windows), 0.9-0.95 (corner peaks, Aittajärvi
  against Hassi, weak), the car's on the pads 0.81-0.88 (117 against 49). Sweden's stages take their step from NGP's
  materials (101-103 under 117-119). Then, after the user drove pad-117 by hand on them ("pretty slippy, although that
  might just be realistic"): 1.02 of both, 0.745 and 0.836, snow's first iteration on main. Over the Arctic's crews the
  car is at -3 / 0 to +3 / +3 / +6 % on the brakes, -6 / +4 % in slides (accelerometers), +6 % in thrust, the start 2 %
  quicker; circles 0.77 / 0.78 / 0.83 g; gravel and tarmac byte-identical (33 traces of pad-49 and 37). Then, after
  RSF 615 by hand at these and at `--tyre-tuning snow=1.05` (below; the user: "keep 1.05 in main"): 1.05 of both, 0.782
  and 0.878. Over the Arctic's crews the car is at +1 / +4 to +8 / +8 / +10 % on the brakes, -2 / +7 % in slides
  (accelerometers), +11 % in thrust, the start 4 % quicker: over the 5 % line at low speed, in thrust and in fast
  slides, the user's choice; circles 0.80 / 0.83 / 0.87 g (table above); gravel and tarmac byte-identical (48 traces of
  pad-49 and 37 against 1.02's). Then snow's level along the wheel falls under 145 km/h (below; the user: "just change
  it"): over the Arctic's crews 0 / 0 to +4 / +1 / +1 % on the brakes, +2 to +4 % in thrust, the start 1 % slower, -6
  / +7 % in slides (the slow ones on the throttle 0.80 g before); 101 over Sweden's 2017-19 -1 to -3 % on the brakes
  over 160-130 km/h, 0 to +8 % over 100-70, +3 to +14 % over 70-40 (+6 to +18 % before); circles 0.79 / 0.81 / 0.87 g
  (table above); gravel and tarmac byte-identical (48 traces against 1.05's). Then the fall out again, the driving
  level 0.78 and the berm 1.02 (below): over the Arctic's crews with the pedal at 90 % or more +1 / +1 % on the brakes
  over 160-130 / 130-100 km/h (at any pedal +1 / +4 to +8 / +8 / +10 %), +2 to +4 % in thrust, the start level (2.37
  s), -6 / +6 % in slides; 101 over Sweden's 2017-19 with the pedal at 90 % or more -5 / -4 / +2 % to 70 km/h;
  circles 0.79 / 0.81 / 0.85 g. Then the soil force held from 6 m/s and no berm (2026-11-14, "Outside review of the
  snow model" below): slides -10 / +1 % (at 15-30° of sideslip -9 / +2 %), circles 0.79 / 0.80 / 0.83 g, the full
  pedal 0.93 / 0.85 / 0.79 / 0.75 g; gravel and tarmac byte-identical (48 traces of pad-49 and 37). Then the driving
  level 0.85 (2026-11-14, "Snow's driving level" below): +3 % in thrust by the crews' starts (+11 % by their wheelspin
  windows), the start 4 % quicker, slides -6 / +4 % (at 15-30° -4 / +5 %), circles 0.80 / 0.82 / 0.84 g, braking
  unchanged; gravel and tarmac byte-identical (48 traces); the autopilot on RSF 531 (i20, Fiesta WRC, Rally2) 946.4 /
  949.6 / 945.6 s (945.2 / 945.3 / 947.3 at 0.78).
- Snow's level along the wheel by speed (2026-11-13: 0.001 less per km/h under 145 km/h, braking and driving,
  removed the same day). The crews' tyre force braking straight at 22 % of slip or more rises with speed (the
  Arctic's 2021 0.69 / 0.72 / 0.80 over 70-100 / 100-130 / 130-160 km/h, Sweden's 2017-19 0.63-0.71 / 0.70-0.77 /
  0.72-0.80, Finland's gravel 0.84 / 1.03 over 100-130 / 130-160), inside one braking event too (the slower half
  0.91-0.93 of the faster on snow, 0.89-0.99 on gravel, 0.87-0.99 on tarmac), where their whole g in a slide does not
  (0.82 / 0.84 at 60-100 / 100-160 km/h). Most of it is the pedal: with the wheels' slip at 30 % or more the car's
  force still rises with the brake channel (snow at 90-120 km/h 0.61 / 0.65 / 0.71 / 0.74 / 0.73 g at 50-75 / 75-85 /
  85-92 / 92-97 / 97-100 %, Germany's tarmac 0.73 to 1.09), so not every wheel is at its limit, and the pedal rises
  with speed (median 86 / 91 / 95 % at 60-90 / 90-120 / 120-165 km/h on snow). With the pedal at 97 % or more the rise
  from 60-90 to 120-165 km/h is 13 % on snow (0.69 / 0.73 / 0.78), 19 % on gravel (0.72 / 0.79 / 0.86, eight rallies)
  and 5 % on tarmac (1.06 / 1.09 / 1.11), the car's 9-10 % on the pads: tarmac's bounds the aero, the rest on loose
  surfaces is open (the place, or the layer: at one car speed the force rises with the sliding speed on soft gravel,
  Safari, Sardinia, Estonia 2021, about twice as on hard, Finland 2021, Wales 2018-19: +15 against +7 % at 90-120
  km/h). The sustained windows ("Saturated braking by speed" above) with the pedal at 90 % or more: the Arctic 0.76 /
  0.79 over 100-130 / 130-160 km/h, Sweden 2017-19 0.66-0.71 / 0.75-0.78 / 0.75-0.82 over 70-100 / 100-130 / 130-160
  (any pedal 0.62-0.70 / 0.69-0.76 / 0.71-0.79). Against them plus the drag the car without the fall is at +1 / +1 %
  (117 against the Arctic over 160-130 / 130-100 km/h) and -5 / -4 / +2 % (101 against Sweden, to 70 km/h), with it 0
  / -3 % and -5 / -6 / -4 %: the fall went (user 2026-11-13: the pedal "more probably"), and the driving level with it
  ("Snow's driving level" below: the fall had held the thrust at the crews'). The autopilot on RSF 531 (i20, Fiesta
  WRC, Rally2) then 945.8 / 947.8 / 947.4 s (947.6 / 947.5 / 950.7 with the fall).
- Snowbanks and deep snow at the road's edge (2026-11-13, the user's 1.05 drive of RSF 615, `--tyre-probe`): every
  snow material is a 13-30 mm layer; NGP's snowbanks (Snowwall 62, Snowwall_Bottom 88) are soil of 22 000 kg/m3 with a
  rolling resistance of 2.5 / 1.25 (the road's, 117, 800 kg/m3 and 0.08; SnowOnGravel_Deep, 103, 1427 kg/m3 and
  0.10), so the bank pushes back through NGP's soil force (∝ density × sideways speed² × sinking). In the moments the
  wheels' sideways force passes 0.6 of the load the soil force is 8.8 % of it (103 3.3 %, the banks 3.0 %, 117 2.4 %),
  about the crews' 8 % between their corners and their slides; 21 % of those moments have a wheel on a bank, 5 % of the
  bank contacts pass 10 m/s sideways (the hold's), so lifting it there adds about 0.3-0.5 %. On flat pads 103 and 119
  hold 0.94 g on the 200 m circle (117 0.87), the banks' drag keeps the car under 105 km/h. Ours: "Rolling resistance".
- Snow's berm on the rally roads (2026-11-13 to 14; `loose::SNOW_PLOUGH` 1.0 since). The crews' braking straight at one
  car speed (1 s windows, the brake on, the throttle off; the tyres' force over the weight, the drag taken off) by the
  wheels' slip, g at 60-90 / 90-120 / 120-165 km/h:

  | Crews | 22-32 % | 32-50 % | 50-65 % | 65-80 % |
  | --- | --- | --- | --- | --- |
  | Snow (Arctic 2021, Sweden 2017-19) | 0.59 / 0.63 / 0.72 | 0.62 / 0.68 / 0.75 | 0.62 / 0.72 / 0.74 | 0.70 / 0.77 / 0.80 (9 / 10 / 24 windows) |
  | Soft gravel (Safari, Sardinia, Estonia 2021) | 0.65 / 0.71 / 0.76 | 0.70 / 0.76 / 0.83 | 0.70 / 0.82 / 0.86 | - |
  | Hard gravel (Finland 2021, Wales 2018-19) | 0.64 / 0.71 / 0.76 | 0.68 / 0.75 / 0.80 | 0.71 / 0.76 / 0.77 | 0.58 at 90-120 (13) |
  | Tarmac (Germany 2017-19) | 1.00 / 1.06 / 1.09 | 0.95 / 1.05 / 1.08 | 0.93 at 60-90 (13) | - |

  Loose surfaces hold or gain past 32 % where tarmac falls; snow is level to 65 % and 7-13 % up at 65-80 % (few
  windows, none locked; the samples' 50-80 % bin above is mostly under 65 %). Against it: hard packed snow's locked
  tyre at 0.93-1.00 of its peak (VTI's trailer, SR 115). 1.05 at lock from `BERM_FROM` 0.8, as gravel's, at first:
  on the pads (i20, 117; 101, with the speed fall) locked 0.95 / 0.87 / 0.78 / 0.71 g over 160-130 / 130-100 / 100-70
  / 70-40 km/h (0.93 / 0.83 / 0.74 / 0.68 before; 101 0.91 / 0.82 / 0.74 / 0.68, was 0.89 / 0.79 / 0.71 / 0.64), 120 m
  from 160 km/h (125), threshold braking to 72 % of slip unchanged, at 90 % 2-3 % more; the autopilot on RSF 531
  (i20, Fiesta WRC, Rally2) 947.6 / 947.5 / 950.7 s against 955.5 / 948.4 / 949.4 without it. 1.02 once the fall went
  (`snow-car-locked-over-abs-80` 1.192 at 1.05, 1.178 at 1.03, 1.168 at 1.02 against 1.18): locked 0.94 / 0.87 / 0.81
  / 0.76 g (κ 0.3 0.93 / 0.85 / 0.79 / 0.74), 118 m from 160 km/h (120). None since 2026-11-14 (an outside review,
  checked): the 65-80 % bin's 43 windows come from 27 events, 25 of them one or two overlapping 1 s windows (brake
  onsets; one a GPS glitch at 2.95 g), 2 events past 80 %, so the crews show no locked tyre and the trailer's
  0.93-1.00 stands.
- Corner by corner on Aittajärvi (`corner_limit.py`, RSF 531, i20 Coupe WRC 2020, 14 levels, the reading and the limit
  from below as gravel's "Cornering against the crews, corner by corner"; the crews: SS9's and SS10's six drives each,
  `--real-floor 0.65`). Weak next to Hassi: the stage lies 9 m (median; p90 35 m) off the crews' GPS path (Hassi 2.0 /
  3.4 m), 44 corners, 23-28 with a limit. The crews' body g where their median is 0.65 or more: 0.92 / 0.86 (SS9) and
  0.85 / 0.98 (SS10) taken at 90-120 / over 120 km/h (n 7-17), Hassi's 0.97 on gravel; above their slides' p90
  (snowbanks and ruts are in a corner's peak). In the 8-10 corners turning 30° or more the car holds, of the crews' body
  g and of their slowest speed in the corner: NGP's tyre 1.03 / 1.15 (SS9 / SS10; p25-p75 0.97-1.17) at 0.98-1.00;
  loose-v1 at 0.80 sideways 0.81 / 0.87 at 0.86; at 0.82 (0.73 along the wheel, the levels taken) 0.81 / 0.87
  (0.75-0.91) at 0.86; at 0.85 0.84 / 0.90 (0.78-0.94) at 0.87-0.88; at 0.90 (0.78 along the wheel) 0.88 / 0.94
  (0.78-0.97) at 0.89. Gravel by the same reading: NGP's tyre 0.88, loose-v1 0.92 (at 1.06 sideways, 1.10 since) at 0.83
  of their slowest speed. So a controller that stays 8-12 % under the crews on gravel matches them on NGP's snow; at
  0.82 snow stands 5-11 % under gravel's place by this reading and at 0.90 on it, where the slides put it 6-13 % over
  the crews' accelerometers: the two readings of the real cars are 8 % apart, and the levels taken follow the slides.
- The same reading on this build (2026-11-13, levels from 0.5: from 0.7 the brush held none of some corners, which left
  them out and raised its figures), only the corners where the crews' median is 0.65 g or more and both tyres have a
  limit: Aittajärvi SS9 / SS10 (n 8 turning 30° or more) loose-v1 0.88 / 0.85 of the crews' slowest speed at 0.81 /
  0.85 of their body g, NGP's tyre 1.00 / 1.00 at 1.04 / 1.14, the brush at 0.87 of NGP's speed: by speed on gravel's
  place (0.83), by body g 4-8 % under it. Torsby (RSF 422 against Sweden 2018's SS19, nine drives, the paths 3.8 m
  apart, p90 10.5 m; SS8's GPS does not fit): n 6, loose-v1 0.93 of their slowest speed at 1.14 of their body g, NGP's
  tyre 1.02 at 1.40, the brush at 0.92 of NGP's; the crews there at 0.72 g in the slow corners, under their g-g p95
  (0.79-0.87): a slower day or the throttle out of the corner, which the reading leaves out. RSF 615 against
  Kaihuavaara's SS4 / SS7 (seven drives each): 5.7 / 5.2 m apart (p90 16.6 / 15.2 m), the best fit of the Arctic's two.
- The user's first drive of RSF 615 by hand (2026-11-13; main a2dd4807's `experimental-brush`, so snow at NGP's level,
  not these levels; i20, 17.6 of 19.96 km in 565 s, 2 recoveries; `replay_gg.py --bin replay`): g-g p95 |lat| 0.88 /
  0.86 / 0.93 / 0.89 g at 30-60 / 60-90 / 90-120 / 120-150 km/h (the crews 0.84 / 0.89 / 0.91 / 0.96); in the 35-37
  corners where the crews' median is 0.65 g or more the slowest speed 0.89 / 0.90 of their median (SS4 / SS7; p25-p75
  0.82-0.97), as on Hassi's gravel (0.88-0.89): on a car with 1.3 times their grip, not at its limit (circles
  0.94-1.02).
- The user on pad-117 by hand, these levels (2026-11-13, i20, 105 s; `replay_gg.py`, all frames equal): tyres 0.97-0.99
  of their peak in the hardest 5 %; starts 10 to 50 m 2.35 s twice (the crews 2.36); braking at slip 0.29 0.80 g over
  130-100 km/h (the crews 0.79-0.82); steady cornering by the path 0.70 / 0.73 / 0.77 / 0.85 g max at 60-90 / 90-120 /
  120-150 / 150+ km/h (the circles 0.75-0.81, the crews' windows 0.74-0.77). No locked stop driven.
- The user on RSF 615 by hand at 1.02 and at `--tyre-tuning snow=1.05` (2026-11-13, i20, main's build; `replay_gg.py`,
  all frames equal; the 35-36 corners of `corner_limit.py`'s 615 run where Kaihuavaara's crews' median is 0.65 g or
  more, the drive's slowest speed and 1 s path g over their medians): 1.02 (14.8 km in 502 s, 5 recoveries) 0.85 /
  0.82 of their speed (SS4 / SS7) at 0.83 / 0.85 of their g, tyres 0.99 / 0.98 of the peak in the hardest 5 %; 1.05
  (14.3 km in 456 s, 3 recoveries) 0.90 / 0.88 at 0.86 / 0.85, tyres 1.01 / 1.05; the user's gravel on Hassi 0.88. The
  3.0-10.2 km clean in both: 184.5 / 183.6 s, so most of the corners' gain is the driver's (5 % of grip, about 2.5 %
  of speed).
- Snow's shape along the wheel (2026-11-13; `loose::SNOW_HELD_LEVEL` 0.40, `SNOW_HELD_STIFFNESS` 0.14, `SNOW_PLOUGH`
  1.0). VTI's trailer (BV12) braking road winter tyres to lock on hard packed snow at 30 km/h (fig ±0.01): 0.80 of the
  peak at 10 % slip, 0.95 at 20 %, the peak at 40-50 %, locked 0.93-0.94 (Nordic and European; Baliga & Hiregoudar,
  Chalmers MSc 2018:16, Figs 6.2-6.3); 0.84 / 0.97 of the 30 % value at 10 / 20 % (Albinsson et al., AVEC'16, Fig. 7);
  peaks at 28-31 %, locked 0.93 and 1.00, "slip curves on snow are quite flat", a car's ABS 0.85 of the trailer's peak
  over 40 tyres, road-studded ones on par with studless (Hjort et al., AVEC'24, p. 53-55, Fig. 2); a driven tyre at 8
  km/h 0.81-0.86 of its maximum at 12 % (Shoop, CRREL 93-9, Table 3). The thesis fits two brushes, the tread on the
  snow and the snow held in the tread shearing on the road's (Tables 5.1-5.2: friction 0.31 + 0.21, stiffness over the
  load 9.28 + 1.46), the one brush failing past 5 % (p. 35). loose-v1 takes it: two patches side by side with the
  Nordic tyre's shares of the level and of the longitudinal stiffness, the cornering stiffness and the load by the
  level's share, so the side force alone is the one patch's. At 4 kN, 15 m/s the force at 10 % slip goes from 0.99 to
  0.85 of its 40 % value and the braking peak from 13 to 29 % of slip; Cx/Fz 10.2 → 9.5. On the pads (table, first
  row) the i20 now brakes as the crews by slip, within 0.01-0.02 g from 11 % up; the full pedal (locked) 0.88 / 0.80 /
  0.74 / 0.70 g (was 0.90 / 0.84 / 0.77 / 0.73); κ 0.3 and up, circles, slides and thrust over 22 % of spin as before
  to 0.01, the start 2.19 / 2.23 s (2.17 / 2.22). Gravel (pad-49) and tarmac (pad-37) under the brush byte-identical,
  24 runs each; ngp and `experimental` do not run loose-v1. `data/rally-telemetry-snow.csv`'s game rows are this
  build's. Ours: the Nordic road tyre's shares on a studded rally tyre (no rig data on a 5.5-7 mm stud on snow), the
  same in driving.
- Sideways, no change, the shape backed: road and truck tyres on packed snow outdoors reach 90 % by 6-7° and stay flat
  to 11-20° (VTI's trailer, Baliga & Hiregoudar Figs 6.5-6.6: still rising 0.006 per degree at 11°; a truck steer tyre
  at 10 km/h, Tuutijärvi et al., Rakenteiden Mekaniikka 55(4) 2023, Table 1: Cα/Fz 4.5-6.3 /rad, μ at 12° 0.92-0.97 of
  the peak; HVTT18 paper 840, Fig. 7); loose-v1 90 % by 7.5°, the peak at 12°, flat, Cα/Fz 8.4. A drum on very hard
  snow (CTI 88-91, 30 km/h) peaks at 1-2° and falls 15-30 % by 6° (Gießler, KIT 2012, Bilder 4-5, 4-62, 4-66): not the
  outdoor surface. Combined on snow, one drum tyre to 6°: a friction circle within 0.02 of μ (Gießler, Tabelle 4-32),
  as the brush's.
- Traction against braking. The crews: thrust over saturated braking at 60-80 km/h 0.87 on the Arctic, about 1 in
  Sweden 2017-19, 0.94 on Finland's gravel ("Starts and traction"); in slides from 15° the Arctic's hold 0.79 / 0.75 g
  accelerating against 0.83 / 0.88 braking at 60-100 / 100-160 km/h (accelerometers; path 0.86 / 0.82 against 0.88 /
  0.92; `rally_wot.py` sideslip windows split by the path's g along at ±0.05, scratch). Mechanism, a model: snow
  compressed at the leading edge adds to braking and acts against driving, and the snow held in the voids shears off at
  high slip (Nakajima, J. Terramechanics 40, 2003, Eqs 1-4; his Fig. 13's forces give driving over braking peak 0.77
  on new snow and 0.93 on aged, arithmetic ours). Against: unstudded on a drum, peak traction 1.12-1.34 of peak braking
  (Gießler, Bild 4-50). Road studs on ice: drive and brake friction agree at the peak (Nordström, VTI meddelande 966), a
  spinning stud runs in the groove the one ahead cut (pull spinning 0.63-0.99 of break-away, HRR 171 Table 7; a pin's
  friction halves over repeated passes, Uchiyama et al., Nippon Gomu Kyokaishi 60(6) 1987) and traction loses most to
  stud wear (Traficom 29/2019: -38 / -25 % against -25 / -14 %). Studs on snow add nothing over a friction tyre in
  braking or acceleration (Mäkelä, Merilinna & Antila, SAE 940092, Figs 13-14: indices 94-97 studded, 93-100.5
  unstudded; 1.1 mm studs, -2 to -6 °C); +20 % in ABS braking on freshly packed snow at -21 °C (Evtykov et al.,
  Transp. Res. Procedia 57, 2021, Tables 2-3, five cars).
- Snow's driving level (2026-11-13, `loose::SNOW_DRIVING` 0.85: the level along the wheel when the slip drives, over
  braking's, on the snow share; ours on the Arctic's crews, the user's target). On the pads (i20, last column above):
  thrust 0.70 → 0.59 g on 117 (0.66 → 0.56 on 101), the start 2.19 → 2.34 s (2.23 → 2.41), braking unchanged; the
  friction ellipse carries it into slides under power, 0.80 / 0.88 → 0.75 / 0.85 g (101 0.78 / 0.85 → 0.73 / 0.82;
  the crews accelerating 0.79 / 0.75), and the circles of 65 / 100 / 200 m 0.76 / 0.79 / 0.84 → 0.75 / 0.77 / 0.81 g.
  Gravel (pad-49) and tarmac (pad-37) byte-identical, 24 runs each. Sweden's crews give no such ratio: it is the
  Arctic's. 0.78 since the speed fall went (2026-11-13; at 0.85 without it 0.63 / 0.60 g and 2.27 / 2.36 s): thrust
  0.58 / 0.55 g on 117 / 101, the start 2.37 / 2.43 s, slides 0.77 / 0.89 g (101 0.75 / 0.86); the Arctic's braking
  under 100 km/h is a lighter pedal than the limit ("Snow's level along the wheel by speed"), so the ratio is the
  thrust at the car's level. 0.85 again since 2026-11-14 (user, on these): the crews' thrust in standing starts
  (path speed from the GPS positions over ±0.5 s, plus the grade and the drag; a scratch reader), 45-70 km/h:

  | | Starts, 45-70 km/h, g | Braking, pedal 90 % or more, 32-50 % of slip, 60-90 km/h, g | Ratio |
  | --- | --- | --- | --- |
  | Arctic 2021 | 0.60 | 0.72 | 0.83 |
  | Sweden 2017 / 2018 / 2019 | 0.59 / 0.54 / 0.62 | - / 0.66 / - | 0.82 (2018) |
  | Finland 2021 | 0.70 | 0.73 | 0.96 |
  | Estonia 2021 | 0.69 | 0.74 | 0.93 |
  | Sardinia, Wales 2019, Portugal, Acropolis 2021 | 0.66 / 0.64 / 0.76 / 0.59 | - | - |
  | The car (i20): pad 49 / 117 at 0.78 / 117 at 0.85 / 101 at 0.85 | 0.77 / 0.57 / 0.62 / 0.59 | 0.81 / 0.77 / 0.77 / 0.73 (κ 0.3) | 0.95 / 0.75 / 0.81 / 0.81 |

  The windows at 22-50 % of spin and 95 % throttle or more (0.59 Arctic, 0.59 Sweden 2018, 0.67 Finland, 0.62 Estonia)
  read gravel 4-10 % under its starts and snow level with them, which made gravel's traction look 20-30 % over its
  crews' and snow's ratio like gravel's (the outside review below): by the starts gravel's car is at its crews' ratio
  and 10 % over Finland's thrust, as over its braking, and snow's was under its crews' ratio. At 0.85 on 117: the start
  2.27 s (2.36), slides 0.79 / 0.88 g at 15-30° of sideslip (0.77 / 0.87 from 15°), circles of 65 / 100 / 200 m 0.80 /
  0.82 / 0.84 g; 101 slides 0.71 / 0.83 g, circles 0.77 / 0.78 / 0.81, the start 2.34 s (Sweden 2017-19 2.21-2.56);
  braking unchanged; gravel (pad-49) and tarmac (pad-37) byte-identical (48 traces).
- The other snow papers read (2026-11-13): combined slip on packed snow (Bruzelius, Hjort & Svendenius, Proc. IMechE D
  228(13) 2014, Fig. 7, fig ±0.5 / ±0.02: VTI's trailer, a winter tyre at 4 kN, the one-brush fit's stiffness 10 / 9 /
  8 / 7 and friction 0.34 / 0.37 / 0.37 / 0.40 at 0 / 0.5 / 1 / 3° of slip angle: one friction in combined slip, as
  the brush's; the studded tyre's snow runs not shown). Lateral on packed snow (Parker et al., J. Terramechanics 46,
  2009, Fig. 9, fig ±0.005; CRREL's Wrangler AT, 0.5 g/cm³, -7 °C): 0.87 of the maximum 0.39 at 7.5°, 0.96 at 12°, the
  maximum near 19°, 0.98 at 26°, 6.1 /rad over 0-1°; fresh snow 5 / 13-15 / 21-23 cm still rising at 15° (0.28 / 0.21
  / 0.15). A measured braking or driving curve on snow (Nakajima, Fig. 5, conditions not given, probably driving; road
  tyres): the peak at 20-30 % of slip, 0.32-0.42 of it at 5 % and 0.61-0.77 at 10 %, 0.40-0.48 at 100 % (snow of 0.3-0.5
  g/cm³, a day after a snowfall); CRREL's simulator curve 0.59 / 0.84 / 0.93 / 0.97 of its level at 5 / 10 / 15 / 20 %,
  flat to lock (Parker Fig. 5). Locked against ABS: on 10 mm of fresh wet snow over asphalt locked is 1.15-1.24 of ABS
  (Eddie, SAE 940724, Tables 2-3, snow tyres, 50 km/h: the locked tyre cuts through to the asphalt), 1.00 on packed snow
  and ice at -40 °C (Martin & Schaefer, SAE 960657, one pair); fresh snow over packed raises the locked stop with depth,
  0.27 at 0.25 cm to 0.39 at 10 cm (their Fig. 14, ploughing), not NGP's packed stage materials. Pacejka's factors on
  snow (Braghin, Cheli & Sabbioni, VSD 44(7) 2006, Figs 7, 17, fig ±0.03; road tyres, Nokian's van at 25 km/h): μx 0.34
  and μy 0.40 of dry, the stiffnesses with them (Kx/μx and Ky/μy within 2 % of dry), lateral rising to a plateau
  (λCy 0.42); weak against the trailer's direct curves (the factors on fixed coefficients, a rig confound). Driving on
  compacted snow (Surkutwar, VT PhD 2025, Fig. 5.13 measured, fig ±0.005; SRTT, ASTM F1805, 5.2 kN, 8 km/h): 0.27 /
  0.32 / 0.34 / 0.363 at 6 / 10 / 20 / 26-30 %, 1.13 from 10 % (brush 1.18 from 10 to 40 %, braking); their FE blank
  rib stays at 0.26-0.27 over 6-30 % where the siped tread rises (simulation): the rise comes from snow in the tread,
  Kusachov's two-stage mechanism (Lic 2016 §4.4, the same model fitting Mz from the force fits). Deep fresh snow in
  combined slip (Lee & Huang, J. Terramechanics 55 2014, Figs 7-8, 12, fig ±0.03; a road car with ABS on an S-curve,
  Fairbanks, 18 cm natural snow, 16 cm sinkage): the front tyre's side force 0.22-0.25 of its load at 8-11° with light
  braking, as Parker's 13-15 cm fresh snow (0.21); their rigid-wheel model with one friction cap (0.41-0.46) on the
  resultant shear covers every lateral point (one friction in combined slip, as Bruzelius); not the stages' packed snow.
- Not read, to obtain: Kusachov et al., Tire Sci. Technol. 47(2) 2019, doi 10.2346/tire.18.460404 (the two-brush
  model's fits per tyre); Strandberg 1998 (66 drivers, studded tyres, ABS on and off on snow and ice); Giessler et al.,
  VDI-Berichte 2014 2007 (side force against snow hardness); Hiroki, JSAE Journal 46(6) 1992 (side force on snow
  against speed); Gnadler et al., ATZ 107(3) 2005 in German (the curves; the English edition has none).
- Rally stud over road stud (context for the level, which rests on the crews): one lap-time comparison, Pirelli
  Sottozero WRC (7 mm) against Ice Zero 2 (1 mm) on an Impreza WRX, about 1.3 times the grip on snow and 2.4 on ice
  (time ∝ μ^-0.5, inferred; journalism, Road & Track 2023); the laws against protrusion stop at 1.7-3 mm (Gültlinger,
  KIT 2015, Abb. 5.1: +23 / +28 % braking / traction per mm on ice; Cantz, HRR 418, Fig. 46).
- Scorecard, snow rows (brush, before → after; ngp 14/19 as before): 17/19 → 17/19. `snow-peak-mu-y` 0.842 → 0.690,
  `snow-peak-mu-x` 0.863 → 0.630, `snow-peak-slip-angle` 14.75 → 12.25°, `snow-car-threshold-decel-50` 0.919 → 0.672 g,
  `snow-car-locked-decel-50` 0.951 → 0.702 g, `snow-car-braking-rally2` (context, Rally2 inferred 0.68 g) 0.875 → 0.663;
  `snow-car-lateral-rally2` 0.858 (MISS, over 0.69-0.85) → 0.699 PASS (the Fiesta Rally2 on 101's r40 circle against
  Sweden's stage times through Finland's ratio, inferred); `snow-peak-kappa` 0.25 → 0.17 (MISS, 0.26 up: the same
  stiffness reaches a lower level sooner); `snow-car-locked-over-abs-80` 1.100 → 1.171 (MISS, 1-1.12; at 50 km/h 1.058 →
  1.084: the soil's own drag is a larger share of a lower level, inferred). With the two stages and no berm, and the
  rows' bands from the trailer data (`snow-long-rising-40` 1-1.25, `snow-car-locked-over-abs-50/80` 1-1.18: a car's
  ABS 0.85 of the peak, a locked tyre 0.93-1.00 of it; the new `snow-peak-kappa-brake` 0.28-0.50): 19/20 (ngp 14/20).
  `snow-peak-kappa` 0.69 PASS (braking 0.29 PASS), `snow-long-rising-40` 1.181 (1.011), `snow-long-c0x` 9.51,
  `snow-car-locked-over-abs-50` 1.110 PASS (ABS at K 0.15 sits below the level now, 0.61 g against locked 0.67),
  `snow-car-locked-over-abs-80` 1.191, MISS by 0.011 (locked 0.69 g, ABS 0.58). With snow's driving level: 20/21
  (the new row counted), `snow-car-locked-over-abs-80` 1.147 PASS, `snow-long-c0x` 9.25 (the driving side's 2-4 % in
  the mean), `snow-car-lateral-rally2` 0.688, MISS by 0.002 (the Fiesta Rally2's r40 circle on the throttle; the row
  inferred from implied grip). At 1.02 of the levels: 20/20 snow rows (`snow-car-lateral-rally2` 0.700 PASS,
  `snow-peak-mu-y` / `-mu-x` 0.704 / 0.643, `snow-car-locked-over-abs-80` 1.158, `snow-peak-kappa` 0.30). At 1.05 of
  those: 20/20 (`snow-car-lateral-rally2` 0.740, `snow-peak-mu-y` / `-mu-x` 0.739 / 0.675,
  `snow-car-locked-over-abs-80` 1.146, `snow-peak-kappa` 0.31). With the speed fall: 20/20 (`snow-peak-mu-x` 0.614 at
  15 m/s, `snow-peak-kappa` 0.29, `snow-car-locked-over-abs-80` 1.109, `snow-car-lateral-rally2` 0.731). With the
  berm 1.05: 20/20 (`snow-car-locked-over-abs-50` / `-80` 1.158 / 1.157, `snow-car-locked-decel-50` 0.667; only those
  and `snow-car-braking-rally2`, context, 0.652 move). Without the speed fall, the driving level 0.78 and the berm
  1.02: 20/20 (`snow-peak-mu-x` 0.675, `snow-peak-kappa` 0.31, `snow-car-threshold-decel-50` 0.710,
  `snow-car-locked-decel-50` 0.724, `snow-car-locked-over-abs-50` / `-80` 1.145 / 1.168). With the soil force held
  from 6 m/s and no berm: 20/20 (`snow-car-locked-decel-50` 0.711, `snow-car-locked-over-abs-50` / `-80` 1.125 /
  1.140; only those and `snow-car-braking-rally2`, context, 0.697 move). With the driving level 0.85: 20/20
  (`snow-long-c0x` 9.48, `snow-car-locked-over-abs-50` / `-80` 1.112 / 1.152, `snow-car-lateral-rally2` 0.740).
- Open after it: the two stages' shares on a rally stud (the road tyre's taken); the gain with speed sideways (the car's
  slides 11 % from 60-100 to 100-160 km/h at 15-30°, the crews' 2 %); along the wheel the crews' 13 % on snow and 19 %
  on gravel from 60-90 to 120-165 km/h at full pedal against the car's 9-10 % (tarmac 5 %; above); Torsby's corners read
  faster than the crews' (0.93 of their speed, above); `experimental` (NGP's tyre) keeps snow at 1.3 times the crews';
  the steering's feel past the peak (a driver's "on rails, then riding on top": the crews' g by sideslip, below, shows
  no force for it).
- Outside review of the snow model (2026-11-14; a fresh agent over the code, the notes and the telemetry, its numbers
  checked here):
  - Slides gain with speed: past the limit at 15-30° of sideslip the car held 0.76 / 0.89 g at 60-100 / 100-160 km/h,
    the crews 0.82 / 0.84 (0.79 / 0.75 under power). The soil force held from 6 m/s (`SNOW_SOIL_SPEED`) takes 3
    points off the fast end and 1 off the slow (0.75 / 0.86). The rest is the driving level, the rear tyres' friction
    ellipse narrow along the wheel under power: with the hold at 6, `SNOW_DRIVING` 0.78 / 0.9 / 1.0 give 0.75 / 0.79 /
    0.83 and 0.86 / 0.88 / 0.90 g, with thrust 0.58 / 0.67 / 0.74 g (the crews 0.56-0.59) and the start 2.37 / 2.21 /
    2.12 s (2.36). `SNOW_LATERAL` lifts both ends (0.92: 0.77 / 0.88; 0.96: 0.80 / 0.91). Straight-line thrust by the
    wheelspin windows wanted 0.78, slow powerslides 0.9-1.0; the crews' starts want 0.85 (next).
  - The driving level is not snow's own, by the crews' thrust in wheelspin windows over their braking (0.82 Arctic,
    0.89 Sweden 2018, 0.92 Finland, 0.84 Estonia). Not so by their standing starts, which read gravel's thrust higher
    (0.83 / 0.82 on snow, 0.96 / 0.93 on gravel): snow's level is its own; 0.85 since ("Snow's driving level").
  - The berm: none (above), its blend fixed (`loose::berm_rise`). The autopilot on RSF 531 (i20, Fiesta WRC, Rally2)
    with both 945.2 / 945.3 / 947.3 s (945.8 / 947.8 / 947.4 before).
  - The phase the two stages hand NGP (the patch's ψ: NGP's tyre noise and its wear past the peak) is the held snow's
    along the wheel since; it was the one patch's, past its peak at about 13 % of slip where the force peaks near 30 %.
  - Not checked: NGP's sideways level on snow falling 12.6 % from 2 to 6 kN (flat in the snow data the reviewer cites);
    loose or wet snow over packed, the studs' wear (not modelled). The scratch readers: `brk_read.py` takes a fixed
    0.955 free rolling ratio; the 1 s windows step 0.2 s, so n is about 5 times the independent samples.
- The crews' g by sideslip (2 s windows as `rally_wot.py`'s, the top 10 % by whole g per bin, whole / across / along
  the car): Arctic 2021 at 100-160 km/h 0.91 / 0.89 / +0.04 at 0-5°, 0.92 / 0.88 / +0.18 at 20-30°, 0.85 / 0.83 /
  +0.03 at 30-45°; Sweden 2017-19 0.86 / 0.84 / +0.04, 0.88 / 0.84 / +0.21, 0.86 / 0.77 / +0.36; Finland 2021's gravel
  1.06 / 1.05 / +0.04, 1.10 / 1.02 / +0.36, 1.00 / 0.88 / +0.53. Snow is gravel's shape at 0.82-0.85 of it: the whole
  g flat to 30°, across falling only past it, the drive along the car growing with sideslip on both (less on snow);
  across from 15° under power 0.70 / 0.71 g, braking 0.76 / 0.78 (gravel 0.81-0.89 / 0.91); no lift windows.

## Implied grip from real stage times

Research (2026-11-09; downloads outside the repository): what grip real Rally2 cars use per surface, from official
times on the official routes, put in the same terms as the game's car-level g. `harness/implied_grip.py`
(definitions in its docstring), per stage `data/implied-grip-stages.csv`, calibration `data/implied-grip-calibration.csv`.

- Data: WRC live timing (stage, split times and split distances, classes RC2/Rally2 and RC1/Rally1, 2018-2026; the
  Red Bull host `p-p.redbull.com/rb-wrccom-lintegration-yv-prod/api/`, api.wrc.com no longer resolves) and
  RallyDataJunkie's routes (`geodir/<event>_<year>.json`, 2022-2026, no elevation; Finland 2021 and Monte-Carlo 2018
  with their WRC+ telemetry). Times: Completed, not assessed. 879 stages with a route: 553 usable (length within 1 %,
  ≥ 3 RC2 times), 122 at 1-2 % (left out of the figures), 173 longer, 31 without RC2 times; no route coarse (median
  vertex spacing 8-34 m). Unusable for length: Monte-Carlo 2023/2024/2026 (+2-8 %), Central European 2023/2024
  (+2-5 %; 2025 one stage), Japan 2022/2025 (+2-12 %), Croatia 2022/2024 (+2-17 %, 2024 SS1/8 drawn as "Part 1"
  only), Kenya 2022/2023, New Zealand 2022, Greece 2023 (three routes 1.7-2.2×). No route: Monte-Carlo and Sweden
  2022, every 2026 event but Monte-Carlo and Sweden, Croatia 2025. Wet and snow cover are not in the timing data; the
  road position is (the start times in `splittimes.json`): `notes/data-hunt.md` "Road position".
- Model: point mass on the route's curvature (σ 15 m), corner speed √(μ_y g_eff/κ), traction/power forward and braking
  backward passes, friction ellipse, μ_x = μ_y; Rally2 1430 kg, 170 kW at the wheels (214 kW × 0.85 × 0.92 over the
  shift band), CdA 0.85, ClA 0.2, 190 km/h; WRC 2017-21 1360 kg, 218 kW, CdA 0.95, ClA 1.0. Implied μ: the μ_y that
  gives the class's best and top-5 median time. Car parameters move it under 1 % each (m 1390-1480 kg, P 150-195 kW, CdA
  0.7-1.0, ClA 0-0.5, rolling 0.6-1.5×); μ_x/μ_y 0.8-1.2 ±3 %; per stage `mu_rss` median 0.035. The level depends on the
  smoothing (SS7 1.40 / 0.89 / 0.64 at σ 5 / 15 / 30 m) and the ellipse (off: -12 %); the calibration uses the same
  choices, so they cancel. σ 15: SS7's μ within 1.5 % with every 2nd-4th vertex dropped (spacing 20 → 103 m), σ 30 falls
  12 %. Grade (telemetry altitude): +0.2 % (Finland) / +0.3 % (Monte, climbs to 940 m), so the routes' missing elevation
  costs under 1.5 %. A line inside ±2-4 m of the route lowers μ 11-19 % with no better fit: not used; the calibration
  takes the line in. The WRC cars' measured drag area (1.56 m² in Finland, [Real stage
  telemetry](#real-stage-telemetry-wrc-gravel)) in place of 0.95 raises their μ 1.5-2.3 % on Finland's SS2 / 7 / 10
  (0.863 → 0.883, 0.890 → 0.905, 0.807 → 0.819), the measured wheel power (226 kW for 218) takes 1 % back: inside the
  calibration's ±10 %, the constants and the CSVs left as they are (2026-11-10).
- Calibration (WRC 2017-21 cars, 5-8 merged 10 Hz drives a stage; `rally_gg.py` definitions; stages over 5 km):
  Finland 2021 (17 stages, gravel): route μ / lateral 1 s p90 1.02 (0.94-1.11), / g-g p95 |lat| 0.83 (0.73-0.90),
  / braking 0.5 s peak 0.92; Monte-Carlo 2018 (15 stages, tarmac with snow and ice; SS9 lat p90 0.41 g): 0.86
  (0.73-0.95), 0.74 (0.60-0.86), 0.81. On the drivers' own GPS line both agree: μ / p90 0.847 and 0.843, / g-g p95
  0.69 and 0.71. The route-based difference is the line: GPS μ / route μ 0.84 in Finland (wide roads, cut corners),
  0.97 at Monte (narrow). So the model maps time to measured g alike on both surfaces, and the transfer to another
  event lies between the two (wide roads: Finland's 0.83, narrow: Monte's 0.74 per g-g p95). The model's speed
  against the telemetry by position: r 0.75 (Finland) / 0.84 (Monte), SS7 p10/50/90 93/133/171 against 91/134/171
  km/h. Rally2 on the same stages: μ 0.93 of the WRC cars' in both rallies (Finland 2021 RC2 top-5 0.84).
- Game in the same terms: on SS7's part that is RSF 524 (10.31 km to the finish), the at-limit autopilot's times
  ([Real stage telemetry](#real-stage-telemetry-wrc-gravel)) give μ 0.46 (ngp Rally2, plan 0.571 g: 0.80 of it) /
  0.47 (brush, plan 0.598 g: 0.79), the real drivers 0.98-1.09. Model μ over the car's limit is 0.79-0.80 in the game
  and 0.83 (route μ / g-g p95) for the real cars: the g-g p95 stands for the car's lateral limit, and the game's
  circle row is that limit.

| Surface | Events (stages) | Rally2 top-5 μ, event medians | RC1 μ | Car-level lateral, μ / 0.83 (/ 0.74) | Game Rally2: circle / threshold braking, ngp; brush |
| --- | --- | --- | --- | --- | --- |
| gravel, Finland 2022-2025 | 4 (68) | 0.838 / 0.850 / 0.833 / 0.889 | 0.89-0.92 | 1.02 g (0.93-1.15 over the stages' ratios; 1.13) | 0.571 / 0.826 (80 km/h); 0.664 / 0.840 |
| gravel, all | 32 (388) | 0.721 (Kenya 0.42-0.48, Sardegna 0.57-0.61, Greece 0.66-0.74, Portugal 0.72-0.74, Estonia 0.68-0.75, Chile 0.76-0.79, Latvia 0.79) | 0.47-0.92 | 0.87 g | as above |
| snow, Sweden 2023-2026 | 4 (64) | 0.704 / 0.627 / 0.620 / 0.605 | 0.67-0.74 | 0.75 g (0.73-0.85 over the years, 0.69-0.85 over the ratios; 0.84) | 0.48 / 0.875 (50 km/h); 0.55 / 0.922 |
| tarmac | 11 (87) | 0.880 (Croatia 0.74-0.88, Japan 0.79-0.91, Belgium 0.81, CER 2025 0.98, Spain 1.09, Canarias 1.16) | 0.79-1.19 | narrow (Croatia, Japan, Belgium) / 0.74: 1.0-1.2 g; wide (Spain, Canarias) / 0.83: 1.3-1.4 g | 1.19-1.28 (r40, map 85, every physics) / 1.31 (100 km/h); 1.27 |
| mixed, Monte-Carlo 2025 | 1 (14) | 0.748 (0.49-0.83) | 0.81 | 1.01 g (/ 0.74) | |

Per stage (CSV): best and top-5 times, μ for both, `split_mu` (sections between splits: p10-p90 within an event
13-40 % either side of its median, so the sections mix road character with grip and do not separate them), the sensitivity
moves, the direction, the RC1 μ beside.

- Answer (Rally2, car level, uncertainty from the calibration's transfer ±10 % and the stages' spread): gravel on
  Finnish roads about 1.0 g (0.93-1.15), snow (Sweden) about 0.75 g (0.69-0.85), tarmac 1.0-1.4 g by road. The game
  side of this table (gravel and snow circles 0.571 / 0.664 and 0.48 / 0.55) is RSF 345's sloped circle, terrain and
  not grip: in the same terms on a flat circle the game is 0.86-0.90 of the real on gravel, above it on snow, in
  range on tarmac ([Car-level grip in the same terms](#car-level-grip-in-the-same-terms)). Real ratios inside one
  calibration: snow over gravel 0.74 (0.68-0.85 by year), tarmac over gravel 1.0-1.4. Braking through the 0.5 s peak ratio (0.92 / 0.81): gravel 0.92 g, snow 0.68 g, tarmac 1.09 g real, against the
  game's threshold rows above (the model's μ_x = μ_y makes this weaker than the lateral).
- What moves it most: the line (road width): Finland's against Monte's ratio is 10 %, the stages' ratios ±10 %;
  then μ_x/μ_y ±3 %; the car's parameters under 1 % each. Not covered: the real lateral g includes road camber and
  ruts the cars lean on (the game's flat circle has none; RSF 345's lies on a slope, [Car-level grip in the same
  terms](#car-level-grip-in-the-same-terms)); one calibration rally per surface, both with WRC cars, not
  Rally2; no snow telemetry (Sweden takes Finland's ratio, Monte's gives +11 %).
- Level: no recommendation; the gaps in the same terms are in [Car-level grip in the same
  terms](#car-level-grip-in-the-same-terms). The level is the user's decision.

## Car-level grip in the same terms

Research (2026-11-09, main 9158d147): the game's Fiesta Rally2 against real Rally2 in accelerometer terms. Tools:
`harness/car_grip.py` (circles: kinematic v²/R, `glat` over the same 1 s, path g, sideslip), `limit_pace.py --surface`,
`rally_gg.py stats --speed-lag`, the brush's grip × F (now `--tyre-tuning SURFACE=F`, "Experimental tuning"; at 1,
traces byte-identical). Runs and scripts outside the repository. ngp / experimental-brush.

- RSF 345's r40 circle (the old gravel row, the snow circle under 101) lies on an 11.9° (21 %) slope: z 9.6-24.5 m
  over the lap (plane fit, rms 0.5 m); the hold covers 30-180° of the lap and ends running downhill at ~13.5 m/s
  whatever the surface or level (material 17: 0.47 / 0.55 g; brush grip × 0.8-1.2: no latch, 0.69, 0.66, 0.56, 0.53;
  tyre 3 in place of 345's damp tyre 4: 0.57 / 0.57). Its 0.571 / 0.664 g is terrain and controller, not grip. Flat
  (`limit_pace` `gravel-flat`, `snow`, `tarmac`): now the pads; the figures here are map 85's (z 3.4 m all round) as
  gravel 17 with the dry gravel tyre, snow 101 with the snow tyre and tarmac 37, on the tarmac set-up; 345's damp tyre 4
  there reads 3 % under tyre 3 (0.936 / 0.935).
- Flat r40 circles, Fiesta Rally2, kinematic / glat / glat ÷ kinematic: gravel 0.971 / 0.920 / 0.95 and 0.955 / 0.877
  / 0.92; snow 0.952 / 0.893 / 0.94 and 0.982 / 0.900 / 0.92; tarmac 1.282 / 1.181 / 0.92 and 1.327 / 1.186 / 0.89
  (before T55's limit hold; after it 1.334 / 1.254 and 1.333 / 1.234: "Why the flat r40 tarmac circle
  lost it"). glat ≈ the path's own v²/r (0.98-1.01): the row overstates an accelerometer by 5-11 % because the car
  runs 1-3 m wide of the commanded radius; roll and sideslip (β 7-9° ngp, 11-14° brush) cancel. r25 / r40 and ramps 0.2-0.8
  move it ±3 % (gravel kinematic 0.95-1.00, glat 0.86-0.92; tarmac 1.22-1.37 / 1.14-1.21); r60 does not fit the pad.
- At the flat gravel limit all four tyres run at 0.93-1.02 of NGP's own peak at their load (`limit_frames`): ngp
  fronts 1.01-1.02, rears 0.96-1.02, Σ|F|/ΣFz 0.872 against Σμ(Fz)Fz/ΣFz 0.873; brush fronts 0.99-1.02, rears
  0.93-0.95 (0.844: 3 % left at the rear). The earlier "front-limited, 0.9 of the peak" was the slope. A test holding
  a rear slip angle is not needed: the steady circle already saturates the car.
- At-limit runs (plan = factor × the RSF 345 limits; factor `fLAT bBRAKE`; clean = finished, no recovery, off < 3
  m): 524 gravel ngp f1.3 b0.8 (7.28 / 6.48 m/s²) 296.3 s, faster than f1.0's 314.9 by trading braking for lateral
  (f1.5 b0.8 287.1 s at 4.0 m off); brush f0.9 310.4 s, none faster clean (f1.1-1.2 b0.8 299-300 s at 3.9-4.3 m off).
  562 tarmac (tarmac limits 1.28 / 1.33 g circle, 1.30 / 1.32 g braking) ngp and brush f0.75 b0.6 719.9 / 705.9 s
  (f0.8 up: recoveries or rolls). 422 snow f1.0-1.6 b0.8 all clean and still faster at the top (ngp 621 → 564 s,
  brush 581 → 508 s) with lateral p90 0.28 / 0.39 g: the autopilot's other guards set the pace there, not the plan
  (not diagnosed; 531 not run).
- At-limit statistics (`rally_gg.py stats`; Finland 2021 SS7 telemetry medians in brackets): 524 braking 16 longest
  0.58 / 0.58 g (0.60), peak 0.5 s 0.71 / 0.76 (1.00), lateral 1 s p50 / p90 / p99 0.34 / 0.57 / 0.69 and 0.31 /
  0.52 / 0.68 (0.40 / 0.89 / 1.25), g-g p95 |lat| 60-90 / 90-120 / 120-150 km/h 0.70 / 0.56 / 0.45 and 0.64 / 0.49 /
  0.39 (1.04 / 1.07 / 1.14). 562: braking 0.80 / 0.82, peak 1.04 / 1.08, lateral 0.37 / 0.87 / 1.09 both, g-g |lat|
  30-60 / 60-90 / 90-120 1.10-1.14 / 0.93-0.99 / 0.74-0.76. 422: braking 0.61 / 0.63, lateral p90 0.28 / 0.39.
- On 524's hardest moments (top 5 % of 0.5 s |glat|, 0.57-0.61 g) the tyres work at 0.74-0.80 of their peak (a wheel
  ≥ 0.95 in 21-53 % of them), 0.55-0.58 at the median: the stage pace leaves ~25 % at the corners and the whole step
  from 0.57 to the circle's 0.92 g, the driver's (line, plan, steering), not the tyre's.
- The speed channel's bias: a first-order lag on the game's speed lowers the 16 longest events' decel by 17 / 31 %
  (gravel, τ 0.3 / 0.5 s), 10 / 21 % (tarmac), 13 / 26 % (snow); the 0.5 s peak (accelerometer) is unchanged. The
  WRC+ speed's own lag is unknown (it integrates to the GPS path; `accy` trails it by 0.5 s), so the real 0.60 g is a
  lower bound by up to that much.
- Times in implied μ (`implied_grip.py` on the same routes, Rally2 car): 524 = SS7 from 10.31 km: Evans 206.7 s μ
  1.089 (WRC), a Rally2 at × 0.93 μ 1.013 = 220.9 s; game (race time less 5 s for the spur) ngp 291.3 s μ 0.52,
  brush 305.4 s 0.47, default autopilot 0.36-0.37. 562 = Canarias SS14 (as drawn, direction unchecked): Rally2 543.1 /
  547.6 / 548.0 s μ 1.11 / 1.09 / 1.09; game 719.9 / 705.9 s μ 0.58 / 0.61. Snow: no route for Sweden 2018 or the
  Arctic 2021. Stage μ over the flat circle's glat: game 0.49-0.57 against the real 0.83 (Finland) / 0.74 (Monte).
- Class (flat circles, kinematic g, ngp / brush): gravel Fiesta Rally2 0.971 / 0.955, GR Yaris Rally2 0.973 / 0.978,
  Fiesta R5 0.958 / 0.943, Polo GTI R5 0.957 / 0.940, Fiesta WRC 2019 0.990 / 0.978, i20 Coupe WRC 2020 0.991 / 0.978;
  tarmac 1.24-1.28 / 1.29-1.33 Rally2/R5, 1.27 / 1.31-1.33 WRC; snow within 3 % of gravel. Rally2 over WRC 0.97-0.98
  (ngp) and 0.96-1.00 (brush) on gravel, 0.97-1.01 on tarmac, against the real 0.93. The wide NGP spread (Fiesta WRC
  0.749, i20 0.587) and the brush's Fiesta WRC 0.423 (a 3.3 s hold) are RSF 345's slope (hold lengths 3-19 s); flat,
  the six cars lie within 5 %, so no tyre, setup or aero value is needed to explain it; at the circle's 70 km/h the
  WRC cars' extra downforce over the Rally2's is ~1 % of the weight and their power does not act. Fix: the scored row
  reads the flat circle (done).
- Aero (2026-11-09): NGP's downforce (`rbr_physics::car_body::downforce`) is the car's `FrontDownforce_NGP` /
  `RearDownforce_NGP` at 150 km/h on the square of the speed along the car's axis (+0x15f8), so cos²β with sideslip
  (-7 % at 15°), the split fixed; the drag (`car_body::drag`) is Cd·A on the velocity, yaw-free. Fiesta Rally2 (RSF
  `common.lsp`): 1395 + 1705 N (ClA ≈ 3.0 m², 45 % front), Cd·A 0.78 m², 1431 kg: 22 % of the weight at 150 km/h,
  4.8 % at the gravel circle's 70 km/h and 6.4 % at tarmac's 81 (Fiesta WRC 2019: 1800 + 1900 N, 27 % at 150). Two
  hand drives of 524 (`replay_gg`'s traces, 1 s means) carry ΣFz +2.4 / +3.8 kN from 12-20 to 32-40 m/s (the
  downforce alone +1.9; the rest the road's compressions).
  So ~4 % of the gravel circle's g and ~5 % of tarmac's is downforce (estimated: the load × car_pace's `AERO_GRIP`
  0.86); the real Rally2 figures carry little at those speeds, and `implied_grip.py`'s Rally2 (ClA 0.2, swept 0-0.5)
  read on game times credits the game's downforce to its μ. No published Rally2 downforce found. Dominy & Richardson
  (SAE 2004-01-3508, Durham; 20 % generic 2004 WRC model, moving ground, rear wing): datum ClA 0.75 m², Cd·A 0.85 m²
  (Table 2: −2050 / 2333 N at 67 m/s, 1300 kg), a quarter of NGP's Rally2 downforce. With yaw (Fig. 10, 14, read ±10
  %, moving ground, clearances 8-14 mm model scale): at 15° drag +35-60 %, total downforce −20-40 %, the front's
  −80-100 % (at 14 mm gone), the rear's about unchanged: the centre of pressure moves back; a fixed ground shows much
  less. Their lap simulation (Table 3's 2.08 km stage, 78.2 s loose, loose μ = half of tarmac's by assumption): zero-yaw
  aero makes the time 0.2 s fast at 9° body slip, up to 0.4 s (tarmac) / 0.3 s (loose) at 15° (Fig. 18), steady state
  only. Not in ReRBR (any physics): a sliding car keeps its front downforce and its drag.
- Aero with sideslip, a prototype (2026-11-10, `--aero yaw` with an experimental profile, off by default;
  `rbr_step::car_body::aero_model` on NGP's downforce update): my read of D&R's Figs 10 and 14 (model N at 0 / 15°, 8 /
  11 / 14 mm): front lift -1.30 / -0.25, -1.05 / -0.15, -0.85 / +0.05, about linear; rear -1.4, -1.7, -2.0 to -1.8;
  drag 2.85, 3.45, 3.8 to 4.4-4.6 (+54, +30, +21 %). So the front downforce × max(0, 1 - β/17°), the rear NGP's, the
  drag × (1 + 0.35 β/15°) held past 15° (no data there; a guess). `handling.py`, experimental-brush, 140 km/h,
  without / with: gravel pad ramp steer peak g Fiesta Rally2 1.126 / 1.073, Fiesta WRC 2019 1.145 / 1.155 (sideslip
  at the peak 20 / 39°), sine dwell g -2 to -10 % from 0.3 of lock up, lowest spinning amplitude WRC 0.75 / 1.0,
  Rally2 0.55 / 0.55; tarmac ramp 1.461 / 1.437 and 1.424 / 1.406 (sideslip 3.5°), lowest spinning amplitude WRC
  0.4 / 0.3, Rally2 0.3 / 0.3; at 110 km/h on gravel within 3 %. Not decided: one model test of a 2004 car at tarmac
  clearances, on files with four times its downforce.
- The same pads without it (experimental-brush): ramp steer peak g at 140 km/h over the r40 circle's (70 / 82
  km/h): gravel 1.145 / 0.974 (WRC), 1.126 / 0.967 (Rally2) = 1.17; tarmac 1.46 / 1.33, 1.42 / 1.34 = 1.06-1.10.
  The real telemetry's g-g p95 |lat| at 120-150 over 30-60 km/h (`data/rally-telemetry-gravel.csv`, medians):
  Finland 2021 1.24 (0.96-1.43 over 8 drives), over 60-90 km/h 1.15; Wales 2017 1.01 and 0.93. A bin's p95 is a
  lower bound of the limit and Finland's fast corners are cambered, so the files' downforce is not contradicted;
  D&R's level (a quarter) would give +5 %. A CFD of the 2008 Impreza S14 WRC (DynaRace blog, k-ε, no cooling flow;
  weak) gives 1948 N at 160 km/h, ~1.7 kN at 150: the files' 2006 WRC cars carry 1.61-1.95 kN.
- The devices' drag (2026-11-10, `wings` in `--aero`; in both experimental profiles' `wings+downforce` since 2026-11-11,
  user; `aero_model::wing_drag_factor`): the drag area gains 0.074 × (the file's downforce area)², the form of induced
  drag, set on the telemetry's 1.74 m² for the 2017-21 cars ("Full throttle on straights": file 0.81 m², downforce area
  3.54 m²). The rule on the other files: WRC 2006 0.82 and 1.08 m² (D&R's 2004 model 0.85), Fiesta Rally2 1.30, Polo R5
  1.04, S2000 0.90, Group N +0.03, Fiesta RS WRC 2014 1.22 (Deutschland 2016 leaves 1.16-1.34 with the power assumed;
  its pad run with it 0.423 / 0.317 / 0.239 / 0.202 / 0.165 g against the real 0.347 / 0.267 / 0.200 / 0.166 / 0.134:
  the experimental engine's power over), nothing without downforce. i20 Coupe WRC 2020, experimental, without / with
  (real): pad-tarmac 4th 110-120 km/h 0.492 / 0.461 (0.384), 6th 150-160 0.342 / 0.270 (0.214), 170-180 0.267 / 0.173
  (0.143), 180-190 0.231 / 0.128 (0.072); pad-gravel 6th 150-160 0.323 / 0.247 (0.182), 170-180 0.244 / 0.150 (0.108);
  `rally_wot.py fit` reads 1.82 m² on tarmac, 1.64 on gravel; what is left is the experimental engine's 10 %. Top speed
  without / with, tarmac and gravel: i20 202.2 / 199.4 and 200.6 / 196.8 km/h (real 196-202), Fiesta Rally2 177.5 /
  175.8 and 192.7 / 189.6, Polo R5 182.6 / 181.6 and 181.6 / 180.2. RSF 524 with the autopilot (80 km/h mean): i20 344.9
  / 346.6 s, Rally2 347.2 / 348.4. Pad-tarmac 100-150 and 150-180 km/h, s, without / with: WRC 2019 3.34 / 3.77 and 2.82
  / 3.97 (real, from the bins: about 4.1 and 4.9); GR Yaris Rally2 4.26 / 4.76 and 4.15 / 5.99; Polo R5 4.43 / 4.70 and
  4.30 / 5.29; WRC 2006 3.96 / 4.08-4.12 and 3.44-3.73 / 3.68-4.15; S2000 4.35-4.40 / 4.50-4.55; Group N, R4, RGT and
  kit cars within 0.1 s; 0-100 km/h within 0.07 s on every car. The throttle lifted in gear ("Throttle lifted in gear"),
  experimental with it: 4th 60-80 km/h 0.077 g, 5th 60-80 0.079, 5th 80-100 0.084, 6th 80-100 0.091, 6th 100-120 0.110,
  against the real 0.09 / 0.085 / 0.105-0.132 / 0.090-0.101 / 0.145 and 0.064 / 0.061 / 0.064 / 0.064 / 0.075 without.
  One class measured, Rally2 and R5 by the rule alone; damaged aero parts keep this drag. Since (the fit on five more
  tarmac events, "Full throttle on straights"): the seven events read 1.47-1.76 m², median 1.66, so the 1.74 the
  constant is set on is the top of them and the game's own fit with it reads 1.82; 0.063 in place of 0.074 would put
  that fit on the median (not changed, the figures here are at 0.074).
- The downforce's level (2026-11-11, `downforce` in `--aero`; in both experimental profiles' `wings+downforce`, user
  2026-11-11; `aero_model::DOWNFORCE`): half the file's downforce on both axles, the balance kept; the wings' drag stays
  on the file's figure. The measure is hard straight braking against the dynamic pressure q (as under Tarmac: 0.5 s
  windows, brake channel 80 % up, each 20 km/h bin's median from 60 km/h, the line a0 + k q through them, downforce area
  (k m g - CdA) / a0 at 1390 kg, which a driver holding a fixed share of the limit does not move; scratch analysis). The
  nine tarmac rallies of 2017-21 with their drag of 1.74 m² read 1.34 (España 2021), 1.47 (Deutschland 2019), 1.30
  (Croatia 2021), 1.38 (Ypres 2021), 0.92 (Monza 2021), 1.05 (Corse 2019), 3.13 (Catalunya 2019's tarmac days), 1.33 and
  1.29 m² (Deutschland 2017, 2018): median 1.33, by the bins' p75 1.43, by their p90 1.51. The game's i20 Coupe WRC 2020
  on pad-tarmac from 166 km/h (`brake_test.py`, threshold κ 0.15 and 0.2, ABS 0.12 and 0.15; file 3.54 m²) reads
  1.95-2.80 (experimental) and 2.60-3.02 (experimental-brush) with its drag of 0.81, 1.66-2.65 and 2.48-3.06 with
  `wings` at 1.74, and 0.93-1.23 (one run -0.24) and 0.95-1.70 (mean 1.37) with `wings+downforce`. The r40 / r65 / r100
  / r160 circles' limit without / with `wings+downforce`: experimental-brush 1.25 / 1.20 g at 81 km/h, 1.36 / 1.28 at
  107, 1.48 / 1.35 at 136, 1.66 / 1.42 at 180; experimental 1.27 / 1.23, 1.37 / 1.29, 1.47 / 1.33 (r160 with it is out
  of power at 167 km/h): the gain from 81 to 136 km/h goes from 16-18 % to 8-12 %, against the real apexes' flat p90.
  Weak: one class and one measure with a rally-to-rally spread of 0.9-1.5 (one at 3.1); a tyre losing 3 % of its
  friction from 80 to 150 km/h would hide 0.65 m²; no published figure found. The measure does not work on gravel (the
  speed channel is the wheels', which slip 15-30 % in hard braking there); pad-gravel's slope with `wings` /
  `wings+downforce` is 2.2-2.9 / 2.1-2.6e-4 g/Pa (experimental-brush), within the runs' spread.
- Sustained cornering by speed, the hardest windows (2026-11-11; scratch: 1 s windows of the accelerometer's median, the
  highest per 3 s of a drive, 853-3023 a band and event; p99 and the mean of the 20 highest at 60-80 → 140-170 km/h).
  España 2021 1.64 → 1.55 and 1.77 → 1.65, Catalunya 2019 1.51 → 1.45 and 1.54 → 1.50, Corsica 2019 1.45 → 1.47 and 1.54
  → 1.50, Monza 2021 1.49 → 1.40 and 1.61 → 1.56, Deutschland 2019 1.32 → 1.40 and 1.42 → 1.57, Croatia 2021 1.34 → 1.45
  and 1.39 → 1.53, Ypres 2021 1.28 → 1.36 and 1.30 → 1.43: -7 to +11 % over the range (median +1 % by the p99, -3 % by
  the 20 highest), the four grippy rallies falling 3-7 % and the three others gaining 6-11 %. The game's circles with
  the profiles' aero gain 12 % from 81 to 136 km/h and 18 % to 180 (brush; NGP's tyre 8 % to 136; "The downforce's
  level" above), of which half the file's downforce gives 6 % to 136 on NGP's load exponent; the braking's 1.3-1.5 m² in
  its place would take 1 % off. In level the game's 1.20-1.23 g at 81 km/h is under every rally's p99 there (1.28-1.64)
  and its 1.38 at 155 inside them (1.36-1.55), on a channel whose scale is uncertain by 15-20 % (the unit checks above):
  the trend is what this reads, a gain with speed in the game that the real cars do not show. Not changed: a crew's
  margin in fast corners is not known, and a tyre's dry peak holds with speed (TRL).
- Braking between cars (2026-11-10; `brake_test.py`, pad-tarmac, 100-0 km/h declutched, mean g, best threshold / ABS
  at κ 0.15): Alpine A110 Rally (500 N at 150 km/h) ngp 1.20 / 1.23 (32.7 / 31.9 m), brush 1.21 / 1.25; Fiesta Rally2
  (3100 N) ngp 1.32 / 1.32 (30.0 / 29.8 m), brush 1.31 / 1.33. NGP's tyre tables are the same for every car and the
  file's tyre width does nothing (Alpine fronts 205 to 235 mm: no change); at 32 km/h in the ABS runs both cars hold
  1.26-1.27 g, so the 7-9 % between them is the file's downforce. With `--tyre-tuning tarmac=1.1` the Fiesta's brush
  gives 1.42 / 1.46 g and 1.45 g on the r40 circle (1.31 at 1.0).
- Steady drift in a model, no measurement (Chaichaowarat & Wannasuphoprasit, SAE 2013-01-0001; RWD single-track
  model, no load transfer, 1250 kg, Table 1; MF fits of a P225/60R16 from Nicolas-Comstock 1972, Table 2, which give
  μ_y peak 0.98 at 9°, μ_y(30°)/peak 0.85-0.86, locked/peak 0.81, peak κ 0.15: NGP's shape, inside the tarmac band):
  the speed is nearly flat in sideslip (Fig. 6, read ±0.3 km/h): r10 m 34.0 km/h at β 4°, ~33 at 20°; r22 m 50.2 at
  β 15° (counter-steer, the best), 49.8-50.2 over 5-20°; ~0.90 g both; counter-steer from β 13° / 11.5° (Fig. 5),
  rear κ 0.2-0.33 at 15-20° (Fig. 7). With a tyre that keeps ~0.85 at 30°, a steady slide costs ≤ 3 % of speed.
- Brush grip × F on the flat circles (glat at F 0.8 / 0.9 / 1 / 1.1 / 1.2): gravel 0.709 / 0.783 / 0.877 / 0.960 /
  1.038, snow 0.711 / 0.814 / 0.900 / 0.978 / 1.029, tarmac 0.940 / 1.069 / 1.186 / 1.329 / 1.452: 0.82 g (gravel,
  snow) and 1.3 g (tarmac) per unit F, near proportional.
- Answer (accelerometer g at the car's limit; real from [Implied grip](#implied-grip-from-real-stage-times), its
  ±10 % transfer and the stages' spread): gravel real 1.02 g (0.93-1.15) against 0.92 (ngp) / 0.88 (brush): 0.90 /
  0.86 of the real (0.76-0.99). Snow 0.75 (0.69-0.85) against 0.89 / 0.90: 1.19 / 1.20 (1.05-1.30), the game above.
  Tarmac narrow 1.0-1.2, wide 1.3-1.4 against 1.18 / 1.19: in range. The stage pace (μ 0.47-0.52 against 1.01 on
  524) is the autopilot's, not the grip's. The factor on the brush's μ that reaches the real Rally2 (circle as driven):
  gravel 1.17 (1.07-1.33), snow 0.82 (0.75-0.94), tarmac 0.86-1.01 narrow, 1.09-1.17 wide; driven well (the rear's
  3 % used) gravel 1.14, snow 0.80. ngp from the brush's slope (estimated): gravel 1.12. Measurements, not a level
  change: the level is the user's decision.
- Croft-White (PhD, Cranfield 2006, read from the CORE copy): the 0.6-0.7 g is "peak lateral accelerations" from team
  telemetry, a body-mounted accelerometer with no roll compensation, Ford Focus WRC test runs on a very wet, loose
  gravel road near Malaga (February 2005, 14 runs, 60-140 km/h, two drivers' runs plotted), quoted in §4.5.2 as a
  check on the bicycle-model tyre forces; tarmac (dry, Barcelona 2006) ~1.4 g. Not a steady dry limit:
  `gravel-car-lateral-g` keeps the road cars' 0.43 as its lower bound, no upper bound, on the flat circle; the RSF 345
  run is context (`gravel-car-lateral-g-rsf345`). Context rows (not scored): `tarmac-car-lateral-rally2-narrow` /
  `-wide` (flat circle glat; the game's 1.23-1.25 g lies between the two event groups), the braking rows
  (`*-car-braking-rally2`, weak: μ_x = μ_y and a 0.5 s peak against a stop's mean), `car-class-ratio-rally2-wrc`
  (none: two cars).
- Scored against real Rally2 (2026-11-09): `gravel-car-lateral-rally2` (0.93-1.15 g) and `snow-car-lateral-rally2`
  (0.69-0.85 g) on the flat circle's glat; the level's reference for a rally tyre. CW's ≲0.67 and 50-60 % come from a
  very wet, loose road, so `gravel-peak-mu-y` and `gravel-over-tarmac-peak-mu-y` keep only their lower bounds (road
  and AT tyres, CW). After T55's hold, ngp / brush: gravel 0.916 / 0.923 g (MISS, 0.90 of the real), snow 0.885 /
  0.889 g (MISS, 1.18 of it), tarmac 1.254 / 1.234 g; gravel over tarmac on the circles 0.73 / 0.75 against 0.72-0.82
  (implied μ, Finland over Spain and Canarias).
- A player's drive in these terms (2026-11-09): `harness/replay_gg.py REPLAY.rrp... [AUTOPILOT.trace...] --out DIR`
  (a copy of the launcher's `.rrp`; the header names the physics, car and stage) runs the replay with
  `--replay-trace` and `--tyre-probe` (every 144 steps) and prints time, km, outside assistance, the largest distance
  off the driveline (the car's parameter on the `.trk` spline), rally_gg's braking and lateral figures (glat and
  kinematic) and each wheel's |F|/Fz over `limit_frames`' peak at its load (hardest 5 % by Σ|F|/ΣFz / median). A
  replay stays exact on any build whose physics matches the drive's (621 brush of 2026-11-08 22:28 on main 5f4c3209:
  all 346920 frames equal); otherwise it stops at the first differing frame (a Falstone brush drive of 13:37, before
  that day's brush changes: frame 22931) and the figures cover the frames before it. Autopilot 562 at f0.75 b0.6, ngp
  / brush: wheels 0.98/0.98/0.93/0.92 and 0.98/0.98/0.94/0.93 of their peak in the hardest 5 %, 0.53-0.60 at the median.

## Rolling resistance

- What NGP applies: a torque on the wheel, `-(patch_length · RollingResistance / 2) · Fz · sliding_weight · sgn(ω)`
  (`tyre::forces::rolling_torque`; kept under the brush), the material's `RollingResistance`: tarmac fine (37) 0.04,
  gravel (17 / 9 / 1) 0.060 / 0.065 / 0.070, snow (101) 0.08, ice (116) 0.02 (`--tyre-probe` `surface:`). Over the
  radius that is 0.0089 Fz on tarmac (patch 0.14-0.16 m, R 0.315 m), 0.020-0.028 on gravel (the patch lengthens as
  the tyre sinks 9-25 mm), 0.027 on snow, 0.0044 on ice. The soil's drag (`soil_op`) is 0 rolling straight.
- Car level (`harness/coast_test.py`: the brake test's declutched run with a pedal rounding to 0, the coast from 60
  to 10 km/h cut into 10 m pieces, each piece's energy loss less the grade, corners over 0.5 m/s² left out, the drag
  ρ Cd A / 2m of the car file held, the median), Fiesta Rally2, ngp / experimental-brush (2026-11-08): tarmac RSF 568
  0.0066 / 0.0065, gravel RSF 345 0.0180 / 0.0179, snow map 10 0.024 / 0.023, ice (568 on 116) 0.0025 / 0.0022;
  spread of the pieces 0.0004-0.0018. Less the drag, tarmac stays flat 0.006-0.0075 from 5 to 26 m/s, and a free
  a + b v² fit from 100 km/h gives b 0.30e-3 /m against the car file's 0.32e-3 (body mass, ρ at 90 m): the drag is
  the file's. The car's level sits 0.002-0.003 g under the torque's Fz share on every surface (0.74 of it on
  tarmac, 0.57 on ice); not traced.
- At speed under power (2026-11-10; `rally_wot.py table`, the 2017-21 World Rally Cars' median level acceleration at
  full throttle per gear and speed, [Real stage telemetry](#real-stage-telemetry-wrc-gravel)). Gravel less tarmac (the
  mean of España 2021 and Deutschland 2019), g, in 5th at 130-140 / 6th at 150-160 / 6th at 170-180 km/h: Finland -0.039
  / -0.039 / -0.041, Estonia -0.043 / -0.046 / -0.061, Portugal -0.045 / -0.044 / -0.046, Sardegna -0.049 / -0.057 /
  -0.048, Acropolis -0.071 / -0.059 / -0.062 (2021; 270-1900 samples a cell). Finland's and Estonia's samples lie at
  120-140 m, the tarmac rallies' at 390-530 m and the other three's at 690-710 m, and the tarmac fits show no power lost
  to altitude from 50 to 530 m (221-234 kW on seven events, no trend), so the first two are the cleaner. The game's i20
  Coupe WRC 2020 flat out, gravel pad less tarmac pad, the same cells: ngp -0.014 / -0.020 / -0.021 on 9 mm, -0.023 /
  -0.027 / -0.029 on 17.5 mm, -0.027 / -0.034 / -0.035 on 25 mm; experimental-brush -0.011 / -0.017 / -0.016, -0.018 /
  -0.026 / -0.028, -0.029 / -0.034 / -0.036. So gravel takes 0.04-0.05 g from the real cars' acceleration, flat with
  speed as a force on the weight is, and half that in the game at 9 mm, two thirds at 17.5 mm (the depth of Finland's
  wheel slip), three quarters at 25 mm. Not all of it is the road: a gravel car's second spare and guards (3 % of the
  mass would be 0.008 g here; not known) and its ride height add to the real figure, and the telemetry's speed is the
  wheels', which takes 0.005 g off it. What is left over the game, 0.01-0.02 g, is as large as the coast-downs' whole
  gravel figure below (0.016-0.02, at low speed and without drive): recorded, no model change (no source says whether
  speed, the roughness or the drive adds it).
- Published (`data/tyre-targets.csv`, `coast:SURFACE:crr`): road cars coasting on Swedish roads Cr = 0.00912 + 2.1e-5
  IRI v + 0.00172 MPD at 8 °C (VTI 748A 2012 p. 60), 0.0101-0.0135 smooth to rough at 15 m/s; EU label C1 class A ≤
  0.0065 on the ISO 28580 drum; gravel 0.016 (Team O'Neil dry) and 0.018 (MPG, 0.64 cm pea stone on recycled asphalt),
  0.16 in pea stone over 20 cm (ERDC/CRREL TR-10-11, text), rolled gravel 0.02 (Bosch); fresh snow 11-22 cm, snow alone,
  leading tyre 0.024-0.127, trailing 0.017 (CRREL 95-7 Table 3); hard-packed snow near the hard surface's (VTI 971A); no
  car coast-down on ice found (the ice band is the VTI model with no texture, inferred). Gravel and snow PASS, tarmac
  0.0066 just under the inferred 0.007 floor, ice 0.0025 against 0.007-0.013 (weak data: NGP's 116 halves tarmac's
  RollingResistance).
- Physical car (`rerbr-tyre-model`'s `wheel::Brush`, not the experimental hook): rolling resistance is the tyre's
  moment on the wheel, `Force::rolling_moment` = `-coeff · Fz · R` opposing the spin (smoothed to zero at
  standstill), which `rerbr-car-physics` adds to the wheel torque; it is not a force on the car (as a car force it
  spun the wheel up through `-R · F` until the brush cancelled it, and the car coasted with ~none). The coefficient
  is per compound and material class (`wheel::ROLLING_RESISTANCE`, 2026-12-12: gravel 0.018, CRREL TR-10-11's MPG
  coast; snow 0.015, a guess inside 0.010-0.030; rock 0.02, HDM-4's cobbles 2 × paved; grass 0.05, class 5 on soil
  (`soil_depth > 0`, `wheel::GRASS_ROLLING`), Pytka's grass airfield; the fallback and ice tarmac's; on pad-gravel the
  physical car's coast crr is 0.0175-0.0198 against NGP's 0.018-0.021). Tarmac's is 0.0095 (was 0.0065, the label's
  class A): a soft rally tread, label class D 0.0091-0.0105 (`notes/vehicle-dynamics-evidence.md`); `rbr-tyre`'s `brush_compound` takes the same
  figure, NGP's tyre tables stating none (its `RollingResistance` is the surface material's, kept in NGP's step
  outside the patch forces, so the experimental profiles are unchanged). Unit test: a free-rolling wheel under load
  decelerates at the coefficient (`wheel::tests`). Six-car closeness coast (plain pairing, before/after): fitted
  held-drag crr median ours 0.0019 → 0.0081 against NGP 0.0064, coast pass 0/18 → 4/18 (crr, crr_free and b_free
  together); the +0.0062..0.0065 each car gained is the coefficient, and the gap left is the car's pre-existing
  residual (`b_free` unchanged, median ours 0.00038 against NGP 0.00032).
  Speed term (2026-12-16, `wheel::ROLLING_SPEED`, `BrushCompound::rolling_speed`, the physical car and the catalogue's tyres): the
  coefficient is `f0 + f2 v²` at the wheel's rim speed, f2 = 0.40e-7 per (km/h)² = 5.184e-7 per (m/s)² on tarmac, the fallback
  and ice (Bosch's radial fit, Wong eq. 1.1; +0.0013 at 50 m/s; zero at standstill, so unchanged there), 0 on gravel, snow, rock and
  grass (no source). `rbr-tyre`'s `brush_compound` carries the default's field but the hook reads no rolling moment, so the
  experimental profiles are unchanged (the gate). The scorecard rows `tarmac-car-coast-crr` / `ice-car-coast-crr` are NGP's and the
  hook's (`coast_test.py` through `rbr-physics`), so this does not move them; the physical car's closeness coast crr median
  (8 cars, plain, catalogue) 0.00910 -> 0.00929 against NGP's 0.00818, inside the published band 0.007-0.0135.
- Physical coast decomposed (0.1.21, Fiesta Rally2 pad, declutched; traces in `~/rerbr-dev/tyre-energy-0.1.21/`):
  the free fit reads the tyre and leaves the aero free: tarmac crr_free 0.00944 (the 0.0095 coefficient, speed term
  in b_free), b_free 0.540e-3; gravel 0.01758 (the 0.018 coefficient), b_free 0.540e-3. NGP reads 0.00885/0.0197 at
  b 0.289/0.302e-3 (its pack drag, no speed term); Experimental 0.00889/0.0198 at the same 0.54e-3 as Physical (the
  wings CdA, fitted to WRC telemetry). Per-speed bins: Physical's implied aero term is flat (0.52-0.54e-3 from 30 to
  100 km/h on both surfaces), residual after tyre plus aero at most 0.0002 g: no bearing, brake or driveline term is
  applied while declutched (clutch capacity 0, brake impulse 0 in the traces; toe scrub inside the residual bound).
  The held-pack-drag crr (tarmac 0.0172, gravel 0.0249) is therefore an artefact: it charges the wings aero
  (0.54 against the pack's 0.29e-3) to the tyre at the pieces' median speed. The vehicle scorecard's coast rows now
  score crr_free. Not modelled: wheel-bearing, residual-brake and gearbox-churning drag in a declutched coast
  (estimated 0.001-0.003 of Crr from road-car coast minus tyre, unverified for a rally car; not added). Real
  in-gear lifts (WRC telemetry, engine braking included) read 0.06-0.12 g at 60-100 km/h against our declutched
  0.047 g at 94 km/h on tarmac: consistent once engine braking is added back.

- Snowbanks (0.1.47): `Snowwall` and `Snowwall_Bottom` (62, 88) cost a wheel 0.15 of its load over road snow's 0.015
  (`rbr-world` `SNOWBANK_RESISTANCE`): a leading tyre in 37.5 cm of snow 0.174, 0.05-0.08 in 18-22 cm (CRREL 95-7, Table 3); NGP
  about 0.28. The six retail snow stages' wheel tracks lie 0.6-9 % on them along the drive line, 25-39 % at 2 m off it.
- The rolling radius, 3.05/2π of the diameter, against a car: a works Sierra 4x4 did about 135 mph at 7500 rpm in seventh (Motor Sport, May
  1991); on it ours does 134.0, on the free radius 138.0.
- The resistance holds to 0.1 m/s (0.5 until 0.1.46), so a car no longer creeps at 0.3 m/s on a slope that should hold it.

## The fall past the side peak

What a rolling tyre keeps of its side peak, dry tarmac (2026-12-26, the owner: "whatever is realistic"). It replaces the
decisions of 2026-11-08 and 2026-11-10, taken when no rolling tyre's fall had been read.

| Source | Tyre | Over the peak |
| --- | --- | --- |
| Kasprzak, Lewis & Milliken, SAE 2006-01-3607 Figs 15-18 | racing radial, belt | 0.88-0.97 at 10.5° |
| Richardson | racing slick | 0.89-0.94 at 14° |
| Salaani, Heydinger & Grygier, SAE 2006-01-0559 Fig 14 (vector curves read exactly) | road radial shaved to 3.2 mm, Calspan belt, 48 km/h, 2.0 / 4.1 / 6.1 kN | 0.71 / 0.75 / 0.87 at 10°, 0.67 / 0.68 / 0.79 at 20° |
| A GT86's logs, [slip rebuilt](gt86-replay.md#grip-against-slip-angle) | track tyres on the car, rear axle, total force | 1.00 at 8-10°, 0.97 (0.96-1.00) at 10-13°, 0.97 (0.90-0.99) at 13-20° |
| Croft-White 2006 Figs 4.29-4.30 | WRC car's rear, 3 kN static, driven | 0.71-0.83 at 26-32° (0.63 in the text); with its drive about 0.80-0.85 in all |
| WRC crews, España 2021, whole car | current rally tyre | 0.90 at 20-30° of sideslip, 0.80-0.83 at 30-40° |
| MF road sets, full slide; Nowlan | road; racing | 0.73-0.83; 0.80-0.90 |
| TRL PPR496 | road, locked at the same sliding speed | 0.73-0.82 |
| Against: Bergman, TRR 621; Persson 2011 | 1970s bias tyre; a model | 1.0 at 30°; 0.97 at 25° |

- Ours, 4 kN and 15 m/s: 0.978 at 10.5°, 0.94 at 14°, 0.885 at 20°, 0.83 at 30°, 0.77 at 90° (a locked wheel's); 0.1.47-0.1.57
  0.957, 0.91, 0.86, 0.83, 0.78; before 0.992, 0.978, 0.955, 0.925, 0.865. The peak's height is unchanged at 1.36 (published
  1.15-1.55, likely 1.35), its angle 8° (7.5°, 8.5°).
- **The fall comes later since 0.1.58** (`slide_slip` 0.3 for 0.2 on the two dry tarmac tyres, as the Classic ones had; the owner,
  2026-12-28). The GT86 is the only one of these measured at 8-20° on a car, and its rear keeps 2 % more than ours did at 8-13°;
  0.30-0.35 fits it best. `side` and `locked` were set again to hold the peak and the 30°.
- The level is the owner's (2026-12-27): 0.83 at 30°, the upper end of the crews' 0.80-0.83, over 0.81, the middle. It raises the
  sliding friction of both axes 2.9 %, so a locked wheel gains it too: 0.808 / 0.741 / 0.685 of the peak at 32 / 64 / 100 km/h dry
  (0.816 / 0.749 / 0.692 before 0.1.58), 0.015 over TRL's band at 100; wet 0.690 / 0.575 / 0.520, 0.02 over at 32 and level with the
  band's top at 64 and 100.
- The fall follows the slip, not the sliding speed: side force past 4° does not change over 10-121 km/h (SAE 760029).
- Wet, a rolling tyre keeps more: 0.97 at 20° (Salaani Fig 15), 0.955 at 21° (Beauregard & McNall 1973), 0.87 at 32° and the locked
  wheel's 0.67 at 90° (Bergman). Ours 0.93, 0.87 at 30°, 0.62. A tyre has its own dry and wet `slide_slip`, so 0.1.58 left this alone.
- Six cars on the dry Pro tyre, flat ground, thrown 30-45° sideways at 25 m/s hold 0.81-0.85 of their ramp's best (0.78-0.82 at the
  middle level); the ramp's peak moves at most 0.9 %, the full-pedal stop from 100 km/h is 0.9-1.0 m shorter (35.9-37.4 m).
  0.1.58, eight cars: the ramp's peak -0.2 to +0.7 %, total g sliding from 15-25° +0.4 to +2 %, that stop 0.42-0.48 m longer.
- Open: ice keeps 0.91 at 20° against 0.59-0.86 (0.98 before).

## No damp tarmac tyre

- No damp tarmac tyre (2026-12-13, a user decision, every profile with the brush): tarmac has a dry and a wet tyre,
  the two that rallies run (the WRC's hard and soft dry-pattern tyres and one full wet) and that the wet data are of
  (España 2018, Deutschland 2017, AC EVO's wet and slick, above). NGP's damp tarmac tyre (kind 1: base 1, slope -0.075,
  design wetness 0.5 on class 2) ties its dry tyre on damp (both 0.98125) and is never the best choice. Under the brush
  `rbr-standalone` loads the dry tyre for kind 1, from `--tyre 1` or a recording's tyre word (`Profile::tyre_kind` in
  `race::race`); the launcher's Tyres list leaves "Tarmac damp" out and Auto takes the dry tyre on a damp tarmac road
  (`PhysicsProfile::tyre_kind`). The damp gravel tyre (kind 4, gravel's default) stays: the data are tarmac's. NGP's
  own physics keeps its three tarmac tyres. The rule of 2026-11-09 (T61: the damp tyre's factor the dry tyre's times
  R(W), 8 % over the dry tyre on damp) is gone with it. The pad (i20 Coupe WRC 2020, `experimental`, ramp peak g at
  60 / 110 / 150 km/h): damp pad (38) dry tyre 0.948 / 1.017 / 1.094 (0.83 / 0.81 / 0.81 of the dry pad), `--tyre 1`
  the same to the digit, wet tyre 0.905 / 0.984 / 1.067; wet pad (39) `--tyre 1` 0.892 / 0.913 / 0.944, the dry tyre's.

## Braking and turning at once (2026-12-27)

- The tyre: Xia, Lu & Tong's 195/55R16 (SAE 2020-01-0896, Fig 5, 4.8 kN) digitised by colour on both sides of the plot. The
  paper names neither side; by the usual sign the negative one brakes (pure peak 5.4 kN) and the positive one drives (5.65,
  the peak the targets had taken as braking's). Side force kept at 0.5 / 0.75 of the pure peak, braking side, driving side,
  then ours (Fiesta Rally2's tarmac tyre, 4.8 kN, 15 m/s):

  | Slip angle | braking side | driving side | ours |
  | --- | --- | --- | --- |
  | 2° | 1.01 / 0.96 | 0.97 / 0.91 | 0.98 / 0.95 |
  | 5° | 0.92 / 0.75 | 0.89 / 0.69 | 0.95 / 0.72 |
  | 8° | 0.89 / 0.63 | 0.85 / 0.64 | 0.84 / 0.58 |

  At 5° theirs is at 0.96 of its peak side force, ours at 0.91. At the same saturation (5.8°) ours keeps 0.92 / 0.67. The
  largest braking force in a turn over the pure peak is 0.89 / 0.82 at 5° / 8°, theirs 0.88-0.90 / 0.80. No change.
- The car: the p95 of the whole g (0.5 s means, over 40 km/h) by the force's direction, over its level in pure cornering, at
  40-60° between cornering and braking: Catalunya 2022 0.87-0.89 (101 drives), Croatia 0.97 (78), Ypres 0.96-1.01 (81),
  Finland 0.95-0.99 (115), Portugal 0.89-0.92 (72); a lower bound of the limit. The best of ours on pad-tarmac's trail
  braking runs (0.3 s, six cars) there is 0.90-0.97, NGP's 0.94-0.99.
- Past 45° of sideslip in those runs: ours 9 of 120, NGP's 8. Under matched braking from a limit corner the cars differ both
  ways from NGP (yaw rate gained in 1 s, ours / NGP's: i20 WRC 2021 38 / 28 deg/s, C2 S1600 12 / 5, Fiesta Rally2 0 / 5, Evo
  IX -6 / 3, Impreza GC8 -8 / 5); no measurement says which is right.
- Scripts: `~/rerbr-dev/hunt-analysis/scripts/{gg_shape,xia_digit,car_gg}.py`.
