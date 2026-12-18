//! A driven-wheel spin and a lift (ours): a pack car on the flat plane, its engine at the limit in neutral, first selected with
//! the clutch out at full throttle (the wheels spin), then the pedal drops to the given share: engine speed, the
//! driven wheels' rim speed against the car, the tyre's longitudinal force and tread temperature each 0.05 s.
//!
//!   spin_lift PACK_DIR ENGINE(curve|realistic) [LIFT_PEDAL [CLUTCH_PEDAL]]
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{settle, FlatPlane, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = Path::new(&args[0]);
    let engine = args.get(1).map(String::as_str).unwrap_or("realistic");
    let lift: f32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(0.15);
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    let files = rbr_ngp_car::read_dir(dir).unwrap();
    let spec = rbr_ngp_car::import(&name, &files).unwrap().car;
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
    let driven: Vec<usize> = match spec.driveline.layout {
        Some(rbr_car_spec::Layout::Fwd) => vec![0, 1],
        Some(rbr_car_spec::Layout::Rwd) => vec![2, 3],
        _ => vec![0, 1, 2, 3],
    };
    // Neutral, full throttle to the limit (1.5 s), then first with the clutch out.
    let mut t = 0.0f32;
    let mut dumped = false;
    let mut next_print = 0.0f32;
    println!("# t  speed  engine  gear  clutch  thr  rim(driven)  Fx(driven,N)  tread°C  grip");
    while t < 5.0 {
        let control = if t < 1.5 {
            CarControl { throttle: 1.0, clutch: 1.0, ..Default::default() }
        } else if !dumped {
            dumped = true;
            CarControl { throttle: 1.0, clutch: 0.0, flags: 0x01, ..Default::default() }
        } else {
            let th = if t < 3.0 { 1.0 } else { lift };
            CarControl { throttle: th, clutch: 0.0, ..Default::default() }
        };
        car.step(STEP, &control, &mut world);
        t += STEP;
        if t >= next_print && t >= 1.4 {
            next_print += 0.05;
            let d = car.drive();
            let w = car.wheels();
            let rim = driven.iter().map(|&i| w[i].rim_speed).sum::<f32>() / driven.len() as f32;
            let fx: f32 = driven.iter().map(|&i| w[i].longitudinal_force).sum();
            let tr = car.tread_reports();
            let temp = tr[driven[0]].map(|r| r.surface - 273.15).unwrap_or(0.0);
            let grip = tr[driven[0]].map(|r| r.grip).unwrap_or(0.0);
            println!(
                "{:5.2} {:6.2} {:6.0} {:2} {:4.2} {:4.2} {:6.1} {:7.0} {:6.1} {:5.3}",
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
