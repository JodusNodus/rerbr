//! The in-car crew's pure model after 1.02's (rbr-recomp `notes/stage-characters.md`, section 7): the wheel's turn,
//! the hand-move ring for the gear and handbrake, the Hermite hand curve, the two-bone arm IK and the node edit. No
//! files, no GPU; [`super::incar`] poses our figures with it.
//!
//! What follows LocoMotion (`CLM_CharacterDriver`, `CLM_CharacterIncarPeople`, LM `0x1001e800`-`0x10023fa0`):
//!
//! - **Steering** (`Unk18`, LM `0x10020cf0`): the car's `i_steeringwheel` turns by `steer * Max Steeringwheel
//!   degrees` ([`wheel_angle`]).
//! - **Moves** (`OnCarControl`, LM `0x10020ac0`; `Unk22a20`, `Unk22030`, `Unk22060`, `Unk220b0`, `Unk22b90`): a ring
//!   of 20 `{move, direction, hold}` entries ([`Ring`]), each played for its length; the hand follows a Hermite curve
//!   between two keys ([`hermite`], `SBlend21ea0::Blend`, LM `0x10021ea0`).
//! - **Arms** (`CLM_IKChain::Solve`): the elbow of a two-link chain ([`solve`]).
//! - **Shake** (`Unk23000`, LM `0x10023000`): the five `CSigIncarShake` vectors, each term clamped to
//!   [`SHAKE_LIMIT`], lean the spine, the head and both upper arms (`incar::lean`).
//!
//! Ours (the C++ of these functions is partial, and the Ghidra reading leaves gaps):
//!
//! - Replacing the entry that is playing turns its progress round (`1 - progress`), our reading of `Unk220b0`; an
//!   entry that ends hands over to the next with no carried time.

use glam::{Mat4, Vec3};
use std::collections::VecDeque;

/// Entries in the move ring (`+0x3b8`, 20 of 12 bytes).
pub const RING: usize = 20;
/// `Unk23000`'s clamp of every shake term (LM `0x1005a440/444`).
pub const SHAKE_LIMIT: f32 = 0.2;

/// The wheel's lock and the moves' lengths (1.02's `Misc/LM_Driver.ini` keys, our values).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `Max Steeringwheel degrees`, in radians.
    pub max_steer: f32,
    /// `Animation Lengths`, seconds.
    pub to_gear: f32,
    pub to_gear_pushed: f32,
    pub to_handbrake: f32,
    pub to_handbrake_pulled: f32,
    pub gear_to_handbrake_length: f32,
    pub wheel_gear_length: f32,
}

impl Settings {
    /// Ours, for our figures: the wheel's 60 degrees each way (1.02's default) and the moves' timings.
    pub fn ours() -> Settings {
        Settings {
            max_steer: 60f32.to_radians(),
            to_gear: 0.28,
            to_gear_pushed: 0.14,
            to_handbrake: 0.3,
            to_handbrake_pulled: 0.15,
            gear_to_handbrake_length: 0.3,
            wheel_gear_length: 0.2,
        }
    }

    /// The `Animation Lengths` time of `mv`, seconds.
    pub fn length(&self, mv: Move) -> f32 {
        match mv {
            Move::WheelToGear => self.to_gear,
            Move::GearPush => self.to_gear_pushed,
            Move::WheelToHandbrake => self.to_handbrake,
            Move::HandbrakePull => self.to_handbrake_pulled,
            Move::GearToHandbrake => self.gear_to_handbrake_length,
            Move::WheelGear => self.wheel_gear_length,
        }
    }
}

/// The steering wheel's turn for `steer`, radians (`m_unk67c = Max Steeringwheel degrees * steer`).
pub fn wheel_angle(steer: f32, max_steer: f32) -> f32 {
    max_steer * steer.clamp(-1.0, 1.0)
}

/// `SBlend21ea0::Blend`: the cubic Hermite from `p0` (outgoing tangent `m0`) to `p1` (incoming tangent `m1`) at `t`.
pub fn hermite(p0: Vec3, m0: Vec3, p1: Vec3, m1: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    let h00 = (t3 * 2.0 - t2 * 3.0) + 1.0;
    let h01 = t2 * 3.0 - t3 * 2.0;
    let h10 = (t3 - t2 * 2.0) + t;
    let h11 = t3 - t2;
    p0 * h00 + p1 * h01 + m0 * h10 + m1 * h11
}

/// The driver's hand moves (`m_unk4b8` / `m_unk4d4` slots 1-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// 1: the wheel to the gear stick.
    WheelToGear,
    /// 2: the gear stick to pushed.
    GearPush,
    /// 3: the wheel to the handbrake.
    WheelToHandbrake,
    /// 4: the handbrake to pulled.
    HandbrakePull,
    /// 5: the gear stick to the handbrake.
    GearToHandbrake,
    /// 6: a gear change with the hand on the wheel (cars without a gear stick).
    WheelGear,
}

/// One ring entry: `{a: move, b: backwards, c: hold at the end}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub mv: Move,
    pub back: bool,
    pub hold: bool,
}

const fn entry(mv: Move, back: bool, hold: bool) -> Entry {
    Entry { mv, back, hold }
}

/// Where the right hand is going (`m_unk4b0`: -1 the wheel, 1 the gear, 3 the handbrake).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Wheel,
    Gear,
    Handbrake,
}

/// The move ring and its player. The front entry is the one playing.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    entries: VecDeque<Entry>,
    /// `m_unk4b4`: the playing entry's progress, 0 to 1.
    progress: f32,
    pub hand: Hand,
    /// `DAT_1006c480`: the handbrake value last acted on.
    last_handbrake: f32,
    /// The car has the gear nodes (`CLM_CharacterCar+0x2e4 == 0`).
    stick: bool,
    /// The last entry was taken off while it played: the next push replaces it.
    replacing: bool,
}

impl Ring {
    pub fn new(stick: bool) -> Ring {
        Ring {
            entries: VecDeque::new(),
            progress: 0.0,
            hand: Hand::Wheel,
            last_handbrake: 0.0,
            stick,
            replacing: false,
        }
    }

    /// The entry playing and its curve parameter (`progress`, or `1 - progress` backwards), `None` at the wheel.
    pub fn playing(&self) -> Option<(Entry, f32)> {
        let front = *self.entries.front()?;
        let p = self.progress.min(1.0);
        Some((front, if front.back { 1.0 - p } else { p }))
    }

    /// The queued entries, the playing one first.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// `Unk22060`: appends an entry.
    fn push(&mut self, e: Entry) {
        if self.replacing {
            self.replacing = false;
            self.progress = 1.0 - self.progress.min(1.0);
        } else if self.entries.is_empty() {
            self.progress = 0.0;
        }
        if self.entries.len() < RING {
            self.entries.push_back(e);
        }
    }

    /// `Unk22030`: takes the last entry off (the write index steps back).
    fn drop_last(&mut self) {
        if self.entries.len() == 1 {
            self.replacing = true;
        }
        self.entries.pop_back();
    }

    /// `m_unk3b8[m_unk4ac].c = 0`: the last entry no longer holds.
    fn release_last(&mut self) {
        if let Some(last) = self.entries.back_mut() {
            last.hold = false;
        }
    }

    /// `OnCarControl` for one frame's control: `handbrake` (`+0x08`) and a gear change (`+0x14` bits 0 or 1).
    pub fn on_control(&mut self, handbrake: f32, gear_change: bool) {
        use Move::*;
        if gear_change {
            if self.stick {
                if self.hand == Hand::Handbrake {
                    self.release_last();
                    self.last_handbrake = 0.0;
                    self.hand = Hand::Gear;
                    self.drop_last();
                    for e in [
                        entry(HandbrakePull, true, false),
                        entry(GearToHandbrake, true, false),
                        entry(GearPush, false, false),
                        entry(GearPush, true, false),
                        entry(WheelToGear, true, false),
                    ] {
                        self.push(e);
                    }
                } else {
                    // `Unk22a20(1, 2)`: from the wheel (idle, or the last entry playing) the hand goes to the stick
                    // first; else the pending return to the wheel is replaced.
                    let from_wheel = self.entries.len() <= 1;
                    self.hand = Hand::Gear;
                    self.drop_last();
                    if from_wheel {
                        self.push(entry(WheelToGear, false, false));
                    }
                    for e in
                        [entry(GearPush, false, false), entry(GearPush, true, false), entry(WheelToGear, true, false)]
                    {
                        self.push(e);
                    }
                }
            } else {
                if self.hand == Hand::Handbrake {
                    self.last_handbrake = 0.0;
                    self.release_last();
                    self.hand = Hand::Gear;
                    self.drop_last();
                    self.push(entry(HandbrakePull, true, false));
                    self.push(entry(WheelToHandbrake, true, false));
                } else {
                    self.hand = Hand::Gear;
                    self.drop_last();
                }
                self.push(entry(WheelGear, false, false));
                self.push(entry(WheelGear, true, false));
            }
        }
        if handbrake == self.last_handbrake {
            return;
        }
        if handbrake == 0.0 {
            if self.hand != Hand::Handbrake {
                return;
            }
            self.release_last();
            self.drop_last();
            self.push(entry(HandbrakePull, true, false));
            self.push(entry(WheelToHandbrake, true, false));
        } else if self.hand == Hand::Gear {
            if !self.stick {
                return;
            }
            self.hand = Hand::Handbrake;
            self.drop_last();
            self.push(entry(GearToHandbrake, false, false));
            self.push(entry(HandbrakePull, false, true));
        } else {
            if self.entries.back().is_some_and(|e| e.hold) {
                return;
            }
            self.hand = Hand::Handbrake;
            self.drop_last();
            self.push(entry(WheelToHandbrake, false, false));
            self.push(entry(HandbrakePull, false, true));
        }
        self.last_handbrake = handbrake;
    }

    /// `Unk22b90`'s clock: the playing entry runs on by `dt / length`; one that has ended hands over to the next, holds,
    /// or leaves the hand at the wheel.
    pub fn advance(&mut self, dt: f32, length: impl Fn(Move) -> f32) {
        self.replacing = false;
        let Some(&front) = self.entries.front() else {
            self.progress = 0.0;
            return;
        };
        if self.progress < 1.0 {
            self.progress = (self.progress + dt / length(front.mv).max(1e-3)).min(1.0);
        } else if self.entries.len() > 1 {
            self.entries.pop_front();
            self.progress = 0.0;
        } else if !front.hold {
            self.entries.pop_front();
            self.progress = 0.0;
            self.hand = Hand::Wheel;
        }
    }
}

/// `CLM_IKChain::Solve` (LM `0x10027190`, with `Setup` 0x10026fa0): the elbow, from the shoulder, that puts a chain
/// of `upper` and `lower` long links from the shoulder to `to_target`, bending towards `to_pole`. `Setup` builds a
/// frame with `x` towards the target and `y` the pole's part across it; the elbow is `a x + h y` with
/// `a = ((upper² - lower²) / d + d) / 2` clamped to `0..=upper` and `h = sqrt(upper² - a²)`. `None` (the game leaves
/// the arm as it is) unless `0 < a < upper`: out of reach, or the target at the shoulder.
pub fn solve(to_target: Vec3, to_pole: Vec3, upper: f32, lower: f32) -> Option<Vec3> {
    let x = to_target.normalize_or_zero();
    let y = (to_pole - x * to_pole.dot(x)).normalize_or_zero();
    let d = to_target.length();
    let a = (((upper * upper - lower * lower) / d + d) * 0.5).min(upper).max(0.0);
    let h = (upper * upper - a * a).sqrt();
    (a > 0.0 && upper > a).then_some(x * a + y * h)
}

/// Sets node matrices in a pose (world, by node index, parents first) and moves each other node with its nearest
/// edited ancestor, as `CLM_Node::Update` passes a changed matrix down to the children.
pub fn edit(parents: &[Option<usize>], world: &mut [Mat4], edits: &[(usize, Mat4)]) {
    let mut delta: Vec<Option<Mat4>> = vec![None; world.len()];
    for i in 0..world.len() {
        let own = edits.iter().rev().find(|(k, _)| *k == i).map(|(_, m)| *m * world[i].inverse());
        delta[i] = own.or_else(|| parents.get(i).copied().flatten().and_then(|p| delta[p]));
        if let Some(d) = delta[i] {
            world[i] = d * world[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steering_turns_the_wheel_sixty_degrees() {
        let max = 60f32.to_radians();
        assert!((wheel_angle(0.5, max) - 30f32.to_radians()).abs() < 1e-6);
        assert!((wheel_angle(-1.0, max) + max).abs() < 1e-6);
    }

    #[test]
    fn hermite_meets_its_keys_and_leaves_along_the_tangent() {
        let (p0, p1) = (Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0));
        let m = Vec3::new(0.0, 0.0, 300.0);
        assert_eq!(hermite(p0, m, p1, -m, 0.0), p0);
        assert!((hermite(p0, m, p1, -m, 1.0) - p1).length() < 1e-4);
        // Early on, the outgoing tangent dominates: the hand moves back (+z) before it moves across.
        let early = hermite(p0, m, p1, -m, 0.1);
        assert!(early.z > 20.0 && early.x < 1.0, "{early}");
    }

    fn settings() -> Settings {
        Settings {
            to_gear: 0.3,
            to_gear_pushed: 0.2,
            to_handbrake: 0.3,
            to_handbrake_pulled: 0.1,
            gear_to_handbrake_length: 0.3,
            ..Settings::ours()
        }
    }

    /// Runs the ring for `seconds` in 1/100 s steps.
    fn run(ring: &mut Ring, settings: &Settings, seconds: f32) {
        for _ in 0..(seconds * 100.0).round() as usize {
            ring.advance(0.01, |m| settings.length(m));
        }
    }

    #[test]
    fn a_gear_change_goes_to_the_stick_pushes_and_comes_back() {
        let s = settings();
        assert_eq!((s.length(Move::WheelToGear), s.max_steer), (0.3, 60f32.to_radians()));
        let mut ring = Ring::new(true);
        ring.on_control(0.0, true);
        assert_eq!(ring.hand, Hand::Gear);
        let queued: Vec<_> = ring.entries().copied().collect();
        use Move::*;
        assert_eq!(
            queued,
            [
                entry(WheelToGear, false, false),
                entry(GearPush, false, false),
                entry(GearPush, true, false),
                entry(WheelToGear, true, false)
            ]
        );
        // 0.3 + 0.2 + 0.2 + 0.3 s, and a frame or two to hand over each.
        run(&mut ring, &s, 0.95);
        assert!(ring.playing().is_some());
        run(&mut ring, &s, 0.15);
        assert!(ring.playing().is_none());
        assert_eq!(ring.hand, Hand::Wheel);
    }

    #[test]
    fn a_second_gear_change_replaces_the_return_to_the_wheel() {
        let s = settings();
        let mut ring = Ring::new(true);
        ring.on_control(0.0, true);
        run(&mut ring, &s, 0.4);
        assert_eq!(ring.playing().map(|p| p.0.mv), Some(Move::GearPush));
        ring.on_control(0.0, true);
        let moves: Vec<_> = ring.entries().map(|e| (e.mv, e.back)).collect();
        use Move::*;
        assert_eq!(
            moves,
            [(GearPush, false), (GearPush, true), (GearPush, false), (GearPush, true), (WheelToGear, true)]
        );
    }

    #[test]
    fn the_handbrake_holds_until_released_and_turning_round_keeps_the_hand_in_place() {
        let s = settings();
        let mut ring = Ring::new(true);
        ring.on_control(1.0, false);
        assert_eq!(ring.hand, Hand::Handbrake);
        run(&mut ring, &s, 1.0);
        let (held, t) = ring.playing().unwrap();
        assert_eq!((held.mv, held.hold, t), (Move::HandbrakePull, true, 1.0));
        // Pulling harder does nothing while it holds.
        ring.on_control(0.5, false);
        assert_eq!(ring.entries().count(), 1);
        ring.on_control(0.0, false);
        let (now, t) = ring.playing().unwrap();
        assert_eq!((now.mv, now.back, t), (Move::HandbrakePull, true, 1.0));
        run(&mut ring, &s, 1.0);
        assert!(ring.playing().is_none());
        assert_eq!(ring.hand, Hand::Wheel);
    }

    #[test]
    fn a_car_without_a_stick_changes_gear_at_the_wheel() {
        let s = settings();
        let mut ring = Ring::new(false);
        ring.on_control(0.0, true);
        let moves: Vec<_> = ring.entries().map(|e| (e.mv, e.back)).collect();
        assert_eq!(moves, [(Move::WheelGear, false), (Move::WheelGear, true)]);
        // No stick: the handbrake from the gear position is ignored.
        ring.on_control(1.0, false);
        assert_eq!(ring.entries().count(), 2);
        run(&mut ring, &s, 2.1);
        assert!(ring.playing().is_none());
    }

    #[test]
    fn the_ring_holds_at_most_twenty() {
        let mut ring = Ring::new(true);
        for _ in 0..30 {
            ring.on_control(0.0, true);
            ring.on_control(1.0, false);
            ring.on_control(0.0, false);
        }
        assert!(ring.entries().count() <= RING);
    }

    #[test]
    fn ik_keeps_the_bone_lengths_and_fails_out_of_reach() {
        let (pole, target) = (Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.2, 0.0, 0.0));
        let elbow = solve(target, pole, 1.0, 1.0).unwrap();
        assert!((elbow.length() - 1.0).abs() < 1e-5);
        assert!((elbow.distance(target) - 1.0).abs() < 1e-5);
        assert!(elbow.y < 0.0, "bends towards the pole: {elbow}");
        // Out of reach, or at the shoulder: the game leaves the arm.
        assert_eq!(solve(Vec3::new(5.0, 0.0, 0.0), pole, 1.0, 1.0), None);
        assert_eq!(solve(Vec3::new(2.0, 0.0, 0.0), pole, 1.0, 1.0), None);
    }
}
