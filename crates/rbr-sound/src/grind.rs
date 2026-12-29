//! The H-shifter's missed shift (ours), from recordings of a real gearbox (`scripts/make-grind-set.py`): a bite as the
//! teeth first meet, a grind for as long as the lever is held against the gear, and the last few strikes as it lets go. A
//! dog box has fewer and heavier teeth than a synchro box. The levels and [`PITCH`] are guesses.

use crate::cues::play;
use crate::extras::Extra;
use crate::voice::Command;

/// The box refusing the gear, and how fast its teeth pass each other against the shifter's reference rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grind {
    Dog(f32),
    Synchro(f32),
}

const BITE_GAIN: f32 = 1.5;
const GRIND_GAIN: f32 = 2.2;
const EASE_GAIN: f32 = 1.2;
/// The recording plays at the contact rate to this power: the hits come faster, while the case they ring in, which is
/// the same at any speed, moves little (0.84 to 1.28 over the shifter's range).
const PITCH: f32 = 0.4;

/// What the lever is held against.
#[derive(Debug, Default)]
pub(crate) struct Shift {
    held: Option<Extra>,
    /// The bites played, so that the next is another recording.
    bites: usize,
}

impl Shift {
    pub(crate) fn step(&mut self, contact: Option<Grind>) -> Vec<Command> {
        let contact = contact.map(|contact| match contact {
            Grind::Dog(rate) => (Extra::GrindDog, rate, &[Extra::BiteDog1, Extra::BiteDog2][..]),
            Grind::Synchro(rate) => (
                Extra::GrindSynchro,
                rate,
                &[Extra::BiteSynchro1, Extra::BiteSynchro2, Extra::BiteSynchro3, Extra::BiteSynchro4][..],
            ),
        });
        let last = std::mem::replace(&mut self.held, contact.map(|(grind, ..)| grind));
        let mut out = Vec::new();
        if let Some(last) = last.filter(|_| last != self.held) {
            out.push(play(last, 0.0, 1.0));
            let ease = if last == Extra::GrindDog { Extra::EaseDog } else { Extra::EaseSynchro };
            out.push(play(ease, EASE_GAIN, 1.0));
        }
        if let Some((grind, rate, bites)) = contact {
            if last != self.held {
                out.push(play(bites[self.bites % bites.len()], BITE_GAIN, 1.0));
                self.bites += 1;
            }
            out.push(play(grind, GRIND_GAIN, rate.powf(PITCH)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A held lever bites once, not once a frame, each new push bites with another recording, and letting go eases once.
    #[test]
    fn each_push_bites_once() {
        let mut shift = Shift::default();
        let mut bites = |contact| -> Vec<Extra> {
            let commands = shift.step(contact);
            let shots = commands.iter().filter_map(|c| match c {
                Command::Extra { extra, .. } if !extra.def().looped => Some(*extra),
                _ => None,
            });
            shots.collect()
        };
        let first = bites(Some(Grind::Dog(1.0)));
        assert_eq!((first.len(), bites(Some(Grind::Dog(1.2)))), (1, vec![]));
        assert_eq!((bites(None), bites(None)), (vec![Extra::EaseDog], vec![]));
        let second = bites(Some(Grind::Dog(1.0)));
        assert_eq!(second.len(), 1);
        assert_ne!(first, second);
    }
}
