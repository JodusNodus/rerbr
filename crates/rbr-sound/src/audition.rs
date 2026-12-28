//! The last seconds of the drive over and over while it stands paused, to set the volumes by ear (the pause menu's Sound
//! page, ours). The mixer plays the steps' commands again, so it sounds as the drive did; the drive's own mixer waits
//! beside it and goes on from where it stopped.

use std::collections::VecDeque;

use crate::mixer::stage::Stage;
use crate::mixer::Mixer;
use crate::voice::{Command, Speech};
use crate::STEP;

/// How much of the drive is kept, seconds.
const SECONDS: f32 = 8.0;
/// It goes silent for this long before it starts over, seconds: the car is somewhere else then.
const FADE: f32 = 0.15;
/// And for this long before it changes over to another stage, seconds: the two do not meet where one ends.
const TURN: f32 = 0.07;
/// Where a call is put in when none was said in it, seconds.
const CALL_AT: f32 = 1.0;

/// The last steps' commands.
#[derive(Debug, Default)]
pub(crate) struct Recent(VecDeque<Vec<Command>>);

impl Recent {
    pub fn push(&mut self, step: Vec<Command>) {
        if self.0.len() >= (SECONDS / STEP) as usize {
            self.0.pop_front();
        }
        self.0.push_back(step);
    }

    /// `commands` given between two steps go with the last.
    pub fn add(&mut self, commands: &[Command]) {
        if let Some(step) = self.0.back_mut() {
            step.extend_from_slice(commands);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// It playing.
#[derive(Debug)]
pub(crate) struct Audition {
    /// The mixer as the drive left it.
    pub held: Mixer,
    steps: Vec<Vec<Command>>,
    next: usize,
    /// Seconds played that have not made a step yet.
    left: f32,
    /// The stage it changes over to, and the seconds until then.
    turning: Option<(Stage, f32)>,
}

impl Audition {
    /// Of the steps kept in `recent`, which stay there; `call` is said when they have no call of their own.
    pub fn new(held: Mixer, recent: &Recent, call: Vec<Command>) -> Audition {
        let mut steps: Vec<Vec<Command>> = recent.0.iter().cloned().collect();
        let said = |c: &Command| matches!(c, Command::Speech(Speech::Sample(_)));
        if !steps.iter().flatten().any(said) {
            if let Some(step) = steps.get_mut((CALL_AT / STEP) as usize) {
                step.extend(call);
            }
        }
        Audition { held, steps, next: 0, left: 0.0, turning: None }
    }

    /// The steps of the next `seconds`.
    pub fn play(&mut self, seconds: f32) -> Vec<Command> {
        self.left += seconds.min(0.1);
        let mut out = Vec::new();
        while self.left >= STEP && !self.steps.is_empty() {
            self.left -= STEP;
            out.extend_from_slice(&self.steps[self.next]);
            self.next = (self.next + 1) % self.steps.len();
        }
        out
    }

    /// Changes over to `stage` once it is silent ([`Audition::turned`]); the drive's mixer has it at once.
    pub fn turn(&mut self, stage: Stage) {
        self.held.swap_stage(stage.clone());
        self.turning = Some((stage, TURN));
    }

    /// The stage to change over to now, `seconds` after the last call.
    pub fn turned(&mut self, seconds: f32) -> Option<Stage> {
        let (_, left) = self.turning.as_mut()?;
        *left -= seconds;
        self.turning.take_if(|(_, left)| *left <= 0.0).map(|(stage, _)| stage)
    }

    /// Whether it is about to start over or to change over.
    pub fn fading(&self) -> bool {
        self.turning.is_some() || ((self.steps.len() - self.next) as f32) * STEP < FADE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::CarBank;
    use crate::mixer::Listening;
    use crate::volumes::Volumes;
    use rbr_formats::data::Data;

    fn steps(n: usize) -> Recent {
        let mut recent = Recent::default();
        (0..n).for_each(|k| recent.push(vec![Command::SpeechGap(k as f32)]));
        recent
    }

    #[test]
    fn the_last_seconds_play_over_and_over_with_a_call_in_them() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let mixer = || Mixer::new(&CarBank::load(&data, 0).unwrap(), 44100, Volumes::default());
        let kept = (SECONDS / STEP) as usize;
        let recent = steps(kept + 10);
        assert_eq!((recent.0.len(), &recent.0[0]), (kept, &vec![Command::SpeechGap(10.0)]));
        let call = vec![Command::Speech(Speech::Sample(4))];
        let mut audition = Audition::new(mixer(), &recent, call.clone());
        let said = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Speech(_))).count();
        let all: Vec<Command> = (0..200).flat_map(|_| audition.play(0.05)).collect();
        assert_eq!((all.len(), said(&all)), ((10.0 / STEP) as usize + 2, 2), "ten seconds: over again after eight");
        // A drive with a call of its own keeps it; a stopped window does not make it hurry.
        let mut own = steps(300);
        own.add(&call);
        let mut audition = Audition::new(mixer(), &own, call);
        assert_eq!(audition.play(60.0).len(), (0.1 / STEP) as usize);
        assert!(!audition.fading());
        let rest: Vec<Command> = (0..19).flat_map(|_| audition.play(0.1)).collect();
        assert_eq!(said(&rest), 0);
        assert!(audition.fading() && said(&audition.play(0.1)) == 1);
        // Another stage waits for the silence, and has the drive's mixer at once.
        audition.play(0.1);
        assert!(!audition.fading() && audition.turned(1.0).is_none());
        audition.turn(Stage::new(Listening::Headphones, 44100));
        assert!(audition.fading() && audition.turned(TURN / 2.0).is_none());
        assert!(audition.turned(TURN).is_some_and(|stage| stage.on_head()) && !audition.fading());
        // Nothing driven yet: nothing plays.
        assert!(Audition::new(mixer(), &steps(0), Vec::new()).play(1.0).is_empty());
    }
}
