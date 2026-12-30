//! Account for net torque from air crossing the intake boundary and air released from the two volumes.
//! Each input row is one independent hold followed by a pedal trace sampled at the engine rate.

use super::{closed_engine, hold, inputs, Driveline, Model, Realistic, DT};
use rbr_engine::{engine::RPM, gas};

const WINDOW: usize = (0.05 / DT + 0.5) as usize;

#[derive(Default)]
struct Balance {
    compressor: f64,
    vent: f64,
    pipe: f64,
    manifold: f64,
    residual: f64,
    combustion: f64,
    pumping: f64,
    friction: f64,
    net: f64,
}

fn window(m: &mut Realistic, speed: f32, pedals: &[f32]) -> Balance {
    let mut b = Balance::default();
    let omega = f64::from(speed);
    // At fixed speed, each kg/s of fresh air could supply K watts before spark retard and cuts.
    let per_flow = m.spec().k.at(omega * RPM) / omega;
    let per_mass = per_flow / f64::from(DT);
    let n = pedals.len() as f64;
    let initial = *m.state();
    for &pedal in pedals {
        m.torque(&inputs(speed, pedal));
        let (s, out) = (m.state(), m.out());
        let turbo = m.spec().turbo.as_ref().unwrap();
        // Allow reverse flow through the valve at the charge temperature used by both volumes.
        let vent = gas::orifice(turbo.a_bov * out.blow_off, s.p_boost, out.p_a, s.t_im);
        b.compressor += per_flow * s.w_c / n;
        b.vent -= per_flow * vent / n;
        b.residual += per_flow * out.w_cyl / n;
        b.combustion += (out.indicated - per_flow * out.w_cyl) / n;
        b.pumping -= out.pumping / n;
        b.friction -= out.friction / n;
        b.net += out.torque / n;
    }
    let s = m.state();
    // Compare the end masses, including the temperature change. Internal throttle flow cancels.
    let release = |before, after| per_mass * (before / initial.t_im - after / s.t_im) / (n * gas::R);
    b.pipe = m.spec().turbo.as_ref().unwrap().v_boost * release(initial.p_boost, s.p_boost);
    b.manifold = m.spec().v_im * release(initial.p_im, s.p_im);
    b.residual -= b.compressor + b.vent + b.pipe + b.manifold;
    b
}

fn prepare(engine: &Realistic, speed: f32, pull: f32) -> [Realistic; 2] {
    let mut stock = closed_engine(engine, speed);
    let mut off = stock.clone();
    off.spec_mut().class.anti_lag = false;
    hold(&mut stock, speed, pull, 6.);
    hold(&mut off, speed, pull, 6.);
    [stock, off]
}

pub fn survey(d: &Driveline) -> Result<(), String> {
    let engine = Realistic::new(&d.engine_params);
    let spec = engine.spec();
    if spec.turbo.is_none() {
        return Err("air balance needs a turbo engine".into());
    }
    println!("row,rpm,trial,tick,als_before,map_before_kpa,boost_before_kpa,plate_before,shaft_before_rad_s,compressor_nm,vent_nm,pipe_nm,manifold_nm,residual_nm,combustion_nm,pumping_nm,friction_nm,net_nm");
    // Repeated traces with the same pull start from the same state, including the firing phase.
    let mut ready: Option<((u32, f32), [Realistic; 2])> = None;
    for (i, line) in std::io::stdin().lines().enumerate() {
        let row = i + 1;
        let line = line.map_err(|e| e.to_string())?;
        let mut fields = line.split_whitespace();
        let rpm = fields.next().and_then(|v| v.parse::<u32>().ok()).ok_or_else(|| format!("row {row}: need rpm"))?;
        let pull = fields.next().and_then(|v| v.parse::<f32>().ok()).ok_or_else(|| format!("row {row}: need pull"))?;
        let start = fields
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(|| format!("row {row}: need history length"))?;
        let pedals =
            fields.map(str::parse::<f32>).collect::<Result<Vec<_>, _>>().map_err(|e| format!("row {row}: {e}"))?;
        if start >= pedals.len()
            || !(pedals.len() - start).is_multiple_of(WINDOW)
            || !pedals.iter().chain([&pull]).all(|p| (0.0..=1.0).contains(p))
        {
            return Err(format!("row {row}: need pedal fractions with whole 50 ms windows after the history"));
        }
        let speed = rpm as f32 * std::f32::consts::TAU / 60.;
        // The output holds only the final substep's flows. Reject multi-substep air solves.
        let r = f64::from(speed) * RPM;
        let tau = spec.v_im * 120. / (spec.eta_v.at(r) * spec.geometry.v_d * r.max(300.));
        if !(spec.rpm_idle..spec.rpm_limit).contains(&r) || 3. * f64::from(DT) > tau {
            return Err(format!("row {row}: need a running speed with one air solve per tick"));
        }
        let key = (rpm, pull);
        let (_, pair) = match &mut ready {
            Some(entry) if entry.0 == key => entry,
            _ => ready.insert((key, prepare(&engine, speed, pull))),
        };
        for (trial, initial) in ["stock", "off"].into_iter().zip(pair.iter()) {
            let mut m = initial.clone();
            for &pedal in &pedals[..start] {
                m.torque(&inputs(speed, pedal));
            }
            for (j, block) in pedals[start..].chunks_exact(WINDOW).enumerate() {
                let active = m.out().anti_lag;
                let s = m.state();
                let (map, boost, plate, shaft) = (s.p_im / 1000., s.p_boost / 1000., s.plate, s.omega_t);
                let tick = j * WINDOW;
                let Balance { compressor, vent, pipe, manifold, residual, combustion, pumping, friction, net } =
                    window(&mut m, speed, block);
                println!("{row},{rpm},{trial},{tick},{active},{map:.3},{boost:.3},{plate:.5},{shaft:.3},{compressor:.5},{vent:.5},{pipe:.5},{manifold:.5},{residual:.5},{combustion:.5},{pumping:.5},{friction:.5},{net:.5}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_discharges_the_manifold_and_reopening_refills_it() {
        let engine = Realistic::new(&rbr_engine::samples::turbo());
        let speed = (5000. / RPM) as f32;
        let [mut stock, mut off] = prepare(&engine, speed, 1.);
        let pull = window(&mut off, speed, &[1.; WINDOW]);
        assert!(pull.net > 0. && pull.residual.abs() < 0.01 * pull.net);
        let lift = window(&mut off, speed, &[0.; WINDOW]);
        assert!(lift.manifold > 0. && lift.vent < 0.);
        assert!(lift.residual.abs() < 0.001 * lift.manifold);
        hold(&mut off, speed, 0., 0.25);
        hold(&mut stock, speed, 0., 0.3);
        assert!(stock.out().anti_lag && !off.out().anti_lag);
        let mut reference = off.clone();
        let pickup = window(&mut off, speed, &[1.; WINDOW]);
        assert!(pickup.manifold < 0.);
        assert!(pickup.residual.abs() < 0.001 * pickup.manifold.abs());
        assert!((pickup.net - hold(&mut reference, speed, 1., 0.05)).abs() < 0.001);
    }
}
