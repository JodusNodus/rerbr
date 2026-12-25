//! What the in-car crew do of themselves (ours, 2026-12-24): their sway with the car, where the driver looks, their
//! blinks, the co-driver's speech and page turns, and the driver's hands moving round the rim. States stepped by the
//! drive's frames and plain curves of them, no files, no nodes: [`super::incar`] poses the figures by them. Nothing is
//! random, so a replay and a video repeat them.
//!
//! - **Sway** ([`Alive::torso`], [`Alive::head`]): belted bodies against the car's acceleration, each a damped spring.
//!   It takes the place of 1.02's `CSigIncarShake` lean, which moved them by 1 to 5 cm under NGP and not at all in the
//!   physical car (its frames carry no seat spring).
//! - **Look** ([`Alive::look`]): the way the car goes and where its path bends to, so into the corner in a slide too,
//!   when the wheel points out of it. The eyes go first, the head follows.
//! - **Speech** ([`Alive::mouth`]): while the pacenotes' fired calls are said ([`Alive::hear`]).
//! - **Page** ([`Alive::page`]): the page is turned once [`PAGE_CALLS`] calls were read off it.
//! - **Hands** ([`Hands`]): each hand holds the rim and goes with it; one that has slid too far on it lets go and takes
//!   a new hold, one hand at a time, the lower first.

use super::crew::SHAKE_LIMIT;
use glam::{Quat, Vec3};
use rbr_recording::pose::CarPose;
use std::collections::VecDeque;
use std::f32::consts::PI;

const GRAVITY: f32 = 9.81;
/// The largest acceleration they follow, g (a hit, a recovery's jump).
const PULL_MAX: f32 = 4.0;
/// How far the belted trunk (each of its two bones) and the head lean for 1 g, as parts of a bone's length.
const TORSO_LEAN: f32 = 0.028;
const HEAD_LEAN: f32 = 0.075;
/// Their springs: the natural frequency, rad/s, and the damping ratio.
const TORSO_SPRING: (f32, f32) = (13.0, 0.55);
const HEAD_SPRING: (f32, f32) = (17.0, 0.45);
/// The bend of the path ahead the driver looks along, s, the farthest he turns his head, and eyes past it, radians.
const LOOK_AHEAD: f32 = 0.6;
const LOOK_MAX: f32 = 0.5;
const EYES_MAX: f32 = 0.35;
/// Below this speed he looks straight ahead, m/s; from twice it he looks where the car goes.
const LOOK_SPEED: f32 = 3.0;
/// The head's and the eyes' lags, s.
const HEAD_LAG: f32 = 0.22;
const EYES_LAG: f32 = 0.05;
/// Calls read off a page before it is turned, and how long the turn takes, s.
const PAGE_CALLS: u32 = 6;
const PAGE_SECONDS: f32 = 1.2;

/// A point that follows its target as a damped spring.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Spring {
    at: Vec3,
    speed: Vec3,
}

impl Spring {
    fn follow(&mut self, target: Vec3, (frequency, damping): (f32, f32), dt: f32) {
        // Short steps, so a long frame does not throw it.
        let steps = (dt / 0.01).ceil().clamp(1.0, 50.0);
        let h = dt.min(0.5) / steps;
        for _ in 0..steps as usize {
            let pull = (target - self.at) * frequency * frequency - self.speed * 2.0 * damping * frequency;
            self.speed += pull * h;
            self.at += self.speed * h;
        }
    }
}

/// The crew's own state over a drive.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Alive {
    /// Their clock, s: the drive's, and a substep for each frame it stands still in (the countdown's).
    pub clock: f64,
    velocity: Option<Vec3>,
    torso: Spring,
    head: Spring,
    /// The driver's head and his eyes from it, radians to the right.
    look: f32,
    eyes: f32,
    /// Calls to come: the step they fire at and how long they take to say, s.
    calls: VecDeque<(u32, f32)>,
    /// The speech being said, or the last: from and to on [`Alive::clock`].
    speech: (f64, f64),
    read: u32,
    /// The page turning, 0 to 1.
    page: Option<f32>,
}

impl Alive {
    /// A call fired at step `step` that takes `seconds` to say.
    pub fn hear(&mut self, step: u32, seconds: f32) {
        self.calls.push_back((step, seconds));
    }

    /// One frame of `dt` seconds ending at step `step` with the car at `car`; `moved` when the drive's clock moved in it.
    pub fn step(&mut self, dt: f32, moved: bool, step: u32, car: &CarPose) {
        self.clock += f64::from(dt);
        let velocity = Vec3::from(car.velocity);
        let last = self.velocity.replace(velocity).filter(|_| moved).unwrap_or(velocity);
        // The body's axes: x left, y back, z up.
        let to_body = Quat::from_array(car.orientation).normalize().inverse();
        let acceleration = to_body * (velocity - last) / dt.max(1e-4);
        let pull = -(acceleration / GRAVITY).clamp_length_max(PULL_MAX);
        // Thrown up or down they nod: down and forward under a landing's push.
        let lean = Vec3::new(pull.x, pull.y + 0.5 * pull.z.min(0.0), 0.0);
        self.torso.follow(lean * TORSO_LEAN, TORSO_SPRING, dt);
        self.head.follow(lean * HEAD_LEAN, HEAD_SPRING, dt);
        self.look_along(to_body * velocity, acceleration, dt);
        self.read_out(dt, step);
    }

    /// Turns the driver's eyes and head along the path of the body's `velocity` and `acceleration`.
    fn look_along(&mut self, velocity: Vec3, acceleration: Vec3, dt: f32) {
        let speed = velocity.truncate().length();
        let along = ((speed - LOOK_SPEED) / LOOK_SPEED).clamp(0.0, 1.0);
        let target = if along > 0.0 && velocity.y < 0.0 {
            let slip = (-velocity.x).atan2(-velocity.y);
            // The path's turn to the right, rad/s: the acceleration across it over the speed.
            let turn = velocity.truncate().perp_dot(acceleration.truncate()) / (speed * speed);
            ((slip - turn * LOOK_AHEAD) * along).clamp(-LOOK_MAX - EYES_MAX, LOOK_MAX + EYES_MAX)
        } else {
            0.0
        };
        self.look += (target.clamp(-LOOK_MAX, LOOK_MAX) - self.look) * (1.0 - (-dt / HEAD_LAG).exp());
        let eyes = (target - self.look).clamp(-EYES_MAX, EYES_MAX);
        self.eyes += (eyes - self.eyes) * (1.0 - (-dt / EYES_LAG).exp());
    }

    /// Says the calls fired by step `step`, one after another, and turns the page when it is read.
    fn read_out(&mut self, dt: f32, step: u32) {
        while let Some(&(_, seconds)) = self.calls.front().filter(|call| call.0 <= step) {
            self.calls.pop_front();
            let (from, to) = self.speech;
            let talking = to > self.clock;
            self.speech = (if talking { from } else { self.clock }, to.max(self.clock) + f64::from(seconds));
            self.read += 1;
        }
        self.page = match self.page {
            Some(turned) => Some(turned + dt / PAGE_SECONDS).filter(|&turned| turned < 1.0),
            None if self.read >= PAGE_CALLS && !self.speaking() => {
                self.read = 0;
                Some(0.0)
            }
            None => None,
        };
    }

    fn speaking(&self) -> bool {
        (self.speech.0..self.speech.1).contains(&self.clock)
    }

    /// The trunk's lean, body frame, for `incar::lean`; breathing at rest.
    pub fn torso(&self) -> Vec3 {
        let breath = 0.004 * (self.clock * 1.7).sin() as f32;
        clamped(self.torso.at + Vec3::Y * breath)
    }

    /// The head's lean on top of it.
    pub fn head(&self) -> Vec3 {
        clamped(self.head.at)
    }

    /// The driver's head's turn and his eyes' past it, radians to the right.
    pub fn look(&self) -> (f32, f32) {
        (self.look, self.eyes)
    }

    /// How far the co-driver's mouth is open, 0 to 1: syllables while he speaks.
    pub fn mouth(&self) -> f32 {
        if !self.speaking() {
            return 0.0;
        }
        let (since, left) = ((self.clock - self.speech.0) as f32, (self.speech.1 - self.clock) as f32);
        let syllable = (since * PI * 4.6).sin().abs() * (0.65 + 0.35 * (since * 7.3).sin());
        syllable * (since.min(left) / 0.08).min(1.0)
    }

    /// The co-driver's look up from the book, 0 to 1: now and then ([`glance`]), never while he reads out or turns a
    /// page.
    pub fn glance(&self) -> f32 {
        let since = (self.clock - self.speech.1).max(0.0) as f32;
        let quiet = if self.speaking() || self.page.is_some() { 0.0 } else { (since / 0.4).min(1.0) };
        glance(self.clock) * quiet
    }

    /// The page's turn: the page's angle over the binding and the hand's part of the way with it, radians; `None`
    /// lying still. The hand reaches the page, carries it up and over and comes back; the page falls on round to the
    /// back of the book, where it ends out of sight and the next lies on top.
    pub fn page(&self) -> Option<Page> {
        let t = self.page?;
        let part = |from: f32, to: f32| smooth((t - from) / (to - from));
        Some(Page {
            angle: 1.9 * part(0.15, 0.6) + 4.1 * part(0.55, 0.95),
            hand: 1.9 * part(0.15, 0.6),
            holding: part(0.0, 0.15) * (1.0 - part(0.6, 1.0)),
        })
    }
}

/// A page being turned ([`Alive::page`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    pub angle: f32,
    pub hand: f32,
    /// The hand's share of the way from the book's edge to the page, 0 to 1.
    pub holding: f32,
}

fn clamped(lean: Vec3) -> Vec3 {
    lean.clamp(Vec3::splat(-SHAKE_LIMIT), Vec3::splat(SHAKE_LIMIT))
}

/// 0 to 1 smoothly over `x` 0 to 1.
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How far the lids of person `who` are down at `time`, 0 to 1: a blink of a sixth of a second every 2 to 5 s.
pub fn blink(time: f64, who: usize) -> f32 {
    const CYCLE: [f64; 5] = [3.1, 4.7, 2.3, 5.2, 3.8];
    let (_, since) = cycle(&CYCLE, time + 1.7 * who as f64);
    (since as f32 / 0.16 * PI).min(PI).sin()
}

/// The co-driver's look up from the book, 0 (reading) to 1 (at the road): up for about 1.3 s in every 5 to 9 s, as a
/// smooth bump (seeded by nothing, the same every run).
pub fn glance(time: f64) -> f32 {
    const CYCLE: [f64; 4] = [6.1, 8.7, 5.2, 7.4];
    let (k, t) = cycle(&CYCLE, time);
    let up = if k % 2 == 1 { 1.8 } else { 1.2 };
    let (start, rise) = (CYCLE[k] - up - 0.6, 0.35);
    smooth(((t - start) / rise).min((start + up - t) / rise) as f32)
}

/// Which of the repeating `lengths` holds `time`, and how far into it.
fn cycle(lengths: &[f64], time: f64) -> (usize, f64) {
    let mut t = time.rem_euclid(lengths.iter().sum());
    let mut k = 0;
    while t >= lengths[k] && k + 1 < lengths.len() {
        t -= lengths[k];
        k += 1;
    }
    (k, t)
}

/// How far round a hand goes with the wheel each way from its place at rest, radians (50 degrees). At 100 the top arm
/// crossed the wheel's face and hid the dials from the cockpit eye.
pub const GRIP_LIMIT: f32 = 0.87;
/// How far the rim slides under a hand at its limit before it takes a new hold, radians.
const SLIP_MAX: f32 = 0.25;
/// Where a hand takes hold while the wheel turns on, ahead of its place at rest, radians.
const REACH: f32 = 0.5;
/// How long a new hold takes, s, and how fast the wheel may turn for one, rad/s: past it they let the rim run through.
const REGRIP_SECONDS: f32 = 0.2;
const REGRIP_SPEED: f32 = 8.0;
/// The hands come back to their places with the wheel this near straight, radians, and this slow, rad/s.
const STRAIGHT: f32 = 0.35;
const SETTLED: f32 = 0.6;

/// A hand on the rim.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Hold {
    /// Where on the rim it holds, from its place at rest, radians the way the wheel turns.
    on_rim: f32,
    /// How far the rim has slid under it since it took hold.
    slipped: f32,
    /// A new hold on the way: from and to round the wheel from its place at rest, and how much of it is done.
    moving: Option<(f32, f32, f32)>,
}

/// The driver's hands round the rim, left and right.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hands {
    holds: [Hold; 2],
    wheel: f32,
    speed: f32,
}

impl Hands {
    /// One frame of `dt` seconds with the wheel at `wheel` radians; `away` the hand that is off at the stick, `sinks`
    /// the hand a positive turn takes down.
    pub fn step(&mut self, wheel: f32, dt: f32, away: Option<usize>, sinks: usize) {
        let dt = dt.max(1e-4);
        let speed = (wheel - std::mem::replace(&mut self.wheel, wheel)) / dt;
        self.speed += (speed - self.speed) * (1.0 - (-dt / 0.05).exp());
        for (k, hold) in self.holds.iter_mut().enumerate() {
            let turned = wheel + hold.on_rim;
            let mut at = turned.clamp(-GRIP_LIMIT, GRIP_LIMIT);
            hold.slipped += (turned - at).abs();
            if let Some((_, to, done)) = &mut hold.moving {
                *done += dt / REGRIP_SECONDS;
                at = *to;
                hold.slipped = 0.0;
                if *done >= 1.0 {
                    hold.moving = None;
                }
            }
            if away == Some(k) {
                // Back from the stick it takes the rim at its place at rest.
                at *= (-dt / 0.08).exp();
                (hold.slipped, hold.moving) = (0.0, None);
            }
            hold.on_rim = at - wheel;
        }
        if away.is_some() || self.holds.iter().any(|hold| hold.moving.is_some()) || self.speed.abs() > REGRIP_SPEED {
            return;
        }
        // The lower hand first: it pulls the rim down, the other passes it on.
        let first = if self.speed >= 0.0 { sinks } else { 1 - sinks };
        let resting = wheel.abs() < STRAIGHT && self.speed.abs() < SETTLED;
        for k in [first, 1 - first] {
            let hold = &mut self.holds[k];
            let at = wheel + hold.on_rim;
            let to = if resting && hold.on_rim.abs() > 0.12 {
                wheel
            } else if hold.slipped > SLIP_MAX {
                // Ahead of its place while the wheel turns on, at it when the wheel is held.
                -at.signum() * REACH * (self.speed * at.signum() / 2.0).clamp(0.0, 1.0)
            } else {
                continue;
            };
            hold.moving = Some((at, to, 0.0));
            return;
        }
    }

    /// Where hand `k` is with the wheel at `wheel`: its turn round the wheel from its place at rest, radians, and how
    /// far off the rim it is, 0 to 1.
    pub fn at(&self, k: usize, wheel: f32) -> (f32, f32) {
        let hold = self.holds[k];
        match hold.moving {
            Some((from, to, done)) => (from + (to - from) * smooth(done), (done.clamp(0.0, 1.0) * PI).sin()),
            None => ((wheel + hold.on_rim).clamp(-GRIP_LIMIT, GRIP_LIMIT), 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.01;

    /// Runs `hands` for `seconds` with the wheel at `wheel(t)`; the largest step of either hand and how often a hand
    /// was off the rim, and never both.
    fn turn(hands: &mut Hands, seconds: f32, wheel: impl Fn(f32) -> f32) -> (f32, usize) {
        let (mut largest, mut regrips) = (0.0f32, 0);
        for n in 0..(seconds / DT) as usize {
            let before = [0, 1].map(|k| hands.at(k, hands.wheel));
            hands.step(wheel(n as f32 * DT), DT, None, 1);
            let now = [0, 1].map(|k| hands.at(k, hands.wheel));
            for k in 0..2 {
                largest = largest.max((now[k].0 - before[k].0).abs());
                assert!(now[k].0.abs() <= GRIP_LIMIT + 1e-5, "{now:?}");
                regrips += usize::from(before[k].1 < 0.01 && now[k].1 >= 0.01);
            }
            assert!(now[0].1 < 0.01 || now[1].1 < 0.01, "both hands off the rim: {now:?}");
        }
        (largest, regrips)
    }

    #[test]
    fn small_turns_keep_both_hands_where_they_hold() {
        let mut hands = Hands::default();
        let (_, regrips) = turn(&mut hands, 4.0, |t| 0.85 * (t * 3.0).sin());
        assert_eq!(regrips, 0);
        let wheel = hands.wheel;
        assert!((0..2).all(|k| (hands.at(k, wheel).0 - wheel).abs() < 1e-4), "they went with the rim");
    }

    #[test]
    fn a_hairpin_is_turned_hand_after_hand_and_straight_again_they_are_back_in_place() {
        let mut hands = Hands::default();
        // 230 degrees in a second and a bit, held, and back.
        let wheel = |t: f32| 4.0 * smooth(t / 1.2) * (1.0 - smooth((t - 2.0) / 1.2));
        let (largest, regrips) = turn(&mut hands, 3.2, wheel);
        assert!((3..=12).contains(&regrips), "{regrips} new holds");
        assert!(largest < 0.2, "a hand jumped by {largest}");
        turn(&mut hands, 1.5, |_| 0.0);
        assert!((0..2).all(|k| hands.at(k, 0.0).0.abs() < 0.13), "{hands:?}");
    }

    #[test]
    fn a_spinning_wheel_runs_through_the_hands() {
        let mut hands = Hands::default();
        let (_, regrips) = turn(&mut hands, 0.4, |t| t * 20.0);
        assert!(regrips <= 1, "{regrips}");
    }

    fn car(velocity: Vec3) -> CarPose {
        CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity: velocity.to_array() }
    }

    #[test]
    fn they_lean_out_of_a_corner_and_forward_under_braking_and_he_looks_into_it() {
        // To the left at 1 g, 20 m/s along -y.
        let mut alive = Alive::default();
        for n in 0..300 {
            let a = n as f32 * DT * GRAVITY / 20.0;
            let mut pose = car(Vec3::new(a.sin(), -a.cos(), 0.0) * 20.0);
            pose.orientation = Quat::from_rotation_z(a).to_array();
            alive.step(DT, true, n, &pose);
        }
        assert!((alive.torso().x + TORSO_LEAN).abs() < 0.005, "to the right: {}", alive.torso());
        assert!((alive.head().x + HEAD_LEAN).abs() < 0.01, "{}", alive.head());
        assert!(alive.look().0 < -0.2, "to the left: {:?}", alive.look());
        // Braking at 1 g.
        let mut alive = Alive::default();
        for n in 0..150 {
            alive.step(DT, true, n, &car(Vec3::new(0.0, -30.0 + n as f32 * DT * GRAVITY, 0.0)));
        }
        assert!(alive.head().y < -0.06, "forward: {}", alive.head());
        assert!(alive.look().0.abs() < 1e-3);
    }

    #[test]
    fn in_a_slide_he_looks_where_the_car_goes() {
        // The nose to the left of the way it goes, the wheel would be turned right.
        let mut alive = Alive::default();
        for n in 0..200 {
            alive.step(DT, true, n, &car(Vec3::new(-8.0, -20.0, 0.0)));
        }
        let right = (8.0f32 / 20.0).atan();
        assert!((alive.look().0 - right).abs() < 0.02, "{:?}", alive.look());
    }

    #[test]
    fn he_says_the_calls_then_turns_the_page() {
        let mut alive = Alive::default();
        for k in 0..PAGE_CALLS {
            alive.hear(100, 0.5 + 0.1 * k as f32);
        }
        let still = Vec3::ZERO;
        (0..100).for_each(|n| alive.step(DT, true, n, &car(still)));
        assert_eq!((alive.mouth(), alive.page()), (0.0, None));
        let (mut open, mut turned, mut largest) = (0.0f32, 0, 0.0f32);
        for n in 100..1000 {
            alive.step(DT, true, n, &car(still));
            open = open.max(alive.mouth());
            assert!(alive.mouth() == 0.0 || alive.page().is_none(), "not both at once");
            if let Some(page) = alive.page() {
                turned += 1;
                largest = largest.max(page.angle);
            }
        }
        assert!(open > 0.6, "{open}");
        assert!((turned as f32 * DT - PAGE_SECONDS).abs() < 0.05, "{turned}");
        assert!((5.5..6.2).contains(&largest), "round to the back: {largest}");
        assert_eq!(alive.mouth(), 0.0);
    }

    #[test]
    fn the_codriver_reads_most_of_the_time_and_looks_up_now_and_then() {
        let samples: Vec<f32> = (0..2740).map(|k| glance(k as f64 * 0.01)).collect();
        let up = samples.iter().filter(|&&s| s > 0.5).count() as f32 / samples.len() as f32;
        assert!((0.12..0.35).contains(&up), "{up}");
        assert!(samples.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "smooth");
    }

    #[test]
    fn the_crew_blink_now_and_then_and_not_together() {
        let down = |who| (0..1910).filter(|&k| blink(f64::from(k) * 0.01, who) > 0.5).count();
        assert!((20..80).contains(&down(0)), "{}", down(0));
        assert!((0..1910).all(|k| (0..2).any(|who| blink(f64::from(k) * 0.01, who) < 0.5)));
    }
}
