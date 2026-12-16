//! The small functions: the `CSolid` and `CEntity` slots that forward, the link lists, the material tag, the box
//! cells and edge tests, and the `E46` vector, matrix and force helpers.

use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::detect::Xy;
use crate::physics_core::layout;
use crate::physics_core::layout::detect_calls::{self as detect, GridHost};
use crate::physics_core::layout::entity_lists::EntityListStore;
use crate::physics_core::layout::AccumHost;

use super::TEMPS;
use crate::step::entities::dispatch;
use crate::step::rigid_body::solid_word;
use crate::step::Host;

/// `CCar::Vf5cx` (0x4e5c60): `CSolid::E43Vf5C` (`CEntity::E43Vf5C` then slot 24) on `car`.
pub(crate) fn dispatch_vf5c_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) -> u32 {
    host.ran_direct();
    let _ = sp;
    crate::step::entities::walk_at(
        host,
        mem,
        0,
        car,
        crate::step::entities::EntityWalk::Gated(crate::entities::tree::ChildCall::Force),
    );
    accumulate_forces_at(host, mem, 0, car);
    0
}

/// `CEntity::Vf00` (0x519950): the name pointer at +0x3c or the class-name fallback.
pub(crate) fn entity_vf00_at(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    layout::entity_name(mem, entity)
}

struct EntityVf158<'a> {
    host: &'a dyn Host,
    mem: Mem,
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
    fn parent_refile(&mut self, parent: u32) -> Result<u32, crate::rigid_body::host::HostUnavailable> {
        Ok(dispatch::refile(self.host, &mut self.mem, self.sp, parent))
    }
}

/// `CEntity::E43Vf158` (0x519aa0): its own WallRel filing or its parent's slot 86.
/// The list words go through the held lists (`on_core_in`).
pub(crate) fn entity_vf158_at(host: &dyn Host, mem: &mut Mem, sp: u32, entity: u32) -> u32 {
    host.ran_direct();
    let mut calls = EntityVf158 { host, mem: mem.clone(), sp: host.call_esp(sp) };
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
    crate::exe_view::slot(mem.u32(obj), offset)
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

/// `E45_M40C0` (0x5240c0) on the corners as values: the four cells of the box between `a` and `b`, through the
/// lookups (no call words; the corners and cells the original stages are read by nothing else).
pub(crate) fn box_cells_of_at(host: &dyn Host, mem: &mut Mem, a: Xy, b: Xy) -> [u32; 4] {
    host.ran_direct();
    let mut cells = Cells { mem: mem.clone(), host };
    detect::box_cells_of(mem, &host.typed().defs.blocks, &mut cells, a, b)
}

/// `E45_M40C0` (0x5240c0): the cells of the box between `a` and `b`, written to `out`.
pub(crate) fn box_cells_at(host: &dyn Host, mem: &mut Mem, a: u32, b: u32, out: u32) {
    host.ran_direct();
    let mut cells = Cells { mem: mem.clone(), host };
    detect::box_cells(mem, &host.typed().defs.blocks, &mut cells, a, b, out);
}

/// The body's calls of `E46_Accum250`: the hook and the point's `S30` through its vtable, the base and the walk (on the
/// walker, the identity-node global), and the accumulate `S70`.
struct Accum<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl AccumHost for Accum<'_> {
    fn hook(&mut self, body: u32) {
        dispatch::name(self.host, &self.mem, body);
    }

    fn base(&mut self, _body: u32) {
        // `CEntity::EmptyHook`'s port, a no-op that answers with the caller's eax (which the port ignores):
        // no call words, counted as its run.
        self.host.ran_direct();
    }

    fn point(&mut self, body: u32, _out: u32) -> u32 {
        dispatch::frame_of(self.host, &self.mem, body)
    }

    fn walk(&mut self, copy: Vec4, point: u32, out: u32) -> Vec4 {
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        crate::step::entities::mb560(self.host, &mut self.mem, walker, copy, point, out)
    }

    fn accumulate(&mut self, body: u32, force: Vec4) {
        dispatch::apply_force(self.host, &mut self.mem, body, force);
    }
}

/// `CSolid::E43Vf60` (0x529250, `E46_Accum250`).
pub(crate) fn accumulate_forces_at(host: &dyn Host, mem: &mut Mem, sp: u32, solid: u32) {
    host.ran_direct();
    let esp = host.call_esp(sp);
    let mut calls = Accum { mem: mem.clone(), host };
    super::on_core_in(host, mem, |core| layout::accumulate_forces(core, &mut calls, solid, temps_at(esp)))
        .expect("the physics object's gravity pointer is the original's sentinel (its read is address 0)");
}
