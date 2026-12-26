//! The side doors once a hit broke their latch: each swings on its front hinge by the car's own acceleration, the air
//! pushing it shut. Ours, for the picture only: a door has no contact and gives the car no force. A door the rules call
//! torn off still hangs at its stop (it has no body to fall as).

use rbr_recording::detach::{DoorAngle, DOOR_REST_ANGLE};
use rerbr_car_contract::CarPose;

/// How far a door opens, rad, and the part of its speed the stop gives back (G: a road car's door check, about 70
/// degrees).
const OPEN: f32 = 1.2;
const STOP_RESTITUTION: f32 = 0.3;
/// A door panel's length from the hinge, m, its mass, kg, and its area, m² (G: a stripped rally car's door).
const LENGTH: f32 = 1.0;
const MASS: f32 = 15.0;
const AREA: f32 = 0.8;
const AIR: f32 = 1.2;
/// The hinge's friction, as a rate of the swing's decay, 1/s (G).
const FRICTION: f32 = 1.5;
const GRAVITY: f32 = 9.80665;

/// The two side doors, left and right: how far each is open (rad) and its rate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Doors {
    swing: [(f32, f32); 2],
    /// The car's velocity at the last step (world).
    velocity: Option<[f32; 3]>,
}

impl Doors {
    /// A step of `dt` with the car at `pose`; a latched door is shut.
    pub fn step(&mut self, dt: f32, pose: &CarPose, latched: [bool; 2]) {
        let was = self.velocity.replace(pose.velocity).unwrap_or(pose.velocity);
        if latched == [true; 2] {
            self.swing = Default::default();
            return;
        }
        // What the doors feel in the car, by its axes (left, back, up): gravity less the car's own acceleration.
        let [x, y, z, w] = pose.orientation;
        let to_body = CarPose { position: [0.0; 3], orientation: [-x, -y, -z, w], velocity: [0.0; 3] };
        let pull: [f32; 3] =
            std::array::from_fn(|k| -(pose.velocity[k] - was[k]) / dt - if k == 2 { GRAVITY } else { 0.0 });
        let (pull, speed) = (to_body.rotate(pull), -to_body.rotate(pose.velocity)[1]);
        for (door, latched) in latched.into_iter().enumerate() {
            if latched {
                self.swing[door] = (0.0, 0.0);
                continue;
            }
            let (angle, rate) = self.swing[door];
            let outward = if door == 0 { pull[0] } else { -pull[0] };
            // A uniform panel about its edge: inertia m l² / 3, the pull and the air at its middle.
            let (sin, cos) = libm::sincosf(angle);
            let air = 0.5 * AIR * AREA * speed * speed.abs() * sin / MASS;
            let turn = 1.5 / LENGTH * (outward * cos - pull[1] * sin - air);
            let rate = (rate + turn * dt) / (1.0 + FRICTION * dt);
            let angle = angle + rate * dt;
            self.swing[door] = match angle {
                a if a <= 0.0 => (0.0, 0.0),
                a if a >= OPEN => (OPEN, -STOP_RESTITUTION * rate),
                a => (a, rate),
            };
        }
    }

    /// The hinge angles as DOR1 has them: the rest angle shut, less as a door opens.
    pub fn angles(&self) -> [DoorAngle; 2] {
        std::array::from_fn(|k| DoorAngle { part: k as u32, angle: DOOR_REST_ANGLE - self.swing[k].0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 720.0;

    /// The car upright, nose along -y, at `velocity`.
    fn at(velocity: [f32; 3]) -> CarPose {
        CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity }
    }

    #[test]
    fn a_latched_door_stays_shut_and_a_loose_one_swings_out_away_from_the_push() {
        let mut doors = Doors::default();
        // Pushed to the right (body -x) at 1 g for half a second: only the loose left door swings, outwards.
        for k in 0..360 {
            doors.step(DT, &at([-GRAVITY * k as f32 * DT, 0.0, 0.0]), [false, true]);
        }
        let [left, right] = doors.angles();
        assert!(left.angle < -0.5 && left.angle >= DOOR_REST_ANGLE - OPEN, "{left:?}");
        assert_eq!(right.angle, DOOR_REST_ANGLE);
        // Driving on straight at 30 m/s, the air shuts it.
        for _ in 0..3 * 720 {
            doors.step(DT, &at([0.0, -30.0, 0.0]), [false, true]);
        }
        assert!(doors.angles()[0].angle > -0.1, "{:?}", doors.angles());
    }

    #[test]
    fn a_stopped_crash_throws_a_loose_door_open_no_further_than_its_stop() {
        let mut doors = Doors { swing: [(0.2, 0.0); 2], velocity: Some([0.0, 10.0, 0.0]) };
        // 10 m/s backwards to rest in one step: thrown against the stop and back, never past it.
        for _ in 0..720 {
            doors.step(DT, &at([0.0; 3]), [false, false]);
            assert!(doors.angles().iter().all(|d| (DOOR_REST_ANGLE - OPEN..=DOOR_REST_ANGLE).contains(&d.angle)));
        }
    }
}
