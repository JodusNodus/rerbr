//! The car's boot-built words a step reads and no typed home holds yet ([`crate::store::const_blocks`]): its name,
//! its `+0x5c` member's vtable (a dispatching read), its body, its VCU scratch's parts, its engine simulation's car,
//! its engine's `+0x188` (presentation's exhaust word), the four words past its drive object (the sound record's for a
//! damaged wheel) and its light state's switches (presentation's lamp event). The flow object's words the damage gate
//! reads are the boot's values (`store::typed::Handover`).

use std::ops::Range;

use crate::mem::Mem;

/// The car's words, by offset: the name (`+0x3c`), the `+0x5c` member's vtable, the body (`+0x4a0`), the VCU
/// scratch's engine, drive and lights (`+0x8a4..+0x8b0`), the engine simulation's car (`+0x115c`) and the embedded
/// engine's (`+0x690`) word `+0x188`, which the exhaust payload reads (`step::read::particle_state`; no step writes it),
/// and the four words past the drive object (`+0x4b0 + 0x1cc`), which the sound record keeps for a wheel whose drive
/// is damaged (`step::read::sound_record`; no step writes them).
const CAR_WORDS: [(u32, u32, &str); 7] = [
    (0x3c, 4, "car name"),
    (0x5c, 4, "car member vtable (+0x5c)"),
    (0x4a0, 4, "car body"),
    (0x4b0 + 0x1cc, 0x10, "car drive's tail words"),
    (0x690 + 0x188, 4, "car engine's exhaust word (+0x188)"),
    (0x8a4, 0xc, "car vcu scratch parts"),
    (0x115c, 4, "car engine simulation's car"),
];

/// The words of the car at `car` (address, value, owner) as `view` holds them at the boot's end.
pub fn const_words(view: &Mem, car: u32) -> Vec<(u32, u32, &'static str)> {
    let mut ranges: Vec<(Range<u32>, &str)> =
        CAR_WORDS.iter().map(|&(at, len, name)| (car + at..car + at + len, name)).collect();
    ranges.extend(super::lamps::switch_ranges(view, car));
    ranges.into_iter().flat_map(|(range, name)| range.step_by(4).map(move |at| (at, view.u32(at), name))).collect()
}
