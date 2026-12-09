//! The engine's particle inputs (PEV1's `ENGINE_NOISE` and `EXHAUST`): the engine
//! state's raw words, in the image's units.

use crate::mem::Mem;

/// The engine state's noise payload (the state's words from +0x2c).
pub const STATE_NOISE_AT: u32 = 0x2c;
/// The noise payload's length.
pub const NOISE_BYTES: usize = 0x30;
/// The engine state's flow word (+0x200) and the engine's speed word (+0x188).
pub const STATE_FLOW_AT: u32 = 0x200;
pub const ENGINE_SPEED_AT: u32 = 0x188;

/// The engine noise words, or `None` when unmapped (`try_read`).
pub fn engine_noise(mem: &Mem, state: u32) -> Option<[u8; 48]> {
    let words = mem.try_read(state + STATE_NOISE_AT, NOISE_BYTES)?;
    Some(words.try_into().unwrap())
}

/// The exhaust flow and broken words, or `None` when either is unmapped.
pub fn exhaust_words(mem: &Mem, state: u32, engine: u32) -> Option<([u8; 4], [u8; 4])> {
    let flow = mem.try_read(state + STATE_FLOW_AT, 4)?;
    let broken = mem.try_read(engine + ENGINE_SPEED_AT, 4)?;
    Some((flow.try_into().unwrap(), broken.try_into().unwrap()))
}
