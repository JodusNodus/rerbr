//! Does nearly the same full-load input curve produce the same calibration?

use super::{closed_engine, held_torque, speeds, Driveline};
use rbr_engine::{curve::Curve, engine::RPM, realistic::Realistic, Model, Params};

pub const HEADER: &str = "car,trial,rpm,knots,max_input_delta_nm,turbine_mm2,held_points,k_j_kg,part30_nm,map30_kpa,boost30_kpa,full_nm,map100_kpa,boost100_kpa";

// Compare the actual f32 inputs to the calibration, including the rounding of the inserted points.
fn curve(p: &Params) -> Curve {
    Curve(p.torque_knots.iter().map(|&(w, t)| (f64::from(w), f64::from(t.max(0.)) * f64::from(p.max_torque))).collect())
}

// Between successive knots of either curve their difference is linear. Clip to idle through the limiter.
fn max_delta(stock: &Params, trial: &Params) -> f64 {
    let (a, b) = (curve(stock), curve(trial));
    let range = f64::from(stock.idle_speed)..=f64::from(stock.rev_limit);
    a.0.iter()
        .chain(&b.0)
        .map(|k| k.0)
        .filter(|w| range.contains(w))
        .chain([*range.start(), *range.end()])
        .map(|w| (a.at(w) - b.at(w)).abs())
        .fold(0., f64::max)
}

fn trials(p: &Params) -> [(&'static str, Params); 6] {
    let shift = |rpm: f64| {
        let mut q = p.clone();
        let last = q.torque_knots.len() - 1;
        for (w, _) in &mut q.torque_knots[1..last] {
            *w = (f64::from(*w) + rpm / RPM) as f32;
        }
        q
    };
    let mut split = p.clone();
    let original = curve(p);
    split.torque_knots.truncate(1);
    for pair in p.torque_knots.windows(2) {
        let w = pair[0].0.midpoint(pair[1].0);
        let t = original.at(f64::from(w)) / f64::from(p.max_torque);
        split.torque_knots.extend([(w, t as f32), pair[1]]);
    }
    // The same points as a person types them, in whole N m.
    let mut typed = split.clone();
    for (_, t) in &mut typed.torque_knots {
        *t = (*t * p.max_torque).round() / p.max_torque;
    }
    let mut trim = p.clone();
    // Keep the first point at or beyond the limit. It fixes the last usable segment's slope.
    if let Some(i) = trim.torque_knots.iter().position(|k| k.0 >= p.rev_limit) {
        trim.torque_knots.truncate(i + 1);
    }
    [
        ("stock", p.clone()),
        ("minus", shift(-0.01)),
        ("plus", shift(0.01)),
        ("split", split),
        ("typed", typed),
        ("trim", trim),
    ]
}

pub fn survey(d: &Driveline) -> Result<(), String> {
    let stock = &d.engine_params;
    let name = stock.car.folder.replace('"', r#""""#);
    if stock.torque_knots.len() < 2 {
        return Err(format!("{name}: need two or more torque knots"));
    }
    for (trial, p) in trials(stock) {
        let knots = p.torque_knots.len();
        if knots < 2 || p.torque_knots.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err(format!("{name}: {trial} needs distinct increasing speeds"));
        }
        let delta = max_delta(stock, &p);
        let engine = Realistic::new(&p);
        let cal = engine.calibration();
        let area = cal.turbine_area * 1e6;
        let held = cal.held.len();
        for (rpm, speed) in speeds(&engine) {
            let closed = closed_engine(&engine, speed);
            let [(part, map, boost), (full, wide, peak)] = [0.3, 1.].map(|pedal| {
                let mut m = closed.clone();
                let torque = held_torque(&mut m, speed, pedal);
                let t = m.telemetry();
                (torque, t.manifold_pressure / 1000., t.boost_pressure / 1000.)
            });
            let k = engine.spec().k.at(f64::from(rpm));
            println!("\"{name}\",{trial},{rpm},{knots},{delta:.9},{area:.4},{held},{k:.2},{part:.4},{map:.4},{boost:.4},{full:.4},{wide:.4},{peak:.4}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_peak_between_stock_knots_and_a_change_at_the_limit_both_count() {
        let stock = Params {
            idle_speed: 100.,
            rev_limit: 300.,
            max_torque: 200.,
            torque_knots: vec![(100., 0.5), (200., 0.5), (400., 0.5), (500., 0.)],
            ..Params::default()
        };
        let mut trial = stock.clone();
        trial.torque_knots[2].1 = 1.;
        assert_eq!(max_delta(&stock, &trial), 50.);
        trial.torque_knots.insert(1, (150., 1.));
        assert_eq!(max_delta(&stock, &trial), 100.);
        assert_eq!(max_delta(&trial, &stock), 100.);
    }
}
