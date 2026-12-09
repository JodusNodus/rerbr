//! Bindings of the collision ports (`rbr_physics::collision`, exe 0x4e0000-0x4fe000), with the original's
//! ABIs.

use rbr_physics::collision::layout::{CollisionImage, CollisionView};
use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::contact::Contact;

use crate::{Binding, Host};

mod bodies;
mod brake_wall;
pub(crate) use brake_wall::{wall_box_test_at, wall_contact_at};
mod contacts;
mod edge;
mod queries;
mod solver;
mod vectors;

pub(crate) use bodies::{
    body_box_direct, body_vf_cc_direct, box_cells_direct, cell_word, lookup_twin_at, move_to_cell_at, on_cell_links,
    register_cell_direct, BodyCallees, VfCcCorners,
};
use bodies::{body_vf40, body_vf_cc, state_unka44};
pub(crate) use bodies::{notify_filtered_at, reset_state_at, unlink_at};
pub(crate) use brake_wall::raycast_entry_at;
use brake_wall::wall_vf_cc;
pub(crate) use contacts::{body_box_test_at, body_d0_at, body_d8_at, body_dc_at, body_edge_test_at};
pub(crate) use edge::edge_edge_at;
use queries::system_vf00;
pub(crate) use queries::{
    collect_at, copy_grid_at, face_query_at, mesh_ray_query_in, ray_clear_at, ray_seeds_at, sample_a_at, sample_b_at,
    segment_sweep_in, segment_test_at, sync_grid_at,
};
pub(crate) use solver::{
    alloc_event_at, apply_impulse_at, clear_contact_rows_at, contact_rows_at, correct_penetrations_at, init_full_at,
    query_bodies_at, refresh_events_at, relative_velocity_at, solve_due_events_at, solve_event_at,
};
use solver::{drain_events, solver_add_event};
pub(crate) use vectors::{copy_vec4, length};

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("collision", addr, name, run)
}

pub static BINDINGS: [Binding; 7] = [
    bind(0x4fe810, "CCollisionSystem::Vf00", system_vf00),
    bind(0x4e1120, "CBody::Vf40", body_vf40),
    bind(0x4e1230, "CBody::VfCC", body_vf_cc),
    bind(0x4fc0b0, "CCollisionSolver::Vf08", drain_events),
    bind(0x4e33e0, "CBody::CState::Unk44", state_unka44),
    bind(0x4e42f0, "E34WallVf::VfCC", wall_vf_cc),
    bind(0x4fc9a0, "CCollisionSolver::Vf04", solver_add_event),
];

/// Runs `run` on the collision store: the solver's rows and the car's grids' bytes in the typed storage the host holds
/// over a step ([`Host::typed`]), and the bodies' words in the car's solids when it holds them; else (per call) the
/// image's.
pub(crate) fn on_collision<T>(host: &dyn Host, mem: &mut Mem, run: impl FnOnce(&mut CollisionView) -> T) -> T {
    let typed = host.typed();
    run(&mut typed.car.collision.view(mem).with_solids(Some(&typed.solids)))
}

/// [`on_collision`] for a call on the grid at `grid` (and `src`), whose held words are only a car grid's: the image's
/// store for any other grid, without the host's lookup (the grid calls are among the step's most frequent).
fn on_grids<T>(host: &dyn Host, mem: &mut Mem, grids: &[u32], run: impl FnOnce(&mut CollisionView) -> T) -> T {
    if grids.iter().any(|&g| CollisionImage::is_car_grid(g)) {
        on_collision(host, mem, run)
    } else {
        run(&mut CollisionView::image(mem))
    }
}

/// `host.call_at(sp, target, this, args)` of a binding on the cell grid or a collision grid (`E45_M40C0`, `E45_M46A0`,
/// `M_D760X`, `CColGrid::SyncGrid`, `E37GridOps::M6610`, `CLink::Unlink`, `CBodyLink::NotifyFiltered`) from a caller on held state: run in place
/// while the runner holds the state ([`Host::call_in_place`]: the cell table and the grids' hit bytes are the held
/// ones through their views, the rest is the image's either way, and none of the call's words is read after it:
/// residue audit, notes/physics.md "Store seam"), else the host call.
pub(crate) fn call_grid(host: &dyn Host, sp: u32, target: u32, this: u32, args: &[u32]) -> crate::Called {
    host.call_in_place(sp, target, this, args).unwrap_or_else(|| host.call_at(sp, target, this, args))
}

/// The contact record at `at` as a step leaves it at this point: a held solver row's, else the image's. For the
/// rigid body's contact (`CSolid::BigA`), which reads the solver's rows.
pub(crate) fn read_contact(host: &dyn Host, mem: &Mem, at: u32) -> Contact {
    (host.typed().car.collision.contact(mem, at))
        .unwrap_or_else(|| rbr_physics::rigid_body::layout::load_contact(mem, at))
}

/// The count of the body's contact list (`None` without one), as a step leaves it at this point: a held solver row's,
/// else the image's; the list word is the solid's (`rigid_body::solid_word`). For the rigid body's vote.
pub(crate) fn contact_count(host: &dyn Host, mem: &Mem, body: u32) -> Option<u32> {
    let list = crate::rigid_body::solid_word(host, mem, body + rbr_physics::rigid_body::layout::CONTACT_LIST);
    (list != 0).then(|| host.typed().car.collision.row_count(mem, list).unwrap_or_else(|| mem.u32(list + 4)))
}

/// Clears the body word of the contact rows at `rows` (the car's respawn): a held solver row's, else on the image.
pub(crate) fn clear_row_body(host: &dyn Host, mem: &mut Mem, rows: u32) {
    if !host.typed().car.collision.clear_row_body(mem, rows) {
        mem.set_u32(rows, 0);
    }
}

const SAMPLE_TABLE: u32 = 0x16592b8;

pub(crate) const BODY_GRID: u32 = 0x4e11f0;

/// The original callees that E36Collect calls, run through the host. The virtual slots are thiscall on their owner, the
/// E45 query is cdecl, and CFloat3::Length returns its result in st0.
struct Callees<'a>(&'a dyn Host);
