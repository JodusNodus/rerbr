//! `CMountedRigidBody`: its pull (`Vf64`), step (`Vf6c`), state and pose.

use crate::entities::layout::EntityId;
use crate::mem::Mem;
use crate::physics_core::layout::CoreView;
use crate::physics_core::layout::{self, mounted_pose};
use crate::physics_core::layout::{MountedPullHost, MountedStepHost};

use crate::step::{aligned_frame, Host};

/// The calls of `CMountedRigidBody::Vf64` and `Vf6c`, holding the scratch base the port runs them in.
struct MountedCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
}

impl MountedPullHost for MountedCalls<'_> {
    fn solid_pull(&mut self, body: u32) -> u32 {
        // `CSolid::E43Vf64`'s port, counted as its run.
        let sp = layout::mounted_calls::PullFrame::new(self.scratch).solid_sp();
        self.host.ran_direct();
        crate::step::rigid_body::e43vf64_at(self.host, &mut self.mem, sp, body);
        0
    }

    fn gap_lane(&mut self) -> Option<u32> {
        Some(crate::step::RESIDUE)
    }

    fn world_compose(&mut self, _sp: u32, owner: u32, point: u32, out: u32) {
        crate::step::car_body::world_compose_at(self.host, &mut self.mem, owner, point, out);
    }

    fn walk(&mut self, _sp: u32, src: u32, owner: u32, out: u32) {
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let row = crate::step::entities::load_row(self.host, &mut self.mem, src);
        let done = crate::step::entities::mb560(self.host, &mut self.mem, walker, row, owner, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
    }
}

/// Runs `run` on the physics core's store and the mounted body at `this`, by its id in the entity table.
fn with_mounted<T>(host: &dyn Host, mem: &mut Mem, this: u32, run: impl FnOnce(&mut CoreView, EntityId) -> T) -> T {
    let body = host.typed().entities.id(this).expect("a mounted body is in the entity table");
    super::on_core_in(host, mem, |core| run(core, body))
}

/// `CMountedRigidBody::Vf64` (0x521740) on `this` entered at `sp`.
pub(crate) fn mounted_vf64_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp)) - 0x70;
    let mut calls = MountedCalls { mem: mem.clone(), host, scratch };
    with_mounted(host, mem, this, |core, body| layout::mounted_pull(core, &mut calls, body, scratch))
        .expect("the CDef's origin is the null sentinel");
}

impl MountedStepHost for MountedCalls<'_> {
    fn solid_position_step(&mut self, body: u32, dt: f32) -> u32 {
        let sp = layout::mounted_calls::StepFrame::new(self.scratch).solid_sp();
        crate::step::rigid_body::e43vf6c_at(self.host, &mut self.mem, sp, body, dt);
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

/// `CMountedRigidBody::Vf6c` (0x521d90) on `this` with `dt` entered at `sp`.
pub(crate) fn mounted_vf6c_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, dt: f32) {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp)) - 0xa0;
    let mut calls = MountedCalls { mem: mem.clone(), host, scratch };
    with_mounted(host, mem, this, |core, body| layout::mounted_position_step(core, &mut calls, body, dt, scratch));
}

/// `E45_M1980`'s calls, the original's: `NTweak::CBase::SetDirty`, `CCar::BodyCompose` and `E01Vec4::CopyFrom`
/// (the copy direct on the held solids, counted as its run).
struct PoseCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl<'v> mounted_pose::PoseHost<CoreView<'v>> for PoseCalls<'_> {
    /// The flag through the store: a held solid's dirty word is its typed state's.
    fn set_dirty(&mut self, store: &mut CoreView<'v>, base: u32) {
        self.host.ran_direct();
        crate::rigid_body::layout::SolidWords::set_word(store, base + crate::ntweak::DIRTY, 1);
    }

    fn body_compose(&mut self, _: &mut CoreView<'v>, owner: u32, a: u32, b: u32) {
        crate::step::car_body::body_compose_at(self.host, &mut self.mem, owner, a, b);
    }

    fn copy_from(&mut self, _: &mut CoreView<'v>, to: u32, src: u32) {
        crate::step::collision::copy_vec4(self.host, &mut self.mem, to, src);
    }
}

/// `E45_M1980` (0x521980) on `this`: the mounted body's pose from its state (`mounted_pose::pose_update`).
pub(crate) fn mounted_pose_update(host: &dyn Host, mem: &mut Mem, this: u32) {
    host.ran_direct();
    let mut calls = PoseCalls { host, mem: mem.clone() };
    with_mounted(host, mem, this, |core, body| mounted_pose::pose_update(core, &mut calls, body));
}
