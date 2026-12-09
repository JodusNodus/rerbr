//! The pose step (`CSolid::VfC8`) and the integrator pass (`CSolid::E43Vf6C`).

use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::host::{CellHost, HostUnavailable};
use rbr_physics::rigid_body::integrate::{integrate, IntegrateHost, StateSignal};
use rbr_physics::rigid_body::layout::{Body, Def, ParentFrame, Vec4};
use rbr_physics::rigid_body::pose::PoseHost;
use rbr_physics::rigid_body::store::RigidStore;

use super::{with_solids, CELL_GRID, COPY16_WALK, DRIVE, SCRATCH_BELOW_ESP, WALKER};
use crate::entities::Op;
use crate::{Ctx, Decline, Host, Regs, Return};

/// The entity walk's callee entry, below the binding's entry stack pointer `esp`. `CSolid::E43Vf6C` (0x52cc30) makes its
/// frame `push ebp; mov ebp, esp; and esp, -0x10; sub esp, 0x44`, pushes `ebx`, `esi`, `edi` (0x50 below the aligned
/// frame), then pushes the step length and calls the walk at 0x52cf4e: the walk's return address slot is 0x58 below.
fn walk_sp(esp: u32) -> u32 {
    ((esp - 4) & !0xF) - 0x58
}

/// The calls the solid's pose step and integrator make outside the body, as the original makes them (`CellHost`,
/// `PoseHost`, `IntegrateHost`). The temps the original passes by pointer are in scratch memory below the call. The
/// entity walk and the sleep trip store the body on the solids' store before their call and read it back after.
struct Pose<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    scratch: u32,
    esp: u32,
}

/// `CCellGrid::LookupTwin` at `(x, y)`, then `CCar::AppendA980` with the link node at `link_at`: the cell registration
/// of the binding entered at `esp`, on the held cells while a step holds them (`collision::register_cell_direct`).
pub(super) fn register_cell_at(mem: &mut Mem, host: &dyn Host, esp: u32, link_at: u32, x: f32, y: f32) {
    let grid = mem.u32(CELL_GRID);
    if crate::collision::register_cell_direct(host, mem, (esp - 0x1000) & !0xf, grid, link_at, x, y) {
        return;
    }
    let hit = crate::collision::lookup_twin_at(host, mem, grid, x, y);
    crate::car_body::append_a980_at(host, mem, hit, link_at);
}

impl CellHost for Pose<'_> {
    fn register_cell(&mut self, link: u32, x: f32, y: f32) -> Result<(), HostUnavailable> {
        register_cell_at(&mut self.mem, self.host, self.esp, self.this + link, x, y);
        Ok(())
    }
}

impl PoseHost for Pose<'_> {
    fn to_parent_frame(&mut self, local: Vec4) -> Vec4 {
        let parent = self.mem.u32(self.this + 0x44);
        let (local_at, out_at) = (self.scratch + 0x38, self.scratch + 0x20);
        local.store(&mut self.mem, local_at);
        let s30 = self.mem.u32(self.mem.u32(parent) + 4 * 12);
        let walker = self.mem.u32(WALKER);
        let args = [local_at, walker, out_at];
        match crate::trivial(self.host, s30, parent) {
            // ComposeA pops the three words the getter's call leaves: it is passed them.
            Some(node) => {
                crate::entities::op(self.host, 0, node, Op::ComposeA { src: local_at, o2: walker, out: out_at });
            }
            None => {
                let node = self.host.call(s30, parent, &args).eax;
                self.host.call(COPY16_WALK, node, &[]);
            }
        }
        Vec4::load(&self.mem, out_at)
    }

    fn drive_line_sample(&mut self, at: Vec4, value: f32) -> f32 {
        self.host.ran_direct();
        let drive = self.mem.u32(DRIVE);
        rbr_physics::stage::layout::on_stage(&self.host.typed(), &self.mem, |line| {
            rbr_physics::engine_driveline::layout::line_search::position_of(line, drive, [at.x, at.y, at.z], value)
        })
    }
}

impl IntegrateHost for Pose<'_> {
    fn entity_walk(&mut self, body: &Body, dt: f32) -> Body {
        let this = self.this;
        with_solids(self.host, &mut self.mem, |s| s.store_body(this, body));
        crate::entities::walk_at(
            self.host,
            &self.mem,
            walk_sp(self.esp),
            this,
            crate::entities::EntityWalk::Integrate(dt.to_bits()),
        );
        with_solids(self.host, &mut self.mem, |s| s.body(this))
    }

    fn sleep_trip(&mut self, body: &Body) -> Result<Body, HostUnavailable> {
        let this = self.this;
        with_solids(self.host, &mut self.mem, |s| s.store_body(this, body));
        let slot37 = self.mem.u32(self.mem.u32(this) + 4 * 37);
        self.host.call(slot37, this, &[]);
        Ok(with_solids(self.host, &mut self.mem, |s| s.body(this)))
    }

    fn emit_state(&mut self, _state: &StateSignal) -> Result<(), HostUnavailable> {
        // The body-state signal has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
        Ok(())
    }
}

/// thiscall `(dt)`: the integrator pass (`CSolid::E43Vf6C`). The calls outside the body go through the original; the body
/// is stored after the pass.
pub(super) fn e43vf6c(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    e43vf6c_body(ctx.host, &mut ctx.mem, r.esp, r.ecx, f32::from_bits(r.stack[0]));
    Ok(Return::void(0, 4))
}

/// `CSolid::E43Vf6C` (0x52cc30) on `this` with `dt` entered at `sp`.
pub(crate) fn e43vf6c_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, dt: f32) {
    let esp = crate::enter(host, sp);
    let frame = crate::car_body::Frame::new(host, esp);
    e43vf6c_body(&frame, mem, esp, this, dt);
}

fn e43vf6c_body(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32, dt: f32) {
    let def = Def::load(mem, mem.u32(this + 0x34));
    let mut body = with_solids(host, mem, |s| s.body(this));
    let parent = (body.parent != 0).then(|| ParentFrame::load(mem, body.parent));
    let mut calls = Pose { mem: mem.clone(), host, this, scratch: esp - SCRATCH_BELOW_ESP, esp };
    integrate(&mut body, &def, dt, parent, &mut calls).expect("an original callee is unavailable");
    with_solids(host, mem, |s| s.store_body(this, &body));
}
