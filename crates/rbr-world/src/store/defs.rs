//! The held definition blocks: a definition and its address ([`Held`]), and the read-only byte blocks a step
//! reads by address ([`Blocks`]). The car's decoded definitions stay in `rbr-physics`'s `store::defs`, which
//! re-exports these; the world's are [`WorldDefs`](super::defs::WorldDefs) (S3).

use std::ops::Range;

use crate::mem::Mem;

/// The solid definition's size (`CSolid::CDef`): a body's, a car's or a wheel's at the start of its own.
pub const DEF_SIZE: u32 = 0x1F0;

/// A held definition and its address.
#[derive(Clone, Debug, PartialEq)]
pub struct Held<T> {
    pub at: u32,
    pub def: T,
}

/// One held object's bytes, read once.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    at: u32,
    name: &'static str,
    bytes: Box<[u8]>,
}

impl Block {
    fn end(&self) -> u32 {
        self.at + self.bytes.len() as u32
    }
}

/// Read-only objects a step reads by address, held off the image (see the module doc; the stage's collision
/// data is held in one too, `crate::stage::blocks`). A read that starts inside a block but runs past its end
/// is an error, never a fall to the image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocks(Vec<Block>);

/// The definition objects' blocks ([the module doc](self)).
pub type DefBlocks = Blocks;

impl Blocks {
    /// Reads the `len` bytes at `at` (once; not at 0). A range that overlaps blocks already held merges with them into
    /// one block (the bytes read again whole), so no two blocks overlap; the merged block keeps the first's name
    /// unless the new range spans it whole.
    pub fn add(&mut self, mem: &Mem, at: u32, len: u32, name: &'static str) {
        self.merge(at, len, name, false, |lo, hi, _| mem.read(lo, (hi - lo) as usize));
    }

    /// Holds `bytes` at `at`, built as values: [`Blocks::add`] without the read (the bytes of blocks it merges with
    /// kept where `bytes` does not cover them).
    pub fn insert(&mut self, at: u32, bytes: &[u8], name: &'static str) {
        self.merge(at, bytes.len() as u32, name, true, |lo, hi, merged| {
            let mut out = vec![0; (hi - lo) as usize];
            for b in merged {
                out[(b.at - lo) as usize..(b.end() - lo) as usize].copy_from_slice(&b.bytes);
            }
            out[(at - lo) as usize..(at - lo) as usize + bytes.len()].copy_from_slice(bytes);
            out
        });
    }

    /// Holds `at..at + len` with the bytes `bytes(lo, hi, merged)` gives for the range it spans once merged with the
    /// blocks it overlaps (`merged`); a range held already as one block is read again only when `overwrite`.
    fn merge(
        &mut self,
        at: u32,
        len: u32,
        name: &'static str,
        overwrite: bool,
        bytes: impl FnOnce(u32, u32, &[Block]) -> Vec<u8>,
    ) {
        if at == 0 || len == 0 {
            return;
        }
        let (mut lo, mut hi) = (at, at + len);
        let first = self.0.partition_point(|b| b.end() <= lo);
        let mut last = first;
        while self.0.get(last).is_some_and(|b| b.at < hi) {
            lo = lo.min(self.0[last].at);
            hi = hi.max(self.0[last].end());
            last += 1;
        }
        let spans = (lo, hi) == (at, at + len);
        let name = self.0.get(first).filter(|_| last > first && !spans).map_or(name, |b| b.name);
        if !overwrite && last == first + 1 && (lo, hi) == (self.0[first].at, self.0[first].end()) {
            return;
        }
        let bytes = bytes(lo, hi, &self.0[first..last]).into();
        self.0.splice(first..last, [Block { at: lo, name, bytes }]);
    }

    /// The `len` bytes at `at` where one block holds them whole; `None` where no block starts at or before
    /// `at`; an error where a read starts inside a block and runs past its end.
    #[inline]
    pub fn slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at)?;
        let end = at.checked_add(len as u32).expect("a held read wraps");
        assert!(end <= b.end(), "{at:#x}..{end:#x} runs past the held block at {:#x} (+{:#x})", b.at, b.bytes.len());
        let o = (at - b.at) as usize;
        Some(&b.bytes[o..o + len])
    }

    /// Whether one block holds the whole range `at..at+len` (a partial overlap panics in [`Blocks::slice`]
    /// terms: this is `slice(..).is_some()` with the same error).
    #[inline]
    pub fn owns(&self, at: u32, len: usize) -> bool {
        self.slice(at, len).is_some()
    }

    /// The solid definition (`CSolid::CDef`) at `def`: a body's, a car's or a wheel's at the start of its own, within
    /// its allocation's `len` bytes (a car body's `CCarBody::CDef` is shorter).
    pub fn add_solid_def(&mut self, mem: &Mem, def: u32, len: u32) {
        self.add(mem, def, DEF_SIZE.min(len), "solid def");
    }

    /// Each block's address, name and bytes, in address order by address.
    pub fn chunks(&self) -> impl Iterator<Item = (u32, &'static str, &[u8])> + '_ {
        self.0.iter().map(|b| (b.at, b.name, &b.bytes[..]))
    }

    /// The name of the block holding `at`.
    pub fn name_at(&self, at: u32) -> Option<&'static str> {
        let k = self.0.partition_point(|b| b.end() <= at);
        self.0.get(k).filter(|b| b.at <= at).map(|b| b.name)
    }

    /// The ranges the blocks stand for, named.
    pub fn watched(&self) -> impl Iterator<Item = (Range<u32>, String)> + '_ {
        self.0.iter().map(|b| (b.at..b.end(), format!("{} {:#x}", b.name, b.at)))
    }

    /// The word at `at`, where a block holds it.
    #[inline]
    pub fn get(&self, at: u32) -> Option<u32> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at && at + 4 <= b.end())?;
        let o = (at - b.at) as usize;
        Some(u32::from_le_bytes(b.bytes[o..o + 4].try_into().expect("a word")))
    }

    /// The word at `at`: an error where no block holds it.
    #[inline]
    pub fn word(&self, at: u32) -> u32 {
        self.get(at).unwrap_or_else(|| panic!("{at:#x} is no held definition word"))
    }

    /// [`DefBlocks::word`] as a float.
    #[inline]
    pub fn float(&self, at: u32) -> f32 {
        f32::from_bits(self.word(at))
    }
}
