//! The rescue helicopter's flight (ours), physics axes (z up), seconds after the call: it comes in level along a
//! straight line at cruise speed, slows down (its nose up), comes down over the site and lands at [`LAND`] (the retail
//! one touched down 19.6 s after the call), its rotors running on for [`SPIN_DOWN`] and then winding down. It stays.
//!
//! Horizontally it is [`remaining`] metres out: at [`CRUISE_SPEED`] until [`CRUISE_END`], then slowing by a
//! smoothstep to a hover over the site at [`OVER`]. Its height over the site is the cruise height until
//! [`DESCENT_START`], then a smoothstep down to the ground at [`LAND`]: no speed at the end of either.

use glam::{Mat4, Quat, Vec2, Vec3};

pub const CRUISE_SPEED: f32 = 35.0;
pub const CRUISE_END: f32 = 6.0;
/// Over the site, hovering.
pub const OVER: f32 = 18.0;
pub const DESCENT_START: f32 = 7.0;
/// Touchdown.
pub const LAND: f32 = 19.5;
/// After the touchdown the rotors run on this long, then wind down with [`SPIN_DOWN_TIME`].
pub const SPIN_DOWN: f32 = 5.0;
const SPIN_DOWN_TIME: f32 = 7.0;
/// The rotors' speed in flight, rad/s (drawn, not the real 40: a four-blade rotor at 60 frames a second).
const MAIN_SPEED: f32 = 27.0;
const TAIL_SPEED: f32 = 61.0;
/// The nose drops by this at cruise speed, radians, and rises by this share of the deceleration's angle.
const CRUISE_PITCH: f32 = 0.1;
const FLARE: f32 = 0.6;
/// The sway while hovering, radians, and the height below which the helicopter takes the ground's slope, metres.
const SWAY: f32 = 0.02;
const SETTLE: f32 = 3.0;
const GRAVITY: f32 = 9.81;

fn smoothstep(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The horizontal distance still to fly at time `t`, metres.
pub fn remaining(t: f32) -> f32 {
    let slow = OVER - CRUISE_END;
    if t < CRUISE_END {
        return CRUISE_SPEED * ((CRUISE_END - t.max(0.0)) + 0.5 * slow);
    }
    // The integral of 1 - smoothstep from u to 1.
    let u = ((t - CRUISE_END) / slow).clamp(0.0, 1.0);
    CRUISE_SPEED * slow * (0.5 - u + u.powi(3) - 0.5 * u.powi(4))
}

/// The approach's length: how far out it starts.
pub fn length() -> f32 {
    remaining(0.0)
}

/// The horizontal speed at `t`, m/s, and its rate (negative slowing), m/s².
fn speed(t: f32) -> (f32, f32) {
    if t < CRUISE_END {
        return (CRUISE_SPEED, 0.0);
    }
    let slow = OVER - CRUISE_END;
    let u = ((t - CRUISE_END) / slow).clamp(0.0, 1.0);
    (CRUISE_SPEED * (1.0 - smoothstep(u)), -CRUISE_SPEED * 6.0 * u * (1.0 - u) / slow)
}

/// The share of the cruise height left at `t`.
pub fn height_share(t: f32) -> f32 {
    1.0 - smoothstep((t - DESCENT_START) / (LAND - DESCENT_START))
}

/// The main and tail rotors' turn at `t`, radians.
pub fn rotors(t: f32) -> (f32, f32) {
    let start = LAND + SPIN_DOWN;
    let turned =
        if t < start { t.max(0.0) } else { start + SPIN_DOWN_TIME * (1.0 - (-(t - start) / SPIN_DOWN_TIME).exp()) };
    (MAIN_SPEED * turned, TAIL_SPEED * turned)
}

/// The flight: where the helicopter lands, the way it comes from and how high it flies in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    /// The ground under the main rotor's axis on landing (physics axes), and the ground's normal there.
    pub site: Vec3,
    pub normal: Vec3,
    /// Unit, horizontal: from the site toward where it comes from.
    pub from: Vec2,
    /// The cruise height over the site, metres.
    pub cruise: f32,
    /// The sway's phase (seeded).
    pub phase: f32,
}

impl Flight {
    /// The point under the main rotor's axis at `t` (the skids' height), physics axes.
    pub fn position(&self, t: f32) -> Vec3 {
        let along = self.from * remaining(t);
        self.site + Vec3::new(along.x, along.y, self.cruise * height_share(t))
    }

    /// The helicopter's model (glTF frame: y up, nose +z) to the physics frame at `t`.
    pub fn pose(&self, t: f32) -> Mat4 {
        let position = self.position(t);
        let (v, rate) = speed(t);
        let pitch = FLARE * (-rate / GRAVITY).atan() - CRUISE_PITCH * v / CRUISE_SPEED;
        let height = position.z - self.site.z;
        let airborne = (height / SETTLE).clamp(0.0, 1.0);
        let hover = airborne * (1.0 - v / CRUISE_SPEED);
        let sway = SWAY * hover;
        let roll = sway * (0.9 * t + self.phase).sin();
        let bob = 0.5 * sway * (1.3 * t + 2.0 * self.phase).sin();
        // Nose to -from: the model's nose (+z, physics -y after the frame change) turned by the yaw.
        let nose = -self.from;
        let yaw = nose.y.atan2(nose.x) + std::f32::consts::FRAC_PI_2;
        let level = Quat::from_rotation_z(yaw) * Quat::from_rotation_x(-(pitch + bob)) * Quat::from_rotation_y(roll);
        // Down to the ground's slope on the last metres.
        let slope = Quat::from_rotation_arc(Vec3::Z, self.normal.normalize_or(Vec3::Z));
        let attitude = level.slerp(slope * Quat::from_rotation_z(yaw), 1.0 - airborne);
        Mat4::from_rotation_translation(attitude, position) * model_to_physics()
    }
}

/// The model's glTF frame (y up, nose +z) to the physics frame (z up): `(x, y, z) -> (x, -z, y)`, a turn.
pub fn model_to_physics() -> Mat4 {
    Mat4::from_cols(Vec3::X.extend(0.0), Vec3::Z.extend(0.0), Vec3::NEG_Y.extend(0.0), glam::Vec4::W)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_in_slows_down_and_lands() {
        assert!((length() - 420.0).abs() < 1e-3);
        assert_eq!(remaining(OVER), 0.0);
        assert!(remaining(OVER - 0.1) < 0.01);
        // The distance is continuous where the cruise ends.
        assert!((remaining(CRUISE_END - 1e-3) - remaining(CRUISE_END)).abs() < 0.1);
        let flight =
            Flight { site: Vec3::new(10.0, 20.0, 5.0), normal: Vec3::Z, from: Vec2::X, cruise: 45.0, phase: 0.0 };
        assert_eq!(flight.position(0.0), Vec3::new(430.0, 20.0, 50.0));
        assert_eq!(flight.position(LAND), flight.site);
        assert_eq!(flight.position(LAND + 60.0), flight.site);
        // Landed: level, its nose toward -x (it came from +x), its skids on the ground.
        let pose = flight.pose(LAND + 1.0);
        let nose = pose.transform_vector3(Vec3::Z);
        assert!((nose - Vec3::NEG_X).length() < 1e-4, "{nose}");
        assert!((pose.transform_vector3(Vec3::Y) - Vec3::Z).length() < 1e-4);
        assert!((pose.transform_point3(Vec3::ZERO) - flight.site).length() < 1e-4);
        // Slowing down, the nose is up.
        let slowing = flight.pose(CRUISE_END + 6.0).transform_vector3(Vec3::Z);
        assert!(slowing.z > 0.1, "{slowing}");
        // The rotors wind down after the landing.
        let (a, _) = rotors(LAND + SPIN_DOWN + 120.0);
        let (b, _) = rotors(LAND + SPIN_DOWN + 240.0);
        assert!(b - a < 1e-2);
    }
}
