//! The stage's time keeper (`NRegulation::CTimeKeeper`, `src/rbr/RBR_E21_TimeKeeper.cpp`): `Record` (0x4a0540,
//! called by `CCar::Vf6cx` once a step) and `Update` (0x4a0320, its count steers `CCar::Update9AF0`). The typed port is
//! `rbr_gameplay::timing`; the memory is read into it and the words it changed are written back (`layout`).
//!
//! `Record`'s checkpoint payload is written but not emitted (`CMultiSignal1::Emit` 0x4a0390 has no consumer). The
//! original emits from two frames: `Check` (the start, when `Check` started timing) before `Record` sets `last` and
//! `cur`, and `Record` itself otherwise; the card is stored in that order.

pub mod layout;

use crate::mem::Mem;
use crate::physics_core::layout::typed::slot;
use crate::step::Host;
use rbr_gameplay::timing::{Checkpoint, CheckpointKind};

/// `CTimeKeeper::Record` (0x4a0540) on `keeper` with `f8` and the clock `timer`: the card's update and the
/// checkpoint emit, its payload at `payload_at`. The caller counts the run. The call's words are not written: none
/// is read after them.
pub(crate) fn record_in(host: &dyn Host, mem: &mut Mem, keeper: u32, f8: f32, timer: f64, payload_at: u32) {
    let card = layout::card(mem, keeper);
    // The held card where the host lifted it (the step's path), else the image's words.
    let own = host.time_keeper().filter(|o| o.keeper_at == keeper && o.card_at == card);
    let before = match &own {
        Some(o) => o.load_card(),
        None => layout::load_card(mem, card),
    };
    let store = |mem: &mut Mem, value: &rbr_gameplay::timing::TimeCard| match &own {
        Some(o) => o.store_card(value),
        None => layout::store_card(mem, card, value),
    };
    let (after, checkpoint) = before.record(f8, timer, layout::max_time_step(mem));
    let Some(cp) = checkpoint else {
        store(mem, &after);
        return;
    };
    if checked_by_check(&before, &cp) {
        let mut started = after;
        started.last = before.last;
        started.cur = before.cur;
        store(mem, &started);
        match &own {
            Some(o) => o.set_flag20(),
            None => layout::set_flag20(mem, card),
        }
        emit_in(host, mem, payload_at, &cp);
        store(mem, &after);
    } else {
        store(mem, &after);
        emit_in(host, mem, payload_at, &cp);
    }
}

/// The checkpoint payload written, but not emitted: `CSigCheckPointTime` has no host consumer. An empty emit
/// leaves nothing a later read sees: counted only.
fn emit_in(host: &dyn Host, mem: &mut Mem, at: u32, cp: &Checkpoint) {
    for (k, word) in layout::payload(cp).iter().enumerate() {
        mem.set_u32(at + 4 * k as u32, *word);
    }
    host.ran_direct();
}

/// Whether `Check` (not `Record`'s own start) made the checkpoint: it runs only unheld and unstarted, and then starts
/// with `fired` (the speed or distance start) or at a nonnegative elapsed time (the first branch, `fired` 0).
fn checked_by_check(before: &rbr_gameplay::timing::TimeCard, cp: &Checkpoint) -> bool {
    !before.started && before.hold == 0 && cp.kind == CheckpointKind::Start && (cp.fired || cp.time >= 0.0)
}

/// `CTimeKeeper::Update` (0x4a0320) on `keeper`: the sampled distance and the still count. The car step's
/// direct call runs it; no binding remains. No stack word is written and none is read after it (the call takes
/// no arguments).
pub(crate) fn update_in(host: &dyn Host, mem: &mut Mem, keeper: u32) -> u32 {
    let own = host.time_keeper().filter(|o| o.keeper_at == keeper);
    let before = match &own {
        Some(o) => o.load_keeper(),
        None => layout::load_keeper(mem, keeper),
    };
    let step = crate::step::physics_core::read_core(host, mem, layout::state(mem), slot::step_counter);
    let (after, count) = before.update(step);
    match &own {
        Some(o) => o.store_sampling(&after),
        None => layout::store_sampling(mem, keeper, &after),
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::Mem;
    use crate::step::Host;
    use std::cell::RefCell;

    /// The card at 0x1000 (no splits, hold 0, not started, origin `origin`), the keeper at 0x2000 with `last` as the
    /// card's last distance and `sampled` and `still` as its counters, the clock at 0x3000 and the application root
    /// (step 200, `MaxTimeStep` 0.007), the signal manager at 0x7000.
    fn world(origin: f64, clock: f64, last: f32) -> Mem {
        let mut mem = Mem::new();
        mem.map(0x1000, &[0; 0xa0]);
        mem.set_u32(0x2004, 0x1000);
        mem.set_f32(0x1030, 100.0);
        mem.set_f32(0x1048, 400.0);
        put_f64(&mut mem, 0x1038, origin);
        mem.set_f32(0x101c, last);
        mem.set_f32(0x2008, last);
        mem.set_u32(0x200c, 0);
        put_f64(&mut mem, 0x3000, clock);
        mem.set_u32(layout::APP, 0x4000);
        mem.set_u32(0x4020, 0x5000);
        mem.set_u32(0x5018, 200);
        mem.set_u32(0x4024, 0x6000);
        mem.set_f32(0x6000 + 0x1608c, 0.007);
        mem.set_u32(0x893600, 0x7000);
        mem
    }

    fn put_f64(mem: &mut Mem, at: u32, value: f64) {
        mem.set_u32(at, value.to_bits() as u32);
        mem.set_u32(at + 4, (value.to_bits() >> 32) as u32);
    }

    /// A host call: the stack pointer, the callee, `ecx` and the arguments.
    type Logged = (u32, u32, u32, Vec<u32>);

    /// Records the host calls.
    #[derive(Default)]
    struct Calls(RefCell<Vec<Logged>>);

    impl Host for Calls {
        fn call_at(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> crate::step::Called {
            self.0.borrow_mut().push((sp, addr, ecx, args.to_vec()));
            crate::step::Called { eax: 0, st0: 0.0 }
        }
    }

    #[test]
    fn record_that_check_starts_emits_the_start() {
        // Before the start (origin 43200, clock 43185): the distance is past the start line, so Check's second branch.
        let host = Calls::default();
        let mut mem = world(43200.0, 43185.0, 0.0);
        record_in(&host, &mut mem, 0x2000, 150.0, 43185.0, 0x9000 - 0x3c);
        assert_eq!(mem.u32(0x1040), 1, "started");
        assert_eq!(mem.u32(0x1020), 1, "flag20 set by Check");
        assert_eq!(mem.f32(0x101c), 150.0, "last");
        let calls = host.0.borrow();
        assert!(calls.is_empty(), "the checkpoint emit is dropped (no host call)");
        let payload = (0..5).map(|k| mem.u32(0x9000 - 0x3c + 4 * k)).collect::<Vec<_>>();
        assert_eq!(payload, [0, 1, (-15.0f32).to_bits(), 0, 1]);
    }
}
