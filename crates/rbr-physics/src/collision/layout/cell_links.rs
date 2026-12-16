//! The cells' lists and the bodies' cell links a step holds typed (`notes/physics.md` "Store seam"), beside
//! [`CellTable`]: each cell's list head in its link block (first, last, count) and each body's link in a cell's list
//! (next, previous, the cell). A record is the three words at its address. The address stays its key and its handle
//! (`LinkRef`, `ListRef`): the image keeps it in the slots, in the other records, in the bodies and in the callers'
//! frames, and the walks hand it on. A record is held from when it is registered (a block built, a link listed at the
//! lift, a first write) and is the typed state's alone from then: never read from or lowered to the image after, and
//! retired with the rest. Only a record never registered (a link before its first filing, a non-cell list's record)
//! reads the image's constructor words. The fourth word (a link's body, a head's spare word) only the constructors
//! write: it stays in the image.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

use super::cell_table::CellTable;
use super::typed::on_image;
use crate::car_body::links::{self, Link, LinkRef, Links, List, ListRef};
use crate::entities::layout::{Entities, EntityId, EntitySeed};
use crate::mem::Mem;

/// The heads of a link block (`LookupTwin`'s 10x10 sub-cells) and their stride.
const HEADS: u32 = 100;
const RECORD: u32 = 0x10;
/// The held words of a record.
const WORDS: u32 = 3;
/// The link's body (the filed entity), its fourth word: only the constructors write it, so it stays in the image.
const BODY_AT: u32 = 12;

/// A multiplicative hash of an address: the probe walks look a record up for every node they visit.
#[derive(Default)]
struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u32(u32::from(b)));
    }

    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(i)).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

type Records = HashMap<u32, [u32; 3], BuildHasherDefault<AddressHasher>>;
type Items = HashMap<u32, EntityId, BuildHasherDefault<AddressHasher>>;

/// The held records over a step: the link blocks known (for which lists are cells'), the bodies' links that were in
/// the cells' lists at the lift (owned with the blocks' heads), every record written since by address, and each
/// listed link's body as an `EntityId`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellLinks {
    /// Each link block's first head, sorted: the filled slots' at the lift and those a lookup built since.
    blocks: RefCell<Vec<u32>>,
    /// The bodies' links in the cells' lists at the lift.
    listed: Vec<u32>,
    records: RefCell<Records>,
    /// Each link's body (+12) held as an `EntityId`, bound once `Entities` is lifted.
    items: RefCell<Items>,
    /// Each held link's body word (+12) as written by its constructor, captured at its registration
    /// (the lift's bindings or its first filing write), so `item` resolves it without the image.
    bodies: RefCell<HashMap<u32, u32, BuildHasherDefault<AddressHasher>>>,
}

impl CellLinks {
    /// The boot's link blocks (`view`: the blocks they were built in) and each constructed entity's cell link, its
    /// record as its seed decoded it. No cell list is walked to discover bodies.
    pub fn new_at_boot(view: &Mem, table: &CellTable, entities: &Entities, seeds: &[EntitySeed]) -> Self {
        let blocks = table.boot_blocks();
        let mut records = Records::default();
        for &block in &blocks {
            for head in (0..HEADS).map(|k| block + RECORD * k) {
                records.insert(head, [0, 4, 8].map(|off| view.u32(head + off)));
            }
        }
        let mut listed = Vec::new();
        let mut items = Items::default();
        for (link, record, body) in
            seeds.iter().filter_map(|e| e.cell_link().map(|(link, record)| (link, record, e.at)))
        {
            if record[2] != 0 {
                assert!(records.contains_key(&record[2]), "boot link {link:#x} has no known cell");
                listed.push(link);
                records.insert(link, record);
                items.insert(link, entities.id(body).expect("a boot cell link's entity"));
            }
        }
        listed.sort_unstable();
        CellLinks {
            blocks: RefCell::new(blocks),
            listed,
            records: RefCell::new(records),
            items: RefCell::new(items),
            bodies: RefCell::default(),
        }
    }

    /// The grid's link blocks and the links in their lists, from the image; nothing held yet.
    pub fn lift(mem: &Mem, table: &CellTable) -> Self {
        let mut blocks = table.blocks(mem);
        blocks.sort_unstable();
        blocks.dedup();
        let mut listed = Vec::new();
        for &block in &blocks {
            for head in (0..HEADS).map(|k| block + RECORD * k) {
                let mut link = mem.u32(head);
                // A list longer than the links that exist is a cycle: stop there.
                while link != 0 && listed.len() < 1 << 20 {
                    listed.push(link);
                    link = mem.u32(link);
                }
            }
        }
        listed.sort_unstable();
        listed.dedup();
        // Every head and listed link is registered held now: the image's words at registration are the boot's.
        let mut records = Records::default();
        for &block in &blocks {
            for head in (0..HEADS).map(|k| block + RECORD * k) {
                records.insert(head, [0, 4, 8].map(|off| mem.u32(head + off)));
            }
        }
        for &link in &listed {
            records.entry(link).or_insert_with(|| [0, 4, 8].map(|off| mem.u32(link + off)));
        }
        CellLinks {
            blocks: RefCell::new(blocks),
            listed,
            records: RefCell::new(records),
            items: RefCell::default(),
            bodies: RefCell::default(),
        }
    }

    /// Resolves every listed link's body (+12) into an `EntityId` using `entities`, and every constructed entity's
    /// cell link with it: a link filed after the boot is bound before its first `item` lookup, so the body word is
    /// never read from the image in a step. Called once `Entities` is lifted from the bodies [`CellLinks::bodies`]
    /// reported (whose own reads are install-time, of the constructors' words).
    pub fn bind_entities(&self, image: &Mem, entities: &Entities) {
        let mut items = self.items.borrow_mut();
        items.clear();
        for &link in &self.listed {
            let body = image.u32(link + BODY_AT);
            if let Some(id) = (body != 0).then(|| entities.id(body)).flatten() {
                items.insert(link, id);
            }
        }
        for (link, body) in entities.boot_cell_links() {
            if let Some(id) = (body != 0).then(|| entities.id(body)).flatten() {
                items.entry(link).or_insert(id);
            }
        }
    }

    /// The body filed in `link` (+12), resolved through the held `EntityId` table when present.
    /// A link held here was registered at the lift or at its filing (`set` captures its body word
    /// then), so the image is read only on the per-call path without `entities`.
    #[inline]
    pub fn item(&self, image: &Mem, entities: Option<&Entities>, link: u32) -> u32 {
        if let Some(e) = entities {
            if let Some(&id) = self.items.borrow().get(&link) {
                return e.address(id);
            }
            let body = self
                .bodies
                .borrow()
                .get(&link)
                .copied()
                .unwrap_or_else(|| panic!("cell link {link:#x} was never registered at a filing"));
            if let Some(id) = (body != 0).then(|| e.id(body)).flatten() {
                self.items.borrow_mut().insert(link, id);
                return e.address(id);
            }
            return body;
        }
        on_image(image, |m| m.u32(link + BODY_AT))
    }

    /// The bodies filed in the cells' lists at the lift, each once, sorted: every entity the detectors can pair,
    /// whether or not a state list holds it. The body's word is the link's fourth, which only the constructors
    /// write (never held), so it is read from the image.
    pub fn bodies(&self, image: &Mem) -> Vec<u32> {
        let mut bodies: Vec<u32> =
            self.listed.iter().map(|&link| image.u32(link + BODY_AT)).filter(|&body| body != 0).collect();
        bodies.sort_unstable();
        bodies.dedup();
        bodies
    }

    /// Whether `head` is a cell's list head: one of a known link block's.
    pub fn is_cell(&self, head: u32) -> bool {
        let blocks = self.blocks.borrow();
        let k = blocks.partition_point(|&b| b <= head);
        k > 0 && {
            let offset = head - blocks[k - 1];
            offset < HEADS * RECORD && offset.is_multiple_of(RECORD)
        }
    }

    /// A link block `LookupTwin` built (its first head): registered with its heads as the constructors leave them
    /// (zero), held from then; nothing of it is written to the image.
    pub fn add_block(&self, block: u32) {
        {
            let mut blocks = self.blocks.borrow_mut();
            if let Err(k) = blocks.binary_search(&block) {
                blocks.insert(k, block);
            }
        }
        let mut records = self.records.borrow_mut();
        for head in (0..HEADS).map(|k| block + RECORD * k) {
            records.insert(head, [0; 3]);
        }
    }

    /// Whether the list code that moves the link at `link` to the list `to` (0 for none) runs on the held records: the
    /// list it is in and `to` are cells' (or none), and one of them is a cell or the link is held. Any other list
    /// (the car's connections, the profiler's samples) is the image's.
    pub fn moves(&self, image: &Mem, link: u32, to: u32) -> bool {
        let from = self.word(image, link, 2);
        let cell = |head| head == 0 || self.is_cell(head);
        cell(from) && cell(to) && (from != 0 || to != 0 || self.records.borrow().contains_key(&link))
    }

    /// Word `k` (0 next or first, 1 previous or last, 2 the cell or the count) of the record at `at`.
    #[inline]
    pub fn word(&self, image: &Mem, at: u32, k: u32) -> u32 {
        match self.records.borrow().get(&at) {
            Some(r) => r[k as usize],
            None => on_image(image, |m| m.u32(at + 4 * k)),
        }
    }

    /// A cell's first link.
    #[inline]
    pub fn first(&self, image: &Mem, cell: u32) -> u32 {
        self.word(image, cell, 0)
    }

    /// A link's next.
    #[inline]
    pub fn next(&self, image: &Mem, link: u32) -> u32 {
        self.word(image, link, 0)
    }

    /// The record at `at` held (lifted from `image` on its first write) with word `k` set to `value`;
    /// a link's first write is its filing, so its body word is captured then too (`item` never reads
    /// it from the image in a step). Heads carry no body.
    fn set(&self, image: &Mem, at: u32, k: u32, value: u32) {
        let mut records = self.records.borrow_mut();
        let r = records.entry(at).or_insert_with(|| {
            let record = on_image(image, |m| [0, 4, 8].map(|o| m.u32(at + o)));
            if !self.is_cell(at) {
                let body = on_image(image, |m| m.u32(at + BODY_AT));
                self.bodies.borrow_mut().insert(at, body);
            }
            record
        });
        r[k as usize] = value;
    }

    /// The records held so far, by address.
    pub fn held(&self) -> Vec<u32> {
        self.records.borrow().keys().copied().collect()
    }

    /// Every held record's words at their addresses, for the frame record's lay-over: the bodies' links
    /// (`body + 0x160`) are the collision words inside the car and wheel spans it reads; the heads lie in heap
    /// blocks outside them and are filtered there. A record never written reads the image's current word.
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        self.records
            .borrow()
            .iter()
            .flat_map(|(&at, r)| r.iter().enumerate().map(move |(k, &w)| (at + 4 * k as u32, w)))
            .collect()
    }

    /// The held records as the list code's store, the image's for the others.
    pub fn view<'a>(&'a self, image: &'a Mem) -> HeldLinks<'a> {
        HeldLinks { links: self, image }
    }

    /// Writes the held records where they differ from the image now: during the boot construction only.
    pub fn lower(&self, mem: &mut Mem) {
        for (&at, r) in self.records.borrow().iter() {
            for (k, &w) in r.iter().enumerate() {
                let word = at + 4 * k as u32;
                if mem.u32(word) != w {
                    mem.set_u32(word, w);
                }
            }
        }
    }

    /// The byte ranges of every registered record, named: the typed state's alone from its registration (the boot's
    /// filed ones from the end of boot, those filed after from their filing).
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut at: Vec<u32> = self.records.borrow().keys().copied().collect();
        at.sort_unstable();
        at.into_iter()
            .map(|at| {
                let name = if self.is_cell(at) { "cell list" } else { "cell link" };
                (at..at + 4 * WORDS, name.to_string())
            })
            .collect()
    }

    /// Every record that can be held: each known block's heads and each link listed at the lift, and those written
    /// since.
    fn records_owned(&self) -> Vec<(u32, &'static str)> {
        let blocks = self.blocks.borrow();
        let heads = blocks.iter().flat_map(|&b| (0..HEADS).map(move |k| (b + RECORD * k, "cell list")));
        let mut all: Vec<_> = heads.chain(self.listed.iter().map(|&l| (l, "cell link"))).collect();
        all.extend(self.records.borrow().keys().map(|&at| (at, "cell link")));
        all.sort_unstable();
        all.dedup_by_key(|(at, _)| *at);
        all
    }

    /// The owned byte ranges, named: the three words of each record [`CellLinks::records_owned`] lists.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        self.records_owned().into_iter().map(|(at, name)| (at..at + 4 * WORDS, name.to_string())).collect()
    }

    /// Deterministic FNV-1a 64-bit hash over blocks, listed links, and held records (sorted by address).
    pub fn words_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mix = |h: &mut u64, w: u32| *h = (*h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
        for &b in self.blocks.borrow().iter() {
            mix(&mut h, b);
        }
        mix(&mut h, 0xffff_ffff);
        for &l in &self.listed {
            mix(&mut h, l);
        }
        mix(&mut h, 0xffff_fffe);
        let mut records: Vec<(u32, [u32; 3])> = self.records.borrow().iter().map(|(&k, &v)| (k, v)).collect();
        records.sort_unstable_by_key(|&(k, _)| k);
        for (at, words) in records {
            mix(&mut h, at);
            for w in words {
                mix(&mut h, w);
            }
        }
        h
    }

    /// [`Self::words_hash`] with the captured body words (each link's `+12` as its registration took it) sorted
    /// by link: the boot digest's links section (`store::digest`). The bound `items` are derived from them.
    pub fn digest_hash(&self) -> u64 {
        let mut h = self.words_hash();
        let mut bodies: Vec<(u32, u32)> = self.bodies.borrow().iter().map(|(&k, &v)| (k, v)).collect();
        bodies.sort_unstable_by_key(|&(k, _)| k);
        h = (h ^ bodies.len() as u64).wrapping_mul(0x0000_0100_0000_01b3);
        for (at, body) in bodies {
            for w in [at, body] {
                h = (h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        h
    }

    /// `lower(lift(image))` of every owned record into an empty image, compared with `mem`: the bytes compared, or the
    /// first that differs.
    pub fn round_trip(mem: &Mem) -> Result<usize, String> {
        let links = Self::lift(mem, &CellTable::lift(mem));
        for (at, _) in links.records_owned() {
            for k in 0..WORDS {
                links.set(mem, at, k, mem.u32(at + 4 * k));
            }
        }
        let mut out = Mem::new();
        for (&at, r) in links.records.borrow().iter() {
            out.set_u32s(at, r);
        }
        compare(mem, &out, &links.owned())
    }
}

/// The first byte of `ranges` that differs between `want` and `got`, or the bytes compared.
fn compare(want: &Mem, got: &Mem, ranges: &[(Range<u32>, String)]) -> Result<usize, String> {
    let mut bytes = 0;
    for (range, name) in ranges {
        let len = (range.end - range.start) as usize;
        let (a, b) = (want.read(range.start, len), got.read(range.start, len));
        if let Some(k) = a.iter().zip(&b).position(|(x, y)| x != y) {
            return Err(format!("{name} at {:#010x}: +{k:#x} differs: {:#04x} vs {:#04x}", range.start, a[k], b[k]));
        }
        bytes += len;
    }
    Ok(bytes)
}

/// The list code's store over the held records ([`CellLinks::view`]).
pub struct HeldLinks<'a> {
    links: &'a CellLinks,
    image: &'a Mem,
}

fn optional(word: u32) -> Option<u32> {
    (word != 0).then_some(word)
}

impl Links for HeldLinks<'_> {
    fn link(&self, at: LinkRef) -> Link {
        let w = |k| optional(self.links.word(self.image, at.addr(), k));
        Link { next: w(0).map(LinkRef::new), prev: w(1).map(LinkRef::new), owner: w(2).map(ListRef::new) }
    }

    fn set_link(&mut self, at: LinkRef, link: Link) {
        self.set_next(at, link.next);
        self.set_prev(at, link.prev);
        self.links.set(self.image, at.addr(), 2, link.owner.map_or(0, ListRef::addr));
    }

    fn set_next(&mut self, at: LinkRef, next: Option<LinkRef>) {
        self.links.set(self.image, at.addr(), 0, next.map_or(0, LinkRef::addr));
    }

    fn set_prev(&mut self, at: LinkRef, prev: Option<LinkRef>) {
        self.links.set(self.image, at.addr(), 1, prev.map_or(0, LinkRef::addr));
    }

    fn list(&self, at: ListRef) -> List {
        let w = |k| self.links.word(self.image, at.addr(), k);
        List { first: optional(w(0)).map(LinkRef::new), last: optional(w(1)).map(LinkRef::new), count: w(2) }
    }

    fn set_list(&mut self, at: ListRef, list: List) {
        let at = at.addr();
        self.links.set(self.image, at, 0, list.first.map_or(0, LinkRef::addr));
        self.links.set(self.image, at, 1, list.last.map_or(0, LinkRef::addr));
        self.links.set(self.image, at, 2, list.count);
    }
}

/// `CBodyLink::Unlink` (0x4e0020, `cell_grid::unlink`) on a list store: the link out of its list, its three words
/// cleared. Returns the eax the original leaves: `previous` when both neighbours exist, the owner otherwise, 0 for an
/// unattached link.
pub fn unlink(store: &mut impl Links, link: u32) -> u32 {
    let at = LinkRef::new(link);
    let current = store.link(at);
    let eax = match (current.owner, current.next.zip(current.prev)) {
        (None, _) => 0,
        (Some(_), Some((_, prev))) => prev.addr(),
        (Some(owner), None) => owner.addr(),
    };
    links::unlink(store, at);
    eax
}

/// `cell_grid::move_to_cell` on a list store: the link out of its cell (its count down), then at the head of `cell`
/// unless it is 0 (`links::append`, the same words).
pub fn move_to_cell(store: &mut impl Links, link: u32, cell: u32) {
    links::append(store, optional(cell).map(ListRef::new), LinkRef::new(link));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of one cell with a block at 0x2004 (heads 0x2004.., count at 0x2000) and three links at 0x3000,
    /// 0x3010, 0x3020 in its first head's list, bodies 0xb0, 0xb1, 0xb2.
    fn image() -> Mem {
        let mut m = Mem::new();
        let grid = 0x1000;
        crate::physics_core::layout::set_cell_grid(&mut m, grid);
        super::super::CellGrid { origin_x: 0.0, origin_y: 0.0, rows: 1, columns: 2, cells: 0x1100 }.store(&mut m, grid);
        m.set_u32s(0x2000, &[0; 0x644 / 4]);
        m.set_u32(0x1100, 0x2004);
        m.set_u32(0x1104, 0);
        m.set_u32s(0x4000, &[0; 4]);
        m.set_u32(0x2000, HEADS);
        let links = [0x3000, 0x3010, 0x3020];
        for (k, &l) in links.iter().enumerate() {
            let next = links.get(k + 1).copied().unwrap_or(0);
            let prev = if k == 0 { 0 } else { links[k - 1] };
            super::super::Link { next, previous: prev, owner: 0x2004, item: 0xb0 + k as u32 }.store(&mut m, l);
        }
        m.set_u32(0x2004, 0x3000);
        m.set_u32(0x2008, 0x3020);
        m.set_u32(0x200c, 3);
        m
    }

    #[test]
    fn a_record_round_trips_and_cells_are_the_blocks_heads() {
        let m = image();
        assert_eq!(CellLinks::round_trip(&m), Ok((100 + 3) * 12));
        let links = CellLinks::lift(&m, &CellTable::lift(&m));
        assert!(links.is_cell(0x2004) && links.is_cell(0x2004 + 99 * 16));
        assert!(!links.is_cell(0x2008) && !links.is_cell(0x2004 + 100 * 16) && !links.is_cell(0x2000));
        assert!(links.moves(&m, 0x3010, 0) && links.moves(&m, 0x4000, 0x2014) && !links.moves(&m, 0x4000, 0));
        assert!(!links.moves(&m, 0x3010, 0x2008) && !links.moves(&m, 0x4000, 0x5000));
        assert_eq!(links.listed, [0x3000, 0x3010, 0x3020]);
    }

    #[test]
    fn the_unlink_eax_is_the_originals() {
        for link in [0x3000, 0x3010, 0x3020, 0x4000] {
            let (mut a, b) = (image(), image());
            let links = CellLinks::lift(&b, &CellTable::lift(&b));
            assert_eq!(unlink(&mut links.view(&b), link), super::super::unlink(&mut a, link), "{link:#x}");
        }
    }
}
