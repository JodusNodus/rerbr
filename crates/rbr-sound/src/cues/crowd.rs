//! The people's extras: the spectators' bed, and what a group does as the car comes by.
//!
//! - The bed ([`Extra::Spectators`]): every group of spectators adds its level at the camera: its size
//!   ([`BED_SIZE`] people the full recording, by power), falling to nothing from [`BED_REACH`]'s first to its second
//!   metre from the camera, and how near the car is to it (from [`BED_CALM`] of it with the car [`BED_CAR`]'s second
//!   metre away to all of it at the first: a crowd cheers the car it sees). The groups add up by power, and the loop
//!   plays on the side their power lies.
//! - A pass: the car coming within [`PASS`]'s first metre of a group above [`PASS_SPEED`] m/s (it counts again once
//!   the car has been past the second). A group of [`FANS`] spectators or more sounds an air horn or cowbells
//!   ([`Extra::AirHorn`], [`Extra::Cowbells`]: each a quarter of the passes, at most one every [`FANS_GAP`] s), a
//!   marshal blows the whistle three passes in eight ([`Extra::Whistle`]), a photographer takes
//!   [`CLICKS`] frames [`CLICK_GAP`] s apart ([`Extra::Shutter`]). Each plays where its group stands, at the
//!   distance gain of its range from the camera.
//!
//! The picks are the cue's own seeded numbers, one per pass, so a drive sounds the same every time.

use crate::context::{Group, Role};
use crate::engine::Rng;
use crate::extras::Extra;
use crate::voice::Command;
use crate::world::{distance_gain, pan};

use super::{ramp, Step};

const BED_SIZE: f32 = 12.0;
const BED_MOST: f32 = 1.5;
const BED_REACH: [f32; 2] = [10.0, 120.0];
const BED_CAR: [f32; 2] = [15.0, 70.0];
const BED_CALM: f32 = 0.35;
const BED_GAIN: f32 = 0.7;
const PASS: [f32; 2] = [45.0, 90.0];
const PASS_SPEED: f32 = 8.0;
const FANS: u32 = 3;
const FANS_GAP: f32 = 2.5;
const FANS_RANGE: (f32, f32) = (12.0, 200.0);
const FANS_GAIN: f32 = 0.8;
const WHISTLE_RANGE: (f32, f32) = (8.0, 150.0);
const WHISTLE_GAIN: f32 = 0.6;
const CLICKS: [u32; 2] = [3, 5];
const CLICK_GAP: f32 = 0.16;
const CLICK_RANGE: (f32, f32) = (3.0, 40.0);
const CLICK_GAIN: f32 = 0.8;

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// The crowd cues' state between steps.
#[derive(Debug, Clone)]
pub struct Crowd {
    rng: Rng,
    /// Per group: the car is within its pass distance.
    near: Vec<bool>,
    /// Seconds since the last horn or bells.
    fans: f32,
    /// The photographers' frames still to take: where, how many, and the seconds to the next.
    clicks: Vec<([f32; 3], u32, f32)>,
}

impl Default for Crowd {
    fn default() -> Crowd {
        Crowd { rng: Rng::new(0xc40d), near: Vec::new(), fans: FANS_GAP, clicks: Vec::new() }
    }
}

impl Crowd {
    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        let (people, scene) = (&at.context.people, at.scene);
        let side = |at: [f32; 3]| pan(scene.listener, scene.right, at);
        let heard = |extra, gain: f32, range, at: [f32; 3]| Command::Extra {
            extra,
            gain: gain * distance_gain(distance(scene.listener, at), range),
            pitch: 1.0,
            pan: side(at),
        };

        let (mut power, mut sides) = (0.0, 0.0);
        for group in people.iter().chain(&at.context.cheering).filter(|g| g.role == Role::Spectator) {
            let size = (group.count as f32 / BED_SIZE).sqrt().min(BED_MOST);
            let reach = (1.0 - ramp(BED_REACH, distance(scene.listener, group.at))).powi(2);
            let cheer = BED_CALM + (1.0 - BED_CALM) * (1.0 - ramp(BED_CAR, distance(scene.car, group.at)));
            let p = (size * reach * cheer).powi(2);
            power += p;
            sides += p * side(group.at);
        }
        let bed = power.sqrt().min(BED_MOST);
        out.push(Command::Extra {
            extra: Extra::Spectators,
            gain: BED_GAIN * if bed < 1e-3 { 0.0 } else { bed },
            pitch: 1.0,
            pan: if power > 0.0 { (sides / power).clamp(-1.0, 1.0) } else { 0.0 },
        });

        self.fans += at.dt;
        self.near.resize(people.len(), false);
        let fast = at.sound.speed.abs() > PASS_SPEED;
        for (k, group) in people.iter().enumerate() {
            let d = distance(scene.car, group.at);
            let near = d < PASS[usize::from(self.near[k])];
            if near && !self.near[k] && fast {
                self.pass(group, out, heard);
            }
            self.near[k] = near;
        }

        self.clicks.retain_mut(|(at_group, left, wait)| {
            *wait -= at.dt;
            if *wait <= 0.0 {
                out.push(heard(Extra::Shutter, CLICK_GAIN, CLICK_RANGE, *at_group));
                (*left, *wait) = (*left - 1, CLICK_GAP);
            }
            *left > 0
        });
    }

    /// The car passes `group`: one pick, and what the group does with it.
    fn pass(
        &mut self,
        group: &Group,
        out: &mut Vec<Command>,
        heard: impl Fn(Extra, f32, (f32, f32), [f32; 3]) -> Command,
    ) {
        let pick = self.rng.rand() % 8;
        match group.role {
            Role::Spectator if group.count >= FANS && pick < 4 && self.fans >= FANS_GAP => {
                let extra = if pick < 2 { Extra::AirHorn } else { Extra::Cowbells };
                out.push(heard(extra, FANS_GAIN, FANS_RANGE, group.at));
                self.fans = 0.0;
            }
            Role::Marshal if pick < 3 => out.push(heard(Extra::Whistle, WHISTLE_GAIN, WHISTLE_RANGE, group.at)),
            Role::Photographer => self.clicks.push((group.at, CLICKS[0] + pick % (CLICKS[1] - CLICKS[0] + 1), 0.0)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use rbr_recording::sound::Sound;

    use super::super::tests::{gain, step};
    use super::*;
    use crate::context::Context;
    use crate::world::Scene;

    fn group(role: Role, x: f32, count: u32) -> Group {
        Group { role, at: [x, 5.0, 0.0], count }
    }

    /// The car (and the camera in it) driving along x at 20 m/s from `from` for `steps` steps of 0.05 s: every
    /// command, with its step.
    fn drive(crowd: &mut Crowd, people: &[Group], from: f32, steps: usize) -> Vec<(usize, Command)> {
        let sound = Sound { speed: 20.0, ..Sound::default() };
        let context = Context { people: people.into(), ..Context::default() };
        (0..steps)
            .flat_map(|k| {
                let x = from + k as f32;
                let scene = Scene { listener: [x, 0.0, 1.0], car: [x, 0.0, 0.0], ..Scene::default() };
                let mut out = Vec::new();
                crowd.step(&Step { dt: 0.05, ..step(&sound, &scene, &context) }, &mut out);
                out.into_iter().map(move |c| (k, c))
            })
            .collect()
    }

    fn count(out: &[(usize, Command)], extra: Extra) -> usize {
        out.iter().filter(|(_, c)| matches!(c, Command::Extra { extra: e, .. } if *e == extra)).count()
    }

    #[test]
    fn the_bed_is_loudest_beside_the_group_and_on_its_side() {
        let people = [group(Role::Spectator, 0.0, 12)];
        let out = drive(&mut Crowd::default(), &people, -200.0, 400);
        let bed = |k: usize| {
            out.iter().find_map(|&(step, c)| match c {
                Command::Extra { extra: Extra::Spectators, gain, pan, .. } if step == k => Some((gain, pan)),
                _ => None,
            })
        };
        assert_eq!(bed(0).unwrap().0, 0.0, "200 m away");
        let (beside, side) = bed(200).unwrap();
        assert!((beside - BED_GAIN).abs() < 0.05, "{beside}");
        // The group stands at +y, the listener's right is +x: beside it the group is ahead or behind, in the middle.
        assert!(side.abs() < 0.2, "{side}");
        assert!(bed(150).unwrap().0 < beside && bed(150).unwrap().0 > 0.0);
        assert_eq!(bed(399).unwrap().0, 0.0);
        let nobody = drive(&mut Crowd::default(), &[], -200.0, 400);
        assert!(nobody.iter().all(|(_, c)| gain(&[*c], Extra::Spectators) == Some(0.0)));
    }

    #[test]
    fn the_people_at_a_righted_car_cheer() {
        let sound = Sound::default();
        let cheering = Some(group(Role::Spectator, 0.0, 5));
        let mut out = Vec::new();
        Crowd::default().step(&step(&sound, &Scene::default(), &Context { cheering, ..Context::default() }), &mut out);
        let bed = out.iter().find_map(|c| gain(&[*c], Extra::Spectators)).unwrap();
        assert!(bed > 0.4, "{bed}");
        assert_eq!(count(&out.into_iter().map(|c| (0, c)).collect::<Vec<_>>(), Extra::AirHorn), 0);
    }

    #[test]
    fn a_group_does_its_thing_once_a_pass() {
        // Sixteen groups 300 m apart: about half sound a horn or bells, each once.
        let fans: Vec<Group> = (0..16).map(|k| group(Role::Spectator, k as f32 * 300.0, 8)).collect();
        let out = drive(&mut Crowd::default(), &fans, -100.0, 5000);
        let (horns, bells) = (count(&out, Extra::AirHorn), count(&out, Extra::Cowbells));
        assert!(horns >= 1 && bells >= 1 && (4..=12).contains(&(horns + bells)), "{horns} horns, {bells} bells");
        assert_eq!(out, drive(&mut Crowd::default(), &fans, -100.0, 5000), "the same every drive");
        // One or two people sound nothing.
        let few: Vec<Group> = (0..16).map(|k| group(Role::Spectator, k as f32 * 300.0, 2)).collect();
        let out = drive(&mut Crowd::default(), &few, -100.0, 5000);
        assert_eq!(count(&out, Extra::AirHorn) + count(&out, Extra::Cowbells), 0);
        // A photographer takes three to five frames, a marshal whistles at some passes.
        let out = drive(&mut Crowd::default(), &[group(Role::Photographer, 0.0, 1)], -100.0, 300);
        assert!((3..=5).contains(&count(&out, Extra::Shutter)), "{}", count(&out, Extra::Shutter));
        let marshals: Vec<Group> = (0..16).map(|k| group(Role::Marshal, k as f32 * 300.0, 1)).collect();
        let whistles = count(&drive(&mut Crowd::default(), &marshals, -100.0, 5000), Extra::Whistle);
        assert!((2..=10).contains(&whistles), "{whistles}");
    }

    #[test]
    fn a_car_standing_by_a_group_is_no_pass() {
        let sound = Sound::default();
        let context = Context { people: [group(Role::Photographer, 0.0, 1)].into(), ..Context::default() };
        let mut crowd = Crowd::default();
        let mut out = Vec::new();
        (0..100).for_each(|_| crowd.step(&step(&sound, &Scene::default(), &context), &mut out));
        assert_eq!(out.iter().filter(|c| gain(&[**c], Extra::Shutter).is_some()).count(), 0);
    }
}
