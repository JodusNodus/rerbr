//! One entity table for the solids and the lists: every entity reachable from the four state lists and their
//! children, sorted by address, with the car's solids found first. `EntityId` is an entry's position. Per entry: the
//! address, the kind (`kind_of`, lifted once), the six list words, the parent (+0x44, every entry) and the owner
//! (+0x3d0, hinged and mounted bodies only) as ids, and, for a solid, its held words. The car's hinged slots
//! (car+0x480..+0x48c) are held as ids too. One search per address answers both.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::kind::{kind_of, Body, Kind};
use crate::car_body::layout::{hinged_slot, mounted_slot, wheel_list_at};
use crate::mem::Mem;
use crate::physics_core::layout::{physics, state_of};
use crate::rigid_body::layout::{HeldSolid, OwnTable, HINGED_OWN, MOUNTED_OWN};

/// An entity's index in the table: its position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub u32);

impl EntityId {
    #[inline]
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// The state lists' offsets from the state, in the order the heads are held: +0x450 bodies, +0x460, +0x470 walls,
/// +0x480 end step.
const LIST_OFFSETS: [u32; 4] = [0x450, 0x460, 0x470, 0x480];
/// An entity's held list words, in this order: its links (+0x10/+0x14/+0x18), then its child head, tail and count
/// (+0x48/+0x4c/+0x50).
const WORD_OFFSETS: [u32; 6] = [0x10, 0x14, 0x18, 0x48, 0x4c, 0x50];
/// The furthest held list word from an entity's address.
const LAST_WORD: u32 = 0x50;

/// An entity's parent link (+0x44, every entry) and owner link (+0x3d0, hinged and mounted bodies only).
const PARENT_AT: u32 = 0x44;
const OWNER_AT: u32 = 0x3D0;
/// The car's hinged slots (car+0x480 + 4 i, four tags).
const HINGED_SLOTS_AT: u32 = 0x480;
const HINGED_SLOTS: u32 = 4;

/// The index in an entry's list words of the word `off` bytes into the entity.
fn list_slot(off: u32) -> Option<usize> {
    WORD_OFFSETS.iter().position(|&o| o == off)
}

/// Whether `kind` holds an owner link (+0x3d0): hinged and mounted bodies only.
fn has_owner(kind: Kind) -> bool {
    matches!(kind, Kind::Body(Body::Hinged | Body::Mounted))
}

/// An entity in typed storage: its address and kind, its six list words as held and as the image holds them, and its
/// An entity in typed storage: its address and kind, its six list words as held and as the image holds them, its
/// parent (+0x44, every entry) and owner (+0x3d0, hinged and mounted only) as ids with their lifted copies, and its
/// solid's held words when it is one. `lists_dirty` is whether a list word was stored since the lift or the last
/// lower, `rel_dirty` whether a relation was.
#[derive(Clone, Debug)]
struct Entity {
    at: u32,
    kind: Kind,
    lists: Cell<[u32; 6]>,
    lifted: Cell<[u32; 6]>,
    lists_dirty: Cell<bool>,
    parent: Cell<Option<EntityId>>,
    parent_lifted: Cell<Option<EntityId>>,
    owner: Cell<Option<EntityId>>,
    owner_lifted: Cell<Option<EntityId>>,
    rel_dirty: Cell<bool>,
    solid: Option<HeldSolid>,
}

impl PartialEq for Entity {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.kind, self.lists.get(), self.parent.get(), self.owner.get(), self.solid.as_ref())
            == (other.at, other.kind, other.lists.get(), other.parent.get(), other.owner.get(), other.solid.as_ref())
    }
}

impl Entity {
    /// The bytes from `at` another entity's words cannot be in: a solid's object, else the list words.
    fn extent(&self) -> u32 {
        self.solid.as_ref().map_or(LAST_WORD + 4, |s| s.size())
    }
}

/// Every entity of the list starting at `node`, into `seen` and `parents` (whose child lists are walked next).
fn walk(mem: &Mem, mut node: u32, seen: &mut HashSet<u32>, parents: &mut Vec<u32>) {
    while node != 0 && seen.insert(node) {
        parents.push(node);
        node = mem.u32(node + 0x10);
    }
}

/// Whether the kind holds a solid's words.
fn is_solid(kind: Kind) -> bool {
    matches!(kind, Kind::Body(Body::Car | Body::Solid | Body::Hinged | Body::Mounted | Body::Wheel))
}

/// The own table for a kind with own words beyond its solid's.
fn own_of(kind: Kind) -> Option<&'static OwnTable> {
    match kind {
        Kind::Body(Body::Hinged) => Some(&HINGED_OWN),
        Kind::Body(Body::Mounted) => Some(&MOUNTED_OWN),
        _ => None,
    }
}

/// One entity table: the state whose lists they are, the four heads and one entry per entity, sorted by address with
/// the dense starts for the lookup, and the car's solid ids for the fast path.
#[derive(Clone, Debug, Default)]
pub struct Entities {
    state: u32,
    heads: Cell<[[u32; 3]; 4]>,
    lifted_heads: Cell<[[u32; 3]; 4]>,
    entries: Vec<Entity>,
    /// Each entry's address, in the same order: the binary search probes these dense words.
    starts: Vec<u32>,
    /// The car's solids, resolved at the lift (start, end, id), sorted by address: the lookup binary-searches this
    /// dense table before the search over the rest, so a car word never probes the thousands of props.
    car: Vec<(u32, u32, EntityId)>,
    /// From the first car's start to the last one's end: words outside it skip the car's table.
    car_range: Range<u32>,
    /// From the lowest held solid span's start to the highest one's end: most words a store asks for are outside it.
    bounds: Range<u32>,
    /// From the first entry's address to the last one's end: words outside it are no entry's.
    range: Range<u32>,
    /// The car whose hinged slots are held (car+0x480..+0x490), 0 for none.
    car_addr: u32,
    /// The car's hinged slots as ids, with their lifted copy.
    hinged: Cell<[Option<EntityId>; 4]>,
    hinged_lifted: Cell<[Option<EntityId>; 4]>,
    hinged_dirty: Cell<bool>,
    /// The entry the last word found was in: runs read and write one entry's words in a row.
    last: Cell<usize>,
    /// The gap between two entries the last word not found was in.
    gap: Cell<(u32, u32)>,
}

impl PartialEq for Entities {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state
            && self.heads.get() == other.heads.get()
            && self.car_addr == other.car_addr
            && self.hinged.get() == other.hinged.get()
            && self.entries == other.entries
    }
}

impl Entities {
    /// Every entity reachable from the four state lists and their children, plus the car's solids, each address once,
    /// with the heads. The kind is lifted once per entity; a solid's held words with it.
    pub fn lift(mem: &Mem, car: u32) -> Self {
        let state = state_of(mem, physics(mem));
        let heads =
            if state == 0 { [[0; 3]; 4] } else { LIST_OFFSETS.map(|off| [0, 4, 8].map(|k| mem.u32(state + off + k))) };
        let (mut seen, mut parents) = (HashSet::new(), Vec::new());
        if state != 0 {
            for off in LIST_OFFSETS {
                walk(mem, mem.u32(state + off), &mut seen, &mut parents);
            }
            while let Some(parent) = parents.pop() {
                walk(mem, mem.u32(parent + 0x48), &mut seen, &mut parents);
            }
        }
        // The car's solids with the names their owned ranges carry, each address once (its first name).
        let mut car_names: HashMap<u32, (&'static str, Option<&'static OwnTable>)> = HashMap::new();
        let mut name = |at: u32, name: &'static str, own: Option<&'static OwnTable>| {
            if at != 0 {
                car_names.entry(at).or_insert((name, own));
            }
        };
        if car != 0 {
            name(car, "car solid", None);
            for k in 0..4 {
                let wheels = ["wheel0 solid", "wheel1 solid", "wheel2 solid", "wheel3 solid"];
                let hinged = ["hinged0 solid", "hinged1 solid", "hinged2 solid", "hinged3 solid"];
                name(mem.u32(wheel_list_at(car, k)), wheels[k as usize], None);
                name(mem.u32(hinged_slot(car, k)), hinged[k as usize], Some(&HINGED_OWN));
            }
            for k in 0..3 {
                let mounted = ["mounted0 solid", "mounted1 solid", "mounted2 solid"];
                name(mem.u32(mounted_slot(car, k)), mounted[k as usize], Some(&MOUNTED_OWN));
            }
        }
        let mut found: Vec<u32> = seen.into_iter().chain(car_names.keys().copied()).collect();
        found.sort_unstable();
        found.dedup();
        let entries: Vec<Entity> = found
            .into_iter()
            .map(|at| {
                let kind = kind_of(mem, at);
                let lists = WORD_OFFSETS.map(|off| mem.u32(at + off));
                let solid = is_solid(kind).then(|| {
                    let (name, own) = car_names.get(&at).copied().unwrap_or(("prop solid", own_of(kind)));
                    HeldSolid::lift(mem, at, name, own)
                });
                Entity {
                    at,
                    kind,
                    lists: Cell::new(lists),
                    lifted: Cell::new(lists),
                    lists_dirty: Cell::new(false),
                    parent: Cell::new(None),
                    parent_lifted: Cell::new(None),
                    owner: Cell::new(None),
                    owner_lifted: Cell::new(None),
                    rel_dirty: Cell::new(false),
                    solid,
                }
            })
            .collect();
        // Two solids never overlap; the entries stay sorted.
        debug_assert!(entries.windows(2).all(|w| w[0].at < w[1].at));
        let starts: Vec<u32> = entries.iter().map(|e| e.at).collect();
        let id_of = |at: u32| -> Option<EntityId> { starts.binary_search(&at).ok().map(|k| EntityId(k as u32)) };
        // Relations as ids: the parent (+0x44, every entry) and the owner (+0x3d0, hinged and mounted only).
        // An address that is not in the table is a bug: the table holds every reachable entity.
        for e in &entries {
            let parent = mem.u32(e.at + PARENT_AT);
            let parent_id = if parent == 0 {
                None
            } else {
                Some(id_of(parent).unwrap_or_else(|| panic!("parent {parent:#x} of entity {:#x} not in table", e.at)))
            };
            e.parent.set(parent_id);
            e.parent_lifted.set(parent_id);
            let owner_id = if has_owner(e.kind) {
                let owner = mem.u32(e.at + OWNER_AT);
                if owner == 0 {
                    None
                } else {
                    Some(id_of(owner).unwrap_or_else(|| panic!("owner {owner:#x} of entity {:#x} not in table", e.at)))
                }
            } else {
                None
            };
            e.owner.set(owner_id);
            e.owner_lifted.set(owner_id);
        }
        // The car's hinged slots as ids (car+0x480..+0x48c), for naming and for the held slots.
        let hinged_ids: [Option<EntityId>; 4] = if car != 0 {
            std::array::from_fn(|k| {
                let slot = mem.u32(hinged_slot(car, k as u32));
                if slot == 0 {
                    None
                } else {
                    Some(
                        id_of(slot).unwrap_or_else(|| panic!("hinged slot {k} {slot:#x} of car {car:#x} not in table")),
                    )
                }
            })
        } else {
            [None; 4]
        };
        // The car's solids resolved to ids with their extents, sorted by address.
        let mut car_ids: Vec<_> = car_names
            .keys()
            .map(|&at| {
                let k = entries.partition_point(|e| e.at < at);
                (at, at + entries[k].extent(), EntityId(k as u32))
            })
            .collect();
        car_ids.sort_unstable();
        let car_range = match (car_ids.first(), car_ids.last()) {
            (Some(&(lo, _, _)), Some(&(_, hi, _))) => lo..hi,
            _ => 0..0,
        };
        let bounds = {
            let mut lo = u32::MAX;
            let mut hi = 0;
            for e in &entries {
                if let Some(s) = &e.solid {
                    // The held span's start (as `rigid_body::layout::typed::HELD`'s): most words a store asks for lie
                    // outside every span.
                    lo = lo.min(e.at + 0x100);
                    hi = hi.max(e.at + s.size());
                }
            }
            if hi > lo {
                lo..hi
            } else {
                0..0
            }
        };
        let range = match (entries.first(), entries.last()) {
            (Some(lo), Some(hi)) => lo.at..hi.at + hi.extent(),
            _ => 0..0,
        };
        Entities {
            state,
            heads: Cell::new(heads),
            lifted_heads: Cell::new(heads),
            entries,
            starts,
            car: car_ids,
            car_range,
            bounds,
            range,
            car_addr: car,
            hinged: Cell::new(hinged_ids),
            hinged_lifted: Cell::new(hinged_ids),
            hinged_dirty: Cell::new(false),
            last: Cell::new(0),
            gap: Cell::new((0, 0)),
        }
    }

    /// Writes back the heads, the relations and the hinged slots that differ, and the entries' words.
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
        if self.hinged_dirty.take() {
            let (slots, lifted) = (self.hinged.get(), self.hinged_lifted.get());
            for k in 0..HINGED_SLOTS {
                if slots[k as usize] != lifted[k as usize] {
                    let at = hinged_slot(self.car_addr, k);
                    mem.set_u32(at, slots[k as usize].map_or(0, |id| self.address(id)));
                }
            }
            self.hinged_lifted.set(slots);
        }
        for e in &self.entries {
            if e.lists_dirty.take() {
                let (words, lifted) = (e.lists.get(), e.lifted.get());
                for (k, off) in WORD_OFFSETS.into_iter().enumerate() {
                    if words[k] != lifted[k] {
                        mem.set_u32(e.at + off, words[k]);
                    }
                }
                e.lifted.set(words);
            }
            if e.rel_dirty.take() {
                let (parent, parent_image) = (e.parent.get(), e.parent_lifted.get());
                if parent != parent_image {
                    mem.set_u32(e.at + PARENT_AT, parent.map_or(0, |id| self.address(id)));
                    e.parent_lifted.set(parent);
                }
                let (owner, owner_image) = (e.owner.get(), e.owner_lifted.get());
                if owner != owner_image {
                    mem.set_u32(e.at + OWNER_AT, owner.map_or(0, |id| self.address(id)));
                    e.owner_lifted.set(owner);
                }
            }
            if let Some(s) = &e.solid {
                s.lower(mem, true);
            }
        }
    }

    /// Every owned byte range, named: the four lists' head, tail and count, per entry its links, its child head,
    /// tail and count, its parent and (for hinged and mounted bodies) its owner, the car's hinged slots, and a solid's
    /// named words.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut out = Vec::new();
        if self.state != 0 {
            let names = ["bodies list", "sleeping list", "walls list", "end-step list"];
            out.extend(
                LIST_OFFSETS
                    .iter()
                    .zip(names)
                    .map(|(&off, name)| (self.state + off..self.state + off + 12, format!("{name} head"))),
            );
        }
        for e in &self.entries {
            out.push((e.at + 0x10..e.at + 0x10 + 12, format!("entity {:#x} links", e.at)));
            out.push((e.at + 0x48..e.at + 0x48 + 12, format!("entity {:#x} children", e.at)));
            out.push((e.at + PARENT_AT..e.at + PARENT_AT + 4, format!("entity {:#x} parent", e.at)));
            if has_owner(e.kind) {
                out.push((e.at + OWNER_AT..e.at + OWNER_AT + 4, format!("entity {:#x} owner", e.at)));
            }
            if let Some(s) = &e.solid {
                use crate::store::Object;
                let fields = crate::rigid_body::layout::Solid::FIELDS.iter().chain(s.own_fields());
                out.extend(fields.map(|f| (e.at + f.at..e.at + f.at + f.len, format!("{} {}", s.name, f.name))));
            }
        }
        if self.car_addr != 0 {
            out.push((
                self.car_addr + HINGED_SLOTS_AT..self.car_addr + HINGED_SLOTS_AT + 4 * HINGED_SLOTS,
                "car hinged slots".to_string(),
            ));
        }
        out
    }

    /// FNV-1a 64-bit hash over the heads, the hinged slots and every entry's address, list words, relations and
    /// solid words.
    pub fn words_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |w: u32| h = (h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
        mix(self.state);
        mix(self.car_addr);
        self.heads.get().into_iter().flatten().for_each(&mut mix);
        self.hinged.get().into_iter().for_each(|id| mix(id.map_or(u32::MAX, |id| id.0)));
        for e in &self.entries {
            mix(e.at);
            e.lists.get().into_iter().for_each(&mut mix);
            mix(e.parent.get().map_or(u32::MAX, |id| id.0));
            mix(e.owner.get().map_or(u32::MAX, |id| id.0));
            if let Some(s) = &e.solid {
                s.for_each_word(&mut mix);
            }
        }
        h
    }

    /// The id of the entity at `at`.
    pub fn id(&self, at: u32) -> Option<EntityId> {
        self.starts.binary_search(&at).ok().map(|k| EntityId(k as u32))
    }

    /// The address of `id`.
    pub fn address(&self, id: EntityId) -> u32 {
        self.entries[id.index()].at
    }

    /// The kind of `id`.
    pub fn kind(&self, id: EntityId) -> Kind {
        self.entries[id.index()].kind
    }

    /// The parent of `id` (+0x44, every entry) as an id, or None.
    pub fn parent(&self, id: EntityId) -> Option<EntityId> {
        self.entries[id.index()].parent.get()
    }

    /// Stores the parent of `id` (+0x44).
    pub fn set_parent(&self, id: EntityId, parent: Option<EntityId>) {
        let e = &self.entries[id.index()];
        e.parent.set(parent);
        e.rel_dirty.set(true);
    }

    /// The owner of `id` (+0x3d0, hinged and mounted only) as an id, or None.
    pub fn owner(&self, id: EntityId) -> Option<EntityId> {
        self.entries[id.index()].owner.get()
    }

    /// Stores the owner of `id` (+0x3d0).
    pub fn set_owner(&self, id: EntityId, owner: Option<EntityId>) {
        let e = &self.entries[id.index()];
        e.owner.set(owner);
        e.rel_dirty.set(true);
    }

    /// The typed state of the solid `id`, without a search.
    pub fn solid(&self, id: EntityId) -> Option<&HeldSolid> {
        self.entries.get(id.index()).and_then(|e| e.solid.as_ref())
    }

    /// The hinged slot `i` (car+0x480 + 4 i) as an id, or None.
    pub fn hinged_slot(&self, i: u32) -> Option<EntityId> {
        self.hinged.get()[i as usize]
    }

    /// Stores the hinged slot `i` (car+0x480 + 4 i).
    pub fn set_hinged_slot(&self, i: u32, body: Option<EntityId>) {
        let mut slots = self.hinged.get();
        slots[i as usize] = body;
        self.hinged.set(slots);
        self.hinged_dirty.set(true);
    }

    /// The entry holding `at` (whose extent covers it): the entry found last first, then the car's entries,
    /// then the last entry at or below `at`. Runs hit the first check; car words miss it and hit the car's.
    #[inline(always)]
    fn find(&self, at: u32) -> Option<(&Entity, u32)> {
        if !self.range.contains(&at) {
            return None;
        }
        if let Some(e) = self.entries.get(self.last.get()) {
            let off = at.wrapping_sub(e.at);
            if off < e.extent() {
                return Some((e, off));
            }
        }
        let (start, end) = self.gap.get();
        if (start..end).contains(&at) {
            return None;
        }
        if !self.car_range.contains(&at) {
            return self.search(at);
        }
        let next = self.car.partition_point(|&(start, _, _)| start <= at);
        if let Some(&(_, end, id)) = self.car[..next].last() {
            if at < end {
                let e = &self.entries[id.index()];
                let off = at - e.at;
                // The solid's last stays for solid words (runs); list words leave it.
                if off >= 0x100 {
                    self.last.set(id.index());
                }
                return Some((e, off));
            }
        }
        self.search(at)
    }

    /// [`Entities::find`] past the car's entries: the last entry at or below `at` is the only one whose extent can
    /// hold it.
    #[inline(never)]
    fn search(&self, at: u32) -> Option<(&Entity, u32)> {
        let next = self.starts.partition_point(|&start| start <= at);
        let found = next.checked_sub(1).map(|k| (k, &self.entries[k])).filter(|(_, e)| at - e.at < e.extent());
        let Some((k, e)) = found else {
            let start = next.checked_sub(1).map_or(self.range.start, |k| self.entries[k].at + self.entries[k].extent());
            let end = self.entries.get(next).map_or(self.range.end, |e| e.at);
            self.gap.set((start, end));
            return None;
        };
        let off = at - e.at;
        if off >= 0x100 {
            self.last.set(k);
        }
        Some((e, off))
    }

    /// Whether the `len` bytes from `at` reach a held solid span: a block that does not is the image's.
    #[inline]
    pub fn reaches(&self, at: u32, len: u32) -> bool {
        at < self.bounds.end && at.saturating_add(len) > self.bounds.start
    }

    /// The state list head word at `at`: (list, word) when `at` is a list's head, tail or count.
    #[inline(always)]
    fn head_slot(&self, at: u32) -> Option<(usize, usize)> {
        // The four heads span state+0x450..state+0x48c: words outside it are no head.
        if self.state == 0 || at.wrapping_sub(self.state + 0x450) >= 0x3c || !at.is_multiple_of(4) {
            return None;
        }
        LIST_OFFSETS.iter().enumerate().find_map(|(l, &off)| {
            let base = self.state + off;
            (base..base + 12).contains(&at).then(|| (l, ((at - base) / 4) as usize))
        })
    }

    fn hinged_index(&self, at: u32) -> Option<u32> {
        if self.car_addr == 0 || !at.is_multiple_of(4) {
            return None;
        }
        let off = at.wrapping_sub(self.car_addr + HINGED_SLOTS_AT);
        (off < 4 * HINGED_SLOTS).then_some(off / 4)
    }

    /// The held word at `at`: a hinged slot, an entry's parent or owner, list word, solid's named word or list head.
    pub fn read(&self, at: u32) -> Option<u32> {
        if let Some(i) = self.hinged_index(at) {
            return Some(self.hinged.get()[i as usize].map_or(0, |id| self.address(id)));
        }
        if let Some((e, off)) = self.find(at) {
            if off == PARENT_AT {
                return Some(e.parent.get().map_or(0, |id| self.address(id)));
            }
            if off == OWNER_AT && has_owner(e.kind) {
                return Some(e.owner.get().map_or(0, |id| self.address(id)));
            }
            if off >= 0x100 {
                return e.solid.as_ref()?.word(off);
            }
            return list_slot(off).map(|slot| e.lists.get()[slot]);
        }
        let (l, k) = self.head_slot(at)?;
        Some(self.heads.get()[l][k])
    }

    /// Stores the held word at `at`; false where no held word is. A relation address that is not in the table
    /// is a bug (the table holds every reachable entity).
    pub fn write(&self, at: u32, value: u32) -> bool {
        if let Some(i) = self.hinged_index(at) {
            let body = if value == 0 {
                None
            } else {
                Some(self.id(value).unwrap_or_else(|| panic!("hinged slot {i} {value:#x} not in table")))
            };
            let mut slots = self.hinged.get();
            slots[i as usize] = body;
            self.hinged.set(slots);
            self.hinged_dirty.set(true);
            return true;
        }
        if let Some((e, off)) = self.find(at) {
            if off == PARENT_AT {
                let parent = if value == 0 {
                    None
                } else {
                    Some(
                        self.id(value)
                            .unwrap_or_else(|| panic!("parent {value:#x} of entity {:#x} not in table", e.at)),
                    )
                };
                e.parent.set(parent);
                e.rel_dirty.set(true);
                return true;
            }
            if off == OWNER_AT && has_owner(e.kind) {
                let owner = if value == 0 {
                    None
                } else {
                    Some(
                        self.id(value).unwrap_or_else(|| panic!("owner {value:#x} of entity {:#x} not in table", e.at)),
                    )
                };
                e.owner.set(owner);
                e.rel_dirty.set(true);
                return true;
            }
            if off >= 0x100 {
                return e.solid.as_ref().is_some_and(|s| s.set_word(off, value));
            }
            let Some(slot) = list_slot(off) else {
                return false;
            };
            let mut words = e.lists.get();
            words[slot] = value;
            e.lists.set(words);
            e.lists_dirty.set(true);
            return true;
        }
        let Some((l, k)) = self.head_slot(at) else {
            return false;
        };
        let mut heads = self.heads.get();
        heads[l][k] = value;
        self.heads.set(heads);
        true
    }

    /// The word at `at` as a step leaves it: a held word's typed state, else `mem`'s.
    #[inline]
    pub fn word(&self, mem: &Mem, at: u32) -> u32 {
        self.read(at).unwrap_or_else(|| mem.u32(at))
    }

    /// Stores the word at `at`: into the held word where one names it, else into `mem`.
    #[inline]
    pub fn set_word(&self, mem: &mut Mem, at: u32, value: u32) {
        if !self.write(at, value) {
            mem.set_u32(at, value)
        }
    }

    /// The `N` words from `at` ([`Entities::word`]), the entry found once. A block no held span reaches is `mem`'s at
    /// once. A span is longer than any block, and two are further apart, so a block that starts outside every span and
    /// ends outside every span touches none.
    #[inline]
    pub fn words<const N: usize>(&self, mem: &Mem, at: u32) -> [u32; N] {
        const { assert!(4 * N < 0x100, "a block reaches past the solid it starts in into the next") };
        // Relations and hinged slots go word by word through the held ids; bulk blocks are solid vectors.
        if self.hinged_index(at).is_some() {
            return std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32)));
        }
        match self.find(at) {
            Some((e, off)) if off == PARENT_AT || (off == OWNER_AT && has_owner(e.kind)) || off < 0x100 => {
                std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32)))
            }
            // Bulk blocks are solid vectors (offsets at or past 0x100): no list word or head lies in one.
            Some((e, off)) => match e.solid.as_ref() {
                Some(s) => std::array::from_fn(|k| {
                    let k = 4 * k as u32;
                    s.word(off + k).unwrap_or_else(|| mem.u32(at.wrapping_add(k)))
                }),
                None => std::array::from_fn(|k| mem.u32(at.wrapping_add(4 * k as u32))),
            },
            None if self.find(at.wrapping_add(4 * (N as u32).saturating_sub(1))).is_none() => mem.u32s(at),
            None => std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32))),
        }
    }

    /// Stores four words from `at` ([`Entities::set_word`]), the entry found once (see [`Entities::words`]).
    #[inline]
    pub fn set_words4(&self, mem: &mut Mem, at: u32, words: [u32; 4]) {
        if self.hinged_index(at).is_some() {
            (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word));
            return;
        }
        match self.find(at) {
            Some((e, off)) if off == PARENT_AT || (off == OWNER_AT && has_owner(e.kind)) || off < 0x100 => {
                (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word));
            }
            // Bulk blocks are solid vectors: no list word or head lies in one.
            Some((e, off)) => match e.solid.as_ref() {
                Some(s) => {
                    for (k, word) in (0..16).step_by(4).zip(words) {
                        if !s.set_word(off + k, word) {
                            mem.set_u32(at.wrapping_add(k), word)
                        }
                    }
                }
                None => (0..16).step_by(4).zip(words).for_each(|(k, word)| mem.set_u32(at.wrapping_add(k), word)),
            },
            None if self.find(at.wrapping_add(12)).is_none() => mem.set_u32s(at, &words),
            None => (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word)),
        }
    }

    /// The typed state of the solid at `at` (its address) while it is held.
    #[inline]
    pub fn held(&self, at: u32) -> Option<&HeldSolid> {
        self.starts.binary_search(&at).ok().and_then(|k| self.entries[k].solid.as_ref())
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
        let k = self.starts.binary_search(&node).ok()?;
        Some(self.entries[k].lists.get()[0])
    }

    /// The first child of `node` (its child head, +0x48).
    pub fn first_child(&self, node: u32) -> Option<u32> {
        let k = self.starts.binary_search(&node).ok()?;
        Some(self.entries[k].lists.get()[3])
    }

    /// The child after `child` in its parent's list (its link's next, +0x10).
    pub fn next_sibling(&self, child: u32) -> Option<u32> {
        self.node_next(child)
    }
}
