//! The profiler: the counter frequency, `ProfExit`, `E46ProfSample::EnterName` and `E46ProfChan::Enter`.

use super::lists::{set_word, word};
use crate::mem::Mem;

/// The Windows call the sample makes. Returns the eax the call leaves (`QueryPerformanceCounter`'s BOOL).
pub trait ProfHost {
    /// `QueryPerformanceCounter` (stdcall, the pointer to the 64-bit result) into the word at `at`.
    fn counter(&mut self, at: u32) -> u32;
}

/// The calls `EnterName` makes besides the counter: `CLink::Unlink` (0x47d160, thiscall on the sample) takes a linked
/// sample out of its queue first.
pub trait EnterHost: ProfHost {
    fn unlink(&mut self, sample: u32);
}

/// The performance counter's frequency (`QueryPerformanceFrequency`, stored by the profiler's setup) as a 64-bit word.
const FREQUENCY: u32 = 0x165b208;
/// `E46_ProfFreq` (0x5286a0): `QueryPerformanceFrequency`'s `frequency` stored as the profiler's.
pub fn store_frequency(mem: &mut Mem, frequency: u64) {
    set_word64(mem, FREQUENCY, frequency);
}

/// The sample's counter at its start (+0x10). The profiler's state is write-only (nothing reads the queue, the samples or
/// their times), so after the boot's frame sample only this enter remains: the steps do not run the profiler.
const START: u32 = 0x10;

pub(super) fn set_word64(mem: &mut Mem, at: u32, v: u64) {
    mem.set_u32(at, v as u32);
    mem.set_u32(at + 4, (v >> 32) as u32);
}

/// The physics object's flag word (`+0x38`) and the CDef's (`+0x160f4`, the log flags), and the log hook's bit.
pub(super) const PHYSICS_FLAGS_AT: u32 = 0x38;
pub(super) const LOG_FLAGS_AT: u32 = 0x160f4;
pub(super) const LOG_HOOK_FLAG: u32 = 0x4000;

/// The profiler's queue: the head and the tail of the sample list, and its count.
const PROF_HEAD_AT: u32 = 0x0165_f108;
const PROF_TAIL_AT: u32 = 0x0165_f10c;
const PROF_COUNT_AT: u32 = 0x0165_f110;
/// A sample's link (+0 next, +4 previous, +8 the owner: the queue's head while linked) and its name (+0x30).
const PROF_PREV_AT: u32 = 4;
const PROF_OWNER_AT: u32 = 8;
const PROF_NAME_AT: u32 = 0x30;

/// `E46ProfSample::EnterName` (0x528820) on `sample`: a linked sample leaves its queue (and the count drops), then goes to
/// the tail, the name is stored and the counter (+0x10) is read. Returns the eax the counter call leaves.
pub fn prof_enter(host: &mut impl EnterHost, mem: &mut Mem, sample: u32, name: u32) -> u32 {
    let owner = word(mem, sample + PROF_OWNER_AT);
    if owner != 0 {
        let count = word(mem, owner + 8).wrapping_sub(1);
        set_word(mem, owner + 8, count);
        host.unlink(sample);
    }
    let tail = word(mem, PROF_TAIL_AT);
    set_word(mem, sample + PROF_PREV_AT, tail);
    set_word(mem, sample, 0);
    let head = if tail != 0 {
        set_word(mem, tail, sample);
        word(mem, PROF_HEAD_AT)
    } else {
        sample
    };
    set_word(mem, PROF_HEAD_AT, head);
    set_word(mem, PROF_TAIL_AT, sample);
    set_word(mem, sample + PROF_OWNER_AT, PROF_HEAD_AT);
    let count = word(mem, PROF_COUNT_AT).wrapping_add(1);
    set_word(mem, PROF_COUNT_AT, count);
    set_word(mem, sample + PROF_NAME_AT, name);
    host.counter(sample + START)
}
