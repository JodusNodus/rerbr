//! Car and wheel poses read from a recorded frame.
//!
//! The car block is `CCar` (0x1700 bytes). Each wheel block is the first 0xa00 bytes of `CWheel`: the recorder copies
//! no more (`harness/plugin/RBRRecompHarness.cpp`, `kWheelBytes`), so the spin rate (`+0xa50`) and the ground flag
//! (`+0xebc`) are not in the recordings. The offsets below are the original's. Each cites its evidence: `src/rbr` (the
//! C++ reconstruction, `file:line`) or `rbr-recomp/notes/physics/`. Where a field's meaning is only inferred, the doc
//! says so.
//!
//! Frame, proven on the reference drives (`tests/drives.rs`, `geometry`):
//! - The physics is z-up (`.lbs` is y-up, `.trk` z-up, `rbr_formats::lbs`). Body `+Z` is world up: its dot with world
//!   up averages 0.998 over Tanner, and the car is upright in every frame (dot above 0.9).
//! - The car drives along body `-Y`: the world direction of `-Y` (see [`CarPose::forward`]) against the velocity
//!   averages 0.99 over Tanner and Lancer and 0.95 over arctic snow, for frames above 5 m/s.
//! - Orientation is the active rotation of the quaternion `[x, y, z, w]`, so `world = position + R·local`. The
//!   velocity alignment above holds only for this convention.
//! - Wheel anchors are car-frame points. Wheels 0 and 1 sit at `y ≈ -1.09` (the front, along `-Y`), wheels 2 and 3 at
//!   `y ≈ +1.37`; the world track is 1.46 to 1.52 m and the wheelbase 2.46 m on every Tanner and arctic frame, and the
//!   four wheels are below the body centre in the upright frames. The lateral sign of wheels 0 and 2 is not proven.
//!
//! Units are metres, m/s, rad and rad/s. Quaternions are `[x, y, z, w]`.

use crate::read_f32;

/// Car orientation quaternion, four floats. `CCar::Snap9360` copies the 16 bytes here next to the position
/// (`src/rbr/RBR_E34_CarD.cpp:1372`); the rigid-body layout keeps the normalised quaternion at `+0x100`
/// (`rbr_physics::rigid_body::layout`, `Body::orientation`). Unit length is checked on the recordings.
const CAR_ORIENTATION: usize = 0x100;
/// Car position, three floats (the fourth word is unused). `Snap9360` copies it (`RBR_E34_CarD.cpp:1371`), and
/// `rbr-recomp/notes/physics/car-body.md` 2a gives it as the car's position in the world (inferred).
const CAR_POSITION: usize = 0x140;
/// Car velocity, three floats in m/s (`CCar::m_velocity`; `rbr-recomp/notes/physics/car-body.md` 2a, strong).
const CAR_VELOCITY: usize = 0x1c0;

/// Wheel orientation quaternion, four floats. The roll step multiplies a quaternion into this block
/// (`src/rbr/RBR_E51_WheelB.cpp:268-276`, `E15Shell::M83DD0` on `o+0x100`), and `Copy100` copies it
/// (`rbr-recomp/notes/physics/wheel.md` 1). Frame not proven.
const WHEEL_ORIENTATION: usize = 0x100;
/// Wheel anchor, three floats in the car's frame. `M3DD30` sets it from the mount vector `def+0x3a0` through a 3x3
/// matrix plus a strut offset (`src/rbr/RBR_E51_WheelC.cpp:275-276`), then passes it to the car's `WorldCompose`
/// (`src/rbr/RBR_E51_WheelD.cpp:375`). The car frame is confirmed by the geometry checks in the module docs.
const WHEEL_ANCHOR: usize = 0x140;
/// The wheel axle, the unit vector `M3B900` stores from the first row of the hub's rotation (`wheel/layout/refresh_pose.rs`),
/// outward on both sides (the recorded wheels' orientations; the 208's left wheels +x, its right wheels -x).
const WHEEL_AXLE: usize = 0x9e0;
/// Roll angle about the axle, rad. Each step adds `dt * Fwd6DB0` and wraps at 20π (`RBR_E51_WheelD.cpp:747-760`,
/// `:918-935`). `Snap9360` emits it per wheel (`RBR_E34_CarD.cpp:1385`), and the half-angle sine and cosine make it
/// a rotation about the axle (`RBR_E51_WheelB.cpp:268-275`).
const WHEEL_ROLL: usize = 0x5ac;
/// Strut travel, m: the spring coordinate, clamped each step (`RBR_E51_WheelD.cpp:408-412`,
/// `rbr-recomp/notes/physics/wheel.md` 2a, strong). `Snap9360` emits it per wheel (`RBR_E34_CarD.cpp:1384`).
const WHEEL_STRUT_TRAVEL: usize = 0x5bc;

pub use rerbr_car_contract::{CarPose, WheelPose};

/// Reads `N` consecutive floats at `offset` in `block`, or `None` if any is missing.
fn floats<const N: usize>(block: &[u8], offset: usize) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for (i, v) in out.iter_mut().enumerate() {
        *v = read_f32(block, offset + 4 * i)?;
    }
    Some(out)
}

/// Reads the car pose from a `CCar` block, or `None` if the block is too short for it.
pub fn car_pose(car: &[u8]) -> Option<CarPose> {
    Some(CarPose {
        position: floats(car, CAR_POSITION)?,
        orientation: floats(car, CAR_ORIENTATION)?,
        velocity: floats(car, CAR_VELOCITY)?,
    })
}

/// Reads one wheel's pose from a `CWheel` block, or `None` if the block is too short for it.
pub fn wheel_pose(wheel: &[u8]) -> Option<WheelPose> {
    Some(WheelPose {
        anchor: floats(wheel, WHEEL_ANCHOR)?,
        orientation: floats(wheel, WHEEL_ORIENTATION)?,
        axle: floats(wheel, WHEEL_AXLE)?,
        hub_offset: 0.0,
        roll: read_f32(wheel, WHEEL_ROLL)?,
        strut_travel: read_f32(wheel, WHEEL_STRUT_TRAVEL)?,
    })
}

/// Writes `values` as consecutive floats at `offset` in `block` (the block must hold them).
fn put<const N: usize>(block: &mut [u8], offset: usize, values: [f32; N]) {
    for (i, v) in values.iter().enumerate() {
        block[offset + 4 * i..offset + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// Writes `pose` into a `CCar` block at the offsets [`car_pose`] reads (a frame for a car that has no image: our
/// physical car's, `rbr-standalone --physics physical --live`).
pub fn put_car_pose(car: &mut [u8], pose: &CarPose) {
    put(car, CAR_POSITION, pose.position);
    put(car, CAR_ORIENTATION, pose.orientation);
    put(car, CAR_VELOCITY, pose.velocity);
}

/// Writes `pose` into a `CWheel` block at the offsets [`wheel_pose`] reads (its `hub_offset` is not in the block).
pub fn put_wheel_pose(wheel: &mut [u8], pose: &WheelPose) {
    put(wheel, WHEEL_ANCHOR, pose.anchor);
    put(wheel, WHEEL_ORIENTATION, pose.orientation);
    put(wheel, WHEEL_AXLE, pose.axle);
    put(wheel, WHEEL_ROLL, [pose.roll]);
    put(wheel, WHEEL_STRUT_TRAVEL, [pose.strut_travel]);
}

/// The rotation matrix of the quaternion `[x, y, z, w]` ([`CarPose::rotate`]'s): car to world.
fn matrix([x, y, z, w]: [f32; 4]) -> [[f32; 3]; 3] {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// A world vector in the axes of a car turned by `orientation`.
pub fn to_car(orientation: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let m = matrix(orientation);
    std::array::from_fn(|j| m[0][j] * v[0] + m[1][j] * v[1] + m[2][j] * v[2])
}

/// A vector in that car's axes in the world's.
pub fn to_world(orientation: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    matrix(orientation).map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// The car's solid motion in the image's units, in the world: its pose, velocities and accelerations after a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarMotion {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub linear_acceleration: [f32; 3],
    pub angular_acceleration: [f32; 3],
}

/// An interactive object's pose: its animation handle with its position and orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InteractivePose {
    pub handle: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR_BYTES: usize = 0x1700;
    const WHEEL_BYTES: usize = 0xa00;

    fn put(block: &mut [u8], offset: usize, values: &[f32]) {
        for (i, v) in values.iter().enumerate() {
            block[offset + 4 * i..offset + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    #[test]
    fn car_pose_reads_its_offsets() {
        let mut car = vec![0; CAR_BYTES];
        put(&mut car, CAR_POSITION, &[1.0, 2.0, 3.0]);
        put(&mut car, CAR_ORIENTATION, &[0.0, 0.0, 0.6, 0.8]);
        put(&mut car, CAR_VELOCITY, &[3.0, 4.0, 0.0]);
        let pose = car_pose(&car).unwrap();
        assert_eq!(pose.position, [1.0, 2.0, 3.0]);
        assert_eq!(pose.orientation, [0.0, 0.0, 0.6, 0.8]);
        assert_eq!(pose.velocity, [3.0, 4.0, 0.0]);
    }

    #[test]
    fn car_pose_needs_the_velocity_words() {
        assert!(car_pose(&vec![0; CAR_VELOCITY + 12]).is_some());
        assert!(car_pose(&vec![0; CAR_VELOCITY + 11]).is_none());
    }

    #[test]
    fn wheel_pose_reads_its_offsets() {
        let mut wheel = vec![0; WHEEL_BYTES];
        put(&mut wheel, WHEEL_ANCHOR, &[-0.8, -0.3, 1.4]);
        put(&mut wheel, WHEEL_ORIENTATION, &[0.7, 0.0, 0.0, 0.7]);
        put(&mut wheel, WHEEL_AXLE, &[-1.0, 0.0, 0.0]);
        put(&mut wheel, WHEEL_ROLL, &[1.5]);
        put(&mut wheel, WHEEL_STRUT_TRAVEL, &[0.12]);
        let pose = wheel_pose(&wheel).unwrap();
        assert_eq!(pose.anchor, [-0.8, -0.3, 1.4]);
        assert_eq!(pose.orientation, [0.7, 0.0, 0.0, 0.7]);
        assert_eq!(pose.axle, [-1.0, 0.0, 0.0]);
        assert_eq!(pose.roll, 1.5);
        assert_eq!(pose.strut_travel, 0.12);
    }

    #[test]
    fn written_poses_read_back() {
        let car_pose_in =
            CarPose { position: [1.0, 2.0, 3.0], orientation: [0.0, 0.0, 0.6, 0.8], velocity: [3.0, 4.0, 5.0] };
        let mut car = vec![0; CAR_BYTES];
        put_car_pose(&mut car, &car_pose_in);
        assert_eq!(car_pose(&car), Some(car_pose_in));
        let wheel_in = WheelPose {
            anchor: [-0.8, -0.3, 1.4],
            orientation: [0.7, 0.0, 0.0, 0.7],
            axle: [-1.0, 0.0, 0.0],
            hub_offset: 0.0,
            roll: 1.5,
            strut_travel: 0.12,
        };
        let mut wheel = vec![0; WHEEL_BYTES];
        put_wheel_pose(&mut wheel, &wheel_in);
        assert_eq!(wheel_pose(&wheel), Some(wheel_in));
    }

    #[test]
    fn wheel_pose_needs_every_word_it_reads() {
        assert!(wheel_pose(&vec![0; WHEEL_AXLE + 12]).is_some());
        assert!(wheel_pose(&vec![0; WHEEL_AXLE + 11]).is_none());
    }
}
