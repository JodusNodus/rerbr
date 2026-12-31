//! Air and exhaust gas: the constants, the compressible orifice and the throttle plate's open area.

use crate::curve::Curve;
use libm::{acos, cos, pow, sqrt};

/// The gas constant of air, J/(kg·K) (textbook: dry air).
pub const R: f64 = 287.0;
/// c_p of air, J/(kg·K) (textbook: dry air).
pub const CP_AIR: f64 = 1005.0;
/// (γ − 1)/γ of air, γ = 1.4 (textbook: dry air).
pub const KAPPA_AIR: f64 = 0.4 / 1.4;
/// c_p of exhaust gas, J/(kg·K), and its (γ − 1)/γ, γ = 1.33 (Heywood 1988, burned gas).
pub const CP_EXHAUST: f64 = 1150.0;
pub const KAPPA_EXHAUST: f64 = 0.33 / 1.33;
/// The reference air the calibration runs in: 101325 Pa, 293.15 K, by definition.
pub const P_REF: f64 = 101_325.0;
pub const T_REF: f64 = 293.15;
/// Gasoline's lower heating value, J/kg, and stoichiometric air-fuel ratio (textbook: gasoline).
pub const LHV: f64 = 43.4e6;
pub const AFR: f64 = 14.7;
/// The full-load λ, used at every load (guess: Hyundai's i20 R5 aims at 0.87 on a stage,
/// `scribd-hyundai-i20-r5-user-manual`; 0.86 gives the most power, x-engineer.org; a GT86 on track runs 0.87 at
/// 4000 rpm and 0.75 or less from 6000; EPA's road engines have 0.91 to 1.01 at full load with a turbo, 0.73 to 1.06
/// without, and 1 below it).
pub const LAMBDA: f64 = 0.88;

/// The critical pressure ratio (2/(γ+1))^(γ/(γ−1)), γ = 1.4, by definition: below it the orifice is choked.
pub const PI_CHOKED: f64 = 0.528_281_787_717_174_2;
/// Ψ at and below [`PI_CHOKED`], by definition.
pub const PSI_CHOKED: f64 = 0.684_731_456_377_270_5;
/// Above this ratio Ψ is a line to 0 at Π = 1, so its slope stays finite near equal pressures (inferred). At a flow
/// bench's 1 kPa it passes 0.7 of the isentropic flow, 303 against 434 kg/h through a 35/52 mm body that benches 399 to
/// 444 (20v-sauger-tuning.de), so a nearly open throttle passes too little. The fit takes that up at full pedal.
const PI_LINEAR: f64 = 0.98;
/// Ψ(0.98), by definition.
const PSI_LINEAR: f64 = 0.197_845_550_570_656;
/// The closed plate's angle, degrees (US 6591667), and its cosine.
const THETA_CLOSED: f64 = 7.0;
const COS_CLOSED: f64 = 0.992_546_151_641_322;

/// Ψ(Π) from the isentropic orifice equation, γ = 1.4 (Andersson 2017 eq. 3.4–3.5).
fn psi_isentropic(pi: f64) -> f64 {
    sqrt((7.0 * (pow(pi, 1.0 / 0.7) - pow(pi, 2.4 / 1.4))).max(0.0))
}

/// Ψ(Π) for Π = p_down/p_up in 0..=1: choked below 0.528, isentropic to 0.98, then linear to 0 at Π = 1.
pub fn psi(pi: f64) -> f64 {
    if pi <= PI_CHOKED {
        PSI_CHOKED
    } else if pi < PI_LINEAR {
        psi_isentropic(pi)
    } else {
        (PSI_LINEAR * (1.0 - pi) / (1.0 - PI_LINEAR)).max(0.0)
    }
}

/// The mass flow through an orifice of effective area `cda` (m²) from `p_up` to `p_down` (Pa) at the upstream
/// temperature `t` (K), kg/s; negative when the flow runs back.
pub fn orifice(cda: f64, p_up: f64, p_down: f64, t: f64) -> f64 {
    if !(p_up > 0.0 && p_down > 0.0) {
        return 0.0;
    }
    if p_down <= p_up {
        cda * p_up / sqrt(R * t) * psi(p_down / p_up)
    } else {
        -cda * p_down / sqrt(R * t) * psi(p_up / p_down)
    }
}

/// The upstream pressure (Pa) that drives `flow` (kg/s) through `cda` (m²) into `p_down` at temperature `t`: the
/// inverse of [`orifice`] in its upstream pressure (closed form when choked, else bisection).
pub fn upstream_pressure(cda: f64, flow: f64, p_down: f64, t: f64) -> f64 {
    if flow <= 0.0 || cda <= 0.0 {
        return p_down;
    }
    // Ψ(Π)/Π = flow·√(RT)/(cda·p_down), decreasing in Π.
    let c = flow * sqrt(R * t) / (cda * p_down);
    if c >= PSI_CHOKED / PI_CHOKED {
        return flow * sqrt(R * t) / (cda * PSI_CHOKED);
    }
    let pi = crate::solve::root(PI_CHOKED, 1.0, |pi| psi(pi) / pi - c, 1e-9 * c, 0.0);
    p_down / pi
}

/// The open area of a butterfly as a fraction of the bore, 1 − cos θ/cos θ_cl with θ = 7° + 83°·`lift` (US 6591667).
/// A 2.8 V6's throttle fits the same form closed at 7.9° with a leak of 5.3 mm² (Guzzella & Onder, App. B). The patent's
/// 60 mm throttle leaks about 5 mm² too and its discharge coefficient is 0.70 to 0.77 up to 25° from closed. No leak and
/// one higher coefficient (`C_D_SINGLE` in `engine`) about cancel at light pedal.
pub fn plate_area(lift: f64) -> f64 {
    let theta = (THETA_CLOSED + (90.0 - THETA_CLOSED) * lift.clamp(0.0, 1.0)).to_radians();
    1.0 - cos(theta) / COS_CLOSED
}

/// The lift that opens `area` (a fraction of the bore): the inverse of [`plate_area`].
pub fn plate_lift(area: f64) -> f64 {
    let theta = acos(((1.0 - area.clamp(0.0, 1.0)) * COS_CLOSED).clamp(-1.0, 1.0)).to_degrees();
    ((theta - THETA_CLOSED) / (90.0 - THETA_CLOSED)).clamp(0.0, 1.0)
}

/// Parallel butterflies between the same two pressures. All see the same discharge coefficient.
#[derive(Clone, Debug, PartialEq)]
pub struct CableThrottle {
    pub(crate) area: f64,
    /// Bore area as a share of the total, and shaft travel against pedal travel.
    pub(crate) plates: Vec<(f64, Curve)>,
}

impl CableThrottle {
    /// Bore diameters in metres. A secondary can wait at zero lift, but all plates must reach
    /// full travel together with the pedal, as the torque calibration uses the entire bore.
    pub fn new(bores: impl IntoIterator<Item = (f64, Curve)>) -> Result<Self, &'static str> {
        let mut plates = Vec::new();
        let mut area = 0.;
        for (bore, travel) in bores {
            let a = std::f64::consts::FRAC_PI_4 * bore * bore;
            if bore <= 0. || !a.is_normal() {
                return Err("expected a positive, finite bore diameter");
            }
            let p = &travel.0;
            if p.first() != Some(&(0., 0.))
                || p.last() != Some(&(1., 1.))
                || !p.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1)
            {
                return Err("expected increasing pedal and nondecreasing shaft travel from (0,0) to (1,1)");
            }
            area += a;
            plates.push((a, travel));
        }
        if !area.is_normal() {
            return Err("expected a finite nonzero total bore area");
        }
        for (a, _) in &mut plates {
            *a /= area;
        }
        Ok(Self { area, plates })
    }

    /// Total cross section at the plates, m².
    pub fn area(&self) -> f64 {
        self.area
    }

    /// Airflow adds in parallel. Convert the summed opening back to a single equivalent lift
    /// so the idle air and anti-lag minimum still apply once to the whole throttle body.
    pub fn lift(&self, pedal: f64) -> f64 {
        if let [(_, travel)] = &self.plates[..] {
            return travel.at(pedal);
        }
        if pedal <= 0. || pedal >= 1. {
            return pedal.clamp(0., 1.);
        }
        plate_lift(self.plates.iter().map(|(share, travel)| share * plate_area(travel.at(pedal))).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_linkage_cannot_reverse_or_jump_or_miss_a_stop() {
        let body = |bore, points| CableThrottle::new([(bore, Curve(points))]);
        for bore in [0., -0.035, f64::INFINITY, f64::NAN] {
            assert!(body(bore, vec![(0., 0.), (1., 1.)]).is_err());
        }
        for points in [
            vec![],
            vec![(0., 0.), (0.4, 0.3), (0.5, 0.2), (1., 1.)],
            vec![(0., 0.), (0.4, 0.), (0.4, 0.5), (1., 1.)],
            vec![(0., 0.), (0.5, f64::NAN), (1., 1.)],
            vec![(0., 0.1), (1., 1.)],
            vec![(0., 0.), (1., 0.9)],
        ] {
            assert!(body(0.035, points).is_err());
        }
    }

    #[test]
    fn the_combined_opening_passes_the_flow_of_the_two_plates_in_parallel() {
        let small = (0.032, Curve(vec![(0., 0.), (1., 1.)]));
        let large = (0.05, Curve(vec![(0., 0.), (0.4, 0.), (1., 1.)]));
        let primary = CableThrottle::new([small.clone()]).unwrap();
        let secondary = CableThrottle::new([large.clone()]).unwrap();
        let pair = CableThrottle::new([small, large]).unwrap();
        for pedal in [0.2, 0.4, 0.55, 0.85, 1.] {
            let flow = |body: &CableThrottle| orifice(body.area() * plate_area(body.lift(pedal)), 1e5, 7e4, 300.);
            assert!((flow(&pair) - flow(&primary) - flow(&secondary)).abs() < 1e-12);
        }
    }

    #[test]
    fn the_constants_are_their_formulas() {
        assert!((PI_CHOKED - pow(2.0 / 2.4, 3.5)).abs() < 1e-15);
        assert!((PSI_CHOKED - psi_isentropic(PI_CHOKED)).abs() < 1e-12);
        assert!((PSI_LINEAR - psi_isentropic(PI_LINEAR)).abs() < 1e-12);
        assert!((COS_CLOSED - cos(THETA_CLOSED.to_radians())).abs() < 1e-15);
        assert!((KAPPA_AIR - 0.285_714_285_714).abs() < 1e-9);
    }

    #[test]
    fn psi_is_choked_low_and_zero_at_one() {
        assert_eq!(psi(0.3), PSI_CHOKED);
        assert!(psi(1.0).abs() < 1e-12);
        assert!((psi(PI_LINEAR - 1e-9) - psi(PI_LINEAR)).abs() < 1e-6);
    }

    #[test]
    fn the_orifice_runs_both_ways_and_inverts() {
        let w = orifice(1e-3, 2e5, 1e5, 300.0);
        assert!(w > 0.0);
        assert_eq!(orifice(1e-3, 1e5, 2e5, 300.0), -w);
        for p in [1.01e5, 1.3e5, 2.5e5, 4e5] {
            let w = orifice(1e-3, p, 1e5, 900.0);
            assert!((upstream_pressure(1e-3, w, 1e5, 900.0) - p).abs() < 1.0, "{p}");
        }
    }

    #[test]
    fn the_plate_lift_inverts_its_area() {
        assert!(plate_area(0.0).abs() < 1e-12);
        assert!((plate_area(1.0) - 1.0).abs() < 1e-12);
        for lift in [0.0, 0.05, 0.3, 0.7, 1.0] {
            assert!((plate_lift(plate_area(lift)) - lift).abs() < 1e-9);
        }
    }
}
