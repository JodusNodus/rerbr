//! `CMountedRigidBody`: its pull (`Vf64`), step (`Vf6c`), state and pose.

use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::{self, mounted_pose};
use rbr_physics::physics_core::layout::{MountedPullHost, MountedStepHost};

use super::WALKER;
use crate::entities::Op;
use crate::{aligned_frame, Ctx, Decline, Host, Regs, Return};

/// The calls of `CMountedRigidBody::Vf64`, at the entry stack pointers the port gives.
/// The calls of `CMountedRigidBody::Vf64` and `Vf6c`, holding the frame the port runs them in.
struct MountedCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl MountedPullHost for MountedCalls<'_> {
    fn solid_pull(&mut self, body: u32) -> u32 {
        // `CSolid::E43Vf64`'s port, counted as its run.
        let sp = layout::mounted_calls::PullFrame::new(self.frame).solid_sp();
        crate::enter(self.host, sp);
        crate::rigid_body::e43vf64_at(self.host, &mut self.mem, sp, body);
        0
    }

    fn gap_lane(&mut self) -> Option<u32> {
        Some(crate::RESIDUE)
    }

    fn world_compose(&mut self, sp: u32, owner: u32, point: u32, out: u32) {
        crate::car_body::world_compose_at(self.host, &mut self.mem, sp, owner, point, out);
    }

    fn walk(&mut self, sp: u32, src: u32, owner: u32, out: u32) {
        let walker = self.mem.u32(WALKER);
        crate::entities::op(self.host, sp, walker, Op::Mb560 { a: src, b: owner, c: out });
    }
}

/// thiscall `()`: `CMountedRigidBody::Vf64`, the mounted body's pull towards its mount point (`layout::mounted_pull`).
/// The original's frame is `((esp - 4) & !0xf) - 0x70`. A null CDef origin declines before any call.
pub(super) fn mounted_vf64(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp) - 0x70;
    let mut calls = MountedCalls { mem: ctx.mem.clone(), host: ctx.host, frame };
    let eax = super::on_core(ctx, |core| layout::mounted_pull(core, &mut calls, r.ecx, frame))
        .ok_or(Decline::Unsupported("the CDef's origin is the null sentinel"))?;
    Ok(Return::void(eax, 0))
}

/// `CMountedRigidBody::Vf64` (0x521740) on `body` entered at `sp`.
pub(crate) fn mounted_vf64_at(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32) {
    let esp = crate::enter(host, sp);
    let host_frame = crate::car_body::Frame::new(host, esp);
    let frame = aligned_frame(esp) - 0x70;
    let mut calls = MountedCalls { mem: mem.clone(), host: &host_frame, frame };
    super::on_core_in(&host_frame, mem, |core| layout::mounted_pull(core, &mut calls, body, frame))
        .expect("the CDef's origin is the null sentinel");
}

impl MountedStepHost for MountedCalls<'_> {
    fn solid_position_step(&mut self, body: u32, dt: f32) -> u32 {
        let sp = layout::mounted_calls::StepFrame::new(self.frame).solid_sp();
        crate::rigid_body::e43vf6c_at(self.host, &mut self.mem, sp, body, dt);
        0
    }

    fn emit_event(&mut self, _sp: u32, _signal: u32, _sig: u32) -> u32 {
        // The body event has no host consumer: an empty emit leaves eax 0: counted only.
        self.host.ran_direct();
        0
    }

    fn emit_state(&mut self, _sp: u32, _signal: u32, _sig: u32) -> u32 {
        // The body-state signal has no host consumer: an empty emit leaves eax 0: counted only.
        self.host.ran_direct();
        0
    }
}

/// thiscall `(dt)`, `ret 4`: `CMountedRigidBody::Vf6c`, the mounted body's step (`layout::mounted_position_step`). The original's
/// frame is `((esp - 4) & !0xf) - 0xa0`.
pub(super) fn mounted_vf6c(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp) - 0xa0;
    let mut calls = MountedCalls { mem: ctx.mem.clone(), host: ctx.host, frame };
    let dt = f32::from_bits(r.stack[0]);
    let eax = super::on_core(ctx, |core| layout::mounted_position_step(core, &mut calls, r.ecx, dt, frame));
    Ok(Return::void(eax, 4))
}

/// `CMountedRigidBody::Vf6c` (0x521d90) on `body` with `dt` entered at `sp`.
pub(crate) fn mounted_vf6c_at(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32, dt: f32) {
    let esp = crate::enter(host, sp);
    let host_frame = crate::car_body::Frame::new(host, esp);
    let frame = aligned_frame(esp) - 0xa0;
    let mut calls = MountedCalls { mem: mem.clone(), host: &host_frame, frame };
    super::on_core_in(&host_frame, mem, |core| layout::mounted_position_step(core, &mut calls, body, dt, frame));
}

/// `E45_M1980`'s calls, the original's: `NTweak::CBase::SetDirty`, `CCar::BodyCompose` and `E01Vec4::CopyFrom`
/// (the copy direct on the held solids, counted as its run).
struct PoseCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl<S> mounted_pose::PoseHost<S> for PoseCalls<'_> {
    fn set_dirty(&mut self, _: &mut S, base: u32) {
        self.host.ran_direct();
        rbr_physics::ntweak::set_dirty(&mut self.mem, base);
    }

    fn body_compose(&mut self, _: &mut S, owner: u32, a: u32, b: u32) {
        crate::car_body::body_compose_at(self.host, &mut self.mem, 0, owner, a, b);
    }

    fn copy_from(&mut self, _: &mut S, to: u32, src: u32) {
        crate::collision::copy_vec4(self.host, &mut self.mem, to, src);
    }
}

/// `E45_M1980` (0x521980) on `body`: the mounted body's pose from its state (`mounted_pose::pose_update`).
pub(crate) fn mounted_pose_update(host: &dyn Host, mem: &mut Mem, body: u32) {
    host.ran_direct();
    let mut calls = PoseCalls { host, mem: mem.clone() };
    super::on_core_in(host, mem, |core| mounted_pose::pose_update(core, &mut calls, body));
}
