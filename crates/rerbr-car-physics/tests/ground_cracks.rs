//! A crack in the ground under a wheel's centre ray is not a gap under the tyre (`notes/physical-car.md`, "Cracks in the
//! ground"): the wheel takes the contact of the tyre's two edge rays, as NGP's probe does, and stays on the ground.

use std::cell::RefCell;

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

use crate::common;

const DT: f32 = 1.0 / 720.0;
const FREE: CarControl =
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };

/// The flat plane with a lengthwise crack (no face) of `half` m either side of the line `x = at`, and a log of the
/// first ray's origin of each step (the first wheel's centre ray).
struct Cracked {
    at: Option<f32>,
    half: f32,
    first: RefCell<Option<[f32; 3]>>,
}

impl WorldQuery for Cracked {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        self.first.borrow_mut().get_or_insert(from);
        if self.at.is_some_and(|at| (from[0] - at).abs() < self.half) {
            return None;
        }
        FlatPlane.ground(from, dir, len)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

fn build() -> Car {
    let spec = common::synthetic();
    let tyres =
        rerbr_car_physics::catalogue::boxes(&rerbr_car_physics::catalogue::sized(&spec, 0, "tarmac", None).unwrap());
    rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions { tyres, engine: "curve".into(), ..Default::default() },
    )
    .expect("builds")
}

#[test]
fn a_crack_under_the_centre_ray_leaves_the_wheel_on_the_ground() {
    let mut car = build();
    let mut plane = Cracked { at: None, half: 0.0, first: RefCell::new(None) };
    car.place(placed_pose(&car));
    car.settle(DT, &mut plane, 1.5);
    plane.first.take();
    car.step(DT, &FREE, &mut plane);
    let centre_ray = plane.first.take().expect("the step cast its rays");
    let whole = car.wheels()[0];
    assert!(whole.on_ground && whole.load > 500.0, "{whole:?}");

    // A crack 8 cm wide under that wheel's centre line, narrower than the tyre: for a second the wheel stays down,
    // under the same load.
    let mut cracked = Cracked { at: Some(centre_ray[0]), half: 0.04, first: RefCell::new(None) };
    for _ in 0..720 {
        car.step(DT, &FREE, &mut cracked);
        let w = car.wheels()[0];
        assert!(w.on_ground, "the wheel left the ground over a crack");
        assert!((w.load - whole.load).abs() < 0.2 * whole.load, "{} against {}", w.load, whole.load);
    }

    // A gap wider than the tyre and the car's wheel is off the ground, as it should be.
    let mut gap = Cracked { at: Some(centre_ray[0]), half: 0.6, first: RefCell::new(None) };
    car.step(DT, &FREE, &mut gap);
    assert!(!car.wheels()[0].on_ground);
}
