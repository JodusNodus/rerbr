//! The co-driver (rbr-recomp `notes/sound.md` sections 9 and 10): the countdown numbers of `CSoundFX` (0x4ba810) on
//! the HUD's countdown codes (`FUN_00578c30`) and the damage calls of `CCarSound::OnSpeech` (0x4ab940) with their
//! senders, said by the built-in voice. The pace notes are a pack's ([`crate::custom_codriver`]). Pure: speech
//! commands per step.

use rbr_recording::car::CarState;

use crate::voice::{Command, Speech};

/// `FUN_00572e60`'s distances: a value snaps to the nearer end of the segment it is in (below 10 to 10, above 1000
/// to 1000).
const SNAP: [f32; 16] =
    [10.0, 15.0, 30.0, 50.0, 70.0, 100.0, 150.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0];

/// `FUN_00572e60` (the HUD's called distance).
pub fn snap(value: f32) -> f32 {
    if value < SNAP[0] {
        return SNAP[0];
    }
    for pair in SNAP.windows(2) {
        let t = (value - pair[0]) / (pair[1] - pair[0]);
        if (0.0..=1.0).contains(&t) {
            return if t < 0.5 { pair[0] } else { pair[1] };
        }
    }
    SNAP[15]
}

/// The HUD's countdown codes: 8 at 3 s, 7 at 2 s, 6 at 1 s, 9 at 0, each said as the countdown passes its mark. Ours:
/// a mark it was already below when first seen is skipped (a drive joined late, as a snapshot's), and so are those of
/// a fall of [`JUMP`] in one step: a jump start ends the countdown at once (`rbr_gameplay::race_clock`), and the car
/// has left by then.
const COUNTDOWN: [(f32, u32); 4] = [(3.0, 3), (2.0, 2), (1.0, 1), (0.0, 0)];
const JUMP: f32 = 0.5;

/// The damage calls' senders: the battery at or below 6 (0x731b0c) sends 1, no brakes 4, water above 120 (0x731b08)
/// 5; the broken gearbox (its dogs grind) sends 8, and each `CSigCarDamageSpeech`
/// of the step sends its code (`RingStore`'s 8, the broken gear actuator; the ring's other steps send nothing).
const BATTERY_FLAT: f32 = 6.0;
const WATER_HOT: f32 = 120.0;

/// The co-driver's state between steps.
#[derive(Debug, Clone, Default)]
pub struct CoDriver {
    /// The countdown at the last step.
    countdown: Option<f32>,
    /// The damage calls already made (`CCarSound +0x4c`; never reset in a drive).
    latch: u32,
    /// A replay: no damage calls (`E19IsState2`).
    pub replay: bool,
    /// The co-driver switch is off (option `+0x3e8 & 4`, inferred): no pace notes (the pack's,
    /// `crate::custom_codriver`). The countdown and the damage calls do not test it.
    pub muted: bool,
}

impl CoDriver {
    /// The commands of one step: the countdown and the damage calls, `speech` the step's ([`Signals::speech`]).
    ///
    /// [`Signals::speech`]: rbr_recording::signals::Signals::speech
    pub fn step(&mut self, car: &CarState, speech: u32, countdown: Option<f32>) -> Vec<Command> {
        let mut out = Vec::new();
        if let Some((t, last)) = countdown.zip(self.countdown).filter(|(t, last)| last - t < JUMP) {
            let passed = COUNTDOWN.iter().filter(|(at, _)| t <= *at && last > *at);
            out.extend(passed.map(|&(_, number)| Command::Speech(Speech::Number(number))));
        }
        self.countdown = countdown;
        let mut calls = Vec::new();
        if car.battery <= BATTERY_FLAT {
            calls.push(1);
        }
        if car.brakes.working == 0 {
            calls.push(4);
        }
        if car.engine.water() > WATER_HOT {
            calls.push(5);
        }
        if car.driveline.grind_speed != 0.0 {
            calls.push(8);
        }
        calls.extend((0..32).filter(|code| speech & 1 << code != 0));
        for code in calls {
            out.extend(self.damage_call(code));
        }
        out
    }

    /// A new drive of the stage (a restart): the countdown and the damage calls start over.
    pub fn restart(&mut self) {
        *self = CoDriver { replay: self.replay, muted: self.muted, ..CoDriver::default() };
    }

    /// The damage calls of other senders: the suspension's broken damper (7) and the engine fire (6).
    pub fn damage_calls(&mut self, codes: &[u32]) -> Vec<Command> {
        codes.iter().filter_map(|&code| self.damage_call(code)).collect()
    }

    /// `OnSpeech`: each code once, none in a replay.
    fn damage_call(&mut self, code: u32) -> Option<Command> {
        let bit = 1 << (code & 0x1f);
        if self.replay || self.latch & bit != 0 {
            return None;
        }
        self.latch |= bit;
        Some(Command::Speech(Speech::Damage(code)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_snap_to_the_nearer_call() {
        assert_eq!(snap(4.0), 10.0);
        assert_eq!(snap(22.0), 15.0);
        assert_eq!(snap(23.0), 30.0);
        assert_eq!(snap(124.0), 100.0);
        assert_eq!(snap(125.0), 150.0);
        assert_eq!(snap(5000.0), 1000.0);
    }

    #[test]
    fn the_countdown_says_three_two_one_go_once() {
        let mut c = CoDriver::default();
        let car = CarState::default();
        let mut said = Vec::new();
        for k in 0..900 {
            said.extend(c.step(&car, 0, Some(7.0 - k as f32 * 0.01)));
        }
        assert_eq!(
            said,
            [
                Command::Speech(Speech::Number(3)),
                Command::Speech(Speech::Number(2)),
                Command::Speech(Speech::Number(1)),
                Command::Speech(Speech::Number(0)),
            ]
        );
        // Joined at 1.5 s: only "one" and the go.
        let mut late = CoDriver::default();
        let said: Vec<_> = (0..300).flat_map(|k| late.step(&car, 0, Some(1.5 - k as f32 * 0.01))).collect();
        assert_eq!(said, [Command::Speech(Speech::Number(1)), Command::Speech(Speech::Number(0))]);
    }

    #[test]
    fn a_jump_start_says_no_more_of_the_countdown() {
        let mut c = CoDriver::default();
        let car = CarState::default();
        let countdown = (0..450).map(|k| 7.0 - k as f32 * 0.01).chain((0..200).map(|k| k as f32 * -0.01));
        let said: Vec<_> = countdown.flat_map(|t| c.step(&car, 0, Some(t))).collect();
        assert_eq!(said, [Command::Speech(Speech::Number(3))]);
    }

    #[test]
    fn a_restart_counts_down_and_calls_the_damage_again() {
        let mut c = CoDriver { muted: true, ..CoDriver::default() };
        let car = CarState::default();
        let drive = |c: &mut CoDriver, speech: u32| -> Vec<_> {
            (0..900).flat_map(|k| c.step(&car, speech, Some(7.0 - k as f32 * 0.01))).collect()
        };
        assert_eq!(drive(&mut c, 0).len(), 4);
        assert_eq!(c.step(&car, 1 << 8, Some(-2.0)), [Command::Speech(Speech::Damage(8))]);
        c.restart();
        assert!(c.muted);
        let said = drive(&mut c, 1 << 8);
        assert_eq!(said.len(), 5, "{said:?}");
        assert!(said.contains(&Command::Speech(Speech::Damage(8))));
    }

    #[test]
    fn damage_calls_play_once_and_never_in_a_replay() {
        let mut c = CoDriver::default();
        let mut car = CarState::default();
        car.engine.coolant = 130.0 + rbr_recording::car::KELVIN;
        assert_eq!(c.step(&car, 0, None), [Command::Speech(Speech::Damage(5))]);
        assert!(c.step(&car, 0, None).is_empty());
        assert_eq!(c.step(&car, 1 << 8, None), [Command::Speech(Speech::Damage(8))]);
        assert!(c.step(&car, 1 << 8, None).is_empty());
        let mut replay = CoDriver { replay: true, ..CoDriver::default() };
        assert!(replay.step(&car, 1 << 8, None).is_empty());
    }
}
