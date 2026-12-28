//! The steering between the rack and the rim (ours, a trial: `rbr-standalone --ffb-parts column`): the rack's friction
//! and the column's give, which the physical car's steering, a rigid link, has none of. The road's torque turns the
//! rack's end, whose friction and the torsion bar hold it; the rim feels the torsion bar. So a sharp kick comes softer
//! and the wheel takes a little more to turn than to hold. It changes what the wheel feels only.

use std::f32::consts::TAU;

/// The torsion bar and column, N m/rad: 2.5 N m a degree, the EPS model on Pfeffer's (a hydraulic rig has 1.06;
/// `notes/vehicle-dynamics-evidence.md`).
const STIFFNESS: f32 = 2.5 * 360.0 / TAU;
/// What turns with the rack, at the rim, kg m² (guess): two front wheels of about 1 kg m² about their steering axes
/// through a ratio of 15.
const INERTIA: f32 = 0.01;
/// The give's damping, of critical (guess).
const DAMPING: f32 = 0.5;
/// The rack's friction at the rim, N m, the turn of the rim it builds up over, rad, and its drag, N m s/rad (guesses).
/// A rack's own friction is about 1.5 (210 N at 45 mm a turn) over a fraction of a degree. That buzzes at 7 to 10 Hz on
/// a wheel base, whose force comes some 10 ms after the turn that made it, with hands on it too. These settle there,
/// and the drag keeps the give from ringing at 10 to 20 Hz. The wheel base's own friction makes up the rest.
const FRICTION: f32 = 0.7;
const PRESLIDING: f32 = 0.05;
const DRAG: f32 = 0.5;
/// The player's wheel is read once in this time, s (the viewer's payload), so its turn is spread over it: a jump each
/// reading would kick the torsion bar.
const READING: f32 = 0.007;
/// Faster than a hand turns the rim, rad/s: such a jump is no turn (a wheel lost and found, the autopilot's steering),
/// and does not wind the torsion bar.
const FASTEST: f32 = 25.0;
/// The longest step the give is stable and accurate at, s.
const STEP: f32 = 1.0 / 1440.0;

/// The column's state; positive to the right, as the torques.
#[derive(Debug, Clone, Copy, Default)]
pub struct Column {
    /// The rack's end ahead of the rim, rad, and how fast it turns, rad/s.
    wind: f32,
    turning: f32,
    /// The friction in use, of [`FRICTION`], -1 to 1.
    held: f32,
    /// The rim as it is spread over [`READING`], as last read (none before the first step), and its speed between them.
    rim: f32,
    read: Option<f32>,
    speed: f32,
}

impl Column {
    /// Steps the column for `dt` s under the road's torque at the rim, `road` N m, with the rim read at `rim` rad.
    pub fn step(&mut self, road: f32, rim: f32, dt: f32) {
        if !(road.is_finite() && rim.is_finite()) {
            return *self = Column::default();
        }
        if self.read != Some(rim) {
            if self.read.is_none() || (rim - self.rim).abs() > FASTEST * READING {
                self.rim = rim;
            }
            self.read = Some(rim);
            self.speed = (rim - self.rim) / READING;
        }
        let steps = (dt / STEP).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let left = rim - self.rim;
            if left.abs() <= (self.speed * h).abs() {
                (self.rim, self.speed) = (rim, left / h);
            } else {
                self.rim += self.speed * h;
            }
            self.turning += h * (road - self.torque() - FRICTION * self.held - DRAG * self.turning) / INERTIA;
            self.wind += h * (self.turning - self.speed);
            self.held = (self.held + h * self.turning / PRESLIDING).clamp(-1.0, 1.0);
        }
    }

    /// What the rim feels, N m: the torsion bar's.
    pub fn torque(&self) -> f32 {
        let damping = 2.0 * DAMPING * (STIFFNESS * INERTIA).sqrt();
        STIFFNESS * self.wind + damping * (self.turning - self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 720.0;

    /// The torques of `seconds` under `road` and `rim`, both over time.
    fn run(column: &mut Column, seconds: f32, road: impl Fn(f32) -> f32, rim: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..(seconds / DT) as u32)
            .map(|k| {
                let t = k as f32 * DT;
                // Read once in five steps, as the viewer's payloads.
                column.step(road(t), rim((k / 5 * 5) as f32 * DT), DT);
                column.torque()
            })
            .collect()
    }

    fn swing(torques: &[f32]) -> f32 {
        let of = |f: fn(f32, f32) -> f32| torques.iter().copied().reduce(f).unwrap();
        (of(f32::max) - of(f32::min)) / 2.0
    }

    #[test]
    fn a_turning_rim_feels_the_friction_against_it() {
        for way in [1.0, -1.0] {
            let torques = run(&mut Column::default(), 1.0, |_| 5.0, |t| way * t);
            let last = *torques.last().unwrap();
            assert!((last - (5.0 - way * (FRICTION + DRAG))).abs() < 0.02, "{last}");
            // No ripple from the rim's readings.
            assert!(swing(&torques[600..]) < 0.02, "{}", swing(&torques[600..]));
        }
    }

    #[test]
    fn a_slow_force_comes_through_and_a_sharp_one_softer() {
        let share = |hz: f32| {
            let torques = run(&mut Column::default(), 2.0, |t| 5.0 * (TAU * hz * t).sin(), |_| 0.0);
            swing(&torques[720..]) / 5.0
        };
        assert!((0.9..1.05).contains(&share(1.0)), "{}", share(1.0));
        assert!([10.0, 15.0, 20.0].into_iter().all(|hz| share(hz) < 1.1), "{}", share(15.0));
        assert!(share(40.0) < 0.6 && share(80.0) < 0.3, "{} {}", share(40.0), share(80.0));
    }

    /// The car's own steps, from the live drive's to the longest it takes, give the same force and stay calm.
    #[test]
    fn it_is_steady_at_every_step_and_forgets_a_torque_that_is_no_number() {
        for dt in [1.0 / 720.0, 0.007, 0.02] {
            let mut column = Column::default();
            for _ in 0..(1.0 / dt) as u32 {
                column.step(20.0, 0.1, dt);
            }
            assert!((column.torque() - 20.0).abs() < FRICTION + 0.01, "{dt}: {}", column.torque());
        }
        // A jump no hand makes is not felt.
        let mut column = Column::default();
        let torques = run(&mut column, 1.0, |_| 5.0, |t| if t < 0.5 { 0.0 } else { 6.0 });
        assert!(torques[300..].iter().all(|t| (t - 5.0).abs() < FRICTION + 0.01));
        let mut column = Column::default();
        column.step(20.0, 0.1, DT);
        column.step(f32::NAN, 0.1, DT);
        assert_eq!(column.torque(), 0.0);
    }

    /// A light hand on a wheel base whose force comes 11 ms late, on a car that centres at 12 N m/rad: the wheel comes
    /// to rest, as without the column.
    #[test]
    fn it_does_not_buzz_on_a_wheel_base() {
        let (inertia, damping, centring) = (0.02, 0.33, 12.0);
        let mut column = Column::default();
        let (mut rim, mut speed, mut sent) = (0.3f32, 0.0f32, [0.0f32; 8]);
        let mut late = 0.0f32;
        for k in 0..(4.0 / DT) as usize {
            column.step(-centring * rim, rim, DT);
            let felt = std::mem::replace(&mut sent[k % 8], column.torque());
            speed += DT * (felt - damping * speed) / inertia;
            rim += DT * speed;
            if k as f32 * DT > 3.0 {
                late = late.max(speed.abs());
            }
        }
        assert!(late < 0.02, "still turning at {late} rad/s");
    }
}
