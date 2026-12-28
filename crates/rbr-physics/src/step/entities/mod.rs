//! Entity port dispatch (`crate::entities`, exe 0x519530-0x522100 and 0x6009b0-0x606090 mostly): the
//! tree and pair walks, the transform fetches, the frame hooks and entity slots, the hinged body's simulation, the
//! `E90Group` build and `CollideInit`.

use crate::step::Host;

mod collide_init;
pub(crate) mod dispatch;
mod e90;
mod entity_slots;
mod hinge;
mod matrices;
mod walks;

pub(crate) use collide_init::collide_init;
pub(crate) use entity_slots::{
    body_pair_response_at, clear_acc, dummy_overlaps_at, exclusion_test_at, ground_box_test_at,
};
pub(crate) use hinge::{sim_e4f0_at, sim_efe0, sim_f350_at, sim_fd00_at, step_big_at};
pub(crate) use matrices::{
    compose_a, compose_b, copy_blocks, fetch_grid, fetch_x_direct, load_row, mb560, store_row, ROWS_BUF,
};
pub(crate) use walks::{walk_at, EntityWalk, Functor};

pub const NODE_OF: u32 = 0x519c00;
pub const OLD_FRAME_OF: u32 = 0x519c10;

/// The kind of the entity at `entity`: its table entry's, lifted once. The vtable word on the image is read only
/// for an address that is not an entry (an object the table does not hold).
pub(crate) fn kind_at(host: &dyn Host, mem: &crate::mem::Mem, entity: u32) -> crate::entities::layout::Kind {
    host.typed().entities.kind_at(entity).unwrap_or_else(|| crate::entities::layout::kind_of(mem, entity))
}
