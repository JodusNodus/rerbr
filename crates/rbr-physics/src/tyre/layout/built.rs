//! Whether a tyre scratch is built: the pointers the car's load writes.

use crate::mem::Mem;

use super::{DEF, STATE, STATE_INNER_AIR_TEMPERATURE};

/// `this+0x410`: the contact record (the wheel).
const RECORD: u32 = 0x410;
/// `this+0x414`: the wear table (eight floats in the damage handler).
const WEAR_TABLE: u32 = 0x414;

/// Whether the scratch at `scratch` is built: its def, state, contact
/// record and wear table pointers are non-zero, as the car's load left them.
pub fn is_built(mem: &Mem, scratch: u32) -> bool {
    [DEF, STATE, RECORD, WEAR_TABLE]
        .iter()
        .all(|at| mem.try_read(scratch + at, 4).is_some_and(|b| b != [0; 4]))
}

/// The inner air's temperature (K) of the tyre whose scratch is at `scratch`.
pub fn inner_air_temperature(mem: &Mem, scratch: u32) -> f32 {
    mem.f32(mem.u32(scratch + STATE) + STATE_INNER_AIR_TEMPERATURE)
}
