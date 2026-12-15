//! Bindings of the collision ports (`crate::collision`, exe 0x4e0000-0x4fe000), with the original's
//! ABIs.

use crate::collision::layout::{CollisionImage, CollisionView};
use crate::mem::Mem;
use crate::rigid_body::contact::Contact;
use crate::store::Raw;

use crate::step::Host;

mod bodies;
mod brake_wall;
pub(crate) use brake_wall::{wall_contact_at, wall_ends_test_at};
mod contacts;
mod edge;
mod queries;
mod solver;
mod vectors;

pub(crate) use bodies::{
    body_box_direct, body_vf40_at, body_vf_cc_direct, box_cells_direct, cell_word, lookup_twin_at, move_to_cell_at,
    notify_filtered_at, on_cell_links, register_cell_direct, reset_state_at, unlink_at, BodyCallees, VfCcCorners,
};
pub(crate) use brake_wall::{raycast_entry_at, wall_overlaps_at};
pub(crate) use contacts::{body_box_test_at, body_d0_at, body_d8_at, body_dc_at, body_edge_test_at};
pub(crate) use edge::{edge_edge_at, store_edge_hit};
pub(crate) use queries::{
    collect_at, copy_grid_at, copy_grid_value_at, face_hit_at, mesh_ray_hit_in, mesh_ray_query_in, ray_clear_at,
    ray_seeds_at, segment_sweep_in, segment_test_at, sync_grid_at, system_vf00_at,
};
pub(crate) use solver::{
    alloc_event_at, apply_impulse_at, clear_contact_rows_at, contact_rows_at, correct_penetrations_at, drain_events_at,
    init_full_values, query_bodies_at, refresh_events_at, relative_velocity_at, solve_due_events_at, solve_event_at,
};
pub(crate) use vectors::copy_vec4;

/// Dispatch a collision vtable call directly when `target` is one of `CBody` / `CCollisionSystem`'s methods.
pub(crate) fn dispatch(host: &dyn Host, mem: &mut Mem, _sp: u32, target: u32, this: u32, args: &[u32]) -> Option<u32> {
    match target {
        0x4fe810 => Some(system_vf00_at(host, mem, this, args[0], args[1], args[2])),
        0x4e1120 => Some(body_vf40_at(host, mem, this)),
        0x4e33e0 => Some(reset_state_at(host, mem, this)),
        _ => None,
    }
}

/// Runs `run` on the collision store: the solver's rows and the car's grids' bytes in the typed storage the host holds
/// over a step ([`Host::typed`]), and the bodies' words in the car's solids when it holds them; else (per call) the
/// image's.
pub(crate) fn on_collision<T>(host: &dyn Host, mem: &mut Mem, run: impl FnOnce(&mut CollisionView) -> T) -> T {
    let typed = host.typed();
    run(&mut typed
        .car
        .collision
        .view(mem)
        .with_entities(Some(&typed.entities))
        .with_defs(Some(&typed.defs.blocks))
        .with_stage_blocks(Some(&typed.stage_blocks)))
}

/// The word at `grid + at` as the collision store reads it: a bank grid's from its held block, a car grid's and any
/// other's from the image.
pub(crate) fn grid_word_at(host: &dyn Host, mem: &Mem, grid: u32, at: u32) -> u32 {
    on_grids(host, &mut mem.clone(), &[grid], |s| s.u32(grid + at))
}

/// The byte at `grid + at`, as [`grid_word_at`].
pub(crate) fn grid_byte_at(host: &dyn Host, mem: &Mem, grid: u32, at: u32) -> u8 {
    on_grids(host, &mut mem.clone(), &[grid], |s| s.u8(grid + at))
}

/// The grid of the body `body` (its `+0x64` word), as the entity table holds it: a call's `Vf118` without its count.
pub(crate) fn body_grid_of(host: &dyn Host, mem: &Mem, body: u32) -> u32 {
    host.typed().entities.grid_at(body).unwrap_or_else(|| crate::collision::layout::Body::new(body).grid(mem))
}

/// [`on_collision`] for a call on the grid at `grid` (and `src`), whose held words are only a car grid's: the image's
/// store for any other grid, without the host's lookup (the grid calls are among the step's most frequent).
pub(crate) fn on_grids<T>(
    host: &dyn Host,
    mem: &mut Mem,
    grids: &[u32],
    run: impl FnOnce(&mut CollisionView) -> T,
) -> T {
    if grids.iter().any(|&g| CollisionImage::is_car_grid(g)) {
        on_collision(host, mem, run)
    } else {
        let typed = host.typed();
        run(&mut CollisionView::image(mem)
            .with_defs(Some(&typed.defs.blocks))
            .with_stage_blocks(Some(&typed.stage_blocks))
            .with_bank_hits(Some(&typed.car.collision.typed)))
    }
}

/// The contact record at `at` as a step leaves it at this point: a held solver row's, else the image's. For the
/// rigid body's contact (`CSolid::BigA`), which reads the solver's rows.
pub(crate) fn read_contact(host: &dyn Host, mem: &Mem, at: u32) -> Contact {
    (host.typed().car.collision.contact(mem, at)).unwrap_or_else(|| crate::rigid_body::layout::load_contact(mem, at))
}

/// The count of the body's contact list (`None` without one), as a step leaves it at this point: a held solver row's,
/// else the image's; the list word is the solid's (`rigid_body::solid_word`). For the rigid body's vote.
pub(crate) fn contact_count(host: &dyn Host, mem: &Mem, body: u32) -> Option<u32> {
    let list = crate::step::rigid_body::solid_word(host, mem, body + crate::rigid_body::layout::CONTACT_LIST);
    (list != 0).then(|| host.typed().car.collision.row_count(list).unwrap_or_else(|| mem.u32(list + 4)))
}

/// Clears the body word of the contact rows at `rows` (the car's respawn): a held solver row's, else on the image.
pub(crate) fn clear_row_body(host: &dyn Host, mem: &mut Mem, rows: u32) {
    if !host.typed().car.collision.clear_row_body(rows) {
        mem.set_u32(rows, 0);
    }
}

/// The original callees that E36Collect calls, run through the host. The virtual slots are thiscall on their owner, the
/// E45 query is cdecl, and CFloat3::Length returns its result in st0.
struct Callees<'a>(&'a dyn Host);
