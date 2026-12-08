//! The tyre: one contact patch of a wheel, from the carcass and tread through the soil to the forces and heat it
//! makes. `layout` holds the typed views of the game memory; the other modules are the physics, in physical terms.
//! Operation order follows the original, not its C++ source (rbr-recomp `notes/physics/tyre.md`, section 5).

pub mod contact_frame;
pub mod contact_patch;
pub mod end_slips;
pub mod forces;
pub mod friction_curve;
pub mod friction_limits;
pub mod grip;
pub mod heat;
pub mod heat_transfer;
pub mod hold;
pub mod inclination;
pub mod layout;
pub mod locate;
pub mod material;
pub mod model;
pub mod noise_signal;
pub mod output_block;
pub mod patch_forces;
pub mod relax;
pub mod sliding;
pub mod slip;
pub mod soil;
pub mod solve;
pub mod state;
pub mod step;
pub mod step_scale;
pub mod store;
pub mod surface;
pub mod tyres;
