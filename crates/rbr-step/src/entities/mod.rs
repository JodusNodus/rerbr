//! Bindings of the entity ports (`rbr_physics::entities`, exe 0x519530-0x522100 and 0x6009b0-0x606090 mostly): the
//! tree and pair walks, the transform fetches, the frame hooks and entity slots, the hinged body's simulation, the
//! `E90Group` build and `CollideInit`. This file holds the addresses and the binding table; the bindings are in the
//! submodules by concern.

use crate::Binding;

mod collide_init;
pub(crate) mod dispatch;
mod e90;
mod entity_slots;
mod frame;
mod hinge;
mod matrices;
mod walks;

pub(crate) use collide_init::collide_init;
use collide_init::collide_init_run;
use e90::{e90_seg_ctor_run, e90_seg_dtor_run};
pub(crate) use entity_slots::{clear_acc, exclusion_test_at, ground_box_test_at};
use entity_slots::{
    dummy_vf_cc, e43_vf_d4, entity_vf9c_run, entity_vf_cc, entity_vfa0_run, entity_vfb0_run, ground_vf_cc,
    old_frame_of_run, vf_ac,
};
use frame::{
    frame_vf04_run, frame_vf08_run, frame_vf0c_run, frame_vf10_run, frame_vf14_run, old_frame_vf04_run,
    old_frame_vf08_run, old_frame_vf0c_run, old_frame_vf10_run,
};
use hinge::{sim_e4f0_run, sim_ead0_run, sim_f350_run, sim_f950_run};
pub(crate) use hinge::{sim_efe0, sim_fd00_at, step_big_at};
use matrices::{
    compose_b_run, copy16_walk_run, copy_blocks_run, copy_blocks_three_four_run, fetch_x_run, fetch_y_run, mb560_run,
    pair_combine_run,
};
pub(crate) use matrices::{fetch_x_direct, op, transform_direct, Op};
use walks::{
    integrate_run, name_walk_run, node_of_run, pair_echo_run, route_pair_grids_run, vf20, vf48, vf58, vf5c, vf64,
};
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
pub const SIM_E4F0: u32 = 0x51e4f0;
pub const SIM_F350: u32 = 0x51f350;
pub(crate) const MAT_COLLIDE_INIT: u32 = 0x51bd30;

pub(crate) const ENTITY_VF118: u32 = 0x519ac0;

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("entities", addr, name, run)
}

pub static BINDINGS: [Binding; 48] = [
    bind(VF58, "CEntity::E43Vf58", vf58),
    bind(VF5C, "CEntity::E43Vf5C", vf5c),
    bind(0x6009b0, "CDummyObject::VfCC", dummy_vf_cc),
    bind(0x519e90, "CEntity::VfCC", entity_vf_cc),
    bind(0x519ae0, "CEntity::E43VfD4", e43_vf_d4),
    bind(VF64, "CEntity::E43Vf64", vf64),
    bind(INTEGRATE, "CEntity::E43Vf6C", integrate_run),
    bind(VF20, "CEntity::E43Vf20", vf20),
    bind(NAME_WALK, "CEntity::Vf40", name_walk_run),
    bind(MB560, "E43PairWalk::MB560", mb560_run),
    bind(PAIR_COMBINE, "E33Mat34::Combine", pair_combine_run),
    bind(PAIR_COMBINE_TWIN, "E33Mat34::CombineTwin", pair_combine_run),
    bind(PAIR_MAB10, "E43PairWalk::MAB10", pair_echo_run),
    bind(PAIR_MAB20, "E43PairWalk::MAB20", pair_echo_run),
    bind(PAIR_MAB30, "E43PairWalk::MAB30", pair_echo_run),
    bind(PAIR_MAB40, "E43PairWalk::MAB40", pair_echo_run),
    bind(NODE_OF, "E43PairWalk::MFc00", node_of_run),
    bind(0x51b410, "E43PairWalk::WB410", route_pair_grids_run),
    bind(FRAME_VF04, "CEntityFrame::Vf04", frame_vf04_run),
    bind(FRAME_VF08, "CEntityFrame::Vf08", frame_vf08_run),
    bind(FRAME_VF0C, "CEntityFrame::Vf0C", frame_vf0c_run),
    bind(FRAME_VF10, "CEntityFrame::Vf10", frame_vf10_run),
    bind(FRAME_VF14, "CEntityFrame::Vf14", frame_vf14_run),
    bind(OLD_FRAME_VF04, "CEntityOldFrame::Vf04", old_frame_vf04_run),
    bind(OLD_FRAME_VF08, "CEntityOldFrame::Vf08", old_frame_vf08_run),
    bind(OLD_FRAME_VF0C, "CEntityOldFrame::Vf0C", old_frame_vf0c_run),
    bind(OLD_FRAME_VF10, "CEntityOldFrame::Vf10", old_frame_vf10_run),
    bind(ENTITY_VF9C, "CEntity::E43Vf9C", entity_vf9c_run),
    bind(ENTITY_VFA0, "CEntity::E43VfA0", entity_vfa0_run),
    bind(ENTITY_VFB0, "CEntity::E43VfB0", entity_vfb0_run),
    bind(FETCH_X, "E33Mat34::FetchX", fetch_x_run),
    bind(FETCH_Y, "E33Mat34::FetchY", fetch_y_run),
    bind(COMPOSE_B, "E33Mat34::ComposeB", compose_b_run),
    bind(COPY_BLOCKS, "E43PairWalk::M51B460 (ours)", copy_blocks_run),
    bind(COPY_BLOCKS_THREE_FOUR, "E43PairWalk::M51B500 (ours)", copy_blocks_three_four_run),
    bind(COPY16_WALK, "E33Mat34::M51B4C0 (ours)", copy16_walk_run),
    bind(SIM_F950, "CHingedRigidBody::M51F950 (ours)", sim_f950_run),
    bind(SIM_EAD0, "CHingedRigidBody::SimEAD0", sim_ead0_run),
    bind(SIM_E4F0, "CHingedRigidBody::SimE4F0", sim_e4f0_run),
    // The mounted body's slot 0x138: the same asm as SimE4F0's.
    bind(0x521a50, "CMountedRigidBody::Vf138", sim_e4f0_run),
    bind(SIM_F350, "CHingedRigidBody::SimF350", sim_f350_run),
    bind(VF48, "CEntity::E43Vf48", vf48),
    bind(OLD_FRAME_OF, "E43PairWalk::MFc10", old_frame_of_run),
    bind(MAT_COLLIDE_INIT, "E33Mat34::CollideInit", collide_init_run),
    bind(0x51bc70, "CGround::VfCC", ground_vf_cc),
    bind(0x51a740, "CEntity::E43VfAC", vf_ac),
    bind(0x600ff0, "E90Seg::E90Seg", e90_seg_ctor_run),
    bind(0x601030, "E90Seg::~E90Seg", e90_seg_dtor_run),
];
