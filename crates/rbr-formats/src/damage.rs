//! The damaged-input loop the readers' tests share, here and in the other crates (behind the `fixture` feature): every
//! truncation of a valid input, and every copy with one byte replaced by a damage value. The parser must return, never
//! panic, hang or allocate wildly; whether it accepts or rejects each damaged input is not checked.

use std::alloc::{GlobalAlloc, Layout, System};

/// Feeds `parse` every truncation of `valid` (`0..=valid.len()`) and every copy with the byte at one position set to
/// each of `damages`, ignoring the results. Keep `valid` small (a few hundred bytes): the loop runs
/// `valid.len() * (1 + damages.len())` parses.
pub fn never_panics(valid: &[u8], damages: &[u8], parse: impl Fn(&[u8])) {
    for cut in 0..=valid.len() {
        parse(&valid[..cut]);
    }
    let mut copy = valid.to_vec();
    for at in 0..valid.len() {
        for &value in damages {
            copy[at] = value;
            parse(&copy);
        }
        copy[at] = valid[at];
    }
}

/// The largest single allocation [`Capped`] grants: a decoded 16384 by 16384 texture, the largest any reader takes.
const LARGEST: usize = 1 << 30;

/// The allocator of the test binaries that call [`never_panics`]: refuses a request over 1 GB, which aborts the test.
/// The system would grant most sizes a damaged header can ask for and map them only as they are written, so the test
/// would pass here and the program die on a machine with less memory. In the crate's `lib.rs`, under `#[cfg(test)]`:
/// `#[global_allocator] static ALLOCATOR: rbr_formats::damage::Capped = rbr_formats::damage::Capped;`.
pub struct Capped;

fn granted(size: usize, allocate: impl FnOnce() -> *mut u8) -> *mut u8 {
    if size > LARGEST {
        std::ptr::null_mut()
    } else {
        allocate()
    }
}

// SAFETY: every request goes to `System` unchanged or is refused with a null pointer, as `GlobalAlloc` allows.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        granted(layout.size(), || unsafe { System.alloc(layout) })
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        granted(layout.size(), || unsafe { System.alloc_zeroed(layout) })
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        granted(size, || unsafe { System.realloc(at, layout, size) })
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
}
