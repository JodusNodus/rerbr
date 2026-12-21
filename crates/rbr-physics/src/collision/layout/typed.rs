//! The collision state a step holds typed (`notes/physics.md` "Store seam"): the solver's contact and offset rows with
//! their counts, and the car's grids whole (ids 0-9: the load-time mesh data, the hit bytes the edge tests leave
//! included, and the vertices the one edge add moves). Their tables ([`RowsHeadObj`] and [`ContactRowObj`] in [`ContactRows`],
//! [`OffsetRowObj`], the counts, [`GridHitsObj`]), the storage a step holds ([`CarCollision`]), its store
//! ([`CollisionView`]).
//!
//! The counts, every row and the grids' bytes are the only copy once the boot is done (`CarCollision::retired`): never
//! lowered after it, the image's boot words poisoned; so are the events' body and partner words (pool and heap alike,
//! held as `EntityId`s from their initialisation or the lift's walk of the solver's list), and the cell links' records
//! from their registration. Per call (no step holds them) the view is the image. The rest stays
//! in the image: the grids' pointed-to arrays (held as stage blocks, read through the view), the solver's event
//! list and the events' other words, and the bodies' offset-row link
//! (`+0x3b0`). Each contact row's composed point (`+0x40`) is the row's: the rigid body's contact composes it, samples
//! it and hands it to the body's hook as a value (`CSolid::BigA`). The bodies' position, progress and
//! contact-row link (`+0x140`, `+0x290`, `+0x274`) are the entities' words: held ones through
//! [`CollisionView::with_entities`], else the image.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use super::cell_links::CellLinks;
use super::cell_table::CellTable;
use super::col_grids::{col_grid_at, ColGrid};
use super::entry_box::{EntryContacts, EntrySlot};
use super::event_pool::{self, EVENT_BODY, EVENT_COUNT, EVENT_NEXT, EVENT_PARTNER, EVENT_WORDS};
use super::events::{pool_events, EVENT_SIZE};
use super::mem_store::open_rows_header;
use super::solver::{
    BODY_CONTACT_ROW, BODY_OFFSET_ROW, BODY_POSITION, BODY_PROGRESS, SOLVER_CONTACT_ROW, SOLVER_CONTACT_ROWS,
    SOLVER_EVENTS, SOLVER_OFFSET_COUNT, SOLVER_OFFSET_ROW, SOLVER_OFFSET_ROWS,
};
use crate::collision::contact_solver::ContactRow;
use crate::collision::store::CollisionStore;
use crate::entities::layout::{Entities, EntityId};
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout::PHYSICS_GLOBAL;
use crate::rigid_body::contact::Contact;
use crate::store::defs::Blocks;
use crate::store::defs::Defs;
use crate::store::{Object, Raw};

/// The solver's rows: 64 contact rows (a body's, 8 rows each) and 64 offset rows (a body's, 8 offsets each).
const ROWS: usize = 64;
/// The car's grids: the collision ids 1 to 9 (`alloc_collision_id` leaves them to the car), and id 0's slot,
/// which a table index of 0 selects.
const CAR_GRIDS: usize = 9;
/// The held grid slots: ids 0 to 9.
const HELD_GRIDS: usize = CAR_GRIDS + 1;
/// A grid's size in the bank (`ColGrid::SIZE`).
const GRID_BYTES: usize = ColGrid::SIZE;
/// The grid words' hit bytes (`+0x688`), the sample bytes a step writes.
const GRID_HITS: usize = 0x688;
/// The physics' scratch pointer (`+0x28`) and the solver in it (`+0x10`).
const PHYSICS_SCRATCH: u32 = 0x28;
const SCRATCH_SOLVER: u32 = 0x10;
/// A body's contact rows hold 8 rows of 0x60 bytes after their 16-byte header.
const CONTACT_ROWS: usize = 8;
const CONTACT_ROW_SIZE: u32 = 0x60;
const CONTACT_ROW_FIRST: u32 = 0x10;

crate::object! {
    /// One contact row (0x60 bytes, `contact_solver::ContactRow`): the suppression flag, the material tag, the ids,
    /// the restitutions, the frictions, the point, the plane, the composed point and the other point. The rigid
    /// body reads it as its contact ([`Contact`]).
    pub struct ContactRowObj, size 0x60 {
        suppressed @ 0x00: u32,
        tag @ 0x04: u32,
        ids @ 0x08: [u32; 2],
        restitution @ 0x10: [f32; 2],
        friction @ 0x18: [f32; 2],
        point @ 0x20: Vec4,
        plane @ 0x30: Vec4,
        composed @ 0x40: Vec4,
        other @ 0x50: Vec4,
    }
}

impl ContactRowObj {
    fn of(row: &ContactRow) -> Self {
        ContactRowObj {
            suppressed: row.suppressed,
            tag: row.tag,
            ids: row.ids,
            restitution: row.restitution,
            friction: row.friction,
            point: row.point,
            plane: row.plane,
            composed: row.composed,
            other: row.other,
        }
    }

    /// The row as the rigid body's contact reads it (`rigid_body::layout::load_contact`'s words: the tag, the restitutions as the stiffness and force cap, the frictions as the tangent
    /// caps, the point, the plane as the normal and the composed point as the vector).
    pub fn contact(&self) -> Contact {
        Contact {
            id: self.tag,
            stiffness: self.restitution[0],
            force_cap: self.restitution[1],
            tangent_cap_0: self.friction[0],
            tangent_cap_1: self.friction[1],
            point: self.point,
            normal: self.plane,
            vector: self.composed,
        }
    }
}

crate::object! {
    /// The header of a body's contact rows in the solver (0x310 bytes with the rows): the body, the row count and two
    /// words nothing writes.
    pub struct RowsHeadObj, size 0x10 {
        body @ 0x00: u32,
        count @ 0x04: u32,
        spare @ 0x08: [u32; 2],
    }
}

/// A body's contact rows in the solver: the header (body held as an `EntityId` when in the entity table) and the 8
/// rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactRows {
    pub head: RowsHeadObj,
    /// The row's body as an `EntityId` when `head.body` is in the entity table (`None` for 0 or unheld).
    pub body: Option<EntityId>,
    pub rows: [ContactRowObj; CONTACT_ROWS],
}

impl ContactRows {
    fn row_at(at: u32, j: usize) -> u32 {
        at + CONTACT_ROW_FIRST + CONTACT_ROW_SIZE * j as u32
    }

    fn lift(mem: &Mem, at: u32) -> Self {
        let head = RowsHeadObj::lift(mem, at);
        ContactRows { head, body: None, rows: std::array::from_fn(|j| ContactRowObj::lift(mem, Self::row_at(at, j))) }
    }

    fn body_addr(&self, entities: Option<&Entities>) -> u32 {
        match (self.body, entities) {
            (Some(id), Some(e)) => e.address(id),
            _ => self.head.body,
        }
    }

    fn set_body(&mut self, body: u32, entities: Option<&Entities>) {
        self.body = entities.and_then(|e| (body != 0).then(|| e.id(body)).flatten());
        self.head.body = if self.body.is_some() { 0 } else { body };
    }

    /// The owned byte ranges of the rows at `at`.
    fn owned(at: u32) -> impl Iterator<Item = Range<u32>> {
        RowsHeadObj::owned(at).chain((0..CONTACT_ROWS).flat_map(move |j| ContactRowObj::owned(Self::row_at(at, j))))
    }
}

crate::object! {
    /// A body's offset row in the solver (0x90 bytes): the body, the offset count, two words nothing writes, the
    /// offsets.
    pub struct OffsetRowObj, size 0x90 {
        body @ 0x00: u32,
        count @ 0x04: u32,
        spare @ 0x08: [u32; 2],
        offsets @ 0x10: [Vec4; 8],
    }
}

/// A body's offset row in the solver: the raw words with its body held as an `EntityId` when in the entity table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldOffsetRow {
    pub row: OffsetRowObj,
    pub body: Option<EntityId>,
}

impl HeldOffsetRow {
    fn lift(mem: &Mem, at: u32) -> Self {
        HeldOffsetRow { row: OffsetRowObj::lift(mem, at), body: None }
    }

    fn body_addr(&self, entities: Option<&Entities>) -> u32 {
        match (self.body, entities) {
            (Some(id), Some(e)) => e.address(id),
            _ => self.row.body,
        }
    }

    fn set_body(&mut self, body: u32, entities: Option<&Entities>) {
        self.body = entities.and_then(|e| (body != 0).then(|| e.id(body)).flatten());
        self.row.body = if self.body.is_some() { 0 } else { body };
    }
}

crate::object! {
    /// The solver's contact-row count (`CCollisionSolver+0x18`).
    pub struct ContactCountObj, size 0x20 {
        contact_count @ 0x18: u32,
    }
}

crate::object! {
    /// The solver's offset-row count (`CCollisionSolver+0xc420`).
    pub struct OffsetCountObj, size 0x4 {
        offset_count @ 0x0: u32,
    }
}

crate::object! {
    /// A `CColGrid`'s bytes a step writes: the two sample bytes the edge tests leave (`+0x688`), which the event
    /// builder and the grid hit read and clear.
    pub struct GridHitsObj, size 0x6b0 {
        hits @ 0x688: [u8; 2],
    }
}

/// Where the held collision state lives in the image: the solver (0 without one) and the car's first grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionImage {
    pub solver: u32,
}

impl CollisionImage {
    /// The world's solver, as the physics object's scratch holds it (0 without a physics object or scratch).
    pub fn of(mem: &Mem) -> Self {
        let physics = mem.u32(PHYSICS_GLOBAL);
        Self::of_scratch(if physics == 0 { 0 } else { mem.u32(physics + PHYSICS_SCRATCH) })
    }

    /// The solver in the physics object's step scratch at `scratch` (0 for none).
    pub fn of_scratch(scratch: u32) -> Self {
        CollisionImage { solver: if scratch == 0 { 0 } else { scratch + SCRATCH_SOLVER } }
    }

    fn contact_rows_at(&self, k: usize) -> u32 {
        self.solver + SOLVER_CONTACT_ROWS + SOLVER_CONTACT_ROW * k as u32
    }

    fn offset_row_at(&self, k: usize) -> u32 {
        self.solver + SOLVER_OFFSET_ROWS + SOLVER_OFFSET_ROW * k as u32
    }

    /// The index of the contact rows at `rows`, when it is one of the solver's.
    #[inline]
    fn contact_index(&self, rows: u32) -> Option<usize> {
        let k = rows.wrapping_sub(self.contact_rows_at(0));
        (self.solver != 0 && k.is_multiple_of(SOLVER_CONTACT_ROW) && k / SOLVER_CONTACT_ROW < ROWS as u32)
            .then_some((k / SOLVER_CONTACT_ROW) as usize)
    }

    /// The index of the offset row at `row`, when it is one of the solver's.
    #[inline]
    fn offset_index(&self, row: u32) -> Option<usize> {
        let k = row.wrapping_sub(self.offset_row_at(0));
        (self.solver != 0 && k.is_multiple_of(SOLVER_OFFSET_ROW) && k / SOLVER_OFFSET_ROW < ROWS as u32)
            .then_some((k / SOLVER_OFFSET_ROW) as usize)
    }

    /// The held slot and byte offset of the byte at `at`, where a held car grid (ids 0 to 9) holds it.
    #[inline]
    fn car_grid_at(at: u32) -> Option<(usize, usize)> {
        let size = ColGrid::SIZE as u32;
        let k = at.wrapping_sub(col_grid_at(0));
        (k < HELD_GRIDS as u32 * size).then(|| ((k / size) as usize, (k % size) as usize))
    }

    /// Whether `grid` is one of the car's grids (ids 0 to 9), whose bytes a step holds.
    pub fn is_car_grid(grid: u32) -> bool {
        Self::car_grid_at(grid).is_some()
    }

    fn holds(&self, solver: u32) -> bool {
        self.solver != 0 && solver == self.solver
    }

    /// The owned byte ranges with their names: the counts, the rows (lifted or not) and the car's whole grids
    /// (ids 0 to 9: their load-time words a step reads, the hit bytes included, and the vertices its edge add
    /// moves once).
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut out: Vec<_> = (0..HELD_GRIDS)
            .map(|id| {
                let at = col_grid_at(id as u32);
                (at..at + ColGrid::SIZE as u32, format!("car grid {id}"))
            })
            .collect();
        if self.solver != 0 {
            let s = self.solver;
            out.extend(ContactCountObj::owned(s).map(|r| (r, "solver contact count".to_string())));
            out.extend(
                (0..ROWS)
                    .flat_map(|k| ContactRows::owned(self.contact_rows_at(k)))
                    .map(|r| (r, "solver contact rows".to_string())),
            );
            out.extend(OffsetCountObj::owned(s + SOLVER_OFFSET_COUNT).map(|r| (r, "solver offset count".to_string())));
            out.push((self.offset_row_at(0)..self.offset_row_at(ROWS), "solver offset rows".to_string()));
        }
        out
    }
}

/// An event record's two entity references (`+0xa0` body, `+0x98` partner) held as `Option<EntityId>` when present
/// in the entity table (falling back to the raw address for 0 or an unheld pointer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EventEntities {
    pub body: Option<EntityId>,
    pub body_raw: u32,
    pub partner: Option<EntityId>,
    pub partner_raw: u32,
}

impl EventEntities {
    fn from_addrs(body: u32, partner: u32, entities: Option<&Entities>) -> Self {
        let body_id = entities.and_then(|e| (body != 0).then(|| e.id(body)).flatten());
        let partner_id = entities.and_then(|e| (partner != 0).then(|| e.id(partner)).flatten());
        EventEntities {
            body: body_id,
            body_raw: if body_id.is_some() { 0 } else { body },
            partner: partner_id,
            partner_raw: if partner_id.is_some() { 0 } else { partner },
        }
    }

    fn body_addr(self, entities: Option<&Entities>) -> u32 {
        match (self.body, entities) {
            (Some(id), Some(e)) => e.address(id),
            _ => self.body_raw,
        }
    }

    fn partner_addr(self, entities: Option<&Entities>) -> u32 {
        match (self.partner, entities) {
            (Some(id), Some(e)) => e.address(id),
            _ => self.partner_raw,
        }
    }
}

/// A collision event record held typed: its words but the body and partner (`+0xa0`, `+0x98`), which are the
/// entity references.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldEvent {
    pub words: [u32; EVENT_WORDS],
    pub refs: EventEntities,
}

impl HeldEvent {
    /// The record at `at` as `mem` holds it.
    fn lift(mem: &Mem, at: u32, entities: Option<&Entities>) -> Self {
        let words = mem.u32s::<EVENT_WORDS>(at);
        let refs =
            EventEntities::from_addrs(words[(EVENT_BODY / 4) as usize], words[(EVENT_PARTNER / 4) as usize], entities);
        HeldEvent { words, refs }
    }
}

/// The event lists' head words held typed: the solver's list (its head object at the solver's `+4`: the first, the
/// last and the count, and the word after) and the pool's globals (`0x8ef7f0`: the event count, the free list's first,
/// last and count).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventLists {
    pub solver: [u32; 4],
    pub pool: [u32; 4],
}

/// The collision's `.data` objects as the boot builds them, built as values on their own memory: the event pool
/// (its records and global words, the exe's file data with `prefill_pool`'s free list) and the collect object's entry
/// slots (the exe's file data).
fn exe_objects() -> Mem {
    let file = |range: Range<u32>| -> Vec<u8> {
        range.step_by(4).flat_map(|at| rbr_formats::exe_data::u32(at).unwrap_or(0).to_le_bytes()).collect()
    };
    let mut mem = Mem::new();
    let pool = POOL_WORDS_AT..super::events::POOL_EVENTS + EVENT_SIZE * pool_events().count() as u32;
    mem.map(pool.start, &file(pool));
    let slots = super::entry_box::EntryBox::new(crate::exe_view::data(crate::exe_view::COLLECT_OBJECT)).slots_range();
    mem.map(slots.start, &file(slots));
    super::events::prefill_pool(&mut mem);
    mem
}

/// The pool's global words, from the event count.
const POOL_WORDS_AT: u32 = EVENT_COUNT;

/// The index of the pool event at `event`.
fn pool_index(event: u32) -> usize {
    ((event - super::events::POOL_EVENTS) / EVENT_SIZE) as usize
}

/// The held state: the counts, every row of the solver and the car's grids' bytes (the only copy once the boot is
/// done), and the event records' entity references (`+0xa0`, `+0x98`) held as `EntityId`s over a step.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionTyped {
    pub contact_count: u32,
    pub offset_count: u32,
    /// The solver's 64 contact rows and 64 offset rows (none without a solver).
    pub contact_rows: Vec<ContactRows>,
    pub offset_rows: Vec<HeldOffsetRow>,
    /// The pool's events, in address order (none without a solver).
    pub pool: Vec<HeldEvent>,
    /// The events past the pool the lists reach or a step initialised, by address.
    pub events: BTreeMap<u32, HeldEvent>,
    pub lists: EventLists,
    /// The car's grids whole (ids 0 to 9, by slot): the load-time mesh data a step reads, the hit bytes
    /// (`+0x688`) included, and the vertices its one edge add moves. Empty until lifted.
    pub car_grids: Vec<[u8; GRID_BYTES]>,
    /// The captured bank grids' hit bytes (ids 10+, by grid address), beside the car grids': the one
    /// mutable part of a read-only bank grid, held here so a snapshot clones it by value.
    pub bank_hits: HashMap<u32, [u8; 2]>,
    /// The brake wall's leaf collector (`wall + 0x7c`, its count at +0x190): the leaves the last box query gathered.
    pub leaves: Option<LeafList>,
    /// `E36Collect`'s contact slots (none without a solver).
    pub entry: Option<EntryContacts>,
}

/// The wall's leaf collector: its address and the nodes in the order the query pushed them.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafList {
    pub at: u32,
    pub nodes: Vec<u32>,
}

impl LeafList {
    /// The bytes it stands for in the image: the nodes' slots and the count word.
    fn range(&self) -> Range<u32> {
        self.at..self.at + super::walls::HITS_COUNT + 4
    }
}

impl CollisionTyped {
    /// The car's grids (ids 0 to 9) as `mem` holds them (the boot store's view): whole spans where mapped, else
    /// word by word (a synthetic image may map only the words a fixture sets).
    fn car_grids_of(mem: &Mem) -> Vec<[u8; GRID_BYTES]> {
        (0..HELD_GRIDS as u32)
            .map(|id| {
                let mut at = col_grid_at(id);
                let mut bytes = [0u8; GRID_BYTES];
                match mem.try_read(at, GRID_BYTES) {
                    Some(span) => bytes.copy_from_slice(&span),
                    None => {
                        for word in bytes.chunks_exact_mut(4) {
                            if let Some(w) = mem.try_read(at, 4) {
                                word.copy_from_slice(&w);
                            }
                            at += 4;
                        }
                    }
                }
                bytes
            })
            .collect()
    }

    /// The counts, the rows and the grids' bytes as `mem` holds them at boot, bodies as their addresses.
    #[cfg(test)]
    fn lift(mem: &Mem, image: CollisionImage) -> Self {
        Self { car_grids: Self::car_grids_of(mem), ..Self::read(mem, mem, image) }
    }

    /// The collision state the boot built, decoded once: the solver's counts, rows and event list from `view` (the
    /// build blocks its scratch was built in, `store::boot_store`), the stage grids' hit bytes from its held blocks, and
    /// the `.data` objects (the event pool, the collect object's entry slots) as values ([`exe_objects`]). The car's
    /// grids are `Typed::at_boot`'s.
    fn decode(view: &Mem, image: CollisionImage) -> Self {
        Self::read(view, &exe_objects(), image)
    }

    /// [`CollisionTyped::lift`] without the car's grids, the solver's words and the bank from `mem`, the `.data`
    /// objects from `exe`.
    fn read(mem: &Mem, exe: &Mem, image: CollisionImage) -> Self {
        let (contact_count, offset_count, contact_rows, offset_rows) = if image.solver == 0 {
            (0, 0, Vec::new(), Vec::new())
        } else {
            (
                ContactCountObj::contact_count.load(mem, image.solver),
                OffsetCountObj::offset_count.load(mem, image.solver + SOLVER_OFFSET_COUNT),
                (0..ROWS).map(|k| ContactRows::lift(mem, image.contact_rows_at(k))).collect(),
                (0..ROWS).map(|k| HeldOffsetRow::lift(mem, image.offset_row_at(k))).collect(),
            )
        };
        // The event records and the lists' head words: the pool's events, and those the lists reach past it.
        let mut events = BTreeMap::new();
        let mut pool = Vec::new();
        let mut lists = EventLists::default();
        if image.solver != 0 {
            lists.solver = mem.u32s(image.solver + SOLVER_EVENTS);
            lists.pool = exe.u32s(POOL_WORDS_AT);
            pool = pool_events().map(|event| HeldEvent::lift(exe, event, None)).collect();
            for (head, count) in [(lists.solver[0], lists.solver[2]), (lists.pool[1], lists.pool[3])] {
                let mut event = head;
                for _ in 0..count {
                    if event == 0 {
                        break;
                    }
                    event = if super::events::is_pool_event(event) {
                        pool[pool_index(event)].words[(EVENT_NEXT / 4) as usize]
                    } else {
                        events.entry(event).or_insert_with(|| HeldEvent::lift(mem, event, None)).words
                            [(EVENT_NEXT / 4) as usize]
                    };
                }
            }
        }
        // The bank grids' hit bytes, for the grids the stage blocks hold read-only (ids 10+ populated).
        let mut bank_hits = HashMap::new();
        for id in 10..0x2000u32 {
            let grid = col_grid_at(id);
            let byte = |at: u32| mem.try_read(at, 1).map_or(0, |b| b[0]);
            let populated = byte(grid + 0x68d) != 0 || mem.try_read(grid + 0x680, 4).is_some_and(|w| w != [0; 4]);
            if populated {
                bank_hits.insert(grid, [byte(grid + 0x688), byte(grid + 0x689)]);
            }
        }
        CollisionTyped {
            contact_count,
            offset_count,
            contact_rows,
            offset_rows,
            pool,
            events,
            lists,
            car_grids: Vec::new(),
            bank_hits,
            leaves: None,
            entry: (image.solver != 0)
                .then(|| EntryContacts::lift(exe, crate::exe_view::data(crate::exe_view::COLLECT_OBJECT))),
        }
    }
}

/// The collision state in typed storage over a step: where it lives and the state, in a cell borrowed by each access
/// alone (the passes call each other and the bodies through the host).
#[derive(Clone, Debug, PartialEq)]
pub struct CarCollision {
    pub image: CollisionImage,
    pub typed: RefCell<CollisionTyped>,
    /// The cell grid's table (its slots on first touch).
    pub cells: CellTable,
    /// The cells' lists and the bodies' cell links (a record on its first write).
    pub links: CellLinks,
}

impl CarCollision {
    /// The collision state built at boot for `solver`, decoded from `view` (`CollisionTyped::decode`), with the cell
    /// grid's table and links built alongside the boot's entities.
    pub fn new_at_boot(view: &Mem, solver: u32, cells: CellTable, links: CellLinks) -> Self {
        let image = CollisionImage { solver };
        CarCollision { image, typed: RefCell::new(CollisionTyped::decode(view, image)), cells, links }
    }

    /// The byte ranges the typed state alone holds from the end of boot: the counts, the rows, the grids' bytes, the
    /// cell table and the link records the boot filed.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut retired = self.image.owned();
        retired.extend(self.cells.owned());
        retired.extend(self.links.retired());
        retired.extend(self.event_ranges());
        retired
    }

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned = self.image.owned();
        owned.extend(self.cells.owned());
        owned.extend(self.links.owned());
        owned.extend(self.event_ranges());
        owned
    }

    /// Decodes the car's grids from `view` (the store's block the car's meshes were built in) at the boot's typed
    /// state, after setup adoption has moved the hinged grids' vertices (the edge adds at `UpdateA720`).
    pub fn decode_car_grids(&self, view: &Mem) {
        self.typed.borrow_mut().car_grids = CollisionTyped::car_grids_of(view);
    }

    /// Holds the stage's brake wall's leaf collector, empty (the boot's image has none gathered).
    pub fn hold_wall_leaves(&self, wall: u32) {
        self.typed.borrow_mut().leaves = Some(LeafList { at: wall + super::walls::WALL_LEAVES, nodes: Vec::new() });
    }

    /// The held events' records, the pool's and the lists' head words, named (a record's address is its key).
    fn event_ranges(&self) -> Vec<(Range<u32>, String)> {
        if self.image.solver == 0 {
            return Vec::new();
        }
        let t = self.typed.borrow();
        let mut ranges: Vec<_> = super::events::pool_ranges().collect();
        ranges.extend(t.entry.as_ref().map(EntryContacts::owned));
        ranges.extend(t.leaves.iter().map(|l| (l.range(), "wall leaf collector".to_string())));
        ranges.extend(
            t.events
                .keys()
                .filter(|&&event| !super::events::is_pool_event(event))
                .map(|&event| (event..event + EVENT_SIZE, format!("heap event {event:#x}"))),
        );
        let list = self.image.solver + SOLVER_EVENTS;
        ranges.push((list..list + 16, "solver event list".to_string()));
        ranges
    }

    /// The held records' words at their addresses, for the frame record's lay-over (`CarTyped::image_words`):
    /// the bodies' cell links inside the car and wheel spans. The counts, rows, grids' bytes and cell table lie
    /// outside those spans (the frame record filters).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        self.links.image_words()
    }

    /// The held state as a store: its words here, the rest of the image in `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> CollisionView<'a> {
        CollisionView { mem, held: Some(self), entities: None, defs: None, stage: None, bank: None }
    }

    /// The solid of `event` at `at` (`0xa0` body or `0x98` partner), resolved through the held `EntityId` table.
    pub fn event_solid(&self, entities: Option<&Entities>, event: u32, at: u32) -> u32 {
        self.word(entities, event + at).expect("an event is held from the lift or its initialisation")
    }

    /// The word at `at` where the held state holds it: an event record's (the body and partner resolved through the
    /// entity table) or a list's head word.
    pub fn word(&self, entities: Option<&Entities>, at: u32) -> Option<u32> {
        let t = self.typed.borrow();
        if let Some(k) = self.list_word(at) {
            return Some(if k < 4 { t.lists.solver[k] } else { t.lists.pool[k - 4] });
        }
        let (ev, off) = Self::event_at(&t, at)?;
        Some(match off {
            EVENT_BODY => ev.refs.body_addr(entities),
            EVENT_PARTNER => ev.refs.partner_addr(entities),
            _ => ev.words[(off / 4) as usize],
        })
    }

    /// The held event record containing `at` and the offset of `at` in it.
    fn event_at(t: &CollisionTyped, at: u32) -> Option<(&HeldEvent, u32)> {
        let off = at.wrapping_sub(super::events::POOL_EVENTS);
        if off < t.pool.len() as u32 * EVENT_SIZE {
            return Some((&t.pool[(off / EVENT_SIZE) as usize], off % EVENT_SIZE));
        }
        let (&base, ev) = t.events.range(..=at).next_back()?;
        (at - base < EVENT_SIZE).then_some((ev, at - base))
    }

    /// [`CarCollision::event_at`], mutable.
    fn event_at_mut(t: &mut CollisionTyped, at: u32) -> Option<(&mut HeldEvent, u32)> {
        let off = at.wrapping_sub(super::events::POOL_EVENTS);
        if off < t.pool.len() as u32 * EVENT_SIZE {
            return Some((&mut t.pool[(off / EVENT_SIZE) as usize], off % EVENT_SIZE));
        }
        let (&base, ev) = t.events.range_mut(..=at).next_back()?;
        (at - base < EVENT_SIZE).then_some((ev, at - base))
    }

    /// Sets the word at `at` where the held state holds it (the body and partner as entity references); false
    /// elsewhere.
    pub fn set_word(&self, entities: Option<&Entities>, at: u32, value: u32) -> bool {
        let mut t = self.typed.borrow_mut();
        if let Some(k) = self.list_word(at) {
            if k < 4 {
                t.lists.solver[k] = value;
            } else {
                t.lists.pool[k - 4] = value;
            }
            return true;
        }
        let Some((ev, off)) = Self::event_at_mut(&mut t, at) else {
            return false;
        };
        match off {
            EVENT_BODY => {
                let partner = ev.refs.partner_addr(entities);
                ev.refs = EventEntities::from_addrs(value, partner, entities);
            }
            EVENT_PARTNER => {
                let body = ev.refs.body_addr(entities);
                ev.refs = EventEntities::from_addrs(body, value, entities);
            }
            _ => ev.words[(off / 4) as usize] = value,
        }
        true
    }

    /// The index of a list word at `at` among the solver's four (0 to 3) and the pool's four (4 to 7).
    fn list_word(&self, at: u32) -> Option<usize> {
        let solver = self.image.solver + SOLVER_EVENTS;
        if self.image.solver != 0 && (solver..solver + 16).contains(&at) && at.is_multiple_of(4) {
            return Some(((at - solver) / 4) as usize);
        }
        (self.image.solver != 0 && (POOL_WORDS_AT..POOL_WORDS_AT + 16).contains(&at))
            .then(|| 4 + ((at - POOL_WORDS_AT) / 4) as usize)
    }

    /// Whether the held state holds the word at `at`: an event record's or a list's.
    pub fn holds(&self, at: u32) -> bool {
        self.list_word(at).is_some() || Self::event_at(&self.typed.borrow(), at).is_some()
    }

    /// Holds the record at `event` (a heap event a step allocates) from the image's words, if it is not held.
    fn hold_event(&self, image: &Mem, event: u32, entities: Option<&Entities>) {
        let mut t = self.typed.borrow_mut();
        if Self::event_at(&t, event).is_none() {
            t.events.insert(event, HeldEvent::lift(image, event, entities));
        }
    }

    /// The contact rows `k`.
    fn rows<T>(&self, k: usize, f: impl FnOnce(&mut ContactRows) -> T) -> T {
        f(&mut self.typed.borrow_mut().contact_rows[k])
    }

    /// The offset row `k`.
    fn offset_row<T>(&self, k: usize, f: impl FnOnce(&mut HeldOffsetRow) -> T) -> T {
        f(&mut self.typed.borrow_mut().offset_rows[k])
    }

    /// The contact record at `at` as the rigid body reads it, when it is a row of the held solver's (`None` for any
    /// other address).
    pub fn contact(&self, at: u32) -> Option<Contact> {
        let offset = at.wrapping_sub(self.image.contact_rows_at(0));
        let (k, within) = (offset / SOLVER_CONTACT_ROW, offset % SOLVER_CONTACT_ROW);
        let first = within.wrapping_sub(CONTACT_ROW_FIRST);
        if self.image.solver == 0
            || k >= ROWS as u32
            || within < CONTACT_ROW_FIRST
            || !first.is_multiple_of(CONTACT_ROW_SIZE)
        {
            return None;
        }
        Some(self.rows(k as usize, |r| r.rows[(first / CONTACT_ROW_SIZE) as usize].contact()))
    }

    /// The count of the contact rows at `rows`, when they are the held solver's.
    pub fn row_count(&self, rows: u32) -> Option<u32> {
        let k = self.image.contact_index(rows)?;
        Some(self.rows(k, |r| r.head.count))
    }

    /// Clears the body word of the contact rows at `rows` (the car's respawn), when they are the held solver's; false
    /// for any other address.
    pub fn clear_row_body(&self, rows: u32) -> bool {
        let Some(k) = self.image.contact_index(rows) else {
            return false;
        };
        self.rows(k, |r| {
            r.body = None;
            r.head.body = 0;
        });
        true
    }
}

/// `f` on `mem` without the poison of a check build (a lift reads the owned words).
pub(super) fn on_image<T>(mem: &Mem, f: impl FnOnce(&Mem) -> T) -> T {
    #[cfg(feature = "poison")]
    return f(&mem.unpoisoned());
    #[cfg(not(feature = "poison"))]
    f(mem)
}

/// The collision store over the held state: a held word from it, any other from the image. Per call (`held` none) it
/// is the image. With the entity table held (`with_entities`), the bodies' words the solver reads and writes (position,
/// window progress, the contact-row link `+0x274`) are theirs.
pub struct CollisionView<'a> {
    mem: &'a mut Mem,
    held: Option<&'a CarCollision>,
    entities: Option<&'a Entities>,
    defs: Option<&'a Defs>,
    stage: Option<&'a Blocks>,
    /// The typed collision cell when the view holds no car (the image views' bank-grid hits).
    bank: Option<&'a RefCell<CollisionTyped>>,
}

impl<'a> CollisionView<'a> {
    /// The image as the store (per call).
    pub fn image(mem: &'a mut Mem) -> Self {
        CollisionView { mem, held: None, entities: None, defs: None, stage: None, bank: None }
    }

    /// The store with the step's held definitions (the world flags).
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        CollisionView { defs, ..self }
    }

    /// The store with the entity table held too (none: the bodies' words on the image).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        CollisionView { entities, ..self }
    }

    /// The store with the stage's held collision blocks too (none: the stage's data on the image).
    pub fn with_stage_blocks(self, stage: Option<&'a Blocks>) -> Self {
        CollisionView { stage, ..self }
    }

    /// The store with the typed collision cell for the bank grids' hit bytes (an image view's).
    pub fn with_bank_hits(self, bank: Option<&'a RefCell<CollisionTyped>>) -> Self {
        CollisionView { bank, ..self }
    }

    /// The bank grids' hit bytes' home: the held car's typed cell, else the given one.
    fn bank_cell(&self) -> Option<&'a RefCell<CollisionTyped>> {
        match self.held {
            Some(h) => Some(&h.typed),
            None => self.bank,
        }
    }

    /// The held contact slots of the entry `object`.
    fn entry_cell(&self, object: u32) -> Option<&'a RefCell<CollisionTyped>> {
        self.held.map(|h| &h.typed).filter(|c| c.borrow().entry.as_ref().is_some_and(|e| e.object == object))
    }

    /// The typed cell when `collector` is the held wall's leaf list.
    fn leaf_list(&self, collector: u32) -> Option<&'a RefCell<CollisionTyped>> {
        self.bank_cell().filter(|c| c.borrow().leaves.as_ref().is_some_and(|l| l.at == collector))
    }

    fn bank_hits(&self, grid: u32) -> Option<[u8; 2]> {
        self.bank_cell().and_then(|c| c.borrow().bank_hits.get(&grid).copied())
    }

    fn set_bank_hits(&self, grid: u32, hits: [u8; 2]) -> bool {
        self.bank_cell().is_some_and(|c| {
            c.borrow_mut().bank_hits.get_mut(&grid).is_some_and(|held| {
                *held = hits;
                true
            })
        })
    }

    /// The held stage bytes at `at..at+len` where a block holds them whole (an error past a block's end).
    #[inline]
    fn stage_slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        self.stage.and_then(|s| s.slice(at, len))
    }

    /// The four floats at `at` where a held stage block holds them whole.
    pub fn stage_row(&self, at: u32) -> Option<Vec4> {
        let bytes = self.stage_slice(at, 16)?;
        let lane = |k: usize| f32::from_bits(u32::from_le_bytes(bytes[4 * k..4 * k + 4].try_into().expect("a word")));
        Some(Vec4 { x: lane(0), y: lane(1), z: lane(2), w: lane(3) })
    }

    /// The body filed in `link` (its +12 word): the held links' item where held, else the image's.
    pub(crate) fn link_body(&self, link: u32) -> u32 {
        self.node_owner(link)
    }

    /// A held stage block's or body's word at `at`, else the image's.
    pub(crate) fn held(&self, at: u32) -> u32 {
        self.held_word(at)
    }

    /// A word: a held stage block's where one holds it, a held car grid's where one holds it, else a body's word.
    #[inline]
    fn held_word(&self, at: u32) -> u32 {
        match self.stage_slice(at, 4) {
            Some(b) => u32::from_le_bytes(b.try_into().expect("four bytes")),
            None => self.car_word(at).unwrap_or_else(|| self.body_word(at)),
        }
    }

    /// A held stage block holds `at..at+len` (for a write's refusal).
    #[inline]
    fn stage_owns(&self, at: u32, len: usize) -> bool {
        self.stage_slice(at, len).is_some()
    }

    /// A body's word: a held entity's, else the image's.
    #[inline]
    fn body_word(&self, at: u32) -> u32 {
        self.entities
            .and_then(|e| e.read(at))
            .or_else(|| crate::exe_view::static_word(at))
            .unwrap_or_else(|| self.mem.u32(at))
    }

    #[inline]
    fn set_body_word(&mut self, at: u32, value: u32) {
        if !self.entities.is_some_and(|e| e.write(at, value)) {
            self.mem.set_u32(at, value);
        }
    }

    #[inline]
    fn solver(&self, solver: u32) -> Option<&'a CarCollision> {
        self.held.filter(|h| h.image.holds(solver))
    }

    #[inline]
    fn contact_rows(&self, rows: u32) -> Option<(&'a CarCollision, usize)> {
        self.held.and_then(|h| Some((h, h.image.contact_index(rows)?)))
    }

    #[inline]
    fn offset_row(&self, row: u32) -> Option<(&'a CarCollision, usize)> {
        self.held.and_then(|h| Some((h, h.image.offset_index(row)?)))
    }

    /// The cells' lists and links held, if any.
    #[inline]
    fn links(&self) -> Option<&'a CellLinks> {
        self.held.map(|h| &h.links)
    }

    /// The held car grid slot of `grid` (ids 0 to 9) and this view's hold on it.
    fn car_grid(&self, grid: u32) -> Option<(&'a CarCollision, usize)> {
        self.held.and_then(|h| Some((h, CollisionImage::car_grid_at(grid)?.0)))
    }

    /// The grid's two sample bytes: a held car grid's, a captured bank grid's, else the image's.
    fn hits(&self, grid: u32) -> [u8; 2] {
        match self.car_grid(grid) {
            Some((h, id)) => {
                let typed = h.typed.borrow();
                match typed.car_grids.get(id) {
                    Some(bytes) => [bytes[GRID_HITS], bytes[GRID_HITS + 1]],
                    None => GridHitsObj::hits.load(self.mem, grid),
                }
            }
            None => match self.bank_hits(grid) {
                Some(hits) => hits,
                None => GridHitsObj::hits.load(self.mem, grid),
            },
        }
    }

    fn set_hits(&mut self, grid: u32, hits: [u8; 2]) {
        match self.car_grid(grid) {
            Some((h, id)) => {
                let mut typed = h.typed.borrow_mut();
                match typed.car_grids.get_mut(id) {
                    Some(bytes) => bytes[GRID_HITS..GRID_HITS + 2].copy_from_slice(&hits),
                    None => GridHitsObj::hits.store(self.mem, grid, hits),
                }
            }
            None => {
                if !self.set_bank_hits(grid, hits) {
                    GridHitsObj::hits.store(self.mem, grid, hits);
                }
            }
        }
    }

    /// The held car grid byte at `at`, where a held grid holds it.
    fn car_byte(&self, at: u32) -> Option<u8> {
        let (h, id, off) = self.car_grid_at(at)?;
        h.typed.borrow().car_grids.get(id).map(|bytes| bytes[off])
    }

    /// The held car grid word at `at`, where one grid holds it whole.
    fn car_word(&self, at: u32) -> Option<u32> {
        let (h, id, off) = self.car_grid_at(at)?;
        (off + 4 <= GRID_BYTES)
            .then(|| {
                h.typed
                    .borrow()
                    .car_grids
                    .get(id)
                    .map(|b| u32::from_le_bytes(b[off..off + 4].try_into().expect("four bytes")))
            })
            .flatten()
    }

    /// Whether a held car grid holds `at..at+len` whole.
    fn car_owns(&self, at: u32, len: usize) -> bool {
        self.car_grid_at(at).is_some_and(|(_, _, off)| off + len <= GRID_BYTES) && self.car_word(at).is_some()
    }

    /// The held car grid holding `at` (its slot and the byte's offset in it).
    fn car_grid_at(&self, at: u32) -> Option<(&'a CarCollision, usize, usize)> {
        let (id, off) = CollisionImage::car_grid_at(at)?;
        self.held.filter(|h| !h.typed.borrow().car_grids.is_empty()).map(|h| (h, id, off))
    }

    /// Stores the byte at `at` into the held car grid, where held; false on the image path.
    fn set_car_byte(&mut self, at: u32, value: u8) -> bool {
        match self.car_grid_at(at) {
            Some((h, id, off)) => {
                match h.typed.borrow_mut().car_grids.get_mut(id) {
                    Some(bytes) => bytes[off] = value,
                    None => return false,
                }
                true
            }
            None => false,
        }
    }

    /// Stores the word at `at` into the held car grid, where held whole; false on the image path.
    fn set_car_word(&mut self, at: u32, value: u32) -> bool {
        match self.car_grid_at(at) {
            Some((h, id, off)) if off + 4 <= GRID_BYTES => {
                match h.typed.borrow_mut().car_grids.get_mut(id) {
                    Some(bytes) => bytes[off..off + 4].copy_from_slice(&value.to_le_bytes()),
                    None => return false,
                }
                true
            }
            _ => false,
        }
    }

    /// The bounds of the probe's collision tree's subtrees ([`crate::collision::mesh::TreeBounds`]), for the ground
    /// queries below: build once per stage, the tree is static.
    pub fn ground_bounds(&self) -> crate::collision::mesh::TreeBounds {
        use crate::stage::layout::CollisionQuery;
        let grid = CollisionQuery::WheelProbe.system(self.mem);
        crate::collision::mesh::TreeBounds::of(self, self.tree_root(grid))
    }

    /// The ground hit of the ray from `from` along the unit `dir` up to `len` m (the world–car contract,
    /// `rerbr_car_contract::GroundHit`): the wheel probe's own mesh query (`collision::mesh::mesh_ray_query` over
    /// the stage's meshes, the probe's collision system) plus the material lookup as the probe derives it (the
    /// two surface tags with the 254 remap, the blend weight, and the blended wetness and soil thickness). Callable
    /// outside a step: it writes nothing. The probe's path is untouched.
    pub fn ground_hit(
        &mut self,
        stage: Option<&crate::stage::typed::Stage>,
        bounds: &crate::collision::mesh::TreeBounds,
        from: [f32; 3],
        dir: [f32; 3],
        len: f32,
    ) -> Option<rerbr_car_contract::GroundHit> {
        use super::solver_hosts::SampleHost;
        use crate::collision::mesh::{mesh_ray_query, node_walk_bounded};
        use crate::entities::layout::sample_indexed;
        use crate::entities::material_table::Indexed;
        use crate::physics_core::layout::material;
        use crate::stage::layout::{CollisionQuery, MATERIAL_TABLE};

        /// The material samples, as the step's direct samples take them: the stage table's texel, else 0. The table is
        /// the held stage's where one is held (retired from the image).
        struct GroundSamples<'a>(Mem, Option<&'a crate::stage::typed::Stage>);
        impl SampleHost for GroundSamples<'_> {
            fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
                let found = match self.1 {
                    Some(stage) => {
                        let view = crate::stage::layout::StageView::new(Some(stage), &self.0).typed_only();
                        sample_indexed(&view, MATERIAL_TABLE, byte as u8, low, high)
                    }
                    None => sample_indexed(&self.0, MATERIAL_TABLE, byte as u8, low, high),
                };
                match found {
                    Indexed::Texel(texel) => texel,
                    _ => 0,
                }
            }
        }

        if !(len > 0.0) {
            return None;
        }
        let end: [f32; 3] = std::array::from_fn(|k| dir[k] * len + from[k]);
        // The broadphase box is the segment's: every face the ray can hit lies in it.
        let centre = crate::math::vec::Vec3 {
            x: from[0] + dir[0] * len * 0.5,
            y: from[1] + dir[1] * len * 0.5,
            z: from[2] + dir[2] * len * 0.5,
        };
        let half = crate::math::vec::Vec3 {
            x: (dir[0] * len * 0.5).abs(),
            y: (dir[1] * len * 0.5).abs(),
            z: (dir[2] * len * 0.5).abs(),
        };
        let grid = CollisionQuery::WheelProbe.system(self.mem);
        let leaves = node_walk_bounded(self, bounds, centre, half, self.tree_root(grid));
        let mut samples = GroundSamples(self.mem.clone(), stage);
        let start = crate::math::vec::Vec3 { x: from[0], y: from[1], z: from[2] };
        let end = crate::math::vec::Vec3 { x: end[0], y: end[1], z: end[2] };
        let record = mesh_ray_query(&mut samples, self, grid, start, end, &leaves)?;
        let mem = &*self.mem;
        let (point, normal) = (record.point, record.normal);
        let weight = record.channels[1];
        let mut tags = record.surfaces;
        if tags[1] == 254 {
            tags[1] = tags[0];
        }
        // The probe's blend of the two entries (`wheel::layout::tag_blend`'s remap, `blend_ops`' plain words):
        // `(1 - w) * first + w * second` for the wetness and the soil thickness.
        let (wetness, soil_depth) = if crate::exe_view::physics_def(mem) == 0 {
            (0.0, 0.0)
        } else {
            let manager = material::manager(self);
            let blended = |at: u32| {
                let first = self.f32(material::tag_entry(self, manager, tags[0]) + at);
                let second = self.f32(material::tag_entry(self, manager, tags[1]) + at);
                first * (1.0 - weight) + second * weight
            };
            (blended(material::WATER_FACTOR_AT), blended(material::SOIL_AT))
        };
        Some(rerbr_car_contract::GroundHit {
            point: [point.x, point.y, point.z],
            normal: [normal.x, normal.y, normal.z],
            surface_tags: tags,
            surface_blend: weight,
            wetness,
            soil_depth,
            water_depth: None,
        })
    }

    /// The brake wall at the ground position `at` (the world–car contract, `rerbr_car_contract::BrakeWallHit`): the
    /// wall manager's raycast without its writes (`collision::wall::wall_read`: the latch stays as it is, nothing is
    /// emitted), with the velocity clamp's limit and scale from the held physics definition. `None` outside a wall's
    /// segments, without a wall, or where no definition is held.
    pub fn brake_wall_hit(
        &self,
        def: Option<crate::physics_core::layout::PhysicsDef>,
        at: [f32; 2],
    ) -> Option<rerbr_car_contract::BrakeWallHit> {
        let def = def?;
        let wall = self.manager_wall(crate::physics_core::layout::wall_manager());
        if wall == 0 {
            return None;
        }
        let read = crate::collision::wall::wall_read(self, wall, at)?;
        Some(rerbr_car_contract::BrakeWallHit {
            normal: read.hit.normal,
            perpendicular: read.hit.signed_distance,
            penetration: read.hit.penetration,
            counts: read.counts,
            emits: read.emits,
            crossed: read.latched,
            clamp_limit: def.clamp_limit,
            clamp_scale: def.clamp_scale,
        })
    }

    /// Whether a segment from `from` to one of `ends` (world) crosses a brake wall segment's crossing edge
    /// (`collision::wall::spokes_cross`; the contract's `WorldQuery::brake_wall_crossed`). Writes nothing.
    pub fn brake_wall_crossed(&self, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
        let wall = self.manager_wall(crate::physics_core::layout::wall_manager());
        wall != 0 && crate::collision::wall::spokes_cross(self, wall, from, ends)
    }

    /// The ground mesh's triangles in the box `low..high` (world, m) into `out` (cleared first): the leaves
    /// `seg_test` walks over the probe's collision system (the tree [`CollisionView::ground_hit`] walks), the
    /// faces whose own bounds meet the box, as `[v0, v1, v2]` wound so that `(v2 - v0) x (v1 - v0)` is the face's outward
    /// normal (the side `ray_triangle` hits from). Writes nothing; the probe's path untouched.
    pub fn ground_triangles(
        &mut self,
        bounds: &crate::collision::mesh::TreeBounds,
        low: [f32; 3],
        high: [f32; 3],
        out: &mut Vec<[[f32; 3]; 3]>,
    ) {
        use crate::collision::mesh::node_walk_bounded;
        use crate::collision::mesh_hit::face_vertex;
        use crate::stage::layout::CollisionQuery;

        out.clear();
        let centre = crate::math::vec::Vec3 {
            x: (low[0] + high[0]) * 0.5,
            y: (low[1] + high[1]) * 0.5,
            z: (low[2] + high[2]) * 0.5,
        };
        let half = crate::math::vec::Vec3 {
            x: (high[0] - low[0]).abs() * 0.5,
            y: (high[1] - low[1]).abs() * 0.5,
            z: (high[2] - low[2]).abs() * 0.5,
        };
        let grid = CollisionQuery::WheelProbe.system(self.mem);
        for record in node_walk_bounded(self, bounds, centre, half, self.tree_root(grid)) {
            let node = self.tree_node(record);
            let base = self.mesh_table(grid, node.table());
            if base == 0 {
                continue;
            }
            for face_index in 0..node.faces() {
                let face = self.tree_face(node.link, face_index);
                let bytes = self.face_bytes(face);
                let v = |slot: usize| {
                    let p = self.mesh_vertex(base, face_vertex(&bytes, slot));
                    [p.x, p.y, p.z]
                };
                let tri = [v(0), v(1), v(2)];
                let outside = (0..3).any(|k| tri.iter().all(|p| p[k] < low[k]) || tri.iter().all(|p| p[k] > high[k]));
                if !outside {
                    out.push(tri);
                }
            }
        }
    }
}

impl Raw for CollisionView<'_> {
    fn mem(&self) -> &Mem {
        self.mem
    }
    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }

    /// A held car grid's or stage block's byte where one holds it, else the image's.
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        debug_assert!(!self.held.is_some_and(|h| h.holds(at)), "a byte read of a held event word at {at:#x}");
        match self.car_byte(at) {
            Some(byte) => byte,
            None => self.stage_slice(at, 1).map_or_else(|| self.mem.u8(at), |b| b[0]),
        }
    }

    /// A held event's or list's word, a held car grid's or stage block's where one holds it, else the image's.
    #[inline]
    fn u32(&self, at: u32) -> u32 {
        if let Some(word) = self.held.and_then(|h| h.word(self.entities, at)) {
            return word;
        }
        if let Some(word) = self.car_word(at) {
            return word;
        }
        match self.stage_slice(at, 4) {
            Some(b) => u32::from_le_bytes(b.try_into().expect("four bytes")),
            None => self.mem.u32(at),
        }
    }

    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        if self.held.is_some_and(|h| h.holds(at)) || self.car_owns(at, 4 * N) {
            return std::array::from_fn(|k| self.u32(at + 4 * k as u32));
        }
        match self.stage_slice(at, 4 * N) {
            Some(b) => std::array::from_fn(|k| u32::from_le_bytes(b[4 * k..4 * k + 4].try_into().expect("a word"))),
            None => self.mem.u32s(at),
        }
    }

    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        self.u32s(at).map(f32::from_bits)
    }

    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        debug_assert!(!self.held.is_some_and(|h| h.holds(at)), "a byte write to a held event word at {at:#x}");
        if self.set_car_byte(at, value) {
            return;
        }
        assert!(!self.stage_owns(at, 1), "a write to the held stage block at {at:#x}");
        self.mem.set_u8(at, value)
    }

    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        if self.held.is_some_and(|h| h.set_word(self.entities, at, value)) {
            return;
        }
        if self.set_car_word(at, value) {
            return;
        }
        assert!(!self.stage_owns(at, 4), "a write to the held stage block at {at:#x}");
        self.mem.set_u32(at, value)
    }

    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits())
    }
}

impl CollisionStore for CollisionView<'_> {
    fn entry_slot(&self, object: u32, index: u32) -> EntrySlot {
        match self.entry_cell(object) {
            Some(cell) => cell.borrow().entry.as_ref().expect("held").slots[index as usize],
            None => CollisionStore::entry_slot(&*self.mem, object, index),
        }
    }

    fn set_entry_slot(&mut self, object: u32, index: u32, slot: &EntrySlot) {
        match self.entry_cell(object) {
            Some(cell) => cell.borrow_mut().entry.as_mut().expect("held").slots[index as usize] = *slot,
            None => CollisionStore::set_entry_slot(self.mem, object, index, slot),
        }
    }

    /// The function at `object`'s virtual slot `slot`: the object's vtable word through the held view (a body's
    /// frame word at `+0x0` where the entity table holds it), not the image's.
    fn vtable_slot(&self, object: u32, slot: u32) -> u32 {
        crate::exe_view::slot(self.held_word(object), slot)
    }

    fn clear_collector(&mut self, collector: u32) {
        match self.leaf_list(collector) {
            Some(cell) => cell.borrow_mut().leaves.as_mut().expect("held").nodes.clear(),
            None => CollisionStore::clear_collector(self.mem, collector),
        }
    }

    fn collector_count(&self, collector: u32) -> u32 {
        match self.leaf_list(collector) {
            Some(cell) => cell.borrow().leaves.as_ref().expect("held").nodes.len() as u32,
            None => CollisionStore::collector_count(&*self.mem, collector),
        }
    }

    fn collector_push(&mut self, collector: u32, node: u32) {
        match self.leaf_list(collector) {
            Some(cell) => cell.borrow_mut().leaves.as_mut().expect("held").nodes.push(node),
            None => CollisionStore::collector_push(self.mem, collector, node),
        }
    }

    fn collector_leaf(&self, collector: u32, index: u32) -> u32 {
        match self.leaf_list(collector) {
            Some(cell) => cell.borrow().leaves.as_ref().expect("held").nodes[index as usize],
            None => CollisionStore::collector_leaf(&*self.mem, collector, index),
        }
    }

    fn world_flags(&self) -> u32 {
        match self.defs.and_then(|defs| defs.physics_def()) {
            Some(physics) => physics.flags,
            None => CollisionStore::world_flags(&*self.mem),
        }
    }

    fn body_progress(&self, body: u32) -> f32 {
        f32::from_bits(self.body_word(body + BODY_PROGRESS))
    }

    fn body_position(&self, body: u32) -> Vec4 {
        Vec4::from([0, 4, 8, 12].map(|k| f32::from_bits(self.body_word(body + BODY_POSITION + k))))
    }

    fn store_body_position(&mut self, body: u32, value: Vec4) {
        for (k, lane) in [value.x, value.y, value.z, value.w].into_iter().enumerate() {
            self.set_body_word(body + BODY_POSITION + 4 * k as u32, lane.to_bits());
        }
    }

    fn body_contact_rows(&self, body: u32) -> u32 {
        self.body_word(body + BODY_CONTACT_ROW)
    }

    fn set_body_contact_rows(&mut self, body: u32, rows: u32) {
        self.set_body_word(body + BODY_CONTACT_ROW, rows);
    }

    fn body_offset_row(&self, body: u32) -> u32 {
        self.body_word(body + BODY_OFFSET_ROW)
    }

    fn set_body_offset_row(&mut self, body: u32, row: u32) {
        self.set_body_word(body + BODY_OFFSET_ROW, row);
    }

    fn solver_contact_count(&self, solver: u32) -> u32 {
        match self.solver(solver) {
            Some(h) => h.typed.borrow().contact_count,
            None => CollisionStore::solver_contact_count(&*self.mem, solver),
        }
    }

    fn set_solver_contact_count(&mut self, solver: u32, count: u32) {
        match self.solver(solver) {
            Some(h) => h.typed.borrow_mut().contact_count = count,
            None => CollisionStore::set_solver_contact_count(self.mem, solver, count),
        }
    }

    fn solver_contact_body(&self, solver: u32, index: u32) -> u32 {
        match self.solver(solver).filter(|_| index < ROWS as u32) {
            Some(h) => h.rows(index as usize, |r| r.body_addr(self.entities)),
            None => CollisionStore::solver_contact_body(&*self.mem, solver, index),
        }
    }

    fn open_contact_row(&mut self, rows: u32, body: u32) {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(k, |r| {
                r.set_body(body, self.entities);
                r.head.count = 0;
            }),
            None => open_rows_header(self.mem, rows, body),
        }
        self.set_body_contact_rows(body, rows);
    }

    fn contact_row_count(&self, rows: u32) -> u32 {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(k, |r| r.head.count),
            None => CollisionStore::contact_row_count(&*self.mem, rows),
        }
    }

    fn set_contact_row_count(&mut self, rows: u32, count: u32) {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(k, |r| r.head.count = count),
            None => CollisionStore::set_contact_row_count(self.mem, rows, count),
        }
    }

    fn store_contact_row(&mut self, rows: u32, index: u32, row: &ContactRow) {
        match self.contact_rows(rows).filter(|_| index < CONTACT_ROWS as u32) {
            Some((h, k)) => {
                h.rows(k, |r| r.rows[index as usize] = ContactRowObj::of(row));
            }
            None => CollisionStore::store_contact_row(self.mem, rows, index, row),
        }
    }

    fn solver_offset_count(&self, solver: u32) -> u32 {
        match self.solver(solver) {
            Some(h) => h.typed.borrow().offset_count,
            None => CollisionStore::solver_offset_count(&*self.mem, solver),
        }
    }

    fn set_solver_offset_count(&mut self, solver: u32, count: u32) {
        match self.solver(solver) {
            Some(h) => h.typed.borrow_mut().offset_count = count,
            None => CollisionStore::set_solver_offset_count(self.mem, solver, count),
        }
    }

    fn offset_row_body(&self, row: u32) -> u32 {
        match self.offset_row(row) {
            Some((h, k)) => h.offset_row(k, |r| r.body_addr(self.entities)),
            None => CollisionStore::offset_row_body(&*self.mem, row),
        }
    }

    fn offset_row_count(&self, row: u32) -> u32 {
        match self.offset_row(row) {
            Some((h, k)) => h.offset_row(k, |r| r.row.count),
            None => CollisionStore::offset_row_count(&*self.mem, row),
        }
    }

    fn set_offset_row_count(&mut self, row: u32, count: u32) {
        match self.offset_row(row) {
            Some((h, k)) => h.offset_row(k, |r| r.row.count = count),
            None => CollisionStore::set_offset_row_count(self.mem, row, count),
        }
    }

    fn offset(&self, row: u32, index: u32) -> Vec4 {
        match self.offset_row(row).filter(|_| index < 8) {
            Some((h, k)) => h.offset_row(k, |r| r.row.offsets[index as usize]),
            None => CollisionStore::offset(&*self.mem, row, index),
        }
    }

    fn store_offset(&mut self, row: u32, index: u32, value: Vec4) {
        match self.offset_row(row).filter(|_| index < 8) {
            Some((h, k)) => h.offset_row(k, |r| r.row.offsets[index as usize] = value),
            None => CollisionStore::store_offset(self.mem, row, index, value),
        }
    }

    fn open_offset_row(&mut self, row: u32, body: u32) {
        match self.offset_row(row) {
            Some((h, k)) => {
                h.offset_row(k, |r| {
                    r.set_body(body, self.entities);
                    r.row.count = 1;
                });
                self.set_body_word(body + BODY_OFFSET_ROW, row);
            }
            None => CollisionStore::open_offset_row(self.mem, row, body),
        }
    }

    fn take_body_grid_flags(&mut self, body: u32) -> (u32, u32) {
        let grid = self.body_word(body + 0x64);
        let [first, second] = self.hits(grid);
        self.set_hits(grid, [0, 0]);
        (u32::from(first), u32::from(second))
    }

    fn take_grid_hit_flags(&mut self, grid: u32) -> [u32; 2] {
        let hits = self.hits(grid);
        self.set_hits(grid, [0, 0]);
        hits.map(u32::from)
    }

    fn grid_hit_bytes(&self, grid: u32) -> [u8; 2] {
        match self.car_grid(grid) {
            Some((h, id)) => match h.typed.borrow().car_grids.get(id) {
                Some(bytes) => [bytes[GRID_HITS], bytes[GRID_HITS + 1]],
                None => [self.u8(grid + 0x688), self.u8(grid + 0x689)],
            },
            None => self.bank_hits(grid).unwrap_or_else(|| [self.u8(grid + 0x688), self.u8(grid + 0x689)]),
        }
    }

    fn store_grid_sample_bytes(&mut self, grid: u32, bytes: [u8; 2]) {
        self.set_hits(grid, bytes);
    }

    /// The body's flags (+0x60) through the held entity table.
    fn body_active(&self, body: u32) -> bool {
        (self.body_word(body + 0x60) as u8) & 4 != 0
    }

    fn entity_flags(&self, entity: u32) -> u8 {
        self.body_word(entity + 0x60) as u8
    }

    /// A body's AABB bounds (+0x80 lower, +0x90 upper) through the held entity table.
    fn body_bounds(&self, body: u32) -> (Vec4, Vec4) {
        if let Some((lower, upper)) = self.entities.and_then(|e| e.bounds_at(body)) {
            return (Vec4::from(lower), Vec4::from(upper));
        }
        CollisionStore::body_bounds(&*self.mem, body)
    }

    fn vec4(&self, at: u32) -> Vec4 {
        Vec4::from([0, 4, 8, 12].map(|k| f32::from_bits(self.held_word(at + k))))
    }

    fn store_vec4(&mut self, at: u32, value: Vec4) {
        for (k, lane) in [value.x, value.y, value.z, value.w].into_iter().enumerate() {
            self.set_body_word(at + 4 * k as u32, lane.to_bits());
        }
    }

    fn body_grid(&self, body: u32) -> u32 {
        self.body_word(body + 0x64)
    }

    fn mesh_flags(&self, object: u32) -> u32 {
        self.held_word(object + 0x60)
    }

    fn mesh_block(&self, object: u32) -> u32 {
        self.held_word(object + 0xa0)
    }

    /// The mesh's tag words (+0xb0): a water mesh's are held with it ([`HeldMesh`]), not in the image.
    fn mesh_tag(&self, object: u32, index: u32) -> u32 {
        self.held_word(object + 0xb0 + 4 * index)
    }

    fn wall_latch(&self, wall: u32) -> u32 {
        self.body_word(wall + 0x214)
    }

    fn set_wall_latch(&mut self, wall: u32, value: u32) {
        self.set_body_word(wall + 0x214, value);
    }

    fn wall_mesh(&self, wall: u32) -> u32 {
        self.body_word(wall + 0x218)
    }

    fn init_event(&mut self, event: u32, kind: u32, body: u32, tag: u32, payload: &[u32; 16]) {
        // A heap event a step allocates is held from its first initialisation, as the image has it.
        if let Some(h) = self.held {
            h.hold_event(self.mem, event, self.entities);
        }
        event_pool::init_event_words(self, event, kind, tag, payload, body, |w, root| {
            // The root identity node's depth: the held table's, the image's only without one (the boot).
            w.entities.and_then(|e| e.node_at(root)).map_or_else(|| w.mem.u32(root + 8), |node| node.depth)
        });
    }

    fn cell_first(&self, cell: u32) -> u32 {
        self.links().map_or_else(|| self.mem.u32(cell), |l| l.first(self.mem, cell))
    }

    fn node_next(&self, node: u32) -> u32 {
        self.links().map_or_else(|| self.mem.u32(node), |l| l.next(self.mem, node))
    }

    fn node_owner(&self, node: u32) -> u32 {
        self.links().map_or_else(|| self.mem.u32(node + 12), |l| l.item(self.mem, self.entities, node))
    }

    fn clear_ray_seeds(&mut self, object: u32) {
        if self.car_grid(object).is_none() {
            // A held grid's seeds clear only its hit bytes (its other words are read only); the seeds run on
            // frame copies and ray objects, never on a held grid, so nothing else is cleared there.
            if self.set_bank_hits(object, [0, 0]) {
                return;
            }
            return CollisionStore::clear_ray_seeds(self.mem, object);
        }
        // The seeds' clears in the original's order; the sample bytes are the held grid's.
        self.set_hits(object, [0, 0]);
        for field in [0x680, 0x400, 0x408, 0x40c, 0x410] {
            self.set_u32(object + field, 0);
        }
        for field in [0x68b, 0x68c, 0x68d, 0x68e] {
            self.set_u8(object + field, 0);
        }
    }

    // The stage's data: meshes, trees, walls, grids and material entries. These bodies read through `Raw`,
    // which serves the held stage blocks first and the image for every other address (frame copies, scratch).
}

#[cfg(test)]
mod tests {
    use super::super::solver::SOLVER_CONTACT_COUNT;
    use super::*;
    use crate::store::check_table;

    #[test]
    fn tables_are_ordered_and_fit() {
        check_table::<ContactRowObj>();
        check_table::<RowsHeadObj>();
        check_table::<OffsetRowObj>();
        check_table::<ContactCountObj>();
        check_table::<OffsetCountObj>();
        check_table::<GridHitsObj>();
        assert_eq!(CONTACT_ROW_FIRST + CONTACT_ROW_SIZE * CONTACT_ROWS as u32, SOLVER_CONTACT_ROW);
        assert_eq!(OffsetRowObj::SIZE, SOLVER_OFFSET_ROW);
        assert_eq!(SOLVER_CONTACT_ROWS + SOLVER_CONTACT_ROW * ROWS as u32, SOLVER_OFFSET_COUNT);
        assert_eq!(ContactCountObj::contact_count.at, SOLVER_CONTACT_COUNT);
    }

    /// A water mesh's tags, which the ray test answers a hit with, are read from the held entity: its block
    /// is retired from the image at the boot's end (issue 25, the step failed where a wheel crossed a stream).
    #[test]
    fn mesh_tags_read_the_held_mesh() {
        use crate::collision::store::CollisionStore as _;
        use crate::physics_core::layout::push_item;
        use crate::physics_core::layout::PHYSICS_GLOBAL;
        let (physics_at, state, water) = (0x30000, 0x31000, 0x20000);
        let mut mem = Mem::new();
        mem.map(PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(PHYSICS_GLOBAL, physics_at);
        mem.map(physics_at, &[0; 0x24]);
        mem.set_u32(physics_at + 0x20, state);
        mem.map(state, &[0; 0x490]);
        mem.map(water, &[0; 0xc0]);
        mem.set_u32(water, 0x0073_974C);
        let tags = [0, 0, 1.0f32.to_bits(), 2.5f32.to_bits()];
        for (k, tag) in tags.into_iter().enumerate() {
            mem.set_u32(water + 0xb0 + 4 * k as u32, tag);
        }
        push_item(&mut mem, state + 0x470, water);
        let entities = crate::entities::layout::Entities::lift(&mem, 0, &[]);
        let mut retired = Mem::new();
        let view = CollisionView::image(&mut retired).with_entities(Some(&entities));
        assert_eq!(std::array::from_fn(|k| view.mesh_tag(water, k as u32)), tags);
    }

    /// A snapshot's clone of the typed collision state carries the bank grids' hit bytes by value: hits
    /// taken on the clone (a restore's live run, say) leave the snapshot's copy unchanged.
    #[test]
    fn bank_grid_hits_clone_by_value() {
        let mut mem = Mem::new();
        mem.map(col_grid_at(1), &vec![0; 0x2000 * ColGrid::SIZE]);
        let grid = col_grid_at(10);
        mem.set_u8(grid + 0x68d, 1);
        mem.set_u8(grid + 0x688, 7);
        mem.set_u8(grid + 0x689, 9);
        let typed = CollisionTyped::lift(&mem, CollisionImage { solver: 0 });
        assert_eq!(typed.bank_hits.get(&grid), Some(&[7, 9]));
        let mut cloned = typed.clone();
        cloned.bank_hits.insert(grid, [0, 0]);
        assert_eq!(typed.bank_hits.get(&grid), Some(&[7, 9]));
    }
}
