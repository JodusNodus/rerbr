//! The car's per-step control input: the control payload (`notes/gameplay.md` "Control payload")'s eight words, or
//! the neutral words when the override timer is above zero (every word zero but the handbrake at 1.0; the gear word
//! is left as it was). The scratch sim, the engine and the drive take the payload; the car keeps its throttle, brake
//! and steering. Unless the replay object is in its state 2, the payload's flags pick: the reset flag asks the car to
//! reset (after clearing the partial-contact flag) unless the car's gate is closed; otherwise the call-for-help flag
//! probes the car's motion and emits: the pair (out, 1) on the problem signal when the probe returns 0, or the
//! outside-assistance worker when it returns nonzero. Last, the step counter stores, for its first four thousand-step
//! marks, the timer's word and the payload's steering. The order is the original's; the calls are answered from the
//! original's records.

use super::layout::{self, control as word};
use crate::car_body::store::CarStore;
use crate::mem::Mem;
use crate::physics_core::layout::TELEMETRY_GLOBAL;

/// The calls the control update makes out of its own body. The test answers them from the original's records.
pub trait ControlCalls<S = Mem> {
    /// The scratch sim reads the payload words (it may write the scratch).
    fn read_packet(&mut self, mem: &mut S, scratch: u32, payload: [u32; 8]);
    /// The engine's no-op on the payload.
    fn engine_idle(&mut self, mem: &mut S, engine: u32, payload: [u32; 8]);
    /// The drive reads the payload (handbrake and aux).
    fn drive_control(&mut self, mem: &mut S, drive: u32, payload: [u32; 8]);
    /// Nonzero when the replay object (the global) is in its state 2.
    fn replay_is_state2(&mut self, replay: u32) -> u32;
    /// The car's gate: nonzero when it is closed.
    fn blocked(&mut self, car: u32) -> u32;
    /// The car's reset.
    fn reset_car(&mut self, car: u32);
    /// The motion probe on the car: its return word, and the out word it writes.
    fn motion_probe(&mut self, car: u32) -> (u32, u32);
    /// The problem signal's emit on `emitter` with the pair (out, 1), passed by pointer.
    fn emit_problem(&mut self, emitter: u32, pair: [u32; 2]);
    /// The outside-assistance worker on the car with the words 1, 0.5 and 4.0.
    fn assist(&mut self, car: u32, words: [u32; 3]);
}

/// The neutral payload the override takes, by word: throttle, brake, handbrake (1.0), clutch, steering, flags, gear
/// and aux. The gear word is never written into the original's local block (its flags are 0, so the packet's gear
/// value goes unread): `RESIDUE` stands there.
const NEUTRAL: [u32; 8] = [0, 0, 0x3F80_0000, 0, 0, 0, 0, 0];

/// The words the outside-assistance worker takes after a call for help: 1, 0.5 and 4.0.
const ASSIST_WORDS: [u32; 3] = [1, 0x3F00_0000, 0x4080_0000];

/// The number of timing marks, at every thousandth step.
const MARKS: u32 = 4;

/// Applies the control payload `payload` (its eight words, [`word::SIZE`]) to `car`: the neutral words when the
/// override timer is above zero, else the payload as given; the flags and the step marks read the given payload in
/// either case, as the original reads its `p`. Returns the new step count.
pub fn apply_control<S: CarStore>(calls: &mut impl ControlCalls<S>, mem: &mut S, car: u32, payload: [u32; 8]) -> u32 {
    let taken = if mem.override_timer(car) > 0.0 { NEUTRAL } else { payload };
    calls.read_packet(mem, layout::scratch_at(car), taken);
    calls.engine_idle(mem, layout::engine_at(car), taken);
    calls.drive_control(mem, layout::drive_at(car), taken);
    let at = |offset: u32| taken[(offset / 4) as usize];
    let words = [at(word::STEERING), at(word::THROTTLE), at(word::BRAKE)];
    mem.keep_controls(car, words[0], words[1], words[2]);

    if calls.replay_is_state2(mem.u32(TELEMETRY_GLOBAL)) == 0 {
        let flags = payload[(word::FLAGS / 4) as usize];
        if flags & word::FLAG_RESET != 0 {
            if calls.blocked(car) == 0 {
                mem.set_partial_contact_flag(car, 0);
                calls.reset_car(car);
            }
        } else if flags & word::FLAG_CALL_FOR_HELP != 0 {
            let (ret, out) = calls.motion_probe(car);
            if ret == 0 {
                calls.emit_problem(layout::signal_at(mem, layout::PROBLEM_EMITTER_AT), [out, 1]);
            } else {
                calls.assist(car, ASSIST_WORDS);
            }
        }
    }

    let steps = mem.step_count(car);
    if steps.is_multiple_of(1000) && steps / 1000 < MARKS {
        let timer_word = mem.timer_word();
        mem.set_step_mark(car, steps / 1000, timer_word, payload[(word::STEERING / 4) as usize]);
    }
    mem.set_step_count(car, steps.wrapping_add(1));
    steps.wrapping_add(1)
}
