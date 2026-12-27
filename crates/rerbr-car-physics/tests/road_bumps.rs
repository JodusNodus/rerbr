//! The surface's bumps under the wheels (`Car::set_road_bumps`): off the ground is the mesh's, on the wheels' loads vary
//! about the same mean, more on higher bumps.

mod common;

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

const DT: f32 = 1.0 / 720.0;

/// The flat plane with waves of a height, m, 0.8 m long: NGP's fine gravel at 4 mm.
struct Waves(f32);

impl WorldQuery for Waves {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        FlatPlane.ground(from, dir, len)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
    fn bump(&self, hit: &GroundHit) -> f32 {
        let sine = |at: f32| (std::f32::consts::TAU * at / 0.8).sin();
        self.0 * (sine(hit.point[0]) + sine(hit.point[1]))
    }
}

/// The front left wheel's load each step of 2 s at 20 m/s in neutral, after 1 s to settle, and the car.
fn rolling(on: bool, height: f32) -> (Vec<f32>, Car) {
    let mut car = common::build("curve");
    car.set_road_bumps(on);
    let mut pose = placed_pose(&car);
    pose.velocity = pose.forward().map(|f| 20.0 * f);
    car.place(pose);
    let mut world = Waves(height);
    let loads = (0..2160).map(|_| {
        car.step(DT, &CarControl::default(), &mut world);
        car.wheels()[0].load
    });
    (loads.collect::<Vec<_>>().split_off(720), car)
}

fn mean_and_spread(loads: &[f32]) -> (f32, f32) {
    let mean = loads.iter().sum::<f32>() / loads.len() as f32;
    (mean, (loads.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / loads.len() as f32).sqrt())
}

#[test]
fn a_car_that_does_not_ride_them_has_the_mesh_alone() {
    let (loads, car) = rolling(false, 0.004);
    let (flat, on_flat) = rolling(true, 0.0);
    assert_eq!(loads, flat);
    assert_eq!(car.pose(), on_flat.pose());
}

#[test]
fn the_bumps_vary_the_loads_about_the_same_mean() {
    let (flat, still) = mean_and_spread(&rolling(false, 0.0).0);
    let (loads, car) = rolling(true, 0.004);
    let (mean, spread) = mean_and_spread(&loads);
    let (_, low) = mean_and_spread(&rolling(true, 0.002).0);
    eprintln!("load {flat:.0} N flat; {mean:.0} +- {spread:.0} N on 4 mm waves, {low:.0} N on 2 mm");
    assert!((mean - flat).abs() < 0.03 * flat, "{mean} against {flat}");
    assert!(still < 0.01 * flat && spread > 0.1 * flat, "{still} and {spread} N");
    assert!((spread / low - 2.0).abs() < 0.4, "{spread} against {low}");
    // What is read of the ground is the mesh, for the body's contacts and the picture.
    assert!(car.ground_reads().iter().all(|hit| hit[2] == 0.0));
}
