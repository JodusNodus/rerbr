# Physical car: validation against textbook mechanics

Does our physical car (`crates/rerbr-car-physics`, with the tyre of `rerbr-tyre-model`) behave like a real car's
mechanics? Unless stated otherwise, experiments drive the Golf II GTI 16V Group A spec (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, tarmac
variant, default tyres) on the flat plane and compare a result with a closed form from the literature, computed
from the spec and the tyre's own curves, never from NGP. Tests: `crates/rerbr-car-physics/tests/validation_*.rs`
(shared inputs in `tests/validation_support`); run `cargo test -p rerbr-car-physics --test all validation_static` etc.
Findings are `#[ignore]` with the reason on the test (`--include-ignored` runs them).

Each experiment has two expectations where they differ: **A**, the theory with the model's own geometry (does the
code do what its geometry says?), and **B**, with a real Golf's (does it behave like the real car?). The Golf spec
now has sourced strut points and angled beam bush axes (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md`, "Suspension
geometry"; grade G, held to the published caster, lock angles and class ranges): the front is a `Strut` table (roll
centre 112 mm, camber gain -0.030 deg/mm, bump steer ~0, 38 % Ackermann at 16 deg), the rear a trailing-arm twist beam
(roll centre 99 mm). Before them the front was a `Straight` table (vertical travel, no camber gain, roll centre at the
ground, parallel steer) and the rear's roll centre was 0; the wheels were massless.
The wheels are hubs of the spec's unsprung mass on the tyre's vertical spring (`physics/wheel-mass`).

## References

Gillespie, *Fundamentals of Vehicle Dynamics* (1992), ch. 3 loads and transfer, 4 resistance, 6 steady and
transient handling, 8 suspension and roll, 14 anti-geometry; Milliken & Milliken, *Race Car Vehicle Dynamics*,
ch. 5, 16-18; Pacejka, *Tyre and Vehicle Dynamics*, ch. 3 (brush model: cubic force, trail `a/3`, combined slip);
Svendenius (combined brush); Wong, *Theory of Ground Vehicles*, ch. 3; Limpert, *Brake Design and Safety*, ch. 7;
Hsu & Gerdes (affine trail); ISO 4138 (steady circle), ISO 7401 (step steer). The library under
`~/rerbr-dev/references/sources/` holds the ones already gathered; none was added.

## Results

| # | Experiment | Theory | Ours | Verdict |
| --- | --- | --- | --- | --- |
| S1 | Static axle loads `W b/L`, `W a/L` (the tyres' patches let go as `Car::settle` does: a car dropped keeps ~900 N of scrub in a front patch, 0.5 % of the axle load) | 6975 / 4209 N | 6974 / 4211 N | matches (0.03 %) |
| S2 | Braking 0.5 g: load transfer `m_s a h_s/L` (the sprung body pushed, the hubs not) | 1025 N | 1033 N (front 8016 against 8000) | matches (0.2 % of the axle load) |
| S2 | Pitch at 0.5 g, the wheels held by the brakes (ride rates in series with the tyre, the contact point's `j_x` with the wheel held to its knuckle; 0.1.29) | 0.330 deg | 0.301 deg | −9 %. Before 0.1.29 the brakes did not turn the knuckles: 0.54 for 0.54 |
| S3 | Roll gradient `(m_s a (h_s-h_rc) + sum K_a M_geo,a / K_t,a)/(K_f+K_r-W_s (h_s-h_rc))`: roll axis through the two roll centres, the body's mass and CG, the tyres in series, and each axle's geometric transfer deflecting its tyres (`M_geo = m_s a share rc`, `K_t = k_t t^2/2`) | 1.83 deg/g | 1.87 deg/g | matches (+2.4 %, the Golf's stated 250 kN/m tyre). The earlier +7 % (+10.5 % on 250 kN/m) was the tyre term missing from the theory |
| S3 | Lateral transfer per wheel: the elastic share `K_a (phi - M_geo/K_t)` plus the geometric share `M_geo` over the track (front/rear) | 662 / 433 N | 686 / 438 N | matches (+3.6 %, +1.2 %) |
| R1 | Heave and pitch frequencies (sprung body and quarter-car hubs, dampers at 0.1) | 2.283 / 2.633 Hz | 2.297 / 2.568 Hz | +0.6 %, −2.5 % |
| R2 | Heave and pitch damping (dampers at 0.1, step 1.75 ms) | 0.0612 / 0.0708 | 0.0633 / 0.0733 | both +3.5 % |
| W1 | Front wheel hop (dampers at 0.05, 3 mm step from static ride, quarter car with tyre damping) | 14.45 Hz, ζ 0.115 | 14.63 Hz, ζ 0.126 (2 ms) and 14.76 Hz, ζ 0.117 (7 ms) | within 3 % in frequency and 10 % in damping |
| W2 | Dropped from 0.15 m | | strut −0.033 m in air against 0.021 m at rest, peak 10.2 kN | ride within 3 mm, loads 1 % |
| W3 | Plane stepped up 30 mm | | rises 0.0300 m, peak 10.6 kN | loads back to 1 % |
| T1 | Lateral force vs slip: Pacejka's brush cubic from the tyre's own `C`, peak | | within 2.1 % of the peak | matches |
| T2 | Load exponents: `C ~ Fz^m` (0.47-0.69 published), peak force (0.87) | | 0.61, 0.86 | matches |
| T3 | Pneumatic trail at small slip: grows with load as measured tyres' (exponent 0.90-1.05); zero when sliding. Its size is a locked outcome's | 0.90-1.05 | 0.95 | matches |
| T4 | Longitudinal cubic; combined slip: force along the slip vector, friction ellipse | 1.0 | 0.96-0.98 | matches |
| H1 | Steady circle (ISO 4138 style), understeer gradient `K` from the bicycle at the tyre's loaded curves | 0.51 deg/g | 1.02-1.03 deg/g (unchanged by the geometry) | **+0.5 deg/g** (inside the 0.75 tolerance; see below) |
| H2 | Step steer (ISO 7401 style) yaw-rate shape against the linear bicycle | | within 12 % of steady | matches |
| H3 | Its steady yaw gain at 25 m/s | 0.0591 rad/s | 0.0465 | **-20 %** (`#[ignore]`; unchanged by the geometry) |
| K1a | A front without hardpoints (the `Straight` fallback) is parallel steer | 0 % Ackermann | -1 % | matches A |
| K1b | A road car's front has 50-100 % Ackermann (the Golf's sourced front, 16 deg inner) | >30 % | 38 % (56 % at full lock: 39.1 / 33.0 deg against the manual's 39 / 33.3) | matches B |
| L1 | Coast-down, `C_rr` 0.0095, `rho` 1.225, `C_d A` 0.663 m^2, 35 m/s | 26.84 / 19.74 m/s at 15 / 40 s | 26.99 / 19.99 | matches (0.4-0.7 %) |
| L2 | Locked-wheel braking `z = sum(mu_i Fz_i)/W` with the tyre's own locked mu at the sliding speed, transfer from `m z h/L` | 1.131 / 1.169 / 1.246 g at 20 / 15 / 6 m/s | 1.130 / 1.169 / 1.246 | matches (the first half second after lock-up reads 7 % high: carcass lag) |
| L3 | Spec bias 0.70 front under the ideal `(b+mu h)/L` = 0.84 at mu 1.1: the rear locks first | rear | rear (pedal 0.69) | matches |
| L4 | The Golf's bias against the ideal `0.624 + 0.2145 a` (CG 0.531 m, 62.4 % front), straight stop from 100 km/h at pedal 1.0, heading held: 0.75 over-brakes the rear from 0.6 g | rear locks first, the car yaws | rear locks at 0.28 s, sideslip 39 deg (102 deg from 140 km/h); at 0.80 sideslip 1.1 deg | matches; bias 0.75 -> 0.78 (`handling_probe`, below; 0.78 sideslip 1.1 / 2.0 deg) |
| B1 | Ten stops 100 → 0 km/h, 30 s apart standing, pedal 0.5 (no lock): discs heat by the energy balance; the first stop is on the pad's cold side (0.90 at 150 °C, 1.0 from 250), after it the rally pads hold their average µ to 700 °C | first stop +2 to +12 %; last two inside 1 % | first 47.1 m, last 44.8 m (+5 %), front discs 536 °C | matches |
| B2 | Thirty-one stops 6 s apart (a descent): the stop lengthens by the curve's loss at the discs' temperature | between the rear's and front's 1/µ share | +16 % at 890 °C front (the curve there, past 800 °C, is a guess) | past 800 °C only Hawk's hottest race pads have a chart (0.85-0.92 of their peak at 870-930 °C); the vanes' factor 2 is a guess (Limpert's 50-60 % share gives 2-2.5) |

## Findings

1. **Numerical damping (R2, physical 0.1.10).** With dampers at a thousandth, matching the body's drift to the hubs' four substeps cuts ζ at 7 ms from 0.0259 / 0.0312 to 0.0065 / 0.0063 (heave / pitch). Measure the sprung body's peak-to-trough amplitudes because the last sample still oscillates. W1 starts at static ride to keep the initial drop out of the hop.
2. **More understeer than the bicycle (H1, H3): K 1.02 against 0.51 deg/g**, constant over 14-25 m/s at 0.25 g. Static
   camber and toe explain 0.16 deg/g (a run without them: K 0.87). The sourced geometry (roll centres 112 / 99 mm,
   camber gain, Ackermann, the beam arms' 15 deg axes) did not move K (1.03 / 1.02 deg/g at 20 / 26 m/s before and
   after), so roll steer and camber with roll are not the cause; the tyre curves and the bicycle's own assumptions
   (load transfer, aligning moment) are what is left. A real Golf II has K near 2-3 deg/g, so B is not contradicted; only A (the code does not do
   what its tyre curves and loads give) is. To close it: add roll steer and camber thrust to the theory, or test it
   with the beam's shear centre set to zero roll steer.
3. **Ackermann (K1b)** closed by the Golf's sourced tie rod and steering arm (the straight fallback stays parallel).
4. **Wheel hop is there (W1)**, the hub's mode at 14.6 Hz front with the Golf's stated 250 kN/m tyre (a real car's 10-15 Hz;
   19 Hz at the 500 kN/m default), as the quarter car's, in frequency and damping.
5. The Golf's points are grade G, so camber, toe and caster change cannot be checked against its real values, only
   against the class: rerbr-cars' `golf_geometry.rs` keeps roll centre, camber gain, bump steer, lock angles and roll steer
   in their ranges. Camber gain -0.030 deg/mm is the upper end of MacPherson fronts (it follows the roll centre and the
   12.4 deg axis).
6. Aids and drivelines not covered here: open/LSD split, clutch lock-up (the Golf's front diff is torque-biasing).

- Damper curve (D1, `validation_ride.rs`; review issue 3): each direction is two-slope and continuous, the slow rate to the
  knee speed, then the fast rate as the slope past it (`force = slow*knee + fast*(v - knee)`). Evidence: NGP's
  `rbr-physics/src/spring_damper/mod.rs:step` (`breakpoint = (fast - slow) * knee`, `force = breakpoint - fast * v`, bump
  and rebound each with its own `hs_*` rate and break speed; a zero break speed is no fast stage) and AC's
  `Damper::getForce` (behaviour only). The core has `fast_rebound_*` already (the NGP import fills it from
  `HighSpeedDampingRebound`/`HighSpeedBreakRebound`). Fallbacks: a missing or zero fast rate is the slow rate; a missing or
  zero knee is no knee. The old curve applied the fast rate to the whole speed and had no fast rebound. The dyno sweeps the
  Golf's corner (the spec states no fast stage, so one is given in the test) against the hand formula. Closeness (pad-tarmac,
  flat, noise 0, catalogue, all pairings; 8 cars): 1 of 1536 metrics flips (brush, Alpine, brake-threshold band64, pass to
  fail by 0.02 m of 12.2), pass counts per test unchanged (roll, step, lift); the Golf (no fast stage) is byte-identical.
  The pad has no bump test. Autopilot RSF 504 and 101 (Fiesta Rally2, physical) finish.
  Brake temperatures on the autopilot (Fiesta Rally2, physical, `rbr-standalone --autopilot`, which now prints the disc range and the pad's lowest share): RSF 504 discs 124-576 °C, pad share 0.88 at lowest (a rear disc cooling to 124 °C; Brembo's optimum 450-550 °C, critical past 600-700 on tarmac); gravel 345's first 7 km 172-693 °C, 0.92. Before the cold-end, vane and start changes: 504 318-805 °C, 345 471-855 °C. The hairpin at 4 km of 504 is overshot in every variant.

## Golf inertia and CG height (2026-12-16)

The Golf's yaw inertia came from a box formula (1332 kg m2 running, graded D) and its CG height from a guess (0.47 m
empty). Both moved onto measured cars, rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md` rows `inertia` and `cg[2]`:

- Inertia: Allen 2003's regression on 407 NHTSA cars (`allen-2003-passenger-vehicle-inertia-estimation`: wheelbase,
  track, roof height, weight) at 2.475 m, 1.427 m, 1.405 m, 960 kg gives empty [335, 1423, 1520] kg m2 (box formula
  [291, 1177, 1276], 13-17 % lower). Checked on the 52 NHTSA cars of 0.85-1.3 t in `heydinger-1999-nhtsa-inertial-parameters`
  (no Golf is in the database): measured/regression roll 0.998, pitch 1.011, yaw 1.000 (sd 0.08-0.10), so the box
  formula sat about 2 sigma under the measured small cars. Running car with crew and fuel as point masses:
  [313.9, 1216.5, 1331.6] -> [357.4, 1461.6, 1575.2] (with the Group A track 1.446 m: [366.2, 1466.4, 1582.8]).
- CG height: NHTSA small cars h/roof 0.388 +-0.016 (52 cars; Escort XR3i 0.373, Escort 0.379); 0.385 x 1.405 = 0.541 for
  the road car, less about 30 mm for the tarmac lowering (an Evo tarmac set-up sits 30 mm under stock, a forum report:
  weak), plus 10 mm for the larger tyre; the cage and the stripped trim are taken as cancelling. Empty 0.47 -> 0.521,
  running 0.488 -> 0.531 (gravel 0.590). The old value implied a car 70 mm lower than a road car; +-0.03 m remains.
- Autopilot RSF 504, Golf filled from the Golf pack (`ngp-car fill --keep-core`), `--physics physical`: both finish; before 43027 steps, body touched the stage on 54 steps (deepest 0.023 m); after 43093 steps, 42 touches (0.018 m); discs 153-563 / 153-561 C.
- The RSF NGP pack (reference only) has inertia about [323, 1575, 1615], inside the regression's band; its CG is about
  40 mm above the old value, which the new one agrees with.

## Golf handling, rear stepping out and tipping (`physics/golf-handling`, 2026-12-17)

Tool: `crates/rerbr-car-physics/examples/handling_probe.rs` (the closeness manoeuvres on the flat tarmac plane at the pad's friction, catalogue tyre, plus a tilt table) and the headless physical autopilot with `--plan LAT,BRAKE` (m/s²; the default plan is 5, 4, a person at the limit is about 10, 8) which now also prints per-wheel tread temperature and grip, wheel-off steps by wheel and lateral g, the body's greatest tilt and the touches. Golf = rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, hull on.

**Rear steps out.**
- Not the tyre temperature on tarmac: RSF 504 at plan 5,4 / 10,8 the tread runs fronts 65-76 / 68-79 °C, rears 55-75 / 62-75 (window 50-90): factor 1.000 everywhere. At a gentle pace on long stages the rears cool under the window: RSF 159 (49 °C, factor 0.996), RSF 179 at plan 5,4 (44-45 °C, 0.972 at the lowest, fronts 1.000), RSF 225 1.000: a FWD rear does little work, so the rear alone loses up to 2.7 % at the coolest point of an 11 minute stage. On gravel (soft type, window 20-60, reference 60) the fronts run 59-90 °C and lose 7-9 % (0.91-0.93), the rears 43-60 °C keep 1.000: that leans to understeer, not oversteer.
- Not the lift, steady corner or step on the pad: against the Golf pack (plain pairing) understeer gradient 0.175 / 0.132 / 0.116 at 80 / 100 / 120 km/h (NGP 0.184 / 0.142 / 0.121); lift dr1 2.6 / 3.0 / 3.1 deg/s (NGP 1.65 / 1.83 / 2.91); brake-turn dr1 -5.3 / -5.3 / -5.9 (NGP -4.9 / -3.7 / -2.7), db1 -0.6 / -0.3 / -0.2 deg (NGP -0.4 / +0.4 / +1.0): ours understeers more under braking, not less. Step-high overshoot 8.6 / 15.6 / 22.4 % (NGP 7.8 / 10.9 / 15.2), t90 yaw at 120 km/h 0.114 s (NGP 0.158): the yaw is quicker and rings more at speed (not changed, no cause found). On pad gravel ours is calmer than NGP (understeer gradient 0.20 against 0.36, beta peak 2.6 against 10 deg).
- **The cause: brake balance at a hard pedal.** The pad's brake-turn is matched to 5.3 m/s² (0.54 g) where bias does not matter (dr1 -5.25 at 0.75, -5.22 at 0.80). At the front share 0.75 the rear is over-braked from 0.6 g (ideal `0.624 + 0.2145 a`: 0.80 at 0.82 g, 0.86 at 1.1 g); a straight full-pedal stop from 100 km/h locks the rears at 0.28 s and spins the car: sideslip 39 deg, heading 15 deg off despite the pad's heading hold (140 km/h: 102 deg and 47 deg). By front share (sideslip max, 100 / 140 km/h, straight): 0.70 94 / 120 deg, 0.75 39 / 102, 0.76 26 / 4, 0.771 0.5 / 1.9, 0.78 1.1 / 2.0, 0.80 1.1 / 1.1, 0.84 0.4 / 0.1 (rears lock at 0.53 s, fronts 0.78 s). In a 100 km/h circle (0.1 of lock, 1 g) braking at pedal 0.8 / 1.0 sideslip is 12 / 86 deg at 0.75, 3.9 / 3.5 at 0.771, 4.8 / 4.9 at 0.80, 2.7 / 7.0 at 0.84. The 0.75 setup sits on the edge of a bifurcation between 0.75 and 0.76. Changed: bias 0.75 -> 0.80 (S; `sources.md`). Closeness (plain, brake tests): brake150 stop 73.7 -> 80.0 m (NGP 81.8, pass), threshold-braking stop 44.7 -> 39.2 m (NGP 33.7). Cost: with a stomped pedal in a turn the fronts lock 0.9 s after the rears (the understeer the 0.771 report named); 0.78 is the compromise, still stable.
- Left-foot braking (`handling_probe SPEC lfb 70 AMP BIASES PEDALS`, `THROTTLE=x` the throttle with the brake; 70 km/h circle, rotation as heading turned per metre over 2 s): on the circle's throttle at 0.74 g, brake 0.2 / 0.3 gives yaw rate 21.2 -> 24.3 / 27.2 deg/s, sideslip 1.5 -> 2.2 / 3.0 deg, 1.09 -> 1.29 / 1.49 deg/m; at 0.89 g 25.9 -> 32.5 deg/s, 2.0 -> 3.9 deg, 1.33 -> 1.79 deg/m at 1 g held. Lifting off with the brake rotates a little more (0.74 g: 1.49 / 1.64 deg/m), as the throttle's front drive cancels part of the front brake. At full throttle the brake cancels power understeer and holds speed: 0.89 g, full throttle alone 1.03 deg/m (radius 43 -> 69 m), with brake 0.3 1.54 / 1.49 deg/m at 64 km/h (bias 0.75 / 0.78). Bias 0.75 against 0.78 changes the rotation by under 3 % at pedal 0.2-0.3; 0.75 locks the unloaded inner rear sooner (rim/v 0.00 against 0.21 at 0.89 g and pedal 0.2). Flat tarmac plane only; no gravel (the loose model is not on the plane).
- The inner rear wheel: at 1 g in a 100 km/h ramp the loads are 847 / 5975 / 451 / 3880 N (static 3490 / 2103), the inner rear at 21 % and the inner front at 24 % of static, so normalised load transfer is 0.785 rear against 0.757 front, a little rear-heavy (roll stiffness share front 57 % of the transfer, weight 62 %); the inner rear is unloaded (< 50 N) in a J-turn at 100-150 km/h for the whole turn (lateral g 1.25-1.33 at the origin), as a real twist-beam hatchback lifts it. On RSF 504 at plan 10,8 the Golf's rear wheels are off the ground 558 + 363 steps above 0.6 g lateral, the Fiesta's 66 + 24.

**Tips over.**
- Rollover on flat ground is not reached by the tyres: static stability factor `track / (2 h)` = 1.427 / (2 x 0.531) = 1.34 (gravel 1.21 at h 0.590); a tilt table (`handling_probe SPEC tilt DEG 3.0`, friction x3 so it tips rather than slides) tips the tarmac Golf between 50 and 52 deg (1.23 g: the rigid 53.3 deg less 2 deg of roll and tyre deflection), the gravel variant between 46 and 48 deg (1.07 g). The peak grip on tarmac is 1.17-1.19 g, 4 % under the tipping point; gravel peak 0.85 g. Ramp steer to full lock at 60-120 km/h: roll 2.5-2.6 deg, no wheel off the ground but the inner rear (64-218 N); J-turn at 100-150 km/h full lock 2.9 deg roll, peak 1.25-1.33 g (origin, includes yaw acceleration) with the inner rear unloaded; sine dwell at 100-150 km/h spins before it rolls (3 deg). The NHTSA 1978-84 VW Rabbit / Jetta SSF is 1.28 / 1.21 (`nhtsa-ssf-trends-809868`): the spec Golf is not tippier than the road car it is built from. The RSF model's own track is 1.546 m (SSF 1.46 on the same CG) against the spec's 1.427 / 1.422 (techracingcars digest): the hull is the model's (1.72 m wide, 4 cm outside the spec's tyre faces, model wheels 6 cm further out per side).
- Geometry review (2026-12-17, rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md` "Group A build"): no Group A track, offset or ride height of the Golf II exists in the library or on the open web (the form lists none, the digest prints road figures; the Golf Rallye G60 homologation special has 1.435 / 1.437). Appendix J 1987 Art. 255 5.4 bounds it: wheels free under the bodywork, body width 1676 / 1680 mm at the axles (form items 204), so the track is at most 1.466 / 1.470 m with the 210 mm tyre; set to 1.446 / 1.450 (tyre face 10 mm inside the body; was the road car's 1.427 / 1.422, G), the hubs only (scrub radius 5 -> 14.5 mm, roll inertia 357 -> 366 kg m2 through Allen's Tw^1.94). The CG height stays 0.531 / 0.590 m: cage +25 kg at 0.85 m (+8 mm), stripped trim (+4), ballast on the cockpit floor to the 960 kg minimum (-17) net -5 mm, all G. Tilt table (0.25 deg steps, friction x3): tarmac tips at 51.75 deg (1.257-1.268 g) -> 52.25 deg (1.280-1.292 g); gravel 47.5 deg (1.082-1.091 g) -> 48.0 deg (1.101-1.111 g); tyre peak 1.17-1.19 g tarmac, 0.85 g gravel, so the margin goes from 7 % to 9 % on tarmac: the evidence moves it by 2 %, not more. A CG 0.03 m higher would tip at 1.19-1.20 g (tarmac). Ramp steer 60-120 km/h: roll 2.97 -> 2.88 deg at 120 km/h, inner rear unloaded 165-180 steps (was 177-188); J-turn at 150 km/h roll 2.94 -> 2.85 deg. On the hard plane the gravel variant rolls over (88 deg) in the 100 and 120 km/h ramp steers before and after: its gravel tyre holds 1.7-1.9 g there (the plane is tarmac friction), which is not gravel's 0.85 g.
- Hull against the box (same autopilot, RSF 504 and 345, Golf): the box gives the same run: 504 plan 5,4 hull 1764 touch steps, tilt 13.2 deg, 747 wheel-off steps; box 958, 13.1 deg, 613; plan 10,8 hull stuck at the hairpin (3998 m) after 5903 touches, box finishes; 345 plan 8,6 stuck (hull: at 12304 m, wheels hopping over a crest at 4 m/s, the belly resting on it) with both. The Golf's body touches the stage far more than the Fiesta Rally2's on the same stage and plan (504 plan 5,4: 1764 against 6 steps; 345 plan 8,6 4729 against 29), with the box too: lower and shorter-sprung (hull bottom 0.18 m at the nose, 0.27 at the tail over the ground; the Fiesta 0.23-0.26) and a lower tarmac ride (bump gaps 50 / 55 mm). Not a bug in the hull; open: whether the Golf's tarmac and gravel bump gaps (G) are too small for stages.
- On RSF 504 at plan 12,8 the Golf crashes into the bank at 1650 m (18.6 to 9 m/s in 6 steps, an 11 kN s hull impulse) and rolls to 55 deg; at plan 10,8 it gets beached with all four wheels off the ground at 28 deg at the hairpin (3998 m), which the Fiesta passes with 16 deg. No tip over from tyre force alone in any run.

## Step-steer yaw overshoot, Golf and Fiesta (2026-12-18)

Question: does the physical car overshoot its yaw rate more than NGP in a step steer at speed? Closeness `step` (ISO 7401: ramp 0.15 s, then held), pad-tarmac, flat, catalogue tyre, plain pairing, noise 0, Golf (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`) and Fiesta Rally2 (pack car); overshoot = (peak - steady) / steady of the yaw rate, steady over 3-4 s. `step-low` is the steer at 0.4 g, `step-high` the steer at 0.9 of the ramp's peak g (steady g 1.03-1.08 ours, 1.01-1.15 NGP).

| Overshoot, % | 80 | 100 | 120 | 140 km/h |
| --- | --- | --- | --- | --- |
| Golf step-low, ours / NGP | 3.1 / 4.5 | 6.8 / 9.5 | 12.3 / 11.3 | 15.4 / 19.0 |
| Golf step-high, ours / NGP | 8.6 / 7.8 | 15.8 / 10.9 | 22.9 / 15.2 | 32.9 / 23.4 |
| Fiesta Rally2 step-low, ours / NGP | 2.8 / 9.0 | 3.9 / 9.2 | 4.4 / 6.7 | 6.5 / 9.4 |
| Fiesta Rally2 step-high, ours / NGP | 11.8 / 11.8 | 19.8 / 17.5 | 19.4 / 21.9 | 23.4 / 25.0 |

So low amplitude is not worse than NGP on either car, and the Fiesta's step-high matches NGP within noise. Only the Golf at the high amplitude exceeds it (+0.8, +4.9, +7.7, +9.5 points).

Isolation on the Golf (spec variants run side by side, the steer re-derived per variant from its own ramp; step-high / step-low at 80-100-120-140 km/h):

| Variant | step-high | step-low |
| --- | --- | --- |
| base | 8.6 / 15.8 / 22.9 / 32.9 | 3.1 / 6.8 / 12.3 / 15.4 |
| relaxation length x0.5 / x2 | 8.5 / 15.4 / 22.3 / 32.4; 9.4 / 17.0 / 24.4 / 34.2 | 2.8 / 6.4 / 11.8 / 14.9; 4.9 / 8.4 / 13.9 / 16.7 |
| yaw inertia x0.8 / x1.25 | 9.1 / 17.0 / 24.9 / 35.5; 8.1 / 14.4 / 20.6 / 30.2 | 3.1 / 7.5 / 13.7 / 17.3; 2.8 / 5.8 / 10.6 / 13.3 |
| roll inertia x0.5 / x2 | 9.1 / 16.4 / 23.6 / 33.3; 7.1 / 14.0 / 21.2 / 32.1 | 3.5 / 7.1 / 12.6 / 15.6; 1.6 / 5.5 / 11.1 / 14.9 |
| dampers x0.5 / x2 | 8.0 / 14.8 / 21.3 / 31.4; 9.7 / 17.4 / 25.0 / 34.9 | 2.4 / 5.4 / 10.5 / 13.5; 4.6 / 8.7 / 14.5 / 17.6 |
| roll bar x0.01 / x2 | 8.8 / 15.5 / 22.7 / 32.9; 8.6 / 15.8 / 22.7 / 32.4 | 4.2 / 8.7 / 15.0 / 18.9; 2.9 / 6.2 / 11.3 / 14.0 |
| no drag | 8.8 / 15.4 / 24.4 / 35.9 | 3.1 / 6.5 / 11.7 / 18.3 |
| CG 0.10 m forward / 0.09 m back | 8.7 / 14.4 / 20.3 / 26.9; 9.1 / 17.8 / 25.4 / 39.5 | 2.8 / 6.2 / 11.5 / 14.7; 3.6 / 7.4 / 12.9 / 15.6 |
| step 3.4 / 1.39 / 0.69 ms (game 7 ms) | 9.0 / 16.4 / 24.0 / 33.7; 9.1 / 16.6 / 24.3 / 34.1; 9.2 / 16.7 / 24.5 / 34.3 | 3.5 / 7.3 / 13.0 / 16.1; 3.7 / 7.6 / 13.4 / 16.4; 3.8 / 7.7 / 13.5 / 16.5 |
| tyre slip stiffness x1.3 / x0.85 / x0.7 | 5.4 / 10.9 / 17.2 / 24.3; 10.7 / 19.2 / 26.6 / 39.1; 13.2 / 23.7 / 30.8 / 46.8 | 1.7 / 4.2 / 8.3 / 11.9; 4.3 / 8.7 / 15.1 / 18.4; 5.7 / 11.3 / 17.5 / 22.6 |
| tyre fall past the peak off / x2 (the law before 0.1.47) | 8.7 / 15.7 / 22.7 / 32.9; 8.6 / 15.8 / 23.0 / 33.0 | unchanged |

- No car parameter moves the step-high overshoot by more than 20 % of itself (the extremes: CG back +6.6 points and CG forward -6.0 at 140 km/h, yaw inertia x0.8 +2.6), so no inertia, damper, roll bar, CG or aero value is the cause. The step is not either: the game's 7 ms is 0.6-1.4 points *under* the converged 0.69 ms value (the numerical damping of Finding 1), the other way from the gap. The carcass's relaxation length matters by under 2 points.
- The fall past the peak is not the cause: with it off (or 1.3x) the overshoot and the ramp's peak g and steering (1.178 g at 0.224, against 1.169 at 0.217) are the same. At these operating points the tyre never gets to its sliding branch; the axle runs at 6-7 deg front, 4-5 deg rear, on the rounded top of the curve, with the inner wheels (850 / 450 N of 3490 / 2103 static) near zero load.
- The tyre's slip stiffness is the one factor with a large effect (stiffer: less overshoot, as in the linear bicycle's natural frequency), but the stiffness is the tyre catalogue's (published range, `notes/tyre-evidence.md`) and x1.3 undershoots NGP at step-low (1.7-11.9 against 4.5-19.0): no stiffness fits both amplitudes.
- Nonlinear single-track model (scratch, not kept): the tyre's own saturating `Fy(Fz, alpha)` table (a flat-plane sweep of the catalogue tyre), the car's mass, inertia, axle loads, load transfer from `m a h / t` split 61 / 39 front, instant. At the step-high steers it gives 26 / 38 / 54 / 70 % (static; 27.7-71.9 with a 0.28 m relaxation lag), at step-low 1.7 / 4.6 / 9.2 / 14.7: the near-limit overshoot of a car whose axles run on a falling tangent stiffness is large, and ours (8.6-32.9) is under what its own tyre curves allow, not over; step-low matches ours (3.1-15.4) within the model's lack of roll. A Magic Formula fit of the same table (Cα/Fz 15.6 at 4 kN, Fz^0.47, peak force Fz^0.825) and of NGP's published numbers (`notes/tyre-evidence.md`: Cα/Fz 17.6, Fz^0.36, peak Fz^0.878, 0.992 / 0.968 of the peak at 12 / 17 deg) in the same model gives 23 / 35 / 52 / 72 against 18 / 28 / 43 / 59 %: NGP's published curve alone takes 5-13 points off, the same size as the observed gap (0.8-9.5). Of its parts, the peak force's load exponent (0.825 fit, ours 0.86-0.87 by T2 against 0.878) takes the most (0.8 / 1.8 / 4.9 / 11.4 points), the stiffness's own exponent (0.47 against 0.36) 1.5-4.7, the stiffness level and the curve's shape under 1.
- Verdict: **no model defect found, nothing changed.** The Golf's step-high overshoot is what its tyre's axle curves give at the near-limit operating point (the car rides its inner wheels at near zero load at 1.05 g), more so than NGP's tyre because the catalogue tyre loses more peak force with load transfer than NGP's does (the load exponents of the peak force and of the stiffness, both inside the published ranges: peak force 0.70-0.84 racing, 0.92 road; stiffness 0.47-0.69). It is a G-grade tyre parameter and not a mechanics defect; the one published lever (a lower peak-force exponent `N_MU_Y`, already listed in the tyre note as low priority) would raise the overshoot, not lower it, and the evidence for it points the same way as ours (racing 0.70-0.84), so no value is moved. Unverified: the static model's absolute values are about twice the car's (no roll lag, no tyre vertical dynamics), so only its differences are used; NGP's real curves were not re-swept for this (the published numbers are), and the Golf-only gap (the Fiesta matches) is not explained car by car.

**Against NGP on the experimental profile (2026-12-18, same sweep, `--ct-pairing experimental` and `both`).** Overshoot % at 80 / 100 / 120 / 140 km/h, with the steady lateral g (the 140 km/h value, 3-4 s mean) in brackets. `ours` is the catalogue tyre in every row (`--ct-tyre catalogue`); `NGP exp.` is NGP on `Profile::EXPERIMENTAL` (our brush tyre at the model's tuning, the realistic engine); `brush` is the attribution pairing (ours on the calibrated brush against NGP on `NGP_BRUSH`).

| Car, test | Ours (catalogue) | NGP plain | NGP exp. | Ours on brush | NGP brush |
| --- | --- | --- | --- | --- | --- |
| Golf step-low | 3.1 / 7.0 / 12.8 / 16.4 (0.44 g) | 4.5 / 9.5 / 11.3 / 19.0 (0.48 g) | 2.4 / 9.3 / 6.6 / 10.8 (0.44 g) | 1.9 / 4.6 / 9.0 / 13.9 | 2.1 / 9.4 / 9.9 / 10.8 |
| Golf step-high | 8.0 / 15.4 / 22.9 / 33.4 (1.08 g) | 7.8 / 10.9 / 15.2 / 23.4 (1.15 g) | 6.5 / 10.2 / 14.8 / 22.0 (1.07 g) | 5.9 / 11.9 / 18.7 / 25.2 (1.05 g) | 6.4 / 9.9 / 12.1 / 17.1 (1.11 g) |
| Fiesta Rally2 step-low | 2.9 / 3.8 / 5.4 / 6.3 (0.45 g) | 9.0 / 9.2 / 6.7 / 9.4 (0.45 g) | 8.6 / 9.3 / 9.7 / 9.6 (0.44 g) | 1.8 / 2.8 / 3.9 / 4.4 | 2.2 / 9.3 / 9.6 / 4.3 |
| Fiesta Rally2 step-high | 11.2 / 19.4 / 20.3 / 23.0 (1.15 g) | 11.8 / 17.5 / 21.9 / 25.0 (1.27 g) | 7.4 / 15.4 / 22.9 / 22.9 (1.13 g) | 6.2 / 14.3 / 19.4 / 19.5 | 8.3 / 14.3 / 22.6 / 26.7 |

- The experimental NGP stays at bare NGP's overshoot (Golf step-high 22.0 against 23.4 at 140 km/h, the same g, 1.07 against 1.15): the brush tyre family does not make NGP's chassis overshoot more. So the Golf's excess is not the family; it is in our chassis or in the catalogue tyre's values.
- Splitting the two with the brush pairing: our chassis on the calibrated brush still overshoots more than NGP on the brush (Golf step-high 5.9 / 11.9 / 18.7 / 25.2 against 6.4 / 9.9 / 12.1 / 17.1, +8 points at 140 km/h), and the catalogue tyre adds about 8 more on top (33.4). About half the gap is the chassis (what the car does with a given tyre), half the catalogue tyre's curve. The Fiesta shows neither (ours on the brush 19.5 against NGP 26.7).
- Low amplitude: NGP's own overshoot is not smooth in speed (Fiesta step-low 9.0 / 9.2 / 6.7 / 9.4 plain, 2.2 / 9.3 / 9.6 / 4.3 on the brush; Golf 100 km/h 9.3-9.5 against 2.1 at 80), so differences of a few points at step-low are noise of NGP's run, not of ours.
- The numbers of `ours` plain differ by up to 1 point from the table above (8.0 / 15.4 / 22.9 / 33.4 against 8.6 / 15.8 / 22.9 / 32.9; step-low 16.4 against 15.4 at 140) because main moved since; NGP plain reproduces to the digit.
- Verdict: **the cause is not the brush tyre family; it is split between our physical chassis (about half of the Golf's excess at 140 km/h) and the catalogue tyre's own values (the rest).** The chassis half was not isolated by a parameter in the spec-variant table above (no single variant moves it by more than 20 %); not pursued further.

**The Golf's chassis half, by part (2026-12-18, `--ct-pairing brush`, step, flat, noise 0).** Question: which part of the Golf's +8 points at 140 km/h on the brush (25.2 against NGP's 17.1) is the twist-beam rear. Spec variants (copies, not kept) run side by side with the per-speed sweep (scratch, reverted); overshoot % at 80 / 100 / 120 / 140 km/h, the 140 km/h steady g in brackets for step-high (the steer is re-derived from each variant's own ramp, so a stiffer car also steers harder).

| Variant | step-high | step-low |
| --- | --- | --- |
| NGP on `NGP_BRUSH` | 6.4 / 9.9 / 12.1 / 17.1 | 2.1 / 9.4 / 9.9 / 10.8 |
| (a) base spec Golf | 5.9 / 11.9 / 18.7 / 25.2 (1.045) | 1.9 / 4.6 / 9.0 / 13.9 |
| ours on the pack's own Golf (the default `--ct-cars` run, no `--ct-spec`) | 4.0 / 8.1 / 14.1 / 21.4 (1.068) | 1.7 / 2.6 / 5.0 / 8.5 |
| (b) rear as independent wheels: no beam stiffness, a bar of the same roll stiffness (13245 N/m), roll steer off, same arm arcs | 6.4 / 12.6 / 19.5 / 25.6 | 2.0 / 4.3 / 8.5 / 13.1 |
| (b2) rear straight table (no arc: no camber or toe change in travel), same bar | 6.8 / 14.4 / 22.0 / 29.1 | 2.1 / 4.2 / 8.0 / 11.8 |
| (c) roll steer off (shear centre at the wheel centres' height; equals (b): the beam is a bar plus roll steer in this model) | 6.4 / 12.6 / 19.5 / 25.6 | 2.0 / 4.3 / 8.5 / 13.1 |
| (c) roll steer reversed / doubled (shear centre 45 mm above the centres / 89 mm below) | 6.9 / 13.2 / 20.0 / 25.7; 5.3 / 11.0 / 17.6 / 24.6 | 1.8 / 3.8 / 7.6 / 11.8; 1.8 / 4.5 / 9.2 / 14.2 |
| (d) beam K 10 / 20 (base) / 30.6 / 40 / 50 / 80 kN m/rad | 5.5 / 12.2 / 19.2 / 27.1; 5.9 / 11.9 / 18.7 / 25.2; 6.6 / 11.4 / 18.1 / 22.8; 7.6 / 10.9 / 17.4 / 20.3; 7.0 / 10.1 / 15.9 / 17.1; 7.4 / 12.1 / 16.0 / 16.5 | step-low within 1 point of base at every K (13.2-14.0 at 140) |
| (e) front bar 12000 / 17184 (sourced) | 7.1 / 11.1 / 17.9 / 22.5; 6.2 / 11.6 / 18.3 / 23.8 | 2.1 / 5.0 / 9.6 / 15.2; 2.0 / 4.8 / 9.3 / 14.6 |
| (e) front bar 17184 + beam 40 kN m/rad | 6.9 / 10.1 / 15.9 / 16.6 (1.089) | 2.0 / 4.5 / 8.8 / 14.3 |

- Measured roll steer of the built rear (a roll sweep through `Kinematics::at`, left side up, so a right turn): per degree of body roll the axle yaws 0.12 deg, 0.086 from the shear-centre term and 0.037 from the arms' angled pivot axes (arc alone, (c)); the wheels' camber changes by 0.37 deg per deg of roll relative to the body (outer wheel more negative), the wheel centres move under 0.2 mm laterally. NGP's pack rear (independent, the pack imported) steers 0.0017 deg per deg and changes camber 0.14 deg per deg. At 1 g (2.9 deg of roll) that is 0.35 deg of axle steer in the direction that removes slip from the front (the rear wheels point to the inside of the turn: in-phase, roll understeer), against a rear slip of 4-5 deg.
- Literature: a twist-beam axle "inherently" has roll oversteer, and raising the shear centre above the wheel centre adds roll understeer (patent US20100301579A1; SAE 810420 "The Design of Trailing Twist Axles" as the search summary gives it: the shear centre's height over the bushing centre sets the sign, understeer above); beam mounts above the stub axles give more roll oversteer (Wikipedia, Twist-beam rear suspension); the larger real effect is the lateral-force compliance (the outer wheel toes out, oversteer; Eng-Tips, EP1541393B1), which the kinematics does not model ("bush compliance", above). No deg-per-deg figure for a Golf II or any twist beam was found (the local reference `wu-li-jing-2019-torsion-beam-kc` gives directions only; MathWorks' block takes about +-0.1 as an input example). So the size (0.09-0.12 deg per deg) is of the generic range (median +0.05, most cars within +-0.15 deg per deg understeer), but the sign is **opposite to the literature's for our shear centre** (45 mm under the wheel centres: ours gives understeer, the patent's rule oversteer): the wheel-centre shift of `Kinematics::twist_beam` moves the left wheel forward when it rises over a shear centre below it, which turns the axle in-phase. Not changed: the sign rests on a patent's and a summary's sentence, no source shows the mechanism, and the effect on the gap is nil either way (reversed 25.7 against 25.2, step-low yaw gain 226 against 211 deg/s at the NGP's 165); open for a decision.
- Where the gap is: (1) our model on NGP's own Golf values already differs from NGP by -2.4 / -1.8 / +2.0 / +4.3 points (the Fiesta and Golf pack cars are the same kind of difference: the brush's and the chassis' general response, not the beam); (2) the spec Golf adds +1.9 / +3.8 / +4.6 / +3.8 on top of that, and it is not the twist beam as a mechanism: removing the beam's roll steer gives +0.4 at 140 (25.2 -> 25.6), reversing it +0.5, doubling it -0.6, an independent rear with the same bar is the same car as no roll steer; replacing the arm arcs with a straight table is worse (+3.5: the arc's camber and toe gain is stabilising); the beam stiffness is what moves it (x2: -4.9, x2.5: -8.1 points at 140, to NGP's 17.1 at a higher steady g 1.079 against 1.045).
- Why: the two cars are not the same car. The pack's Golf has roll stiffness 75 / 79 kN m/rad front / rear (front share 0.49, CG 0.460 m, wheel rates 44.7 / 27.6 N/mm, front bar 17.4 kN/m, rear bar 27.2 kN/m); the spec's Golf 128 / 73 (share 0.64, CG 0.532 m, 79.9 / 50.3 N/mm; `handling_probe SPEC figures`): a front-heavy roll distribution and a weak rear (the beam's 20 kN m/rad is a G guess with no separate bar, `sources.md`) put most of the load transfer on the front axle (the inner wheels at 1 g: front about 850 of 3490 N, rear about 450 of 2100 N static, from the table above); the reading, not proven: a stiffer rear moves transfer to the rear and the overshoot at the near-limit amplitude falls while the low amplitude does not move. Beam 40 / 50 / 80 kN m/rad gives a front share of 0.58 / 0.56 / 0.49 (the pack's 0.49), a front bar of 12 kN/m 0.59 (base 0.64). The spec has no evidence for a stiffer rear than 20 kN m/rad (the beam alone measures 30.6 on a Rally4, a road Golf's is softer; the Group A form lists an adjustable rear bar with no rate): a value, not a mechanism, left as it is. K 30.6 would give -2.4 at 140.
- Verdict: **(c), a value, not (a) or (b).** The twist beam is not the chassis half: neither its roll steer nor its coupling (a twist beam is only a bar plus roll steer here, and neither moves the gap), and the NGP pack's independent rear is not the difference. The half is the spec Golf's roll-stiffness distribution (rear 36 % of the total, NGP's pack 51 %), set by the G rear beam stiffness and the S front bar. No kinematics defect found, no code changed. Unverified: the pack's front/rear roll stiffness are in the pack-import's units through the same `figures` (NGP's own roll stiffness was not measured on its side); the step-high steer is re-derived per variant (steady g varies 1.04-1.09); NGP's own overshoot is noisy across speed (step-low), so a point or two is not read; roll steer's sign and the lateral-force compliance of the beam's bushes remain open.

## Golf surface setups (`physics/golf-surface-setups`, 2026-12-18)

The Golf's three defaults, `default-tarmac`, `default-gravel`, `default-snow` (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, rows in `sources.md` "Surface setups"). Method: `rbr-standalone --autopilot --boot --rsf-stage ID --car-spec (ngp-car fill --keep-core) --physics physical --plan LAT,BRAKE` over whole stages (tarmac 504, 179, 159, 189, 191, 164; gravel 345, 158, 180, 181, 128; snow 162, 389, 531, 615), the pads through `--car-tests --stage pad-X --ct-spec --ct-pairing plain --ct-tyre catalogue --ct-noise 0`. The committed autopilot prints no stop hits and does not say what the body touched, so the runs used a local, uncommitted instrument (per-wheel steps on the bump and droop stop, the contact's source: stage ground, scenery hull or prop, touch steps per 100 m; `Contacts.found` made non-test); the numbers below come from it. A stage at the limit is chaotic: a 10 mm or a spring change flips which stage jams, so sums over many runs decide, not one run.

**Findings.**
- The Golf's tarmac "touches" are not the ground: RSF 504 plan 5,4 1908 touch steps = 1806 on a prop at the start line (the nose drags it for 100 m; +10 / +20 mm ride: 564 / 461 prop steps) + 102 more; ground-face steps 0. At plans 7,5 and 8,6 the 504 run ends stuck at the 4 km hairpin on hull (scenery) contacts at mid body height after the overshoot (the autopilot overshoots this hairpin in every car; the Fiesta Rally2 passes it at 10,8 where the Golf did not). 179, 159, 189, 191 at 5,4 to 8,6: 0 to 17 ground steps. RSF 164 at 7,5 beaches on a ground slope at 1913 m for the Golf (4724 steps) and the Fiesta alike (3074). Bump stops on tarmac: 0-92 steps per stage on 504, 179, 159, 189, 130-200 on RSF 191 (a bumpy tarmac stage, 0.3 % of its steps); droop stop never. So the stop gaps (G) are not what scrapes it.
- Gravel: RSF 345 at plan 8,6 got stuck at 12303 m with the belly on a crest (4578 ground steps, 0.019 m deep; the Fiesta passes with 4 touches), 158 at 8,6 366 steps, 5,4 to 7,5 no touches. A ride +20 mm clears the 345 crest (26 steps; +10 mm: 4754 steps, still finishes; +30 mm 84), halves the ground steps over 345, 158, 162, 389, 615 at 5,4 to 8,6 (7007 -> 2460), costs the numbers in the figures table. Other gravel stages (180, 181, 128) swap which one jams (base: 180 at 8,6 on walls; lift: 180 at 5,4 on walls, 181 at 8,6 on the ground): no net change.
- Springs 50/35 to 80/55 N/mm and bars 6 to 14 kN/m on gravel: no setting beat 60/40 + 9.6 kN/m at the stage level (see `sources.md`); softer springs hit the bump stop more (772 steps at 50/35 against 145 at 80/55 over 16 runs). Left as they are.
- Snow: RSF 531 rolls the Golf at 5,4 at 16.3 km (tilt 151 deg) and the Fiesta Rally2 at the same place (169 deg), RSF 615 rolls both at 8,6; 615 at 4,3 to 7,5 rolls or not by run to run noise in every setup tried (not a test of a setup). 162 and 389 finish at 5,4 to 7,5 in every setup. The studded tyre peaks at 0.70 g on the pad, so plan 8 m/s2 on snow is over the limit: the 162 run at 8,6 sometimes rolls (base no, +20 mm yes).
- Brake share is not lower on snow in this model: pad-snow stops from 100 km/h at 6.77 m/s2 (0.69 g), the ideal front share at 0.65-0.70 g is 0.776-0.786 (CG 0.5875, front weight 62.2 %), so 0.74 over-brakes the rear. Measured (pad, brake-threshold stop m / brake-turn rotation deg/s): snow 0.70 69.1 / 6.55, 0.74 63.2 / 3.88, 0.76 60.3 / 2.88, 0.78 59.8 / 1.31, 0.80 61.5 / -0.84, 0.82 63.3 / -2.40; gravel 0.70 61.6 / 3.96, 0.74 56.4 / 3.81, 0.76 53.9 / 3.53, 0.78 51.7 / 3.24, 0.80 50.2 / 3.17, 0.82 51.6 / 3.06. A full pedal stop (brake100) does not move with the share (all four lock: 57.0 m on snow, 46.6 m on gravel). The autopilot's hard-pedal stops reach 0.57-0.69 g on snow, 0.63-0.81 g on gravel. The 615 crash (all four wheels locking at pedal 0.8, no ABS) is a demand of 1.4 g on a 0.7 g surface: no share cures it.
- Snow single levers on pad-snow (diff power lock 0.3 / 0.6, preload 30 N m, front or rear toe, springs, bars): peak g, 0-100 time within 1 %, understeer gradient within 4 %; coast lock 0.6 cuts lift rotation 2.29 -> 1.59 deg/s alone (not taken: the Golf's front diff is a helical gear, its lock a hardware value, not a surface setting).

**Before and after, whole stages** (stage clock s, steps with the body's ground contact / scenery hull, bump-stop steps FL FR RL RR, droop-stop steps, peak tilt; after = the committed values; tarmac is unchanged and byte-identical after):

| Stage, plan | Before | After |
| --- | --- | --- |
| tarmac 504, 5,4 | 268 s finish; ground 0, props 1806; bump 8 0 0 0; droop 0; tilt 13.2 | same |
| tarmac 504, 8,6 | stuck at the hairpin (4 km) after 164 s; ground 2, hull 1846; bump 17 3 0 0; tilt 15.0 | same |
| tarmac 179, 5,4 / 8,6 | 663 / 554 s; ground 0 / 0; bump 6 0 0 0 / 0 0 0 3; tilt 12.6 / 12.5 | same |
| gravel 345, 5,4 | 1722 s; ground 0; bump 0 0 5 0; tilt 18.4 | 1722 s; 0; 0 0 5 0; 18.4 |
| gravel 345, 8,6 | stuck at 12303 m (924 s); ground 4578; bump 8 0 7 11; tilt 18.0 | 1415 s finish; ground 26; bump 0 0 7 26; tilt 18.9 |
| gravel 158, 5,4 / 8,6 | 511 / 435 s; ground 0 / 323; bump 0 0 0 0 / 0 36 0 0; tilt 17.3 / 17.6 | 511 / 435 s; 0 / 366; 0 0 0 0 / 5 12 0 0; 17.3 / 17.6 |
| snow 389, 5,4 / 8,6 | 191 / 163 s; ground 0; bump 0; tilt 11.1 / 10.8 | 191 / 163 s; 0; 0; 11.1 / 10.8 |
| snow 162, 5,4 | 165 s; ground 2; bump 3 0 15 14; tilt 15.7 | 165 s; 2; 5 0 15 14; 15.7 |
| snow 162, 8,6 | 145 s; ground 19; bump 0 0 22 38; tilt 18.5 | rolled at step 17979 (tilt 160); 1101 |
| snow 615, 5,4 | 864 s; ground 225; bump 6 24 76 49; tilt 35.4 | fell through the ground after a roll (tilt 162) |
| snow 615, 8,6 | rolled (tilt 175), ground 1358 | rolled (tilt 175), 383 |

Wheel-off steps (all four wheels, one stage) are within noise: 345 at 5,4 5637 -> 5697 (8,6: 5732 stuck at 12.3 km -> 9294 to the finish), tarmac unchanged (179: 1156 / 2461). No droop-stop hit in any whole-stage run of gravel 345/158, snow 389/162 or tarmac; 615 8,6 rolled runs only. The two snow rows that got worse (162 8,6 and 615 5,4) are the rolling runs named above: 615 5,4 is a roll in 3 of 5 setups tried (+10, +20 mm and the platform variants) and survives in the others, 162 at 8,6 rolled with +20 mm and not with 0, +10 or +30 mm.

**Figures** (`handling_probe SPEC figures`, pad runs; Golf running mass, CG as the car rests):

The gravel columns are of a centre of gravity 60 mm too high (corrected in [0.1.29](#golf-setups-0129)).

| | tarmac | gravel before | gravel / snow after |
| --- | --- | --- | --- |
| ride frequency front / rear Hz | 2.20 / 2.42 | 1.86 / 1.87 | 1.84 / 1.86 |
| roll stiffness share front | 0.638 | 0.603 | 0.602 |
| CG height m, static stability factor | 0.532, 1.36 | 0.5875, 1.231 | 0.609, 1.190 |
| tilt-table tip, g (tyre peak, margin) | 1.28 (1.17-1.19, 9 %) | 1.105 (0.84, 31 %) | 1.077 (0.83, 30 %; snow 0.70, 54 %) |
| set front share / ideal at 0.6, 0.8, 1.0 g | 0.78 / 0.752, 0.795, 0.838 | 0.78 / 0.764, 0.812, 0.859 | 0.78 / 0.770, 0.819, 0.868 |
| speed at the limiter, 5th gear km/h | 194 | 188 | 188 |
| pad peak g, understeer gradient | 1.186, 0.177 | 0.840, 0.245 | 0.829, 0.246 (snow 0.702, 0.257) |
| step-high overshoot %, lift dr1 deg/s | 8.6, 2.93 | 20.4, 3.34 | 22.0, 2.83 (snow 22.2, 1.85) |
| brake-turn dr1, db1 | -5.38, -0.60 | 3.24, 4.74 | 3.63, 5.00 (snow 1.24, 4.62) |
| stop 100 km/h at pedal 1.0, threshold stop m | 34.5, 41.7 | 46.6, 51.7 | 46.7, 52.4 (snow 57.0, 59.3) |

Open: the committed autopilot should print stop hits and the touch source (the local instrument is 35 lines); the Golf's hull clearance is the car model's (0.18 m under the nose), not a spec value; a snow ride or snow-specific values need a surface that ranks them (road roughness below the mesh, `physical-setup.md` gap 9; a deterministic snow drive, the autopilot rolls on 531 and 615 in every car).

## Braking and launch against NGP and the evidence (`phys-brake-launch`, 2026-12-18)

Question: the all-car sweep (`notes/physical-car.md` "All-car sweep") has ours stopping about 10 % shorter than NGP from 100 km/h in every layout, and launching quicker with two driven wheels (0-60 km/h AWD 1.08 of NGP's time, FWD 0.86, RWD 0.75). Which is nearer the evidence, and why do they differ. Method: `--car-tests --boot --stage pad-tarmac --ct-pairing plain --ct-world flat --ct-noise 0 --ct-tests accel,brake`, `--ct-tyre catalogue` and `--ct-engine realistic` (the sweep's), 12 pack cars (AWD: Fiesta Rally2, Impreza GC8 555, Polo R WRC, Sport quattro, 205 T16; FWD: Clio and 208 Rally4, Golf II; RWD: M3 E30, 911 SC RS, Manta 400, Escort Mk II), one part swapped at a time (`--ct-tyre brush-ngp|brush-default`, `--ct-engine curve`, `--clutch-help off`, `--ct-pairing experimental`), per-step traces (`RERBR_CT_TRACE_DIR`) of both sides, and a tyre-alone table (`rerbr-tyre-model` `tests/sliding_level.rs`).

**Evidence** (published; tyre and surface as stated; pack masses are 1120-1430 kg, 200 kg over the cars' minimum weights, so a factory time at the minimum is a lower bound for the pack car).

| Quantity | Figure | Source (tyre, surface) |
| --- | --- | --- |
| 100-0 km/h, ABS, dry | 31.2-36.5 m (10.6-12.4 m/s²), 7 tyres, Lotus Emira | `autobild-contidrom-sportscars` (UHP road tyres 245/35 R20, 295/30 R20, dry handling track) |
| 100-0 km/h, ABS, dry | 28.8-31.0 m (12.4-13.4 m/s²), 5 semi-slicks, BMW M2 CS; a slick 34.0 m | `tyre-reviews-trackday` (Auto Bild Sportscars, 275/35 R19, 285/30 R20, Vizzola) |
| 100-0 km/h, ABS, road tyres | 36.3-41.7 m (0.94-1.08 g), ten tyres | `notes/tyre-evidence.md` (rally tarmac is above this) |
| Locked wheel over peak (dry asphalt) | 0.73-0.82 / 0.66-0.76 / 0.59-0.67 at 32 / 64 / 100 km/h (TRL PPR496); 0.65-0.885 (Burckhardt) | `notes/tyre-evidence.md` "Published targets" |
| Locked-wheel stop over ABS stop, dry asphalt | +10-14 % (40 km/h: 7.7 m with ABS, 8.6 m without; friction 13 % higher with ABS); model tables +30-50 % | Lorenčič, Sustainability 15:6945 (2023) (search summary, the paper's mean); apmonitor.com and textbook tables (models, not tests) |
| 0-100 km/h, Sport quattro S1 E2 | 3.1 s (480 PS, 1090 kg) | Audi press release 2005 via Wikipedia (surface not stated) |
| 0-100 km/h, Polo R WRC | "approx. 3.9 s" (1200 kg) | `volkswagen-2012-polo-r-wrc-press-kit`, `-2015-...media-guide` |
| 0-100 km/h, 911 SC RS (Group B, 255 PS, 960 kg) | 5.0 s (series SC 6.8 s) | Barth, factory tests, as a search result gives it (secondary) |
| 0-100 km/h, road Golf II GTI 16V 139 PS | 8.0-8.5 s; Celica ST205 road 8.7 s | auto motor und sport, automobile-catalog.com; `toyota-1999-celica-gen7-uk-launch-pack` |

No published 100-0 km/h or launch figure was found for a Group A or Rally4 car on rally tyres: the search found road-car figures and manufacturer claims only. A rally tarmac tyre sits at the semi-slick row, not the road one.

**Braking, 100 km/h, ours over NGP (median, range over 8-11 cars; the Escort Mk II's launch row is NGP's oddity, below).**

| Run | locked stop (`brake100`) | from 150 km/h | threshold stop | locked over threshold stop, ours / NGP |
| --- | --- | --- | --- | --- |
| catalogue (the sweep) | 0.90 (0.88-0.91) | 0.96 | 0.98 (0.97-1.01) | 1.05 / 1.14 |
| `brush-default` (cal. 1.15 / 0.95) | 0.89 (0.88-0.91) | 0.94 | 0.97 | same as catalogue |
| `brush-ngp` (unit calibration) | 1.07 (1.01-1.10) | 1.11 | 0.99 | 1.23 / 1.14 |
| catalogue, kinetic in the type's proportion (branch `phys-brake-launch-kinetic`, 12 cars) | 1.07 (1.00-1.14) | 1.12 | 1.00 (0.98-1.03) | 1.21 / 1.14 |
| `--ct-engine curve` | 0.90 | | | unchanged |

- Threshold braking (the stop a driver or an ABS makes) agrees within 1-3 % (ours 30.5-33.6 m, NGP 30.2-33.8) in every run, and both lie between the UHP and the semi-slick rows: peak grip, brake torque, bias and load transfer are not the difference. Both cars lock all four wheels at full pedal (traces: Fiesta Rally2 at 0.3 s on both sides; 208 Rally4 fronts at 0.15 s and rears at 1.0 s on both sides), so no torque limit is missing and the pedal and bias of the pad test are not it.
- The whole difference is the locked wheel's sliding level. Traces, Fiesta Rally2 from 0.4 s: ours decelerates 11.3 → 12.1 m/s² as the speed falls (1.15-1.23 g), NGP 10.2 m/s² flat (1.04 g); the threshold decel is 12.7 for both. Locked over peak: ours 0.91, NGP 0.80.
- Why ours is high: the car hands the brush the surface's static friction as both levels (`car.rs`, "one grip", from `physics/gap-braking`, right when the compound was calibrated on a unit surface: `brush-ngp`). The catalogue types and `brush-default` are calibrated on 1.15 static / 0.95 kinetic, and the brush scales the static level by `surface / 1.15` and the kinetic by `surface / 0.95`. On the pad (1.30) that is 1.13 and 1.37, so the sliding level goes 21 % over the one the type is fitted to. Tyre alone, 4 kN (`sliding_level`): on (1.30, 1.04) locked μ_x 0.973 / 0.886 / 0.818 at 10 / 20 / 30 m/s, 0.755 / 0.695 / 0.641 of peak (TRL 0.73-0.82 / 0.66-0.76 / 0.59-0.67: on target); on (1.30, 1.30), what the car gives, 1.200 / 1.108 / 1.023, 0.93 / 0.865 / 0.80 of peak (above TRL by 0.1-0.15 at every speed). `notes/tyre-catalogue.md` says the type's locked μ on the pad is 1.04 ("the surface's kinetic level"); the code gives it 1.30.
- Verdict, braking: **threshold braking: agree, and agree with the evidence. Locked wheel: NGP is nearer the evidence than ours.** NGP's locked stop is 1.14 of its threshold stop, the measured published ratio is 1.10-1.14 (at 40 km/h) and the TRL levels imply about 1.3 over a 100-0 km/h stop; ours is 1.05, under the measured range. A rally driver does not lock, so the metric is the sliding model's check, not a braking figure.
- Change (on branch `phys-brake-launch-kinetic`, merge pending): the car's kinetic level in the tyre's own proportion on a hard surface class (`Tyre::kinetic_over_static`, 1 for a pack tyre; `Tyre::kinetic_level` in `wheel.rs`, called by `car.rs`; hard classes `tuning::HARD_CLASSES` = NGP's 2 tarmac, which concrete reads as, and 4 rock: cobbles, setts; the two blended tags' ratios by the blend), and the grip whole as both levels on every loose class (0 fallback, 1 gravel, 3 snow, 5 ice and grass). Evidence for the split, **D** (data in the library): Macnabb et al., ESV 98-S2-W-36 (`macnabb-1998-esv`), recently graded loose gravel, from 50 km/h, six ABS cars and one without: locked 0.59-0.66 g against ABS 0.37-0.52 g, 10-38 % better locked, no appreciable vehicle rotation; NHTSA DOT HS 808 875 Tables A1/A2 (`nhtsa-1999-abs`), locked over ABS 1.12-1.42 per car on gravel; the same ratio on hard wet Jennite is 0.54-0.62 (a locked tyre there is under the peak). The paper's introduction adds snow-covered roads without a table: for snow the evidence is **G** (the same wedge, one line of reasoning; no snow table found in the library). The class set is the world's material classes, not fitted to NGP. Locked stop on the pad 0.90 -> 1.07 of NGP, locked over threshold 1.21 (inside the published range), threshold unchanged. Six cars (Fiesta Rally2, 208 Rally4, M3 E30, 911 SC RS, Impreza GC8, Golf pack; all tests, `--clutch-help off`), pass 222 -> 237 of 384 on tarmac (brake100 0 -> 9 of 24, brake150 9 -> 14 of 30, circle 28 -> 30, brake-threshold 24 -> 22, lift 2 -> 1); gravel 146 -> 146 and snow 121 -> 121 (bit-identical rows; the first try, the ratio on every class, gave 136 and 118: the tarmac proportion on a surface it was not fitted on moved the locked rows 20-25 % off NGP). Peak lateral g moves 0.95-0.99 of NGP's on the Fiesta (1.232 -> 1.185 against 1.249) and the 208 (1.216 -> 1.179 against 1.196), and 1.065 -> 1.006 on the Impreza; brake-in-turn yaw dr1 moves by 5-10 deg/s on four cars (Fiesta -0.96 -> -8.2, NGP +3.7; 208 +0.5 -> -5.0, NGP -0.6; 911 13.3 -> 7.3, NGP 13.1; Impreza -6.6 -> -9.6, NGP +5.2): the lateral sliding level follows the same ratio.

**Launch, ours over NGP.** The sweep's layout split came from the test driver, not the car.

- The straight-line driver's launch law (clutch released at a rate that grows with the revs, pressed back in over 20 % drive slip) had a 4 s clock from the start of the run, neutral included. Ours engages first in 0.15 s; NGP's gearbox takes 3.5 s from neutral (first gear at 4.48 s in every NGP trace, any car), so the clock ran out 0.5 s after NGP's launch began and the driver dumped the clutch: NGP's rear wheels at 78 % slip at 3 m/s (M3, 14 m/s rim speed), the launch a plain dump, where ours held 16-28 % by the clutch (0.23-0.27 pedal). Fixed (`rerbr-car-tests` `launch_pedals`: the clock counts in gear): NGP's launch is then slip-held like ours.
- Escort Mk II and the other NGP oddities: with clutch help on (NGP's default and the sweep's) NGP stalls and creeps (Escort Mk II 0-60 km/h 10.3 s); with the fix and `--clutch-help off` NGP gives 3.02 s (ours 2.47). The clutch pedal does nothing under NGP's clutch help (`autopilot/mod.rs`), so the closeness pad's launch metrics compare ours with NGP's aid, not NGP's clutch, unless `--clutch-help off`.

| 0-60 / 0-100 / 400 m, ours over NGP, median (range) | AWD (5; 2 in the first row) | FWD (3) | RWD (4) |
| --- | --- | --- | --- |
| old clock, clutch help on (the sweep's driver; 9 cars here) | 1.11 / 1.08 / 1.03 | 0.88 / 0.92 / 0.97 | 0.73 (0.24-0.79) / 0.82 / 0.94 |
| fixed clock, clutch help on | 0.81 (0.70-0.83) / 0.92 / 0.99 | 0.82 / 0.89 / 0.96 | 0.72 (0.24-0.74) / 0.82 / 0.94 |
| fixed clock, clutch help off | 0.85 (0.76-0.87) / 0.95 / 0.99 | 0.90 / 0.93 / 0.97 | 0.81 (0.78-0.82) / 0.88 / 0.96 |
| + `brush-ngp` tyre | 0.85 / 0.95 / 0.99 | 0.90 / 0.93 / 0.97 | 0.81 / 0.87 / 0.96 |
| + `--ct-engine curve` | 0.89 / 0.97 / 1.00 | 0.90 / 0.94 / 0.98 | 0.83 / 0.90 / 0.97 |
| `experimental` pairing (NGP on our brush and the realistic engine; `--clutch-help off`) | 1.06 / 1.06 / 1.02 | 0.83 / 0.92 / 0.97 | 0.95 / 0.96 / 0.99 |

- With the driver fixed, the layout split is gone: ours leads by 10-20 % to 60 km/h, 5-12 % to 100 km/h and 1-4 % over 400 m, in every layout. Swapping the tyre moves nothing (0-1 %); our curve engine takes 2-4 % off the lead; and with NGP on our brush and engine (`experimental`) the RWD lead is 5 %, so the remainder is bare NGP's own tyre and engine (its sliding tyre spins the driven wheels 40-55 % in first, 208 trace: slip 0.45-0.54 at 0.3-1.0 s; ours 0.41 held by the guard). The experimental pairing's AWD (1.06) and FWD (0.83) split is a different comparison and not read here.
- Traction limit, ours: a RWD car on the pad (μ_x 1.28, rear share 0.5-0.6 at rest) can launch at `μ g b / (1 - μ h/L)`: M3 E30 0.85 g, 911 SC RS 1.07 g; ours averages 0.84 g (M3, 16.7 m/s in 2.02 s) and 0.91 g (911): at the limit, held there by the slip guard and the clutch; NGP 0.66 g and 0.63 g (old driver), 0.66 and 0.74 g after the fix. The AWD cars (Fiesta 0.86 g, Impreza 0.87 g) use 0.67 of the grip's 1.28 g: clutch- and torque-limited, not traction-limited. The Escort Mk II's NGP launch still stalls with clutch help on (the 0.24).
- Evidence: Sport quattro 3.1 s (Audi): ours 3.05, NGP 3.38 (1259 kg pack); Polo R WRC 3.9 s (VW, 1200 kg; pack 1401 kg): ours 4.12, NGP 4.33; 911 SC RS 5.0 s (Barth, 960 kg; pack 1160 kg): ours 3.98, NGP 4.53. Ours is within 2-6 % of the AWD claims at 200 kg more mass and NGP is 9-11 % over; for the 911 neither fits (ours 20 % under, NGP 9 %), and the claim is a secondary read of a road-tyre test, with 960 kg, against our 1.28 grip level: the RWD figure does not separate them. For Golf II the spec car (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, closeness `--ct-spec`) gives 0-60 3.12 s (NGP 3.07), 0-100 6.64 (6.17), 400 m 14.69 (14.37), against the road car's 8.0-8.5 s (139 PS) for a Group A car of more power and less mass: no figure.
- Verdict, launch: **no defect in the car; the sweep's difference was the test driver**. What is left (10-20 % to 60 km/h, falling to 1-4 % at 400 m) is the launch phase: ours holds the clutch at the slip guard's 20 % and runs at the grip's limit; bare NGP's spinning tyre does not, and no published figure for a rally car's launch separates them (the AWD claims favour ours slightly, the one RWD claim NGP). It is a launch-control quality, not a mechanic: a real car without launch control or clutch aid lands between the two.

**Golf spec car, brakes:** 100-0 locked 34.5 m (NGP pack 38.7, 0.89: the same as the packs), threshold 41.6 m against NGP's 33.6 (bias 0.78 locks the rear early, `Golf handling` above): the Golf's known bias gap, not new.

**Recommendations.** (1) Merged: the launch driver's clock (test only, `rerbr-car-tests`; NGP's path untouched). The sweep's launch rows and `notes/physical-car.md` "All-car sweep" read with it: rerun the sweep's accel column before quoting it. (2) For your decision: merge `phys-brake-launch-kinetic` (the catalogue types' sliding level back on their fitted proportion; locked stops 1.07 of NGP, inside the published range; peak g and trail-braking yaw move by the figures above), or keep the car's one grip and accept locked stops 10 % under NGP, below the measured range. The alternative of feeding the world's own kinetic (1.04 on the pad) is within 3 % of it on tarmac and would carry the material's own ratio on other surfaces, but is the "double count" the earlier fix removed for the unit-calibrated packs; not tried. (3) No change to the brakes, bias or catalogue values; no change to the engine or driveline for the launch; the pad's launch metrics should run with `--clutch-help off` for NGP (the pedal then works) or compare both cars under their aids.

**The kinetic hand-off on stages and the other surfaces** (whole-stage physical autopilot at the default plan, five cars, with the ratio on every class; the pad and probe rows below with the hard-class rule). (a) RSF 345 (gravel): bit-identical on every car, before and after (the loose tyre ignores the kinetic level; the rule keeps it so). (b) RSF 504 (tarmac) outcomes are chaotic around the 4 km hairpin wedge: five of five finish before, four after (Escort Mk II stuck after four recoveries at the hairpin; times 208 303 -> 330 s, Fiesta 260 -> 267, Golf 267 -> 269, M3 266 -> 264); RSF 615 (snow) flips both ways with the ratio on every class (before 2 of 5 finish, after 3 of 5), so single runs there are no signal; it was not re-run with the rule (snow keeps the one grip, so its rows are the before's but for any tarmac stretch). Wheel locking in turns rises on tarmac (Fiesta 504 lock-in-turn steps 1 -> 22, 208 3 -> 16); the autopilot uses the handbrake only on the start line. (c) Golf `handling_probe` brake-in-turn on tarmac, before -> after: stops from 100 km/h straight 31.6 -> 35.7 m (fronts now lock, at 0.89 s), from 140 km/h 64.4 -> 75.0 m; 70 km/h pedal 1.0 sideslip 28 -> 16 deg, heading change 31 -> 18 deg; 100 km/h 0.1 amp pedal 1.0 sideslip 2.9 -> 5.4 deg; on a gravel plane (class 1, `SURFACE=gravel`) every row is bit-identical. L2 locked decel 1.13/1.17/1.25 g -> 0.94/0.97/1.14 g (theory 0.94/0.97/1.14: the validation helper hands the tyre's ratio on the plane's class 2); L3 unchanged. One test moved with it (`a_locked_diff_gives_a_lone_live_wheel_its_axles_drive` runs at 0.4 throttle: the live wheel's doubled drive, still the mechanism, spun in the lower sliding level at full throttle).

**Unverified.** The launch evidence rests on three manufacturer claims (surface and tyre unstated) and one secondary read; no published Group A, Rally4 or Rally2 braking or launch figure was found. The kinetic-ratio branch was measured on six cars (full set) and twelve (brake only), noise 0, flat pad; the stage runs of 504 and 345 are one run each, 615 was not run with the hard-class rule. NGP's gearbox takes 3.5 s from neutral to first for a reason not read in the port (the same on every car). The 8-11 car medians include the Escort Mk II only where noted.

## Physical 0.1.11 against NGP (a4427ab83)

Flat pads, `--car-tests --ct-world flat --ct-noise 0 --ct-engine realistic`, default 7 ms, 64 metrics each
on Alpine A110 Rally RGT, Audi quattro A2, Citroën C2 GT, Escort RS Cosworth, Fiesta Rally2, Lancer Evo II,
208 Rally4 and Porsche 911 SC RS. The seven LSP files per car match the RSF archives. The counts measure
agreement within the bands in `car_tests.rs::specs`. Several metrics describe the same manoeuvre.

| Surface | Reference | Physical tyre | Within band / 512 | Whole car × test failures |
| --- | --- | --- | ---: | ---: |
| Tarmac | NGP | Catalogue | 297 | 9 |
| Gravel | NGP | Catalogue | 238 | 21 |
| Tarmac | NGP brush | Pack brush | 340 | 5 |
| Tarmac | Experimental | Catalogue | 335 | 8 |
| Tarmac | Experimental | Pack brush | 375 | 2 |

- The last row is the project's matched comparison (target 90% and no whole-test failures). The Alpine misses
  all acceleration bands, the Porsche both lift bands. On catalogue tarmac against NGP, 0.1.8 (4c117598b)
  passed 299. All 512 NGP values stayed identical, 11 rows entered tolerance and 13 left.
- Tarmac against NGP, catalogue, medians of paired differences. All top speeds and 7/8 peak lateral g pass.
  Time to 100 km/h is 0.32 s shorter. From 100 and 150 km/h full-pedal stops are 2.66 and 11.71 m longer.
  Threshold stopping distance from 100 km/h passes on all eight. Every car's CG rides 6.5–10.6 mm higher.
- Porsche full pedal from 150 km/h, NGP 79.76 m, 0.1.8 84.93 m, 0.1.11 92.81 m. Removing just the wheel spin
  reaction in a diagnostic build gives 84.99 m. With it the left rear minimum load above 1 m/s falls from
  1699 to 1357 N and lock starts at 0.69 s instead of 2.32 s (NGP 1.30 s). At 1/720 s ours gives 93.00 m
  and 0.68 s. Check pitch load transfer, bias and post-peak friction together before tuning.
- Tarmac braking in a turn, the median absolute error in yaw-rate change at 1 s against NGP is 5.24°/s at
  the same 40% pedal and 9.53°/s after matching deceleration. With the matched experimental pairing it is
  20.71 and 24.94°/s. All eight decelerations pass but zero of 16 yaw and sideslip changes pass in that pairing.
  The test uses each model's steering at a common fraction of its own peak g. Report both pedal and deceleration
  comparisons. The Fiesta's yaw-rate change even reverses sign between 40% and 48.1% pedal on catalogue tyres.
- Gravel against NGP, catalogue, 7/8 peak lateral g pass but only 1/8 steering inputs for 0.4 g. Median paired
  steering is 18% lower, low-step yaw gain 27% higher and roll at 0.4 g 32% lower. Threshold braking from
  100 km/h is 6.25 m shorter. Check the steering ratio and lateral force at small slip before changing peak grip.
- First 5 km under the autopilot (A110, C2, Fiesta). All six paired times are within 1.6% on RSF 504 tarmac
  and 345 gravel, with 60/66 corner minimum speeds within 5%. RSF 615 snow has no paired finish. The physical
  Alpine and Fiesta rolled and stopped at 1076 and 4028 m. NGP's C2 stopped at 3941 m after four recoveries.
  A separate physical Fiesta autopilot run with safe damage rolled near the same bend (178° maximum tilt).
  Reducing the speed cap from 30 to 24 m/s got it past 5 km with maximum tilt 16.4° over 42000 steps.

### Golf mechanics and the bicycle model

- **Hub inertia depends on body roll.** A paired free-flight test on the Golf (default tyres) measures the change
  in velocity of the mass-weighted sprung centre and four hubs. After 0.30 s apply 1140.5 N·s at the sprung centre
  in one run, then difference the mean velocities 0.30–0.60 s later. With a world vertical impulse the expected
  1 m/s becomes 1.000 upright, 1.044 with −0.058 sideways at 0.6 rad roll and 1.137 at 90°. At 90° a world
  lateral impulse gives 0.885. Quartering the 7 ms step leaves both errors. In `Car::advance_hubs` the suspension
  follows the rotated travel path, while `Car::step` subtracts hub inertia along world X and Y. At 90° one
  direction counts twice and one is missing. In a diagnostic build, projecting acceleration less gravity onto
  the plane perpendicular to body up gave 0.990 and 1.000 at 90°. A general solution needs the actual paths
  and reactions, including on banked ground.
- **Brake heat at lock.** The rear wheel of a neutral Golf after 100 × 7 ms coasting from 0.5 m/s spins at
  1.464 rad/s (1.05 J). In the first airborne step, half and full pedal both stop it. `Car::step` charges the
  disc 1.37 and 2.74 J from requested torque times mean speed. `driveline/state/solve.rs::braked` limits the
  impulse but does not return it for heating. The excess at full pedal is below 0.002 °C here.
- **H3 is partly a reference mismatch.** The ignored Golf test gives 0.04509 rad/s after 3 s against 0.05812
  (−22.4%). Evaluating its bicycle at the measured 22.76 m/s gives 0.05455. Using the mean front minus rear
  heading projected on the road (0.369° versus 0.399° at init) gives 0.05037. Allowing for the measured 25 N·m
  restoring moment via an equivalent steer reduction of 0.009° gives 0.04915 (−8.3%). These are diagnostic
  substitutions using the car's outputs. H3 remains an independent failing comparison with the original inputs.

## Physical 0.1.12

Same eight cars, pads and pairings as 0.1.11. All 2,560 reference values unchanged. Results within band
out of 512, with whole-test misses in parentheses. A miss means no passing metric for one car and manoeuvre.

| Test | 0.1.11 | 0.1.12 |
| --- | ---: | ---: |
| Tarmac catalogue against NGP | 297 (9) | 293 (9) |
| Gravel catalogue against NGP | 238 (21) | 239 (24) |
| Tarmac pack brush against NGP brush | 340 (5) | 335 (5) |
| Tarmac catalogue against experimental | 335 (8) | 336 (6) |
| Tarmac pack brush against experimental | 375 (2) | 376 (2) |

- Golf `wheel_momentum.rs` checks the combined mass’s impulse response up to 90° roll. After 0.7 s at 40%
  brake, the mean front load over the next 0.5 s rises 1,422 N over coasting at both 7 ms and 720 Hz.
  Whole mass × deceleration × CG height plus lost spin momentum per second, divided by wheelbase, gives
  1,382 N. The difference includes drag, pitch motion and suspension geometry. An isolated rear wheel now
  dissipates its opening energy at either pedal and zero on the next held step.
- Golf `validation_handling.rs` H3 at 3 s gives 0.04536 rad/s against 0.05812 nominal, 0.05459 with a separate
  straight coast, 0.04935 adding predicted roll steer and 0.04804 including aligning moments from the steady
  tyre curves (−5.6%). The corrected comparison runs at 10% tolerance. The nominal one remains ignored.
- Gravel median steering at 0.4 g moves from −18% to −15%, small-step yaw gain +27% to +20%, roll −32% to
  −34%. Peak lateral g passes 6/8, down one. Threshold stops from 100 km/h are still 6.11 m shorter.
- `brake-turn.csv` records each pedal trial and marks the scored one. Median absolute yaw-rate change error
  at equal pedal and matched deceleration is 2.76 and 6.48°/s on tarmac catalogue against NGP, 17.60 and
  24.69°/s on the matched experimental pairing. The latter passes 1/16 yaw and sideslip changes. Steering inputs
  can still differ. The Alpine’s acceleration and Porsche’s lift remain the two matched whole-test misses.
- `RERBR_CT_TRACE_DIR` pad and straight traces append longitudinal force (N), aligning moment (N·m) and
  applied brake work (J/step) for each wheel. Unavailable NGP channels are empty in these columns.
- Porsche full brake from 150 km/h, 92.80 m against NGP 79.76 m. Front and rear lock at 0.378 and 0.686 s
  against 0.760 and 1.297 s (absolute left rim speed below 0.1 m/s). At 1 s the physical car still travels
  at 32.26 m/s. All wheels are locked, the discs receive zero work and the left tyres brake at 2,843 and
  1,973 N. No bias or sliding-friction retune.
- First 5 km, same three cars. Five of six tarmac and gravel time pairs agree within 2%. The C2 took 260.2 s
  against 244.2 s on tarmac after two recoveries within 10 m of the start. In snow the physical Fiesta finished
  (268.0 vs 240.4 s), the Alpine and C2 rolled at 1,095 and 1,501 m. The fall detector now counts only
  uninterrupted loss of wheel and body contact over 2.1 s. The Alpine previously tripped it during the roll.
  With `RBR_CT_STAGES=615` and `--ct-tests stage --top-speed 24` on both drivers, the physical Alpine and C2
  finished and the Fiesta rolled near 1,090 m. NGP’s C2 stopped at both speeds. The default stays 30 m/s.
- A newly built car’s unplaced sprung centre was at z=0. With hard-stop reactions this gave a synthetic
  car about 200 kN per tyre on its first step. Construction now starts the tyres at the plane before a
  direct settle. Explicit placement is unchanged (`wheel_momentum.rs`, `aids.rs`, `stall.rs`, `flat_tyre.rs`).

## Physical 0.1.13 and 0.1.14

`--ct-pairing paired --ct-world flat --ct-noise 0 --ct-tyre catalogue`, the same eight packs as 0.1.12.
The pad controller, distance and sideslip now use the whole-car CG, including angular velocity at the offset.
At 720 Hz the pad controller previously counted 1.008 s per second. It now takes the actual step. Both
corrections affect comparisons across versions. Physical 0.1.13 heats a rolling tyre by the resisting
torque actually applied times spin, including the low-speed fade. 0.1.14 changes only stage contacts.

Median physical minus reference, 7 ms. Steer at 0.4 g, low-step yaw gain and roll at 0.4 g are relative.
Each row requests 512 metrics. Passes below are over available pairs. Missing snow metrics include 48
physical roll measurements and additional experimental Alpine results.

| Pad | Reference | Pass / pairs | 150 km/h stop | Steer | Yaw gain | Roll |
| --- | --- | --- | --- | --- | --- | --- |
| Tarmac | NGP | 292/512 | +11.77 m | −3.8% | +6.1% | −26.4% |
| Tarmac | Experimental | 344/512 | −1.20 m | +4.0% | −3.8% | −5.5% |
| Gravel | NGP | 222/512 | −5.09 m | −15.9% | +20.2% | −35.2% |
| Gravel | Experimental | 379/512 | −3.93 m | −2.4% | +0.8% | −3.0% |
| Snow | NGP | 158/464 | +11.27 m | −3.9% | +4.9% | −37.0% |
| Snow | Experimental | 288/449 | −1.61 m | −8.1% | +9.2% | −7.4% |
| Tarmac pack brush | NGP | 270/512 | +11.90 m | −11.2% | +14.4% | −27.8% |
| Tarmac pack brush | Experimental | 389/512 | −2.50 m | −2.7% | +2.8% | −8.0% |

- Porsche tarmac 150 km/h stops, distance and first front/rear lock in seconds. Physical 92.85 m (0.378/0.686),
  NGP 79.76 m (0.760/1.297), experimental 89.81 m (0.242/2.432). At 720 Hz physical gives 93.04 m
  (0.383/0.681). Minimum rear load over 0.5 s at the standard steps is 2707, 2298 and 2572 N respectively.
- Median absolute error in yaw-rate change after 1 s of tarmac corner braking against NGP and experimental
  is 3.29 and 18.44°/s at matched deceleration, 3.19 and 15.77°/s with equal steering amplitude and pedal.
  All eight pairs entered steadily. On the pack brush the latter errors are 4.40 and 15.30°/s. With the
  experimental steering and pedal the physical Porsche locks its inside front at 0.581 s (pack brush 0.917 s),
  experimental keeps rolling through 1 s. The runs still have independent entry speed control.
- Stage 615 with the same physical build as the catalogue pads. The initial Alpine and C2 impacts were
  ground features inside the nose, with backward impulses of 5.65 and 8.43 kN·s along world y at 0.50
  and 0.20 m off line. Instrumented traces matched the original physical runs byte for byte. Neither car
  touched props or brake walls. 0.1.14 restricts edge and vertex normals to directions the mesh supports.
- First 5 km of 615, default 30 m/s cap. Physical 0.1.13 → 0.1.14, then bare NGP and experimental
  (same reference drives for both physical versions). Alpine rolled at 1,095 m → 259.9 s, 246.8 and
  425.4 s. C2 rolled at 1,501 m → 239.5 s, stuck at 3,941 m after four recoveries and 436.0 s.
  Fiesta 268.0 s → rolled at 4,110 m, 240.4 and 334.0 s. The Fiesta reaches world y = −70 m
  3.53 m off line at 24.8 m/s with repeated full-lock corrections (previously 0.75 m at 29.8 m/s,
  NGP 1.31 m at 3.0 m/s, experimental 2.49 m at 2.9 m/s). Closed-loop runs do not isolate steering
  from the contact response. Snow stability remains open.

## Published five-link suspensions

[Benchmarks](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs) use left wheel coordinates in mm
relative to the design wheel centre. Each table closes throughout its test range without extrapolation.
Run `cargo test -p rerbr-car-physics --test all multilink -- --nocapture`. Graph readings are approximate.
The tolerances are engineering checks on these comparisons, not confidence intervals.

- **Unloaded wheel path.** [Knapczyk & Maniowski, 2010](https://journals.pan.pl/Content/104295/PDF/02_paper.pdf#page=9),
  Table A1, Fig. 5a. The authors took the spring and damper off a front suspension for the rig test.
  Fixed steering, rods 1, 2, 4, 5, 3. At 11 points from 80 mm droop to 120 mm bump, lateral displacement
  differs by at most about 1.2 mm from the midpoint of the two measured traces read by eye. We infer positive
  displacement in the plot is inward. The rigid linkage cannot reproduce the spread or the loaded compliance in Fig. 5b.
- **Rear geometry.** [Simionescu, ch. 6](https://faculty.tamucc.edu/psimionescu/PDFs/Simionescu-Dissertation-2004.pdf#page=126),
  Tables 6.4 and 6.5, Fig. 6.8. Two computed designs compared in the thesis with a Mercedes 190. Subtract
  (705, 0, 302) mm from body points, keep upright points local, map both to (−y, x, z). Both solve through
  ±150 mm. With the paper's 314 mm rolling radius, the contact path gives static roll centres 73.17 and
  149.98 mm against 73.2 and 150.4 mm. These are geometry checks, not measurements of a Mercedes.
- **Steered front.** [Knapczyk & Maniowski, Audi A4](https://journals.pan.pl/Content/125021/PDF/7_MECHANICAL_50_2003_1_Knapczyk_Dimensional.pdf#page=21),
  §5. Measured component dimensions, synthesised mounts and tie rod. Use final values on p. 112
  (lower mounts +75 mm up, rod 3 length 239 mm, B3 height 291.3 mm). Solve the five lengths at knuckle
  origin height 270 mm. B6 is 40 mm inboard along the wheel axis, giving the design centre
  (42.475, 747.806, 269.531) mm. Order 1, 2, 4, 5, 3 puts the spring on rod 1 as described on p. 94.
  Physical prescribes wheel rise, then holds the first outer joint's height through steer. The paper uses
  knuckle travel and spring length. Rounded dimensions, travel definitions and the paper's synthesis all limit agreement.

| Audi comparison | Physical | Published synthesis | Car target |
| --- | ---: | ---: | ---: |
| Track at −20 mm, mm | 1494.8 | 1495 | 1495 |
| Total toe-in at −20 mm | 0.33° | 0.1° | 0.3° |
| Camber at −20 mm | −0.44° | −0.6° | −0.7° |
| Caster / kingpin inclination at −20 mm | 3.46° / 4.21° | 3.4° / 4.5° | 3.1° / 3.6° |
| Roll centre at design height, mm | 36.2 | 43.0 | 44.9 |
| Inner minus outer at 20° mean steer | 2.23° | 1.9° | 1.6° |
| Inner / outer steer from centre at 80 mm rack | 37.28° / 29.62° | ≈38° / 30° | — |

Table 1 and Fig. 10, mean steer per the text and caption. Across six readings of Fig. 8a from −80 to +80 mm,
camber is within about 0.18° of target. Toe **change** per wheel from design is within about 0.05° of the second
synthesis, but absolute toe misses the car target by up to 0.51° at full droop and even differs in sign. The authors
also report poor toe agreement on p. 112. Check measured toe through travel on each car before tuning handling.

**Numerical check.** Seven travel settings × 161 rack settings on the Audi geometry, both spanning ±80 mm,
against the [independent rigid body](../crates/rerbr-car-physics/tests/joints/mod.rs) with the same spring assumption.
Peak differences are 0.004 mm at the centre, 0.003° in wheel direction, 0.40% in steering leverage and 0.0037 m/m
in hub translation per metre of rack including screw pitch. Linear rack interpolation on 17 rows missed by up to
16.1% in leverage and 0.47° in direction. This isolates table error. It cannot verify the spring assumption or real rack forces.

## Suspension bushing trial

Run `cargo test -p rerbr-car-physics --test all bushing -- --nocapture`. The [static rig](physical-car.md#suspension-bushings)
holds the rack and spring at the design pose. It takes force in N and moment in N·m at each wheel centre.
A brake force at the patch and a traction force at the hub give different moments.

- **Double wishbones.** [RACE Standard](https://race.software/wp-content/uploads/2023/08/RACE-Software-Demo-Simulation-Double-Wishbone-Suspension-STANDARD.pdf#page=10)
  and [Advanced](https://race.software/wp-content/uploads/2023/08/RACE-Software-Demo-Simulation-Double-Wishbone-Suspension-ADVANCED.pdf#page=10)
  are independent simulations. [Twenty slopes](../crates/rerbr-car-physics/tests/bushings/race.rs) use their
  points and rates. Inward side force gives −0.0358 and −0.0263° toe-in per kN against −0.036 and −0.026°.
  Brake patch recession is 3.586 and 2.398 mm/kN against 3.60 and 2.41. Treating the two legs as separate
  compliant rods missed lateral steer by more than a factor of four.
- **Five-link rig, unresolved.** [Knapczyk & Maniowski](https://journals.pan.pl/Content/104295/PDF/02_paper.pdf#page=9)
  Fig. 5b shows roughly +3 to +4 mm/kN longitudinal **hub** displacement over ±1 kN at the patch.
  With Fig. 7 C0 rates read by eye, Table A1 points and Table 1 braking torque, the fixed-travel
  slope is −0.664 mm/kN. At −1 kN the patch goes back 4.584 mm while the hub goes forward 0.664 mm.
  Releasing travel with a wheel rate estimated from 450 kg and 1.3 Hz brings the slope to +1.021 mm/kN.
  The exact ride constraint and rate during the test are unknown. The test verifies force and moment
  balance and reports this discrepancy separately.
- **Running car.** In a synthetic five-link brake turn, hub motion is 0.193 mm at 7 ms and 0.194 mm
  at 1/720 s. [GT86 track logs](gt86-replay.md#front-bushing-trial) check the handling sensitivity.
  No measured bushing rates were available for the GT86.

### How far a guessed front response carries

On temporary copies of the nine car specs, `handling_probe` with `step-steer 80 0.06` on tarmac
gave 6.5–10.9% less peak lateral acceleration at the same steering input with the GT86 trial
front mode. A milder mode gave 1.4–2.3% less. With the gravel variant on the hard pad the respective
ranges were 6.5–10.4% and 1.4–2.2%. These compare steering response, not maximum available grip.
No car has a matching measured curve.

The mild trial sets the left wheel's lateral mode to 6.25 MN/m with −2.2 rad/m yaw and a guessed
20 ms time constant. This gives 0.16 mm and −0.020° per kN applied to the left at the hub.
[Jing et al., Figs. 9, 11 and 15](https://iopscience.iop.org/article/10.1088/1757-899X/231/1/012186)
report about 0.16 mm/kN and show why the toe response depends on steering assistance and test conditions.
The yaw magnitude is within [DYNATUNE's suggested lateral toe range](https://www.dynatune-xl.com/uploads/1/2/6/7/12673370/dynatune-xl_10_step_suspension_design_1.pdf#page=8).
Both are general references. The mode is a sensitivity test only.

## Against free bodies on joints (`physics/multibody-check`, 2026-12-27)

`tests/validation_multibody.rs`: the car against itself in maximal coordinates (`tests/joints`): each wheel carrier a free
rigid body, its arms rods, a strut a slide, the joints' forces solved with the accelerations. The real `Car` drives over
4 mm waves, leaning on their slope (rolling, turning, braking, on the throttle), in 0.1 ms steps; at 24 instants the joints take its state and its
tyres' and springs' forces. Independent of the tables, `J`, `path_ratio` and the lever code; not of the tyres' and
springs' forces or a car's numbers, which both share.

- **Multilink** with five distinct joints per wheel. Four drives each on synthetic links and on the Audi front
  and first Simionescu rear joint offsets above, both with the synthetic car's track, tyres, alignment and springs.
  The reported position errors are under 0.001 mm and spin axis errors under 0.000001 rad. The largest RMS
  steering difference against the road contribution rounds to 0.01 FFB units. With shared outer joints the
  solver recovers double wishbone steering, wheel paths and knuckle rotation at shared nodes (`tests/multilink.rs`).
- **The mechanics agree** on struts, double wishbones, semi-trailing arms, swing axles, a live axle on four links and the
  Golf's trailing arms: wheel centres within 0.11 mm, the body's force within 10 N and its moment within 17 N m,
  each hub's travel within 9 N of 200-700, the steering torque within 0.3 %. So do the Alpine, Saxo, Sierra, 037 and 205 (`RERBR_CHECKS_CAR=<folder>`).
  Not checked: the Volvo's axle (five links hold it twice; its table is their least squares), the beam's roll steer
  (2e-3 rad, which arms alone do not have), static camber and toe (taken out).
- It fails on each of: the patch without the carrier's turn, brakes that do not turn it, the hub's mass by its rise alone, a
  live axle's other wheel left out, the steering ratio at the wrong travel.
- **What the steering torque leaves out** (rms, FFB units, 2 pi times N m at the rim; the road's part is what we send):

| Golf | Road | Wheels' spin (gyroscopic) | Shafts, and wheels gathering speed | Hubs |
| --- | --- | --- | --- | --- |
| Rolling straight, 25 m/s | 3.1 | 6.2 | 0.4 | 0.1 |
| Turning, 22 m/s | 69 | 10 | 2.2 | 1.0 |
| Braking and turning | 59 | 8.7 | 7.1 | 1.0 |
| Throttle and turning, 14 m/s | 34 | 7.0 | 15 | 1.0 |

  Spin: a wheel that rises also leans, and its spin turns that into a moment about the steering axis; it cancels where both
  wheels rise alike. Shafts: a driven wheel's force works at the hub's height on the steering axis, ours at the patch
  (`notes/physical-car.md`, "Front drive on tarmac"; the estimate there holds). Neither is in the force: each was tried as a
  switch and removed (`notes/physical-car.md`, "Force feedback").
- **What the motion leaves out** is small: the same moment on the travel (up to 46 N of a hub's 320 on swing axles, 35 on
  a live axle, 12-29 on the others; the body has it whole), the aligning moment's work on the travel (under 10 N), and `F (R_roll - R_loaded)` in
  pitch (up to 25 N m).

## Against shafts and gears (`physics/multibody-more`, 2026-12-28)

`rerbr-car-physics/tests/validation_driveline.rs`: `DriveState::step` against crank, gearbox input, centre, shafts, cages and
wheels as separate bodies, their gear forces solved with the accelerations, rubbing in clutch, locks and brakes, in 4 us
steps. Front, rear and four wheel drive with open, plate, viscous and locked differentials through seven drives (launch, one
side on ice, overrun, braking, handbrake, a dropped clutch, reverse). The clutch's and locks' sizes are shared, so not checked.

- **The mechanics agree**: the wheels within 0.3 rad/s where they change by 7-220, the crank within 0.9. It fails on each of:
  the split swapped, the overrun's loss, the lock's share doubled or its ramps swapped, 5 % on the clutch's reaction, the
  centre lock held under the handbrake, the viscous law linear.
- **A broken driveshaft** agrees too since 0.1.54, on all seven cars: the wheel that is left within 3 N m of up to 1130 (178 by
  the shafts through plates with 80 of preload, 18 of it from the test's heavy stub).
- **Open, a centre's preload** is taken as at the wheels; only the viscous rating goes through the final drive
  (`BuiltDiff::build`). None of our cars has one.

## Nothing from nowhere (`physics/multibody-more`, 2026-12-28)

`rerbr-car-physics/tests/validation_conservation.rs`: momentum, turning and energy of body, hubs and wheels at 1/720 s, from
the car's reads, against what the road, the weight, the air and the springs put in: waves, a slalom, a full stop, drops of 1 and
1.5 m, and 2 s of rolling through the air. The synthetic car and the checks' car.

- **It adds up**: momentum within 0.4 %, turning within 2.5 % (33 N m s) on the road and 1.1 % in the air. Ten times finer
  steps leave a fifth of it, so it is the step's. Energy within 0.7 % of what goes through; landings on the travel stops lose
  up to 1.4 %, and nothing gains more than 0.7 %.
- It fails on each of: the gyroscopic term, the hubs' share of the body's turn, the wheels' reaction, half the Coriolis term, the
  aligning moment, the road's force at the hub, the hubs' weight.
- **Left out, the crank's own spin**: the body does not take its reaction. In the air at full throttle in second the Golf's
  gains 49 N m s against its wheels' 128, so its nose should rise 0.12 rad/s where ours does 0.09 (a crank across the car
  turning as the wheels do; along the car it rolls it). Braking: 50 against 318.

## Against a bed of bristles (`physics/multibody-more`, 2026-12-28)

`rerbr-tyre-model/tests/validation_bristles.rs`: the hard-ground tyre against bristles that stick, slide and leave, on the
carcass's spring and damper. Same stiffnesses, friction law and half length; none of the formulas.

- **Agrees**: forces within 0.1 % of the load, the patch's own moment, stops to rest, the relaxation within 3 % once the
  patch's own 3-6 cm is added.
- **Left out**: tips sliding their own way in combined slip (up to 306 N at 4 kN), the patch's own length, a turning patch's
  side force (about 400 N at 4 kN on a 5 m bend). The straight-line trail gives up to 30 N m more at 4 kN.
- The turning patch's side force, not added: it points out of the bend, 444 N at 4 kN on a 5 m bend at no slip, 305 N at
  4 deg, nothing from 9 deg, so the peak grip stays. Tried on the Golf (`v_left + turn a / 3`, flat tarmac, circles of
  3.7-19 m, limit ramps, a handbrake turn): radius within 0.05 m, 0.004 g, body slip 0.3 deg, rim torque 0.4 N m, the
  handbrake turn 0.8 deg of 160. Doubled, about twice that.
- **Approximate**: the bore torque within 10 % on the spot, 40 % on bends; camber 0.8 of a full bend's, where three measured car
  tyres have 0.7-1.4.
- **Open**: a locked wheel's held force turns up to 9 deg to the stiffer axis under 0.08 m/s (`V_MIN`).

## Hits against fine steps (`physics/multibody-more`, 2026-12-28)

`rerbr-contacts/tests/validation_impacts.rs`: hits against the same rigid body pushed in microsecond steps, the friction
against each instant's slip. The restitution, crush law and friction values are shared, so not checked.

- One point pushed in parts converges on the exact impact. A body that gives is within 1 % of the speed at 1/720 s. A roof
  slide from 15 m/s ends at 28.69 m (28.68 by hand).
- Solved whole (props, damage, sound), a hit has one friction for all of it: median 1.3 % off, nine in ten 10 %, worst 37 %.
- Past what the body gives, ten iterations leave the contacts' order in: 0.54 m/s and 1.2 rad/s at 25 m/s side-on (0.009 and
  0.001 with 60).

## Method notes

- Steady loads: a force at the CG held for 4-5 s (d'Alembert stand-in for the acceleration), the tyres holding it
  (locked by the brake for the longitudinal case). The rest pitch of the car (-0.09 deg) is subtracted.
- Wheel rates are `k_spring / j_z^2` with `j` from the kinematics at the ride height the car settles to (the rear
  arm's `j` changes with travel), the tyre's rate from its own `loaded_radius`; roll stiffness is the spring and bar at
  the wheel in series with the tyre, `K = k_eff t^2 / 2`.
- The plane's kinetic friction is not used: `car.rs step` passes the static level as both, so the tyre helper does too.
- Damped modes of R1/R2 use `tests/validation_ride.rs`'s complex-root solve of the 2-DOF model (hubs as masses) with the
  dampers at a tenth of the spec's (the stock ones, zeta about 0.8, do not oscillate).

## Golf rally top mount (`phys-ffb-centring`, 2026-12-18)

Choice 1 of `suspension.{LF,RF}.top_mounts` moves the strut top 21.9 mm back: caster 1.5 -> 4.0 deg (tarmac; 3.98 on the
gravel variant), the hub and spin axis unchanged to 0.003 mm, KPI unchanged; the default of every setup. Force feedback,
pad-tarmac ramp 100 km/h, physical torque before the curve, road / rally mount: peak 44.8 / 59.6, per g 62 / 78, end/peak
-0.33 / +0.07, negative share (g > 0.3) 72.5 / 0 %. Other caster values (same pad): 3.0 deg 54, -0.06, 54 %; 5.0 deg 66,
+0.20, 0 %. Handling set: see `notes/physical-car.md` "Force feedback against the reference".

## Corner braking and gravel grip (0.1.14, 2026-12-20)

Flat pad, 720 Hz, 80 km/h, medians in **physical / NGP / experimental** order. Physical uses catalogue tyres.
Local measurements and probe at `~/rerbr-dev/corner-grip-0.1.14/` (base `dc505f7b0`).

- Asphalt, C2 S1600, Fiesta Rally2 and Lancer Evo II, fixed steering per car at experimental's accepted brake-turn setting,
  40% pedal. At 1 s yaw rate rises 8 / 2 / 24 deg/s but velocity heading rate rises 4 / 6 / 1 deg/s. Peak sideslip
  through 2.4 s is 8 / 5 / 63 deg, or 8 / 5 / 15 deg with the pedal tapered to zero from 0.2 to 1 s.
- Adjusting steering and pedal per model gives 0.96 / 0.96 / 0.98 g entry and 0.55 / 0.55 / 0.54 g mean deceleration
  over 1 s. Yaw rate rises 17 / 5 / 25 deg/s, path heading rate 7 / 7 / 6 deg/s. Exclude the 911 SC RS from both
  comparisons (NGP spun before the common cue and the adjusted entries still differ by 0.13 g).
- Adjusted runs, NGP with brush alone gives +24 deg/s yaw, experimental with stock tyres +7, physical with pack
  brush +20. No loaded wheel locked in the first second in the three main profiles (load >50 N, rim speed <0.1 m/s).
  Lancer inside front at 0.65–0.95 s carries 1.92 / 2.60 / 2.36 kN with 0.64 / 2.47 / 2.10 kN lateral force.
- España 2019 SS7–17, 136 overlapping 2 s windows at 50–95 km/h, 0.6–1.1 g path lateral and 0.4–0.75 g deceleration.
  GPS/accelerometer sideslip estimate p10/50/90 is −13/2/15 deg. Same estimator on adjusted runs gives medians
  10 / 5 / 14 deg. Driver corrections and estimator scatter preclude a fixed-steering target.
- Gravel ramp, all four cars, peak 250 ms path-normal g at 21.5–23 m/s and |sideslip| <20 deg. Material 17 (9 mm)
  0.842 / 0.837 / 0.863, 9 (17.5 mm) 0.820 / 0.863 / 0.862, 33 (30 mm) 0.779 / 0.844 / 0.823.
  Removing just experimental's lateral soil term gives 0.831, 0.810 and 0.759 g respectively.
- Handbrake for 0.44 s then straighten with clutch down, C2 and Fiesta from 80 and 100 km/h. At 30–45 deg sideslip
  after release, horizontal acceleration across the body is 0.943 / 0.849 / 0.952 g on 17 and 0.884 / 0.867 / 0.926 g
  on 33. Speed in the band differs. The ramp deficit does not extend uniformly to sideways slides.

## Corner braking controls and gravel displacement (0.1.16, 2026-12-20)

Same pad, inputs and cars as above. Local controls, traces and report at `~/rerbr-dev/corner-grip-followup/`.

- `brake-turn.csv` now appends `dpath_deg_s` and `ref_dpath_deg_s`, the change in velocity heading rate from the
  last 0.5 s of entry to 0.95–1.05 s. Subtract from yaw rate change for sideslip rate change. Blank near rest.
- Fiesta, adjusted asphalt input, locked centre. Shifting brake bias ±3 percentage points at fixed total changes
  peak sideslip by ≤0.12 deg. Opening the centre separates mean axle rim speeds by 0.88 m/s at 0.65–0.95 s
  and cuts peak sideslip from 28.7 to 2.7 deg. Opening the front instead raises it to 80.9 deg (entry +0.045 g).
- Lancer, same window, inside rear unloaded. Opening the viscous centre drops inside front rim speed from
  9.48 to 5.49 m/s and lateral force from 640 to 409 N. Moving half the front bar rate rearward gives 551 N.
  These controls also change the entry state. Keep the pack settings.
- Physical gravel side force opposes true lateral motion, magnitude ρ min(length × depth, compliance × load / width)
  × min(|v|, 8 m/s)² times gravel share. Assume material 17 density 1300 kg/m³ and firm compliance 1.5e−7 m/Pa.
  The patch supplies length at load. No extra trail, spin torque or tread heat.
- Four-car ramp medians on materials 17 / 9 / 33 are now 0.855 / 0.856 / 0.832 g. On 33, caps of 6 / 8 / 10 m/s
  give peaks 0.807 / 0.832 / 0.848 g and C2/Fiesta 30–45 deg slide levels 0.918 / 0.944 / 0.976 g. Choose 8
  to recover peak grip while limiting slide resistance. The C2 still peaks low on 33 (0.785 vs 0.848 NGP,
  0.839 experimental). The cap is a calibration, with no measured stage-specific sink or compaction.

## Physical 0.1.15 Golf setups

Our Golf, 720 Hz, catalogue tyres, realistic engine, dry pads (`--ct-spec`, `--ct-world flat`, `--ct-tests
brake,circle,step,lift,brake-turn,roll` and `ffb`). The setup choices (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md`)
change the defaults from 0.1.14. Snow is unchanged.

| Metric | Gravel before | Gravel after | Tarmac before | Tarmac after |
|---|---:|---:|---:|---:|
| Peak lateral g | 0.830 | 0.834 | 1.167 | 1.167 |
| Threshold stop from 100 km/h, m | 53.06 | 51.91 | 44.24 | 39.62 |
| Full pedal from 100 km/h, m | 46.91 | 46.92 | 41.34 | 41.39 |
| First front lock at full pedal, s | 0.119 | 0.113 | 0.140 | 0.115 |
| Lift yaw rate change after 1 s, °/s | 2.52 | 2.60 | 3.43 | 3.47 |
| Ramp100 peak steering torque, FFB units at 1.15 | 48.4 | 51.5 | 70.9 | 74.3 |
| Ramp100 negative torque above 0.3 g, % | 0 | 0 | 27.8 | 1.1 |

Autopilot at `--plan 6,5`, first 72000 steps per stage, one pass each. On gravel RSF 158/180/345 above
10 m/s the share of front wheel samples below 100 N fell from 0.187/0.145/0.218% to 0.137/0.091/0.177%.
Peak absolute sideslip fell from 3.54/9.89/3.11° to 3.05/9.80/3.01°. Mean absolute steering torque at
0.3–0.6 lateral g rose 6/7/5% (100-sample moving averages of g and torque). On tarmac 179/504 it rose
5/4%, peak sideslip 4.43/2.93° to 4.09/2.94°. These are short sections, with no established stage time gain.

## Golf setups (0.1.29)

After the brakes' reaction, the stance at rest and the body-fixed centre of gravity
([what changed](physical-car.md#braked-wheels-and-the-stance-at-rest-0129)). Pads as in 0.1.15; before is 0.1.27.

| Metric | Tarmac before | after | Gravel before | after | Snow before | after |
|---|---:|---:|---:|---:|---:|---:|
| Peak lateral g | 1.17 | 1.17 | 0.876 | 0.890 | 0.70 | 0.70 |
| Threshold stop from 100 km/h, m | 39.6 | 37.6 | 51.9 | 50.0 | 59.4 | 59.7 |
| Full pedal from 100 km/h, m | 41.4 | 41.3 | 46.7 | 46.6 | 57.3 | 57.2 |
| Lift, yaw rate after 1 s, deg/s | 3.47 | 3.83 | 3.25 | 3.00 | 1.88 | 1.81 |
| Braking in a turn, yaw rate after 1 s, deg/s | -8.1 | -7.6 | 7.7 | 11.9 | 4.6 | 4.4 |
| Braking in a turn, sideslip gained, deg | -0.95 | -0.96 | 5.7 | 6.9 | 5.5 | 5.3 |

- Setups: snow's front brake share 0.78 -> 0.77, the ideal at its 0.67 g with the lower centre of gravity (0.76 stops in 59.0 m and
  turns in 5.9 deg/s). Tarmac and gravel keep theirs.
- Gravel turns in more under brakes because the centre of gravity came down 60 mm (the old physics does it with the new spec:
  12.2 deg/s). Of the brake share, rear toe, rear camber and front bar only the share moves it (0.83: 10.1 deg/s, 52.9 m),
  against the shorter stop, so 0.79 stays.
- The raised centre of gravity tipped the gravel car over on a hard plane at a tarmac's grip, braking in a turn from 80 km/h at 0.3
  lock (73 deg of roll; 5 deg now). At rest 0.546 m high (0.609), static stability factor 1.32 (1.19).
- Whole RSF stages on the autopilot, time s and greatest sideslip deg over 10 m/s, before (0.1.27) and after:

| Stage, plan | before | after |
|---|---|---|
| gravel 158, 8,6 | 437.8, 9.0 | 441.0, 7.4 |
| gravel 180, 6,5 | 624.7, spun | 616.8, 32 |
| gravel 345, 8,6 | 1415, 9.2 | 1427, 9.1 (belly on the ground 1 step before, 0 now) |
| snow 162, 5,4 | 172.1, 4.7 | 171.8, 4.1 |
| snow 389, 8,6 | 170.3, 8.2 | 170.1, 7.3 |
| tarmac 179, 6,5 | 622.6, 4.3 | 622.3, 4.3 |
| tarmac 159, 6,5 | 477.4, 4.4 | 477.3, 4.4 |
| tarmac 504, 5,4 | 275.8, 5.2 | 271.8, 5.1 |
| tarmac 504, 6,4 | stuck at the 4 km hairpin | stuck there |
| tarmac 504, 6,5 | 255.7, 4.9 | stuck there |

  At that hairpin both overshoot by 8 m on the same line within 0.5 m (the autopilot's known fault there, not the car's);
  whether it gets off the bank it lands on is chance.

## Golf gravel ride (0.1.30)

The gravel and snow wheels hang 25 mm lower in the body: 44 mm over the tarmac ride at rest (17 before), CG 0.576 m. The gravel
tyre's radius is 32.5 mm larger, so the wheels stood 12 mm further up in the arches than on tarmac; now 16 / 13 mm lower (front / rear).

| Raised by, mm | 0 | 15 | 25 | 35 |
|---|---:|---:|---:|---:|
| Gravel peak lateral g | 0.890 | 0.878 | 0.870 | 0.861 |
| Gravel threshold stop from 100 km/h, m | 50.0 | 49.9 | 49.9 | 50.2 |
| Gravel braking in a turn, yaw rate after 1 s, deg/s | 11.8 | 11.7 | 11.6 | 11.5 |
| Snow threshold stop, m | 59.7 | 59.4 | 59.2 | 59.1 |
| Snow braking in a turn, deg/s | 5.6 | 6.0 | 6.0 | 6.3 |
| Stage 180 (5,4) greatest sideslip, deg | 18.1 | 18.5 | 18.9 | 19.9 |
| Stage 389 (8,6), snow, deg | 7.3 | 7.8 | 8.1 | 8.2 |

- Stages 158, 180, 345 (gravel), 162 and 389 (snow) finish at every height, times within 1 %. The belly stays off the ground on
  180 and 345 at all four.
- The top mounts rise with the body: caster 4.26 deg on gravel, 3.79 on snow (4.48, 3.98).

## Alpine A110 setups (0.1.31)

Our A110 (rerbr-cars' `cars/alpine-a110-1600s-gr4/`, sources in its `sources.md`) on the closeness pads, 720 Hz, realistic engine.

| Metric | Tarmac | Gravel | Snow |
|---|---:|---:|---:|
| Peak lateral g | 1.26 | 0.915 | 0.73 |
| Threshold stop from 100 km/h, m | 32.2 | 49.8 | 58.8 |
| Full pedal from 100 km/h, m | 39.9 | 46.3 | 56.7 |
| Lift, yaw rate after 1 s, deg/s | 3.4 | -1.7 | -2.1 |
| Braking in a turn, yaw rate after 1 s, deg/s | 10.4 | 5.7 | 1.5 |
| Braking in a turn, sideslip gained, deg | 5.9 | 1.6 | 0.9 |
| Hard steering step at speed, sideslip it settles at, deg | 1.8 | 11.7 | 7.9 |

- Tarmac: with a 24 kN/m bar, 40 N m of preload, a front share of 0.64 and 0.25 deg of rear toe the hard step spun (46 deg); the 911 SC
  settles at 2.4 and the Stratos at 2.5. The bar does most: 32 kN/m still slid to 9 deg (with 60 N m and 0.66), 36 and 40 hold. Preload
  takes the edge off lifting (60 N m 3.8 deg/s, 80 N m 2.2), the front share off braking in a turn, and 0.35 deg of toe adds margin.
- Loose setups: braking in a turn gained 25 (gravel) and 21 deg/s (snow) with 40 N m of preload. 80 N m alone gives 10 on both at the
  same stop; more coast lock does nothing. Front share alone needs 0.66 for 11 on gravel, and 6 m of stop.
- Open: a hard steering step on gravel still settles at 11.7 deg of sideslip (20.8 before). A 24 kN/m bar gives 7.9, but on snow 6.2
  deg/s braking in a turn for 1.5.

## Alpine A110 tarmac dampers and brakes (0.1.32)

The user's tarmac drives of 0.1.31 (8 replays, 56 min, `--replay-trace`): the front locked first in 439 of 816 brakings, the rear in 7;
in 39 % of them the wheel stood under 0.75 of its mean load. Tarmac setup only: the dampers at 0.56 / 0.88 of critical (0.8 / 1.1) with
0.35 of the rate over 0.1 m/s, the front share 0.64 (0.66). Springs, bars and the loose setups are as before.

Pads, 720 Hz, new dampers but for the first column, before the engine change below (the Golf's pack as NGP's side, so not the table above's inputs):

| Front share | 0.66, old dampers | 0.66 | 0.65 | 0.64 | 0.63 | 0.62 |
|---|---:|---:|---:|---:|---:|---:|
| Threshold stop from 100 km/h, m | 32.2 | 32.0 | 32.7 | 33.4 | 34.0 | 34.6 |
| Braking in a turn, yaw rate after 1 s, deg/s | -3.0 | -3.3 | -1.6 | 1.7 | 5.8 | 10.6 |
| Braking in a turn, sideslip gained, deg | 1.4 | 1.2 | 2.1 | 3.5 | 5.3 | 7.5 |
| Drives' front locks above the pedal used (upper bound) | - | - | 23 % | 32 % | 40 % | 46 % |

- Peak lateral g, the full-pedal stop, lifting off and the steering steps are the same in every column.
- Autopilot at a hard pace (8.3,8.8), old dampers and 0.66 -> new dampers and 0.62: 4-12 Hz body acceleration and wheels off the ground, %:

| Stage | m/s2 | airborne |
|---|---|---|
| Bois | 1.16 -> 1.04 | 1.81 -> 1.30 |
| Chevron | 0.99 -> 0.76 | 1.98 -> 0.75 |
| Crequy | 0.78 -> 0.52 | 2.14 -> 0.90 |
| Lescheraines | 0.50 -> 0.47 | 1.16 -> 0.92 |
| Riudecanyes | 0.45 -> 0.36 | 0.23 -> 0.17 |
| Theux | 2.13 -> 2.00 | 5.30 -> 2.31 |

Engine, every surface: the crank's inertia 0.12 kg m2 (0.085 took a flywheel smaller than the clutch on it), and the torque over 7000 rpm
falls as a measured 1.6 on two Webers does, 146 hp at 7600 (155), sources in the car's `sources.md`. The same pads with it:

| Front share, tarmac | 0.66 | 0.65 | 0.64 | 0.63 | 0.62 | 0.61 |
|---|---:|---:|---:|---:|---:|---:|
| Threshold stop from 100 km/h, m | 32.0 | 32.7 | 33.4 | 34.0 | 34.6 | 35.2 |
| Braking in a turn, yaw rate after 1 s, deg/s | -3.6 | -3.4 | -2.4 | -2.0 | -0.6 | 1.7 |
| Braking in a turn, sideslip gained, deg | 0.5 | 0.7 | 1.3 | 1.6 | 2.3 | 3.2 |

- The heavier crank keeps the braked rear wheels turning (inferred): at 0.64 lifting off gives 7.3 deg/s (8.5). Braking in a turn on
  gravel gives 7.7 (10.5), on snow -1.5 (0.0); a hard steering step on gravel settles at 12.1 deg (11.7).
- A standing start: 400 m 13.47 s (13.45), 1000 m 25.29 s (25.26). Idle to 7000 rpm unloaded takes about 0.55 s (0.40).
- In the drives 73 % of the upshifts were made on the limiter, which cuts from 7400 rpm, half at 7500 and all at 7600.

## Road cars, the Golf's drag and circuit gears (0.1.35)

No published time of either built-in rally car was found, so the model ran the road cars: their published engine, weight and
gears in the built-in specs, the plane's friction at 0.7 (Golf) and 0.65 (A110), realistic engine.

| Road car | Published | Model |
|---|---:|---:|
| Golf 16V (139 PS, 1130 kg), 0-100 km/h | 8.2 s (Auto Zeitung 1/87), 8.0-8.9 in others | 8.2 s |
| Golf 16V, top speed | 206 (Auto Zeitung), 208 (maker) | 214, with 10 % more drag 208 |
| A110 1600S (125 PS, 865 kg), 80-120 km/h in 3rd / 4th / 5th | 4.5 / 6.4 / 9.1 s (`automotocollection-2010`) | 4.4 / 6.2 / 8.8 s |
| A110 1600S, 400 m / 1000 m | 15.2 / 28.3-29.6 s | 14.8 / 27.0 s |
| A110 1600S, top speed | 205-215 | 210 |

- The Golf's Cd is 0.374 (0.34): its drag area of 0.73 m2 is within the EPA coast-downs' of road cars (0.65-0.84, `physical-realism.md` "Aerodynamics").
- The rally cars' grip is worth 1.0 s (Golf) and 0.8 s (A110) to 100 km/h, nothing above it.
- Open: the A110 is 1.3 s or more quick over 1000 m. 40 % more drag leaves 0.7 s of it; the launch and the shifts are the likely rest.

The `Circuit` setups are the tarmac default on long gears. A flying lap of the Nordschleife on the autopilot at two
`--plan`s, s against the default, and the top speed at 10,9 (the plan holds the corners under the cars' limits: only about 70 s
of the lap are over 150 km/h):

| Golf | 8,8 | 10,9 | km/h | A110 | 8,8 | 10,9 | km/h |
|---|---:|---:|---:|---|---:|---:|---:|
| 5-speed rally, 3.667 (default) | 780.8 | 728.0 | 190 | 3.778 (default) | 771.8 | 722.4 | 187 |
| 5-speed rally, 3.272 | -1.5 | | | 3.364 | -2.4 | -2.1 | 208 |
| **5-speed road, 3.667** | -4.7 | -4.9 | 206 | **3.091** | -3.4 | -3.0 | 223 |
| 6-speed (1988), 3.667 | -3.7 | -3.0 | 216 | | | | |
| 6-speed (1988), 3.389 | -0.7 | | | | | | |

## Viscous differential under braking (0.1.16)

- A sliding viscous differential transfers the preload impulse plus C Δt times the final speed difference.
  Using the opening difference let a stiff coupling lock, lose all shear the next step and repeat.
  `driveline/state/solve.rs` tests the implicit solution at 7 ms and 360/720/1440 Hz, including a held axle brake.
- Adjusted asphalt inputs above, 0.65–0.95 s after brake onset. Lancer Evo II (estimated C 337.5 N·m·s/rad),
  7 ms, mean absolute step change in centre torque 381 → 0.74 N·m. Transfer to the front averages 197.0 N·m
  vs 197.9 at 720 Hz. Fiesta Rally2 (locked) traces identical before and after at all four steps.
- Yaw rate change at 1 s, 720 Hz, physical / NGP / experimental in deg/s. Lancer 6.0 / 5.2 / 24.5,
  Fiesta 21.1 / 14.5 / 25.1. The coarse-step oscillation does not explain the high-rate yaw gap.
  Local traces and plots at `~/rerbr-dev/centre-diff-0.1.16/`.

## Inside-front force under braking (0.1.16)

- Dry asphalt, 720 Hz, left turn at 80 km/h, fixed steering after entry at 0.96–0.98 g, pedal adjusted
  for 0.54–0.56 g mean deceleration over the first second. Means 0.65–0.95 s after brake onset below,
  physical / NGP / experimental. Braking slip is 1 − rolling speed / contact forward speed.
- Lancer Evo II front axle load 9.66 / 9.69 / 9.61 kN, inside front 1.92 / 2.60 / 2.36 kN
  (already 1.50 / 2.02 / 1.88 before braking). Inside-front slip 45.6 / 13.7 / 16.8%, lateral force
  640 / 2466 / 2101 N. Fiesta Rally2 slip 11.4 / 7.2 / 7.2%, lateral force 2233 / 3455 / 2909 N.
- Replaying each Lancer physical sample through the steady brush gives 640 N. Adding 450 N load gives
  779 N, setting slip to 15% gives 1713 N, both give 2071 N. These isolate immediate sensitivities.
  In the coupled car, raising pedal from 20 to 50% raises load 1457 → 2167 N but drops lateral force
  1737 → 383 N as slip rises 6.6 → 77.6%. The torque replay below separates load from brake demand.
- Zeroing hub offsets widens the Lancer and raises lateral force to 1113 N but changes yaw response
  from +6 to +15 deg/s at 1 s. The straight physical front track (~1469 mm) is closer than NGP's
  anchor spacing (1571 mm) to the [Group A listing](https://tech-racingcars.wikidot.com/mitsubishi-lancer-evo-ii)
  (1468 mm) and [JUWRA](https://www.juwra.com/mitsubishi_lancer_evo2.html) (1450 mm).
  Local plots and 49 trials at `~/rerbr-dev/corner-load-0.1.16/`.

## Inside-front torque and load replay (0.1.16)

- Same adjusted asphalt turns and 0.65–0.95 s window. Lancer physical / NGP / experimental in N·m per
  inside front. Brake 991 / 792 / 867, drive before differential transfer +91 / −33 / +45, centre
  +99 / −34 / +18, front +90 / +90 / +90. This leaves 711 / 769 / 714 braking against 625 / 748 / 687
  road reaction. Net wheel torque −86 / −21 / −28. Moving 10% of front brake torque rearward on
  physical cuts the brake by 100 N·m and centre assistance by 99 N·m, slip 45.6 → 45.9%.
- Replay from brake onset with a copy of the physical tyre, integrating spin against the recorded brake
  and driveline torques at physical contact velocities. Physical inputs recover spin within 0.00001 rad/s
  through 1 s. Replacing only the load history with NGP / experimental gives Lancer slip 12.7 / 16.0%,
  lateral force 2409 / 1939 N. Replacing only the torque history gives 62.5 / 40.0%, 478 / 742 N.
  Fiesta slip 11.4% becomes 7.9 / 9.4% with those loads, 11.7 / 10.2% with those torques.
- The load gap can explain the slowdown at the wheel. The chassis and driveline react in a full turn.
  Shifting 450 N from outer to inner front in the Lancer tyre inputs alone from brake onset gives
  30.4% slip, 1357 N lateral, +17.6 deg/s yaw change and 18.6° peak sideslip vs +6.0 deg/s and 6.0°.
  Deceleration rises to 0.58 g. This artificial split tests sensitivity only. The actual load distribution
  remains unverified. Local 25 car trials and 24 wheel replays at `~/rerbr-dev/corner-torque-0.1.16/`.

## Roll and inside wheel load (0.1.16)

- Same asphalt inputs, physical / NGP / experimental. Transfer D is half the outer minus inner normal
  load per axle. Inside front = half the total normal load − D_front − D_rear − inside rear.
  Lancer at 0.65–0.95 s, total transfer 4892 / 4251 / 4475 N, inside rear 0 / 62 / 0 N. The front
  takes all further transfer once the inside rear lifts at fixed total load. Reversing the turn
  changes inside-front load by <18 N across the Lancer and Fiesta. At 55% of each steering setting
  the Lancer keeps all wheels loaded and front inside slip is 4.2 / 4.1 / 2.3% at differing lateral g.
- Lancer front transfer 2911 / 2249 / 2443 N includes bar 465 / 586 / 529 N and in-plane force
  projected through suspension travel +818 / −367 / +135 N. Physical front / rear roll centres from
  intersecting the projected contact paths' normals on entry are 196 / 199 mm (hub paths 108 / 130).
  Fiesta 226 / 154 mm (126 / 85). Removing the front bar changes late inside-front load by −110 N
  on the Lancer and +322 N on the Fiesta. The controls change the motion too.
- Lancer inside-front gap to experimental 442 N. Splitting the observed normal moment by transfer-weighted
  track and reported CG height gives +344 N from track, +245 N from height and −126 N from lateral force,
  −22 N other terms (rounded). The original calculation used physical wheel centres and reference anchors.
  See [the corrected comparison](#tyre-centres-and-roll-moments-0116) for the actual spans.
  These are accounting terms. Zero hub offsets and reduced spring support by projected static hub weight
  together give 2279 N vs 1918 N stock but raise yaw change from 6 to 14 deg/s. Keep the pack geometry.
- The [FIA N-5469 erratum](https://historicdb.fia.com/sites/default/files/car_attachment/1601050201/homologation_form_number_5469_group_n.pdf#page=17)
  corrects maximum track 1450 / 1460 → 1468 / 1475 mm. This supports the physical dimensions above
  as a plausibility check only, since the pack is Group A. Local plots, 48 runs including six repeats
  and calculation details at `~/rerbr-dev/corner-roll-0.1.16/`.

## Dry tyre force direction under braking (0.1.16)

- Inside front at 0.65–0.95 s, 217 samples per car. Replay physical load, effective velocities
  and rim speed through each steady tyre upright. Physical reference size / NGP / experimental,
  with the latter two from each car's dry track 85 probe, fixed temperatures. Mean lateral force
  on the Fiesta 2227 / 2211 / 2215 N, Lancer 639 / 1375 / 627 N. The earlier full-car figures
  include different slips and loads. Matching them removes most of the gap to experimental.
- Lancer braking slip 31–61%. Mean force angle from the braking axis 17.4 / 34.0 / 17.4°.
  Of NGP's extra 737 N, 598 N comes from direction and 139 N from magnitude (per sample,
  ΔFy = mean force magnitude × Δsin θ + mean sin θ × Δmagnitude). At the measured limit of
  30% slip and 8° on the Lancer probe, |Fy/Fx| = 0.468 / 0.648 / 0.468 vs 0.42–0.48 on the
  [test tyre](tyre-catalogue.md#sliding-level-2026-12-20). The Lancer window is beyond that evidence.
- At unchanged pedal and steering, reducing dry catalogue μ_yk from 0.95 to 0.75 lowers 30° rolling
  force over peak from 0.924 to 0.870. At 1 s the Fiesta's yaw rate gain rises 21.1 → 21.9 deg/s
  while path rate gain falls 9.8 → 8.6 deg/s. Peak sideslip through 2.4 s rises 28.7 → 41.1°.
  Lancer yaw gain 6.0 → 7.6, path 5.6 → 4.4 deg/s. Entry lateral acceleration changes by <0.01 g.
  Keep the calibration pending better evidence on dry rally tyres. Local curves and 14 trials at
  `~/rerbr-dev/tyre-postpeak-0.1.16/`.

## Tyre centres and roll moments (0.1.16)

- `NgpRef::wheels` now reads the fitted hub offsets alongside the recording-compatible poses. The live
  Fiesta test caught 0 instead of −51 mm. Dry 80 km/h brake-turn as above, means over 0.65–0.95 s,
  physical / NGP / experimental. Front tyre-centre spans are 1467 / 1471 / 1471 mm on the Lancer
  and 1606 / 1612 / 1611 mm on the Fiesta. The reference anchors sit 50 / 51 mm outboard per wheel.
- Of the Lancer's 442 N inside-front deficit to experimental, the two axles' centre spans account for
  36 N. The anchor arm adds 306 N and the tyre's roll torque beyond the force at ground under the anchor
  offsets 222 N. Reported CG height adds 253 N, lateral force offsets 130 N, midpoint and total load
  give −10 and +25 N, other moments +184 N. These terms split the measured balance. They interact.
- Lancer reported CG heights on the straight 475 / 462 / 463 mm, late 504 / 466 / 477 mm.
  Late physical minus experimental at the front gives −3.3 mm from tyre-centre height, +26.7 mm from
  vertical separation in the car frame and +3.8 mm from body attitude. The physical moving centroid
  stands a further 8 mm above its fixed datum.
- Physical late roll moment beyond lateral force × reported height, Lancer / Fiesta 299 / 317 N·m.
  Moving centroid accounts for 126 / 115 N·m and wheel angular momentum including rolling resistance
  124 / 205 N·m. Using 0.14 in just the roll part of wheel precession (the coefficient in NGP's
  `wheel::walk::spin_cross`) adds 92 / 46 N inside front. Lancer yaw change 6.0 → 9.3 deg/s while
  path rate change stays 5.6 → 5.5 deg/s. Keep the physical wheel inertias.
- Lancer outside rear hits the 0.5 minimum suspension force projection throughout the late window
  (raw mean 0.427). Removing that minimum changes inside-front load 1918 → 1910 N and slip 45.6 → 45.3%.
  The Fiesta stays above the limit. No handling change. Local force balances, traces and controls
  for 18 paired runs, 12 moment trials and 16 limit trials at `~/rerbr-dev/transfer-0.1.16/`.

## Strut travel in the brake turn (0.1.16)

- Same dry runs and windows as above. Axle means per wheel in mm of strut compression. Physical spring forces
  divided by the import rate factor, experimental path forces by its path scale. The sum of projected tyre force,
  hub weight, body and hub inertia, bar and damping agrees with spring force to 0.03 N. Convert each term by the
  pack's main rate and account separately for the helper's extra length. No bump or droop stop contribution.
- Lancer front / rear, experimental minus physical. Straight at speed +13.4 / +12.3 mm, of which hub weight
  +8.7 / +8.7 and the normal force projection +4.2 / +3.9. Late +25.1 / +34.0 mm, of which tangential force
  +10.8 / +11.9, helper +0.7 / +12.3. Straight braking at the same pedals gives only +13.4 / +12.6 mm.
  NGP minus physical late +28.4 / +50.0 mm. Fiesta late +19.4 / +12.1 vs experimental, +27.6 / +18.9 vs NGP.
- Shortening the physical free lengths by the straight compression gaps brings rolling height within 1 mm of
  either reference. Lancer inside-front slip 45.6 → 36.7 / 37.1% against NGP / experimental 13.7 / 16.8%.
  Fiesta 11.4 → 10.3 / 10.5% against 7.2 / 7.2%. Same pedal and steering per physical car, entry and deceleration
  change slightly. Keep the free lengths.
- Lancer physical front, lateral force reduces mean compression through hub motion by 5.6 mm and knuckle turn
  by 4.8 mm. Omitting just the latter from the hub force gives 43.9% slip. Omitting all lateral force from that
  projection gives 39.7%, omitting the longitudinal part gives 45.2%. These controls break virtual work.
  The hub and tyre now share the contact path. `validation_static` checks the work against a displaced Golf
  patch and hub weight against a symmetric 1.2 motion ratio car across helper engagement.

## Power and gravel sideslip (0.1.16)

- Flat 9 mm gravel, 80 km/h steering ramp, 720 Hz. Physical / NGP / experimental peak 250 ms path-normal g
  on the Lancer 0.854 / 0.822 / 0.869, Fiesta 0.856 / 0.857 / 0.847. At 70–75% lock the physical Lancer still
  averages 0.822 g at 79.9 km/h. Only the physical Lancer spins as the controller adds throttle near full lock.
- Lancer from 59 s through 59.9 s or 0.1 s before trace end if earlier. With speed control and rising steer,
  sideslip 92 / 10 / 11° at 48 / 80 / 80 km/h.
  Freeze each model's throttle at 75% lock and continue steering, 10 / 9 / 10° at 76 / 77 / 78 km/h.
  Hold steering at 75% with speed control, 9 / 9 / 9° at 80 km/h. Same inputs up to that point within each
  model. Speed, load and slip evolve together after it. These runs do not establish a lower gravel friction
  coefficient. Local comparisons, controls and calculations for both surfaces at `~/rerbr-dev/ride-0.1.16/`.

## Rear differential under power on gravel (0.1.16)

- Same ramp, `--ct-pairing paired --ct-tyre catalogue --ct-step 0.0013888889 --ct-world flat --ct-noise 0`.
  Lancer physical / NGP / experimental max absolute sideslip in the three seconds from peak body g
  6.7 / 9.1 / 9.9°, full run 113.3 / 9.8 / 11.1°. Only physical crosses 60° at 58.50 s, 88% lock, full throttle.
  C2 and Fiesta stay below 10° throughout in all three. The 911 SC RS spins in all three.
- From 75% lock (50 s), replay the Lancer physical throttle in each model. Max sideslip 113 / 13 / 15°.
  Opening just the physical rear or centre gives 9 / 10°, opening the front 98°. Each model enters on
  its own speed controller. The same pedal does not guarantee equal wheel torque.
- Physical only, replay the same gearbox output impulses, no braking. First 150 ms, stock vs rear preload
  alone at 79.8 km/h. Rear transfer 192 vs 130 N·m, outside rear forward force 1766 vs 1552 N and lateral
  3718 vs 3840 N in the horizontal car axes. Rear drive yaw moment about the sprung centre +835 vs +638 N·m,
  rear lateral −6825 vs −6901 N·m. Net contact yaw moment including aligning moments +1 vs −256 N·m.
- Same torque replay, rear power lock 0 / 35 / 40 / 45 / 50%, preload 130 N·m. Max sideslip through 59.38 s
  17 / 42 / 58 / 79 / 105°. Speeds diverge (101 vs 43 km/h at the extremes). Moving half either bar's rate
  to the other axle still spins the car. With speed control instead, 45% rear power lock gives 12°.
- At 55–55.25 s with speed control, physical transfers 240 N·m to the outside rear (50% × 960 N·m / 2).
  NGP and experimental calculate their limits from wheel reactions, close to the 130 N·m floor. Limits
  need not be transmitted torques. Keep the pack settings pending actual diff and wheel torque measurements.
  Local controls, wheel forces and plots at `~/rerbr-dev/power-0.1.16/`.

## Mechanical differential verdict (0.1.16)

- **Keep the physical plate locking law.** For a slipping 50% lock above preload, the slow wheel gets
  three times the torque of the fast wheel ([Gadola et al. 2021, eq. 36, Fig. 14](https://shura.shu.ac.uk/30090/1/Lenzo-RevisitingMechanicalLimited-slip%28VoR%29.pdf#page=12)).
  The pack supplies a single power percentage and a preload. The idealisation uses the same friction
  when sticking and sliding. No measured CE9A clutch torque curve or matching vehicle trajectory was found.
- Lancer 55–55.25 s as above, rear outputs slipping throughout. Physical / NGP / experimental rear input
  960 / 609 / 794 N·m, actual transfer to the slower outside wheel 240 / 130 / 130 N·m. Output differences
  are 50.0 / 42.7 / 32.8% of input. Physical outputs 240 and 720 N·m, dissipating 644 W at the plates.
  NGP's two profiles compute a correction from the existing wheel torque imbalance (`engine_driveline::diff::biasing`).
  They impose different effective locking fractions despite the same setup. Each driver regulates speed independently.
- Physical torque reconstructed per wheel from spin acceleration, road force and rolling moment. At 720 Hz
  from 8.1 s to the spin (36,285 unbraked steps), sum vs gearbox output within 0.015 N·m, rear transfer
  within 0.004 N·m of its sliding target or inside the sticking limit, no energy gain. The four-roller
  test in `driveline/state/solve.rs` checks torque and power balance for both turn directions on both
  sides of the preload transition. Spin onset at 360 / 720 / 1440 / 2880 Hz spans 58.43–58.54 s.
- Audi quattro A2 also spins only in physical. Its rear outputs are still locked at 40–40.25 s, below
  the 60% limit. Fiesta stable in all three, Escort spins in all three. Local measurements and method
  at `~/rerbr-dev/diff-verdict-0.1.16/`.

## Stage coordinates (0.1.17)

- `tests/translation.rs` drives the same Golf on two level planes 5000, −6000, 500 m apart at 720 Hz.
  In a three-second braking turn, peak wheel-load and yaw-rate differences fall from 99.2 N and 0.230°/s
  to zero. The largest position difference falls from 33.1 to 0.244 mm. A 0.15 m/s airborne coast over
  half a second travels 74.7 mm relative to a stationary drop, previously 0 mm (expected 75 mm).
- `Car` accumulates the sprung centre in f64. The tyres, hubs and moment arms use world axes relative to
  the opening centre. The contract still reports f32 positions and hit points, so sloping or irregular
  surfaces can retain rounding error in the ground query.
- Tarmac and gravel, 80 km/h at 720 Hz, Lancer Evo II, Fiesta Rally2, C2 S1600 and 911 SC RS, catalogue
  tyres. All 160 circle and brake-turn comparisons against NGP and experimental retain their pass or fail
  result. Peak lateral acceleration in body axes changes by at most 0.000005 g. The largest scored yaw
  change difference (1.05°/s) is the C2 on tarmac against experimental. The deceleration controller adds
  a trial at 36.0% pedal. At the previous 36.9% trial yaw changes by less than 0.001°/s.
- Median gravel peak across the four is 0.889 g on Physical, 0.894 on NGP and 0.898 on experimental.
  Only Physical spins the Lancer late in the ramp, at full throttle and 88% steering. The C2 peaks lower
  on Physical (0.862 g against 0.904 and 0.923). A uniform grip change would also move the Porsche,
  already higher on Physical (0.910 g against 0.877 and 0.879).
- Fiesta and Lancer, first 5 km, standard stage comparison (Physical at 7 ms), times within 0.90 s of
  both references on RSF 504 tarmac and 3.09 s on 345 gravel. The f32 driver stop rounds up to cover
  the f64 target. Previously 345 NGP Lancer stopped one sample short of its 380.107 s crossing.
- On 615 snow, both cars clear 5 km at 720 Hz before and after the change. The Lancer reaches 69.1°
  tilt near driveline distance 4190 m and cuts a tyre in the new run (62.5° and no cut before). The
  Fiesta stays under 17° on both runs. At 7 ms both rolled before and both clear 5 km now. These are
  separate autopilot runs with different paths. They cannot establish rollover risk. Tables, 720 Hz
  traces summarised at 500-step intervals and comparison CSVs in `~/rerbr-dev/precision-0.1.17/`.

## Force limits in the turn (0.1.17)

- Same dry brake turns as [inside-front force](#inside-front-force-under-braking-0116), 720 Hz,
  216 steps from 0.65 to 0.95 s, end excluded. Physical inside front fully sliding throughout
  on Lancer / Fiesta. The lateral share of slip speed is 0.299 / 0.758 and of force 0.299 / 0.758.
  Mean vector difference from the steady tyre at those inputs is 0.13 / 0.07 N.
- Keep Physical's longitudinal force and load at each step. Even a circle using the greater of the
  two zero-slip friction coefficients allows only 1791 / 2459 N mean lateral force. Actual 640 / 2233 N,
  NGP 2466 / 3455 N, experimental 2101 / 2909 N. The references run with more load on this wheel.
  Their lateral forces exceed that generous bound on 100 / 100% and 95 / 100% of time-matched samples.
  The force direction and saturation are consistent with the physical tyre law. These data cannot
  validate a rally car's actual load transfer or its absolute yaw response.
- Same 9 mm gravel ramp as [rear differential](#rear-differential-under-power-on-gravel-0116).
  Freeze all other forces, hub reactions and gyroscopic terms at each step. At the measured rear
  longitudinal forces, take each rear tyre to the side limit of its steady shear ellipse
  `Fy = Y sqrt(1 − (Fx/X)²) + soil` with that step's pure axis capacities X and Y and soil displacement.
  Compare the extra restoring moment with the body yaw equation's net torque, averaged over 250 ms.
- Lancer at 54 / 55 / 57 s, net 35 / 90 / 285 N·m into the turn against 68 / 23 / <1 N·m available.
  At 55 s even reallocating the same drive force between the rear wheels (1001 splits per step)
  leaves 26 N·m into the turn. At the actual split the greatest total rear thrust consistent with zero
  yaw acceleration is 2919 N. Physical asks 2955 N, NGP and experimental run at 1838 and 2425 N.
  Fiesta Physical asks 2092 of 2755 N. The Lancer spin follows combined demand under power. This
  instantaneous calculation does not predict a new trajectory or validate the actual car's differential.
  Local probe and tables at `~/rerbr-dev/limit-review-0.1.17/`.

## Banked snow road on RSF 615 (0.1.17)

- The [69.1° tilt](#stage-coordinates-0117) followed an autopilot command. At 4126 m, 30 m/s and
  0.23 m off line, with all four tyres loaded, lean against gravity triggered full left lock.
  Pinch energy first passed the cutting threshold at 4208 m. The car cut one tyre.
- Keep low-side full lock for bank climbs up to 10 m/s. Above that the pilot tracks the line
  and caps the target at current speed while leaning. On RSF 396 the Physical Lancer's 70,000-step
  log through the slow climb at 636 m matches the original byte for byte.
- RSF 615 from 3900 to 4300 m, 720 Hz. Physical Lancer, speed caps 24 to 30 m/s in 1 m/s steps,
  previously rolled at 26 and 27. All seven now clear with peak tilt 20.9–21.9°, at most 0.73 m
  off line and no cuts. At 30 the maximum wheel load falls from 147.5 to 34.8 kN.
- With the new pilot at 30, NGP Lancer peaks at 21.7° and 0.76 m off line. Experimental Lancer
  still nearly stops and tilts 45.1° (previously 25.0°). Without the speed cap on the bank it
  rolled to 161°. Fiesta Physical / NGP / experimental peak 13.2 / 21.6 / 18.8°. Each model
  follows its own path. These runs test the driver. Player physics and damage thresholds are
  unchanged. Traces and alternatives at `~/rerbr-dev/limit-review-0.1.17/`.

## NGP pack defaults (0.1.18)

- Physical races and pad tests use the pack stem, RSF group and year for the engine, with per-field CLI
  overrides. Standalone specs keep their identity. Of 102 installed packs, 94 classify differently
  between the old ZIP identity and the RSF identity, including eight cylinder-count changes.
- Against tarmac, gravel and snow respectively differ in tread width on 83 and 93 cars, outer radius
  on 20 and 21, hub offset on 81 and 92. All three inputs now match each surface file at all 1,224
  wheel positions. [Estimated loose rims](tyre-catalogue.md#c-how-the-physical-car-builds-its-tyre)
  clear the estimated rotor by at least 15.7 mm radially. The ZIPs and extracted folders round-trip
  byte for byte, with 1,502,318 NGP init atoms bit-equal across the three surfaces.
- Flat pads, 720 Hz, default setups, realistic engine and catalogue tyres. Fleet medians and spins
  in the 80 km/h steering ramp, in Physical / NGP / Experimental order.

| Surface | Peak lateral g | 0–100 km/h (s) | Spins out of 102 |
| --- | --- | --- | --- |
| Tarmac | 1.186 / 1.203 / 1.174 | 4.60 / 4.96 / 4.58 | 2 / 18 / 0 |
| Gravel | 0.876 / 0.879 / 0.908 | 5.55 / 5.78 / 5.57 | 48 / 26 / 39 |
| Snow | 0.695 / 0.903 / 0.737 | 6.91 / 5.76 / 7.03 | 52 / 39 / 55 |

- On gravel, AWD accounts for the excess spins (26 / 4 / 17 of 51). All 26 in Physical happen
  over three seconds after peak g with at least 99% throttle. In all three models the 22 rear-drive
  cars spin and the 29 front-drive cars stay below the spin threshold. On snow, the Experimental
  Alpine A110 Rally RGT peaks at 0.291 g and misses the 0.4 g steering measurement.
- Six cars rerun from 0.1.17 give unchanged reference values for all 756 comparisons. Physical
  median peak g falls from 0.889 to 0.855 on gravel and 0.737 to 0.679 on snow. The gravel Lancer
  Evo II's maximum sideslip falls from 113° to 48° against 10° / 11° in the references.
  Source inputs are verified. Section widths, rim sizes and snow grip still need independent evidence.
  Local results and scripts in `~/rerbr-dev/pack-inputs-0.1.18/`.

### AWD gravel steering ramp (0.1.18)

- Nine of the 51 AWD cars spin only in Physical. Replaying its late steering and throttle gives
  9 / 0 / 0 spins in Physical / NGP / Experimental. In the 250 ms before Physical reaches 20° sideslip,
  median rear axle torque is 1,081 / 831 / 1,052 N·m and rear differential transfer to the outside
  wheel is 241 / 128 / 139 N·m. The models reach the replay independently and can differ in speed.
- Halving rear power lock mid-ramp with the same commands reduces the yaw moment into the bend from
  rear longitudinal forces by a paired median 217 N·m over the next 250 ms. Replaying shaft torque
  instead leaves one spin (Xsara on the last 720 Hz step). Removing rear preload, opening the front
  or moving nominal rear share from 50% to 40% each leaves nine. Holding throttle steady leaves none.
- Reducing only `RearDiffThrottle_00` from launch by 5 / 10 / 15 / 20 percentage points leaves
  6 / 6 / 3 / 0 spins. At −20, median maximum sideslip falls from 95.5° to 10.2° (references 9.5° /
  11.4°) with all nine peak g values unchanged. The C4 control still spins at −20. Keep pack defaults
  pending car-specific evidence. [Gadola et al., Fig. 4](https://www.research.unipd.it/retrieve/e14fb26e-e971-3de1-e053-1705fe0ac030/Gadola2021revisiting.pdf)
  explain how load transfer can reverse the yaw moment under power. Local results and probes in
  `~/rerbr-dev/lock-review-0.1.18/`.

### Physical gravel defaults (0.1.19)

- On the nine AWD packs above, the highest tested rear power lock within 2° above the larger reference
  maximum sideslip gives 45% on both Audis, 40% on the Clio Rally3 and Celica ST185, 35% on the Fiesta
  Rally3 Evo, Evo X R4 and both Imprezas, 30% on the Xsara. This is a setup choice for the 80 km/h ramp.
- Flat gravel at 720 Hz, median of those nine in previous Physical / new Physical / NGP / Experimental order.
  Spins 9 / 0 / 0 / 0, maximum sideslip 95.5° / 10.8° / 9.5° / 11.4°, peak g 0.855 / 0.855 / 0.875 / 0.909.
  Peak g and 0–100 km/h times unchanged on each car. The three control cars retain their results.
- Full throttle from steady circles at the steering for 60% and 80% of each model's peak g changes
  Physical speed at 2 s by −0.020 to +0.070 m/s. On the tighter circle, median maximum sideslip over
  4 s is 10.4° / 7.9° / 6.6° / 6.2°. No spins in either test.
- RSF 345, first 100 s at 720 Hz with the pilot capped at 24 m/s, all 36 runs stay below 9° sideslip
  above 3 m/s. Distance integrated from speed changes by at most 0.44 m over about 1.5 km in Physical.
  Local results and probes in `~/rerbr-dev/gravel-defaults-0.1.19/`.

### GVRC gravel comparison (0.1.20)

- 123 installed GVRC entries use 102 sets of ten physics scripts. 122 entries match an RSF set byte
  for byte. The Lada Kalina RC2 adds bump stop settings. Matching the importer's exported physics
  selects nine RSF and twelve GVRC entries, including DiRT Rally models of the GC8, Evo X R4 and N15.
  All 225 installations keep their selection under renaming. Tarmac and snow get no override.
- Rerunning all 123 after the comparison reset fix changes some Experimental angles but no spin
  classifications. The corrected Experimental numbers below supersede the original GVRC run. All
  Physical scores match the earlier run. Corrected pairs in `~/rerbr-dev/fwd-gravel-0.1.20/`.
- All entries on the 720 Hz gravel ramp, spins in GVRC stock Physical / new Physical / NGP / Experimental
  order. AWD 36 / 24 / 6 / 24 of 66, FWD zero of 30 and RWD 27 of 27 in all four. New Physical and
  Experimental agree on which cars spin. AWD median maximum sideslip remains higher at 21.5° vs 9.3°
  in NGP and 12.3° in Experimental.
- The twelve tuned entries account for all spins unique to stock Physical. Median maximum sideslip
  falls from 93.6° to 10.9° (references 9.3° / 11.4°). Peak g and 0–100 km/h time stay unchanged on each.
  On RSF 345 the three alternate models complete the first 100 s at 720 Hz under the 24 m/s pilot
  in all four runs per car, with at most 0.44 m change in Physical distance. Local per-car comparisons
  and scripts in `~/rerbr-dev/gvrc-gravel-0.1.20/`.
- Eight other AWD entries stay below the spin threshold but exceed twice both reference sideslip angles.
  Reducing rear power lock from 50% to 45% takes both early Lancer models from 48.3° to 11.2°
  (NGP 9.8°, Experimental 11.1%). At 40% the Fiesta Rally3 falls from 41.6° to 18.1° (8.4° / 9.2°).
  Reductions of 5 and 10 points leave the other five unchanged. All eight keep their pack defaults
  pending corner-exit and stage checks.

### FWD gravel setup tests (0.1.20)

- 30 GVRC entries, 29 sets of scripts. At 720 Hz on the flat gravel pad, 80 km/h target,
  Physical / NGP / Experimental median ramp peak 0.848 / 0.867 / 0.905 g and maximum sideslip
  4.16° / 7.39° / 7.76°. The same order applies below. No spins.
- Steering chosen for a steady 0.60 g circle in each model, within 0.008 g. Every Physical entry
  has less sideslip (median 1.32° / 2.23° / 1.81°) and reaches 90% of settled yaw rate sooner on a
  steering step (168 / 185 / 209 ms). Yaw rate change 1 s after lift +0.18 / +0.13 / +0.21°/s.
  Lateral g after 1 s at full throttle 0.491 / 0.443 / 0.407, Physical above both on 21 entries.
- Within-car median effects on the 25 adjustable torque-biasing diffs. Reducing power lock 20 points
  costs 0.026 g under power with no median change in steady sideslip. Reducing preload 30 or 80 N·m
  puts lift-off yaw response above both references on 20 or 25 entries respectively.
- With setup and chassis fixed, using Experimental's gravel shear scaling in Physical adds 0.26°
  steady sideslip at 0.60 g. Using pack-calibrated tyres as well adds 0.34° over stock and 31 ms
  to yaw response time but reverses median lift-off yaw change to −0.21°/s. The runs show sensitivity to
  tyre calibration. Real-car measurements would be needed to choose between the models.
- At 0.75 g all 30 entries start within 0.012 g of target. Median steady sideslip 2.33° / 4.05° /
  3.11°. Yaw rate change 1 s after lift +0.03 / +1.57 / +0.50°/s, Physical below both on 28 entries.
  A 20 kN/m stiffer rear bar brings this change closer to the range between references on 24 of 26
  adjustable entries. At 0.60 g it improves four and worsens eleven. Only the Twingo R2 Evo, Golf II
  GTI 16V GrpA and both Fiesta R2 entries improve at both loads.
- On those four, first 100 s of RSF 345 at 720 Hz with the pilot capped at 24 m/s, the stiffer bar
  raises maximum sideslip by 0.067–0.086° from a stock 8.19–8.68° already above both references
  (7.19–7.94°). Distance integrated from speed changes by at most 0.14 m over 1.4 km. Keep the
  pack defaults. Per-car data and probes in `~/rerbr-dev/fwd-gravel-0.1.20/`.

## Lancer Evo II turn-in on gravel (0.1.20)

- Playground uses the tarmac variant even on gravel. On flat dry tag 17 with hard gravel tyres,
  720 Hz, clutch help off, replay controls from 118 km/h, mean 84% brake over 1.10–2.45 s.
  Physical / NGP / Experimental acceleration normal to travel 0.03 / 0.19 / 0.04 g,
  deceleration 0.92 / 0.80 / 0.92 g. A second bend at 53% brake gives 0.29 / 0.28 / 0.29 g turning.
  These recreate inputs after a pad approach, without the stage's initial state.
- At 100 km/h brake fully, then add 35% steering after 1.1 s. With all four rim speeds below
  0.5 m/s the path turns 0.04 / 4.05 / 0.05° over 1.4–2.2 s. Releasing to 45% pedal before
  steering gives 14.88 / 14.56 / 15.42°. Both brush models oppose sliding at lock.
- Tarmac vs gravel maximum wheel brake torques before pad temperature scaling are 2581/549 vs
  1438/510 N·m front/rear. Changing only tarmac pressures from 65.2/22.3 to 36.3/20.7 bar
  approximates the gravel torques. Physical turns at 0.25 and 0.58 g in the two windows
  (gravel variant 0.25 and 0.56 g). Distance from 100 to 60 km/h grows from 27.6 to 29.6 m.
  Local inputs, method and pedal sweeps in `~/rerbr-dev/lancer-braking-0.1.20/` and
  `~/rerbr-dev/lancer-playground-0.1.20/`.

### Evo II gravel tyre under combined slip (0.1.20)

- Same dry gravel, gravel variant front wheel, upright at 20 m/s, 4 kN, 6° slip angle. Turning
  force perpendicular to travel is |Fy| cos α − |Fx| sin α. Relative to free rolling at that angle,
  Physical / NGP / Experimental retain 40/63/39% at 20% braking slip, 11/28/10% at 50% and
  0.3/14.6/0% at lock. At equal retarding force along travel of 0.70 times load, turning force
  over load is 0.486/0.491/0.491. At 0.80 it is 0.196/0.400/0.197 (first crossing).
- The largest loss per half point of slip on Physical is near 9% slip in this case. Across both
  variants, 2/4/6 kN and 2–16°, no half point from 50% to lock costs over 0.43 percentage
  points of free-rolling turning force. Gravel shear opposes the slip velocity continuously.
  NGP and Experimental use the lab patch without separate soil drag. Physical includes it.
- At |Fx| equal to 57% of free-rolling |Fy|, the 6° case retains 93/94/90% of |Fy| vs about 84%
  on [Janosi's soft soil test](https://etheses.whiterose.ac.uk/id/eprint/227/1/uk_bl_ethos_383927.pdf#page=191)
  (El-Razaz Fig. 6.40). Different soil and tyre, no high-slip gravel calibration from this.
  Keep current levels. Data and method in `~/rerbr-dev/lancer-combined-slip-0.1.20/`.

## Three-model scorecard (0.1.20)

- The report's script is retired (`4af3367a3`, `harness/realism_scorecard.py`). Published rigs, proxies, paired pad
  tests and shared engine benches stay separate. Input revisions, conditions, all bands and the control grid are in
  the local `~/rerbr-dev/realism-0.1.20/report.json`.
- Of 19 selected two-sided tyre measurements, 18 are tarmac and one low-speed gravel. Physical is inside
  13, NGP 2 and Experimental 16. The same rigs provide multiple points and informed calibration.
  At 5° and half peak braking force Physical retains 94% of side force, NGP 83% and Experimental 91%
  against 86–92% on a road tyre (Xia, Lu & Tong, SAE 2020-01-0896).
- Fiesta dry tarmac coast from 100 km/h gives Crr 0.0172 Physical, 0.00955 NGP and 0.0167 Experimental.
  The road-car estimate 0.007–0.0135 includes different tyres and roads. Check the drag assumption before tuning.
- Evo II gravel ramp peaks at 0.854 g Physical, 0.884 NGP and 0.916 Experimental. Under braking in a
  steady turn, yaw-rate gain after 1 s is 9.31 vs 4.87°/s at 3.90 vs 3.95 m/s² for Physical vs NGP
  and 8.77 vs 12.55°/s at 3.65 vs 3.66 m/s² for Physical vs Experimental. Each pair matches deceleration separately.
- Velenis et al. MED 2007 Fig. 3, 77 km/h approach. Across nine common control scales the GC8 reaches at most
  10.8° rear slip Physical, 11.0° NGP and 14.8° Experimental by 4.05 s vs about 42° measured. Minimum speeds
  at 4.05 s are 27.2, 24.8 and 28.2 vs 23 km/h. The car, gravel and normalized controls make this a proxy.

## Tyre thermal behaviour and coast-down (0.1.21)

Local evidence: `~/rerbr-dev/tyre-energy-0.1.21/` (base `11519ee55`). No physics constant changed; the wet-cooling
lab protocol and the vehicle coast rows' fit changed (below).

- Energy audit at the scorecard limit point (7°, 21.7 m/s, 4 kN, Physical catalogue front tyre): slip power
  12.9 kW (Fy 4.97 kN × 2.64 m/s, matches the budget's slip_long+lat rate), kept deformation 3.0 kW (0.544 × the
  5.4 kW elastic cycle, capped by the slip power), surface friction to the tyre 5.0 kW, to the road 4.9 kW, rolling
  0.8 kW. Total to the tyre 61 % of slip power, inside West & Limebeer's fitted tread share 0.49-0.68; nothing is
  applied twice (deformation heat is capped at the slip power and the surface path takes the remainder's half;
  rolling resistance enters once, as the moment's power). Bulk 112 °C after 600 s (skin 56 °C, carcass 95 °C, grip
  0.934, still rising ~0.7 K/min): past RA7's 50-90 °C window, at RA5's 70-110 °C top. That duty (1.2 g continuous
  for 10 min) is not stage duty and has no measured rally equilibrium; kept.
- Stage duty (Physical autopilot): RSF 504 tarmac tread 62-75 °C, grip 1.000; wet 53-75 °C, grip 1.000 (RA7
  50-90 °C). RSF 345 gravel soft: Fiesta tread 60-82 °C (fronts above the 20-60 °C soft window late in the stage,
  grip mean 0.977), Lancer Evo II 58-89 °C (mean 0.974). The grip curve's slopes (−0.5 %/K cold, −0.3 %/K hot, floor
  0.6) stay: cold from Sensors 2022's passenger tyre, hot from West & Limebeer's F1 fit, both inside the makers'
  window evidence. Unverified: the road conduction on soil (the asphalt 12 kW/m²K; skin pinned ~37 °C on gravel),
  the rolling power's tread/carcass split by capacity, and the preheated start through liaisons.
- Wet cooling at 80 km/h: at equilibrium (1800 s) Physical reads 6.0 K dry-over-wet (band 5-8 K, Ejsmont's
  measured 6-7 K on passenger tyres); at the old 600 s protocol it read 8.3 K because the wet tyre was still
  cooling faster from the preheated start. Both lab rigs now run 1800 s; the row's conditions updated. NGP and
  Experimental read low at both durations (their wet term is road conduction only, no wet convection): left for
  the lead, as `thermal.rs` is Experimental's path.
- Coast-down decomposition (Fiesta Rally2, pad, declutched from 100 km/h; free fit a + b v²):

  | Surface | | NGP | Experimental | Physical |
  |---|---|---|---|---|
  | Tarmac a/g (crr_free) | | 0.00885 | 0.00889 | 0.00944 |
  | Tarmac b (1/m) | | 0.289e-3 | 0.539e-3 | 0.540e-3 |
  | Gravel a/g | | 0.0197 | 0.0198 | 0.0176 |
  | Gravel b (1/m) | | 0.302e-3 | 0.545e-3 | 0.540e-3 |

  Physical's a is its tyre coefficient (0.0095 tarmac with the speed term in b, 0.018 gravel); its b is the wings
  CdA the telemetry fit gave Experimental and Physical (pack drag 0.29-0.30e-3). Holding pack drag charged that
  aero to the tyre (tarmac 0.0172, gravel 0.0249): the vehicle coast rows now score the free fit against the same
  bands (tarmac 0.007-0.0135, gravel 0.015-0.025; both in band for all three profiles). Per-speed bins (30-100 km/h)
  leave at most 0.0002 g unexplained on Physical; declutched there is no driveline term (capacity 0), no brake
  drag (impulse 0) and no bearing term exists. Real declutched bearing/gearbox residual (road-car coast minus
  tyre, ~0.001-0.003 Crr) is not modelled and not added without rally-car evidence. In-gear WRC lifts read
  0.06-0.12 g at 60-100 km/h with engine braking; our declutched total is 0.047 g at 94 km/h on tarmac.

## Gravel heating and temperature grip (0.1.21 follow-up)

Local evidence: `~/rerbr-dev/tyre-energy-0.1.21/gravel-heat/`. The loose force laws in `loose.rs` are untouched;
the temperature factor and the heat inputs are applied in `wheel.rs`/`tread.rs` (Physical only — Experimental's
hook already freezes its thermal model on soil, "much of the power goes into the soil").

- Before: RSF 345 soft fronts ended at grip factor 0.937 (Fiesta, tread 81 °C) and 0.913 (Lancer, 89 °C), the
  factor scaling the whole loose force including soil shear and berm, although the shear plane on a full gravel
  share is in the soil (Janosi τmax = c+σtanφ, Wong ch. 2: no rubber-temperature dependence) and `gravel_drag`
  already applied unscaled. Pad ramp (pad-gravel, plain pairing) fresh against 300 s dutied (tread 93-97 °C):
  Fiesta peak g 0.864 → 0.820, Lancer 0.854 → 0.800.
- Heat before: of ~1.8 kW slip power per tyre on RSF 345, 61 % reached the tyre (kept deformation ~450 W, surface
  friction ~660 W, rolling ~750 W at the gravel coefficient, whose soil-compaction share is soil work:
  the hard coefficient 0.0095 over the gravel 0.018 leaves ~53 % hysteresis, Wong's compaction resistance).
- After: surface friction return and rolling power scale by the rubber/hysteresis shares in `wheel.rs`
  (`tread::Input::surface_share`); budgets on RSF 345: surface friction 662→3 W, rolling 757→397 W (Fiesta),
  fronts end 71 °C (Lancer 78 °C), reported grip factor 0.968/0.947 but force temperature-independent at full
  share. Ramp fresh = dutied = deep-dutied (30 mm): Fiesta 0.908 g, Lancer 0.890 g (NGP 0.914/0.884), both pass
  their closeness tolerance; fresh also rose because the ramp itself heated the soft tread past its 60 °C window
  top in-ramp before. Regression tests: `wheel::tests::on_soil_the_surface_and_soil_rolling_heat_stay_in_the_soil`,
  `a_hot_tyre_keeps_its_gravel_force_and_loses_tarmac_force`, `tread::tests::the_soil_takes_the_surface_friction_...`.
- Unverified: the kept deformation share on soil (blocks still flex under the transmitted force; no measured
  partition), the road conduction on soil (kept at the asphalt value), and the rubber share at partial class
  blends (taken as 1−gravel−snow shares, the force law's own blend).
- Windows and reference (checked against the makers' sheets): Pirelli's Scorpion K table is under its "Tread
  temperatures" heading — "temperatures measured on the tread", average of inner/centre/outer probe points — so
  K6 20-60 °C and K4 50-100 °C are tread-probe windows, not ambient guidance, and the catalogue's soft/hard windows
  stand. Michelin's gravel guidance (LTX Force / Latitude Cross, `michelin-pressure-2024`) publishes pressures and
  a shoulder-spread limit (<20 °C after a run), no tread window; compound codes are hardness grades. The types'
  references (soft 60, hard 75 °C, grip factor 1 there) and slopes (−0.5 %/K cold, −0.3 %/K hot) are unchanged:
  with the factor confined to the rubber share they now move only the rubber-limited part, and the hot slope's
  remaining role on gravel is at partial shares and on hard-packed sections.
- The soft type's dry design-wetness factor (−2.4 % at wetness 0: design 0.6, slope −0.04/unit, user decision
  2026-12-16) is grade G in magnitude — direction sourced (Toyota Mexico 2017: soft chosen for forecast rain,
  "too soft" dry; general guidance soft for cold/wet/loamy, hard for hot/dry/abrasive), no source gives a
  magnitude (`data/tyres/SOURCES.md`). It does not contradict the window evidence: it is a wetness-centred
  compound offset, separate from temperature. Kept until 0.1.33, whose wear took its place; it is part of why the hard type reads higher on
  the dry pad ramp (0.906/0.920 in the gravel-grip study) even with temperature out of it.
## Trail braking on gravel, chassis side (0.1.21)

Enriched `trail.csv` (per-wheel load/slip/forces, steer angles, yaw-moment split) and variant
schedules in `rerbr-car-tests` (`trail-hb/-cl/-ds/-st/-bt/-btst/-x`, `pedal-sweep`); GC8 proxy and
Lancer, pad-gravel material 17 unless stated, 720 Hz, catalogue tyres, realistic engine. Local
traces, probe patch and summaries at `~/rerbr-dev/trail-braking-0.1.21/` (base `11519ee55`).

- Paper facts (direct measurement, text and Fig. 3): Group A 2004 Impreza WRX STI (ProDrive) on track
  gravel stated µ 0.5-0.6, 80-90 deg cone corner; brake pressure peaks ~0.95 at 1.9 s, steer peaks
  0.82 at 3.4 s, throttle only from ~3.6 s, no handbrake channel and no throttle/brake overlap.
  Both normalized scales (pressure full scale, steering-wheel ratio) are unstated (unverified).
- Baseline confirms 0.1.20: centre trial (0.75/0.75) peak rear slip Physical/NGP/Experimental
  8.0/8.7/9.8 deg (GC8), 7.2/7.7/9.0 (Evo II); grid maxima 10.8/11.0/14.8 (GC8). Approach gear 3.
- Yaw budget at 3.5 s, GC8 centre, Physical (N·m about the CG, means/instant): front lateral +7592,
  front longitudinal -908, rear lateral -5416, rear longitudinal -551, aligning -20, net +697.
  Rear load 5.1 kN of 14.0 (inside rear 718 N); outside rear Fy/load 0.77 at slip -0.13 rad, fronts
  saturated (0.81 outside, 0.97 inside). Net is small against the ±6-8 kNm terms: rotation is
  quasi-steady, so sideslip stops growing where the rear restoring moment catches the front's.
- A steering loop tracking the paper's sideslip saturates at full lock (28.6 deg road) and still
  peaks at 9.9 deg Physical (11.6 with speed tracking), 12.1 Experimental: steering authority is
  not the binding constraint; the saturated fronts and the rear force still rising with slip
  angle on loose gravel are (diagnostic comparison). Speed tracking alone peaks at 9.8 with apex
  33.5 km/h against the paper's 23: the open-loop path/scrub deficit is not recovered by braking.
- The car can rotate to the paper's slip with a rear lock: handbrake pulse 3.2-4.0 s gives peak
  44.2 deg Physical, 33.4 Experimental, 24.5 NGP (centre). Extended scales (brake x1.5-2, steer
  x1.25-1.5) give Physical 20-32 deg with locks and apex speeds of 4-18 km/h; NGP caps at 7.7 deg.
- Engine braking mildly stabilizes: clutch down through the brake phase raises Physical centre
  peak 8.0 -> 10.3 deg; one downshift to gear 2 lowers it to 7.2 (speed falls). NGP and
  Experimental ignore the clutch input on this path (identical traces).
- One-factor spec probes (Physical, GC8 centre peak, base 8.0 deg; probe patch in the local
  folder): centre diff open 4.6 (the viscous centre under braking is worth +3.4 deg; locked 8.4,
  double coefficient 8.2, so stock is near saturation), brake bias rear/front 8.8/7.1, CG height
  +50/-50 mm 8.2/7.5, yaw inertia x0.7/x1.3 9.4/6.9, front bar halved and rear bar doubled no
  change, rear coast lock 0/1 no change. Evo II centre open 4.7 against 7.2 stock. No probe
  reaches half the paper's slip; the largest chassis lever is the centre coupling the packs
  already specify.
- Tyre/depth sensitivities (diagnostic; the laws are the gravel worker's): pack-calibrated brush
  in Physical gives 8.2 against catalogue 8.0; depth 9/17.5/30 mm gives 8.0/9.8/11.3 deg. NGP's
  chassis on the same brush (the `brush` pairing) reaches the Experimental grid maximum 14.8 deg
  (8.8 at centre), so Experimental's edge over Physical is the NGP chassis on the brush at the
  low-brake/high-steer corner, not the engine model. The
  pad's saturated lateral level at 3.5 s is Fy/N 0.82 overall against the paper's stated
  µ 0.5-0.6: the replay surface is not the paper's track gravel (derived measurement).
- Group A brakes (homologation/manufacturer): GC8 VO calipers 38.1/41.3 mm front, 31.8/31.8 rear
  (FIA A-5480 extensions), gravel discs 304/304 mm (555 spec compilation); Alcon's WRC gravel
  pair has the same piston-area ratio 1.56 as both packs. Pack gravel setups give front torque
  share 68.6% (GC8, 49.5/35.3 bar) and 73.8% (Evo II, 56.1/20.7 bar) against ~61% at equal
  pressures: the rear pressure cut is the bias practice, inside the adjustable-bias range.
  Keep the pack values (bias probe effect is under a degree).
- WRC Finland 2021 gravel telemetry (derived measurement, GPS/accelerometer estimator): in
  2 s windows braking at 0.3-0.5 g path deceleration, sideslip p50 is 12 deg and p90 33 deg
  (0.5-0.7 g bands similar). Real cars' median braking sideslip exceeds every model's peak
  here; the paper's 42 deg is the tail of a real distribution, not an outlier artefact.
- Evo II pedal sweep on gravel (90 km/h, held 22% left steer, gravel variant): course change
  1.1-1.9 s falls gently to 0.6 pedal (Physical 12.0 deg) then collapses (7.9 at 0.8, 1.5 at
  1.0) as the inside wheels lock from ~0.75 pedal; NGP still makes 8.8 deg at full pedal (its
  outside front never locks). With the tarmac variant's torques (2581/549 against gravel's
  1438/510 N·m) the same pedal locks far earlier: the owner's hard turn-in is the 84% mean
  pedal plus the tarmac-variant torques on gravel, with Physical's cliff steepest (its locked
  front keeps ~no side force; that law is the gravel worker's). At matched ~0.4 g deceleration
  (pedal ~0.2-0.35 here) all three turn alike, which reconciles the pad brake-turn rows.
- Verdict: keep the chassis and driveline as they are. No probed chassis factor is wrong by
  enough to matter (centre coupling is worth most and already applies); the paper gap sits in
  the surface/tyre equilibrium and the unknown normalized input scales. Bump/roll steer was
  not probed (geometry-derived, no setup field moves it alone); relaxation shows no lag in
  the traces (front slip tracks steer minus sideslip within ~0.1 s).

## Gravel lateral grip and turn-in (0.1.21)

Flat pads, 720 Hz, 80 km/h steering ramp, catalogue tyres unless stated; local data and probe patches in
`~/rerbr-dev/gravel-grip-0.1.21/` (base `11519ee55`). One-factor swaps on the same chassis keep everything else.

- Tyre shape at the pea-stone point (25 mm, 6.7 kN, 1.5 m/s): Physical's ratios 0.298/0.508/0.760/0.886 at
  2.5/5/10/15° are the shear law at its load-scaled displacement, scale 1.115 over Experimental's fixed scale
  (analytic to 0.001), not a level, pressure, size or relaxation effect (each swapped alone: nil). The scale
  puts the small-slip slope on Fz^0.6; measured on loose limestone it is about 0.65 (Krueger 2007 Fig 3.32,
  fig ±0.5, derived band 0.47-0.81: scorecard `gravel-calpha-load-exponent`, Physical 0.659, Experimental
  0.878). Coutermarsh & Shoop's curve is an AT road tyre at 1-1.5 m/s and is Experimental's fit point; no
  rally-tyre gravel lateral curve at stage speed is open (Croft-White's WRC saturation 9-22° is the only
  stage-speed bound, both models inside). Keep the scaling; the regression test in `loose.rs` pins both paths.
- The deep-gravel `alpha90` at 4 kN (Physical 17.75° against Experimental 14.25° at 25 mm) is the wheel rig's
  peak, inflated by gravel displacement at 40° (+6% of level at 15 m/s, 25 mm); the shear shape itself is at
  the anchors (scale 1.0 at fz0 = 4 kN).
- Whole car, Lancer Evo II on 9 mm: peak 0.854 Physical / 0.884 NGP / 0.916 Experimental. On the Physical
  chassis: thermal grip off 0.890, hard gravel type 0.906, pack-calibrated tyres 0.891, Experimental's fixed
  shear scaling 0.855, no gravel displacement 0.841. The sustained ramp's tread heating past the soft type's
  60 °C window (about 74 °C implied at the peak, -4% grip) and the soft-on-dry design-wetness factor are the
  deficit; levels, shear scaling and load sensitivity are not (at the peak the front is at 14-15° slip, the
  rear at 7°, outer-front mu 0.78 against a thermal-reduced level of about 0.82). Fiesta Rally2: 0.864
  baseline, thermal off 0.908, hard 0.920, no displacement 0.852.
- Across cars the 9 mm gap to NGP is -0.006 (i20 WRC) to -0.056 (C2), the 911 above NGP by 0.020; at 30 mm it
  is -0.053 to -0.121 on every car, wet 9 mm -0.012 to -0.065. NGP's peak rises with depth (its soil force),
  Experimental's falls (Lancer 0.916 at 9 mm, 0.853 at 30 mm); on the Physical chassis at 30 mm legacy shear
  adds 0.0005 g and thermal-off 0.016 g, so the depth fall is the level/shape depth laws, as designed.
- Fresh against sustained: the scorecard bench (fresh tyre, 2 s a point) gives Physical the highest gravel
  peak mu_y (0.964 at 4 kN, displacement included); the ramp's minutes of slip heat the tread and fade it, as
  above. Wear carries no grip term (existing decision); no wear measurement on gravel supports adding one.
- Combined slip, soft tyre at 6°, 4 kN, 20 m/s, 9 mm dry: path-normal turning retained 70/39/24/11% at
  10/20/30/50% brake slip and about 0 at lock, Experimental within 0.02 at every point, NGP 85/63/44/28%.
  At Janosi's point (braking force 57% of the free-rolling side force, El-Razaz Fig 6.40, fig ±0.07) retention
  is 0.85 Physical / 0.84 Experimental against about 0.86 measured on soft soil: moderate-slip shape agrees.
  At lock the force lies along the sliding velocity, so the path-normal part is near zero in every model and
  in Coutermarsh & Shoop's locked curves (wheel-frame locked/free 0.43 Physical inside their 0.42-0.70): a
  locked gravel wheel ploughing straight is realistic, and the soft type's lower longitudinal level (plateau
  0.79 of load before its berm) is what forces it there sooner than the hard type's.

## Three-model scorecard (0.1.21)

- Physical 0.1.21 keeps soil-sheared power and soil strength out of the tread's heat and temperature grip
  ([thermal audit](tyre-catalogue.md)); no other physics change. Report at `~/rerbr-dev/realism-0.1.21/`
  (revision `eb23292c1`), with the before/after ramps in `ramps/` (before `b8977c7bc`).
- 720 Hz pad ramp and stops, before → after. Gravel peak g Lancer Evo II 0.854 → 0.890 (NGP 0.884, Experimental
  0.916), Fiesta Rally2 0.864 → 0.908 (0.914 / 0.878). Gravel full-pedal stop from 100 km/h 48.03 → 47.93 m and
  45.61 → 45.54 m. Snow and tarmac peak g and stopping distances identical to the last printed digit on both cars.
- Selected tyre measurements stay at 13/19 for Physical (NGP 2, Experimental 16). Coast rows on the free fit:
  tarmac 0.0094 / 0.0088 / 0.0089 and gravel 0.0176 / 0.0197 / 0.0198 for Physical / NGP / Experimental, all in band.
- Trail replay unchanged (GC8 centre 7.98° against 7.99°). Open: the heat split between rubber and gravel has no
  direct measurement, the rubber share follows the surface class and not the layer's depth, and the paper's
  control scales stay unknown.

## Wheel pose per surface (0.1.23)

- Before, an imported pack had tarmac's rest pose on every surface, with the gravel strut lengths. Against the pose of
  the surface's own files the front camber at rest was off by more than 0.05° on 88 of 102 packs on gravel, the front
  toe on 92, the CG by more than 1 mm on 89 (C3, i20 and Yaris WRC about 4° and 100 mm). Now 0 on all, gravel and snow.
- At rest, ours against the NGP port on the pads, gravel front / rear. C3 WRC 2017 camber -0.23/-0.45 against
  -0.61/-0.80, Fiesta Rally2 -0.14/-0.77 against -0.82/-1.24, GR Yaris Rally2 -0.15/-0.42 against -0.68/-0.93; toe
  within 0.06° on the three (the Yaris front had the wrong sign). Ours stands 16-19 mm higher on gravel, 8 mm on tarmac:
  NGP's strut carries the wheel's weight too, ours the body's alone. That height is the camber left.
- Gravel ramp at 720 Hz (`--ct-tests circle`), all 102 packs, before / after / NGP. Median peak g of the 48 full 4WD
  0.927 / 0.915 / 0.900, its median gap to NGP 2.5% / 1.2%; FWD 0.885 / 0.879 / 0.866. Largest change of a car 0.030 g.
  Spins of 102: 54 / 52 / 26. Gone on the i20 N Rally2, Fabia RS Rally2 and Fiesta Rally3, new on the Fiesta S2000
  (sideslip 52° before).
- The power locks of 0.1.19 keep seven of their nine cars from spinning; the Audi quattro A1 and A2 spin before and
  after this change (next section).

## Quattro gravel lock (0.1.24)

- At 0.1.19's 45% rear power lock the Audi quattro A1 and A2 spin on the gravel ramp since a change between 0.1.19 and
  0.1.23. Maximum sideslip at 45 / 40 / 35 / 30%: A1 110.6° / 12.3° / 6.9° / 6.0° (NGP 8.9°), A2 109.0° / 18.8° / 7.1° /
  6.1° (NGP 9.2°). 0.1.19's rule (the highest within 2° above the reference, NGP alone now) gives 35% on both.
- Peak g (0.881, 0.884) and 0-100 km/h (4.33, 4.14 s) unchanged; 5 km of RSF 345 at 24 m/s within 0.02 s.
- Open: 26 of the 48 full 4WD packs spin on this ramp in Physical and not in NGP (4 spin in NGP), these two among them
  until this change. The cause and the fix for all packs: next section. Data in `~/rerbr-dev/pack-surface-pose-0.1.23/`.

## NGP locks at import (0.1.25)

- NGP's torque-biasing diffs hold half their number ([ngp.md](ngp.md#differential-locks)); Physical held all of it. The
  import now halves them, and the nine per-car gravel locks of 0.1.19 and 0.1.24 are gone.
- Not the geometry: wheelbases, tracks, masses and weight splits agree with homologation and published figures mostly within
  1-2%. On eight spinning cars the CG 50 mm lower, 3% more front weight, 1.3 times the yaw inertia or 1.5 degrees of
  camber leaves 7, 5, 8 and 8 spinning.
- After it, the gravel ramp (720 Hz, all 102 packs) spins ours / NGP: full 4WD 3 / 4 of 51 (28 before), FWD 0 / 0 of 29, RWD
  22 / 22 of 22. The same on 0.1.48 with the new tyres and the bumps (flat pad, so none under the wheels), 2026-12-27; no
  car spins on ours alone. Median peak g 4WD 0.931 / 0.899, FWD 0.894 / 0.866, RWD 0.915 / 0.860. Data in
  `~/rerbr-dev/dive-0.1.48/`.

## Hull ride height (0.1.26)

- The collision hull was put on the car by the mean of the settled wheel centres less the model's wheel nodes, which are at
  one ride height on every surface. A pack's physics has its model's origin, so the right height offset is 0. Before, on 14
  packs: gravel -108 to +12 mm (12 of 14 too low; Fiesta WRC 2014 -75, Impreza N14 -60, C2 S1600 +12), tarmac -72 to +48 mm.
  Now 0. Cars of our own spec (our Golf, AC imports) have another origin and keep the fit (Golf +110 / +122 mm).
- Autopilot, 60,000 steps at up to 32 m/s on RSF 621 and 345, four packs, before / after: steps with the body on the stage
  9 / 0 (Impreza N14, 621, 17 mm deep), 3 / 0 (i20 WRC 2020, 621, 5 mm), 0 / 0 on the other six drives.
