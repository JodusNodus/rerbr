//! The game memory the physics core reads and writes, and its calls into the original's code: the typed views of the
//! vectors, matrices and row arrays, the object images and constructors, the detector and contact walks and their
//! hosts. The modules outside `layout` never touch memory; this directory is the only edge.

pub mod collide_work;
pub mod construct;
pub mod entity_lists;
pub mod material;
pub mod mem_store;
pub mod mounted;
pub mod mounted_body;
pub mod mounted_ctor;
pub use rbr_world::store::defs::MountedDef;
pub mod mounted_pose;
pub mod setup;

pub mod awake;

pub mod contact_walk;
pub mod detect_calls;
pub mod detector_hosts;
pub mod passenger_ctor;
pub mod physics_object;
pub mod signal_emit;

mod detector_calls;
mod globals;
mod lists;
pub mod mounted_calls;
mod notify;
mod passenger_step;
mod physics_ctor;
pub mod prof_calls;
mod step_forward;
pub mod typed;
mod vectors;

pub use awake::{awake_bodies, awake_bodies_held, AwakeBody, INTERACTIVE_HANDLE_BASE};
pub use collide_work::{advance_contact_bodies, advance_contact_bodies_remainder, collide_window};
pub use detector_calls::{
    body_pair_detect, detector_frame, giant_penetration_detect, kernel_collect, l1_collision_detect,
    l1_penetration_detect, l2_collision_detect, l2_penetration_detect, penetration_check, run_collision_detectors,
    KernelArgs, KernelHit, GIANT_LOCALS, KERNEL_LOCALS, L1COLL_LOCALS, L1PEN_LOCALS, L2COLL_LOCALS, L2PEN_LOCALS,
};
pub use entity_lists::EntityListStore;
pub(crate) use globals::SIGNAL_MANAGER;
pub use globals::{
    cell_grid, def_debug_flags, def_flags, entity_list, physics, physics_global, set_cell_grid, signal_manager,
    state_of, wall_manager, PhysicsDef, CELL_GRID_GLOBAL, PHYSICS_GLOBAL, PHYSICS_TAIL, TELEMETRY_GLOBAL,
    WALL_MANAGER_GLOBAL,
};
pub use lists::{
    list_head, mounted_state, push_item, register_entity, set_word, signal_overflow, signal_slot, unlink_item,
    vtable_target, word, ListTest,
};
pub use mounted_calls::{mounted_position_step, mounted_pull, MountedPullHost, MountedStepHost};
pub use notify::{
    create_entity, entity_name, notify_placement, refile_entity, refile_through_parent, Filer, Filing, FilingHost,
    NotifyHost, RefileHost,
};
pub use passenger_step::{passenger_pull, passenger_step};
pub use physics_ctor::{
    byte, clear_scratch_block, construct_material_manager, def_global, set_def_global, set_physics_global,
    set_physics_hook, set_physics_pointers, set_physics_tail, set_scratch_vtable, store_material, store_physics_def,
    store_physics_front, store_solver_def, store_state, Ported, CONN_AT,
};
pub use prof_calls::{prof_enter, store_frequency};
pub use signal_emit::{emit, SignalHost};
pub use step_forward::{step_forward, StepStack, INIT_PASS_SLOT, POST_CONTACT_SLOT, SOLVER_POST_SLOT};
pub use typed::{Core, CoreFields, CoreState, CoreView};
pub use vectors::{accumulate_forces, end_step_word, takes_part_word, AccumHost};
