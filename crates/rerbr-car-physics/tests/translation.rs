//! The same car and plane at two stage locations must give the same motion.
//! At 720 Hz even normal driving can move a body by less than a world-coordinate
//! float's spacing along one axis.

use crate::validation_support;

use glam::Vec3;
use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::air::{Air, AMBIENT_C, KELVIN};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use validation_support::golf;

const DT: f32 = 1.0 / 720.0;
/// The step the turn starts at: the engine has come down to its idle.
const TURN_IN: i32 = 2160;
const OFFSET: Vec3 = Vec3::new(5000.0, -6000.0, 500.0);

struct Road(f32);

impl WorldQuery for Road {
    fn ground(&self, mut from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        from[2] -= self.0;
        let mut hit = FlatPlane.ground(from, dir, len)?;
        hit.point[2] = self.0;
        Some(hit)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

#[test]
fn submillimetre_steps_accumulate_at_stage_coordinates() {
    if validation_support::no_car() {
        return;
    }
    // Compare to an identical drop at rest. The body pitches as the hubs extend,
    // so the reported body origin moves slightly even without forward velocity.
    let drop = |speed: f32| {
        let mut car = golf();
        let mut pose = placed_pose(&car);
        pose.position = [5000.0, -6000.0, 10.0];
        pose.velocity = [0.0, -speed, 0.0];
        car.place(pose);
        for _ in 0..360 {
            car.step(DT, &CarControl::default(), &mut FlatPlane);
        }
        car.pose().position[1]
    };
    let distance = drop(0.0) - drop(0.15);
    eprintln!("distance {distance} m");
    assert!((distance - 0.075).abs() < 0.0005);
}

#[test]
fn a_braking_turn_is_independent_of_stage_origin() {
    if validation_support::no_car() {
        return;
    }
    turn_at(OFFSET.with_z(0.0), 0.4);
}

/// The height thins the air. A day as much colder makes it as dense, so the aero is the same; it also cools the brake
/// discs, so this turn has no braking. The engine breathes the pressure, so it comes to its idle another way and turns the
/// body as it does: the two are compared from the turn on.
#[test]
fn a_turn_is_independent_of_the_stage_s_height() {
    if validation_support::no_car() {
        return;
    }
    turn_at(OFFSET, 0.0);
}

/// Two cars in the same turn, the brakes at `brake` in its last second, one at the stage's origin and one at `offset`
/// from it, in air of the same density.
fn turn_at(offset: Vec3, brake: f32) {
    let mut cars = [golf(), golf()];
    let share = Air::at(offset.z, AMBIENT_C).density() / Air::default().density();
    cars[1].set_air((AMBIENT_C + KELVIN) * share - KELVIN);
    let mut pose = placed_pose(&cars[0]);
    // Start at exactly the same representable height at either elevation.
    pose.position[2] = (pose.position[2] * 1024.0).round() / 1024.0;
    pose.velocity = [0.0, -25.0, 0.0];
    cars[0].place(pose);
    pose.position = (Vec3::from_array(pose.position) + offset).to_array();
    cars[1].place(pose);

    let mut load_error = 0.0f32;
    let mut yaw_error = 0.0f32;
    let (mut position_error, mut apart) = (Vec3::ZERO, Vec3::ZERO);
    let settled = if offset.z == 0.0 { 0 } else { TURN_IN };
    for i in 0..TURN_IN + 1440 {
        let control = CarControl {
            steering: 0.12 * ((i - TURN_IN) as f32 / 360.0).clamp(0.0, 1.0),
            brake: if i >= TURN_IN + 720 { brake } else { 0.0 },
            ..CarControl::default()
        };
        cars[0].step(DT, &control, &mut Road(0.0));
        cars[1].step(DT, &control, &mut Road(offset.z));
        let [a, b] = &cars;
        for (u, v) in a.wheels().into_iter().zip(b.wheels()).filter(|_| i >= settled) {
            load_error = load_error.max((u.load - v.load).abs());
        }
        yaw_error = yaw_error.max((a.body().angular_velocity[2] - b.body().angular_velocity[2]).abs());
        let delta = Vec3::from_array(b.pose().position) - offset - Vec3::from_array(a.pose().position);
        if i == settled {
            apart = delta;
        }
        position_error = position_error.max((delta - apart).abs());
    }
    // Telemetry still reports the surface in stage coordinates.
    assert!(cars[1].ground_reads().iter().all(|hit| hit[2] == offset.z));
    eprintln!("peak errors {position_error:?} m, {load_error} N, {yaw_error} rad/s");
    assert!(position_error.max_element() < 0.0005);
    assert!(load_error < 0.1);
    assert!(yaw_error < 1e-5);
}
