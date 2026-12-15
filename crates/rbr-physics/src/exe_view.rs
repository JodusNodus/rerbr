//! The executable's constant data, read-only (`rbr_formats::exe_data`): the vtables, function tables and constants of
//! `.rdata` that a step reads. It is an input of the step, not state: built once from the exe's words, shared by every
//! run, never written, and none of the typed state's ranges. The image's copy of `.rdata` is retired
//! ([`retired`]), so a step's read of it through `Mem` panics under the `poison` feature.

use std::ops::Range;
use std::sync::OnceLock;

use rbr_formats::exe_data::{RUNS, SECTIONS};

/// `.rdata` as the loader maps it.
pub const RDATA: Range<u32> = SECTIONS[0].0..SECTIONS[0].0 + SECTIONS[0].1;

/// The word at `at` in `.rdata`; a word the exe's data does not hold reads as zero, as in the mapped image.
pub fn u32(at: u32) -> u32 {
    assert!(RDATA.contains(&at) && at & 3 == 0, "exe view: {at:#x} is not an aligned .rdata word");
    words()[((at - RDATA.start) / 4) as usize]
}

/// The float at `at` in `.rdata`.
pub fn f32(at: u32) -> f32 {
    f32::from_bits(u32(at))
}

/// The function at vtable byte offset `slot` of the vtable at `vtable`.
pub fn slot(vtable: u32, slot: u32) -> u32 {
    u32(vtable.wrapping_add(slot))
}

/// The image's copy of `.rdata`, named: retired from the image, so no step read reaches it.
pub fn retired() -> (Range<u32>, String) {
    (RDATA, "exe .rdata (the exe view)".to_string())
}

fn words() -> &'static [u32] {
    static WORDS: OnceLock<Vec<u32>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words = vec![0; (RDATA.end - RDATA.start).div_ceil(4) as usize];
        for &(start, run) in RUNS {
            if RDATA.contains(&start) {
                let first = ((start - RDATA.start) / 4) as usize;
                words[first..first + run.len()].copy_from_slice(run);
            }
        }
        words
    })
}
