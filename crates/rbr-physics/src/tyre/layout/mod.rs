//! Typed views of the memory the tyre functions read and write: the scratch (`CScratch`, `this`), its
//! state (`m_state`, the pointer at `this+0x14`) and the tyre setup (`m_def`, at `this+0x10`). The offsets
//! are the original's (rbr-recomp `notes/physics/tyre.md` 2a-2c, `notes/physics/renames/tyre.csv`). The lift and lower
//! of the typed state (`typed.rs`) and the block loads and stores (`kernels.rs`) are the only code that knows them;
//! the physics works on the typed values.

mod construct;
pub mod built;
pub mod entries;
mod frame;
mod frame_inputs;
mod frame_types;
mod kernels;
mod objects;
mod scratch_ctor;
mod typed;

pub use crate::tyre::slip::ContactAxes;
pub use construct::{
    construct_def, construct_options, construct_setup, construct_state, construct_tyre_type, copy_def_from,
    copy_setup_into_def, set_setup_type, SetupCopies,
};
pub use frame::{copy_material, material_word, settle_material, Outside, Table, WORDS};
pub use frame_inputs::{
    apply_contact, apply_heat, apply_inner_air_terms, apply_relax, apply_sector, apply_slip, apply_soil, contact_axes,
    contact_input, count_relax, heat_input, hold_input, inner_air_terms, limits_input, patch_input, relax_input,
    rolling_input, sector_input, soil_input, table_at,
};
pub use frame_types::{sig, ContactFrame, Frame, Indentation, Scratch, Segment, Setup, StateWords, SOIL_DENSITY};
pub use built::{inner_air_temperature, is_built};
pub use kernels::{
    clear_eight_floats, coefficients_from_words, emit_noise, load_contact_blocks, load_def_pointer,
    load_limit_stiffnesses, load_material, load_name_object, load_segment, load_state_pointer, load_step,
    load_step_flag, noise_signal, read_table, scaled_sum, store_contact_blocks, store_friction_limits, store_material,
    store_output_block, store_patch_forces, store_segment, store_step, store_surface_friction, store_wear_table,
    word_at, StepArgs, StepOut, StepPtrs,
};
pub use objects::ScratchObj;
pub use scratch_ctor::{
    construct_scratch, create_scratch, delete_container, delete_scratch, destroy_scratch, destroy_scratch_body,
    init_scratch, reset_tweak_headers, SCRATCH_SIZE,
};
pub use typed::{frame_of, with_tyre, CarTyres, TyreDef, TyreImage, TyreView, DEF_BYTES, MATERIAL};

// The `CScratch` (`this`) words, its state (`m_state`, `this+0x14`) and its setup (`m_def`, `this+0x10`).

/// `this+0x10`: the tyre setup, `m_def` (a CDef; its words are the `DEF_*` consts).
pub const DEF: u32 = 0x10;
/// `this+0x14`: the tyre state, `m_state` (a CState; its words are the `STATE_*` consts).
pub const STATE: u32 = 0x14;
/// `this+0x170`: the contact frame, rows 0x10 bytes apart (lateral, rolling, normal).
pub const CONTACT_FRAME: u32 = 0x170;
/// `this+0x360`: the contact-plane slip speed `sqrt(s0² + s1²)`, m/s (`m_speed`).
pub const SPEED: u32 = 0x360;
/// `this+0x364`: `s0² + s1²` (`m_speedSq`).
pub const SPEED_SQ: u32 = 0x364;
/// `this+0x368`, `+0x36c`, `+0x370`: the contact point's velocity in the contact frame, lateral, longitudinal and
/// normal (`m_slipX`, `m_slipY`, `m_slipZ`).
pub const CONTACT_VELOCITY: u32 = 0x368;
/// `this+0x374`: `R·ω + s1`, the slip velocity along the rolling axis (`m_contactLongVel`).
pub const LONG_SLIP_VELOCITY: u32 = 0x374;
/// `this+0x378`: the wheel's spin rate ω, rad/s, stored as float bits (`m_spin`).
pub const SPIN: u32 = 0x378;
/// `this+0x37c`: `-(1/R)·s1 - ω`, the spin the contact's longitudinal velocity does not explain
/// (`m_slipRatioTerm`).
pub const SPIN_SLIP: u32 = 0x37C;

/// `m_state+0x4c`: the effective radius `R`, m (`m_effectiveRadius`).
pub const STATE_EFFECTIVE_RADIUS: u32 = 0x4C;
/// `m_state+0x58`: the tread coverage (`TreadCoverage`).
pub const STATE_TREAD_COVERAGE: u32 = 0x58;
/// `m_state+0x64`: the temperature of the air inside the tyre, K (the gas state at `+0x60`).
pub const STATE_INNER_AIR_TEMPERATURE: u32 = 0x64;

// The CDef words (`m_def`), named by the tweak keys of `CTyre::CDef` (rbr-recomp `notes/physics/tyre.md` 2c).
/// `m_def+0x1c`: the tweak key `DebugId`, read as the signal owner id.
pub const DEF_DEBUG_ID: u32 = 0x1C;
/// `m_def+0x3c`: the tweak key `ReferenceFriction`.
pub const DEF_REFERENCE_FRICTION: u32 = 0x3C;
/// `m_def+0x4c`: the tweak key `CarcassStiffnessLateral`.
pub const DEF_CARCASS_STIFFNESS_LATERAL: u32 = 0x4C;
/// `m_def+0x5c`: the tweak key `CarcassStiffnessTorsional`.
pub const DEF_CARCASS_STIFFNESS_TORSIONAL: u32 = 0x5C;
/// `m_def+0x7c`: the tweak key `CarcassRadius`.
pub const DEF_CARCASS_RADIUS: u32 = 0x7C;
/// `m_def+0x8c`: the tweak key `TreadDepth`.
pub const DEF_TREAD_DEPTH: u32 = 0x8C;
/// `m_def+0x9c`: the tweak key `CarcassThickness` (5 mm in NGP's tyre types).
pub const DEF_CARCASS_THICKNESS: u32 = 0x9C;
/// `m_def+0xac`: the tweak key `TreadWidth`.
pub const DEF_TREAD_WIDTH: u32 = 0xAC;
/// `m_def+0xbc`: the tweak key `TreadCoverage`.
pub const DEF_TREAD_COVERAGE: u32 = 0xBC;
/// `m_def+0xcc`: the tweak key `CarcassWidth`.
pub const DEF_CARCASS_WIDTH: u32 = 0xCC;
/// `m_def+0xec`: the tweak key `SideWallHeight`, tread surface to rim (0.09 m in NGP's tyre types).
pub const DEF_SIDEWALL_HEIGHT: u32 = 0xEC;
