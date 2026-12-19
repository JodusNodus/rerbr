//! The road's roughness under the stage mesh (`Car::set_road_roughness`, `rerbr_car_contract::road`, `notes/physical-car.md`
//! "Force feedback detail"): off it leaves the ground as the world gives it, on it makes the wheels' loads vary with the
//! distance driven, about the same mean, in proportion to its scale.

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

mod common;

const DT: f32 = 1.0 / 720.0;
const FREE: CarControl =
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };

fn build(roughness: f32) -> Car {
    let spec = common::synthetic();
    let tyres =
        rerbr_car_physics::catalogue::boxes(&rerbr_car_physics::catalogue::sized(&spec, 0, "tarmac", None).unwrap());
    let mut car = rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions { tyres, engine: "curve".into(), ..Default::default() },
    )
    .expect("builds");
    car.set_road_roughness(roughness);
    car
}

/// The front left wheel's load, mean and standard deviation, rolling 20 m/s for 2 s on the plane after a 1 s settle.
fn rolling(roughness: f32) -> (f32, f32) {
    let mut car = build(roughness);
    let mut pose = placed_pose(&car);
    let forward = pose.forward();
    pose.velocity = forward.map(|f| 20.0 * f);
    car.place(pose);
    let mut plane = FlatPlane;
    for _ in 0..720 {
        car.step(DT, &FREE, &mut plane);
    }
    let loads: Vec<f32> = (0..1440)
        .map(|_| {
            car.step(DT, &FREE, &mut plane);
            car.wheels()[0].load
        })
        .collect();
    let mean = loads.iter().sum::<f32>() / loads.len() as f32;
    let var = loads.iter().map(|l| (l - mean) * (l - mean)).sum::<f32>() / loads.len() as f32;
    (mean, var.sqrt())
}

#[test]
fn the_roughness_varies_the_loads_about_the_same_mean_in_proportion_to_its_scale() {
    let (flat_mean, flat_std) = rolling(0.0);
    let (mean, std) = rolling(1.0);
    let (_, double) = rolling(2.0);
    assert!(flat_std < 0.01 * flat_mean, "a flat road varies the load {flat_std} N");
    assert!(std > 0.02 * mean && std < 0.5 * mean, "the load varies {std} N about {mean}");
    assert!((mean - flat_mean).abs() < 0.05 * flat_mean, "the mean moved: {mean} against {flat_mean}");
    assert!((double / std - 2.0).abs() < 0.4, "{std} N at 1, {double} N at 2");
}
