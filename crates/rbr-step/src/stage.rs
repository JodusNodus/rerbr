//! The stage's readers (the drive line's and the material table's bindings): they run on the typed stage the host
//! holds over a step ([`crate::Host::typed`]), else on the image (the per-call path: the image is the stage's, which
//! a step does not write).

use rbr_physics::mem::Mem;
use rbr_physics::stage::layout::StageView;

use crate::Host;
use crate::{Ctx, Decline, Regs, Return};

/// Runs `run` on the stage's store: the typed stage while the host holds it, the image for the rest.
pub(crate) fn on_stage<T>(host: &dyn Host, mem: &Mem, run: impl FnOnce(&StageView) -> T) -> T {
    let typed = host.typed();
    run(&StageView::new(Some(&*typed.stage), mem))
}

// NGP's material slot lookup (from `ngp/steps.rs`).

/// `0x1004df40` (thiscall `(a, b)` on the slot): NGP's 16 by 16 sheet lookup.
pub(crate) fn sample_slot(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    Ok(Return::void(
        on_stage(ctx.host, &ctx.mem, |stage| rbr_physics::stage::layout::sample_slot(stage, r.ecx, f(a), f(b))),
        8,
    ))
}

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}
