//! The entity lists in typed storage (notes/physics.md "Store seam"): the four state lists' heads and, per linked
//! entity, its links (+0x10/+0x14/+0x18) and, for a parent, its child head, tail and count (+0x48/+0x4c/+0x50).
//! One entry per entity, found by address through a dense sorted address vector (as `Solids::starts`), so stage 2 can
//! turn the address into an index. Lifted from the image where `Typed` lifts (every entity reachable from the four
//! lists and their children), lowered where the words differ.

use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;

use crate::mem::Mem;
use crate::physics_core::layout::globals::{physics, state_of};
use crate::store::Raw;

/// The list words a step reads and writes: the state lists' heads and every linked entity's links and child lists.
/// `Mem` implements it on the image (the boot and the per-call path); the held views route held words to
/// [`EntityLists`] and the rest to the image, so one sequence function runs on both.
pub trait EntityListStore: Raw {
    /// The list word at `at` as a step leaves it: the held lists' where it is one of theirs, else the image's.
    fn list_word(&self, at: u32) -> u32;
    /// Stores the list word at `at`: into the held lists where it is one of theirs, else into the image.
    fn set_list_word(&mut self, at: u32, value: u32);
}

impl EntityListStore for Mem {
    #[inline]
    fn list_word(&self, at: u32) -> u32 {
        self.u32(at)
    }
    #[inline]
    fn set_list_word(&mut self, at: u32, value: u32) {
        self.set_u32(at, value)
    }
}

/// The state lists' offsets from the state, in the order the heads are held: +0x450 bodies, +0x460, +0x470 walls,
/// +0x480 end step.
const LIST_OFFSETS: [u32; 4] = [0x450, 0x460, 0x470, 0x480];
/// The link words of an entity: next (+0x10), previous (+0x14), list (+0x18).
const LINK_OFFSETS: [u32; 3] = [0x10, 0x14, 0x18];
/// The child list words of a parent: head (+0x48), tail (+0x4c), count (+0x50).
const CHILD_OFFSETS: [u32; 3] = [0x48, 0x4c, 0x50];
/// An entity's held words, in this order: its links, then its child list.
const WORD_OFFSETS: [u32; 6] = [0x10, 0x14, 0x18, 0x48, 0x4c, 0x50];
/// The furthest held word from an entity's address.
const LAST_WORD: u32 = 0x50;

/// The index in an entry's words of the word `off` bytes into the entity.
fn word_slot(off: u32) -> Option<usize> {
    WORD_OFFSETS.iter().position(|&o| o == off)
}

/// An entity in typed storage: its address and its six list words, as held and as the image holds them (as lifted,
/// then as last lowered). `dirty` is whether a word was stored since the lift or the last lower.
#[derive(Clone, Debug)]
struct HeldEntry {
    at: u32,
    words: Cell<[u32; 6]>,
    lifted: Cell<[u32; 6]>,
    dirty: Cell<bool>,
}

impl PartialEq for HeldEntry {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.words.get()) == (other.at, other.words.get())
    }
}

impl HeldEntry {
    fn lift(mem: &Mem, at: u32) -> Self {
        let words = WORD_OFFSETS.map(|off| mem.u32(at + off));
        HeldEntry { at, words: Cell::new(words), lifted: Cell::new(words), dirty: Cell::new(false) }
    }

    /// Writes back the words that differ from the image's copy.
    fn lower(&self, mem: &mut Mem) {
        if !self.dirty.take() {
            return;
        }
        let (words, image) = (self.words.get(), self.lifted.get());
        for (k, off) in WORD_OFFSETS.into_iter().enumerate() {
            if words[k] != image[k] {
                mem.set_u32(self.at + off, words[k]);
            }
        }
        self.lifted.set(words);
    }
}

/// Every entity of the list starting at `node`, into `seen` and `parents` (whose child lists are walked next).
fn walk(mem: &Mem, mut node: u32, seen: &mut HashSet<u32>, parents: &mut Vec<u32>) {
    while node != 0 && seen.insert(node) {
        parents.push(node);
        node = mem.u32(node + LINK_OFFSETS[0]);
    }
}

/// The entity lists: the state whose lists they are, the four heads (head, tail, count; the flag word stays in the
/// image) and one entry per linked entity, sorted by address with the dense starts for the lookup.
#[derive(Clone, Debug, Default)]
pub struct EntityLists {
    state: u32,
    heads: Cell<[[u32; 3]; 4]>,
    lifted_heads: Cell<[[u32; 3]; 4]>,
    entries: Vec<HeldEntry>,
    /// Each entry's address, in the same order: the binary search probes these dense words.
    starts: Vec<u32>,
}

impl PartialEq for EntityLists {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state && self.heads.get() == other.heads.get() && self.entries == other.entries
    }
}

impl EntityLists {
    /// Every entity reachable from the four state lists and their children, each address once, with the heads.
    pub fn lift(mem: &Mem) -> Self {
        let state = state_of(mem, physics(mem));
        if state == 0 {
            return EntityLists::default();
        }
        let heads = LIST_OFFSETS.map(|off| [0, 4, 8].map(|k| mem.u32(state + off + k)));
        let (mut seen, mut parents) = (HashSet::new(), Vec::new());
        for off in LIST_OFFSETS {
            walk(mem, mem.u32(state + off), &mut seen, &mut parents);
        }
        while let Some(parent) = parents.pop() {
            walk(mem, mem.u32(parent + CHILD_OFFSETS[0]), &mut seen, &mut parents);
        }
        let mut found: Vec<u32> = seen.into_iter().collect();
        found.sort_unstable();
        let entries: Vec<HeldEntry> = found.iter().map(|&at| HeldEntry::lift(mem, at)).collect();
        EntityLists { state, heads: Cell::new(heads), lifted_heads: Cell::new(heads), entries, starts: found }
    }

    /// Writes back the heads and the entries' words that differ from the image's copy.
    pub fn lower(&self, mem: &mut Mem) {
        let (heads, image) = (self.heads.get(), self.lifted_heads.get());
        for (l, off) in LIST_OFFSETS.into_iter().enumerate() {
            for k in 0..3 {
                if heads[l][k] != image[l][k] {
                    mem.set_u32(self.state + off + 4 * k as u32, heads[l][k]);
                }
            }
        }
        self.lifted_heads.set(heads);
        for e in &self.entries {
            e.lower(mem);
        }
    }

    /// Every owned byte range, named: the four lists' head, tail and count, and per entry its links and its child
    /// head, tail and count. The flag words and the image's other words stay in the image.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        if self.state == 0 {
            return Vec::new();
        }
        let names = ["bodies list", "sleeping list", "walls list", "end-step list"];
        let heads = LIST_OFFSETS
            .iter()
            .zip(names)
            .map(|(&off, name)| (self.state + off..self.state + off + 12, format!("{name} head")));
        let entries = self.entries.iter().flat_map(|e| {
            [
                (e.at + LINK_OFFSETS[0]..e.at + LINK_OFFSETS[0] + 12, format!("entity {:#x} links", e.at)),
                (e.at + CHILD_OFFSETS[0]..e.at + CHILD_OFFSETS[0] + 12, format!("entity {:#x} children", e.at)),
            ]
        });
        heads.chain(entries).collect()
    }

    /// The held entry at `at` (its address).
    #[inline]
    fn held(&self, at: u32) -> Option<&HeldEntry> {
        self.starts.binary_search(&at).ok().map(|k| &self.entries[k])
    }

    /// The state list head word at `at`: (list, word) when `at` is a list's head, tail or count.
    fn head_slot(&self, at: u32) -> Option<(usize, usize)> {
        if self.state == 0 || !at.is_multiple_of(4) {
            return None;
        }
        LIST_OFFSETS.iter().enumerate().find_map(|(l, &off)| {
            let base = self.state + off;
            (base..base + 12).contains(&at).then(|| (l, ((at - base) / 4) as usize))
        })
    }

    /// The entry holding the word at `at` and the word's index in it: the last entity at or below `at` whose list
    /// words include `at`.
    fn word_at(&self, at: u32) -> Option<(&HeldEntry, usize)> {
        let k = self.starts.partition_point(|&start| start <= at).checked_sub(1)?;
        let entry = &self.entries[k];
        let off = at - entry.at;
        (off <= LAST_WORD).then(|| word_slot(off)).flatten().map(|slot| (entry, slot))
    }

    /// The word at `at` where it is a held list word (a state list's head, tail or count, or an entry's links or
    /// child words); `None` elsewhere.
    pub fn read(&self, at: u32) -> Option<u32> {
        if let Some((l, k)) = self.head_slot(at) {
            return Some(self.heads.get()[l][k]);
        }
        self.word_at(at).map(|(entry, slot)| entry.words.get()[slot])
    }

    /// Stores the word at `at` where it is a held list word; false otherwise.
    pub fn write(&self, at: u32, value: u32) -> bool {
        if let Some((l, k)) = self.head_slot(at) {
            let mut heads = self.heads.get();
            heads[l][k] = value;
            self.heads.set(heads);
            return true;
        }
        let Some((entry, slot)) = self.word_at(at) else {
            return false;
        };
        let mut words = entry.words.get();
        words[slot] = value;
        entry.words.set(words);
        entry.dirty.set(true);
        true
    }

    /// The head of the bodies list (+0x450) of `state`.
    pub fn bodies_head(&self, state: u32) -> Option<u32> {
        (state == self.state).then(|| self.heads.get()[0][0])
    }

    /// The head of the end-step list (+0x480) of `state`.
    pub fn second_head(&self, state: u32) -> Option<u32> {
        (state == self.state).then(|| self.heads.get()[3][0])
    }

    /// The entity after `node` in its list (its link's next, +0x10).
    pub fn node_next(&self, node: u32) -> Option<u32> {
        Some(self.held(node)?.words.get()[0])
    }

    /// The first child of `node` (its child head, +0x48).
    pub fn first_child(&self, node: u32) -> Option<u32> {
        Some(self.held(node)?.words.get()[3])
    }

    /// The child after `child` in its parent's list (its link's next, +0x10).
    pub fn next_sibling(&self, child: u32) -> Option<u32> {
        self.node_next(child)
    }

    /// FNV-1a 64-bit hash over the list heads and every entry's link words.
    pub fn words_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mix = |h: &mut u64, w: u32| *h = (*h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
        mix(&mut h, self.state);
        for head in self.heads.get() {
            for w in head {
                mix(&mut h, w);
            }
        }
        for e in &self.entries {
            mix(&mut h, e.at);
            for w in e.words.get() {
                mix(&mut h, w);
            }
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics_core::layout::lists::push_item;
    use crate::physics_core::layout::PHYSICS_GLOBAL;

    /// A lifted state with two bodies and one wall, as the boot leaves them.
    fn lifted_two_bodies() -> (Mem, u32, u32, u32, u32) {
        let (physics_at, state, a, b, w) = (0x30000, 0x31000, 0x20000, 0x21000, 0x22000);
        let mut mem = Mem::new();
        mem.map(PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(PHYSICS_GLOBAL, physics_at);
        mem.map(physics_at, &[0; 0x24]);
        mem.set_u32(physics_at + 0x20, state);
        mem.map(state, &[0; 0x490]);
        for at in [a, b, w] {
            mem.map(at, &[0; 0x60]);
        }
        let bodies = state + LIST_OFFSETS[0];
        push_item(&mut mem, bodies, a);
        push_item(&mut mem, bodies, b);
        push_item(&mut mem, state + LIST_OFFSETS[2], w);
        (mem, state, a, b, w)
    }

    #[test]
    fn lift_lower_round_trip_keeps_the_image() {
        let (mut mem, state, a, b, _w) = lifted_two_bodies();
        let heads = [mem.u32(state + LIST_OFFSETS[0]), mem.u32(a + 0x10), mem.u32(b + 0x10)];
        let lists = EntityLists::lift(&mem);
        assert_eq!(lists.bodies_head(state), Some(a));
        assert_eq!(lists.node_next(a), Some(b));
        assert_eq!(lists.node_next(b), Some(0));
        assert_eq!(lists.second_head(state), Some(0));
        lists.lower(&mut mem);
        assert_eq!(mem.u32(state + LIST_OFFSETS[0]), heads[0]);
        assert_eq!(mem.u32(a + 0x10), heads[1]);
        assert_eq!(mem.u32(b + 0x10), heads[2]);
    }

    #[test]
    fn held_writes_lower_only_the_changed_words() {
        let (mut mem, state, a, b, _) = lifted_two_bodies();
        let lists = EntityLists::lift(&mem);
        assert!(lists.write(state + LIST_OFFSETS[0], b));
        assert!(lists.write(a + LINK_OFFSETS[0], 0));
        assert!(!lists.write(0x12345, 1));
        lists.lower(&mut mem);
        assert_eq!(mem.u32(state + LIST_OFFSETS[0]), b);
        assert_eq!(mem.u32(a + LINK_OFFSETS[0]), 0);
    }

    #[test]
    fn owned_names_every_held_word() {
        let (mem, state, a, b, w) = lifted_two_bodies();
        let lists = EntityLists::lift(&mem);
        let owned = lists.owned();
        // Four state lists (head, tail, count each) and three entities (links and children each).
        assert_eq!(owned.len(), 4 + 3 * 2);
        for (range, _) in &owned {
            assert!(
                range.start == state + LIST_OFFSETS[0]
                    || range.start == state + LIST_OFFSETS[1]
                    || range.start == state + LIST_OFFSETS[2]
                    || range.start == state + LIST_OFFSETS[3]
                    || range.start == a + 0x10
                    || range.start == b + 0x10
                    || range.start == w + 0x10
                    || range.start == a + 0x48
                    || range.start == b + 0x48
                    || range.start == w + 0x48
            );
        }
    }
}
