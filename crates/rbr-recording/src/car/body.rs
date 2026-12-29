//! Where the car is and how it moves: what the picture places it by. A recording's frames hold a [`Body`] too, as
//! NGP's words ([`Body::of_blocks`], the one place that knows where they are).

use crate::parts::parts;
use crate::pose::{car_pose, wheel_pose, CarPose, WheelPose};
use crate::{read_f32, read_u32, Frame, WHEELS};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub pose: CarPose,
    pub wheels: [WheelPose; WHEELS],
    /// The car model's origin in the car's frame, m; a recording has none.
    pub root: Option<[f32; 3]>,
    /// The car's place along the stage's driveline: a `.trk` driveline record's index with its fraction.
    pub track: f32,
    pub assist: Assist,
    /// How far the driver's seat lets them swing, in the car's frame, m: `CSigIncarShake`'s five vectors as `E45_P3210`
    /// (0x523210) builds them from the seat spring. The in-car views take the third, the crew leans by all five.
    pub shake: [[f32; 3]; 5],
    /// The brake the drive was given (`CDrive::Set30` 0x504450), which the brake lamps follow: after the pedals' swap in
    /// reverse.
    pub brake_lamp: f32,
}

/// The outside assistance that puts the car back, as `CCar` counts it (0x4eb2f0).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Assist {
    /// The time until the car is placed, s.
    pub countdown: f32,
    /// The car had partial contact for more than 1 s: it lies on its side or roof.
    pub flipped: bool,
    /// How much longer the driver's controls are held, s (`m_tOverride`): the start's hold too.
    pub held: f32,
}

/// The car's turning and its accelerations, in its own axes (`x` left, `y` back, `z` up).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    /// rad/s.
    pub angular_velocity: [f32; 3],
    /// m/s².
    pub acceleration: [f32; 3],
    /// rad/s².
    pub angular_acceleration: [f32; 3],
}

const STILL: WheelPose = WheelPose {
    anchor: [0.0; 3],
    orientation: [0.0; 4],
    axle: [0.0; 3],
    hub_offset: 0.0,
    roll: 0.0,
    strut_travel: 0.0,
};

impl Default for Body {
    fn default() -> Body {
        Body {
            pose: CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] },
            wheels: [STILL; WHEELS],
            root: None,
            track: 0.0,
            assist: Assist::default(),
            shake: [[0.0; 3]; 5],
            brake_lamp: 0.0,
        }
    }
}

/// `CCar+0x17c`, the car's driveline position.
const TRACK: usize = 0x17c;
/// `CCar+0x15e4`, `+0x9f0` and `+0x1670`: [`Assist`]'s words.
const ASSIST_COUNTDOWN: usize = 0x15e4;
const ASSIST_FLIPPED: usize = 0x9f0;
const ASSIST_HELD: usize = 0x1670;
/// The driver's seat spring: `CPassenger` at `CCar+0x8b0` has its host at `CCar+0x1450`, whose `+0x90`, `+0x80`,
/// `+0x70`, `+0xa0` and `+0xb0` the incar shake sends as `CSigIncarShake` +0x10 to +0x50.
const SEAT_SHAKE: [usize; 5] = [0x1450 + 0x90, 0x1450 + 0x80, 0x1450 + 0x70, 0x1450 + 0xa0, 0x1450 + 0xb0];
/// `CCar+0x4b0` is the `CDrive`; its brake lane's value (`+0x30`, value at `+0xc`).
const DRIVE_BRAKE: usize = 0x4b0 + 0x3c;

impl Body {
    /// The body in a `CCar` block and its `CWheel` blocks, one after the other; `None` where one is too short.
    pub fn of_blocks(car: &[u8], wheels: &[u8]) -> Option<Body> {
        let mut poses = [STILL; WHEELS];
        for (pose, block) in poses.iter_mut().zip(wheels.chunks_exact(crate::WHEEL_BYTES)) {
            *pose = wheel_pose(block)?;
        }
        let mut shake = [[0.0; 3]; 5];
        for (vector, at) in shake.iter_mut().zip(SEAT_SHAKE) {
            for (k, v) in vector.iter_mut().enumerate() {
                *v = read_f32(car, at + 4 * k)?;
            }
        }
        Some(Body {
            pose: car_pose(car)?,
            wheels: poses,
            root: None,
            track: read_f32(car, TRACK)?,
            assist: Assist {
                countdown: read_f32(car, ASSIST_COUNTDOWN)?,
                flipped: read_u32(car, ASSIST_FLIPPED)? != 0,
                held: read_f32(car, ASSIST_HELD)?,
            },
            shake,
            brake_lamp: read_f32(car, DRIVE_BRAKE)?,
        })
    }

    /// A recorded frame's.
    pub fn of_frame(frame: &Frame) -> Option<Body> {
        Body::of_blocks(frame.car, frame.wheels)
    }

    /// The body in NGP's blocks, everything else 0: what a drive's log takes its digest of, whose replays were
    /// driven on it ([`crate::realtime::digest`]).
    pub fn to_blocks(&self) -> Vec<u8> {
        let mut out = vec![0; crate::CAR_BYTES + WHEELS * crate::WHEEL_BYTES];
        let (car, wheels) = out.split_at_mut(crate::CAR_BYTES);
        crate::pose::put_car_pose(car, &self.pose);
        let mut put = |at: usize, word: u32| car[at..at + 4].copy_from_slice(&word.to_le_bytes());
        put(TRACK, self.track.to_bits());
        put(DRIVE_BRAKE, self.brake_lamp.to_bits());
        put(ASSIST_COUNTDOWN, self.assist.countdown.to_bits());
        put(ASSIST_FLIPPED, u32::from(self.assist.flipped));
        put(ASSIST_HELD, self.assist.held.to_bits());
        for (vector, at) in self.shake.iter().zip(SEAT_SHAKE) {
            vector.iter().enumerate().for_each(|(k, v)| put(at + 4 * k, v.to_bits()));
        }
        for (block, pose) in wheels.chunks_exact_mut(crate::WHEEL_BYTES).zip(&self.wheels) {
            crate::pose::put_wheel_pose(block, pose);
        }
        out
    }
}

parts! {
    Body { pose, wheels, root, track, assist, shake, brake_lamp }
    Assist { countdown, flipped, held }
    Motion { angular_velocity, acceleration, angular_acceleration }
    CarPose { position, orientation, velocity }
    WheelPose { anchor, orientation, axle, hub_offset, roll, strut_travel }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_reads_back_from_its_blocks() {
        let mut next = 0.0;
        let mut n = || {
            next += 1.0;
            next
        };
        let body = Body {
            pose: CarPose { position: [n(), n(), n()], orientation: [n(), n(), n(), n()], velocity: [n(), n(), n()] },
            wheels: std::array::from_fn(|_| WheelPose {
                anchor: [n(), n(), n()],
                orientation: [n(), n(), n(), n()],
                axle: [n(), n(), n()],
                hub_offset: 0.0,
                roll: n(),
                strut_travel: n(),
            }),
            root: None,
            track: n(),
            assist: Assist { countdown: n(), flipped: true, held: n() },
            shake: std::array::from_fn(|_| [n(), n(), n()]),
            brake_lamp: n(),
        };
        let blocks = body.to_blocks();
        let (car, wheels) = blocks.split_at(crate::CAR_BYTES);
        assert_eq!(Body::of_blocks(car, wheels), Some(body));
        assert_eq!(Body::of_blocks(&car[..0x1000], wheels), None);
    }
}
