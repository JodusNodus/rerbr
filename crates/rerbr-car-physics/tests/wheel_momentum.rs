//! Wheel spin and body rotation in flight, measured through the public car contract.
use crate::validation_support;
use glam::Vec3;
use rbr_car_spec::car::Crank;
use rerbr_car_contract::worlds::Empty;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::{
    support::{placed_pose, FlatPlane},
    Car,
};
use validation_support::{golf, golf_resolved, DT};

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
    if validation_support::no_car() {
        return;
    }
    for dt in [DT, 1. / 720.] {
        let mut coast = rolling(dt);
        let mut brake = rolling(dt);
        let control = CarControl { brake: 1., ..Default::default() };
        // Same initial state and external forces. Only the internal brake impulse differs.
        coast.step(dt, &CarControl::default(), &mut Empty);
        brake.step(dt, &control, &mut Empty);
        let (c0, w0) = momenta(&coast);
        let (c1, w1) = momenta(&brake);
        let lost = w0 - w1;
        let gained = c1 - c0;
        assert!(lost.length() > 1.);
        assert!((lost - gained).length() < 0.01 * lost.length(), "{dt}: lost {lost:?}, gained {gained:?}");
        for _ in 1..(0.3 / dt) as usize {
            coast.step(dt, &CarControl::default(), &mut Empty);
            brake.step(dt, &control, &mut Empty);
        }
        assert!(brake.wheels().iter().all(|w| !w.on_ground && w.spin.abs() < 0.01));
        let pitch = brake.body().angular_velocity[0] - coast.body().angular_velocity[0];
        assert!((0.1..0.35).contains(&pitch), "{dt}: {pitch}");
    }
}

#[test]
fn accelerating_the_driven_wheels_raises_the_nose_in_flight() {
    if validation_support::no_car() {
        return;
    }
    for dt in [DT, 1. / 720.] {
        let mut car = golf();
        car.place(placed_pose(&car));
        let mut coast = golf();
        coast.place(placed_pose(&coast));
        for i in 0..(0.3 / dt) as usize {
            car.step(
                dt,
                &CarControl { throttle: 1., flags: if i == 0 { 4 } else { 0 }, gear: Some(1), ..Default::default() },
                &mut Empty,
            );
            coast.step(dt, &CarControl::default(), &mut Empty);
        }
        let spin = momenta(&car).1.length();
        let pitch = car.body().angular_velocity[0] - coast.body().angular_velocity[0];
        assert!(spin > 30. && pitch < -0.02, "{dt}: spin {spin}, pitch {pitch}");
    }
}

/// What the body's turn rate gains in the air, rad/s `[nose up, right side down]`, in `seconds` of `throttle` after a second
/// of `before`, in neutral with the engine lying as `crank`.
fn gained(crank: Crank, before: f32, throttle: f32, seconds: f32) -> [f32; 2] {
    let mut spec = golf_resolved();
    spec.engine.crank = Some(crank);
    let mut car = rerbr_car_physics::build(&spec).expect("builds");
    car.place(placed_pose(&car));
    let mut run = |throttle: f32, seconds: f32| {
        for _ in 0..(seconds / DT) as usize {
            car.step(DT, &CarControl { throttle, ..Default::default() }, &mut Empty);
        }
        car.body().angular_velocity
    };
    let (from, to) = (run(before, 1.0), run(throttle, seconds));
    // About the body's axes: x to the left, y to the rear.
    [from[0] - to[0], from[1] - to[1]]
}

/// In neutral the wheels take nothing: what turns the body is the crank alone. One that turns as the wheels do lifts the
/// nose as it speeds up and drops it on a lift; one along the car, its clutch behind, leans the car right and back.
#[test]
fn revving_and_lifting_in_flight_turn_the_body_by_how_the_engine_lies() {
    if validation_support::no_car() {
        return;
    }
    for (crank, way) in [
        (Crank::Across, [1.0, 0.0]),
        (Crank::AcrossReversed, [-1.0, 0.0]),
        (Crank::Along, [0.0, 1.0]),
        (Crank::AlongReversed, [0.0, -1.0]),
    ] {
        let (revved, lifted) = (gained(crank, 0.0, 1.0, 0.3), gained(crank, 1.0, 0.0, 0.5));
        for axis in 0..2 {
            let (up, down) = (revved[axis], lifted[axis]);
            if way[axis] == 0.0 {
                assert!(up.abs() < 0.001 && down.abs() < 0.001, "{crank:?}: revved {revved:?}, lifted {lifted:?}");
            } else {
                assert!(up * way[axis] > 0.02, "{crank:?}: revved {revved:?}");
                assert!(down * way[axis] < -0.01, "{crank:?}: lifted {lifted:?}");
            }
        }
    }
}

#[test]
fn steering_in_flight_transfers_the_change_in_spin_direction() {
    if validation_support::no_car() {
        return;
    }
    let mut straight = rolling(DT);
    let mut turning = rolling(DT);
    // Let both suspensions reach full droop before swinging the front axles.
    for car in [&mut straight, &mut turning] {
        for _ in 0..40 {
            car.step(DT, &CarControl::default(), &mut Empty);
        }
    }
    straight.step(DT, &CarControl::default(), &mut Empty);
    turning.step(DT, &CarControl { steering: 1.0, ..Default::default() }, &mut Empty);
    let (c0, w0) = momenta(&straight);
    let (c1, w1) = momenta(&turning);
    let lost = w0 - w1;
    let gained = c1 - c0;
    assert!(lost.length() > 10.);
    assert!((lost - gained).length() < 0.01 * lost.length(), "lost {lost:?}, gained {gained:?}");
}

/// Mass-weighted centre using actual hub positions, including suspension travel.
fn centre(car: &Car) -> Vec3 {
    let pose = car.pose();
    let mut mass = car.body().mass;
    let mut sum = mass * Vec3::from_array(pose.to_world(car.sprung_cg()));
    for (i, wheel) in car.wheels().iter().enumerate() {
        let hub = car.corner(i).unsprung_mass;
        mass += hub;
        sum += hub * Vec3::from_array(pose.to_world(wheel.pose.anchor));
    }
    sum / mass
}

fn flight_velocity(roll: f32, delta: Vec3, dt: f32) -> Vec3 {
    let mut car = golf();
    let mut pose = placed_pose(&car);
    pose.orientation = glam::Quat::from_rotation_y(roll).to_array();
    car.place(pose);
    let steps = (0.25 / dt).round() as usize;
    let fly = |car: &mut Car| {
        for _ in 0..steps {
            car.step(dt, &CarControl::default(), &mut Empty);
        }
    };
    fly(&mut car);
    let mass = car.total_mass();
    car.apply_impulse(car.pose().to_world(car.sprung_cg()), (mass * delta).to_array());
    fly(&mut car);
    let start = centre(&car);
    fly(&mut car);
    (centre(&car) - start) / (steps as f32 * dt)
}

#[test]
fn the_hubs_share_an_impulse_at_any_roll_angle() {
    if validation_support::no_car() {
        return;
    }
    // Subtract a coasting twin so gravity cancels. Allow for drag on the falling
    // car's side and the one-step lag in the carrier acceleration.
    for dt in [DT, DT * 0.5] {
        for roll in [0., 0.6, std::f32::consts::FRAC_PI_2] {
            let base = flight_velocity(roll, Vec3::ZERO, dt);
            for delta in [Vec3::X, Vec3::Z, -Vec3::Z] {
                let actual = flight_velocity(roll, delta, dt) - base;
                assert!((actual - delta).length() < 0.02, "roll {roll}, dt {dt}, wanted {delta:?}, got {actual:?}");
            }
        }
    }
}

#[test]
fn stopping_a_free_rear_wheel_heats_the_disc_by_its_kinetic_energy() {
    if validation_support::no_car() {
        return;
    }
    for brake in [0.5, 1.0] {
        let mut car = golf();
        let mut start = placed_pose(&car);
        start.velocity = [0., -0.5, 0.];
        car.place(start);
        for _ in 0..100 {
            car.step(DT, &CarControl::default(), &mut FlatPlane);
        }
        let spin = car.wheels()[2].spin;
        let energy = 0.5 * car.corner(2).wheel_inertia * spin * spin;
        assert!(energy > 0.5);
        let mut expected = car.corner(2).disc;
        let pedal = CarControl { brake, ..Default::default() };
        car.step(DT, &pedal, &mut Empty);
        assert_eq!(car.wheels()[2].spin, 0.);
        let work = car.brake_work().unwrap()[2];
        // All of it but the bearings' part, their drag beside the brake's hundreds of N m.
        assert!((0.0..0.01 * energy).contains(&(energy - work)), "{brake}: {work} J vs {energy} J");
        expected.step(DT, work / DT, 1., car.pose().speed(), 20.);
        assert!((car.corner(2).disc.temp - expected.temp).abs() < 1e-5);
        car.step(DT, &pedal, &mut Empty);
        assert_eq!(car.brake_work().unwrap()[2], 0.);
    }
}

#[test]
fn rolling_braking_transfers_weight_to_the_front() {
    if validation_support::no_car() {
        return;
    }
    // Compare steady braking with coasting. Differencing removes the static
    // load split and most of the aero. Losing wheel spin also pitches the nose down.
    for dt in [DT, 1. / 720.] {
        let run = |brake| {
            let mut car = rolling(dt);
            let c = CarControl { brake, ..Default::default() };
            for _ in 0..(0.7 / dt) as usize {
                car.step(dt, &c, &mut FlatPlane);
            }
            let speed = car.pose().speed();
            let spin = momenta(&car).1.x;
            let height = car.pose().to_world(car.body().cg)[2];
            let mut load = 0.;
            let n = (0.5 / dt) as usize;
            for _ in 0..n {
                car.step(dt, &c, &mut FlatPlane);
                let wheels = car.wheels();
                load += wheels[0].load + wheels[1].load;
            }
            let time = n as f32 * dt;
            let decel = (speed - car.pose().speed()) / time;
            let spin_loss = (spin - momenta(&car).1.x) / time;
            let base = (car.wheels()[0].pose.centre()[1] - car.wheels()[2].pose.centre()[1]).abs();
            let transfer = (car.total_mass() * decel * height + spin_loss) / base;
            (load / n as f32, transfer)
        };
        let (f0, t0) = run(0.);
        let (f1, t1) = run(0.4);
        let (actual, expected) = (f1 - f0, t1 - t0);
        eprintln!("{dt} observed {actual}, predicted {expected}");
        assert!(expected > 500. && (actual - expected).abs() < 0.06 * expected);
    }
}

#[test]
fn settling_a_fresh_car_does_not_launch_it_from_below_the_road() {
    if validation_support::no_car() {
        return;
    }
    for dt in [DT, 1. / 720.] {
        let mut car = golf();
        let height = car.origin_height_at_init();
        assert!((car.pose().position[2] - height).abs() < 1e-5);
        car.settle(dt, &mut FlatPlane, 2.);
        assert!(car.pose().speed() < 0.05);
        assert!(car.wheels().iter().all(|w| w.on_ground));
    }
}
