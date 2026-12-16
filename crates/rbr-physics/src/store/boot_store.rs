//! The boot's definition store: the blocks the physics files, the setups and the options are built in, from their
//! walks through setup adoption and NGP's init to the end of the boot, which freezes it.
//!
//! It exists only during the boot. Its blocks keep the boot heap's addresses (the definition and handler pointers in
//! the frame record and the carried damage depend on them); they are registered whole as they are allocated
//! ([`BootStore::add`]) and held here, not in the image's pages. The boot's memory routes the boot heap's range to it
//! ([`crate::mem::Mem::with_pages_around`]): an access inside a block is the store's, an access outside every block
//! the pages', and an access across a block's edge panics (no per-word fallback). [`BootStore::freeze`] ends it at
//! the boot's end, after the definitions and the options are captured from it (`Typed::finish_boot`): any later
//! access to a block through the store panics, and the runner drops the route (`Runner::end_boot`). The blocks
//! are not copied into the pages: their ranges are retired from the image, and a step reads the captures alone.
//!
//! It also holds the stage's blocks, built as values by the stage load ([`BootStore::hold`], `crate::stage::blocks`):
//! read only (a write panics), at their boot heap addresses and in the collision-grid bank, which the route covers
//! too (it starts at the bank). They are the stage blocks the step reads ([`BootStore::held`]), not copies.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use crate::mem::{Backend, Pages};
use crate::store::defs::Blocks;

/// The boot's definition store over `pages` (the rest of the routed range).
pub struct BootStore {
    /// The blocks, by start address, ascending (the boot heap allocates upward).
    blocks: RwLock<Vec<(u32, Box<[u8]>)>>,
    /// The stage's blocks, built as values and read only ([`BootStore::hold`]).
    held: RwLock<Blocks>,
    pages: Pages,
    frozen: AtomicBool,
}

impl std::fmt::Debug for BootStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BootStore").field("blocks", &self.blocks.read().unwrap().len()).finish()
    }
}

/// Where an access lies: in block `k` at `offset`, or outside every block.
enum Place {
    Block(usize, usize),
    Outside,
}

impl Place {
    fn is_outside(&self) -> bool {
        matches!(self, Place::Outside)
    }
}

impl BootStore {
    pub fn new(pages: Pages) -> Self {
        BootStore { blocks: RwLock::default(), held: RwLock::default(), pages, frozen: AtomicBool::new(false) }
    }

    /// Holds `bytes` at `at`, built as values, read only (the stage's blocks, `crate::stage::blocks`): the boot's
    /// memory reads them here, and a write to one panics. They stay readable after [`BootStore::freeze`].
    pub fn hold(&self, at: u32, bytes: &[u8], name: &'static str) {
        assert!(Self::place(&self.blocks.read().unwrap(), at, bytes.len()).is_outside(), "{at:#x}: a store block");
        self.held.write().unwrap().insert(at, bytes, name);
    }

    /// Cuts `at..at + len` out of the block that holds it (the block splits around it): the range's words have
    /// another home from here (a held stage block, [`BootStore::hold`]).
    pub fn cut(&self, at: u32, len: u32) {
        let mut blocks = self.blocks.write().unwrap();
        let Place::Block(k, offset) = Self::place(&blocks, at, len as usize) else {
            panic!("{at:#x}+{len:#x} is in no boot store block");
        };
        let (start, bytes) = blocks.remove(k);
        let end = offset + len as usize;
        let parts = [(start, &bytes[..offset]), (at + len, &bytes[end..])];
        for (j, (part_at, part)) in parts.into_iter().filter(|(_, p)| !p.is_empty()).enumerate() {
            blocks.insert(k + j, (part_at, part.into()));
        }
    }

    /// The held blocks ([`BootStore::hold`]).
    pub fn held(&self) -> Blocks {
        self.held.read().unwrap().clone()
    }

    /// Registers the zeroed block `at..at + len`, above every block so far.
    pub fn add(&self, at: u32, len: u32) {
        let mut blocks = self.blocks.write().unwrap();
        if let Some((last, bytes)) = blocks.last() {
            assert!(at >= last + bytes.len() as u32, "the boot store's blocks are added upward");
        }
        blocks.push((at, vec![0; len as usize].into_boxed_slice()));
    }

    /// The bytes of the block at `at` (its start).
    pub fn block(&self, at: u32) -> Box<[u8]> {
        let blocks = self.blocks.read().unwrap();
        let k = blocks.binary_search_by_key(&at, |&(start, _)| start).expect("a boot store block starts there");
        blocks[k].1.clone()
    }

    /// The length of the block that starts at `at`.
    pub fn len_at(&self, at: u32) -> u32 {
        let blocks = self.blocks.read().unwrap();
        let k = blocks.binary_search_by_key(&at, |&(start, _)| start).expect("a boot store block starts there");
        blocks[k].1.len() as u32
    }

    /// Ends the store: from here on an access to a block through the store panics. Nothing is copied into the
    /// pages: the captures (`Defs`, the setup options, the owned homes) are the blocks' only copies, and
    /// [`Typed::retired`](crate::store::typed::Typed::retired) retires their ranges from the image.
    pub fn freeze(&self) {
        self.frozen.store(true, Ordering::Relaxed);
    }

    /// The blocks' ranges, named, to retire from the image.
    pub fn ranges(&self) -> Vec<(Range<u32>, String)> {
        let blocks = self.blocks.read().unwrap();
        blocks.iter().map(|(at, b)| (*at..at + b.len() as u32, "boot store".to_string())).collect()
    }

    fn place(blocks: &[(u32, Box<[u8]>)], at: u32, len: usize) -> Place {
        let end = u64::from(at) + len as u64;
        let k = blocks.partition_point(|(start, b)| u64::from(*start) + b.len() as u64 <= u64::from(at));
        match blocks.get(k) {
            Some((start, b)) if u64::from(*start) < end => {
                let inside = *start <= at && end <= u64::from(*start) + b.len() as u64;
                assert!(inside, "{at:#x}+{len:#x} crosses the boot store block at {start:#x}+{:#x}", b.len());
                Place::Block(k, (at - start) as usize)
            }
            _ => Place::Outside,
        }
    }

    fn check_open(&self, at: u32) {
        assert!(!self.frozen.load(Ordering::Relaxed), "the boot store is frozen: an access at {at:#x}");
    }
}

/// The parts of `ranges` outside every range of `taken`, each named as its range, sorted and merged where they
/// overlap. The store's blocks hold words the owned homes also hold (the material manager's entries, for one);
/// those parts retire through their owners, not through the store.
pub fn outside(ranges: Vec<(Range<u32>, String)>, taken: &[(Range<u32>, String)]) -> Vec<(Range<u32>, String)> {
    let mut taken: Vec<_> = taken.iter().map(|(r, _)| r.clone()).collect();
    taken.sort_unstable_by_key(|r| r.start);
    let mut out = Vec::new();
    for (range, name) in ranges {
        let mut start = range.start;
        for t in taken.iter().filter(|t| t.start < range.end && t.end > range.start) {
            if t.start > start {
                out.push((start..t.start, name.clone()));
            }
            start = start.max(t.end);
        }
        if start < range.end {
            out.push((start..range.end, name));
        }
    }
    out.sort_unstable_by_key(|(r, _)| r.start);
    out.dedup_by(|b, a| {
        let overlaps = b.0.start < a.0.end;
        if overlaps {
            a.0.end = a.0.end.max(b.0.end);
        }
        overlaps
    });
    out
}

/// The held bytes `at..at + len`: `None` outside every held block, an error across a held block's edge.
fn held_slice(held: &Blocks, at: u32, len: usize) -> Option<&[u8]> {
    let bytes = held.slice(at, len);
    if bytes.is_none() && len > 0 {
        let end = at.saturating_add(len as u32);
        assert!(held.name_at(end - 1).is_none(), "{at:#x}+{len:#x} runs into a held stage block");
    }
    bytes
}

impl Backend for BootStore {
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        let held = self.held.read().unwrap();
        if let Some(bytes) = held_slice(&held, at, out.len()) {
            out.copy_from_slice(bytes);
            return true;
        }
        let blocks = self.blocks.read().unwrap();
        match Self::place(&blocks, at, out.len()) {
            Place::Block(k, offset) => {
                self.check_open(at);
                out.copy_from_slice(&blocks[k].1[offset..offset + out.len()]);
                true
            }
            Place::Outside => self.pages.read(at, out),
        }
    }

    fn write(&self, at: u32, bytes: &[u8]) {
        let held = self.held.read().unwrap();
        assert!(held_slice(&held, at, bytes.len()).is_none(), "a write into a held stage block at {at:#x}");
        let mut blocks = self.blocks.write().unwrap();
        match Self::place(&blocks, at, bytes.len()) {
            Place::Block(k, offset) => {
                self.check_open(at);
                blocks[k].1[offset..offset + bytes.len()].copy_from_slice(bytes);
            }
            Place::Outside => self.pages.write(at, bytes),
        }
    }

    fn read_u32(&self, at: u32) -> Option<u32> {
        if let Some(bytes) = held_slice(&self.held.read().unwrap(), at, 4) {
            return Some(u32::from_le_bytes(bytes.try_into().expect("a word")));
        }
        let blocks = self.blocks.read().unwrap();
        match Self::place(&blocks, at, 4) {
            Place::Block(k, offset) => {
                self.check_open(at);
                Some(u32::from_le_bytes(blocks[k].1[offset..offset + 4].try_into().expect("a word")))
            }
            Place::Outside => self.pages.word(at),
        }
    }

    fn write_u32(&self, at: u32, value: u32) {
        self.write(at, &value.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::Mem;
    use std::sync::Arc;

    fn mem() -> (Mem, Arc<BootStore>) {
        let pages = Pages::default();
        let store = Arc::new(BootStore::new(pages.clone()));
        (Mem::with_pages_around(pages, 0x1000_0000..0x2000_0000, store.clone()), store)
    }

    #[test]
    fn blocks_are_the_stores_and_the_rest_the_pages() {
        let (mut mem, store) = mem();
        mem.map(0x1000_0000, &[0; 0x10]);
        store.add(0x1000_0010, 0x10);
        mem.set_u32(0x1000_0014, 7);
        mem.set_u32(0x1000_0004, 9);
        assert_eq!(mem.u32(0x1000_0014), 7);
        assert_eq!(mem.u32(0x1000_0004), 9);
        assert_eq!(mem.pages().unwrap().word(0x1000_0014), Some(0), "a block's word is not in the pages");
        assert_eq!(&store.block(0x1000_0010)[4..8], &7u32.to_le_bytes());
    }

    #[test]
    fn a_cut_range_is_held_and_the_block_keeps_the_rest() {
        let (mut mem, store) = mem();
        store.add(0x1000_0000, 0x20);
        mem.set_u32(0x1000_0004, 5);
        mem.set_u32(0x1000_0018, 6);
        store.cut(0x1000_0008, 0x10);
        store.hold(0x1000_0008, &[7; 0x10], "held");
        assert_eq!((mem.u32(0x1000_0004), mem.u32(0x1000_0018), mem.u32(0x1000_000c)), (5, 6, 0x0707_0707));
        let ranges: Vec<_> = store.ranges().into_iter().map(|(r, _)| r).collect();
        assert_eq!(ranges, [0x1000_0000..0x1000_0008, 0x1000_0018..0x1000_0020]);
    }

    #[test]
    #[should_panic(expected = "a write into a held stage block")]
    fn a_write_into_a_held_block_panics() {
        let (mut mem, store) = mem();
        store.hold(0x1000_0010, &[0; 0x10], "held");
        mem.set_u32(0x1000_0014, 1);
    }

    #[test]
    #[should_panic(expected = "crosses the boot store block")]
    fn an_access_across_a_blocks_edge_panics() {
        let (mut mem, store) = mem();
        mem.map(0x1000_0000, &[0; 0x10]);
        store.add(0x1000_0010, 0x10);
        mem.u32(0x1000_000e);
    }

    #[test]
    fn outside_cuts_the_taken_ranges_out() {
        let n = |r: Range<u32>| (r, String::new());
        let got = outside(vec![n(0..100), n(200..300)], &[n(10..20), n(90..210), n(250..260)]);
        let got: Vec<_> = got.into_iter().map(|(r, _)| r).collect();
        assert_eq!(got, [0..10, 20..90, 210..250, 260..300]);
    }

    #[test]
    #[should_panic(expected = "the boot store is frozen")]
    fn a_frozen_store_panics_on_access() {
        let (mem, store) = mem();
        store.add(0x1000_0000, 0x10);
        store.freeze();
        mem.u32(0x1000_0000);
    }
}
