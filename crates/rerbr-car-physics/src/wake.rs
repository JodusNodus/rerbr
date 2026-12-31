//! Water in the track of the wheel ahead (ours, pure). A wheel rolling in the path another has just cleared meets little
//! of the water: with one behind the other the front wheel "displaced most, if not all, of the fluid" and the pair dragged
//! under half of what two wheels in their own paths did (NASA's bogie tests in water and slush, NTRS 19660021919); a tenth
//! is taken as left (G).

use glam::{Vec2, Vec3};

/// The share of the water's depth left in a cleared path. A guess: in slush an aircraft's rear wheel dragged a tenth of
/// what the one ahead of it did, with at most 2.5 mm left in the path (`horne-leland-1962`, p. 21). A car is slower, so
/// the water has longer to run back.
pub const LEFT_IN_TRACK: f32 = 0.1;

/// The share of the standing water's depth the wheel at `wheel` meets behind the one at `other` of its side, both `width`
/// wide, car frame, m: [`LEFT_IN_TRACK`] where it rolls in the other's path and all of it where it leads or has left the
/// path. `v` is the car's velocity at the frame's origin and `yaw` its turn there, m/s and rad/s: the path's slant to the
/// car, so a car sliding sideways runs four wheels in fresh water.
pub fn water_met(wheel: Vec3, other: Vec3, width: f32, v: Vec2, yaw: f32) -> f32 {
    let ahead = other.x - wheel.x;
    if width <= 0.0 || ahead * v.x <= 0.0 {
        return 1.0;
    }
    // The other wheel's print runs back over the car for the time it takes to reach this wheel's station.
    let time = ahead / v.x;
    let across = v.y + yaw * 0.5 * (wheel.x + other.x);
    let offset = wheel.y - other.y + across * time;
    let covered = (1.0 - offset.abs() / width).max(0.0);
    1.0 - (1.0 - LEFT_IN_TRACK) * covered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rear_wheel_runs_in_its_front_wheels_track_until_the_car_slides_out_of_it() {
        let (front, rear) = (Vec3::new(1.3, 0.75, 0.0), Vec3::new(-1.3, 0.75, 0.0));
        let met = |wheel, other, v: Vec2, yaw| water_met(wheel, other, 0.2, v, yaw);
        let straight = Vec2::new(30.0, 0.0);
        assert!((met(rear, front, straight, 0.0) - LEFT_IN_TRACK).abs() < 1e-6);
        assert_eq!(met(front, rear, straight, 0.0), 1.0);
        // In reverse the rear wheel leads.
        assert_eq!(met(rear, front, -straight, 0.0), 1.0);
        assert!((met(front, rear, -straight, 0.0) - LEFT_IN_TRACK).abs() < 1e-6);
        // 10° of sideslip puts the rear wheel 0.46 m beside the track.
        assert_eq!(met(rear, front, Vec2::new(30.0, 5.3), 0.0), 1.0);
        // A steady circle about a point abeam of the car's middle: both axles roll on one radius.
        assert!((met(rear, front, straight, 0.6) - LEFT_IN_TRACK).abs() < 1e-6);
        assert_eq!(met(rear, front, Vec2::ZERO, 0.0), 1.0);
    }
}
