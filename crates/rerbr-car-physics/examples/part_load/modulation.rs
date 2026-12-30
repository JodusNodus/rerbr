//! Cross the fuel and anti-lag switches gradually, then isolate each switch with paired pedal steps.

use super::{closed_engine, inputs, lift, speeds, Driveline, Model, Realistic, DT};

pub const HEADER: &str =
    "car,rpm,als_enabled,lift_s,trial,tick,pedal_pct,torque_nm,plate,map_kpa,boost_kpa,fuel_cut,als_active";

const RAMPS: [(&str, f32); 2] = [("slow", 2.), ("fast", 0.4)];

fn air(t: rbr_engine::Telemetry) -> String {
    let (plate, map, boost) = (t.plate, t.manifold_pressure / 1000., t.boost_pressure / 1000.);
    let (cut, active) = (t.fuel_power == 0., t.anti_lag);
    format!("{plate:.5},{map:.3},{boost:.3},{cut},{active}")
}

fn ramp(seconds_up: f32) -> impl Iterator<Item = f32> {
    let n = (seconds_up / DT).round() as usize;
    (1..=2 * n).map(move |i| (0.4 * (n - i.abs_diff(n)) as f64 / n as f64) as f32)
}

pub fn survey(d: &Driveline) {
    let p = &d.engine_params;
    let name = p.car.folder.replace('"', r#""""#);
    let mut engine = Realistic::new(p);
    for disable in [false, true] {
        if disable {
            if !engine.spec().class.anti_lag {
                break;
            }
            engine.spec_mut().class.anti_lag = false;
        }
        let enabled = engine.spec().class.anti_lag;
        for (rpm, speed) in speeds(&engine).filter(|(r, _)| matches!(r, 2500 | 3000 | 4000 | 5000 | 6000)) {
            let closed = closed_engine(&engine, speed);
            for seconds in [0.3, 4.] {
                let start = lift(closed.clone(), speed, seconds);
                let trace = |trial: &str, profile: &mut dyn Iterator<Item = f32>| {
                    let mut m = start.clone();
                    for (i, pedal) in profile.enumerate() {
                        let torque = m.torque(&inputs(speed, pedal));
                        let t = m.telemetry();
                        let air = air(t);
                        let tick = i + 1;
                        let pct = pedal * 100.;
                        println!("\"{name}\",{rpm},{enabled},{seconds},{trial},{tick},{pct:.5},{torque:.4},{air}");
                    }
                };
                for (trial, seconds_up) in RAMPS {
                    trace(trial, &mut ramp(seconds_up));
                }
                for (trial, pedal) in
                    [("fuel_low", 0.0199), ("fuel_high", 0.0201), ("als_low", 0.0999), ("als_high", 0.1001)]
                {
                    trace(trial, &mut std::iter::repeat_n(pedal, (1. / DT).round() as usize));
                }
            }
        }
    }
}

pub const ROAD_HEADER: &str =
    "car,trial,tick,pedal_pct,rpm,kmh,clutch_nm,wheel_force_n,plate,map_kpa,boost_kpa,fuel_cut,als_active";

/// The same short lift with the wheels driving the engine. Stay in third so no shift cut can mask a pickup.
pub fn road(spec: &rbr_car_spec::car::Car) -> Result<(), String> {
    use rerbr_car_contract::{CarControl, CarPhysics};
    use rerbr_car_physics::support::{hold_straight, standing_start, FlatPlane};
    use rerbr_car_physics::{build_with, catalogue, BuildOptions, Car};

    let name = spec.name.replace('"', r#""""#);
    let tyres = catalogue::sized(spec, 1, "tarmac", None)?;
    let rpm = |car: &Car| car.drive().engine_speed * 60. / std::f32::consts::TAU;
    let locked = |car: &Car| car.drive().gear == 3 && (car.gearbox_input_speed() - car.drive().engine_speed).abs() < 1.;
    let ticks = |seconds: f32| (seconds / DT).round() as usize;
    for (trial, seconds_up) in RAMPS {
        let mut car = build_with(spec, BuildOptions { tyres: catalogue::boxes(&tyres), ..Default::default() })?;
        standing_start(&mut car, &mut FlatPlane, 20., 65.);
        for _ in 0..ticks(30.) {
            if locked(&car) && rpm(&car) >= 5200. {
                break;
            }
            let control = CarControl {
                flags: 4,
                gear: Some(3),
                throttle: 0.6,
                steering: hold_straight(&car),
                ..Default::default()
            };
            car.step(DT, &control, &mut FlatPlane);
        }
        if !locked(&car) || rpm(&car) < 5200. {
            return Err(format!("{name}: failed to reach lift in third"));
        }
        let lift = ticks(0.3);
        for (i, throttle) in std::iter::repeat_n(0., lift).chain(ramp(seconds_up)).enumerate() {
            let control = CarControl { throttle, steering: hold_straight(&car), ..Default::default() };
            car.step(DT, &control, &mut FlatPlane);
            if !locked(&car) {
                return Err(format!("{name}: lost clutch engagement during {trial} at tick {i}"));
            }
            let tick = i as isize + 1 - lift as isize;
            let (pct, speed, kmh, clutch) = (100. * throttle, rpm(&car), 3.6 * car.pose().speed(), car.clutch_torque());
            let force: f32 = car.wheels().iter().map(|w| w.longitudinal_force).sum();
            let (t, _) = car.engine_telemetry();
            let air = air(t);
            println!("\"{name}\",{trial},{tick},{pct:.5},{speed:.1},{kmh:.4},{clutch:.3},{force:.2},{air}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lift_crosses_out_of_anti_lag_and_back_in_while_long_lift_starts_expired() {
        let engine = Realistic::new(&rbr_engine::samples::turbo());
        let speed = 5000. * std::f32::consts::TAU / 60.;
        let closed = closed_engine(&engine, speed);
        for (_, seconds_up) in RAMPS {
            let mut short = lift(closed.clone(), speed, 0.3);
            let mut long = lift(closed.clone(), speed, 4.);
            assert!(short.telemetry().anti_lag);
            assert!(!long.telemetry().anti_lag);
            let mut released = false;
            for pedal in ramp(seconds_up) {
                let input = inputs(speed, pedal);
                short.torque(&input);
                long.torque(&input);
                released |= !short.telemetry().anti_lag;
            }
            assert!(released && short.telemetry().anti_lag && long.telemetry().anti_lag);
        }
    }
}
