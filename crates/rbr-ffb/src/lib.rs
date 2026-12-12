//! Force-feedback models (ours, experimental; `notes/ngp.md` "Force feedback"):
//! - [`steer_parts`]: a steered wheel's add to NGP's steering torque sum split by the force or moment that makes it.
//! - [`tyre_ffb`]: front-tyre aligning moment + geometry-derived mechanical trail (`--ffb-tyres`; fixed for the physical car).
//! - [`surface_ffb`]: band-passed road texture + ISO 8608 sub-mesh synthetic grain (`--ffb-surface`).

pub mod steer_parts;
pub mod surface_ffb;
pub mod tyre_ffb;
