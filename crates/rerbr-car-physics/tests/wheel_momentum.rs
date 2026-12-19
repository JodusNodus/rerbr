//! Wheel spin and body rotation in flight, measured through the public car contract.
mod validation_support;
use glam::Vec3;
use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::{
    support::{placed_pose, FlatPlane},
    Car,
};
use validation_support::{golf, DT};

struct Air;
impl WorldQuery for Air {
    fn ground(&self, _: [f32; 3], _: [f32; 3], _: f32) -> Option<GroundHit> {
        None
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

fn rolling(dt: f32) -> Car {
    let mut car = golf();
    let mut p = placed_pose(&car);
    p.velocity = [0., -25., 0.];
    car.place(p);
    for _ in 0..(1.5 / dt) as usize {
        car.step(dt, &CarControl::default(), &mut FlatPlane);
    }
    car
}

fn momenta(car: &Car) -> (Vec3, Vec3) {
    let body = car.body();
    let [roll, pitch, yaw] = body.inertia;
    let chassis = Vec3::from_array(body.angular_velocity) * Vec3::new(pitch, roll, yaw);
    let mut spin = Vec3::ZERO;
    for (i, w) in car.wheels().iter().enumerate() {
        let side = if i % 2 == 0 { 1. } else { -1. };
        spin += Vec3::from_array(w.pose.axle) * side * w.spin * car.corner(i).wheel_inertia;
    }
    let world = |v: Vec3| Vec3::from_array(car.pose().rotate(v.to_array()));
    (world(chassis), world(spin))
}

#[test]
fn braking_transfers_the_lost_wheel_momentum_to_the_body() {
    for dt in [DT, 1. / 720.] {
        let mut coast = rolling(dt);
        let mut brake = rolling(dt);
        let control = CarControl { brake: 1., ..Default::default() };
        // Same initial state and external forces. Only the internal brake impulse differs.
        coast.step(dt, &CarControl::default(), &mut Air);
        brake.step(dt, &control, &mut Air);
        let (c0, w0) = momenta(&coast);
        let (c1, w1) = momenta(&brake);
        let lost = w0 - w1;
        let gained = c1 - c0;
        assert!(lost.length() > 1.);
        assert!((lost - gained).length() < 0.01 * lost.length(), "{dt}: lost {lost:?}, gained {gained:?}");
        for _ in 1..(0.3 / dt) as usize {
            coast.step(dt, &CarControl::default(), &mut Air);
            brake.step(dt, &control, &mut Air);
        }
        assert!(brake.wheels().iter().all(|w| !w.on_ground && w.spin.abs() < 0.01));
        let pitch = brake.body().angular_velocity[0] - coast.body().angular_velocity[0];
        assert!((0.1..0.35).contains(&pitch), "{dt}: {pitch}");
    }
}

#[test]
fn accelerating_the_driven_wheels_raises_the_nose_in_flight() {
    for dt in [DT, 1. / 720.] {
        let mut car = golf();
        car.place(placed_pose(&car));
        let mut coast = golf();
        coast.place(placed_pose(&coast));
        for i in 0..(0.3 / dt) as usize {
            car.step(
                dt,
                &CarControl { throttle: 1., flags: if i == 0 { 4 } else { 0 }, gear: Some(1), ..Default::default() },
                &mut Air,
            );
            coast.step(dt, &CarControl::default(), &mut Air);
        }
        let spin = momenta(&car).1.length();
        let pitch = car.body().angular_velocity[0] - coast.body().angular_velocity[0];
        assert!(spin > 30. && pitch < -0.02, "{dt}: spin {spin}, pitch {pitch}");
    }
}

#[test]
fn steering_in_flight_transfers_the_change_in_spin_direction() {
    let mut straight = rolling(DT);
    let mut turning = rolling(DT);
    // Let both suspensions reach full droop before swinging the front axles.
    for car in [&mut straight, &mut turning] {
        for _ in 0..40 {
            car.step(DT, &CarControl::default(), &mut Air);
        }
    }
    straight.step(DT, &CarControl::default(), &mut Air);
    turning.step(DT, &CarControl { steering: 1.0, ..Default::default() }, &mut Air);
    let (c0, w0) = momenta(&straight);
    let (c1, w1) = momenta(&turning);
    let lost = w0 - w1;
    let gained = c1 - c0;
    assert!(lost.length() > 10.);
    assert!((lost - gained).length() < 0.01 * lost.length(), "lost {lost:?}, gained {gained:?}");
}
