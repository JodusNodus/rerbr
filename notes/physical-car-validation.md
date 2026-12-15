# Physical car: validation against textbook mechanics

Does our physical car (`crates/rerbr-car-physics`, with the tyre of `rerbr-tyre-model`) behave like a real car's
mechanics? Each experiment drives the Golf II GTI 16V Group A spec (`data/cars/vw-golf-ii-gti-16v-gra`, tarmac
variant, default tyres) on the flat plane and compares a result with a closed form from the literature, computed
from the spec and the tyre's own curves, never from NGP. Tests: `crates/rerbr-car-physics/tests/validation_*.rs`
(shared inputs in `tests/validation_support`); run `cargo test -p rerbr-car-physics --test validation_static` etc.
Findings are `#[ignore]` with the reason on the test (`--include-ignored` runs them).

Each experiment has two expectations where they differ: **A**, the theory with the model's own geometry (does the
code do what its geometry says?), and **B**, with a real Golf's (does it behave like the real car?). The Golf spec
now has sourced strut points and angled beam bush axes (`data/cars/vw-golf-ii-gti-16v-gra/sources.md`, "Suspension
geometry"; grade G, held to the published caster, lock angles and class ranges): the front is a `Strut` table (roll
centre 112 mm, camber gain -0.030 deg/mm, bump steer ~0, 38 % Ackermann at 16 deg), the rear a trailing-arm twist beam
(roll centre 99 mm). Before them the front was a `Straight` table (vertical travel, no camber gain, roll centre at the
ground, parallel steer) and the rear's roll centre was 0; the wheels are massless (`unsprung_mass` is stored, unused).

## References

Gillespie, *Fundamentals of Vehicle Dynamics* (1992), ch. 3 loads and transfer, 4 resistance, 6 steady and
transient handling, 8 suspension and roll, 14 anti-geometry; Milliken & Milliken, *Race Car Vehicle Dynamics*,
ch. 5, 16-18; Pacejka, *Tyre and Vehicle Dynamics*, ch. 3 (brush model: cubic force, trail `a/3`, combined slip);
Svendenius (combined brush); Wong, *Theory of Ground Vehicles*, ch. 3; Limpert, *Brake Design and Safety*, ch. 7;
Hsu & Gerdes (affine trail); ISO 4138 (steady circle), ISO 7401 (step steer). The library under
`~/rerbr-dev/references/vehicle/sources/` holds the ones already gathered; none was added.

## Results

| # | Experiment | Theory | Ours | Verdict |
| --- | --- | --- | --- | --- |
| S1 | Static axle loads `W b/L`, `W a/L` | 6975 / 4209 N | 6972 / 4212 N | matches (0.05 %) |
| S2 | Braking 0.5 g: load transfer `m a h/L` | 1103 N | 1103 N | matches |
| S2 | Pitch gradient (ride rates in series with the tyre, the contact point's `j_x`) | 0.94 deg/g | 1.04 deg/g | matches within 12 % (+10 %: the theory has no lateral tyre force; was +2 % before the angled rear axes) |
| S3 | Roll gradient `m (h-h_rc)/(K_f+K_r-W (h-h_rc))`, roll axis through the two roll centres (112 / 99 mm) | 1.54 deg/g | 1.54 deg/g | matches (0.0 %; the ground axis gave 2.04 before) |
| S3 | Lateral transfer per wheel: roll share plus the geometric share `m a b/L rc / t` (front/rear) | 733 / 441 N | 727 / 439 N | matches (-1 %, -0.5 %) |
| R1 | Heave and pitch frequencies (2-DOF, massless-wheel quarter car, dampers at 0.1) | 2.254 / 2.655 Hz | 2.298 / 2.789 Hz | matches (2 %); pitch +5 % (bar 6 %): the rear arms' angled axes bend the wheel path, the linear theory has none (0.2 % with a lateral axis) |
| R2 | Their damping ratios | 0.073 / 0.086 | 0.090 / 0.091 | **heave +23 %, pitch +5 %** (`#[ignore]`) |
| T1 | Lateral force vs slip: Pacejka's brush cubic from the tyre's own `C`, peak | | within 2.1 % of the peak | matches |
| T2 | Load exponents: `C ~ Fz^m` (0.47-0.69 published), peak force (0.87) | | 0.61, 0.86 | matches |
| T3 | Pneumatic trail at small slip `a/3`, `a = sqrt(2 R delta)`; zero when sliding | 0.0163/0.0230/0.0282 m | 0.0187/0.0239/0.0276 m | matches within 15 % (2 kN is +15 %) |
| T4 | Longitudinal cubic; combined slip: force along the slip vector, friction ellipse | 1.0 | 0.96-0.98 | matches |
| H1 | Steady circle (ISO 4138 style), understeer gradient `K` from the bicycle at the tyre's loaded curves | 0.51 deg/g | 1.02-1.03 deg/g (unchanged by the geometry) | **+0.5 deg/g** (inside the 0.75 tolerance; see below) |
| H2 | Step steer (ISO 7401 style) yaw-rate shape against the linear bicycle | | within 12 % of steady | matches |
| H3 | Its steady yaw gain at 25 m/s | 0.0591 rad/s | 0.0465 | **-20 %** (`#[ignore]`; unchanged by the geometry) |
| K1a | A front without hardpoints (the `Straight` fallback) is parallel steer | 0 % Ackermann | -1 % | matches A |
| K1b | A road car's front has 50-100 % Ackermann (the Golf's sourced front, 16 deg inner) | >30 % | 38 % (56 % at full lock: 39.1 / 33.0 deg against the manual's 39 / 33.3) | matches B |
| L1 | Coast-down, `C_rr` 0.0095, `rho` 1.225, `C_d A` 0.663 m^2, 35 m/s | 26.84 / 19.74 m/s at 15 / 40 s | 26.99 / 19.99 | matches (0.4-0.7 %) |
| L2 | Locked-wheel braking `z = sum(mu_i Fz_i)/W` with the tyre's own locked mu at the sliding speed, transfer from `m z h/L` | 1.131 / 1.169 / 1.246 g at 20 / 15 / 6 m/s | 1.130 / 1.169 / 1.246 | matches (the first half second after lock-up reads 7 % high: carcass lag) |
| L3 | Spec bias 0.70 front under the ideal `(b+mu h)/L` = 0.84 at mu 1.1: the rear locks first | rear | rear (pedal 0.69) | matches |

## Findings

1. **Damping is over the massless-wheel theory (R2).** Heave mode +23 %, pitch +5 % (not the asymmetry of bump and
   rebound: a symmetric damper gives the same). `car.rs step` places the hub by the tyre's deflection at the *spring*
   force alone, so the damper acts through the full wheel travel: `c kt/(kt+kw)` where a tyre loaded by the damper
   too gives `c (kt/(kt+kw))^2`, 15 % under at the front. Unconfirmed as the whole of 23 %. A fix is a tyre deflection
   at the full normal load (the iteration contracts worse: that was the reason for the spring-only choice).
2. **More understeer than the bicycle (H1, H3): K 1.02 against 0.51 deg/g**, constant over 14-25 m/s at 0.25 g. Static
   camber and toe explain 0.16 deg/g (a run without them: K 0.87). The sourced geometry (roll centres 112 / 99 mm,
   camber gain, Ackermann, the beam arms' 15 deg axes) did not move K (1.03 / 1.02 deg/g at 20 / 26 m/s before and
   after), so roll steer and camber with roll are not the cause; the tyre curves and the bicycle's own assumptions
   (load transfer, aligning moment) are what is left. A real Golf II has K near 2-3 deg/g, so B is not contradicted; only A (the code does not do
   what its tyre curves and loads give) is. To close it: add roll steer and camber thrust to the theory, or test it
   with the beam's shear centre set to zero roll steer.
3. **Ackermann (K1b)** closed by the Golf's sourced tie rod and steering arm (the straight fallback stays parallel).
4. **No wheel hop.** The wheel is massless, so the unsprung mass and the wheel-hop mode (10-15 Hz in a real car)
   are absent; not testable, listed as a known departure from B.
5. The Golf's points are grade G, so camber, toe and caster change cannot be checked against its real values, only
   against the class: `tests/golf_geometry.rs` keeps roll centre, camber gain, bump steer, lock angles and roll steer
   in their ranges. Camber gain -0.030 deg/mm is the upper end of MacPherson fronts (it follows the roll centre and the
   12.4 deg axis).
6. Aids and drivelines not covered here: open/LSD split, clutch lock-up (the Golf's front diff is torque-biasing).

## Method notes

- Steady loads: a force at the CG held for 4-5 s (d'Alembert stand-in for the acceleration), the tyres holding it
  (locked by the brake for the longitudinal case). The rest pitch of the car (-0.09 deg) is subtracted.
- Wheel rates are `k_spring / j_z^2` with `j` from the kinematics at the ride height the car settles to (the rear
  arm's `j` changes with travel), the tyre's rate from its own `loaded_radius`; roll stiffness is the spring and bar at
  the wheel in series with the tyre, `K = k_eff t^2 / 2`.
- The plane's kinetic friction is not used: `car.rs step` passes the static level as both, so the tyre helper does too.
- Damped modes of R1/R2 use `tests/validation_ride.rs`'s complex-root solve of the massless-wheel 2-DOF model with the
  dampers at a tenth of the spec's (the stock ones, zeta about 0.8, do not oscillate).
