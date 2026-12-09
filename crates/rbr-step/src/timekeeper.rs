//! Bindings of the stage's time keeper (`NRegulation::CTimeKeeper`, `src/rbr/RBR_E21_TimeKeeper.cpp`): `Record` (0x4a0540,
//! called by `CCar::Vf6cx` once a step) and `Update` (0x4a0320, its count steers `CCar::Update9AF0`). The typed port is
//! `rbr_gameplay::timing`; the memory is read into it and the words it changed are written back (`layout`).
//!
//! `Record`'s checkpoint is emitted by `CMultiSignal1::Emit` (0x4a0390, bound here) as a host call, so the connections run.
//! The same template's `CSigCarControl` instance (0x48cd90), which hands each step's control payload to the car before
//! `StepForward`, is bound here too.
//! The original emits from two frames: `Check` (the start, when `Check` started timing) before `Record` sets `last` and
//! `cur`, and `Record` itself otherwise. Both are replayed at the original's entry esp.

pub mod layout;

use rbr_gameplay::timing::{Checkpoint, CheckpointKind};
use rbr_physics::physics_core::layout::signal_emit;
use rbr_physics::physics_core::layout::typed::slot;

use crate::engine_driveline::SIGNALS;
use crate::{Binding, Ctx, Decline, Host, Regs, Return, SignalCalleesAt};
use rbr_physics::mem::Mem;

/// `CMultiSignal1<const CSigCheckPointTime&>::Emit` (thiscall, the payload's address on the stack).
const EMIT: u32 = 0x4a0390;
/// `CSignalManager::CMultiSignal1<const CSigCarControl&>::Emit`, the same template.
const CONTROL_EMIT: u32 = 0x48cd90;
/// The signal manager (`[0x893600]`) and the checkpoint signal's offset in it.
const CHECKPOINT_SIGNAL: u32 = 0xc900;

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("timing", addr, name, run)
}

pub static BINDINGS: [Binding; 2] = [
    bind(EMIT, "CMultiSignal1<CSigCheckPointTime>::Emit", emit_at::<EMIT>),
    bind(CONTROL_EMIT, "CMultiSignal1<CSigCarControl>::Emit", emit_at::<CONTROL_EMIT>),
];

/// thiscall `(payload*)`, `ret 4`: the `CMultiSignal1::Emit` instance `EMIT` (0x4a0390 or 0x48cd90), the physics core's
/// emit with the connections through the host, each entered where the original's `Invoke` call is (the emit's frame: four
/// pushes and the argument below the entry). A count out of range declines (the original traps).
fn emit_at<const EMIT: u32>(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    crate::decline_emit_trap(&ctx.mem, r.ecx)?;
    let mut callees = SignalCalleesAt { host: ctx.host, sp: r.esp - 0x18, name: crate::emit_name(EMIT) };
    signal_emit::emit(&mut ctx.mem, &mut callees, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `CTimeKeeper::Diff` (0x4a0290) on the keeper: `finish - start` from the active time card. The car step's
/// direct call runs it on the held car; no binding remains.

/// `CTimeKeeper::Record` (0x4a0540) on `keeper` with `f8` and the clock `timer`: the card's update and the
/// checkpoint emit, at `sp_check`/`at_check` when `Check` starts timing and at `sp_record`/`at_record`
/// otherwise. The binding and the car step's direct call share it; the direct caller counts the run. The
/// call's words are never written and none is read after them (the original takes `sp` 0, placed far below
/// the frame; each emit's words go where its caller puts them, its payload in scratch nothing else uses then).
pub(crate) fn record_in(host: &dyn Host, mem: &mut Mem, keeper: u32, f8: f32, timer: f64, sp_check: u32, at_check: u32, sp_record: u32, at_record: u32) {
    let card = layout::card(mem, keeper);
    let before = layout::load_card(mem, card);
    let (after, checkpoint) = before.record(f8, timer, layout::max_time_step(mem));
    let Some(cp) = checkpoint else {
        layout::store_card(mem, card, &after);
        return;
    };
    if checked_by_check(&before, &cp) {
        let mut started = after;
        started.last = before.last;
        started.cur = before.cur;
        layout::store_card(mem, card, &started);
        layout::set_flag20(mem, card);
        emit_in(host, mem, sp_check, at_check, &cp);
        layout::store_card(mem, card, &after);
    } else {
        layout::store_card(mem, card, &after);
        emit_in(host, mem, sp_record, at_record, &cp);
    }
}

/// `CMultiSignal1<const CSigCheckPointTime&>::Emit` (0x4a0390) on the checkpoint signal with the payload at `at`.
fn emit_in(host: &dyn Host, mem: &mut Mem, sp: u32, at: u32, cp: &Checkpoint) {
    for (k, word) in layout::payload(cp).iter().enumerate() {
        mem.set_u32(at + 4 * k as u32, *word);
    }
    let signal = mem.u32(SIGNALS) + CHECKPOINT_SIGNAL;
    host.call_at(sp, EMIT, signal, &[at]);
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
    let before = layout::load_keeper(mem, keeper);
    let step = crate::physics_core::read_core(host, mem, layout::state(mem), slot::step_counter);
    let (after, count) = before.update(step);
    layout::store_sampling(mem, keeper, &after);
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Host;
    use rbr_physics::mem::Mem;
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
        fn call_at(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> crate::Called {
            self.0.borrow_mut().push((sp, addr, ecx, args.to_vec()));
            crate::Called { eax: 0, st0: 0.0 }
        }
    }

    #[test]
    fn record_that_check_starts_emits_from_checks_frame() {
        // Before the start (origin 43200, clock 43185): the distance is past the start line, so Check's second branch.
        let host = Calls::default();
        let mut mem = world(43200.0, 43185.0, 0.0);
        record_in(&host, &mut mem, 0x2000, 150.0, 43185.0, 0x9000 - 0x4c, 0x9000 - 0x3c, 0x9000 - 0x24, 0x9000 - 0x14);
        assert_eq!(mem.u32(0x1040), 1, "started");
        assert_eq!(mem.u32(0x1020), 1, "flag20 set by Check");
        assert_eq!(mem.f32(0x101c), 150.0, "last");
        let calls = host.0.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], (0x9000 - 0x4c, EMIT, 0x7000 + 0xc900, vec![0x9000 - 0x3c]));
        let payload = (0..5).map(|k| mem.u32(0x9000 - 0x3c + 4 * k)).collect::<Vec<_>>();
        assert_eq!(payload, [0, 1, (-15.0f32).to_bits(), 0, 1]);
    }
}
