//! A driven-wheel spin and a lift (ours): a pack car on the flat plane, its engine at the limit in neutral, first selected with
//! the clutch out at full throttle (the wheels spin), then the pedal drops to the given share: engine speed, the
//! driven wheels' rim speed against the car, the tyre's longitudinal force and tread temperature each 0.05 s.
//!
//!   spin_lift PACK_OR_CAR_JSON ENGINE(curve|realistic) [LIFT_PEDAL [PICKUP_PEDAL]]
//! A second pedal position requests a pickup after half a second at LIFT_PEDAL.
#[path = "common/engine_car.rs"]
mod engine_car;
use rbr_engine::bench::DT;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{settle, FlatPlane};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = Path::new(args.first().expect("expected pack or car.json"));
    let engine = args.get(1).map(String::as_str).unwrap_or("realistic");
    let lift: f32 = args.get(2).map(|v| v.parse().expect("invalid lift pedal")).unwrap_or(0.15);
    let pickup = args.get(3).map(|v| v.parse().expect("invalid pickup pedal")).unwrap_or(lift);
    let spec = engine_car::read(dir).unwrap();
    let built = catalogue::sized(&spec, 0, "tarmac", None).unwrap();
    let mut car = build_with(
        &spec,
        BuildOptions {
            tyres: catalogue::boxes(&built),
            engine: engine.to_string(),
            variant: spec.variant_for("tarmac").map(str::to_owned),
            setup: spec.default_setup_for("tarmac").map(str::to_owned),
        },
    )
    .unwrap();
    let mut world = FlatPlane;
    settle(&mut car, &mut world, 1.0);
    car.set_launch_armed(true);
    let driven: Vec<usize> = match spec.driveline.layout {
        Some(rbr_car_spec::Layout::Fwd) => vec![0, 1],
        Some(rbr_car_spec::Layout::Rwd) => vec![2, 3],
        _ => vec![0, 1, 2, 3],
    };
    // Neutral, full throttle to the launch or main limit (1.5 s), then first with the clutch out.
    let ticks = |seconds: f32| (seconds / DT).round() as usize;
    println!("# t  speed  engine  gear  clutch  thr  rim(driven)  Fx(driven,N)  tread°C  grip");
    for i in 0..ticks(5.) {
        let control = if i < ticks(1.5) {
            CarControl { throttle: 1.0, clutch: 1.0, ..Default::default() }
        } else if i == ticks(1.5) {
            CarControl { throttle: 1.0, clutch: 0.0, flags: 0x01, ..Default::default() }
        } else {
            let throttle = if i < ticks(3.) {
                1.
            } else if i < ticks(3.5) {
                lift
            } else {
                pickup
            };
            CarControl { throttle, clutch: 0.0, ..Default::default() }
        };
        car.step(DT, &control, &mut world);
        if i + 1 >= ticks(1.4) && (i + 1) % ticks(0.05) == 0 {
            let t = (i + 1) as f32 * DT;
            let d = car.drive();
            let w = car.wheels();
            let rim = driven.iter().map(|&i| w[i].rim_speed).sum::<f32>() / driven.len() as f32;
            let fx: f32 = driven.iter().map(|&i| w[i].longitudinal_force).sum();
            let tr = car.tread_reports();
            let temp = tr[driven[0]].map(|r| r.surface).unwrap_or(0.0);
            let grip = tr[driven[0]].map(|r| r.grip).unwrap_or(0.0);
            println!(
                "{:5.2} {:6.2} {:6.0} {:2} {:4.2} {:6.4} {:6.1} {:7.0} {:6.1} {:5.3}",
                t,
                car.pose().speed(),
                d.engine_speed,
                d.gear,
                d.clutch,
                d.throttle,
                rim,
                fx,
                temp,
                grip
            );
        }
    }
}
