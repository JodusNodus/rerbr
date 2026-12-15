//! The image's gate in check builds (the `poison` feature): the memory [`super::Runner::image`] and
//! [`super::Runner::image_mut`] hand out, and `Runner::mem`. While the image is stale (the typed state held across steps
//! changed since the last lower), an access to a held word through it panics: a reader between steps that keeps a clone
//! of the image, or reads `Runner::mem` without the gate, fails instead of reading an old word.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use crate::mem::{Backend, Mem};

pub(super) struct Gate {
    inner: Mem,
    /// The held words, sorted by start, with their owners' names.
    held: RwLock<Vec<(u32, u32, String)>>,
    /// Words retired from the image (`Typed::retired`): their typed copy is the only copy, so every access
    /// through the image panics at any time, stale or not, from the moment they are retired (the end of boot).
    retired: RwLock<Vec<(u32, u32, String)>>,
    stale: AtomicBool,
}

impl Gate {
    pub(super) fn new(inner: Mem) -> Self {
        Gate { inner, held: RwLock::default(), retired: RwLock::default(), stale: AtomicBool::new(false) }
    }

    /// The held words of the state just lifted.
    pub(super) fn hold(&self, owned: &[(Range<u32>, String)]) {
        let mut held: Vec<_> = owned.iter().map(|(r, n)| (r.start, r.end, n.clone())).collect();
        held.sort_unstable_by_key(|&(lo, _, _)| lo);
        *self.held.write().unwrap() = held;
    }

    /// Retires `ranges` from the image permanently (until the next retirement): no access through the image,
    /// stale or not.
    pub(super) fn retire(&self, ranges: &[(Range<u32>, String)]) {
        let mut retired: Vec<_> = ranges.iter().map(|(r, n)| (r.start, r.end, n.clone())).collect();
        retired.sort_unstable_by_key(|&(lo, _, _)| lo);
        *self.retired.write().unwrap() = retired;
    }

    pub(super) fn set_stale(&self, stale: bool) {
        self.stale.store(stale, Ordering::Relaxed);
    }

    fn check(&self, at: u32, len: usize) {
        let end = at as u64 + len as u64;
        let retired = self.retired.read().unwrap();
        let k = retired.partition_point(|&(_, hi, _)| u64::from(hi) <= at as u64);
        if let Some((lo, _, name)) = retired.get(k).filter(|&&(lo, _, _)| u64::from(lo) < end) {
            panic!("retired image access at {at:#x}: {name} ({lo:#x}) lives only in the typed state");
        }
        drop(retired);
        if !self.stale.load(Ordering::Relaxed) {
            return;
        }
        let held = self.held.read().unwrap();
        let k = held.partition_point(|&(_, hi, _)| u64::from(hi) <= at as u64);
        if let Some((lo, _, name)) = held.get(k).filter(|&&(lo, _, _)| u64::from(lo) < end) {
            panic!("stale image read at {at:#x}: {name} ({lo:#x}) is held across steps; read through Pure::image");
        }
    }
}

impl Backend for Gate {
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        self.check(at, out.len());
        self.inner.try_read_into(at, out)
    }

    fn write(&self, at: u32, bytes: &[u8]) {
        self.check(at, bytes.len());
        self.inner.clone().map(at, bytes);
    }
}
