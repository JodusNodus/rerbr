//! Sensitivity of an individual throttle to intermittent cylinder demand. This is a mass balance,
//! not a valve or wave model. Only the intake event, the runner volume and an optional throat vary.
use super::{Driveline, Realistic};
use rbr_engine::{
    calibrate,
    class::Intake,
    engine::{Out, Spec, State},
    gas::{self, P_REF, R, T_REF},
    solve::root,
};

pub const HEADER: &str =
    "car,rpm,pedal,plate,throat_ratio,volume_ratio,intake_deg,shape,charge_g,full_pct,min_kpa,max_kpa";

/// Compare two guessed demand shapes at equal integrated demand. A full cycle at
/// constant rate recovers the continuous draw of the live engine.
fn profile(degrees: usize, sine: bool, steps: usize) -> Vec<f64> {
    let open = degrees * steps / 720;
    let mut weights = vec![0.; steps];
    for (i, w) in weights[..open].iter_mut().enumerate() {
        *w = if sine { (std::f64::consts::PI * (i as f64 + 0.5) / open as f64).sin() } else { 1. };
    }
    let mean = weights.iter().sum::<f64>() / steps as f64;
    for w in &mut weights {
        *w /= mean;
    }
    weights
}

struct Runner<'a> {
    spec: &'a Spec,
    rpm: f64,
    exhaust: f64,
    plate: f64,
    throat: f64,
}

impl<'a> Runner<'a> {
    fn new(spec: &'a Spec, rpm: f64, state: &State, out: &Out, throat_ratio: f64) -> Self {
        // Hold the original idle bypass, exhaust pressure and full-load fit across the comparison.
        let plate = spec.cda * (gas::plate_area(state.plate) + spec.leak + out.idle_air);
        let throat = spec.cda * throat_ratio.powi(2);
        Self { spec, rpm, exhaust: state.p_em, plate, throat }
    }

    fn inflow(&self, p: f64) -> f64 {
        // An optional upstream restriction with the plate's discharge coefficient. The air
        // between them has negligible storage, so both orifices pass the same mass each step.
        let upstream = if self.throat == 0. {
            P_REF
        } else {
            root(
                p,
                P_REF,
                |q| gas::orifice(self.throat, P_REF, q, T_REF) - gas::orifice(self.plate, q, p, T_REF),
                1e-11,
                1e-8,
            )
        };
        gas::orifice(self.plate, upstream, p, T_REF)
    }

    /// The cylinder draws for a fraction of 720 degrees, at unchanged mean demand for constant
    /// pressure. One runner has 1/N of both volume and flow. Work in whole-engine equivalents.
    fn cycle(&self, volume: f64, draw: &[f64]) -> Result<(f64, f64, f64), String> {
        let dt = 120. / (self.rpm * draw.len() as f64);
        let scale = dt * R * T_REF / volume;
        let mut p = P_REF;
        for _ in 0..50 {
            let start = p;
            let (mut low, mut high, mut mass, mut supplied) = (p, p, 0., 0.);
            for &weight in draw {
                let demand = |q| weight * self.spec.cylinder_flow(q, self.exhaust, self.rpm, T_REF);
                // Backward Euler keeps the nearly open plate stable as its pressure drop vanishes.
                p = root(1., P_REF, |q| q - p - scale * (self.inflow(q) - demand(q)), 1e-7, 1e-8);
                low = low.min(p);
                high = high.max(p);
                mass += dt * demand(p);
                supplied += dt * self.inflow(p);
            }
            if (start - p).abs() < 1e-3 && (supplied - mass).abs() < mass * 1e-5 {
                return Ok((mass, low, high));
            }
        }
        Err(format!("runner at {} rpm did not reach periodic flow", self.rpm))
    }
}

fn individual(d: &Driveline) -> Result<Realistic, String> {
    let name = &d.engine_params.car.folder;
    let engine = Realistic::new(&d.engine_params);
    let s = engine.spec();
    if s.turbo.is_some() || s.class.intake != Intake::PerCylinder {
        return Err(format!("{name}: need a naturally aspirated engine with individual throttles"));
    }
    Ok(engine)
}

pub const MAP_HEADER: &str = "rpm,pedal,plate,torque_nm,steady_g,pulse288_g,pulse180_g";

/// Keep the same exhaust pressure for each comparison. The log check uses the steady charge
/// and torque as a lookup table, so it can vary runner demand separately from the linkage.
pub fn map(d: &Driveline) -> Result<(), String> {
    let engine = individual(d)?;
    let s = engine.spec();
    let long = profile(288, true, 480);
    let short = profile(180, true, 480);
    for (rpm, _) in super::speeds(&engine) {
        let n = f64::from(rpm);
        for i in 0..=40 {
            let pedal = f64::from(i) / 40.;
            let (state, out) = calibrate::part(s, n, pedal);
            let plate = state.plate;
            let runner = Runner::new(s, n, &state, &out, 0.);
            let grams = |draw: &[f64]| runner.cycle(s.v_im, draw).map(|result| 1000. * result.0);
            let (nm, steady, a, b) = (out.torque, out.w_cyl * 120000. / n, grams(&long)?, grams(&short)?);
            println!("{rpm},{pedal},{plate:.8},{nm:.5},{steady:.8},{a:.8},{b:.8}");
        }
    }
    Ok(())
}

pub fn survey(d: &Driveline, ratio: f64) -> Result<(), String> {
    let name = d.engine_params.car.folder.replace('"', r#""""#);
    let engine = individual(d)?;
    let s = engine.spec();
    for (rpm, _) in super::speeds(&engine).filter(|(r, _)| matches!(r, 3000 | 4000 | 6000)) {
        let states = [1., 0.1, 0.2, 0.3, 0.5].map(|pedal| (pedal, calibrate::part(s, rpm as f64, pedal)));
        for throat in [0., ratio] {
            for volume in [0.5 * s.v_im, s.v_im, 2. * s.v_im] {
                for (degrees, sine) in [(720, false), (288, false), (180, false), (288, true), (180, true)] {
                    let shape = if sine { "sine" } else { "flat" };
                    let draw = profile(degrees, sine, 480);
                    let mut full = 0.;
                    for (pedal, (state, out)) in &states {
                        let runner = Runner::new(s, rpm as f64, state, out, throat);
                        let (mass, low, high) = runner.cycle(volume, &draw)?;
                        if *pedal == 1. {
                            full = mass;
                        }
                        let (lift, v, grams, pct, lo, hi) = (
                            state.plate,
                            volume / s.geometry.v_d,
                            1000. * mass,
                            100. * mass / full,
                            low / 1000.,
                            high / 1000.,
                        );
                        println!("\"{name}\",{rpm},{pedal},{lift:.5},{throat:.5},{v:.3},{degrees},{shape},{grams:.6},{pct:.4},{lo:.3},{hi:.3}");
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrun_keeps_the_air_passage_opened_by_the_ecu() {
        let mut p = rbr_engine::samples::old();
        p.car.idle = Some(rbr_engine::class::Idle::Ecu);
        let engine = Realistic::new(&p);
        let s = engine.spec();
        let rpm = 5000.;
        let (state, out) = calibrate::part(s, rpm, 0.);
        assert!(out.idle_air > s.idle_air);
        let runner = Runner::new(s, rpm, &state, &out, 0.);
        let (mass, _, _) = runner.cycle(s.v_im, &profile(720, false, 480)).unwrap();
        assert!((mass * rpm / 120. / out.w_cyl - 1.).abs() < 1e-4);
    }

    #[test]
    fn continuous_draw_recovers_the_engines_held_charge_and_pulses_converge() {
        let engine = Realistic::new(&rbr_engine::samples::old());
        let s = engine.spec();
        let rpm = 4000.;
        let (state, out) = calibrate::part(s, rpm, 0.2);
        let runner = Runner::new(s, rpm, &state, &out, 0.);
        let (mass, low, high) = runner.cycle(s.v_im, &profile(720, false, 480)).unwrap();
        assert!((mass * rpm / 120. / out.w_cyl - 1.).abs() < 1e-4);
        assert!(high - low < 1.);
        let restricted = Runner::new(s, rpm, &state, &out, 0.75);
        let (coarse, low, high) = restricted.cycle(s.v_im, &profile(180, true, 480)).unwrap();
        let (fine, _, _) = restricted.cycle(s.v_im, &profile(180, true, 960)).unwrap();
        assert!(low < state.p_im && high > state.p_im);
        assert!((coarse / fine - 1.).abs() < 0.005);
    }
}
