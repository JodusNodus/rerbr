//! NGP's wrappers of the physics step's functions.

use crate::stage::on_stage;
use crate::{Ctx, Decline, Regs, Return};

use super::f;


/// `0x1004df40` (thiscall `(a, b)` on the slot): NGP's 16 by 16 sheet lookup.
pub(crate) fn sample_slot(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    Ok(Return::void(
        on_stage(ctx.host, &ctx.mem, |stage| rbr_physics::stage::layout::sample_slot(stage, r.ecx, f(a), f(b))),
        8,
    ))
}
