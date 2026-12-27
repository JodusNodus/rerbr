//! The impact sounds from the step's `CSigCarDamage` emits (`rbr_recording::particles::CarDamage`), as
//! `CCollisionSnd::OnDamage` (0x4b27c0) and `Vf64` (0x4b2ed0) play them. Pure. rbr-recomp `notes/sound.md` section 7.
//!
//! The original plays each emit; ours plays a step's strongest (a frame's substeps can emit several). Only the ranged
//! set sounds in retail (`SOUNDDEF::SHATTER` and `GLASS` are muted), and the scream in the car.
//!
//! Ours: a contact that lasts while the car moves plays one impact, not 1.02's one for every step of it
//! ([`Impacts::step`]); and with no wheel down, the body sliding on loose ground plays the ground's loop.

use rbr_recording::particles::CarDamage;

use crate::voice::{Command, Loop, Shot};

/// The impact sounds from a power of 100 (0x72bf10); the ranged set takes the power plus 500 (0x731cd4) and plays
/// from 200 (0x730890), its index rising by 0.005 per unit above 200. Above 8000 (0x731e08) in the car, the speech
/// voice stops and the scream plays.
pub(crate) const MIN_POWER: f32 = 100.0;
const RANGED_ADD: f32 = 500.0;
const RANGED_FROM: f32 = 200.0;
const RANGED_STEP: f32 = 0.005;
const SCREAM_POWER: f32 = 8000.0;
/// Ours: after a ranged impact the next plays only after this many steps (0.15 s) and once the contact has
/// ended, or sooner when its power is more than [`HARDER`] times the last one's. Scraping along a bank emits every
/// step, and 1.02 plays each, up to 140 impacts a second (the Lancer drive), a rattle the mixer's cap
/// of 3 ranged impacts only thins.
const GAP_STEPS: u32 = 21;
/// Ours: after a scream the next plays only after this many steps (1 s: a grunt is 0.36 s, and 1.02's hits above
/// [`SCREAM_POWER`] are far apart) and, like the ranged impact, for a new contact or one [`HARDER`] than the last.
/// A hard hit that bounces or rolls gives one grunt, not one for every step of it stacked on each other.
const SCREAM_GAP_STEPS: u32 = 143;
pub(crate) const HARDER: f32 = 1.5;
/// Ours: a ranged impact's level is its power's share of this (amplitude by the hit's strength); 1.02 plays a
/// touch of 100 as loud as a crash. The sample still follows the power.
const FULL_POWER: f32 = 1000.0;
/// Ours, the slide: a contact lasts this many steps past its last emit and counts from its second one. With no wheel
/// on the ground the body itself is sliding (on its roof or side): the contact then holds [`SLIDE_HOLD`] steps (the
/// emits pause for up to 0.2 s in a slide), and on loose ground the ground's own loop (`Loop::Slide`) plays at
/// [`SLIDE_GROUND`] by the car's speed over [`SLIDE_SPEED`] (m/s, silent to full), pitched [`SLIDE_PITCH`] over the
/// same, rising in about 30 ms and falling in 150 (a share of the way each step). Measured on a roof slide from 110
/// to 70 km/h (Fiat 131, RSF 1075, in the car): the mix stayed at its driving level, the engine leading.
const HOLD_STEPS: u32 = 4;
const SLIDE_HOLD: u32 = 30;
const SLIDE_GROUND: f32 = 2.0;
const SLIDE_SPEED: [f32; 2] = [1.0, 15.0];
const SLIDE_PITCH: [f32; 2] = [0.7, 1.0];
const SLIDE_RISE: f32 = 0.25;
const SLIDE_FALL: f32 = 0.05;
/// Below this the falling loop is silent.
const SLIDE_FLOOR: f32 = 0.001;

/// The impact state between steps.
#[derive(Debug, Clone, Default)]
pub struct Impacts {
    /// `SOUNDDEF::RANGED` volume times the `Impacts` amp.
    pub ranged_gain: f32,
    /// The `ImpactScreams` amp.
    pub scream_gain: f32,
    pub ranged_count: usize,
    pub scream_count: usize,
    /// Steps until the next ranged impact may play, and the last one's power ([`GAP_STEPS`]).
    wait: u32,
    last_power: f32,
    /// Steps until the next scream may play ([`SCREAM_GAP_STEPS`]).
    scream_wait: u32,
    /// Steps left of the contact and its emitting steps so far ([`HOLD_STEPS`]).
    hold: u32,
    run: u32,
    /// The ground loop's level in a slide ([`SLIDE_GROUND`]).
    ground: f32,
}

impl Impacts {
    pub fn new(ranged_gain: f32, scream_gain: f32, ranged_count: usize, scream_count: usize) -> Impacts {
        Impacts { ranged_gain, scream_gain, ranged_count, scream_count, ..Impacts::default() }
    }

    /// The commands for a step's `CSigCarDamage` emits with the car at `speed` m/s; `rand` stands for the original's
    /// `rand()` calls. `slide` is set while no wheel is on the ground, to whether the ground the wheels last ran on is
    /// loose.
    pub fn step(
        &mut self,
        hits: &[CarDamage],
        speed: f32,
        inside: bool,
        slide: Option<bool>,
        mut rand: impl FnMut() -> u32,
    ) -> Vec<Command> {
        self.wait = self.wait.saturating_sub(1);
        self.scream_wait = self.scream_wait.saturating_sub(1);
        let hit = hits.iter().max_by(|a, b| a.force.total_cmp(&b.force)).filter(|h| h.force >= MIN_POWER);
        let new = hit.is_some();
        let power = hit.map_or(0.0, |h| h.force);
        let ranged = hit.is_some_and(|h| (1..4).contains(&(h.kind as i32)));
        let touching = self.hold > 0;
        let mut out = Vec::new();
        let fresh = !touching || power > self.last_power * HARDER;
        if new && power > SCREAM_POWER && inside && self.scream_count > 0 && self.scream_wait == 0 && fresh {
            self.scream_wait = SCREAM_GAP_STEPS;
            out.push(Command::Shot { shot: Shot::Scream(rand() as usize % self.scream_count), gain: self.scream_gain });
        }
        if new && ranged && ((self.wait == 0 && !touching) || power > self.last_power * HARDER) {
            if let Some(index) = ranged_index(power + RANGED_ADD, self.ranged_count, &mut rand) {
                let gain = self.ranged_gain * (power / FULL_POWER).min(1.0);
                out.push(Command::Shot { shot: Shot::Ranged(index), gain });
                (self.wait, self.last_power) = (GAP_STEPS, power);
            }
        }
        if new && ranged {
            (self.hold, self.run) = (if slide.is_some() { SLIDE_HOLD } else { HOLD_STEPS }, self.run + 1);
        } else {
            self.hold = self.hold.saturating_sub(1);
            if self.hold == 0 {
                self.run = 0;
            }
        }
        let pace = ((speed.abs() - SLIDE_SPEED[0]) / (SLIDE_SPEED[1] - SLIDE_SPEED[0])).clamp(0.0, 1.0);
        let target = if self.run > 1 && slide == Some(true) { self.ranged_gain * pace * SLIDE_GROUND } else { 0.0 };
        let was = self.ground;
        self.ground += (target - was) * if target > was { SLIDE_RISE } else { SLIDE_FALL };
        if self.ground < SLIDE_FLOOR && target == 0.0 {
            self.ground = 0.0;
        }
        if self.ground > 0.0 || was > 0.0 {
            let pitch = SLIDE_PITCH[0] + (SLIDE_PITCH[1] - SLIDE_PITCH[0]) * pace;
            out.push(Command::Loop { voice: Loop::Slide, gain: self.ground, pitch });
        }
        out
    }
}

/// `Vf64`'s pick: `rand() % 3` plus the steps above 200, and past the end `count - 1 - rand() % 3`.
pub fn ranged_index(v: f32, count: usize, rand: &mut impl FnMut() -> u32) -> Option<usize> {
    if v < RANGED_FROM || count == 0 {
        return None;
    }
    let index = (rand() % 3) as usize + ((v - RANGED_FROM) * RANGED_STEP) as usize;
    Some(if index >= count { (count - 1).saturating_sub((rand() % 3) as usize) } else { index })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step with one ranged emit of `power`.
    fn hit(power: f32) -> [CarDamage; 1] {
        [CarDamage { code: 0, kind: 2, index: 0, force: power, at: [0.0; 3] }]
    }

    #[test]
    fn the_ranged_index_follows_the_power() {
        let mut zero = || 0;
        assert_eq!(ranged_index(150.0, 20, &mut zero), None);
        assert_eq!(ranged_index(1500.0, 20, &mut zero), Some(6));
        assert_eq!(ranged_index(9000.0, 20, &mut || 2), Some(17));
    }

    #[test]
    fn an_emit_plays_once_and_a_hard_one_screams_in_the_car() {
        let mut impacts = Impacts::new(1.0, 0.5, 20, 2);
        assert!(impacts.step(&[], 0.0, true, None, || 0).is_empty());
        let out = impacts.step(&hit(1000.0), 0.0, true, None, || 0);
        assert_eq!(out, [Command::Shot { shot: Shot::Ranged(6), gain: 1.0 }]);
        // A light touch plays at its power's share of 1000, once the gap is over.
        (0..GAP_STEPS).for_each(|_| assert!(impacts.step(&[], 0.0, true, None, || 0).is_empty()));
        let out = impacts.step(&hit(250.0), 0.0, true, None, || 0);
        assert_eq!(out, [Command::Shot { shot: Shot::Ranged(2), gain: 0.25 }]);
        let out = impacts.step(&hit(9000.0), 0.0, true, None, || 1);
        assert_eq!(out[0], Command::Shot { shot: Shot::Scream(1), gain: 0.5 });
        assert!(!out.contains(&Command::StopSpeech), "the pace notes go on");
        // Outside the car no scream; within the gap and not 1.5 times harder, no ranged impact either.
        assert!(impacts.step(&hit(9500.0), 0.0, false, None, || 0).is_empty());
        // Of a step's emits the strongest plays.
        (0..GAP_STEPS).for_each(|_| _ = impacts.step(&[], 0.0, false, None, || 0));
        let both = [hit(300.0)[0], hit(1000.0)[0]];
        assert_eq!(impacts.step(&both, 0.0, false, None, || 0), [Command::Shot { shot: Shot::Ranged(6), gain: 1.0 }]);
    }

    #[test]
    fn a_hard_hit_that_goes_on_gives_one_grunt() {
        let screams =
            |out: &[Command]| out.iter().filter(|c| matches!(c, Command::Shot { shot: Shot::Scream(_), .. })).count();
        let mut impacts = Impacts::new(1.0, 0.5, 20, 2);
        // An emit over the scream's power at every step for 0.7 s (a car pressed against a tree): one grunt.
        let heard: usize = (0..100).map(|_| screams(&impacts.step(&hit(20000.0), 5.0, true, None, || 0))).sum();
        assert_eq!(heard, 1);
        // The contact over and a second on, a new hit grunts again; one 0.2 s after the last does not.
        for _ in 0..SCREAM_GAP_STEPS + HOLD_STEPS {
            impacts.step(&[], 5.0, true, None, || 0);
        }
        assert_eq!(screams(&impacts.step(&hit(20000.0), 5.0, true, None, || 0)), 1);
        for _ in 0..30 {
            impacts.step(&[], 5.0, true, None, || 0);
        }
        assert_eq!(screams(&impacts.step(&hit(20000.0), 5.0, true, None, || 0)), 0);
    }

    #[test]
    fn a_contact_plays_its_first_impact_and_the_harder_ones_only() {
        let mut impacts = Impacts::new(1.0, 0.5, 20, 2);
        // An emit every step for a second at 20 m/s: the first impact and the harder one, no others.
        let steps: Vec<Vec<Command>> = (0..143)
            .map(|k| impacts.step(&hit(if k == 30 { 3000.0 } else { 1000.0 + k as f32 }), 20.0, true, None, || 0))
            .collect();
        let shot = |out: &Vec<Command>| out.iter().any(|c| matches!(c, Command::Shot { .. }));
        assert_eq!((0..143).filter(|&k| shot(&steps[k])).collect::<Vec<_>>(), [0, 30]);
        // On its wheels the contact makes no loop. The contact over, the next touch is an impact again.
        assert!(steps.iter().flatten().all(|c| !matches!(c, Command::Loop { .. })));
        for _ in 0..200 {
            assert!(impacts.step(&[], 20.0, true, None, || 0).is_empty());
        }
        assert!(shot(&impacts.step(&hit(500.0), 20.0, true, None, || 0)));
    }

    #[test]
    fn a_body_sliding_with_no_wheel_down_holds_its_contact_and_on_loose_ground_plays_the_ground() {
        let level = |slide: Option<bool>, speed: f32| {
            let mut impacts = Impacts::new(1.0, 0.5, 20, 2);
            let out: Vec<Command> =
                (0..143).flat_map(|k| impacts.step(&hit(700.0 + (k % 2) as f32), speed, true, slide, || 0)).collect();
            let last = out.iter().rev().find_map(|c| match c {
                Command::Loop { voice: Loop::Slide, gain, pitch } => Some((*gain, *pitch)),
                _ => None,
            });
            // The emits pause for 20 steps: on its wheels the contact ends, in a slide it holds.
            let held = (0..20).all(|_| {
                impacts.step(&[], speed, true, slide, || 0);
                impacts.run > 0
            });
            (last, held)
        };
        assert_eq!(level(None, 20.0), (None, false));
        assert_eq!(level(Some(false), 20.0), (None, true));
        // The ground's loop only on loose ground, at full level and pitch at speed, a car at rest silent.
        let (Some((gain, pitch)), true) = level(Some(true), 20.0) else { panic!() };
        assert!((gain - SLIDE_GROUND).abs() < 1e-3 && (pitch - SLIDE_PITCH[1]).abs() < 1e-6);
        assert_eq!(level(Some(true), 0.5).0, None);
    }
}
