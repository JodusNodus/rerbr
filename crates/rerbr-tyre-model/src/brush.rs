//! Tyre model "brush-v1" (ours).
//!
//! A steady-state brush with Pacejka's theoretical slips, the generalised
//! Stribeck friction of the LuGre brush tyre models (shape fitted to TRL locked-wheel data),
//! load-sensitive stiffness and friction, a wet loss with speed (thin film and
//! partial hydroplaning), and Rill's first-order force dynamics (carcass spring and damper, relaxation from the secant slip
//! stiffness). Pure functions over plain values, in `f64` with libm's `exp` and
//! `pow`: the same bits on every platform, as replays need. The physical car's
//! wheel (`crate::wheel`) steps it.
//!
//! No NGP-derived numbers live in this file: the nominal-point stiffnesses and
//! friction levels arrive at run time in [`Calibration`] (solved by the
//! catalogue from the tyre's own tables, or synthetic in tests). Only the
//! spec's own constants are `const` here: they come from papers or are ours.
//!
//! Sign conventions (checked against NGP's `slip.rs` / `patch_forces.rs` so
//! the forces oppose sliding exactly as NGP's do: a positive contact-point
//! lateral velocity gives a negative lateral force, and driving — a positive
//! slip velocity `Vsx = Vx + wR` — gives a negative longitudinal force): with
//! forward motion the contact-point longitudinal velocity `vx` is negative,
//! free rolling spin is `spin = -vx / R`, and the theoretical slips take the
//! sign of the sliding velocities, `sx = Vsx / Vr`, `sy = Vsy / Vr`. (With a
//! minus sign the brush would push the sliding contact forward instead of
//! opposing it.)
//!
//! The force dynamics reach standstill (Rill's transport speed restored: a
//! stopped wheel holds its deflection, a locked one's follows the sliding),
//! and the physical car's wheel runs the brush down to it on hard surfaces (on soil [`crate::loose`]).

// ---------------------------------------------------------------------------
// Model constants (spec; from papers or ours — never NGP's).
// ---------------------------------------------------------------------------

// The two published Magic Formula sets used below for the longitudinal axis:
// the MF 6.1 example set (255/55R20, Fz0 6752 N, 260 kPa) shipped with
// MFeval.jl, read in full, and the passenger set Chrono's TMeasy
// `GuessPassCar70Par` normalises "from Pacejka book" data (provenance
// secondary). Means of the two are used; each constant gives both.

/// Load exponent of the cornering stiffness, Cy ~ Fz^M_CY: 0.6 from the load
/// sweep of Singh & Sivaramakrishnan (Goodyear, arXiv 2305.18422); the two
/// sets give 0.47 and 0.69, Avon's slicks 0.26-0.85 with a median of 0.62 (`avon-racing-tyre-data-2001-2003`).
pub const M_CY: f64 = 0.6;
/// Load exponent of the longitudinal slip stiffness, Cx ~ Fz^M_CX: mean of the
/// sets' 1.31 and 1.08, MF 6.1's example and TMeasy's (brush theory, C = 2 c_p a^2 with a^2 ~ Fz, gives 1).
pub const M_CX: f64 = 1.2;
/// Longitudinal over cornering stiffness at the nominal load: mean of the
/// sets' 1.62 and 1.15, MF 6.1's example and TMeasy's; Hoosier's slicks 1.0-1.6 (`github-race-tyre-tir-2026`). loose-v1
/// (gravel, snow) takes it as is; the hard-surface brush takes [`HARD_KX_OVER_KY`].
pub const KX_OVER_KY: f64 = 1.4;
/// The hard-surface brush's (tarmac, ice) longitudinal over cornering stiffness, 1.1 times [`KX_OVER_KY`]:
/// with 1.4 the tyre rig measured Kx/Ky 1.16 at 4 kN, the band's bottom (1.15-1.62), and
/// Kx/Fz 26.6; with 1.1 times it 1.23 and 28.2. Racing tyres point higher: the A2RL slick's Kx/Fz is at least 29-36,
/// and AC EVO's tyres (a sim's values, not data: GT4 Clubsport, MX-5 Cup, A110 S on the Nordschleife) give Kx/Ky
/// 1.3-1.4 at Kx/Fz 39-46. Set to match the braking peak's slip: 1.1 puts it at κ 0.08, the band's floor; 1.2 gives
/// 0.07 (and Kx/Fz 29.5, Kx/Ky 1.29).
pub const HARD_KX_OVER_KY: f64 = 1.1 * KX_OVER_KY;
/// Load exponent of the lateral peak force from the reference load up, Fy ~ Fz^N_MU_Y: ~0.87 from the
/// Goodyear load sweep (arXiv 2305.18422); Avon's slicks fall faster, 0.66-0.89. Below it [`load_factor`] holds.
pub const N_MU_Y: f64 = 0.87;
/// Load exponent of the longitudinal peak force: the sets' (MF 6.1's example and TMeasy's) longitudinal
/// friction falls with load at 0.72 and 0.39 of the lateral rate (mean 0.55),
/// so 1 - 0.55 (1 - N_MU_Y) = 0.93.
pub const N_MU_X: f64 = 0.93;
/// The pneumatic trail at small slip over the contact patch's half length, t0/a, at the calibration load. A brush on a
/// stiff carcass has 1/3; a real carcass bends under the side force, which moves it rearward: 0.46 and 0.49 in Pacejka's
/// models with one (Tyre and Vehicle Dynamics, Fig. 3.36, eq. 5.175), 0.39, 0.39 and 0.50 in the sets of [`M_TRAIL`] at
/// half their rated load. Their mean (ours). The bending is the tyre's, so loose ground takes it too (inferred).
pub const TRAIL_OVER_HALF_LENGTH: f64 = 0.43;

/// Load exponent of the pneumatic trail at small slip over the half contact length, t0/a ∝ Fz^M_TRAIL: one
/// [`TRAIL_OVER_HALF_LENGTH`] holds at one load only; the Magic Formula sets give 0.33 (TNO 205/60R15), 0.30 (Continental 225/50R18) and
/// 0.42 (MF 6.1 255/55R20) over 2-6 kN, a from their MF-Swift contact length (Q_RA1, Q_RA2), t0 from QBZ/QCZ/QDZ/QEZ;
/// with their a ∝ Fz^0.6 the trail grows ∝ Fz^0.93-1.01. The mean (ours).
pub const M_TRAIL: f64 = 0.35;

/// Load exponent of the contact patch's half length, a ∝ Fz^0.6: the sets' of [`M_TRAIL`] (TNO's, Continental's and the
/// MF 6.1 one), whose exponent is over it.
pub const M_HALF_LENGTH: f64 = 0.6;

/// The contact patch's half length at the load `fz`, from its `half_length` at the calibration load `fz0`.
pub fn half_length_at(half_length: f64, fz: f64, fz0: f64) -> f64 {
    half_length * libm::pow(fz / fz0, M_HALF_LENGTH)
}

/// The half length the aligning moment takes at the load `fz`, from the contact patch's half length `half_length` there
/// and the calibration load `fz0`: the one whose third, the trail the brush's formulas give, is the real trail,
/// [`TRAIL_OVER_HALF_LENGTH`] of the patch's times (Fz/Fz0)^[`M_TRAIL`].
pub fn trail_half_length(half_length: f64, fz: f64, fz0: f64) -> f64 {
    3.0 * TRAIL_OVER_HALF_LENGTH * half_length * libm::pow(fz / fz0, M_TRAIL)
}

/// The trail's share, and its side, at the rolling speed `vr`, m/s (negative backwards): the side force acts behind the
/// patch's centre along the way the tread runs, so the moment turns over in reverse; none at rest, whole from
/// [`V_MIN`], linear between (ours).
pub fn trail_rolling_share(vr: f64) -> f64 {
    (vr / V_MIN).clamp(-1.0, 1.0)
}
/// The friction curve against sliding speed: the generalised Stribeck curve mu_C + (mu_S - mu_C) exp(-(Vs /
/// V_S)^STRIBECK_EXP) (Olsson, Astrom, Canudas de Wit, Gafvert & Lischinsky, "Friction models and friction
/// compensation", European Journal of Control 4, 1998) times Burckhardt's speed factor exp(-SPEED_DECAY Vs)
/// (Kiencke & Nielsen's c4, 0.02-0.04 s/m in their full model). Canudas de Wit et al. (VSD 39, 2003) fitted the
/// Stribeck curve alone, exponent 1/2, V_S 6.57 m/s, mu_C/mu_S 0.8/1.55, to braking on a dry track; their square
/// root falls fastest over the peak's few m/s of sliding, so the braked peak fell 9 % from 32 to 100 km/h and the
/// locked wheel kept 0.76 of it at 100. Ours: the four values fitted to Lambourn & Wesley, TRL PPR496 (2010), a car
/// tyre braked at constant speed to lock on dry asphalt (fig ±0.02): the peak holds with speed (0.97-1.20 times its
/// 32 km/h value at 100) while the locked friction falls, 0.73-0.82 of the peak at 32 km/h, 0.66-0.76 at 64,
/// 0.59-0.67 at 100. The level (mu_S) is calibrated. A rolling tyre takes it at a sliding speed scaled to its slip
/// above [`V_SHAPE`] ([`friction_sliding_speed`]): no open measurement has a rolling tyre losing with speed past the
/// peak as a locked wheel does (SAE 760029: no speed effect beyond 4°; TRR 621 at one speed).
pub const V_S: f64 = 7.0;
pub const STRIBECK_EXP: f64 = 3.0;
pub const MU_C_OVER_S: f64 = 0.8;
pub const SPEED_DECAY: f64 = 0.008;

/// The rolling speed, m/s, above which the friction's sliding speed scales with the theoretical slip instead of the
/// patch's sliding speed ([`friction_sliding_speed`]): MF 6.1's reference speed LONGVL (16.7 m/s, the example set
/// shipped with MFeval.jl), the speed its slip curves are fitted at. The published MF sets give a rolling tyre's force
/// against slip with no speed term (λ_μV, LMUV, 0 or absent in every set read: 27 `.tir` files on GitHub, MFeval,
/// Chrono), Pottinger, Marshall & Arnold (SAE 760029, 10-121 km/h) find the speed effect on lateral force
/// insignificant beyond about 4°, and TRR 621 (1976, flat belt, dry, 48 km/h) has a rolling tyre at 30° at its peak.
/// So above this speed a rolling tyre keeps its slip curve's shape, and the locked wheel (rolling speed 0) keeps the
/// TRL fit's fall with sliding speed. Ours: the scale; the choice of the knee at the reference speed.
pub const V_SHAPE: f64 = 16.7;

/// The sliding speed the friction takes, m/s, at the patch's sliding speed `vs` and the rolling speed `vr`: `vs` up to
/// [`V_SHAPE`], then `vs` times V_SHAPE / `vr` (the theoretical slip |s| = vs / vr times V_SHAPE).
pub fn friction_sliding_speed(vs: f64, vr: f64) -> f64 {
    if vr > V_SHAPE {
        vs * V_SHAPE / vr
    } else {
        vs
    }
}

/// The share of the static friction's lead sideways that a fully wet road takes from the start
/// ([`lateral_static_share`]): set to match the wet peak of WRC's rain drives ([`THIN_FILM_LOSS`]).
pub const WET_LEAD_LOSS: f64 = 0.4;
/// The lowest speed, m/s, the lateral transition follows the slip at (SAE 760029's 10 km/h): under it the sliding speed
/// itself counts, so a tyre creeping on a parked car keeps its static friction.
pub const SLIDE_SLIP_V_MIN: f64 = 2.8;

/// The share left of the static friction's lead over the sliding one: longitudinal by the sliding speed `vs`, m/s.
pub fn longitudinal_static_share(vs: f64) -> f64 {
    libm::exp(-libm::pow(vs / V_S, STRIBECK_EXP))
}

/// [`longitudinal_static_share`] of the lateral axis, on wetness `w`: by the sliding speed over the hub's `v`, the sine
/// of the slip angle on a rolling wheel, and not by the sliding speed itself (SAE 760029, Pottinger, Marshall & Arnold: no speed
/// effect on side force beyond 4° over 10-121 km/h). Slid out, both axes have one friction, as a locked and a rolling
/// tyre have at 90° (Bergman, TRR 621, 1976).
pub fn lateral_static_share(vs: f64, v: f64, w: f64, cal: &Calibration) -> f64 {
    let [dry, wet] = cal.slide_slip;
    let slip = vs / ((dry + (wet - dry) * w) * v.max(SLIDE_SLIP_V_MIN));
    (1.0 - WET_LEAD_LOSS * w) * libm::exp(-slip * slip)
}

/// The friction at sliding speed `vs`, m/s, between its level at rest `mu_s` and its Coulomb level `mu_k`, with `share`
/// left of the first's lead.
pub fn friction_at(mu_s: f64, mu_k: f64, share: f64, vs: f64) -> f64 {
    (mu_k + (mu_s - mu_k) * share) * libm::exp(-SPEED_DECAY * vs)
}

/// Floor of the rolling speed, m/s (keeps the theoretical slips finite; the solver's setting).
pub const V_MIN: f64 = 0.5;
/// Water film at W = 1: h = W times 0.7 mm. Measured films on drained
/// highways: 0.18 mm at 1.5 mm/h rain, 0.56-0.85 mm at 7.8-10.2 mm/h (PLOS
/// ONE 2025, Table 2); ASTM E274 wets to ~0.5 mm (secondary).
pub const FILM_MAX: f64 = 0.7e-3;
/// Groove depth of a new tyre, 8 mm: the new road tyres of Continental's Contidrom test (AUTO BILD) and ADAC's 2026
/// worn-tyre test; tread remaining `d` scales it.
pub const TREAD_NEW: f64 = 8.0e-3;
/// Mean profile depth of the road's macrotexture, 0.7 mm, which drains with the grooves and keeps a lifted patch's
/// asperities in contact ([`TEXTURE_LIFT`]): Swedish state roads MPD 0.4 (smooth) to 2 mm (rough) (Hammarström et
/// al., VTI rapport 748A, 2012, via Trupia et al., Int J LCA 2017); the value within that range is ours. It keeps a
/// bald tyre's friction at standstill.
pub const ROAD_TEXTURE: f64 = 0.7e-3;
/// Total hydroplaning speed, m/s: Horne's v_p = 6.36 sqrt(p in kPa) km/h at 200 kPa (90 km/h; NASA TN D-2056, metric
/// form in Zhang et al., Lubricants 13:76, 2025), for water deeper than the grooves. The patch lifts whole no slower
/// (the seam carries no pressure: a rally tyre's 2.0-2.3 bar hot gives 90-96 km/h).
pub const V_TOTAL: f64 = 24.98;
/// Drainage speed of the tread, m/s: partial hydroplaning sets in at v_on = DRAIN_SPEED times the drained depth D
/// (groove depth plus the road's texture) over the game's film [`FILM_MAX`], times (FILM_MAX / h)^[`FILM_EXP`] on a
/// film h ([`partial_lift`]). Ours, fitted with [`LIFT_AT`] and [`TEXTURE_LIFT`] (least squares on worn over new
/// friction, each set at its own film and texture) to three data sets: a drum without texture (Williams & Evans,
/// ASTM STP 793, 1983: 155 SR13 worn to ~1.5 mm, braking peak at 60-120 km/h on 0.2-1 mm, fig ±0.02), a Dutch
/// trailer on four roads (SWOV R-73-08, 1973: 2 mm, 50 / 100 km/h, sprayed 0.3 / 0.6 mm on texture ~0.6 mm, table)
/// and Dijks (TRR 621, 1977: UK peak, 2 / 1 / 0 mm, 0.5 mm, 50-130 km/h; German lateral, 2 / 0 mm, 1.5 mm, 40-80
/// km/h; fig ±0.02). On the game's road (0.7 mm film and texture) v_on is 24 m/s at 2 mm, 21 at 1.6 mm, 78 new and
/// 6.3 bald. A law v_on ∝ D / h fitted to ABS stops on an unknown film (`autobild-contidrom-sportscars`,
/// `continental-2021-test-report`) loses earlier and more than all three sets: 2 mm of tread on 0.7 mm of water keeps
/// 0.91 / 0.75 / 0.59 of new at 40 / 60 / 80 km/h by it, 0.99 / 0.94 / 0.90 on 1.5 mm by Dijks.
pub const DRAIN_SPEED: f64 = 6.3;
/// The onset's film exponent: v_on ∝ h^-0.43, the drum's half-loss speed against the film (Williams & Evans: ~90 /
/// 80 / 67 km/h on 0.5 / 0.7 / 1 mm; Gallaway-Huebner's -0.26 for deep water, via Ketabdari et al., PLOS ONE 2022).
pub const FILM_EXP: f64 = 0.43;
/// Speed over v_on at which a patch on a road without texture is wholly lifted (the drum: half lost within ~1.6 v_on),
/// unless [`V_TOTAL`] is higher (fitted with [`DRAIN_SPEED`]).
pub const LIFT_AT: f64 = 2.2;
/// The road texture's share of the speed of whole lift, m/s, at a texture and film of 0.7 mm, ∝ texture and
/// h^-[`FILM_EXP`]: the texture's asperities pierce the film and keep a lifted patch in contact, so on a road the
/// loss grows slowly past the onset (Dijks: a bald tyre on 0.5 mm keeps 0.52 of new at 130 km/h, on 1.5 mm 0.73 at
/// 80) where the drum's collapses (fitted with [`DRAIN_SPEED`]).
pub const TEXTURE_LIFT: f64 = 50.0;
/// Wet friction kept at total hydroplaning: μ ≤ 0.05 (Horne & Dreher, NASA TN D-2056, 1963).
pub const WET_KEPT: f64 = 0.05;
/// The Coulomb level's loss on a wet surface at fast sliding, times the wetness W: water lubricates the sliding
/// rubber, the more the faster it slides, so the locked friction falls with speed faster wet than dry while the peak
/// holds. The loss at the sliding speed Vs is WET_COULOMB_LOSS (1 - exp(-Vs / V_S)) ([`wet_coulomb_loss`]): 0.18 at
/// 32 km/h, 0.23 at 64, 0.25 at 100. Ours, fitted to Lambourn & Wesley, TRL PPR496 (2010), the car tyre under ~1 mm
/// of water (ASTM E274), hot rolled and stone mastic asphalt: locked over braked peak 0.64-0.67 at 32 km/h, 0.52-0.57
/// at 64, 0.49-0.52 at 100 (dry 0.73-0.82, 0.66-0.76, 0.59-0.67; fig ±0.02). The scale is the Stribeck speed
/// [`V_S`]. A constant loss of 0.18 leaves the locked tyre 0.03-0.04 above TRL's at 64 and 100 km/h.
pub const WET_COULOMB_LOSS: f64 = 0.25;

/// The Coulomb level's loss at the sliding speed `vs`, m/s, on a fully wet surface ([`WET_COULOMB_LOSS`]), by the share
/// `locked` of a wheel that has stopped rolling (1 less its rolling speed over the hub's). The loss is the locked
/// wheel's, whose one patch of tread rides up on the film; a rolling one brings fresh tread to the road, and measured
/// it keeps its wet grip past the peak: sideways 0.97 at 20° (road radial, 48 km/h, Salaani et al., SAE 2006-01-0559,
/// Fig 15), 0.955 at 21° (Beauregard & McNall 1973), 0.87 at 32° and the locked wheel's at 90° (Bergman, TRR 621),
/// braked 0.84 at half slip against 0.63 locked (the same).
pub fn wet_coulomb_loss(vs: f64, locked: f64) -> f64 {
    WET_COULOMB_LOSS * (1.0 - libm::exp(-vs / V_S)) * locked
}

// ---------------------------------------------------------------------------
// Run-time calibration (probed / solved values, never committed).
// ---------------------------------------------------------------------------

/// Everything the model needs from the nominal operating point (a new tread on
/// dry ground): the fitted stiffnesses and the solved friction levels. Built at run time by the catalogue; tests
/// use synthetic round numbers.
#[derive(Clone, Copy, Debug)]
pub struct Calibration {
    /// Normal load of the nominal point, N.
    pub fz0: f64,
    /// Cornering / traction stiffness at the nominal point, N per unit
    /// theoretical slip (fitted, not table values).
    pub cy0: f64,
    pub cx0: f64,
    /// Lateral friction's static and kinetic levels (the Stribeck curve's ends before `SPEED_DECAY`, which takes the
    /// friction toward 0 at high sliding speed).
    pub mu_ys: f64,
    pub mu_yk: f64,
    /// Longitudinal friction's static and kinetic levels (as the lateral ones).
    pub mu_xs: f64,
    pub mu_xk: f64,
    /// The slip, sin α on a rolling wheel, that leaves 1/e of the lateral static level's lead over the kinetic one, on a
    /// dry road and a fully wet one ([`lateral_static_share`]). Wet, a tyre slips further: one radial on Calspan's belt
    /// keeps 0.75 of its side peak at 20° dry and 0.97 wet, its peak 0.71 of the dry one (Salaani et al., SAE 2006-01-0559,
    /// Figs 14-15: water cools the sliding rubber); 0.955 at 21° and 0.87 at 32° on two other tyres (Beauregard & McNall
    /// 1973; Bergman, TRR 621). The rally tyres' 0.5 gives 0.93 and 0.86.
    pub slide_slip: [f64; 2],
    /// The tyre's thin-film loss, per m/s at W = 1 ([`THIN_FILM_LOSS`]; a tarmac tyre's is its type's own).
    pub thin_film_loss: f64,
}

/// Stiffness at load `fz`: C0 (Fz/Fz0)^m (`M_CY` or `M_CX`), times the ground's
/// factor `low_mu` ([`low_mu_stiffness_factor`]).
pub fn stiffness_at(fz: f64, low_mu: f64, c0: f64, m: f64, cal: &Calibration) -> f64 {
    c0 * libm::pow(fz / cal.fz0, m) * low_mu
}

/// Slip stiffness on low-friction hard surfaces (ice): below the surface static friction [`LOW_MU_KNEE`] the brush's
/// slip stiffnesses scale with (mu / knee)^[`LOW_MU_EXPONENT`]; above it they do not move. Svendenius's brush fits at
/// 4 kN (PhD, Lund 2007, Table 7.1, VTI BV12), winter tyre: C0x 25-27.6 on dry and wet asphalt (mu 1.2 / 1.0, the wet
/// one stiffer: no fall over the tarmac range), 16 on wet basalt (mu 0.27), 6.25 on ice (mu 0.078), 0.58 and 0.23 of
/// asphalt's, which a knee 0.55 with an exponent 0.76 passes through; his summer tyre keeps 0.09 on ice (mu 0.077),
/// an exponent 1.2 with that knee. The exponent is 1 (ours, between the two tyres): below the knee the peak slip
/// stays the knee's, so ice (NGP's 0.10) peaks near 4°, as measured (4-5°: TR0713; SAE 2010-01-0374 Fig 8). Snow is soil: loose-v1 (`crate::loose`), not this factor.
pub const LOW_MU_KNEE: f64 = 0.55;
pub const LOW_MU_EXPONENT: f64 = 1.0;

/// The factor on the slip stiffnesses at the surface static friction `mu` (NGP's grip): 1 from [`LOW_MU_KNEE`] up,
/// and for a non-positive `mu`.
pub fn low_mu_stiffness_factor(mu: f64) -> f64 {
    if mu > 0.0 && mu < LOW_MU_KNEE {
        libm::pow(mu / LOW_MU_KNEE, LOW_MU_EXPONENT)
    } else {
        1.0
    }
}

/// Camber stiffness over cornering stiffness, C_gamma / C_alpha: 0.05, the middle of three measured car tyres' at 0.4 to
/// 1 of their rated load: 0.045-0.068 (TNO 205/60R15), 0.048 (MF 6.1's 255/55R20) and 0.034-0.056 (Continental
/// 225/50R18). A brush whose bed takes the leaning wheel's whole bend has a/(3R), of which these tyres have 0.7 to 1.4 at
/// their own contact lengths and ours 0.8.
pub const CAMBER_OVER_CORNERING: f64 = 0.05;

/// The camber's share of the lateral slip velocity, m/s, at the inclination's sine `sin` (NGP's sign: negative with
/// the top leaning in) and the rolling speed `vr`, m/s: -[`CAMBER_OVER_CORNERING`] sin |vr|, an equivalent slip as
/// MF's horizontal shift is, so the thrust is C_gamma sin at small slip and goes once the patch slides whole. It grows
/// with rolling only: none at standstill or locked.
pub fn camber_slip_velocity(sin: f64, vr: f64) -> f64 {
    -CAMBER_OVER_CORNERING * sin * vr.abs()
}

/// The inclination past which the peak friction's camber term stops growing, rad (10 deg). A guess: the set the term is
/// from holds to -5 and 6 deg (`mf61-example`), two road tyres' sets to 10 (`tno-205-60r15`, `continental-225-50r18`),
/// race tyres' to 4. A wheel leaning further is a body or kerb contact, not a setup.
pub const CAMBER_MU_LIMIT: f64 = 10.0 * core::f64::consts::PI / 180.0;

/// The least the camber term leaves of the peak friction: a setting, which no set here comes near within
/// [`CAMBER_MU_LIMIT`].
pub const CAMBER_MU_FLOOR: f64 = 0.5;

/// The factor on a peak friction for a tyre inclined to the road by the sine `sin`, MF 6.1's `1 - P γ²` with `p` the
/// set's `PDY3` (lateral) or `PDX3` (longitudinal): γ = asin(`sin`), held to ±[`CAMBER_MU_LIMIT`], the factor to
/// [`CAMBER_MU_FLOOR`] and up (a negative `p` raises it). Even in γ: the tyre's inclination costs grip either way, so the best static camber is the one that keeps the
/// loaded tyre upright under roll. Exactly 1 for `p` 0 (no multiplication happens).
pub fn camber_mu_factor(sin: f64, p: f64) -> f64 {
    if p == 0.0 {
        return 1.0;
    }
    let gamma = libm::asin(sin.clamp(-1.0, 1.0)).clamp(-CAMBER_MU_LIMIT, CAMBER_MU_LIMIT);
    (1.0 - p * gamma * gamma).max(CAMBER_MU_FLOOR)
}

impl Calibration {
    /// This calibration with its peak frictions (static and kinetic, each axis) scaled by the camber term at the
    /// inclination's sine `sin`, `camber_mu` = [`PDY3`, `PDX3`] ([`camber_mu_factor`]); `*self` for both 0.
    pub fn with_camber(&self, sin: f64, camber_mu: [f64; 2]) -> Self {
        let (fy, fx) = (camber_mu_factor(sin, camber_mu[0]), camber_mu_factor(sin, camber_mu[1]));
        Self { mu_ys: self.mu_ys * fy, mu_yk: self.mu_yk * fy, mu_xs: self.mu_xs * fx, mu_xk: self.mu_xk * fx, ..*self }
    }
}

/// Partial hydroplaning, the factor on friction at the speed `v`, m/s, with the groove depth `tread`, the road's
/// texture depth `texture` and the film `film`, m: the grooves and the texture drain the film below v_on =
/// [`DRAIN_SPEED`] D / [`FILM_MAX`] (FILM_MAX / h)^[`FILM_EXP`] (D = tread plus texture); above it the lifted share of
/// the patch grows linearly to the whole patch at [`LIFT_AT`] v_on plus the texture's [`TEXTURE_LIFT`] (texture /
/// FILM_MAX) (FILM_MAX / h)^FILM_EXP, or [`V_TOTAL`], the higher, where [`WET_KEPT`] of the friction is left. 1 with
/// no film.
pub fn partial_lift(v: f64, tread: f64, texture: f64, film: f64) -> f64 {
    if film <= 0.0 {
        return 1.0;
    }
    let thin = libm::pow(FILM_MAX / film, FILM_EXP);
    let v_on = DRAIN_SPEED * (tread.max(0.0) + texture) / FILM_MAX * thin;
    let v_whole = (LIFT_AT * v_on + TEXTURE_LIFT * texture / FILM_MAX * thin).max(V_TOTAL);
    let lifted = ((v - v_on) / (v_whole - v_on)).clamp(0.0, 1.0);
    1.0 - (1.0 - WET_KEPT) * lifted
}

/// Partial hydroplaning on the game's road ([`partial_lift`]) at the wetness `w` (film W times [`FILM_MAX`], texture
/// [`ROAD_TEXTURE`]), the speed `v`, m/s, and the tread remaining `d` (1 new, grooves d times [`TREAD_NEW`]). Nothing
/// on a dry surface, nothing for a new tyre to 280 km/h on the 0.7 mm film; worn over new at 2 mm 0.96 / 0.86 at 100
/// / 130 km/h, at 1.6 mm 0.98 / 0.91 / 0.80 at 80 / 100 / 130, bald 0.92 / 0.83 / 0.74 / 0.65 at 40 / 60 / 80 / 100.
/// Horne's speed only bounds the total lift (ADAC's 17-22 % of v_p lost at 2 of 8 mm is deep water, not modelled).
pub fn wet_loss(w: f64, v: f64, d: f64) -> f64 {
    if w <= 0.0 {
        return 1.0;
    }
    partial_lift(v, d * TREAD_NEW, ROAD_TEXTURE, w * FILM_MAX)
}

/// The wet peak's loss with speed on a thin film, per m/s over [`THIN_FILM_FROM`] at W = 1: the film is squeezed out
/// of the patch less completely the faster the patch meets it. Reimpell & Sponagel (Fahrwerktechnik: Reifen und
/// Räder, 1986, via Müller et al., FAT-Schriftenreihe 299, Abb. 21b; fig ±0.02), a car tyre's peak μ, all films
/// ~0.755 at 60 km/h; at 100 / 140 km/h 0.745 / 0.73 on 0.2 mm, 0.71 / 0.655 on 0.5 mm, 0.675 / 0.59 on 1 mm: least
/// squares through 60 km/h 0.0014 on 0.2 mm, 0.0058 on 0.5 mm and 0.0074 at the game's 0.7 mm ([`FILM_MAX`],
/// interpolated: 0.922 / 0.833 of the 60 km/h peak). The value is half the 0.7 mm film's
/// (0.959 / 0.918), a user decision for a rally's wet-weather tyres on a stage: from 62 to 101 km/h the
/// 0.7 mm curve loses 8 % and this 4 %, where Rallye Deutschland 2017's wet afternoon over its morning, at apexes
/// cornered at 0.8 g up (WRC live telemetry), keeps 0.877 at both speeds (0.95 of the slower apexes' with a dry second
/// pass's gain in fast corners taken off; 0.92 over other years' dry passes, their cars newer): between none and 8 %.
/// Linear in W (ours): damp (W 0.25) loses a quarter of it. Flat to 60 km/h as Veith found the wet peak to ~50 km/h
/// (ASTM STP 793, via Beautru 2012). A tarmac tyre's type states its own (`data/tyres/SOURCES.md`): this one is every
/// other tyre's.
pub const THIN_FILM_LOSS: f64 = 0.0037;
/// The speed the thin-film loss starts from, m/s: 60 km/h, the curves' common point (Reimpell & Sponagel 1986).
pub const THIN_FILM_FROM: f64 = 60.0 / 3.6;

/// The thin-film factor on friction at the wetness `w` and the speed `v`, m/s, for the tyre's `loss` per m/s
/// ([`THIN_FILM_LOSS`]), never below [`WET_KEPT`].
pub fn thin_film(w: f64, v: f64, loss: f64) -> f64 {
    (1.0 - loss * w * (v - THIN_FILM_FROM).max(0.0)).max(WET_KEPT)
}

/// The wet factor on friction against speed at the wetness `w`, the speed `v`, m/s, and the tread remaining `d`:
/// the thin film's loss ([`thin_film`] at the tyre's `loss`, a new tyre's, as Reimpell's curves are) times the partial
/// hydroplaning of the tread `d` relative to a new tread's ([`wet_loss`] at `d` over at 1). The thin film takes over
/// the new tread's own
/// partial hydroplaning (both count the patch's film above 60 km/h, so a new tyre takes [`thin_film`] alone), and a
/// worn tread keeps its partial hydroplaning against new: [`wet_loss`]'s fit is to worn over new friction. `v`
/// is the speed over the road (the contact point's), the speed the patch meets the film at, rolling or locked:
/// Reimpell's curves are against travel speed, and the sliding speed at the peak (1-3 m/s) does not grow with it.
/// 1 on a dry surface.
pub fn wet_speed_factor(w: f64, v: f64, d: f64, loss: f64) -> f64 {
    if w <= 0.0 {
        return 1.0;
    }
    thin_film(w, v, loss) * wet_loss(w, v, d) / wet_loss(w, v, 1.0)
}

/// The thin-film loss of Reimpell & Sponagel 1986 per m/s over 60 km/h against the film, mm (the curves
/// [`THIN_FILM_LOSS`] is read from; the 1 mm curve's 100 and 140 km/h points 0.0095 and 0.0099): the speed loss grows
/// with the water the patch must squeeze out. Held past 1 mm, where [`partial_lift`] takes over.
const THIN_FILM_BY_FILM: [(f64, f64); 5] = [(0.0, 0.0), (0.2, 0.0014), (0.5, 0.0058), (0.7, 0.0074), (1.0, 0.0097)];

/// [`THIN_FILM_BY_FILM`] at the film `h`, m, over its value at the game's film [`FILM_MAX`].
fn thin_film_share(h: f64) -> f64 {
    let mm = (h * 1e3).clamp(0.0, 1.0);
    let k = THIN_FILM_BY_FILM.windows(2).position(|p| mm <= p[1].0).unwrap_or(THIN_FILM_BY_FILM.len() - 2);
    let (a, b) = (THIN_FILM_BY_FILM[k], THIN_FILM_BY_FILM[k + 1]);
    (a.1 + (b.1 - a.1) * (mm - a.0) / (b.0 - a.0)) / THIN_FILM_BY_FILM[3].1
}

/// [`wet_speed_factor`] with water `h` deep above the texture's tops, m (the water map's, `notes/water.md`), on top of
/// the film the wet calibration counts (W times [`FILM_MAX`]: the map holds what the road gathers beyond a wet road's
/// film, near nothing where it drains). Equal to [`wet_speed_factor`] where `h` is 0, so the calibrations hold on most
/// of a road; on more water the thin film loses as Reimpell's curves do against the film ([`THIN_FILM_BY_FILM`], the
/// wetness raised to the film's share and never lowered) and the tread lifts on the whole film ([`partial_lift`]):
/// less grip at speed in streams and puddles, at most 1 and never below [`WET_KEPT`]. Deep water is [`partial_lift`]'s
/// fit carried past its 0.2-1.5 mm films: a new tyre keeps 0.88 / 0.69 at 100 km/h in 10 / 20 mm, one worn to 1.6 mm
/// 0.34 at 80 km/h in 10 mm.
pub fn wet_speed_factor_at(w: f64, v: f64, d: f64, loss: f64, h: f64) -> f64 {
    let h = h.max(0.0);
    if w <= 0.0 && h <= 0.0 {
        return 1.0;
    }
    let film = w.max(0.0) * FILM_MAX + h;
    let thin = thin_film(w.max(thin_film_share(film)), v, loss);
    (thin * partial_lift(v, d * TREAD_NEW, ROAD_TEXTURE, film) / wet_loss(w, v, 1.0)).clamp(WET_KEPT, 1.0)
}

/// Water's density, kg/m^3 (textbook: fresh water).
const WATER_DENSITY: f64 = 1000.0;
/// The displacement drag coefficient of a tyre in standing water on its frontal area in the water, below its
/// hydroplaning speed (0.75: EASA NPA 14/2004, AMC 25.1591 7.1.2, aircraft tyres). Car tyres at 70 km/h measure 1.2 to
/// 2.2 in 0.2 to 2 mm of water, 1.3 in 5 mm and 0.9 in 9 mm (`vti-carlson-2021-rr-water-snow`).
pub const DISPLACEMENT_DRAG: f64 = 0.75;
/// The depths over which standing water starts to drag, m, whole from the second. A guess: a car tyre 14 cm wide pays
/// 6 N at 0.2 mm, 16 at 0.5 and 34 at 1 mm at 70 km/h (Gengenbach 1967, in `vti-carlson-2021-rr-water-snow`), so films
/// this thin drag already.
pub const DRAG_FROM: [f64; 2] = [0.5e-3, 1.5e-3];

/// The drag of standing water `h` deep (above the texture's tops, m) on a tyre `width` wide, m, rolling at `speed`,
/// m/s: 1/2 rho C_D b h v^2, faded in over [`DRAG_FROM`]. N, never negative. It is most at the hydroplaning speed
/// ([`V_TOTAL`]) and falls as 1/v past it, where the tyre rides up on the water and pushes less of it (a peak near that
/// speed in NASA TN D-2056 figs. 16-17; C_D as 1/v^3 past it, NLR-TP-2001-204, by its flight tests; AMC 25.1591 has 0.58
/// of it at 1.2 times the speed, as this). At 20 mm and 0.2 m 0.94 kN at 90 km/h, 0.59 at 144.
pub fn water_drag(h: f64, width: f64, speed: f64) -> f64 {
    if h <= DRAG_FROM[0] || width <= 0.0 {
        return 0.0;
    }
    let t = ((h - DRAG_FROM[0]) / (DRAG_FROM[1] - DRAG_FROM[0])).clamp(0.0, 1.0);
    let fade = t * t * (3.0 - 2.0 * t);
    let planing = (V_TOTAL / speed.max(V_TOTAL)).powi(3);
    0.5 * WATER_DENSITY * DISPLACEMENT_DRAG * planing * width * h * fade * speed * speed
}

/// The wetness of NGP's damp tarmac (`WaterFactor` 0.25), where [`DAMP_LOSS`] is whole.
pub const DAMP_W: f64 = 0.25;
/// The friction lost at damp ([`DAMP_W`]) on top of NGP's damp surface values, so that the brush's damp peak is 0.82
/// of dry (0.909 with NGP's values alone: μ 0.925 of dry through the tyre's wet slope, lab braked peak at 4 kN,
/// 50 km/h) and 1.04 of wet; wet (W 1) keeps NGP's 0.79. A user decision on this evidence: the loss from
/// dry comes with the first water in the texture, rubber sealing the water pools (Persson et al., Nature Materials 3,
/// 2004: wet 0.70-0.80 of dry at low speed); the thinnest water that wets a road grips like twice as much (SWOV
/// R-73-08, 0.3 against 0.6 mm sprayed: peak 0.995, lateral 1.00 at 50 km/h), as on the drums (0.2 against 0.7 mm at
/// 60 km/h: 1.055 Liedl & Köhler, 1.00 braking and 1.01 lateral Williams & Evans, ASTM STP 793); so damp is 1.00-1.06
/// of wet at ≤ 60 km/h and 0.79-0.84 of dry, inside Bachmann's 0.70-0.85 (diss. TU Darmstadt 1998, via FAT 299 and
/// Klempau 2004). A locked wheel loses too little by damp: a full wet's holds 1.12 and 1.17 of its wet force at 50 and
/// 100 km/h, SWOV's tyres about 1.01 and 1.03. Tried and left: 90 % of the dry-to-wet loss reached by damp puts braking
/// inside the 1.00-1.06, but takes the dry tyre's damp braking from 0.81 of dry to 0.76.
pub const DAMP_LOSS: f64 = 0.098;

/// Shared hard-surface loss at the contact's blended wetness. The catalogue
/// interpolates each tyre's grip separately, so a peak need not follow this tent.
pub fn damp_level(w: f64) -> f64 {
    1.0 - DAMP_LOSS * damp_weight(w)
}

/// The damp tent: 1 at [`DAMP_W`], 0 dry and wet, linear in W between.
pub fn damp_weight(w: f64) -> f64 {
    (w / DAMP_W).min((1.0 - w) / (1.0 - DAMP_W)).clamp(0.0, 1.0)
}

/// NGP's tarmac surface class (a material's `+0x148`).
pub const TARMAC_CLASS: u32 = 2;

/// How much of its friction a tyre has at `over` times its reference load, for the peak force's load exponent `n`:
/// `over^(n-1)` from the reference load up, and below it straight on along the slope there. The power alone runs away
/// as a wheel gets light (1.20 of the 4 kN level at 1 kN and 1.31 at 0.5 across); four published road sets, linear in
/// load, give 1.06-1.14 and 1.06-1.17 (`tno-205-60r15`, `continental-225-50r18`, `mf61-example`, `mf52-example`), this
/// 1.10 and 1.11.
pub fn load_factor(over: f64, n: f64) -> f64 {
    if over < 1.0 {
        1.0 + (1.0 - n) * (1.0 - over)
    } else {
        libm::pow(over, n - 1.0)
    }
}

/// Friction magnitude of one axis at sliding speed `vs`: mu_k + (mu_s - mu_k)
/// times the axis's `static_share`, at the sliding speed ([`friction_at`]), times the load sensitivity
/// ([`load_factor`] of `N_MU_Y` or `N_MU_X`), the tread's factor `temp_grip`, the damp level ([`damp_level`]) and the
/// `wet` loss; the wetness `w` lowers mu_k by its loss at the sliding speed and the wheel's `locked` share
/// ([`wet_coulomb_loss`]). mu_s sets the adhesion ceiling and mu_k the sliding floor.
#[allow(clippy::too_many_arguments)]
pub fn mu_axis(
    mu_s: f64,
    mu_k: f64,
    vs: f64,
    static_share: f64,
    locked: f64,
    fz: f64,
    n: f64,
    temp_grip: f64,
    w: f64,
    wet: f64,
    cal: &Calibration,
) -> f64 {
    let sliding = mu_k * (1.0 - wet_coulomb_loss(vs, locked) * w);
    let base = friction_at(mu_s, sliding, static_share, vs);
    base * load_factor(fz / cal.fz0, n) * temp_grip * damp_level(w) * wet
}

/// What one steady-state evaluation reads.
#[derive(Clone, Copy, Debug)]
pub struct EvalInput {
    /// Normal load, N.
    pub fz: f64,
    /// Contact half-length a, m (half of NGP's patch length vs Fz).
    pub half_length: f64,
    /// Contact-point velocities, m/s (NGP sign: forward motion is negative
    /// longitudinal).
    pub vx: f64,
    pub vy: f64,
    /// Wheel spin, rad/s, and effective radius, m.
    pub spin: f64,
    pub radius: f64,
    /// The groove depth left to drain water with, 1 new ([`wet_speed_factor`]).
    pub groove_remaining: f64,
    /// The factor on the slip stiffnesses on a hard surface of low friction ([`low_mu_stiffness_factor`]), 1 on soil.
    pub low_mu: f64,
    /// Surface wetness 0..1 (NGP WaterFactor).
    pub wetness: f64,
    /// The water standing above the road texture's tops, m, where the world's water map knows it (`rerbr_water`,
    /// [`wet_speed_factor_at`]); `None` takes the wetness's uniform film (W times [`FILM_MAX`]).
    pub water_depth: Option<f64>,
    /// The tread's factor on the friction, by its temperature and its wear ([`crate::tread`]).
    pub temp_grip: f64,
}

/// What one steady-state evaluation gives: forces opposing sliding in NGP's
/// sign convention, the aligning moment, and intermediates.
#[derive(Clone, Copy, Debug)]
pub struct EvalOutput {
    /// Longitudinal / lateral force, N (oppose the sliding velocity).
    pub fx: f64,
    pub fy: f64,
    /// Aligning moment, N m.
    pub mz: f64,
    /// Pneumatic trail -Mz/Fy, m (0 when Fy is 0).
    pub trail: f64,
    /// Combined-slip magnitude psi, the directional friction mu, and the
    /// theoretical slips.
    pub psi: f64,
    pub mu: f64,
    pub sx: f64,
    pub sy: f64,
    /// The secant slip stiffnesses -F_i/s_i, N per unit theoretical slip (the slip stiffnesses at zero slip, falling
    /// as the patch slides).
    pub kx: f64,
    pub ky: f64,
}

/// Steady-state brush evaluation: Pacejka's theoretical brush model with
/// combined slip (Tire and Vehicle Dynamics, 3rd ed., ch. 3), with the
/// anisotropic stiffnesses split as Svendenius does (Tire Modeling and
/// Friction Estimation, PhD, Lund 2007, ch. 4: eqs. 4.14, 4.17, 4.18-4.20 and
/// 4.26-4.28). theta_i = C_i/(3 mu Fz) with the directional mu below, psi =
/// sqrt((theta_x sx)^2 + (theta_y sy)^2); the adhering part of the patch
/// gives F_a,i = -C_i s_i (1 - psi)^2, along the stiffness-weighted slip, the
/// sliding part F_s = mu Fz psi^2 (3 - 2 psi) against the sliding velocity
/// (the direction of (sx, sy), on hard ground of the tread's own slip,
/// [`belt_turn`]); from psi = 1 the patch slides whole, mu Fz.
/// For pure slip the sum is Pacejka's mu Fz (3 psi - 3 psi^2 + psi^3). The
/// friction ellipse gives the directional mu along the sliding velocity e,
/// mu_dir = 1/sqrt((ex/mu_x)^2 + (ey/mu_y)^2) (Svendenius's collinear slide
/// force, eqs. 4.19-4.20). Aligning moment M'_z (eqs. 4.33-4.35; the
/// deformation torque M''_z is left out): Mz = mu Fz a (1 - psi)^2 (theta_y sy
/// (1 - 4 psi) + 3 psi^2 sy/|s|) for psi < 1, else 0; for pure side slip mu Fz
/// a theta_y sy (1 - psi)^3, and the trail -Mz/Fy tends to a/3 at small slip. [`eval_slip`]
/// takes [`affine_trail`] in its place (the patch's M'_z stays loose-v1's).
pub fn eval(x: &EvalInput, cal: &Calibration) -> EvalOutput {
    let (vsx, vsy, vr) = slip_velocities(x);
    eval_slip(x, vsx / vr, vsy / vr, vr, cal)
}

/// The slip velocities `Vsx = Vx + wR` (NGP `slip.rs` long_slip_velocity
/// sign) and `Vsy = Vy`, and the rolling speed `Vr = |wR|`, at least `V_MIN`.
pub fn slip_velocities(x: &EvalInput) -> (f64, f64, f64) {
    (x.vx + x.spin * x.radius, x.vy, (x.spin * x.radius).abs().max(V_MIN))
}

/// [`eval`] at the theoretical slips `sx`, `sy` and the rolling speed `vr`:
/// the sliding speed is `vr |s|`, the friction's [`friction_sliding_speed`] of it.
pub fn eval_slip(x: &EvalInput, sx: f64, sy: f64, vr: f64, cal: &Calibration) -> EvalOutput {
    let cy = stiffness_at(x.fz, x.low_mu, cal.cy0, M_CY, cal);
    let cx = stiffness_at(x.fz, x.low_mu, cal.cx0, M_CX, cal);
    let s_abs = (sx * sx + sy * sy).sqrt();
    let sliding = vr * s_abs;
    let vs = friction_sliding_speed(sliding, vr);
    let v = (x.vx * x.vx + x.vy * x.vy).sqrt();
    let locked = (1.0 - (x.spin * x.radius).abs() / v.max(V_MIN)).clamp(0.0, 1.0);
    let wet = match x.water_depth {
        None => wet_speed_factor(x.wetness, v, x.groove_remaining, cal.thin_film_loss),
        Some(h) => wet_speed_factor_at(x.wetness, v, x.groove_remaining, cal.thin_film_loss, h),
    };
    let mu_x = mu_axis(
        cal.mu_xs,
        cal.mu_xk,
        vs,
        longitudinal_static_share(vs),
        locked,
        x.fz,
        N_MU_X,
        x.temp_grip,
        x.wetness,
        wet,
        cal,
    );
    let mu_y = mu_axis(
        cal.mu_ys,
        cal.mu_yk,
        vs,
        lateral_static_share(sliding, v, x.wetness, cal),
        locked,
        x.fz,
        N_MU_Y,
        x.temp_grip,
        x.wetness,
        wet,
        cal,
    );
    affine_trail(patch_on_belt(x.fz, x.half_length, cx, cy, mu_x, mu_y, sx, sy, belt_turn(cx, cy)), x.half_length)
}

/// The share of the slip angle a belt takes off the tread at small slip, from the tyre's slip stiffnesses: 1 - Cy/Cx. The
/// tread itself is as stiff across as along, and the whole ratio of the two is the carcass's, which yields sideways to
/// the slip and not along it (Pacejka, Tyre and Vehicle Dynamics, 2nd ed., ch. 3.3, the TreadSim program's brush, one
/// c_p both ways; Svendenius, PhD, Lund 2007, ch. 4.3, c_py = c_px "a realistic assumption"). None where the tyre is
/// stiffer across (a light load). Against sixteen measured tyres: the library's `hunt-2027-01/combined-slip`.
pub fn belt_turn(cx: f64, cy: f64) -> f64 {
    (1.0 - cy / cx).max(0.0)
}

/// The aligning moment on a hard surface with the affine trail Hsu & Gerdes take (Y.-H. J. Hsu, PhD Stanford 2009,
/// eq. 2.13; Hsu, Laws & Gerdes, IEEE TCST 18:4, 2010): a/3 at zero slip, falling linearly to 0 where the patch
/// slides whole, t = a/3 (1 - psi) with psi the combined slip [`patch`] solves, and Mz = -t Fy. They found the
/// parabolic-pressure brush's trail (the patch's M'_z, t = a/3 (1 - psi)^3 / (1 - psi + psi^2/3)) "less accurate in
/// practice than the accompanying force model" and validated the affine one against their test car's steering
/// torque up to the limit on pavement and gravel. Same t0 and the same zero at full sliding; in between the trail
/// falls less, so Mz peaks at psi 0.37 instead of 0.25 and higher, 0.158 μ Fz a instead of 27/256 (the Magic Formula
/// sets: 0.19-0.26). Loose surfaces keep the patch's M'_z.
pub fn affine_trail(out: EvalOutput, half_length: f64) -> EvalOutput {
    let trail = if out.psi < 1.0 { half_length / 3.0 * (1.0 - out.psi) } else { 0.0 };
    EvalOutput { mz: -trail * out.fy, trail, ..out }
}

/// The brush's patch (see [`eval`]) at the load `fz`, half length `half_length`, slip stiffnesses `cx`, `cy`, axis
/// frictions `mu_x`, `mu_y` and theoretical slips `sx`, `sy`: the combined slip of the adhering and sliding parts, the
/// aligning moment and the secant stiffnesses. [`crate::loose`] takes it with its own frictions.
#[allow(clippy::too_many_arguments)]
pub fn patch(fz: f64, half_length: f64, cx: f64, cy: f64, mu_x: f64, mu_y: f64, sx: f64, sy: f64) -> EvalOutput {
    patch_on_belt(fz, half_length, cx, cy, mu_x, mu_y, sx, sy, 0.0)
}

/// [`patch`] on a belt that the aligning moment turns with the slip angle, which takes the share `turn` of the angle off
/// the tread at small slip ([`belt_turn`]). The tread slides along its own slip, not along the wheel's, so the sliding
/// part of a braked or driven tyre points more along the wheel. The moment is the side force, 1 - psi + psi^2/3 of Cy
/// sy, times the trail, 1 - psi of its first ([`affine_trail`]); taken as (1 - psi)^2 (ours: 0.25 for 0.29 at psi 0.5, and
/// smooth where the patch lets go), so what is left of sy to the tread is 1 - turn (1 - psi)^2: whole from psi = 1, where the
/// patch slides along the wheel's slip and carries no moment. The friction is the ellipse's along the sliding. Pure side
/// slip and pure braking are as without the belt, and a locked wheel too. It rests on published combined runs, side force
/// kept at a quarter to 0.7 of the braking or driving peak, each tyre predicted from its own pure curves: nine it was chosen on
/// (`.tir` sets of road, truck and race tyres, the road tyres of SAE 2020-01-0896 and 2006-01-0559 and of Pacejka's Fig. 4.28) miss
/// by 0.049 rms where the wheel's slip gives 0.059, seven others by 0.098 against 0.111; 12 of the 16 come nearer. That the belt is
/// the cause is a model: a numerical brush on a belt that turns and bends lies between the two. Left out is the braking force's
/// own moment on a patch moved sideways, on whose sign the tyres do not agree.
#[allow(clippy::too_many_arguments)]
fn patch_on_belt(
    fz: f64,
    half_length: f64,
    cx: f64,
    cy: f64,
    mu_x: f64,
    mu_y: f64,
    sx: f64,
    sy: f64,
    turn: f64,
) -> EvalOutput {
    let s_abs = (sx * sx + sy * sy).sqrt();
    // Friction ellipse along a slip of the size `s`.
    let along = |sx: f64, sy: f64, s: f64| {
        let (ex, ey) = (sx / s / mu_x, sy / s / mu_y);
        1.0 / (ex * ex + ey * ey).sqrt()
    };
    let mu = if s_abs > 0.0 { along(sx, sy, s_abs) } else { mu_y };
    let theta_x = cx / (3.0 * mu * fz);
    let theta_y = cy / (3.0 * mu * fz);
    let (px, py) = (theta_x * sx, theta_y * sy);
    let psi = (px * px + py * py).sqrt();
    // Adhesion along the stiffness-weighted slip, C_i s_i (1 - psi)^2; sliding along the tread's own slip (sx, own sy),
    // mu Fz psi^2 (3 - 2 psi); both 0 and mu Fz from psi = 1.
    let adhesion = if psi < 1.0 { (1.0 - psi) * (1.0 - psi) } else { 0.0 };
    let slid = if psi < 1.0 { psi * psi * (3.0 - 2.0 * psi) } else { 1.0 };
    let own = 1.0 - turn * adhesion;
    let s_own = (sx * sx + own * sy * own * sy).sqrt();
    let per_s = if s_own > 0.0 { along(sx, own * sy, s_own) * fz * slid / s_own } else { 0.0 };
    // The secant slip stiffnesses -F_i/s_i: C_i at zero slip.
    let kx = cx * adhesion + per_s;
    let ky = cy * adhesion + per_s * own;
    let (fx, fy) = (-kx * sx, -ky * sy);
    // Aligning moment of each part (Svendenius eqs. 4.33-4.35, M'_z only): adhesion mu Fz a theta_y sy (1 - psi)^2
    // (1 - 4 psi), sliding 3 mu Fz a psi^2 (1 - psi)^2 times its lateral share sy/|s|.
    let mz = if psi < 1.0 && s_abs > 0.0 {
        mu * fz * half_length * adhesion * (theta_y * sy * (1.0 - 4.0 * psi) + 3.0 * psi * psi * sy / s_abs)
    } else {
        0.0
    };
    let trail = if fy != 0.0 { -mz / fy } else { 0.0 };
    EvalOutput { fx, fy, mz, trail, psi, mu, sx, sy, kx, ky }
}

/// Two tyres' steady outputs at one slip side by side, the share `w` of the load on `b`.
pub fn side_by_side(a: &EvalOutput, b: &EvalOutput, w: f64) -> EvalOutput {
    let mix = |x: f64, y: f64| x + (y - x) * w;
    let (fy, mz) = (mix(a.fy, b.fy), mix(a.mz, b.mz));
    EvalOutput {
        fx: mix(a.fx, b.fx),
        fy,
        mz,
        trail: if fy != 0.0 { -mz / fy } else { 0.0 },
        psi: mix(a.psi, b.psi),
        mu: mix(a.mu, b.mu),
        sx: a.sx,
        sy: a.sy,
        kx: mix(a.kx, b.kx),
        ky: mix(a.ky, b.ky),
    }
}

/// Carcass damping against the deflection's rate, N/(m/s), longitudinal and lateral: Rill's passenger-tyre values,
/// d_x 500 and 1500 N/(m/s) with c_x 160 and 180 kN/m, d_y 250 and 600 N/(m/s) with c_y 180 and 160 kN/m (Vehicle
/// Dynamics, lecture notes, Hochschule Regensburg 2009, Figs. 4.3, 4.4, 3.45; Wheel Dynamics, DINAME 2007); the
/// means of each pair (ours: no rally tyre's are published).
pub const DAMPING_X: f64 = 1000.0;
pub const DAMPING_Y: f64 = 425.0;
/// Longitudinal carcass stiffness at the calibration pressure, N/m: 450 kN/m (ours; no race or rally carcass data is
/// open, range 350-550). Published c_x at 4 kN: MF-Swift overall stiffness with sigma = K/c (Besselink, Schmeitz &
/// Pacejka, VSD 48 S1, 2010, eqs. 17-20), TNO 205/60R15 382, MF 6.1 255/55R20 358 (MFeval.jl's example; MFeval
/// 4.0's 399), IIT Madras 245/60R16 288 kN/m; measured, TU/e Flatplank 225/50R17 214-234 kN/m (op het Veld 2008,
/// Table 4.2), P245/70R15 static 163-188 kN/m (NHTSA "The Pneumatic Tire", Table 9.1). c_x/c_y is 1.3-2.75 in every
/// set. c_x rises only 5-9 % from 4 to 6 kN, so it is held constant and sigma_x = Cx/c_x grows with the load: about
/// 0.2 m at 4 kN. It replaces MF 6.1's sigma_x/R0 (1.44 at Fz0), which halved c_x: that ratio goes with the set's
/// Kx of 222 kN at Fz0 (Kx/Fz 32.9 at 6.75 kN), more than twice ours at 4 kN.
pub const CARCASS_X: f64 = 450_000.0;

/// The transient state: the carcass deflections along the slips, m (Rill's x_e, y_e). The force they hold is
/// c u + d u' per axis.
#[derive(Clone, Copy, Debug, Default)]
pub struct TransState {
    pub ux: f64,
    pub uy: f64,
}

/// The brush curve's chord from the force the carcass holds (its share along the steady one) to the steady one, over the
/// steady force's secant. The curve is g = psi (3 - 3 psi + psi^2) of the friction at the combined slip psi, 1 from the full
/// slide on; a small step's chord is its slope, the first one's from no force its secant.
fn chord_over_secant(st: &TransState, steady: &EvalOutput, steady_force: f64, k_x: f64, k_y: f64, limit: f64) -> f64 {
    let over_psi = |psi: f64| if psi < 1.0 { 3.0 - 3.0 * psi + psi * psi } else { 1.0 / psi };
    let (psi, g) = (steady.psi, steady.psi * over_psi(steady.psi));
    let held = if steady_force > 0.0 {
        -(k_x * st.ux * steady.fx + k_y * st.uy * steady.fy) / steady_force * g / steady_force
    } else {
        libm::hypot(k_x * st.ux, k_y * st.uy) / limit
    };
    let held = held.clamp(-1.0, 1.0);
    let from = (1.0 - libm::cbrt(1.0 - held.abs())).copysign(held);
    let slope = if (psi - from).abs() > 1e-6 {
        (g - held) / (psi - from)
    } else {
        3.0 * (1.0 - psi.min(1.0)) * (1.0 - psi.min(1.0))
    };
    (slope / over_psi(psi)).max(0.0)
}

/// One step of first-order tyre dynamics (Rill, Vehicle Dynamics 2009, section 3.4.2, eqs. 3.164-3.172): per axis
/// the force is F_D = c u + d u', with the deflection u following (v d + k) u' = f v s - v c u, where s is the
/// theoretical slip of the steady brush `steady`, made with the rolling speed floored at [`V_MIN`] (v_N, Rill's
/// modified slip), f = F_S/s its secant (`kx`, `ky`), k how the steady force changes with the slip on the way there
/// ([`chord_over_secant`]; Rill's derivative in eqs. 3.158-3.159, for which he then takes f), c the carcass stiffness
/// (`k_x`, `k_y`), d the damping ([`DAMPING_X`], [`DAMPING_Y`]) and v the rolling speed `vr` itself (Rill's eqs.
/// 4.20-4.21: the transport speed restored, so a locked wheel's deflection follows the sliding, u' = -v_s, and at
/// standstill it holds, u' = 0). The force then lags the slip by k/c of the way rolled at any speed (the damping slows
/// the deflection and leads the force by as much): the stretched string's C/c at small slip, and as much less at a
/// greater one as the curve is flatter, as Higuchi measured (205/60R15, Pacejka 2nd ed., Figs. 7.7 and 7.8: 0.62 m at
/// 0.5°, 0.12 m at 3°, 4 kN) and the bristles on this carcass give (tests/validation_bristles.rs). Their own 0.03 to 0.05 m
/// is left out. The linear decay is integrated with its exact exponential over `dt` (stable for any length), and the
/// combined force is limited to the steady friction mu Fz (`limit`), the deflections with it, as Rill limits them
/// (eq. 4.22: "supplemented by appropriate if statements"). Gives the longitudinal and lateral forces in NGP's signs
/// (they oppose the sliding).
pub fn step_dynamic(
    st: &mut TransState,
    steady: &EvalOutput,
    vr: f64,
    k_x: f64,
    k_y: f64,
    limit: f64,
    dt: f64,
) -> (f64, f64) {
    let vr = vr.abs();
    let vn = vr.max(V_MIN);
    let steady_force = libm::hypot(steady.fx, steady.fy);
    let chord = chord_over_secant(st, steady, steady_force, k_x, k_y, limit);
    let slip = libm::hypot(steady.sx, steady.sy);
    let axis = |u: &mut f64, f: f64, s: f64, c: f64, d: f64| {
        // The chord along the slip; across it the force only turns, by the secant.
        let along = if slip > 0.0 { (s / slip) * (s / slip) } else { 1.0 };
        let k = f * (1.0 - along * (1.0 - chord));
        // u' = drive - rate u, with drive = (f v + k (v_N - v)) s / (v d + k).
        let den = vr * d + k;
        let (rate, drive) = if den > 0.0 { (vr * c / den, (f * vr + k * (vn - vr)) * s / den) } else { (0.0, 0.0) };
        let x = rate * dt;
        // The exact solution over dt: u e^-x + drive (1 - e^-x)/rate, the last term tending to drive dt as rate -> 0.
        let held = if x > 1e-12 { -libm::expm1(-x) / rate } else { dt };
        let next = *u * libm::exp(-x) + drive * held;
        let force = c * next + d * (drive - rate * next);
        *u = next;
        -force
    };
    let fx = axis(&mut st.ux, steady.kx, steady.sx, k_x, DAMPING_X);
    let fy = axis(&mut st.uy, steady.ky, steady.sy, k_y, DAMPING_Y);
    let elastic = libm::hypot(k_x * st.ux, k_y * st.uy);
    if elastic > limit && steady_force > 0.0 {
        // Sliding at the limit: the carcass holds the steady force's direction (the friction's, against the sliding
        // velocity). Scaling the deflections alone would keep the direction their integration took, weighted by the
        // carcass stiffnesses: a locked wheel's (v = 0, u' the sliding velocity) would point along c_x v_sx, c_y v_sy.
        let r = limit / steady_force;
        st.ux = -steady.fx * r / k_x;
        st.uy = -steady.fy * r / k_y;
        return (steady.fx * r, steady.fy * r);
    }
    if elastic > limit && elastic > 0.0 {
        st.ux *= limit / elastic;
        st.uy *= limit / elastic;
    }
    let f = libm::hypot(fx, fy);
    if f > limit && f > 0.0 {
        (fx * limit / f, fy * limit / f)
    } else {
        (fx, fy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic calibration with round numbers (not NGP's values).
    fn synth_cal() -> Calibration {
        Calibration {
            fz0: 4000.0,
            cy0: 80000.0,
            cx0: 60000.0,
            mu_ys: 1.3,
            mu_yk: 1.0,
            mu_xs: 1.3,
            mu_xk: 1.0,
            slide_slip: [0.2, 0.5],
            thin_film_loss: THIN_FILM_LOSS,
        }
    }

    fn synth_input() -> EvalInput {
        EvalInput {
            fz: 4000.0,
            half_length: 0.07,
            vx: -15.0,
            vy: 0.0,
            spin: 15.0 / 0.3,
            radius: 0.3,
            groove_remaining: 1.0,
            low_mu: 1.0,
            wetness: 0.0,
            water_depth: None,
            temp_grip: 1.0,
        }
    }

    #[test]
    fn the_stiffness_falls_below_the_knee_only() {
        for mu in [0.0, -1.0, LOW_MU_KNEE, 0.68, 1.105, 1.3] {
            assert_eq!(low_mu_stiffness_factor(mu), 1.0, "{mu}");
        }
        // Between Svendenius's tyres on ice (mu 0.078): winter 0.23, summer 0.09 of asphalt's.
        let ice = low_mu_stiffness_factor(0.078);
        assert!(ice > 0.09 && ice < 0.23, "{ice}");
        assert!((low_mu_stiffness_factor(0.275) - 0.5).abs() < 1e-12);
        assert!(low_mu_stiffness_factor(0.5) < 1.0 && low_mu_stiffness_factor(0.5) > low_mu_stiffness_factor(0.1));
    }

    #[test]
    fn a_light_wheel_grips_as_the_published_road_sets_and_a_loaded_one_by_the_power() {
        let over_4_kn = |fz: f64| load_factor(fz / 4000.0, N_MU_Y);
        assert!((1.06..=1.14).contains(&over_4_kn(1000.0)), "{}", over_4_kn(1000.0));
        assert!((1.06..=1.17).contains(&over_4_kn(500.0)), "{}", over_4_kn(500.0));
        assert_eq!(over_4_kn(8000.0), 2f64.powf(N_MU_Y - 1.0));
        // No kink where the two meet.
        let slope = |fz: f64| over_4_kn(fz + 1.0) - over_4_kn(fz);
        assert!((slope(3999.0) - slope(4000.0)).abs() < 1e-7);
    }

    #[test]
    fn zero_slip_gives_zero_force_and_moment() {
        let cal = synth_cal();
        let o = eval(&synth_input(), &cal);
        assert!(o.fx.abs() < 1e-9, "fx {}", o.fx);
        assert!(o.fy.abs() < 1e-9, "fy {}", o.fy);
        assert_eq!(o.mz, 0.0);
        assert_eq!(o.psi, 0.0);
    }

    #[test]
    fn small_slip_slope_equals_stiffness() {
        let cal = synth_cal();
        // Lateral: tiny slip angle, slope d|Fy|/dsy -> cy0.
        let mut x = synth_input();
        x.vy = 15.0 * 1e-7;
        x.vx = -(15.0f64 * 15.0f64 - x.vy * x.vy).sqrt();
        x.spin = -x.vx / x.radius;
        let o = eval(&x, &cal);
        let slope = o.fy.abs() / o.sy.abs();
        assert!((slope / cal.cy0 - 1.0).abs() < 1e-6, "slope {slope} cy0 {}", cal.cy0);
        // Longitudinal: tiny kappa, slope d|Fx|/dsx -> cx0.
        let mut x = synth_input();
        let kappa = 1e-7;
        x.spin = (1.0 + kappa) * 15.0 / x.radius;
        let o = eval(&x, &cal);
        let slope = o.fx.abs() / o.sx.abs();
        assert!((slope / cal.cx0 - 1.0).abs() < 1e-6, "slope {slope} cx0 {}", cal.cx0);
    }

    #[test]
    fn above_the_shape_speed_a_rolling_tyre_keeps_its_slip_curve_and_a_locked_one_its_sliding_speed() {
        let cal = synth_cal();
        let mu_y = |v: f64, deg: f64| {
            let a = deg.to_radians();
            let mut x = synth_input();
            (x.vy, x.vx) = (v * a.sin(), -v * a.cos());
            x.spin = -x.vx / x.radius;
            -eval(&x, &cal).fy / x.fz
        };
        // Free rolling at 20° and 25 / 35 m/s (rolling speed over V_SHAPE): the same force.
        assert!((mu_y(25.0, 20.0) / mu_y(35.0, 20.0) - 1.0).abs() < 1e-9);
        // Locked (no spin, the rolling speed floored at V_MIN): the sliding speed is the patch's.
        assert_eq!(friction_sliding_speed(27.8, V_MIN), 27.8);
        assert_eq!(friction_sliding_speed(10.0, 33.4), 10.0 * V_SHAPE / 33.4);
    }

    #[test]
    fn full_sliding_gives_mu_fz_along_slip() {
        let cal = synth_cal();
        // Near-90 deg slip: saturated, force opposes sliding at mu(Vs) Fz.
        let mut x = synth_input();
        let alpha = 80.0f64.to_radians();
        x.vy = 15.0 * alpha.sin();
        x.vx = -15.0 * alpha.cos();
        x.spin = -x.vx / x.radius;
        let o = eval(&x, &cal);
        assert!(o.psi > 1.0, "psi {}", o.psi);
        let f = (o.fx * o.fx + o.fy * o.fy).sqrt();
        let vs = (x.vy * x.vy + (x.vx + x.spin * x.radius).powi(2)).sqrt();
        let mu = friction_at(cal.mu_ys, cal.mu_yk, lateral_static_share(vs, 15.0, 0.0, &cal), vs);
        assert!((f / (mu * x.fz) - 1.0).abs() < 1e-9, "f {f} mu Fz {}", mu * x.fz);
        // Direction: opposes the sliding velocity.
        assert!(o.fy < 0.0 && o.fx <= 0.0, "fx {} fy {}", o.fx, o.fy);
        // Locked straight (no spin, no side slip): the longitudinal axis keeps the whole fall.
        let mut x = synth_input();
        x.spin = 0.0;
        let o = eval(&x, &cal);
        let mu = friction_at(cal.mu_xs, cal.mu_xk, longitudinal_static_share(15.0), 15.0);
        assert!((o.fx.abs() / (mu * x.fz) - 1.0).abs() < 1e-9, "fx {} mu Fz {}", o.fx, mu * x.fz);
    }

    #[test]
    fn combined_slip_slides_along_the_sliding_velocity() {
        // Cx = 1.4 Cy (KX_OVER_KY): at 4 deg with 25 % slip the patch slides whole, so the force opposes the
        // sliding velocity and the side share is its sy/|s|, not the stiffness-weighted slip's (1/1.4 of it).
        let cal = Calibration { cx0: KX_OVER_KY * 80000.0, ..synth_cal() };
        let alpha = 4f64.to_radians();
        let (vlat, vlong) = (15.0 * alpha.sin(), -15.0 * alpha.cos());
        let mut x = synth_input();
        (x.vy, x.vx, x.spin) = (vlat, vlong, 1.25 * -vlong / x.radius);
        let o = eval(&x, &cal);
        assert!(o.psi > 1.0, "psi {}", o.psi);
        let share = -o.fy / (o.fx * o.fx + o.fy * o.fy).sqrt();
        let slide = o.sy / (o.sx * o.sx + o.sy * o.sy).sqrt();
        assert!((share / slide - 1.0).abs() < 1e-12, "share {share} sliding {slide}");
        // Partly sliding (1 deg, 1 % slip): between the stiffness-weighted and the sliding direction.
        let alpha = 1f64.to_radians();
        let (vlat, vlong) = (15.0 * alpha.sin(), -15.0 * alpha.cos());
        (x.vy, x.vx, x.spin) = (vlat, vlong, 1.01 * -vlong / x.radius);
        let o = eval(&x, &cal);
        assert!(o.psi > 0.0 && o.psi < 1.0, "psi {}", o.psi);
        let (along_slip, along_stiff) = (o.sy / o.sx, o.sy / (KX_OVER_KY * o.sx));
        assert!(o.fy / o.fx < along_slip && o.fy / o.fx > along_stiff, "{o:?}");
    }

    #[test]
    fn pure_slip_is_pacejkas_cubic() {
        let cal = synth_cal();
        for deg in [1.0f64, 3.0, 6.0, 12.0] {
            let alpha = deg.to_radians();
            let mut x = synth_input();
            (x.vy, x.vx) = (15.0 * alpha.sin(), -15.0 * alpha.cos());
            x.spin = -x.vx / x.radius;
            let o = eval(&x, &cal);
            let p = o.psi.min(1.0);
            let f = o.mu * x.fz * (3.0 * p - 3.0 * p * p + p * p * p);
            // The affine trail's moment; the patch's own M'_z is brush theory's.
            let mz = x.half_length / 3.0 * (1.0 - p) * f;
            assert!((-o.fy / f - 1.0).abs() < 1e-12 && o.fx.abs() < 1e-9, "{deg} {o:?} {f}");
            assert!((o.mz - mz).abs() < 1e-9, "{deg} {o:?} {mz}");
        }
    }

    /// A belt's turn that reached the pure curves would move every level the catalogue solves from them, and a sliding
    /// part turned towards the better axis could hold more than the ground does.
    #[test]
    fn a_turning_belt_changes_combined_slip_only_and_stays_on_the_ellipse() {
        let (fz, a, cx, cy, mx, my) = (5000.0, 0.07, 140e3, 80e3, 1.2, 1.35);
        let turn = belt_turn(cx, cy);
        for i in 1..60 {
            let s = f64::from(i) * 0.005;
            for (sx, sy) in [(s, 0.0), (0.0, -s), (0.02, s), (-0.05, 0.5 * s), (s, 0.1)] {
                let (rigid, belt) =
                    (patch(fz, a, cx, cy, mx, my, sx, sy), patch_on_belt(fz, a, cx, cy, mx, my, sx, sy, turn));
                let moved = (rigid.fx - belt.fx).abs() + (rigid.fy - belt.fy).abs();
                if sx == 0.0 || sy == 0.0 || rigid.psi >= 1.0 {
                    assert!(moved < 1e-9, "{sx} {sy}: {moved}");
                } else {
                    assert!((belt.fy / belt.fx).abs() < (rigid.fy / rigid.fx).abs(), "{sx} {sy}");
                }
                assert!((belt.fx / mx).hypot(belt.fy / my) < fz * (1.0 + 1e-12), "{sx} {sy}: {belt:?}");
            }
        }
    }

    #[test]
    fn affine_trail_peaks_later_and_higher_than_the_patch() {
        // Pure side slip at psi: brush theory's Mz/(mu Fz a) = psi (1 - psi)^3, peak 27/256 at 0.25; the affine
        // trail's (1 - psi)(3 psi - 3 psi^2 + psi^3)/3, peak 0.158 at 0.37.
        let (fz, a, c) = (4000.0, 0.07, 70000.0);
        let mut best = (0.0, 0.0, 0.0, 0.0);
        for i in 1..1000 {
            let sy = 3.0 * fz / c * f64::from(i) / 1000.0;
            let p = patch(fz, a, c, c, 1.0, 1.0, 0.0, sy);
            let q = affine_trail(p, a);
            if p.mz > best.0 {
                (best.0, best.1) = (p.mz, p.psi);
            }
            if q.mz > best.2 {
                (best.2, best.3) = (q.mz, q.psi);
            }
        }
        assert!((best.0 / (fz * a) - 27.0 / 256.0).abs() < 1e-4 && (best.1 - 0.25).abs() < 0.002, "{best:?}");
        assert!((best.2 / (fz * a) - 0.1577).abs() < 5e-4 && (best.3 - 0.37).abs() < 0.01, "{best:?}");
    }

    #[test]
    fn trail_tends_to_a_over_3_at_small_slip() {
        let cal = synth_cal();
        let mut x = synth_input();
        x.vy = 15.0 * (0.01f64.to_radians()).sin();
        x.vx = -(15.0f64 * 15.0f64 - x.vy * x.vy).sqrt();
        x.spin = -x.vx / x.radius;
        let o = eval(&x, &cal);
        assert!((o.trail / (x.half_length / 3.0) - 1.0).abs() < 0.005, "trail {}", o.trail);
    }

    #[test]
    fn lateral_symmetry() {
        let cal = synth_cal();
        let mut p = synth_input();
        p.vy = 2.0;
        p.spin = -p.vx / p.radius;
        let mut m = synth_input();
        m.vy = -2.0;
        m.spin = -m.vx / m.radius;
        let (op, om) = (eval(&p, &cal), eval(&m, &cal));
        assert!((op.fy + om.fy).abs() < 1e-9, "{} {}", op.fy, om.fy);
        assert!((op.mz + om.mz).abs() < 1e-9, "{} {}", op.mz, om.mz);
        assert!((op.fx - om.fx).abs() < 1e-9, "{} {}", op.fx, om.fx);
    }

    #[test]
    fn the_static_level_sets_the_ceiling_and_the_kinetic_one_the_floor() {
        // At rest the friction is the static level, whatever the kinetic one; sliding fast it is the kinetic one,
        // whatever the static one (past the Stribeck fall, under the speed decay alone).
        let cal = synth_cal();
        let slow = mu_axis(2.6, 1.0, 0.0, 1.0, 1.0, 4000.0, N_MU_Y, 1.0, 0.0, 1.0, &cal);
        assert!((slow / 2.6 - 1.0).abs() < 1e-12, "slow {slow}");
        let fast = mu_axis(1.3, 2.0, 100.0, 0.0, 1.0, 4000.0, N_MU_Y, 1.0, 0.0, 1.0, &cal);
        assert!((fast / (2.0 * libm::exp(-SPEED_DECAY * 100.0)) - 1.0).abs() < 1e-12, "fast {fast}");
    }

    /// Braked at constant speed `v` on wetness `w` to its peak and locked, as TRL's trailer does: (peak, locked)
    /// friction. No thin film's loss with speed, so a new tread takes no wet loss and the fall is the friction curve's.
    fn braked_peak_and_locked(v: f64, w: f64, cal: &Calibration) -> (f64, f64) {
        let cal = Calibration { thin_film_loss: 0.0, ..*cal };
        let x = EvalInput { vx: -v, wetness: w, ..synth_input() };
        let at = |k: f64| eval(&EvalInput { spin: (1.0 - k) * v / x.radius, ..x }, &cal).fx.abs() / x.fz;
        ((0..=200).map(|i| at(i as f64 * 0.005)).fold(0.0, f64::max), at(1.0))
    }

    #[test]
    fn the_braked_peak_holds_with_speed_and_the_locked_friction_falls_as_trl_measured() {
        // Lambourn & Wesley, TRL PPR496: a car tyre on asphalt, the peak 0.97-1.20 times its 32 km/h value at 100
        // (dry); locked over peak 0.73-0.82 at 32 km/h and 0.59-0.67 at 100 dry, 0.64-0.67 and 0.49-0.52 wet (fig
        // ±0.02).
        let cal = Calibration { cx0: KX_OVER_KY * 80000.0, mu_xk: MU_C_OVER_S * 1.3, ..synth_cal() };
        let (p32, l32) = braked_peak_and_locked(32.0 / 3.6, 0.0, &cal);
        let (p100, l100) = braked_peak_and_locked(100.0 / 3.6, 0.0, &cal);
        assert!((0.71..=0.84).contains(&(l32 / p32)), "32 km/h {l32} / {p32}");
        assert!((0.57..=0.69).contains(&(l100 / p100)), "100 km/h {l100} / {p100}");
        assert!((0.95..=1.2).contains(&(p100 / p32)), "peak {p100} / {p32}");
        // Wet: the same peak, the locked friction lower.
        let (wp32, wl32) = braked_peak_and_locked(32.0 / 3.6, 1.0, &cal);
        let (wp100, wl100) = braked_peak_and_locked(100.0 / 3.6, 1.0, &cal);
        assert!((wp32 / p32 - 1.0).abs() < 0.01 && (wp100 / p100 - 1.0).abs() < 0.01, "{wp32} {wp100}");
        assert!((0.62..=0.69).contains(&(wl32 / wp32)), "wet 32 km/h {wl32} / {wp32}");
        assert!((0.47..=0.58).contains(&(wl100 / wp100)), "wet 100 km/h {wl100} / {wp100}");
    }

    #[test]
    fn partial_hydroplaning_spares_a_new_tyre_and_takes_a_worn_one_as_measured() {
        // Worn over new at each set's tread, texture and film (mm), speed (km/h): measured, and the band the model
        // keeps to (±0.1, the sets' spread; SWOV's 0.6 mm cell, inferred from its means, and Dijks' 130 km/h ±0.15).
        let worn = |tread: f64, tex: f64, film: f64, kmh: f64| {
            let at = |t: f64| partial_lift(kmh / 3.6, t * 1e-3, tex * 1e-3, film * 1e-3);
            at(tread) / at(8.0)
        };
        #[rustfmt::skip]
        let sets: [(f64, f64, f64, f64, f64, f64); 16] = [
            // Williams & Evans' drum (no texture), ~1.5 mm worn.
            (1.5, 0.0, 0.5, 60.0, 0.96, 0.1), (1.5, 0.0, 0.5, 80.0, 0.68, 0.1), (1.5, 0.0, 0.5, 100.0, 0.34, 0.1),
            (1.5, 0.0, 0.7, 60.0, 0.85, 0.1), (1.5, 0.0, 0.7, 80.0, 0.49, 0.1), (1.5, 0.0, 0.7, 100.0, 0.24, 0.1),
            (1.5, 0.0, 1.0, 60.0, 0.67, 0.1), (1.5, 0.0, 1.0, 80.0, 0.20, 0.1),
            // SWOV, 2 mm on texture ~0.6 mm.
            (2.0, 0.6, 0.3, 100.0, 0.96, 0.1), (2.0, 0.6, 0.6, 100.0, 0.82, 0.16),
            // Dijks: UK 2 mm on 0.5 mm, German lateral 2 mm and bald on 1.5 mm.
            (2.0, 0.7, 0.5, 80.0, 0.97, 0.1), (2.0, 0.7, 0.5, 130.0, 0.83, 0.15),
            (2.0, 0.7, 1.5, 40.0, 0.99, 0.1), (2.0, 0.7, 1.5, 60.0, 0.94, 0.1), (2.0, 0.7, 1.5, 80.0, 0.90, 0.1),
            (0.0, 0.7, 1.5, 80.0, 0.73, 0.15),
        ];
        for (tread, tex, film, kmh, measured, band) in sets {
            let model = worn(tread, tex, film, kmh);
            assert!(
                (model - measured).abs() <= band,
                "{tread} mm on {film} mm at {kmh} km/h: {model} against {measured}"
            );
        }
        // The drum's thinnest film (0.2 mm): no loss to 80 km/h (measured above new).
        assert_eq!(worn(1.5, 0.0, 0.2, 80.0), 1.0);
        // Dry: nothing; new on the full film: nothing to 280 km/h.
        let (v80, v100) = (80.0 / 3.6, 100.0 / 3.6);
        assert_eq!(wet_loss(0.0, 60.0, 0.2), 1.0);
        assert_eq!(wet_loss(1.0, 280.0 / 3.6, 1.0), 1.0);
        // A thinner film drains to a higher speed; nothing below the onset.
        assert!(wet_loss(0.5, v100, 0.2) > wet_loss(1.0, v100, 0.2) && wet_loss(1.0, v100, 0.2) < 1.0);
        assert_eq!(wet_loss(1.0, v80 - 3.0, 0.2), 1.0);
        assert!((wet_loss(1.0, 1000.0, 0.2) - WET_KEPT).abs() < 1e-12);
    }

    #[test]
    fn a_bald_tyre_keeps_its_friction_at_standstill_and_loses_it_gradually() {
        // The road's texture drains under a bald tyre and keeps its lifted patch in contact: nothing lost at rest or
        // walking pace, a gradual fall (Dijks: 0.96 / 0.80 / 0.52 of new at 50 / 80 / 130 km/h on 0.5 mm).
        assert_eq!(wet_loss(1.0, 0.0, 0.0), 1.0);
        assert_eq!(wet_loss(1.0, 6.0, 0.0), 1.0);
        let at = |kmh: f64| wet_loss(1.0, kmh / 3.6, 0.0);
        assert!(at(50.0) > 0.85 && (0.65..0.8).contains(&at(80.0)) && (0.4..0.6).contains(&at(130.0)), "{}", at(80.0));
        assert!((wet_loss(1.0, 300.0, 0.0) - WET_KEPT).abs() < 1e-12);
        // Monotone in speed and in tread.
        for i in 0..80 {
            let v = i as f64;
            assert!(wet_loss(1.0, v + 1.0, 0.0) <= wet_loss(1.0, v, 0.0));
            assert!(wet_loss(1.0, v, 0.0) <= wet_loss(1.0, v, 0.2) && wet_loss(1.0, v, 0.2) <= wet_loss(1.0, v, 1.0));
        }
    }

    #[test]
    fn the_damp_level_is_whole_at_damp_and_none_dry_or_wet() {
        assert_eq!(damp_level(0.0), 1.0);
        assert_eq!(damp_level(1.0), 1.0);
        assert!((damp_level(DAMP_W) - (1.0 - DAMP_LOSS)).abs() < 1e-15);
        assert!((damp_level(0.125) - (1.0 - DAMP_LOSS / 2.0)).abs() < 1e-15);
        // NGP's levels (dry 1, damp 0.909, wet 0.788 of dry, lab) times the damp level: damp 0.82, and from damp to
        // wet the blend falls without a dip below wet.
        let ngp = |w: f64| if w <= DAMP_W { 1.0 - 0.091 * w / DAMP_W } else { 0.909 - 0.121 * (w - DAMP_W) / 0.75 };
        assert!((ngp(DAMP_W) * damp_level(DAMP_W) - 0.82).abs() < 0.001);
        let mut last = 1.0;
        for i in 0..=100 {
            let w = f64::from(i) / 100.0;
            let level = ngp(w) * damp_level(w);
            assert!(level <= last + 1e-12 && level >= 0.788 - 1e-12, "W {w}: {level}");
            last = level;
        }
    }

    #[test]
    fn the_wet_peak_falls_with_speed_as_reimpell_measured_and_a_worn_tread_keeps_its_loss_against_new() {
        let kmh = |v: f64| v / 3.6;
        // W 1 between Reimpell & Sponagel's 0.2 and 0.7 mm films: 0.987 / 0.967 and 0.922 / 0.833 of the 60 km/h peak
        // at 100 / 140 km/h; damp (W 0.25) loses a quarter of it.
        let wet = |w: f64, v: f64, d: f64| wet_speed_factor(w, v, d, THIN_FILM_LOSS);
        assert_eq!(wet(1.0, kmh(60.0), 1.0), 1.0);
        let (w100, w140) = (wet(1.0, kmh(100.0), 1.0), wet(1.0, kmh(140.0), 1.0));
        assert!((0.922..=0.987).contains(&w100) && (0.833..=0.967).contains(&w140), "{w100} {w140}");
        let d140 = wet(0.25, kmh(140.0), 1.0);
        assert!((1.0 - d140 - 0.25 * (1.0 - w140)).abs() < 1e-12, "{d140}");
        // Dry: nothing, bit for bit.
        assert_eq!(wet(0.0, 50.0, 0.2), 1.0);
        // A new tread takes the thin film alone; a worn one its partial hydroplaning against new on top.
        for v in [10.0, 20.0, 27.8, 40.0, 60.0] {
            assert!((wet(1.0, v, 1.0) - thin_film(1.0, v, THIN_FILM_LOSS)).abs() < 1e-12);
            let worn = wet(1.0, v, 0.2) / wet(1.0, v, 1.0);
            assert!((worn - wet_loss(1.0, v, 0.2) / wet_loss(1.0, v, 1.0)).abs() < 1e-12);
        }
        assert!((thin_film(1.0, 1000.0, THIN_FILM_LOSS) - WET_KEPT).abs() < 1e-12);
    }

    /// The input rolling at 15 m/s with the theoretical slips `sx`, `sy`.
    fn at_slips(sx: f64, sy: f64) -> EvalInput {
        let mut x = synth_input();
        // vr = spin R = 15; Vsx = vx + spin R = sx vr; Vsy = sy vr.
        x.spin = 15.0 / x.radius;
        x.vx = (sx - 1.0) * 15.0;
        x.vy = sy * 15.0;
        x
    }

    /// Steps the dynamics on a fixed steady state until the force along `axis` reaches 63 % of the steady one; gives
    /// the distance rolled at 15 m/s, m, and the state after `settle` more steps.
    fn rise(steady: &EvalOutput, k: f64, lateral: bool, settle: usize) -> (f64, (f64, f64)) {
        let dt = 1.0 / 720.0;
        let target = if lateral { steady.fy } else { steady.fx };
        let mut st = TransState::default();
        let mut dist = 0.0;
        let mut f = (0.0, 0.0);
        let mut reached = None;
        for n in 0..72000 {
            f = step_dynamic(&mut st, steady, 15.0, k, k, 1e9, dt);
            dist += 15.0 * dt;
            let along = if lateral { f.1 } else { f.0 };
            if reached.is_none() && along / target >= 0.63 {
                reached = Some(dist);
            }
            if reached.is_some() && n > settle {
                break;
            }
        }
        (reached.expect("never reached 63%"), f)
    }

    #[test]
    fn the_dynamics_settle_on_the_steady_force_over_their_relaxation_length() {
        // 1 deg: linear range, the relaxation length C/k + V d/k (Rill eq. 3.172 at f = C).
        let cal = synth_cal();
        let steady = eval(&at_slips(0.0, 1.0f64.to_radians().tan()), &cal);
        let k = 400000.0;
        let sigma = (steady.ky + 15.0 * DAMPING_Y) / k;
        let (dist, f) = rise(&steady, k, true, 7200);
        assert!((dist / sigma - 1.0).abs() < 0.1, "dist {dist} sigma {sigma}");
        assert!((f.1 / steady.fy - 1.0).abs() < 1e-9 && f.0.abs() < 1e-9, "{f:?} {steady:?}");
    }

    #[test]
    fn sliding_shortens_the_relaxation_length() {
        // Wheelspin at sx 0.5 (saturated): the secant F/s is a fraction of the stiffness, so the force follows the
        // slip over a fraction of the small-slip length (the measured lateral length falls the same way, Rill Fig.
        // 3.43).
        let cal = synth_cal();
        let k = 70000.0;
        let small = eval(&at_slips(0.01, 0.0), &cal);
        let spin = eval(&at_slips(0.5, 0.0), &cal);
        assert!(spin.psi > 1.0 && spin.kx < 0.2 * small.kx, "{spin:?}");
        let (d_small, _) = rise(&small, k, false, 0);
        let (d_spin, f) = rise(&spin, k, false, 7200);
        assert!(d_spin < 0.3 * d_small, "spin {d_spin} small {d_small}");
        assert!((f.0 / spin.fx - 1.0).abs() < 1e-9, "{f:?} {spin:?}");
    }

    #[test]
    fn the_force_turns_with_the_slip_within_a_few_steps_when_sliding() {
        // From settled wheelspin (sx +0.5) to a lock-up's braking slip (-0.5): the force reverses within 20 ms at
        // 5 m/s on the low-speed carcass stiffness.
        let cal = synth_cal();
        let k = 70000.0;
        let drive = eval(&at_slips(0.5, 0.0), &cal);
        let brake = eval(&at_slips(-0.5, 0.0), &cal);
        let dt = 1.0 / 720.0;
        let mut st = TransState::default();
        for _ in 0..7200 {
            step_dynamic(&mut st, &drive, 5.0, k, k, 1e9, dt);
        }
        let steps = (1..).find(|_| step_dynamic(&mut st, &brake, 5.0, k, k, 1e9, dt).0 > 0.0).unwrap();
        assert!(f64::from(steps) * dt < 0.02, "{steps} steps");
    }

    #[test]
    fn the_combined_force_is_limited_to_the_friction() {
        let cal = synth_cal();
        let steady = eval(&at_slips(0.3, 0.3), &cal);
        let mut st = TransState { ux: 1.0, uy: 1.0 };
        let (fx, fy) = step_dynamic(&mut st, &steady, 15.0, 70000.0, 70000.0, 5000.0, 1.0 / 720.0);
        assert!(((fx * fx + fy * fy).sqrt() / 5000.0 - 1.0).abs() < 1e-12, "{fx} {fy}");
    }

    /// The steady brush at car speed `v` (m/s) and wheel surface speed `wr` (m/s), radius 0.3 m, straight ahead.
    fn rolling(v: f64, wr: f64) -> EvalOutput {
        let mut x = synth_input();
        x.vx = -v;
        x.spin = wr / x.radius;
        eval(&x, &synth_cal())
    }

    #[test]
    fn the_longitudinal_relaxation_length_is_the_carcass_s_at_any_speed() {
        // Small slip: sigma_x = (Cx + V d_x)/c_x, C/c = Cx/CARCASS_X at the nominal load at any low speed (NGP's
        // torsional stiffness, a tenth below 10 m/s, made it ten times longer there).
        let dt = 1.0 / 720.0;
        let c = CARCASS_X;
        for v in [1.0, 3.0, 8.0] {
            let steady = rolling(v, v * 1.002);
            let mut st = TransState::default();
            let n = (1..100000)
                .find(|_| step_dynamic(&mut st, &steady, v * 1.002, c, 400000.0, 1e9, dt).0 / steady.fx >= 0.63)
                .unwrap();
            let sigma = (steady.kx + v * 1.002 * DAMPING_X) / c;
            let dist = f64::from(n) * dt * v * 1.002;
            assert!((steady.kx / c / (synth_cal().cx0 / CARCASS_X) - 1.0).abs() < 0.03, "C/c {}", steady.kx / c);
            // The damper's share of the force, d u', comes at once, so 63 % comes a little early at speed.
            assert!((0.8..1.05).contains(&(dist / sigma)), "V {v}: {dist} m against {sigma} m");
        }
    }

    #[test]
    fn a_locked_wheel_s_deflection_follows_the_sliding_and_a_stopped_one_holds() {
        // Rill eqs. 4.20-4.22: at zero rolling speed the deflection grows with the sliding speed (u' = -v_s, here
        // 0.2 m/s for 10 ms: 2 mm) and stays when the sliding stops, holding the force.
        let dt = 1.0 / 720.0;
        let mut st = TransState::default();
        let sliding = rolling(0.2, 0.0);
        for _ in 0..(720 / 100) {
            step_dynamic(&mut st, &sliding, 0.0, CARCASS_X, 400000.0, 1e9, dt);
        }
        assert!((st.ux / (-0.2 * 7.0 * dt) - 1.0).abs() < 0.01, "ux {}", st.ux);
        let held = st.ux;
        let stopped = rolling(0.0, 0.0);
        let mut f = (0.0, 0.0);
        for _ in 0..7200 {
            f = step_dynamic(&mut st, &stopped, 0.0, CARCASS_X, 400000.0, 1e9, dt);
        }
        assert_eq!(st.ux, held);
        assert!((f.0 / (-CARCASS_X * held) - 1.0).abs() < 1e-12, "{f:?}");
    }

    #[test]
    fn the_deflection_is_limited_with_the_force() {
        // A locked wheel sliding on: the deflection stops at the friction's, so the force does not outlast the slide.
        let dt = 1.0 / 720.0;
        let mut st = TransState::default();
        let sliding = rolling(3.0, 0.0);
        let limit = sliding.mu * 4000.0;
        for _ in 0..720 {
            step_dynamic(&mut st, &sliding, 0.0, CARCASS_X, 400000.0, limit, dt);
        }
        assert!((st.ux.abs() * CARCASS_X / limit - 1.0).abs() < 1e-9, "ux {}", st.ux);
    }

    #[test]
    fn a_wheel_stepped_explicitly_settles_without_alternating_from_5_m_s_to_rest() {
        // The reason NGP cuts its torsional stiffness at low speed is its explicit wheel step. Rill's carcass with its
        // damping, stepped the same way at 720 Hz (inertia 0.6 kg m², radius 0.3 m, a drive torque of 1 kN at the
        // contact), settles on the steady slip with no step-to-step alternation at 0.5 to 5 m/s.
        let dt = 1.0 / 720.0;
        for v in [0.5, 1.0, 2.0, 5.0] {
            let (r, inertia, torque) = (0.3, 0.6, 1000.0 * 0.3);
            let mut st = TransState::default();
            let mut w = v / r;
            let mut slip = Vec::new();
            for _ in 0..1440 {
                let steady = rolling(v, w * r);
                let (fx, _) = step_dynamic(&mut st, &steady, w * r, CARCASS_X, 400000.0, steady.mu * 4000.0, dt);
                w += dt * (torque + r * fx) / inertia;
                slip.push(w * r - v);
            }
            let tail = &slip[1080..];
            let mean = tail.iter().sum::<f64>() / tail.len() as f64;
            let alternation = tail.windows(3).map(|s| (s[2] - 2.0 * s[1] + s[0]).abs()).fold(0.0, f64::max);
            let spread = tail.iter().map(|s| (s - mean).abs()).fold(0.0, f64::max);
            assert!(mean > 0.0 && spread < 0.01 * mean, "V {v}: slip {mean} spread {spread}");
            assert!(alternation < 1e-4 * mean, "V {v}: alternation {alternation}");
        }
    }

    /// The peak lateral and longitudinal forces over a slip sweep at `cal`, per load.
    fn peaks(cal: &Calibration) -> (f64, f64) {
        let x = synth_input();
        let lat = (1..=400)
            .map(|i| {
                let vy = 15.0 * libm::tan(f64::from(i) * 0.1f64.to_radians());
                eval(&EvalInput { vy, ..x }, cal).fy.abs()
            })
            .fold(0.0, f64::max);
        let lon = (1..=400)
            .map(|i| {
                let k = f64::from(i) * 0.001;
                eval(&EvalInput { spin: (1.0 - k) * 15.0 / 0.3, ..x }, cal).fx.abs()
            })
            .fold(0.0, f64::max);
        (lat, lon)
    }

    #[test]
    fn no_camber_term_leaves_the_calibration_untouched() {
        let cal = synth_cal();
        for sin in [0.0, 0.05, -0.2, 0.9] {
            let c = cal.with_camber(sin, [0.0; 2]);
            assert_eq!((c.mu_ys, c.mu_yk, c.mu_xs, c.mu_xk), (cal.mu_ys, cal.mu_yk, cal.mu_xs, cal.mu_xk));
        }
        // And the term's factor is exactly 1 at no inclination.
        assert_eq!(camber_mu_factor(0.0, 2.4957), 1.0);
    }

    #[test]
    fn three_degrees_of_camber_costs_the_lateral_peak_seven_tenths_of_a_percent() {
        let cal = synth_cal();
        let (lat0, lon0) = peaks(&cal);
        let sin = 3f64.to_radians().sin();
        let (lat, lon) = peaks(&cal.with_camber(sin, [2.4957, 0.94173]));
        assert!((lat / lat0 - (1.0 - 0.00684)).abs() < 0.001, "lateral {}", lat / lat0);
        assert!((lon / lon0 - (1.0 - 0.00258)).abs() < 0.001, "longitudinal {}", lon / lon0);
    }

    #[test]
    fn the_camber_term_does_not_depend_on_its_sign_and_is_held() {
        for deg in [0.5, 3.0, 8.0] {
            let s = f64::to_radians(deg).sin();
            assert_eq!(camber_mu_factor(s, 2.4957), camber_mu_factor(-s, 2.4957));
        }
        // Held to 10 deg and to the floor; a negative term raises the friction.
        assert_eq!(camber_mu_factor(0.5, 2.4957), camber_mu_factor(f64::to_radians(10.0).sin(), 2.4957));
        assert_eq!(camber_mu_factor(0.9, 2.4957), camber_mu_factor(1.0, 2.4957));
        assert_eq!(camber_mu_factor(0.5, 100.0), CAMBER_MU_FLOOR);
        assert!(camber_mu_factor(0.05, -1.0) > 1.0);
    }

    #[test]
    fn no_water_on_the_map_is_the_old_wet_factor_and_more_costs_grip_at_speed() {
        for (w, v, d) in [(1.0, 20.0, 1.0), (1.0, 35.0, 0.2), (0.25, 30.0, 0.5), (1.0, 10.0, 0.0), (0.4, 39.0, 1.0)] {
            let old = wet_speed_factor(w, v, d, THIN_FILM_LOSS);
            let at = wet_speed_factor_at(w, v, d, THIN_FILM_LOSS, 0.0);
            assert!((old - at).abs() < 1e-12, "w {w} v {v} d {d}: {old} against {at}");
        }
        assert_eq!(wet_speed_factor_at(0.0, 30.0, 1.0, THIN_FILM_LOSS, 0.0), 1.0);
        assert!((thin_film_share(FILM_MAX) - 1.0).abs() < 1e-12);
        // A stream across the road (0.3 mm over the film) costs a new tyre a little at 100 km/h, nothing at 60.
        let stream = wet_speed_factor_at(1.0, 100.0 / 3.6, 1.0, THIN_FILM_LOSS, 0.3e-3);
        let road = wet_speed_factor_at(1.0, 100.0 / 3.6, 1.0, THIN_FILM_LOSS, 0.0);
        assert!(stream < road && stream > road - 0.03, "{stream} against {road}");
        let slow = wet_speed_factor_at(1.0, 60.0 / 3.6, 1.0, THIN_FILM_LOSS, 0.3e-3);
        assert_eq!(slow, wet_speed_factor_at(1.0, 60.0 / 3.6, 1.0, THIN_FILM_LOSS, 0.0));
    }

    #[test]
    fn puddles_cost_grip_with_speed_and_wear() {
        let kmh = |k: f64| k / 3.6;
        let at = |h_mm: f64, v: f64, d: f64| wet_speed_factor_at(1.0, kmh(v), d, THIN_FILM_LOSS, h_mm * 1e-3);
        for d in [1.0, 0.2] {
            for v in [60.0, 80.0, 100.0, 130.0] {
                let depths = [0.3, 2.0, 10.0, 20.0].map(|h| at(h, v, d));
                assert!(
                    depths.windows(2).all(|p| p[1] <= p[0]),
                    "deeper keeps less at {v} km/h, tread {d}: {depths:?}"
                );
                assert!(depths.iter().all(|f| (WET_KEPT..=1.0).contains(f)), "{depths:?}");
            }
            let speeds = [60.0, 80.0, 100.0, 130.0].map(|v| at(10.0, v, d));
            assert!(speeds.windows(2).all(|p| p[1] <= p[0]), "faster keeps less in 10 mm, tread {d}: {speeds:?}");
        }
        // A worn tyre lifts sooner than a new one in the same puddle.
        assert!(at(5.0, 80.0, 0.2) < at(5.0, 80.0, 1.0));
        // Deep water at speed lifts most of the patch.
        assert!(at(20.0, 130.0, 0.2) < 0.5);
    }

    #[test]
    fn standing_water_drags_as_the_displaced_water_s_momentum() {
        let drag = |speed: f64| water_drag(0.02, 0.2, speed);
        assert!((drag(20.0) - 600.0).abs() < 1.0, "{}", drag(20.0));
        // Planing, the tyre pushes less water the faster it goes: half the force at twice the speed.
        assert!((drag(2.0 * V_TOTAL) / drag(V_TOTAL) - 0.5).abs() < 1e-9 && drag(V_TOTAL) > drag(24.0));
        assert_eq!(water_drag(0.4e-3, 0.2, 30.0), 0.0, "a film drags nothing");
        assert!(water_drag(1.0e-3, 0.2, 30.0) < water_drag(1.5e-3, 0.2, 30.0) * 1.0e-3 / 1.5e-3);
    }
}
