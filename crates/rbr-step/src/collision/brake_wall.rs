//! The brake walls (`CBrakeWall`, `E34WallVf`): queries, raycasts and the penetration emit.

use rbr_physics::collision::layout::wall_tree::{
    self as wall, RaycastCalls, WallEndsHost, WallQueryHost, WallSegmentHost,
};
use rbr_physics::collision::layout::{self};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::signal_emit;

use crate::entities::Op;
use crate::rigid_body::solid_word;
use crate::{Ctx, Decline, Host, Regs, Return, SignalCallees};

/// thiscall `(sig)`: `CMultiSignal1<const CSigCarBrakeWallPenetration&>::Emit` (0x4e4490), the signal template's emit
/// with the connections through the host (as `E41EngineNoiseSignal::Emit`). A count out of range declines (the original
/// traps).
pub(super) fn brake_wall_emit(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    crate::decline_emit_trap(&ctx.mem, r.ecx)?;
    signal_emit::emit(&mut ctx.mem, &mut SignalCallees(ctx.host, crate::emit_name(0x4e4490)), r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// The original's call out of `E34WallVf::Raycast`: the penetration emit (0x4e4490), thiscall on the emitter with the
/// buffer. The emit is the call site's target (0x4e4933), which NGP retargets (to 0x100ed470).
struct WallRaycast<'a>(&'a dyn Host, u32);

impl WallRaycast<'_> {
    fn new<'a>(ctx: &Ctx<'a>) -> WallRaycast<'a> {
        WallRaycast(ctx.host, crate::ngp::Call::BrakeWall.address())
    }
}

impl RaycastCalls for WallRaycast<'_> {
    fn emit_penetration(&mut self, this: u32, out: u32) {
        self.0.call(self.1, this, &[out]);
    }
}

/// `CBrakeWallManager::RaycastEntry` (0x4e4960): thiscall `(point, out)`; the point's copy is in the original's frame,
/// 8 bytes below the entry esp. The point is the car's position (`car+0x140`), a solid's words.
pub(super) fn raycast_entry(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [point, out, ..] = r.stack;
    let xy = [point, point + 4].map(|at| solid_word(ctx.host, &ctx.mem, at));
    let eax = layout::wall_probe(&mut WallRaycast::new(ctx), &mut ctx.mem, r.ecx, xy, out, r.esp - 8);
    Ok(Return::void(eax, 8))
}

/// CBrakeWall::Vf110 (0x4e3860): thiscall on the wall; eax is 1.
pub(super) fn brake_wall_is_active(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(wall::is_active(), 0))
}

/// The calls of `E34WallVf::VfCC`, holding the query's entry esp: the frame lookup goes at the frame's
/// `frame_sp`, as the port passed; the fetches and the box query keep their sps.
struct WallCorners<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
}

impl WallQueryHost for WallCorners<'_> {
    fn frame(&mut self, wall: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(wall) + 0x30);
        crate::call_or_trivial(self.host, layout::wall_box_frame(self.esp).frame_sp, target, wall, &[])
    }

    fn fetch_x(&mut self, matrix: u32, frame: u32) -> rbr_physics::math::vec::Vec4 {
        // The fetched corner at the frame's corner slot, read back immediately; the slot sits above
        // the fetch's stack pointer, which the call's words stay below.
        let out = layout::wall_box_frame(self.esp).corner;
        crate::entities::op(
            self.host,
            layout::wall_box_frame(self.esp).fetch_sp,
            matrix,
            Op::FetchX { out, arg: frame },
        );
        rbr_physics::math::vec::Vec4::load(&self.mem, out)
    }

    fn query_box(&mut self, wall: u32, bounds: rbr_physics::math::vec::Vec4, collector: u32) -> u32 {
        let f = layout::wall_box_frame(self.esp);
        bounds.store(&mut self.mem, f.bounds);
        crate::enter_leaf(self.host, f.query_sp);
        wall::query_box(&mut self.mem, wall, f.bounds, collector)
    }
}

/// CBrakeWall::VfF0's call of the wall's slot 0xe8, holding `VfF0`'s entry esp: the sub-block init runs at the
/// original's frame, and the segment hit at its stack pointer with its four-vector out below it.
struct WallSlotE8<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
}

impl WallSegmentHost for WallSlotE8<'_> {
    fn segment_hit(&mut self, wall: u32, a: u32, b: u32) -> Option<[rbr_physics::math::vec::Vec4; 4]> {
        use rbr_physics::math::vec::Vec4;
        let frame = ((self.esp - 4) & !0xF) - 0x4c;
        let (out, sp) = (frame + 0xc, frame - 0x1c);
        let target = self.mem.u32(self.mem.u32(wall) + 0xe8);
        let hit = self.host.call_at(sp, target, wall, &[a, b, 0, out, 1]).eax;
        if hit == 0 {
            return None;
        }
        Some([
            Vec4::load(&self.mem, out),
            Vec4::load(&self.mem, out + 0x10),
            Vec4::load(&self.mem, out + 0x20),
            Vec4::load(&self.mem, out + 0x30),
        ])
    }
}

/// CBrakeWall::VfF0 (0x4e3970): thiscall on the wall with eight pointers, ret 0x20; eax is 1 when `VfE8` hit.
pub(super) fn brake_wall_vf_f0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut args = [0; 8];
    args.copy_from_slice(&r.stack[..8]);
    let frame = ((r.esp - 4) & !0xF) - 0x4c;
    rbr_physics::car_body::light::sub_block_init(&mut ctx.mem, frame + 0x2c);
    let mut calls = WallSlotE8 { mem: ctx.mem.clone(), host: ctx.host, esp: r.esp };
    let eax = layout::brake_wall_contact(&mut calls, &mut ctx.mem, r.ecx, args);
    Ok(Return::void(eax, 0x20))
}

/// The fetches of `CBrakeWall::VfE8`, holding the segment test's entry esp: each end goes at the frame's
/// first slot, placed at the fetch's stack pointer.
struct EndFetches<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl WallEndsHost for EndFetches<'_> {
    fn fetch_x(&mut self, matrix: u32, worker: u32) -> rbr_physics::math::vec::Vec4 {
        let f = layout::wall_ends_frame(self.esp);
        crate::entities::op(self.host, f.fetch_sp, matrix, Op::FetchX { out: f.first, arg: worker });
        rbr_physics::math::vec::Vec4::load(&self.mem, f.first)
    }
}

/// CBrakeWall::VfE8 (0x4e3a10): thiscall on the wall with `(a, b, c, out, flag)`, ret 0x14; eax is 1 on a hit.
pub(super) fn brake_wall_vf_e8(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut args = [0; 5];
    args.copy_from_slice(&r.stack[..5]);
    let mut calls = EndFetches { host: ctx.host, mem: ctx.mem.clone(), esp: r.esp };
    let eax = layout::wall_segment_hit(&mut calls, &mut ctx.mem, r.ecx, args);
    Ok(Return::void(eax, 0x14))
}

/// E34WallVf::VfCC (0x4e42f0): thiscall on the wall with two corner matrices, ret 8; eax is 1 when the corners' box
/// meets the wall's leaves.
pub(super) fn wall_vf_cc(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    let mut calls = WallCorners { mem: ctx.mem.clone(), host: ctx.host, esp: r.esp };
    let eax = layout::query_wall_box(&mut calls, &mut ctx.mem, r.ecx, a, b);
    Ok(Return::void(eax, 8))
}
