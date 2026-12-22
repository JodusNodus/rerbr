//! Force-feedback models (ours; `notes/ngp.md` "Force feedback"), with no NGP state: `rbr-standalone`'s `ngp_ffb`
//! feeds NGP's car into them, the physical car feeds its own.
//! - [`tyre_ffb`]: the front tyres' torque for our physical car, and the mechanical trail traces take.
//! - [`surface_ffb`]: band-passed road texture + ISO 8608 sub-mesh synthetic grain (`--ffb-surface`).

pub mod surface_ffb;
pub mod tyre_ffb;
