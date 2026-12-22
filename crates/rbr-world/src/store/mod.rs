//! The storage seam's shared word access: [`Raw`], the word interface every store has (see
//! `rbr-physics`'s `store` module doc for the seam itself).

use crate::mem::Mem;

pub mod boot_store;
pub mod const_blocks;
pub mod defs;
pub mod entity_lists;
mod layout;
pub mod links;
pub mod records;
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
