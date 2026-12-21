//! The physical car's engine at part pedal (ours, `notes/engine-model.md` "Part throttle"): for each pack car, the net crank
//! torque against rpm at several pedals, and the engine's free-rev decay from the limit with the clutch open, for the
//! `realistic` model, the `curve` model and, for reference, NGP's formula (its curve and braking line, over 1.05).
//!
//!   part_load PACK_DIR...        (pack folders: `common.lsp`, `r_gravel.lsp`, ...)
//!
//! Steady torque: a fresh model held at the speed and pedal for 6 s (a turbo's boost has settled), the last step's torque.
//! Decay: the engine alone from the limit, the pedal held, `speed += torque / inertia * dt` at 1/720 s.
use rbr_car_spec::car::Car;
use rbr_engine::Inputs;
use rerbr_car_physics::driveline::Driveline;
use std::path::Path;

const DT: f32 = 1.0 / 720.0;
const PEDALS: [f32; 5] = [0.0, 0.15, 0.3, 0.5, 1.0];

fn inputs(speed: f32, throttle: f32) -> Inputs {
    Inputs {
        dt: DT,
        speed,
        throttle,
        damage: 1.0,
        pressure: 101_300.0,
        temperature: 293.15,
        engine_temperature: 363.0,
        ..Inputs::default()
    }
}

/// NGP's torque at the speed and throttle: the curve times the throttle plus the closed-pedal braking line, over 1.05.
fn ngp(d: &Driveline, speed: f32, throttle: f32) -> f32 {
    let braking = speed.min(d.rev_limit_rad_s) / d.rev_limit_rad_s * -d.engine_params.brake_coefficient * d.peak_torque;
    ((1.0 - throttle) * braking + d.torque_at(speed) * throttle) / 1.05
}

/// The realistic model's plate and manifold pressure (kPa) in the same steady state.
fn manifold(d: &Driveline, speed: f32, throttle: f32) -> (f32, f32) {
    let mut m = rbr_engine::model("realistic", &d.engine_params).unwrap().unwrap();
    for _ in 0..(6.0 / DT) as usize {
        m.torque(&inputs(speed, throttle));
    }
    let t = m.telemetry();
    (t.plate, t.manifold_pressure / 1e3)
}

fn steady(name: &str, d: &Driveline, speed: f32, throttle: f32) -> f32 {
    let Some(mut m) = rbr_engine::model(name, &d.engine_params).unwrap() else { return ngp(d, speed, throttle) };
    let mut t = 0.0;
    for _ in 0..(6.0 / DT) as usize {
        t = m.torque(&inputs(speed, throttle));
    }
    t
}

/// (time to 90 % and 50 % of the limit, the speed at 0.25 s and 0.4 s) of the free engine from the limit.
fn decay(name: &str, d: &Driveline, throttle: f32) -> [f32; 4] {
    let mut model = rbr_engine::model(name, &d.engine_params).unwrap();
    let mut speed = d.rev_limit_rad_s * 0.99;
    // Warm the model at the limit first (a turbo's boost, the cut state), then free it.
    for _ in 0..(3.0 / DT) as usize {
        if let Some(m) = model.as_mut() {
            m.torque(&inputs(speed, throttle));
        }
    }
    let (mut t90, mut t50, mut at25, mut at40) = (f32::NAN, f32::NAN, 0.0, 0.0);
    for i in 1..=(3.0 / DT) as usize {
        let torque = match model.as_mut() {
            Some(m) => m.torque(&inputs(speed, throttle)),
            None => ngp(d, speed, throttle),
        };
        speed = (speed + torque / d.engine_inertia * DT).max(0.0);
        let t = i as f32 * DT;
        if t90.is_nan() && speed < 0.9 * d.rev_limit_rad_s {
            t90 = t;
        }
        if t50.is_nan() && speed < 0.5 * d.rev_limit_rad_s {
            t50 = t;
        }
        if i == (0.25 / DT) as usize {
            at25 = speed;
        }
        if i == (0.4 / DT) as usize {
            at40 = speed;
        }
    }
    [t90, t50, at25, at40]
}

fn main() {
    let rpm = |r: f32| r * std::f32::consts::TAU / 60.0;
    for dir in std::env::args().skip(1) {
        let name = Path::new(&dir).file_name().unwrap().to_string_lossy().into_owned();
        let files = rbr_ngp_car::read_dir(Path::new(&dir)).unwrap();
        let car: Car = rbr_ngp_car::import(&name, &files).unwrap().car;
        let d = Driveline::build(&car).unwrap();
        let limit_rpm = d.rev_limit_rad_s * 60.0 / std::f32::consts::TAU;
        let v_d = car.engine.displacement.unwrap_or(0.0);
        println!(
            "== {name}: peak {:.0} N.m, limit {:.0} rpm, idle {:.0} rpm, inertia {:.3}, brake coeff {:.2}, turbo {}, displacement {:.2} L, peak power {:.0} kW",
            d.peak_torque,
            limit_rpm,
            d.idle_rad_s * 60.0 / std::f32::consts::TAU,
            d.engine_inertia,
            d.engine_params.brake_coefficient,
            d.engine_params.turbo,
            v_d * 1e3,
            d.peak_power() / 1e3
        );
        let mut rpms: Vec<f32> = (2..=12).map(|k| k as f32 * 500.0).filter(|r| *r < limit_rpm - 100.0).collect();
        rpms.push(limit_rpm - 100.0);
        for (label, model) in [("realistic", "realistic"), ("curve", "curve"), ("ngp", "ngp")] {
            println!("-- net torque N.m, {label} (rows rpm, columns pedal {PEDALS:?}); BMEP bar in ()");
            for r in &rpms {
                let mut row = format!("{r:6.0}");
                for p in PEDALS {
                    let t = steady(model, &d, rpm(*r), p);
                    let bmep = if v_d > 0.0 { t as f64 * 4.0 * std::f64::consts::PI / v_d / 1e5 } else { 0.0 };
                    row += &format!("  {t:7.1} ({bmep:5.2})");
                }
                println!("{row}");
            }
        }
        println!("-- realistic: plate lift / manifold kPa (boost kPa where turbo) at pedal 0.15, 0.3, 0.5");
        for r in &rpms {
            let mut row = format!("{r:6.0}");
            for p in [0.15, 0.3, 0.5] {
                let (plate, kpa) = manifold(&d, rpm(*r), p);
                row += &format!("  {plate:5.3} / {kpa:6.1}");
            }
            println!("{row}");
        }
        println!(
            "-- free-rev decay from the limit, clutch open: t(0.9 limit) s, t(0.5 limit) s, rad/s at 0.25 s, at 0.4 s"
        );
        for (label, model) in [("realistic", "realistic"), ("curve", "curve"), ("ngp", "ngp")] {
            for p in [0.0, 0.15] {
                let r = decay(model, &d, p);
                println!("{label:10} pedal {p:4.2}: {:6.3} {:6.3} {:7.1} {:7.1}", r[0], r[1], r[2], r[3]);
            }
        }
    }
}
