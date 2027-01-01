//! The turbocharger: a normalised compressor map, the turbine and wastegate nozzles, the shaft, the exhaust
//! temperature and the restrictor (the Eriksson–Nielsen MVEM as in `andersson-2017`).
//!
//! Its sources: Guarda, Pesyridis & Sam 2020 (`gt1548-2020`), Jonsson & Lundahl's Chalmers thesis with GT-Power's
//! tip-ins and a T45's inertia (`chalmers-turbo`), Gorzelic 2012 (`gorzelic-2012`), Thomasson 2014 (`thomasson-2014`),
//! Perge 2017 (Lubricants 5(3) 29), Chung 2016 (Trans. KSAE 24(1) 33) and 2017 (KAIS 18(1) 585), Watson's inertia law
//! in Frontiers in Mechanical Engineering 2016, doi 10.3389/fmech.2016.00004, and rF2's engine.ini (tirewall.net). Shaft
//! speed itself is not fitted: a C3 R5's log sets how the shaft runs up and down, not its rpm. Škoda's manual for the
//! Fabia R5 evo wants 135 000 rpm or more flat out over 5500 rpm in fourth or fifth and protects the turbo over 190 000
//! (`scribd-skoda-fabia-r5-evo-user-manual`, pp. 43-56).

use crate::curve::Curve;
use crate::gas::{self, CP_AIR, CP_EXHAUST, KAPPA_AIR, KAPPA_EXHAUST, PSI_CHOKED, P_REF, R, T_REF};
use libm::{pow, sqrt};

/// The speed line's droop a and the flow of its peak w0, of W/(W*·ν) (a guess, normalised after GT-Power). A GT1548's
/// measured lines give a droop of 0.6 to 1.8 at the design flow and fall faster past it; its line at Π 2.1 is flat from
/// half to nine tenths of W* (Guarda 2020, fig. 2).
const DROOP: f64 = 0.6;
const W0: f64 = 0.7;
/// Keeps the flow continuous at surge: a share of W*'s pressure rise (a setting of ours).
const SURGE_BAND: f64 = 0.05;
/// Compressor efficiency over flow only: peak 0.75 at 0.8 W*, 0.6 at 0 and 1.6 W*, at least 0.4 (a guess). Small
/// turbos' maps peak at 0.72 to 0.77, with 0.55 to 0.6 at the surge line and 0.4 or less near choke (Guarda 2020,
/// fig. 2; Jonsson and Lundahl 2013).
const ETA_C_MAX: f64 = 0.75;
const ETA_C_EDGE: f64 = 0.15;
const ETA_C_MIN: f64 = 0.4;
/// The reference rotor's design shaft speed, rad/s: with its 52 mm compressor a tip speed of 390 m/s, a work
/// coefficient of 0.55 at Π 2 and η_c 0.75. A GT1548's measured map gives 383 m/s there (Guarda 2020, fig. 2).
pub const OMEGA_STAR: f64 = 15_000.0;
/// The turbine's efficiency, turbine and bearings' mechanical losses apart (a guess). Steady maps peak at 0.69 to 0.78
/// (Guarda 2020; `brunel-2012`), and an engine's pulses average less: a 33 mm wastegated turbine 0.62 where a steady flow
/// gives 0.78 (Marelli & Capobianco 2011, Energy 36, 459-465, table 1).
pub const ETA_T: f64 = 0.65;
/// Shaft inertia, kg·m²: Perge 2017's measured passenger-car rotor with a 52 mm compressor (measured rotors 1.70e-5 and,
/// a 2.0 L engine's, 2.72e-5, Chung 2016; Chalmers' T45 1.16e-5 and GT1548 5.5e-6 for smaller engines).
pub const INERTIA: f64 = 1.7e-5;
/// The pressure ratio the reference rotor's design point is stated at (a setting of ours).
const PI_REF: f64 = 2.0;
/// The flow of a 52 mm compressor at [`PI_REF`], kg/s (a guess: flow ∝ D²). The 65 to 69 mm wheels of the World Rally
/// Cars' FIA forms come to 0.09 to 0.11. A C3 R5's logged turbo turns at full pedal as at 0.10 to 0.12, runs down as at 0.104
/// and picks up as at 0.10 (`feup-2020-citroen-c3-r5-dynamics`). A road car's GT1548 is best at about 0.15 (Guarda 2020,
/// fig. 2). At 3000 rpm the packs of three Group A cars wait 2.2 to 2.5 s for their boost, longer than any road turbo
/// simulated (1.98 s, `chalmers-turbo`, table 14): no log of such an engine is public.
const W_REF: f64 = 0.105;

/// A rotor's inertia (kg·m²) and design speed (rad/s) for the design flow `w_star` (kg/s) and ratio `pi_star`, by
/// similarity from the reference rotor: the tip speed u ∝ √(Π*^((κ−1)/κ) − 1) (Euler, one work coefficient), the
/// diameter d ∝ √(W*/u) (one flow coefficient), the inertia ∝ d⁵ (Watson 1981 in Frontiers 2016) and the speed
/// ∝ u/d. The spool's energy ½Jω² goes with W*^1.5·u^0.5. The mass flow sizes it (a guess): sized on the larger volume
/// behind a restrictor, a 1990s Group A sample spools slower than the slowest road turbo simulated, 1.98 s.
pub fn rotor(w_star: f64, pi_star: f64) -> (f64, f64) {
    let rise = |pi: f64| pow(pi, KAPPA_AIR) - 1.0;
    let u = sqrt(rise(pi_star.max(1.1)) / rise(PI_REF));
    let d = sqrt(w_star / (W_REF * u));
    (INERTIA * d * d * d * d * d, OMEGA_STAR * u / d)
}
/// Bearing losses: a·ω + b·ω² (our reading of rF2's `TurboFriction`, a torque and a power that ramps with speed). At
/// 80 000 rpm 192 W, between two rigs' 95 W (Chung 2017) and 350-500 W (Perge 2017).
/// rF2's `TurboStaticFrictionWatts` (100 W, against its numerical problems at low spool speeds) is left out: a
/// constant power is a torque without bound as the shaft slows, and it stopped the shaft at idle, where Guzzella &
/// Onder (p. 50) have it spinning, if slowly.
const LOSS_A: f64 = 0.002;
const LOSS_B: f64 = 2.5e-6;
/// The restrictor's discharge coefficient and its loss k_r at choke: p_in = p_a·(1 − k_r·(W/W_choke)²) (a guess). At
/// 0.95 the makers' 210 to 221 kW through 32 mm already takes 34 to 36 % efficiency, so it cannot be much lower. A
/// venturi recovers most of its throat's drop, but the throat sits within 50 mm of the wheel (`fia-255a-2016`).
const RESTRICTOR_CD: f64 = 0.95;
const RESTRICTOR_LOSS: f64 = 0.2;
/// The exhaust temperature's lag, s, first order (a guess). A C3 R5's sensor climbs for about 2 s after a lift
/// (`feup-2020-citroen-c3-r5-dynamics`), its own lag and the manifold's heat included, so the gas is faster.
pub const TAU_EXHAUST: f64 = 0.3;
/// The exhaust's heat loss ([`exhaust`]): the gas leaves firing cylinders at 1022 °C, walls at 398 °C cool it, K, and at
/// this flow, g/s per litre of displacement, it loses half the difference. All three inferred, in one fit to EPA's four road
/// turbos at the turbine's inlet, each engine weighing the same: 1891 steady points at λ over 0.8, without the 113 under
/// 0.3 bar with under 25° of spark, whose heat is [`RETARD_EXHAUST`]'s. The fit misses them by 57 K (rms), an engine left
/// out of it by 51 to 89. They ran at λ near 1, and 0.1 richer, as ours are, is about 40 K cooler. Their flow ends at 83 g/s
/// per litre. A rally engine reaches 102 to 174, where this gives 912 to 953 °C, and 40 K either way by the engine left out.
const T_EM_CYLINDER: f64 = 1295.15;
const T_EM_WALL: f64 = 671.15;
const EM_LOSS: f64 = 21.8;
/// The most the exhaust reaches, K: 1150 °C (a guess). An i20 R5 stops its anti-lag over 990 °C
/// (`scribd-hyundai-i20-r5-user-manual`), a DS3 R3T over 950, and a C3 R5 logs at most 975 on a test road
/// (`feup-2020-citroen-c3-r5-dynamics`); a thesis has 1100 for World Rally Cars (`vut-wrc-chassis-engine-development`).
pub const T_EM_MAX: f64 = 1423.15;
/// What cylinders that pump air without burning it leave it at, K: 300 °C (inferred: EPA's road turbos under the fuel
/// cut, 199–422 °C at the turbine).
pub const T_EM_MOTORED: f64 = 573.15;
/// Half the work the spark's retard takes reaches the turbine (inferred: EPA's Ford 1.6 and 2.7 retarded 27–44° at
/// their lightest loads ran 70–142 K over their neighbours near MBT, 0.23–0.63 of that work).
pub const RETARD_EXHAUST: f64 = 0.5;
/// The wastegate, a guess: the electronic gate's actuator, s (Gorzelic 2012 assumes 125 ms; a C3 R5's logged gate is
/// within 0.5 s of its target); its proportional band, Pa (fully open 1 bar over the aim, around its base opening, as
/// strong as one road car's tuned duty gain, `hpa-m1-boost`) and integral time, s; the spring gate's band (fully open
/// 0.5 bar over its aim; a Volvo 240's rod moves 10 mm in under 0.3 bar) and its lag, s. The band is the narrowest the
/// samples hold without a limit cycle through the turbo. A spring gate's diaphragm feels the boost through its hose,
/// with no solenoid or motor: the pressure crosses 3 m of 6 mm hose within 10 ms (Thomasson 2014), the dome fills in a
/// few ms (inferred: a 60 cm³ dome through a 3 mm port follows a 7 bar/s boost rise about 2 kPa, 3 ms, behind) and the
/// valve's spring and mass ring at about 60 Hz (inferred), so 10 ms. Spring gates spike about 1 psi for a split second
/// (enginebasics.com); with the electronic gate's lag the cable_turbo sample spikes over twice that.
pub const TAU_WASTEGATE: f64 = 0.125;
pub const WASTEGATE_BAND: f64 = 1.0e5;
pub const WASTEGATE_TI: f64 = 0.5;
pub const SPRING_BAND: f64 = 0.5e5;
pub const TAU_SPRING: f64 = 0.01;
/// The electronic gate's derivative time on the boost, s. A setting of ours: it keeps a tip-in within 5 % overshoot,
/// settled in 1 s (0.05–0.12 s all do at 3000 and 5000 rpm, 0.08 the least overshoot).
pub const WASTEGATE_TD: f64 = 0.08;
/// The plate's pressure ratio p_im/p_b where it stops controlling the air (inferred).
pub const AIM_OPEN_RATIO: f64 = 0.95;
/// The blow-off valve opens over 0.3–0.4 bar across the throttle and empties the boost pipe in about 0.1 s (inferred). A
/// car whose control unit moves the throttle and keeps anti-lag has none: a C3 R5's pipe still holds 1.45 to 1.6 bar half
/// a second after its anti-lag is switched off (`feup-2020-citroen-c3-r5-dynamics`), and its guide names only the boost
/// limiter's valve (`scribd-citroen-c3-rally2-user-guide-e`). No source tells whether a car with a cable throttle and
/// anti-lag has one. It does here: without it the cable_turbo sample jumps from 26 to 45 % of its torque within 1.5 % of
/// the pedal.
pub const BOV_OPEN: f64 = 0.3e5;
pub const BOV_FULL: f64 = 0.4e5;
const BOV_EMPTY: f64 = 0.1;

/// One car's turbo, from the calibration.
#[derive(Clone, Debug, Default)]
pub struct Spec {
    /// The boost target over rpm, absolute over the reference atmosphere.
    pub pi_wot: Curve,
    /// The design point: the compressor's pressure ratio and flow (kg/s).
    pub pi_star: f64,
    pub w_star: f64,
    /// The design shaft speed, rad/s, and the shaft's inertia, kg·m² ([`rotor`]).
    pub omega_star: f64,
    pub inertia: f64,
    /// The turbine's nozzle and the wastegate's full area, m².
    pub a_turbine: f64,
    pub a_wastegate: f64,
    /// The electronic wastegate's base opening over rpm (its steady WOT opening; empty for a spring gate).
    pub gate_base: Curve,
    /// The electronic gate's full-aim throttle position over rpm: where the plate, at the steady WOT boost and flow,
    /// holds the manifold at `AIM_OPEN_RATIO` of the boost (empty for a spring gate).
    pub aim_open: Curve,
    /// The blow-off valve's area, m².
    pub a_bov: f64,
    /// The restrictor's choked flow at the reference air, kg/s (infinite without one).
    pub w_choke: f64,
    /// The boost pipe's volume, m³ (2·V_d).
    pub v_boost: f64,
}

impl Spec {
    /// The restrictor's choked flow for a bore `d` (m) at the reference air.
    pub fn choke(d: Option<f64>) -> f64 {
        match d {
            Some(d) => RESTRICTOR_CD * std::f64::consts::PI / 4.0 * d * d * P_REF / sqrt(R * T_REF) * PSI_CHOKED,
            None => f64::INFINITY,
        }
    }

    /// The blow-off valve's area: it empties the pipe (`v_boost` at π_max) in [`BOV_EMPTY`].
    pub fn bov_area(v_boost: f64, pi_max: f64) -> f64 {
        let p = pi_max.max(1.1) * P_REF;
        let mass = p * v_boost / (R * T_REF);
        mass / BOV_EMPTY / (p / sqrt(R * T_REF) * gas::psi(1.0 / pi_max.max(1.1)))
    }

    /// The compressor's inlet pressure behind the restrictor at the flow `w` and ambient `p_a`.
    pub fn inlet(&self, w: f64, p_a: f64) -> f64 {
        if self.w_choke.is_finite() {
            let r = (w / (self.w_choke * p_a / P_REF)).min(1.0);
            p_a * (1.0 - RESTRICTOR_LOSS * r * r)
        } else {
            p_a
        }
    }

    /// The speed line's flow (kg/s) at shaft speed ratio `nu` and pressure ratio `ratio`: Π − 1 = (Π* − 1)·(ν² −
    /// a·(w − w0·ν)²), w = W/W*, the fan laws' W ∝ ν (§5.1 eq. 3.31), its choke side; past the line's peak (surge) the
    /// flow falls to 0 over 5 % of the design rise (continuous, so the boost pipe's balance has one root; inferred).
    fn line(&self, nu: f64, ratio: f64) -> f64 {
        let q = (ratio - 1.0) / (self.pi_star - 1.0).max(0.05);
        let w = if q <= nu * nu {
            nu * W0 + sqrt((nu * nu - q) / DROOP)
        } else {
            nu * W0 * (1.0 - (q - nu * nu) / SURGE_BAND).max(0.0)
        };
        w * self.w_star
    }

    /// The compressor at shaft speed `omega` (rad/s) delivering into `p_out` (Pa) from the ambient `p_a` at `t_in`
    /// (K) through the restrictor: its flow (kg/s, at most the restrictor's choke; the restrictor's loss and the speed
    /// line solved together by bisection on the flow), the power it takes (W) and its outlet temperature (K).
    pub fn compressor(&self, omega: f64, p_out: f64, t_in: f64, p_a: f64) -> (f64, f64, f64) {
        let nu = omega / self.omega_star;
        let cap = self.w_choke * p_a / P_REF;
        let w = if cap.is_finite() {
            if self.line(nu, p_out / self.inlet(cap, p_a)) >= cap {
                cap
            } else {
                crate::solve::root(0.0, cap, |w| w - self.line(nu, p_out / self.inlet(w, p_a)), 1e-7 * cap, 0.0)
            }
        } else {
            self.line(nu, p_out / p_a)
        };
        if w <= 0.0 {
            return (0.0, 0.0, t_in);
        }
        let ratio = p_out / self.inlet(w, p_a);
        // The efficiency ellipse over flow only: with its pressure axis (0.6 at Π = 1) the steady WOT boost has two
        // branches.
        let x = (w / self.w_star - 0.8) / 0.8;
        let eta = (ETA_C_MAX - ETA_C_EDGE * x * x).max(ETA_C_MIN);
        let dh = CP_AIR * t_in * (pow(ratio, KAPPA_AIR) - 1.0);
        let power = if dh > 0.0 { w * dh / eta } else { w * dh * eta };
        (w, power, t_in + dh.max(0.0) / (CP_AIR * eta))
    }

    /// The exhaust manifold pressure that passes `w` (kg/s) at `t_em` (K) through the turbine and the wastegate open
    /// `wastegate` (0..=1) into `p_a`, and the turbine's power (W).
    pub fn turbine(&self, w: f64, t_em: f64, wastegate: f64, p_a: f64) -> (f64, f64) {
        let area = self.a_turbine + wastegate.clamp(0.0, 1.0) * self.a_wastegate;
        let p_em = gas::upstream_pressure(area, w, p_a, t_em);
        let w_t = w * self.a_turbine / area;
        let power = ETA_T * w_t * CP_EXHAUST * t_em * (1.0 - pow(p_a / p_em, KAPPA_EXHAUST));
        (p_em, power.max(0.0))
    }
}

/// The temperature at which `w` kg/s of exhaust from firing cylinders of `v_d` m³ reaches the turbine, K: the ports and the
/// manifold take heat through a fixed conductance, so a kilogram loses less the more of them flow. The form is chosen. A
/// logarithm or a power of the flow fits the road engines as well; this one levels off near the 900 to 925 °C a C3 R5 logs
/// at full pedal (`feup-2020-citroen-c3-r5-dynamics`, figs. 42 and 47), which is therefore no test of it. That the flow
/// counts per displacement (speed times charge density), not as a share of the rated flow, which a restrictor or a boost
/// limit sets, is assumed: the four engines' rated flows per litre are too alike to tell.
pub fn exhaust(w: f64, v_d: f64) -> f64 {
    T_EM_CYLINDER - (T_EM_CYLINDER - T_EM_WALL) / (1.0 + w / (EM_LOSS * v_d))
}

/// The reference rotor's bearing losses at `omega`, W. A rotor of another size loses what the reference does at the
/// same share of its design speed (guess: no loss data by size), so the steady state does not depend on the size.
pub fn losses(omega: f64) -> f64 {
    LOSS_A * omega + LOSS_B * omega * omega
}

/// The compressor's outlet temperature after an intercooler of `effectiveness`, K.
pub fn intercooled(effectiveness: f64, t_out: f64, t_a: f64) -> f64 {
    t_out - effectiveness * (t_out - t_a)
}

/// The steady compressor outlet temperature at ratio `pi` and efficiency 0.75 after the intercooler, for the
/// calibration's estimates.
pub fn intercooled_at(effectiveness: f64, pi: f64, t_a: f64) -> f64 {
    intercooled(effectiveness, t_a * (1.0 + (pow(pi.max(1.0), KAPPA_AIR) - 1.0) / ETA_C_MAX), t_a)
}
