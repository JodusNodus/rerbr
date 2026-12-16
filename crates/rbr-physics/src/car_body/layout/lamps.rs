//! The lamp event (`LIGHTS` in `PEV1`): the light system's state and flag block
//! words the packet carries, in the image's units.

use crate::mem::Mem;

use super::offsets::light_system_at;

/// The state's switch words (each kind's switch at +0x2c + 0x10 * kind): boot words no step writes, read from the
/// constant blocks ([`switch_ranges`]).
const STATE_SWITCH_AT: u32 = 0x2c;
const STATE_STRIDE: u32 = 0x10;
const KINDS: u32 = 6;

/// The light state's six switch words of the car at `car`, as `mem` holds its state pointer (none before the car has
/// lamps): the constant blocks' (`store::const_blocks`).
pub(super) fn switch_ranges(mem: &Mem, car: u32) -> Vec<(std::ops::Range<u32>, &'static str)> {
    let state = mem.u32(light_system_at(car) + 8);
    (0..KINDS * (state != 0) as u32)
        .map(|k| state + STATE_SWITCH_AT + STATE_STRIDE * k)
        .map(|at| (at..at + 4, "car light switch"))
        .collect()
}
/// The block's lamp words (kind `k` at +0x1c + 0x20 * k) and master word.
const BLOCK_LAMPS_AT: u32 = 0x1c;
const BLOCK_STRIDE: u32 = 0x20;
const BLOCK_MASTER_AT: u32 = 0xdc;

/// The lamp words, as the image holds them (the held state's where `held` names them: the light system's block
/// pointers are the car's, the lamp state and block words live in the damage handler object), or `None` before the
/// car has lamps (`try_read`, as the live packet did).
pub fn lamp_words(mem: &Mem, car: u32, held: impl Fn(u32) -> Option<u32>) -> Option<[u32; 13]> {
    let system = light_system_at(car);
    let pointer = |at: u32| held(at).unwrap_or_else(|| mem.u32(at));
    let (state, block) = (pointer(system + 8), pointer(system + 0x14));
    if state == 0 || block == 0 {
        return None;
    }
    let word = |at: u32| held(at).or_else(|| mem.try_read(at, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())));
    let mut words = [0u32; 13];
    for k in 0..KINDS as usize {
        words[k] = word(state + STATE_SWITCH_AT + STATE_STRIDE * k as u32)?;
        let group = block + BLOCK_LAMPS_AT + BLOCK_STRIDE * k as u32;
        for lamp in 0..4 {
            let works = word(group + 8 * lamp)? != 0;
            let glass = word(group + 8 * lamp + 4)? != 0;
            words[7 + k] |= u32::from(works) << lamp | u32::from(glass) << (8 + lamp);
        }
    }
    words[6] = word(block + BLOCK_MASTER_AT)?;
    Some(words)
}
