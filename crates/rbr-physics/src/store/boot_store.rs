//! The boot's definition store: the blocks the physics files, the setups and the options are built in, from their
//! walks through setup adoption and NGP's init to the end of the boot, which freezes it.
//!
//! It exists only during the boot. Its blocks keep the boot heap's addresses (the definition and handler pointers in
//! the frame record and the carried damage depend on them); they are registered whole as they are allocated
//! ([`BootStore::add`]) and held here, not in the image's pages. Blocks at fixed addresses (the stack, the build's
//! scratch, the exe's `.data` with the car's grids at the collision-grid bank, NGP's image above the heap) are
//! registered up front; the boot's memory routes the range from the lowest of them to the highest's end to it ([`crate::mem::Mem::with_pages_around`]): an access inside a block is the store's, an access outside every block
//! the pages', and an access across a block's edge panics (no per-word fallback). [`BootStore::freeze`] ends it at
//! the boot's end, after the definitions and the options are captured from it (`Typed::finish_boot`): any later
//! access to a block through the store panics, and the runner drops the route (`Runner::end_boot`). The blocks
//! are not copied into the pages: their ranges are retired from the image, and a step reads the captures alone.
//!
//! The stage world's objects are built in its blocks too (the boot's build blocks: the props, the meshes, the wall,
//! the ground, the fence, the cell grid, its table and link blocks): their only home during the boot. The boot's end
//! decodes them once from [`BootStore::view`], the store without the pages (`EntitySeed::decode`, the cell table and
//! links), and their ranges retire with the store's.
//!
//! It also holds the stage's blocks, built as values by the stage load ([`BootStore::hold`], `crate::stage::blocks`):
//! read only (a write panics), at their boot heap addresses and in the collision-grid bank, which the route covers
//! too (it starts at the bank). They are the stage blocks the step reads ([`BootStore::held`]), not copies.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use crate::mem::{Backend, Mem, Pages};
use crate::store::defs::Blocks;
use crate::store::records::Records;

/// The boot's definition store over `pages` (the rest of the routed range).
pub struct BootStore {
    /// The blocks: the walk's records ([`BootStore::absorb`]) and the build blocks, ascending.
    blocks: RwLock<Records>,
    /// The stage's blocks, built as values and read only ([`BootStore::hold`]).
    held: RwLock<Blocks>,
    pages: Pages,
    frozen: AtomicBool,
}

impl std::fmt::Debug for BootStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BootStore").field("blocks", &self.blocks.read().unwrap().ranges().count()).finish()
    }
}

impl BootStore {
    pub fn new(pages: Pages) -> Self {
        BootStore { blocks: RwLock::default(), held: RwLock::default(), pages, frozen: AtomicBool::new(false) }
    }

    /// Holds `bytes` at `at`, built as values, read only (the stage's blocks, `crate::stage::blocks`): the boot's
    /// memory reads them here, and a write to one panics. They stay readable after [`BootStore::freeze`].
    pub fn hold(&self, at: u32, bytes: &[u8], name: &'static str) {
        assert!(self.blocks.read().unwrap().place(at, bytes.len()).is_none(), "{at:#x}: a store block");
        self.held.write().unwrap().insert(at, bytes, name);
    }

    /// Holds `bytes` at `at` over a block's range ([`BootStore::cut`] first where a block holds it, as the exe's
    /// `.data` block holds the collision-grid bank and the statics): the range's one home is the held block.
    pub fn hold_over(&self, at: u32, bytes: &[u8], name: &'static str) {
        if self.stores(at, bytes.len() as u32) {
            self.cut(at, bytes.len() as u32);
        }
        self.hold(at, bytes, name);
    }

    /// Cuts `at..at + len` out of the block that holds it (the block splits around it): the range's words have
    /// another home from here (a held stage block, [`BootStore::hold`]).
    pub fn cut(&self, at: u32, len: u32) {
        self.blocks.write().unwrap().cut(at, len);
    }

    /// Whether `at..at + len` lies in a block (a range across a block's edge panics).
    pub fn stores(&self, at: u32, len: u32) -> bool {
        self.blocks.read().unwrap().place(at, len as usize).is_some()
    }

    /// The store alone, read only: its blocks and its held blocks, without the pages. The boot decodes the objects
    /// it built in the store from here (`EntitySeed::decode`, the cell table and links): a read outside every block
    /// or across a block's edge, and any write, panics.
    pub fn view(self: &Arc<Self>) -> Mem {
        Mem::with_backend(Arc::new(View(self.clone())))
    }

    /// The held blocks ([`BootStore::hold`]).
    pub fn held(&self) -> Blocks {
        self.held.read().unwrap().clone()
    }

    /// Registers the zeroed block `at..at + len`, overlapping none: the fixed-address blocks up front (the stack,
    /// the build's scratch, the exe's `.data`, NGP's image), the heap's as they are allocated.
    pub fn add(&self, at: u32, len: u32) {
        self.blocks.write().unwrap().add(at, len);
    }

    /// Takes the walk's records in as blocks (`store::records`), overlapping none: the boot's memory
    /// reaches them here from now on (setup adoption, the constructors, NGP's init).
    pub fn absorb(&self, records: Records) {
        self.blocks.write().unwrap().append(records);
    }

    /// The bytes of the block at `at` (its start).
    pub fn block(&self, at: u32) -> Box<[u8]> {
        self.blocks.read().unwrap().block(at).into()
    }

    /// The length of the block that starts at `at`.
    pub fn len_at(&self, at: u32) -> u32 {
        self.blocks.read().unwrap().block(at).len() as u32
    }

    /// Ends the store: from here on an access to a block through the store panics. Nothing is copied into the
    /// pages: the captures (`Defs`, the setup options, the owned homes) are the blocks' only copies, and
    /// [`Typed::retired`](crate::store::typed::Typed::retired) retires their ranges from the image.
    pub fn freeze(&self) {
        self.frozen.store(true, Ordering::Relaxed);
    }

    /// The blocks' ranges, named, to retire from the image.
    pub fn ranges(&self) -> Vec<(Range<u32>, String)> {
        self.blocks.read().unwrap().ranges().map(|r| (r, "boot store".to_string())).collect()
    }

    fn check_open(&self, at: u32) {
        assert!(!self.frozen.load(Ordering::Relaxed), "the boot store is frozen: an access at {at:#x}");
    }
}

/// The parts of `ranges` outside every range of `taken`, each named as its range, sorted and merged where they
/// overlap. The store's blocks hold words the owned homes also hold (the material manager's entries, for one);
/// those parts retire through their owners, not through the store.
pub fn outside(ranges: Vec<(Range<u32>, String)>, taken: &[(Range<u32>, String)]) -> Vec<(Range<u32>, String)> {
    let mut sorted: Vec<_> = taken.iter().map(|(r, _)| r.clone()).collect();
    sorted.sort_unstable_by_key(|r| r.start);
    // Merged into disjoint ranges, so each range finds the taken ones it meets by a search.
    let mut taken: Vec<Range<u32>> = Vec::new();
    for r in sorted {
        match taken.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => taken.push(r),
        }
    }
    let mut out = Vec::new();
    for (range, name) in ranges {
        let mut start = range.start;
        let first = taken.partition_point(|t| t.end <= range.start);
        for t in taken[first..].iter().take_while(|t| t.start < range.end) {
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

/// The exe-reads tracker's hooks (`mem::exe_reads`, with the `exe-reads` feature): each word of `at..at + len`.
#[inline(always)]
fn seen(_at: u32, _len: usize, _write: bool) {
    #[cfg(feature = "exe-reads")]
    for word in (_at & !3.._at.saturating_add(_len as u32)).step_by(4) {
        if _write {
            crate::mem::exe_reads::write(word)
        } else {
            crate::mem::exe_reads::read(word)
        }
    }
}

impl Backend for BootStore {
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        if out.is_empty() {
            return true;
        }
        seen(at, out.len(), false);
        let held = self.held.read().unwrap();
        if let Some(bytes) = held_slice(&held, at, out.len()) {
            out.copy_from_slice(bytes);
            return true;
        }
        let blocks = self.blocks.read().unwrap();
        match blocks.slice(at, out.len()) {
            Some(bytes) => {
                self.check_open(at);
                out.copy_from_slice(bytes);
                true
            }
            None if crate::exe_view::touches_rdata(at, out.len()) => {
                assert!(crate::exe_view::read_rdata(at, out), "{at:#x}+{:#x} runs past the exe's .rdata", out.len());
                true
            }
            None => self.pages.read(at, out),
        }
    }

    fn write(&self, at: u32, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        seen(at, bytes.len(), true);
        assert!(!crate::exe_view::touches_rdata(at, bytes.len()), "a write into the exe's .rdata at {at:#x}");
        let held = self.held.read().unwrap();
        assert!(held_slice(&held, at, bytes.len()).is_none(), "a write into a held stage block at {at:#x}");
        let mut blocks = self.blocks.write().unwrap();
        match blocks.slice_mut(at, bytes.len()) {
            Some(block) => {
                self.check_open(at);
                block.copy_from_slice(bytes);
            }
            None => self.pages.write(at, bytes),
        }
    }

    fn read_u32(&self, at: u32) -> Option<u32> {
        seen(at, 4, false);
        if let Some(bytes) = held_slice(&self.held.read().unwrap(), at, 4) {
            return Some(u32::from_le_bytes(bytes.try_into().expect("a word")));
        }
        let blocks = self.blocks.read().unwrap();
        match blocks.slice(at, 4) {
            Some(bytes) => {
                self.check_open(at);
                Some(u32::from_le_bytes(bytes.try_into().expect("a word")))
            }
            None if crate::exe_view::touches_rdata(at, 4) => {
                let mut out = [0; 4];
                assert!(crate::exe_view::read_rdata(at, &mut out), "{at:#x}+4 runs past the exe's .rdata");
                Some(u32::from_le_bytes(out))
            }
            None => self.pages.word(at),
        }
    }

    fn write_u32(&self, at: u32, value: u32) {
        self.write(at, &value.to_le_bytes());
    }
}

/// [`BootStore::view`]'s backend.
struct View(Arc<BootStore>);

impl Backend for View {
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        let store = &self.0;
        if let Some(bytes) = held_slice(&store.held.read().unwrap(), at, out.len()) {
            out.copy_from_slice(bytes);
            return true;
        }
        let blocks = store.blocks.read().unwrap();
        match blocks.slice(at, out.len()) {
            Some(bytes) => {
                store.check_open(at);
                out.copy_from_slice(bytes);
                true
            }
            None => false,
        }
    }

    fn write(&self, at: u32, _: &[u8]) {
        panic!("the boot store's view is read only: a write at {at:#x}")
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
    fn a_fixed_block_below_the_heap_is_the_stores_and_the_pages_between_pass_through() {
        let pages = Pages::default();
        let store = Arc::new(BootStore::new(pages.clone()));
        let mut mem = Mem::with_pages_around(pages, 0x0010_0000..0x2000_0000, store.clone());
        store.add(0x0010_0000, 0x10);
        store.add(0x1000_0000, 0x10);
        mem.map(0x0080_0000, &[0; 4]);
        mem.set_u32(0x0010_0004, 1);
        mem.set_u32(0x0080_0000, 2);
        mem.set_u32(0x1000_0008, 3);
        assert_eq!((mem.u32(0x0010_0004), mem.u32(0x0080_0000), mem.u32(0x1000_0008)), (1, 2, 3));
        assert_eq!(&store.block(0x0010_0000)[4..8], &1u32.to_le_bytes());
        assert_eq!(mem.pages().unwrap().word(0x0080_0000), Some(2), "between the blocks, the pages");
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
    #[should_panic(expected = "crosses the record")]
    fn an_access_across_a_blocks_edge_panics() {
        let (mut mem, store) = mem();
        mem.map(0x1000_0000, &[0; 0x10]);
        store.add(0x1000_0010, 0x10);
        mem.u32(0x1000_000e);
    }

    #[test]
    fn the_view_reads_the_blocks_alone() {
        let (mut mem, store) = mem();
        mem.map(0x1000_0000, &[1; 0x10]);
        store.add(0x1000_0010, 0x10);
        store.hold(0x1000_0020, &[2; 0x10], "held");
        mem.set_u32(0x1000_0014, 7);
        let view = store.view();
        assert_eq!((view.u32(0x1000_0014), view.u32(0x1000_0024)), (7, 0x0202_0202));
        assert_eq!(view.try_read(0x1000_0004, 4), None, "the pages are not the view's");
    }

    #[test]
    #[should_panic(expected = "crosses the record")]
    fn a_view_read_across_a_blocks_edge_panics() {
        let (_, store) = mem();
        store.add(0x1000_0010, 0x10);
        store.view().u32(0x1000_001e);
    }

    #[test]
    #[should_panic(expected = "the boot store's view is read only")]
    fn a_write_through_the_view_panics() {
        let (_, store) = mem();
        store.add(0x1000_0010, 0x10);
        store.view().set_u32(0x1000_0010, 1);
    }

    #[test]
    fn outside_cuts_the_taken_ranges_out() {
        let n = |r: Range<u32>| (r, String::new());
        let got = outside(vec![n(0..100), n(200..300)], &[n(10..20), n(90..210), n(250..260)]);
        let got: Vec<_> = got.into_iter().map(|(r, _)| r).collect();
        assert_eq!(got, [0..10, 20..90, 210..250, 260..300]);
        let got = outside(vec![n(0..100)], &[n(30..40), n(10..35), n(50..60), n(55..58)]);
        let got: Vec<_> = got.into_iter().map(|(r, _)| r).collect();
        assert_eq!(got, [0..10, 40..50, 60..100], "overlapping taken ranges");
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
