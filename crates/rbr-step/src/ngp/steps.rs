//! NGP's wrappers of the physics step's functions.

use crate::stage::on_stage;
use rbr_physics::mem::Mem;
use rbr_physics::tyre::end_slips as outputs;
use rbr_physics::tyre::layout::{self, entries};
use rbr_physics::tyre::step_scale::{self as step_wrapper, SurfaceHeatPercent};
use rbr_physics::wheel::layout::update as tag_blend_update;

use crate::{Ctx, Decline, Host, Regs, Return};

use super::address::at;
use super::{f, SETTINGS};

/// `0x1005b660` (thiscall on the scratch, 16 words, `ret 0x40`): NGP's wrapper of `CScratch::Step`
/// (`rbr_physics::tyre::step_scale`) around the ported `Step`: [`tyre_step`].
pub(crate) fn step_wrapper(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    tyre_step(ctx.host, &mut ctx.mem, r.ecx, &r.stack[..16])?;
    Ok(Return::void(0, 0x40))
}

/// [`step_wrapper`]'s body on `host` and `mem` for the tyre whose scratch is at `scratch`, with the wrapper's sixteen
/// stack words `stack`. Also the wheel step's direct call. On a decline the memory is as it was.
pub(crate) fn tyre_step(host: &dyn Host, mem: &mut Mem, scratch: u32, stack: &[u32]) -> Result<(), Decline> {
    let m = &*mem;
    let settings = m.u32(m.u32(at(SETTINGS).expect("hooked only with NGP")));
    if settings == 0 {
        return Err(Decline::Unsupported("NGP's settings object is not made yet"));
    }
    let def = m.u32(scratch + 0x10);
    let saved: [u32; 0x20] = m.u32s(def + 0x204);
    let p = stack[4];
    let k = step_wrapper::speed_factor(crate::tyre::read_tyre(host, scratch, |t| t.scratch.speed));
    let percent = SurfaceHeatPercent {
        class_2: m.u32(settings + 0xe98),
        class_1: m.u32(settings + 0xea8),
        class_3: m.u32(settings + 0xeb8),
    };
    let scale = step_wrapper::surface_scale(m.u32(p + 0x148), m.u32(def + 0xc), percent);
    let words = [0x48, 0x58, 0x78].map(|o| m.u32(p + o));
    for o in [0x48, 0x58, 0x78] {
        mem.set_f32(p + o, k * mem.f32(p + o));
    }
    if let Some(s) = scale {
        for o in (0x204..0x244).step_by(4) {
            mem.set_f32(def + o, mem.f32(def + o) * s);
        }
    }
    let ret = crate::tyre::step_in(host, mem, scratch, stack);
    for (o, w) in (0x204..0x284).step_by(4).zip(saved) {
        mem.set_u32(def + o, w);
    }
    if ret.is_err() {
        // `Step` declined before writing: undo the speed factor too, so the original runs on the entry state.
        for (o, w) in [0x48, 0x58, 0x78].into_iter().zip(words) {
            mem.set_u32(p + o, w);
        }
    }
    ret
}

/// `0x1005b4a0` (thiscall, `CScratch::ComputeOutputs`'s 17 stack words): the 1.02 function through NGP's call of the
/// original, then its edits of the lateral and longitudinal end slips.
pub(crate) fn compute_outputs(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let s = &r.stack;
    let stiffnesses = crate::tyre::limit_stiffnesses(ctx, r.ecx, s[6]);
    let (shares, scales) = ([f(s[1]), f(s[2])], [f(s[4]), f(s[5])]);
    let input =
        crate::tyre::on_tyre(ctx, r.ecx, |v, t| entries::friction_limits_input(v, t, stiffnesses, shares, scales))
            .map_err(|_| Decline::Unsupported("index outside the frame"))?;
    let out = outputs::friction_limits(&input);
    layout::store_friction_limits(&mut ctx.mem, std::array::from_fn(|i| s[7 + i]), &out);
    Ok(Return::void(0, 0x44))
}

/// `0x1005e8a0` (stdcall `(blk)`): NGP's rewrite of `M3D230`. Its eax (the CRT's leftovers) isn't modelled.
pub(crate) fn tag_blend(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    tag_blend_update(&mut ctx.mem, r.stack[0]);
    Ok(Return::void(0, 4))
}


/// `0x1004df40` (thiscall `(a, b)` on the slot): NGP's 16 by 16 sheet lookup.
pub(crate) fn sample_slot(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    Ok(Return::void(
        on_stage(ctx.host, &ctx.mem, |stage| rbr_physics::stage::layout::sample_slot(stage, r.ecx, f(a), f(b))),
        8,
    ))
}
