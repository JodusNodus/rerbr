//! The driver in the seat (ours, presentation: nothing here moves the car): how far the car's acceleration carries his
//! torso in the belts and his head on the torso. The frame carries both in the words NGP's car has them in, which the
//! in-car views shake by and the crew leans by (`rbr_render::playback::Sample::shake`).
//!
//! The model and its rates are the game's (`CPassenger`, 0x5229e0 and 0x522bc0, per unit mass): the torso on a soft
//! spring, with a stiffer one outside the belts' slack that only pushes back, and the head on a spring and damper on the
//! torso. Ours: it follows the car's acceleration less what a car at rest feels, so he sits at 0 on level ground (the
//! game's rests 0.012 m up, gravity having the acceleration's sign there), and a crash moves neither past [`LIMIT`].

use rerbr_car_contract::CarPose;

type Vec3 = [f32; 3];

/// The torso's spring (1/s²) and damper (1/s), body axes (x left, y rear, z up).
const TORSO: [Vec3; 2] = [[667.0, 1167.0, 1167.0], [10.0, 16.7, 13.3]];
/// The belts and the seat outside their slack: the same.
const BELTS: [Vec3; 2] = [[667.0, 2000.0, 1667.0], [26.7, 30.0, 30.0]];
/// The slack before they push, m: `[towards negative, towards positive]`, so 2 cm forward and 1 cm into the seat's back.
const SLACK: [Vec3; 2] = [[0.005, 0.02, 0.01], [0.005, 0.01, 0.01]];
/// The head's spring (1/s²) and damper (1/s) on the torso, every axis.
const NECK: [f32; 2] = [3000.0, 90.0];
/// The furthest either goes, m (G): the game's reach 0.1 m in its worst landings and crashes. A hit resolved in one step
/// is thousands of m/s², which the springs alone would let throw the view out of the car.
const LIMIT: f32 = 0.1;
/// Gravity, m/s².
const GRAVITY: f32 = 9.81;

/// One of the two: its offset from where it rests (m) and its rate (m/s), body axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Part {
    offset: Vec3,
    rate: Vec3,
}

impl Part {
    /// A step of `dt` on `axis` under `acceleration`, held within [`LIMIT`].
    fn step(&mut self, axis: usize, acceleration: f32, dt: f32) {
        self.rate[axis] += acceleration * dt;
        let offset = self.offset[axis] + self.rate[axis] * dt;
        self.offset[axis] = offset.clamp(-LIMIT, LIMIT);
        if self.offset[axis] != offset {
            self.rate[axis] = 0.0;
        }
    }
}

/// The driver's torso and head, and the car's velocity the last step left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seat {
    torso: Part,
    head: Part,
    velocity: Option<Vec3>,
}

impl Seat {
    /// One step of `dt` s, after which the car is at `pose`. The first after a placement only takes its velocity.
    pub fn step(&mut self, dt: f32, pose: &CarPose) {
        let before = self.velocity.replace(pose.velocity).unwrap_or(pose.velocity);
        let mut felt: Vec3 = std::array::from_fn(|i| (pose.velocity[i] - before[i]) / dt);
        felt[2] += GRAVITY;
        for axis in 0..3 {
            // The acceleration along this body axis, less a level car's at rest.
            let along = pose.rotate(std::array::from_fn(|i| f32::from(i == axis)));
            let rest = if axis == 2 { GRAVITY } else { 0.0 };
            let car = (0..3).map(|i| along[i] * felt[i]).sum::<f32>() - rest;
            let (offset, rate) = (self.torso.offset[axis], self.torso.rate[axis]);
            let past = offset - offset.clamp(-SLACK[0][axis], SLACK[1][axis]);
            let belts = BELTS[0][axis] * past + BELTS[1][axis] * rate;
            let belts = if belts * past > 0.0 { belts } else { 0.0 };
            self.torso.step(axis, -car - TORSO[0][axis] * offset - TORSO[1][axis] * rate - belts, dt);
            let (stretch, closing) =
                (self.head.offset[axis] - self.torso.offset[axis], self.head.rate[axis] - self.torso.rate[axis]);
            self.head.step(axis, -car - NECK[0] * stretch - NECK[1] * closing, dt);
        }
    }

    /// The torso's offset in the car, m, body axes.
    pub fn torso(&self) -> Vec3 {
        self.torso.offset
    }

    /// The head's.
    pub fn head(&self) -> Vec3 {
        self.head.offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 720.0;

    fn at(velocity: Vec3) -> CarPose {
        CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity }
    }

    /// The seat after `seconds` of the constant `acceleration`, from rest.
    fn after(seconds: f32, acceleration: Vec3) -> Seat {
        let mut seat = Seat::default();
        for k in 0..(seconds / DT) as u32 {
            seat.step(DT, &at(acceleration.map(|a| a * k as f32 * DT)));
        }
        seat
    }

    #[test]
    fn he_sits_still_at_a_steady_speed_and_moves_against_the_car() {
        assert_eq!(after(1.0, [0.0; 3]).head(), [0.0; 3]);
        // Braking from forward (-y) at 1 g: the car's acceleration is to the rear, he goes forward by about 1 cm.
        let braking = after(3.0, [0.0, 9.81, 0.0]);
        assert!((braking.torso()[1] + 0.0084).abs() < 2e-4, "{braking:?}");
        assert!((braking.head()[1] + 0.0117).abs() < 3e-4, "{braking:?}");
        // Turning left (+x) he leans right; the car thrown up, he sinks into the seat.
        assert!(after(3.0, [5.0, 0.0, 0.0]).head()[0] < -0.005);
        assert!(after(3.0, [0.0, 0.0, 5.0]).head()[2] < -0.004);
    }

    #[test]
    fn on_a_bank_he_leans_to_its_low_side() {
        // Rolled 30° so the left (+x) side is up: gravity takes him to the right.
        let half = 15f32.to_radians();
        let mut seat = Seat::default();
        let pose = CarPose { orientation: [0.0, -half.sin(), 0.0, half.cos()], ..at([0.0; 3]) };
        assert!(pose.rotate([1.0, 0.0, 0.0])[2] > 0.4, "the left side is up");
        for _ in 0..2160 {
            seat.step(DT, &pose);
        }
        assert!(seat.head()[0] < -0.004, "{seat:?}");
    }

    #[test]
    fn a_crash_stays_within_the_limit_and_settles() {
        // 25 m/s to nothing in one step, at the game's step and at the autopilot's.
        for dt in [DT, 0.007] {
            let mut seat = Seat::default();
            seat.step(dt, &at([0.0, -25.0, 0.0]));
            let mut most = 0.0f32;
            for _ in 0..(2.0 / dt) as u32 {
                seat.step(dt, &at([0.0; 3]));
                most = most.max(seat.head()[1].abs()).max(seat.torso()[1].abs());
            }
            assert!(most > 0.03 && most <= LIMIT, "{most}");
            assert!(seat.head().iter().all(|v| v.abs() < 1e-3), "{seat:?}");
        }
    }
}
