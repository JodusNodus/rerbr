//! The small functions: the `CSolid` and `CEntity` slots that forward, the link lists, the material tag, the box
//! cells and edge tests, and the `E46` vector, matrix and force helpers.

use crate::mem::Mem;
use crate::physics_core::layout;
use crate::physics_core::layout::detect_calls::{self as detect, GridHost};
use crate::physics_core::layout::entity_lists::EntityListStore;
use crate::physics_core::layout::AccumHost;

use super::passenger_step::SLOT_24;
use super::{TEMPS, WALKER};
use crate::step::entities::Op;
use crate::step::rigid_body::solid_word;
use crate::step::Host;

/// `CCar::Vf5cx` (0x4e5c60): `CSolid::E43Vf5C` (`CEntity::E43Vf5C` then slot 24) on `car`.
pub(crate) fn dispatch_vf5c_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) -> u32 {
    let esp = crate::step::enter(host, sp);
    let host_frame = crate::step::car_body::Frame::new(host, esp);
    crate::step::entities::walk_at(
        &host_frame,
        mem,
        0,
        car,
        crate::step::entities::EntityWalk::Gated(crate::entities::tree::ChildCall::Force),
    );
    let slot = mem.u32(mem.u32(car) + SLOT_24);
    crate::step::wheel::call_wheel(&host_frame, car, 0, slot, car, &[]).eax
}

/// `CEntity::Vf00` (0x519950): the name pointer at +0x3c or the class-name fallback.
pub(crate) fn entity_vf00_at(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    layout::entity_name(mem, entity)
}

struct EntityVf158<'a> {
    host: &'a dyn Host,
    sp: u32,
}

impl layout::FilingHost for EntityVf158<'_> {
    fn filing(
        &mut self,
        mem: &Mem,
        object: u32,
    ) -> Result<crate::physics_core::layout::Filing, crate::rigid_body::host::HostUnavailable> {
        crate::rigid_body::layout::solid_filing_with(mem, object, |at| solid_word(self.host, mem, at))
    }
}

impl layout::RefileHost for EntityVf158<'_> {
    fn parent_refile(&mut self, target: u32, parent: u32) -> Result<u32, crate::rigid_body::host::HostUnavailable> {
        if target == 0x519aa0 {
            let mut mem = None;
            self.host.with_image(&mut |m| {
                mem = Some(m.clone());
                None
            });
            return Ok(entity_vf158_at(self.host, &mut mem.unwrap(), self.sp, parent));
        }
        Ok(self.host.call_at(self.sp, target, parent, &[]).eax)
    }
}

/// `CEntity::E43Vf158` (0x519aa0): its own WallRel filing or its parent's slot 86.
/// The list words go through the held lists (`on_core_in`).
pub(crate) fn entity_vf158_at(host: &dyn Host, mem: &mut Mem, sp: u32, entity: u32) -> u32 {
    let esp = crate::step::enter(host, sp);
    let mut calls = EntityVf158 { host, sp: esp };
    super::on_core_in(host, mem, |core| layout::refile_through_parent(core, &mut calls, entity))
        .expect("entity slot-86 filing is not CSolid")
}

/// `CPhysics::CState::RegWall` on the state with `object`, as the binding runs it: the filing's answer.
/// The object answers by its kind, through dispatch (the image's words); the push goes through the store's lists.
/// The store is the held lists in a step (`CoreView` with lists in the detach host), the image in the boot.
pub(crate) fn register_entity_at(host: &dyn Host, store: &mut impl EntityListStore, state: u32, object: u32) -> u32 {
    layout::register_entity(store, state, object, |store, asks| {
        use crate::step::entities::dispatch;
        let mem = store.mem_mut();
        let answer = match asks {
            layout::ListTest::EndStep => dispatch::end_step(host, mem, object),
            layout::ListTest::TakesPart => dispatch::takes_part(host, mem, object),
            layout::ListTest::Wall => dispatch::is_wall(host, mem, object),
        };
        answer != 0
    })
}

/// The stack bytes a binding's temporaries take, below its entry's return slot (the nested calls run 0x1000 below it).
fn temps_at(esp: u32) -> u32 {
    (esp - TEMPS) & !0xf
}

/// The virtual slot at vtable offset `offset` of the object at `obj`.
pub(super) fn vslot(mem: &Mem, obj: u32, offset: u32) -> u32 {
    mem.u32(mem.u32(obj) + offset)
}

/// The cell lookups of the box corners: `CCellGrid::LookupTwin(x, y)` on the grid.
struct Cells<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl GridHost for Cells<'_> {
    fn cell_link_at(&mut self, grid: u32, x: f32, y: f32) -> u32 {
        crate::step::collision::lookup_twin_at(self.host, &mut self.mem, grid, x, y)
    }
}

/// `E45_M40C0` (0x5240c0): the cells of the box between `a` and `b`, written to `out`.
pub(crate) fn box_cells_at(host: &dyn Host, mem: &mut Mem, a: u32, b: u32, out: u32) {
    host.ran_direct();
    let mut cells = Cells { mem: mem.clone(), host };
    detect::box_cells(mem, &mut cells, a, b, out);
}

/// The body's calls of `E46_Accum250`: the hook and the point's `S30` through its vtable, the base and the walk (on the
/// walker, the global at `WALKER`), and the accumulate `S70`.
struct Accum<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl AccumHost for Accum<'_> {
    fn hook(&mut self, body: u32) {
        let target = vslot(&self.mem, body, 0);
        if target == 0x519950 {
            entity_vf00_at(self.host, &self.mem, body);
        } else {
            self.host.call(target, body, &[]);
        }
    }

    fn base(&mut self, _body: u32) {
        // `CEntity::EmptyHook`'s port, a no-op that answers with the caller's eax (which the port ignores):
        // no call words, counted as its run.
        self.host.ran_direct();
    }

    fn point(&mut self, body: u32, out: u32) -> u32 {
        crate::step::call_or_trivial(self.host, 0, vslot(&self.mem, body, 0x30), body, &[out])
    }

    fn walk(&mut self, copy: u32, point: u32, out: u32) {
        let walker = self.mem.u32(WALKER);
        crate::step::entities::op(self.host, 0, walker, Op::Mb560 { a: copy, b: point, c: out });
    }

    fn accumulate(&mut self, body: u32, force: u32) {
        if !crate::step::rigid_body::accumulate_direct(self.host, &mut self.mem, 0x70, body, force) {
            self.host.call(vslot(&self.mem, body, 0x70), body, &[force]);
        }
    }
}

/// `CSolid::E43Vf60` (0x529250, `E46_Accum250`).
pub(crate) fn accumulate_forces_at(host: &dyn Host, mem: &mut Mem, sp: u32, solid: u32) {
    let esp = crate::step::enter(host, sp);
    let host_frame = crate::step::car_body::Frame::new(host, esp);
    let mut calls = Accum { mem: mem.clone(), host: &host_frame };
    super::on_core_in(&host_frame, mem, |core| layout::accumulate_forces(core, &mut calls, solid, temps_at(esp)))
        .expect("the physics object's gravity pointer is the original's sentinel (its read is address 0)");
}
