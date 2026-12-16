//! The storage seam of the physics (Phase B, `notes/physics.md` "Store seam").
//!
//! Each subsystem declares a store trait naming its layout's `load_*`/`store_*` groups, where it has more
//! than one store; [`Mem`] implements them with the layout bodies (the Mem store), but for the typed
//! subsystems (the struts, the VCU, the tyres), whose stores are views over their typed state
//! ([`typed::CarTyped`]) — those three views take their sequences concretely, with inherent methods (their
//! traits had one implementor); the sequence functions are generic over a trait where there is one.
//!
//! [`Raw`] is the word access every store has: on [`Mem`] it is the inherent accessors, elsewhere the inner image's.
//! A sequence function reaches what its subsystem's trait does not name yet (the caller's out pointers, another
//! subsystem's words) through it.
//!
//! [`object!`](crate::object) tables an object's fields once (`layout.rs`): it generates the typed struct, a [`Field`]
//! per field (the Mem accessor), and the [`Object`] impl with `lift`, `lower` and the owned byte ranges the round-trip
//! test, the twin run and the poison mode use.

use crate::mem::Mem;

pub mod boot_store;
pub mod const_blocks;
pub mod defs;
pub mod digest;
mod layout;
pub mod records;
pub mod typed;
pub use layout::{check_table, first_difference, word_fields, Field, FieldInfo, Object, Real, Tabled, Value};

/// Raw word access on a store's image.
pub trait Raw {
    fn mem(&self) -> &Mem;
    fn mem_mut(&mut self) -> &mut Mem;

    #[inline]
    fn u8(&self, at: u32) -> u8 {
        self.mem().u8(at)
    }
    #[inline]
    fn u32(&self, at: u32) -> u32 {
        self.mem().u32(at)
    }
    #[inline]
    fn u16(&self, at: u32) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at + 1)])
    }
    #[inline]
    fn f32(&self, at: u32) -> f32 {
        self.mem().f32(at)
    }
    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        std::array::from_fn(|k| self.u32(at.wrapping_add(4 * k as u32)))
    }
    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        self.u32s(at).map(f32::from_bits)
    }
    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        self.mem_mut().set_u8(at, value)
    }
    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        self.mem_mut().set_u32(at, value)
    }
    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits())
    }
    /// Writes `words` from `at`, one [`Raw::set_u32`] each (a view's routing applies to every word).
    #[inline]
    fn set_u32s(&mut self, at: u32, words: &[u32]) {
        for (k, &word) in words.iter().enumerate() {
            self.set_u32(at.wrapping_add(4 * k as u32), word);
        }
    }
}

impl Raw for Mem {
    #[inline]
    fn mem(&self) -> &Mem {
        self
    }
    #[inline]
    fn mem_mut(&mut self) -> &mut Mem {
        self
    }
    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        Mem::u32s(self, at)
    }
    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        Mem::u32s(self, at).map(f32::from_bits)
    }
    #[inline]
    fn set_u32s(&mut self, at: u32, words: &[u32]) {
        Mem::set_u32s(self, at, words)
    }
}
