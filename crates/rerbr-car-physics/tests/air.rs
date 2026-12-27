//! The car in thin and in hot air: the engine breathes it and the body pushes through it (`rerbr_car_physics::air`).

mod common;

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

const DT: f32 = 1.0 / 720.0;

/// The flat plane at a height, m.
struct Plateau(f32);

impl WorldQuery for Plateau {
    fn ground(&self, mut from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        from[2] -= self.0;
        let mut hit = FlatPlane.ground(from, dir, len)?;
        hit.point[2] += self.0;
        Some(hit)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

/// The synthetic car on a plateau at `height` on a day of `temperature` °C, rolling at `speed` m/s.
fn placed(height: f32, temperature: f32, speed: f32) -> Car {
    let mut car = common::build("realistic");
    car.set_air(temperature);
    let mut pose = placed_pose(&car);
    pose.position[2] += height;
    pose.velocity = [0.0, -speed, 0.0];
    car.place(pose);
    car
}

/// At full throttle the engine burns fuel by the air it draws, which follows the air's density: 78 % of sea level's 2000 m
/// up, 92 % on a day of 45 °C.
#[test]
fn the_engine_draws_the_air_at_the_car() {
    // Per turn of the crank, revving up in neutral as it passes one speed.
    let fuel = |height: f32, temperature: f32| {
        let mut car = placed(height, temperature, 0.0);
        while car.drive().engine_speed < 400.0 {
            car.step(DT, &CarControl { throttle: 1.0, ..Default::default() }, &mut Plateau(height));
        }
        let engine = car.engine_telemetry().0;
        assert!((engine.air_pressure - car.air().pressure).abs() < 1.0, "{} Pa", engine.air_pressure);
        engine.fuel_power / car.drive().engine_speed
    };
    let sea = fuel(0.0, 20.0);
    let (high, hot) = (fuel(2000.0, 20.0) / sea, fuel(0.0, 45.0) / sea);
    eprintln!("fuel per turn over sea level's: 2000 m {high:.3}, 45 °C {hot:.3}");
    assert!((high - 0.785).abs() < 0.03, "{high}");
    assert!((hot - 0.92).abs() < 0.03, "{hot}");
}

/// Coasting in neutral the car loses less speed in thin air: what the drag takes follows the density.
#[test]
fn thin_air_drags_less() {
    let lost = |height: f32| {
        // Over 2 s, once the placed car's standing wheels have spun up; less the rolling resistance's share, which is
        // nearly all there is at a walking pace.
        let coast = |speed: f32| {
            let mut car = placed(height, 20.0, speed);
            let mut run = |seconds: f32| {
                for _ in 0..(seconds / DT) as usize {
                    car.step(DT, &CarControl::default(), &mut Plateau(height));
                }
                car.pose().speed()
            };
            run(0.5) - run(2.0)
        };
        coast(50.0) - coast(5.0)
    };
    let (sea, high) = (lost(0.0), lost(2000.0));
    eprintln!("speed lost to the air in 2 s from 50 m/s: {sea:.2} m/s at sea level, {high:.2} m/s at 2000 m");
    assert!((high / sea - 0.785).abs() < 0.03, "{high} of {sea}");
}
