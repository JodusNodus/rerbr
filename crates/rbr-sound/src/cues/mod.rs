//! The cues (ours): the rules that play the extras (`crate::extras`), one module per part of the drive. A cue is
//! pure: it reads a step ([`Step`]: the SND1 record, the step's impacts and flat tyres, the camera's scene, the frame's
//! [`Context`] and the weather) and gives commands, keeping only its own state between steps. None of them takes a
//! number from the models' shared random numbers (the ones that pick have their own, seeded), so the retail voices'
//! picks and timing stay as they were with the cues running.
//!
//! [`Cues`] runs them all, and sends a loop's command only when it changes.

use rbr_recording::particles::CarDamage;
use rbr_recording::sound::{Flat, Sound};
use rbr_recording::WHEELS;

use crate::context::Context;
use crate::extras::Extra;
use crate::voice::Command;
use crate::world::{Scene, Sky};

pub mod cabin;
pub mod car;
pub mod crowd;
pub mod damage;
pub mod weather;

/// What the cues read at a step of `dt` seconds.
#[derive(Debug, Clone, Copy)]
pub struct Step<'a> {
    pub sound: &'a Sound,
    pub impacts: &'a [CarDamage],
    pub flat: &'a [Flat; WHEELS],
    pub scene: &'a Scene,
    pub context: &'a Context,
    pub sky: Sky,
    pub dt: f32,
}

/// An extra at the car or in the cabin: a loop's gain and pitch, or a one-shot played once.
pub(crate) fn play(extra: Extra, gain: f32, pitch: f32) -> Command {
    Command::Extra { extra, gain, pitch, pan: 0.0 }
}

/// `x`'s place from `from` to `to`, 0 to 1.
pub(crate) fn ramp([from, to]: [f32; 2], x: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

pub(crate) fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// `level` moved toward `target` over a step of `dt` seconds with time constant `time`.
pub(crate) fn follow(level: f32, target: f32, dt: f32, time: f32) -> f32 {
    level + (target - level) * (1.0 - (-dt / time).exp())
}

/// How rough the road is: the four struts' mean speed, m/s.
pub(crate) fn struts(sound: &Sound) -> f32 {
    let mean = sound.strut_velocity.iter().map(|v| v.abs()).sum::<f32>() / 4.0;
    if mean.is_nan() {
        0.0
    } else {
        mean
    }
}

/// Every cue's state between steps.
#[derive(Debug, Clone, Default)]
pub struct Cues {
    cabin: cabin::Cabin,
    car: car::Car,
    damage: damage::Damage,
    weather: weather::Weather,
    crowd: crowd::Crowd,
    /// Each loop's last command, by `Extra as usize`.
    sent: Vec<Option<Command>>,
}

impl Cues {
    /// The extras' commands for a step.
    pub fn step(&mut self, at: &Step) -> Vec<Command> {
        let mut out = Vec::new();
        self.cabin.step(at, &mut out);
        self.car.step(at, &mut out);
        self.damage.step(at, &mut out);
        self.weather.step(at, &mut out);
        self.crowd.step(at, &mut out);
        self.sent.resize(Extra::ALL.len(), None);
        out.retain(|command| {
            let Command::Extra { extra, gain, .. } = *command else { return true };
            if !extra.def().looped {
                return gain > 0.0;
            }
            let last = &mut self.sent[extra as usize];
            // A silent loop stays silent whatever its pitch and side; one never commanded is silent already.
            let silent = |c: &Option<Command>| !matches!(c, Some(Command::Extra { gain, .. }) if *gain > 0.0);
            let same = *last == Some(*command) || (gain <= 0.0 && silent(last));
            *last = Some(*command);
            !same
        });
        out
    }

    /// A new drive of the stage: the passes, the timers and the damage seen start over.
    pub fn restart(&mut self) {
        *self = Cues { sent: std::mem::take(&mut self.sent), ..Cues::default() };
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The gain of `extra`'s command in `out`.
    pub(crate) fn gain(out: &[Command], extra: Extra) -> Option<f32> {
        out.iter().find_map(|c| match *c {
            Command::Extra { extra: e, gain, .. } if e == extra => Some(gain),
            _ => None,
        })
    }

    pub(crate) fn step<'a>(sound: &'a Sound, scene: &'a Scene, context: &'a Context) -> Step<'a> {
        Step {
            sound,
            impacts: &[],
            flat: &[Flat { lost: 0.0, rim: 0.0 }; WHEELS],
            scene,
            context,
            sky: Sky::default(),
            dt: 0.01,
        }
    }

    /// At rest with nothing around, no extra sounds; a loop is commanded when it changes and not again.
    #[test]
    fn nothing_plays_at_rest_and_loops_are_sent_on_change() {
        let (sound, scene, context) = (Sound::default(), Scene::default(), Context::default());
        let mut cues = Cues::default();
        assert_eq!(cues.step(&step(&sound, &scene, &context)), []);
        let fast = Sound { speed: 50.0, ..Sound::default() };
        let first = cues.step(&step(&fast, &scene, &context));
        assert!(gain(&first, Extra::CabinWind).is_some_and(|g| g > 0.0), "{first:?}");
        assert_eq!(cues.step(&step(&fast, &scene, &context)), []);
        let stopped = cues.step(&step(&sound, &scene, &context));
        assert_eq!(gain(&stopped, Extra::CabinWind), Some(0.0));
        // Silent, its pitch moving with the speed: nothing to send.
        let slow = Sound { speed: 1.0, ..Sound::default() };
        assert_eq!(cues.step(&step(&slow, &scene, &context)), []);
    }

    /// No cue asks for more than twice a recording's level, whatever the step.
    #[test]
    fn gains_stay_bounded() {
        let mut sound = Sound { speed: 90.0, strut_velocity: [5.0; 4], ..Sound::default() };
        for block in &mut sound.tyres {
            (block[0x17], block[9], block[8]) = (1, 90f32.to_bits(), 5f32.to_bits());
        }
        let people: Vec<_> = (0..40)
            .map(|k| crate::context::Group {
                role: crate::context::Role::Spectator,
                at: [k as f32, 3.0, 0.0],
                count: 400,
            })
            .collect();
        let context = Context {
            controls: crate::context::Controls { brake: 1.0, handbrake: 1.0 },
            body: 1.0,
            woods: 1.0,
            people: people.into(),
            ..Context::default()
        };
        let scene = Scene { inside: false, ..Scene::default() };
        let mut cues = Cues::default();
        for k in 0..2000 {
            let at =
                Step { sky: Sky { cloud: 3, rain: 100.0, precipitation: 100.0 }, ..step(&sound, &scene, &context) };
            for command in cues.step(&at) {
                let Command::Extra { extra, gain, pitch, pan } = command else { panic!("{command:?}") };
                assert!((0.0..=2.0).contains(&gain), "step {k}: {extra:?} at {gain}");
                assert!((0.25..=4.0).contains(&pitch) && (-1.0..=1.0).contains(&pan), "{command:?}");
            }
        }
    }
}
