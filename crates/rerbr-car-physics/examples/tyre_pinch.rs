//! Drop a complete Physical car onto a rigid plane. Run with
//! `cargo run --release -p rerbr-car-physics --example tyre_pinch -- CAR.json [tarmac|gravel]`.
//! Fit the car's own dry tarmac (default) or hard gravel tyre and corresponding variant
//! and setup. The plane stays hard to isolate suspension and tyre effects.
//!
//! Each row is a fresh drop from rest at the same mass and attitude. Heights are offsets above
//! placed_pose, impact speed is the body's downward speed entering the first step with tyre load.
//! Pressure and elastic work to first rim contact (J, no damping) are initial left wheel values.
//! The four pinch ratios are the simulated peaks over the first 0.4 s from contact. Compare the
//! share of heights exceeding 1 or 5 (nominal Realistic or Safe) across matched trials. Step phase
//! can move a single crossing. No random threshold, cut, body strike or damage feedback is applied.
//!
//! The setup rows use the playable tyre, the other three modes reproduce the earlier trials.
//! The starting temperatures, air at 20 °C, road at 30 °C and both trial gas references
//! are assumptions. Fixed pressure ignores ref_c. Drop counts do not estimate stage puncture rates.

use std::path::Path;

use rbr_car_spec::car::{Car as Spec, TyreSet};
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions, Car};
use rerbr_tyre_model::catalogue::{of, Built, Set};
use rerbr_tyre_model::flat::Flat;
use rerbr_tyre_model::tread::Inflation;

// Guessed limit used in the original comparison.
const TRIAL_GAS_LIMIT_C: f64 = 55.0;

fn drop_test(car: &mut Car, height: f32) -> (f32, [f32; 4]) {
    let mut pose = placed_pose(car);
    pose.position[2] += height;
    car.restart_discs();
    car.renew_tyres();
    car.place(pose);

    let mut peaks = [0.0_f32; 4];
    let mut impact = None;
    for step in 0..(1.5 / STEP).ceil() as usize {
        let down = -car.pose().velocity[2];
        car.step(STEP, &CarControl::default(), &mut FlatPlane);
        if impact.is_none() && car.wheels().iter().any(|w| w.load > 0.0) {
            impact = Some((step, down));
        }
        for (peak, pinch) in peaks.iter_mut().zip(car.tyre_pinch()) {
            assert!(pinch.is_finite());
            *peak = peak.max(pinch);
        }
        if let Some((first, speed)) = impact {
            if (step + 1 - first) as f32 * STEP >= 0.4 {
                assert!(car.resets().none(), "numeric reset at {height} m");
                return (speed, peaks);
            }
        }
    }
    panic!("no complete landing at {height} m");
}

// The fitted tyre is a linear spring until the rim starts compressing the crushed layer.
// Read its actual slope from the car to include the spec's spring and pressure changes.
fn work_to_rim(car: &Car, i: usize, tyre: &Built) -> f64 {
    let flat = Flat::new(tyre.rim_radius, tyre.reference_kpa, tyre.pressure_kpa, tyre.compound.vertical.stiffness);
    let travel = flat.bottom(f64::from(car.wheel_discs()[i].radius));
    0.5 * f64::from(car.tyre_vertical_stiffness(i, 0.0)) * travel * travel
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: tyre_pinch CAR.json [tarmac|gravel]")?;
    let surface = args.next().unwrap_or_else(|| "tarmac".into());
    let kind = match surface.as_str() {
        "tarmac" => 0,
        "gravel" => 3,
        _ => return Err(format!("unknown surface {surface}")),
    };
    let spec = Spec::read(Path::new(&path))?;
    let variant = spec.variant_for(&surface);
    if !spec.variants.is_empty() && variant.is_none() {
        return Err(format!("no variant for {surface}"));
    }
    let setup = spec.default_setup_for(&surface);
    let set = match spec.resolve(variant, setup)?.tyre_set {
        Some(TyreSet::Classic) => Set::Classic,
        _ => Set::Pro,
    };
    let tyre = of(set, kind);
    let fitted = catalogue::historical(&spec, tyre, &surface, setup)?;
    let playable = catalogue::sized_on(&spec, tyre, &surface, setup)?;
    let reference = tyre.thermal.ok_or("need a thermal tyre")?.reference_c;
    println!("mode,start_c,ref_c,front_kpa,rear_kpa,front_J,rear_J,drop_m,impact_mps,fl,fr,rl,rr,peak");
    for start_c in [20.0, 35.0, 60.0] {
        for (mode, reference_c) in
            [("setup", start_c), ("fixed", reference), ("gas", reference), ("cap55", TRIAL_GAS_LIMIT_C)]
        {
            if mode == "cap55" && reference <= TRIAL_GAS_LIMIT_C {
                continue;
            }
            let mut tyres = if mode == "setup" { playable.clone() } else { fitted.clone() };
            for tyre in &mut tyres {
                let params = tyre.thermal.as_mut().unwrap();
                *params = params.on_stage(start_c, 20.0, 30.0);
                params.inflation = if matches!(mode, "fixed" | "setup") {
                    Inflation::Fixed
                } else {
                    Inflation::Carcass { kpa: tyre.pressure_kpa, reference_c }
                };
            }
            let mut car = build_with(
                &spec,
                BuildOptions {
                    tyres: catalogue::boxes(&tyres),
                    variant: variant.map(str::to_owned),
                    setup: setup.map(str::to_owned),
                    ..Default::default()
                },
            )?;
            let [pf, _, pr, _] = car.tyre_pressures().map(|p| p / 1000.0);
            let front = work_to_rim(&car, 0, &tyres[0]);
            let rear = work_to_rim(&car, 2, &tyres[2]);

            // Reuse the suspension tables. Repeating a hard landing checks for state carried between drops.
            let check = drop_test(&mut car, 2.5);
            for cm in (25..=300).step_by(5) {
                let height = cm as f32 / 100.0;
                let (speed, ratios) = drop_test(&mut car, height);
                if cm == 250 {
                    assert_eq!((speed, ratios), check, "landing depends on previous drops");
                }
                let [fl, fr, rl, rr] = ratios;
                let peak = ratios.into_iter().fold(0.0, f32::max);
                println!(
                    "{mode},{start_c},{reference_c},{pf:.3},{pr:.3},{front:.3},{rear:.3},{height:.2},{speed:.4},{fl},{fr},{rl},{rr},{peak}"
                );
            }
        }
    }
    Ok(())
}
