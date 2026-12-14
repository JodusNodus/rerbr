//! Entity port dispatch (`crate::entities`, exe 0x519530-0x522100 and 0x6009b0-0x606090 mostly): the
//! tree and pair walks, the transform fetches, the frame hooks and entity slots, the hinged body's simulation, the
//! `E90Group` build and `CollideInit`.

use crate::entities::frame::Hook;
use crate::entities::layout;
use crate::entities::tree::ChildCall;
use crate::mem::Mem;

use crate::step::Host;

mod collide_init;
pub(crate) mod dispatch;
mod e90;
mod entity_slots;
mod frame;
mod hinge;
mod matrices;
mod walks;

pub(crate) use collide_init::collide_init;
pub(crate) use entity_slots::{
    body_pair_response_at, clear_acc, dummy_overlaps_at, exclusion_test_at, ground_box_test_at,
};
use frame::{frame_hook_direct, old_frame_hook_direct};
pub(crate) use hinge::{sim_e4f0_at, sim_efe0, sim_f350_at, sim_fd00_at, step_big_at};
use hinge::{sim_ead0_at, sim_f950_at};
pub(crate) use matrices::{
    compose_a, compose_b, copy_blocks, fetch_x, fetch_x_direct, fetch_y, load_row, load_rows, mb560, op,
    store_row, store_rows, transform_direct, Op, ROWS_BUF,
};
use walks::route_pair_grids_at;
pub(crate) use walks::{walk_at, EntityWalk};

pub const VF48: u32 = 0x51a440;
pub const VF58: u32 = 0x51a250;
pub const VF5C: u32 = 0x51a290;
pub const VF64: u32 = 0x51a2c0;
pub const INTEGRATE: u32 = 0x51a330;
pub const VF20: u32 = 0x51a3a0;
pub const NAME_WALK: u32 = 0x51a4b0;
pub const MB560: u32 = 0x51b560;
pub const PAIR_COMBINE: u32 = 0x51ab90;
pub const PAIR_COMBINE_TWIN: u32 = 0x51ab70;
pub const PAIR_MAB10: u32 = 0x51ab10;
pub const PAIR_MAB20: u32 = 0x51ab20;
pub const PAIR_MAB30: u32 = 0x51ab30;
pub const PAIR_MAB40: u32 = 0x51ab40;
pub const NODE_OF: u32 = 0x519c00;
pub const OLD_FRAME_OF: u32 = 0x519c10;
/// `CPlainUnaryFunction::Vf04x`, the functor call the pre-order walk runs itself.
const FUNCTOR_VF04X: u32 = 0x51a120;
pub const MUL4: u32 = 0x51c8c0;
pub const FRAME_VF04: u32 = 0x519530;
pub const FRAME_VF08: u32 = 0x519560;
pub const FRAME_VF0C: u32 = 0x519590;
pub const FRAME_VF10: u32 = 0x5195c0;
pub const FRAME_VF14: u32 = 0x5195f0;
pub const OLD_FRAME_VF04: u32 = 0x5196d0;
pub const OLD_FRAME_VF08: u32 = 0x519720;
pub const OLD_FRAME_VF0C: u32 = 0x519770;
pub const OLD_FRAME_VF10: u32 = 0x5197c0;
pub const ENTITY_VF9C: u32 = 0x51a700;
pub const ENTITY_VFA0: u32 = 0x51a710;
pub const ENTITY_VFB0: u32 = 0x51a750;
pub const COPY_BLOCKS: u32 = 0x51b460;
pub const COPY_BLOCKS_THREE_FOUR: u32 = 0x51b500;
pub const COPY16_WALK: u32 = 0x51b4c0;
pub const FETCH_X: u32 = 0x51b6c0;
pub const FETCH_Y: u32 = 0x51b780;
pub const COMPOSE_B: u32 = 0x51b600;
const GRID_WALK: u32 = 0x51b410;
pub const SIM_F950: u32 = 0x51f950;
pub const SIM_CF10: u32 = 0x51cf10;
pub const SIM_EAD0: u32 = 0x51ead0;
pub(crate) const ENTITY_VF118: u32 = 0x519ac0;

/// Dispatch an entity (`CEntity`, `CEntityFrame`, `E43PairWalk`, `E33Mat34`, `CHingedRigidBody`) vtable call
/// directly when `target` is one of its methods.
pub(crate) fn dispatch_entity(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    target: u32,
    this: u32,
    args: &[u32],
) -> Option<u32> {
    match target {
        VF58 => Some(walk_at(host, mem, sp, this, EntityWalk::Gated(ChildCall::CarHook(args[0])))),
        VF48 => Some(walk_at(host, mem, sp, this, EntityWalk::Gated(ChildCall::Init))),
        VF5C => Some(walk_at(host, mem, sp, this, EntityWalk::Gated(ChildCall::Force))),
        VF64 => Some(walk_at(host, mem, sp, this, EntityWalk::Gated(ChildCall::Torque))),
        VF20 => Some(walk_at(host, mem, sp, this, EntityWalk::Gated(ChildCall::Substep(args[0])))),
        INTEGRATE => Some(walk_at(host, mem, sp, this, EntityWalk::Integrate(args[0]))),
        NAME_WALK => Some(walk_at(host, mem, sp, this, EntityWalk::Name)),
        // The matrix ops dispatch on values: the row(s) load at the boundary, the result stores back at the
        // destination address, eax that address (`this` for the pair store).
        MB560 => {
            let row = load_row(host, mem, args[0]);
            let done = mb560(host, mem, this, row, args[1], args[2]);
            store_row(host, mem, args[2], done);
            Some(args[2])
        }
        COPY16_WALK => {
            let row = load_row(host, mem, args[0]);
            let done = compose_a(host, mem, this, row, args[1], args[2]);
            store_row(host, mem, args[2], done);
            Some(args[2])
        }
        COMPOSE_B => {
            let row = load_row(host, mem, args[0]);
            let done = compose_b(host, mem, this, row, args[1], args[2]);
            store_row(host, mem, args[2], done);
            Some(args[2])
        }
        FETCH_X => {
            let done = fetch_x(host, mem, this, args[1], args[0]);
            store_row(host, mem, args[0], done);
            Some(args[0])
        }
        FETCH_Y => {
            use crate::rigid_body::layout::Vec4;
            let (mut first, mut second) =
                ([Vec4::default(); matrices::GRID_BOXES], [Vec4::default(); matrices::GRID_BOXES]);
            let count = fetch_y(host, mem, this, args[0], args[1], &mut first, &mut second);
            store_rows(host, mem, args[0] + layout::GRID_FIRST_BOXES, &first[..count]);
            store_rows(host, mem, args[0] + layout::GRID_SECOND_BOXES, &second[..count]);
            Some(args[0])
        }
        PAIR_COMBINE | PAIR_COMBINE_TWIN => {
            use crate::entities::store::EntityStore;
            Some(mem.store_pair(this, args[0], args[1]))
        }
        COPY_BLOCKS | COPY_BLOCKS_THREE_FOUR => {
            use crate::rigid_body::layout::Vec4;
            let three_four = target == COPY_BLOCKS_THREE_FOUR;
            let n = args[3] as usize;
            assert!(n <= ROWS_BUF, "CopyBlocks dispatch rows {n} exceed {ROWS_BUF}");
            let (mut rows, mut out) = ([Vec4::default(); ROWS_BUF], [Vec4::default(); ROWS_BUF]);
            load_rows(host, mem, args[0], &mut rows[..n]);
            copy_blocks(host, mem, this, &rows[..n], args[1], three_four, args[2], &mut out[..n]);
            store_rows(host, mem, args[2], &out[..n]);
            Some(args[2])
        }
        GRID_WALK => Some(route_pair_grids_at(host, mem, sp, this, args[0], args[1], args[2])),
        PAIR_MAB10 | PAIR_MAB20 | PAIR_MAB30 | PAIR_MAB40 => {
            host.ran_direct();
            Some(crate::entities::walk::return_first(this, args[0], args[1]))
        }
        NODE_OF => {
            host.ran_direct();
            Some(layout::node_of(this))
        }
        OLD_FRAME_OF => {
            host.ran_direct();
            Some(layout::old_frame_of(this))
        }
        FRAME_VF04 => Some(frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::One)),
        FRAME_VF08 => Some(frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Two)),
        FRAME_VF0C => Some(frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Three)),
        FRAME_VF10 => Some(frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Four)),
        FRAME_VF14 => Some(frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Five)),
        OLD_FRAME_VF04 => Some(old_frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::One)),
        OLD_FRAME_VF08 => Some(old_frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Two)),
        OLD_FRAME_VF0C => Some(old_frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Three)),
        OLD_FRAME_VF10 => Some(old_frame_hook_direct(host, mem, sp, this, args[0], args[1], Hook::Four)),
        ENTITY_VF9C | ENTITY_VFA0 | ENTITY_VFB0 => {
            host.ran_direct();
            Some(crate::entities::frame::entity_result(this, args[0], args[1]))
        }
        0x51a740 => {
            host.ran_direct();
            Some(args[0])
        }
        SIM_F950 => Some(sim_f950_at(host, mem, sp, this, f32::from_bits(args[0]))),
        SIM_EAD0 => Some(sim_ead0_at(host, mem, sp, this)),
        _ => None,
    }
}
