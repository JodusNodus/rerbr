//! The load's objects on game memory: the owners built and the files' root groups walked on them (`super` describes
//! the order).

mod complete_setup;
mod files;
mod instance;
mod parts;
mod statics;

pub use complete_setup::{
    construct_complete_setup, construct_setup_options, copy_car_setups, copy_setups, drive_options,
    normalized_gear_ratios, options_file, select_gear_rows, select_top_mount, set_driver_aids, setup_file, setups,
    store_gear_selection, store_seed, store_top_mounts, store_tyre_type, top_mount_index, tyre_type, tyre_type_offset,
    AxleSetup, CarSetupOptions, CompleteSetup, DriveSetup, DriveSetupOptions, EngineSetupOptions, GearRow,
    GearSelection, Range, SetupOptions, Setups, SpringSetupOptions, TyreSetupOptions, VcuSetup, VcuSetupOptions,
    WheelSetup, WheelSetupOptions, WheelSetupValues, COMPLETE_SETUP_SIZE, SEED_SIZE, SETUP_OPTIONS_SIZE,
};
pub use files::{new_physics_def, physics_file};
pub(crate) use instance::body_event_listened;
pub use instance::{new_body, new_car, new_wheel, BodyKind};
pub use parts::{CarParts, Factories, PartFactory};
pub(crate) use statics::COLLECT_CONSTANTS;
pub use statics::{
    construct_signal_manager, emit_animation_object_mesh, emit_car_meshes, enter_frame_sample, mesh_params,
    new_replay_stand_in, store_statics, CarMeshHeap, CAR_MESH_NAMES, REPLAY_STAND_IN_SIZE, REPLAY_STATE, SIGNAL_COUNT,
    SIGNAL_SIZE,
};
