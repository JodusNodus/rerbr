//! `--recorded-payload`: each step is fed the recording's control payload as it is. An NGP live drive's payload is
//! unquantized, which the replay entry `QuantizedControl::from_payload` rounds: the game's side takes that rounded
//! control ([`representable`]), the physics the recorded words ([`Exact`]).

use rbr_gameplay::control::CarControl;
use rbr_gameplay::game::{PhysicsStep, StepSample};
use rbr_gameplay::stage::State;

use crate::physics::Runner;

/// The Rust physics fed `words`, the recorded payload, in place of each control the game emits.
pub struct Exact<'p, 'a> {
    pub runner: &'p mut Runner<'a>,
    pub words: Option<[u32; 8]>,
}

impl PhysicsStep for Exact<'_, '_> {
    fn step(&mut self, control: Option<CarControl>, index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        let control = control.map(|c| self.words.map_or(c, recorded));
        self.runner.step(control, index, inside_step);
    }

    fn app_state(&mut self, state: State) {
        self.runner.app_state(state);
    }

    fn drive_gear(&self) -> Option<u32> {
        self.runner.drive_gear()
    }
}

/// The payload words as a control, word 6 included.
fn recorded(w: [u32; 8]) -> CarControl {
    let f = f32::from_bits;
    CarControl {
        throttle: f(w[0]),
        brake: f(w[1]),
        handbrake: f(w[2]),
        clutch: f(w[3]),
        steering: f(w[4]),
        flags: w[5],
        gear: Some(w[6]),
        aux: w[7],
    }
}

/// `words` with its steering and pedals clamped to what the replay's quantized control holds (steering up to 127/127.5,
/// pedals 0..1), for the game side's control: NGP's unquantized payload reaches a full lock of 1.0, which rounds to
/// step 128. The physics is still fed `words` as they are ([`Exact`]).
pub fn representable(mut words: [u32; 8]) -> [u32; 8] {
    let clamp = |w: u32, lo: f32, hi: f32| f32::from_bits(w).clamp(lo, hi).to_bits();
    for w in &mut words[..4] {
        *w = clamp(*w, 0.0, 1.0);
    }
    words[4] = clamp(words[4], -1.0, 127.0 / 127.5);
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::payload;

    #[test]
    fn a_recorded_payload_feeds_its_own_words() {
        let words = [0.3f32.to_bits(), 0, 1.0f32.to_bits(), 0x3c00_0001, (-0.123_456_7f32).to_bits(), 4, 3, 1];
        let bytes = payload(&recorded(words), 0xdead_beef);
        let back: Vec<u32> = bytes.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(back, words);
    }

    #[test]
    fn a_full_lock_is_representable() {
        let mut words = [0; 8];
        words[4] = 1.0f32.to_bits();
        assert!(rbr_gameplay::control::QuantizedControl::from_payload(words).is_none());
        assert!(rbr_gameplay::control::QuantizedControl::from_payload(representable(words)).is_some());
    }
}
