//! The car's damage as the service park carries it ([`Carried`]) and the damage handler's zones. What the HUD, the picture
//! and the sound read of a car's damage as it drives is [`crate::car::CarState`]'s.
//!
//! The window cracks come from the step's `CSigCarDamage` emits (PEV1, [`crate::particles::CarDamage`]), not from the
//! handler's record, which its functors rewrite without emitting.

use crate::live::{Fields, Record};

/// The zones a car's body dents by ([`crate::car::CarState::dents`]).
pub const ZONES: usize = 64;
/// `CCar` +0x9f4: the damage handler pointer.
pub const CAR_DAMAGE_HANDLER: u32 = 0x9f4;
/// Handler offset: the zone values.
pub const HANDLER_ZONES: u32 = 0x3808;

/// CDM1: the handler's words the service park reads, as `rbr_gameplay::car_damage::CarriedDamage`'s `to_bytes` lays
/// them out. The HUD's car status reads each repair part's level from it under NGP's rules.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carried(pub Vec<u8>);

impl Record for Carried {
    const TAG: [u8; 4] = *b"CDM1";

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        payload.bytes(payload.len()).map(|bytes| Carried(bytes.to_vec()))
    }
}
