//! The executable's constant data, read-only (`rbr_formats::exe_data`): the vtables, function tables and constants of
//! `.rdata` that a step reads. It is an input of the step, not state: built once from the exe's words, shared by every
//! run, never written, and none of the typed state's ranges. The image's copy of `.rdata` is retired
//! ([`retired`]), so a step's read of it through `Mem` panics under the `poison` feature.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;

use rbr_formats::exe_data::{RUNS, SECTIONS};

/// `.rdata` as the loader maps it.
pub const RDATA: Range<u32> = SECTIONS[0].0..SECTIONS[0].0 + SECTIONS[0].1;

thread_local! {
    /// The vtable words of a synthetic image's objects on this thread ([`synthetic`]).
    static SYNTHETIC: RefCell<BTreeMap<u32, u32>> = const { RefCell::new(BTreeMap::new()) };
}

/// Puts `value` at `at` for this thread's reads, a vtable word of a synthetic image (a test's objects, whose classes
/// the exe has not; outside `.rdata`). A run on the game's image never calls it.
pub fn synthetic(at: u32, value: u32) {
    assert!(!RDATA.contains(&at), "exe view: a synthetic word at {at:#x} would shadow the exe's .rdata");
    SYNTHETIC.with_borrow_mut(|words| words.insert(at, value));
}

/// The word at `at` in `.rdata`; a word the exe's data does not hold reads as zero, as in the mapped image. Outside
/// `.rdata` only a test's [`synthetic`] words read; the game's lookups never touch that overlay.
pub fn u32(at: u32) -> u32 {
    if RDATA.contains(&at) && at & 3 == 0 {
        return words()[((at - RDATA.start) / 4) as usize];
    }
    SYNTHETIC
        .with_borrow(|words| words.get(&at).copied())
        .unwrap_or_else(|| panic!("exe view: {at:#x} is not an aligned .rdata word"))
}

/// The float at `at` in `.rdata`.
pub fn f32(at: u32) -> f32 {
    f32::from_bits(u32(at))
}

/// The function at vtable byte offset `slot` of the vtable at `vtable`.
pub fn slot(vtable: u32, slot: u32) -> u32 {
    u32(vtable.wrapping_add(slot))
}

/// The exe's static objects' addresses, which its `.data` holds at load and nothing writes: `E36Collect`'s object
/// (`BigB` collects on it; its content is `ecx`).
pub const COLLECT_OBJECT: u32 = 0x7c7040;

/// The `.data` words a step reads as constants: the pointer to the wall manager (`WALL_MANAGER_GLOBAL`, which the
/// raycast and the grid build read) and [`COLLECT_OBJECT`]. Each is a word of the exe's file data that no run writes.
const STATICS: [(u32, &str); 2] =
    [(0x007c_63c8, "exe static: wall manager"), (COLLECT_OBJECT, "exe static: collect object")];

/// The exe's `.data` word at `at`, one of [`STATICS`] as the file holds it.
pub fn data(at: u32) -> u32 {
    assert!(STATICS.iter().any(|&(word, _)| word == at), "exe view: {at:#x} is not a static word of the view");
    rbr_formats::exe_data::u32(at).expect("a static word is in the exe's data")
}

/// The image's copies of the view's words, named: retired from the image, so no step read reaches them.
pub fn retired() -> Vec<(Range<u32>, String)> {
    let statics = STATICS.iter().map(|&(at, name)| (at..at + 4, name.to_string()));
    std::iter::once((RDATA, "exe .rdata (the exe view)".to_string())).chain(statics).collect()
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
