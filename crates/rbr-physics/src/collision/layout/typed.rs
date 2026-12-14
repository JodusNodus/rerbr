//! The collision state a step holds typed (`notes/physics.md` "Store seam"): the solver's contact and offset rows with
//! their counts, and the step-written bytes of the car's grids (the sample bytes the edge tests leave, which the event
//! builder and the grid hit take). Their tables ([`RowsHeadObj`] and [`ContactRowObj`] in [`ContactRows`],
//! [`OffsetRowObj`], the counts, [`GridHitsObj`]), the storage a step holds ([`CarCollision`]), its store
//! ([`CollisionView`]).
//!
//! The counts, every row and the grids' bytes are the only copy once the boot is done (`CarCollision::retired`): never
//! lowered after it, the image's boot words poisoned; so are the events' body and partner words (pool and heap alike,
//! held as `EntityId`s from their initialisation or the lift's walk of the solver's list), and the cell links' records
//! from their registration. Per call (no step holds them) the view is the image. The rest stays
//! in the image: the grids' load-time words (the vertices the bodies' transforms read at their addresses, the edges,
//! counts and sample tables), the solver's event list and the events' other words, the bodies' offset-row link (`+0x3b0`), and each
//! contact row's composed point (`+0x40`): the rigid body's contact composes it, samples it and hands it to the body's
//! hook at its address (`CSolid::BigA`'s `ComposeA`, `Sample` and slot-2 calls). The bodies' position, progress and
//! contact-row link (`+0x140`, `+0x290`, `+0x274`) are the entities' words: held ones through
//! [`CollisionView::with_entities`], else the image.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use super::cell_links::CellLinks;
use super::cell_table::CellTable;
use super::col_grids::{col_grid_at, ColGrid};
use super::event_pool::{self, EVENT_BODY, EVENT_MATERIAL_A, EVENT_MATERIAL_B, EVENT_NEXT, EVENT_PARTNER};
use super::grid_edges;
use super::mem_store::open_rows_header;
use super::solver::{
    BODY_CONTACT_ROW, BODY_OFFSET_ROW, BODY_POSITION, BODY_PROGRESS, SOLVER_CONTACT_ROW, SOLVER_CONTACT_ROWS,
    SOLVER_EVENTS, SOLVER_EVENT_COUNT, SOLVER_OFFSET_COUNT, SOLVER_OFFSET_ROW, SOLVER_OFFSET_ROWS,
};
use super::walls::{SEG_COUNT, SEG_INDEX};
use crate::collision::contact_solver::ContactRow;
use crate::collision::face_sweep::{Bounds, Face};
use crate::collision::overlap::SatBox;
use crate::collision::store::{CollisionStore, TreeNode};
use crate::entities::layout::{Entities, EntityId};
use crate::math::vec::Vec3;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout::PHYSICS_GLOBAL;
use crate::rigid_body::contact::Contact;
use crate::stage::StageBlocks;
use crate::store::defs::DefBlocks;
use crate::store::{Object, Raw};

/// The solver's rows: 64 contact rows (a body's, 8 rows each) and 64 offset rows (a body's, 8 offsets each).
const ROWS: usize = 64;
/// The car's grids: the collision ids 1 to 9 (`alloc_collision_id` leaves them to the car).
const CAR_GRIDS: usize = 9;
/// The physics' scratch pointer (`+0x28`) and the solver in it (`+0x10`).
const PHYSICS_SCRATCH: u32 = 0x28;
const SCRATCH_SOLVER: u32 = 0x10;
/// The scratch a ground query (`CollisionView::ground_hit`) stages into the caller's memory: past the stand-in
/// allocator heap's end (`step::runner::heap::ALLOCATOR_HEAP_END`), which no step maps.
pub const GROUND_SCRATCH: u32 = 0x7f80_0000;
const GROUND_SCRATCH_SIZE: usize = 0x1_0000;

/// Maps the ground query's scratch at [`GROUND_SCRATCH`] into `mem`, zeroed. A query's every scratch read is of a
/// byte written earlier in the same call (the ray and box vectors, the leaf list's count and records, the hit
/// record on a hit), so a mapped scratch is reused as it stands across calls and this runs once (measured on
/// booted stages: the zeroing was about 8.7 us of a 10.4 us ground call; without it the call is about 0.8-1.0 us).
pub fn prepare_ground_scratch(mem: &mut Mem) {
    mem.map(GROUND_SCRATCH, &vec![0; GROUND_SCRATCH_SIZE]);
}

/// A body's contact rows hold 8 rows of 0x60 bytes after their 16-byte header.
const CONTACT_ROWS: usize = 8;
const CONTACT_ROW_SIZE: u32 = 0x60;
const CONTACT_ROW_FIRST: u32 = 0x10;
/// A contact row's composed point, which stays in the image.
const CONTACT_ROW_COMPOSED: u32 = 0x40;

crate::object! {
    /// One contact row (0x60 bytes, `contact_solver::ContactRow`) but its composed point (`+0x40`, in the image): the
    /// suppression flag, the material tag, the ids, the restitutions, the frictions, the point, the plane and the other
    /// point. The rigid body reads it as its contact ([`Contact`]).
    pub struct ContactRowObj, size 0x60 {
        suppressed @ 0x00: u32,
        tag @ 0x04: u32,
        ids @ 0x08: [u32; 2],
        restitution @ 0x10: [f32; 2],
        friction @ 0x18: [f32; 2],
        point @ 0x20: Vec4,
        plane @ 0x30: Vec4,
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
            other: row.other,
        }
    }

    /// The row as the rigid body's contact reads it, with its composed point `composed` (`rigid_body::layout::
    /// load_contact`'s words: the tag, the restitutions as the stiffness and force cap, the frictions as the tangent
    /// caps, the point, the plane as the normal and the composed point as the vector).
    pub fn contact(&self, composed: Vec4) -> Contact {
        Contact {
            id: self.tag,
            stiffness: self.restitution[0],
            force_cap: self.restitution[1],
            tangent_cap_0: self.friction[0],
            tangent_cap_1: self.friction[1],
            point: self.point,
            normal: self.plane,
            vector: composed,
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
/// rows (their composed points in the image).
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

    fn lift(mem: &Mem, at: u32, entities: Option<&Entities>) -> Self {
        let head = RowsHeadObj::lift(mem, at);
        let body = entities.and_then(|e| (head.body != 0).then(|| e.id(head.body)).flatten());
        ContactRows { head, body, rows: std::array::from_fn(|j| ContactRowObj::lift(mem, Self::row_at(at, j))) }
    }

    fn lower(&self, mem: &mut Mem, at: u32, entities: &Entities) {
        let mut head = self.head;
        if let Some(id) = self.body {
            head.body = entities.address(id);
        }
        head.lower(mem, at);
        for (j, row) in self.rows.iter().enumerate() {
            row.lower(mem, Self::row_at(at, j));
        }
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
    fn lift(mem: &Mem, at: u32, entities: Option<&Entities>) -> Self {
        let row = OffsetRowObj::lift(mem, at);
        let body = entities.and_then(|e| (row.body != 0).then(|| e.id(row.body)).flatten());
        HeldOffsetRow { row, body }
    }

    fn lower(&self, mem: &mut Mem, at: u32, entities: &Entities) {
        let mut row = self.row;
        if let Some(id) = self.body {
            row.body = entities.address(id);
        }
        row.lower(mem, at);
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
        let scratch = if physics == 0 { 0 } else { mem.u32(physics + PHYSICS_SCRATCH) };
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

    /// The index of the grid at `grid` among the car's.
    #[inline]
    fn grid_index(grid: u32) -> Option<usize> {
        let size = ColGrid::SIZE as u32;
        let k = grid.wrapping_sub(col_grid_at(1));
        (k.is_multiple_of(size) && k / size < CAR_GRIDS as u32).then_some((k / size) as usize)
    }

    /// Whether `grid` is one of the car's grids, whose sample bytes a step holds.
    pub fn is_car_grid(grid: u32) -> bool {
        Self::grid_index(grid).is_some()
    }

    fn holds(&self, solver: u32) -> bool {
        self.solver != 0 && solver == self.solver
    }

    /// The owned byte ranges with their names: the counts, the rows (lifted or not) and the car's grids' bytes.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut out: Vec<_> = (0..CAR_GRIDS)
            .flat_map(|k| {
                GridHitsObj::owned(col_grid_at(k as u32 + 1)).map(move |r| (r, format!("grid {} hits", k + 1)))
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

/// The held state: the counts, every row of the solver and the car's grids' bytes (the only copy once the boot is
/// done), and the event records' entity references (`+0xa0`, `+0x98`) held as `EntityId`s over a step.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionTyped {
    pub contact_count: u32,
    pub offset_count: u32,
    /// The solver's 64 contact rows and 64 offset rows (none without a solver).
    pub contact_rows: Vec<ContactRows>,
    pub offset_rows: Vec<HeldOffsetRow>,
    pub events: HashMap<u32, EventEntities>,
    pub grids: [[u8; 2]; CAR_GRIDS],
}

impl CollisionTyped {
    /// The counts, the rows and the grids' bytes as `mem` holds them, bodies held as `EntityId`s where `entities`
    /// has them.
    fn lift(mem: &Mem, image: CollisionImage, entities: Option<&Entities>) -> Self {
        let (contact_count, offset_count, contact_rows, offset_rows) = if image.solver == 0 {
            (0, 0, Vec::new(), Vec::new())
        } else {
            (
                ContactCountObj::contact_count.load(mem, image.solver),
                OffsetCountObj::offset_count.load(mem, image.solver + SOLVER_OFFSET_COUNT),
                (0..ROWS).map(|k| ContactRows::lift(mem, image.contact_rows_at(k), entities)).collect(),
                (0..ROWS).map(|k| HeldOffsetRow::lift(mem, image.offset_row_at(k), entities)).collect(),
            )
        };
        // The solver's live events registered from the image's words at the lift (the only moment they are read
        // there): every later event is recorded at its initialisation, and released ones are dropped. The count
        // word is the list's length (the passes drain exactly that many), so the walk is exactly it.
        let mut events = HashMap::new();
        if image.solver != 0 {
            let count = mem.u32(image.solver + SOLVER_EVENT_COUNT) as usize;
            let mut event = mem.u32(image.solver + SOLVER_EVENTS);
            for _ in 0..count {
                if event == 0 {
                    break;
                }
                let body = mem.u32(event + EVENT_BODY);
                let partner = mem.u32(event + EVENT_PARTNER);
                events.insert(event, EventEntities::from_addrs(body, partner, entities));
                event = mem.u32(event + EVENT_NEXT);
            }
        }
        CollisionTyped {
            contact_count,
            offset_count,
            contact_rows,
            offset_rows,
            events,
            grids: std::array::from_fn(|k| GridHitsObj::hits.load(mem, col_grid_at(k as u32 + 1))),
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
    /// The collision state built at boot for `solver`, as `mem` holds it, with the cell grid's table and links built
    /// alongside the boot's entities.
    pub fn new_at_boot(mem: &Mem, solver: u32, cells: CellTable, links: CellLinks) -> Self {
        let image = CollisionImage { solver };
        CarCollision { image, typed: RefCell::new(CollisionTyped::lift(mem, image, None)), cells, links }
    }

    /// `UpdateA720` may have moved the known car links and filled more slots after the initial boot construction: the
    /// state is read from the finished boot image, which is the last time it is.
    pub fn finish_boot(&mut self, mem: &Mem, entities: &Entities) {
        self.cells.finish_boot(mem);
        self.links = CellLinks::new_at_boot(mem, &self.cells, entities);
        *self.typed.get_mut() = CollisionTyped::lift(mem, self.image, Some(entities));
    }

    /// The world's collision state, lifted from the image (the boot construction's scoped frames, tests).
    pub fn lift(mem: &Mem) -> Self {
        let image = CollisionImage::of(mem);
        let cells = CellTable::lift(mem);
        let links = CellLinks::lift(mem, &cells);
        CarCollision { image, typed: RefCell::new(CollisionTyped::lift(mem, image, None)), cells, links }
    }

    /// The heap events' entity words to the image, at boot construction only (the pool events' words are never
    /// written: retired from their prefill).
    fn lower_heap_events(&self, mem: &mut Mem, entities: &Entities) {
        let t = self.typed.borrow();
        for (&event, &ev) in t.events.iter().filter(|(&event, _)| !super::events::is_pool_event(event)) {
            let body = ev.body_addr(Some(entities));
            if mem.u32(event + EVENT_BODY) != body {
                mem.set_u32(event + EVENT_BODY, body);
            }
            let partner = ev.partner_addr(Some(entities));
            if mem.u32(event + EVENT_PARTNER) != partner {
                mem.set_u32(event + EVENT_PARTNER, partner);
            }
        }
    }

    /// Everything the boot owns, while the boot construction's scoped frames build the
    /// image (the cell table, every link record, the counts, the rows and the grids' bytes).
    pub fn lower_boot(&self, mem: &mut Mem, entities: &Entities) {
        self.cells.lower(mem);
        self.links.lower(mem);
        let t = self.typed.borrow();
        for (k, hits) in t.grids.iter().enumerate() {
            GridHitsObj::hits.store(mem, col_grid_at(k as u32 + 1), *hits);
        }
        if self.image.solver != 0 {
            ContactCountObj::contact_count.store(mem, self.image.solver, t.contact_count);
            OffsetCountObj::offset_count.store(mem, self.image.solver + SOLVER_OFFSET_COUNT, t.offset_count);
            for (k, rows) in t.contact_rows.iter().enumerate() {
                rows.lower(mem, self.image.contact_rows_at(k), entities);
            }
            for (k, row) in t.offset_rows.iter().enumerate() {
                row.lower(mem, self.image.offset_row_at(k), entities);
            }
        }
        drop(t);
        self.lower_heap_events(mem, entities);
    }

    /// The byte ranges the typed state alone holds from the end of boot: the counts, the rows, the grids' bytes, the
    /// cell table and the link records the boot filed.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut retired = self.image.owned();
        retired.extend(self.cells.owned());
        retired.extend(self.links.retired());
        retired.extend(super::events::pool_ref_ranges());
        retired.extend(self.heap_ref_ranges());
        retired
    }

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned = self.image.owned();
        owned.extend(self.cells.owned());
        owned.extend(self.links.owned());
        owned.extend(super::events::pool_ref_ranges());
        owned.extend(self.heap_ref_ranges());
        owned
    }

    /// The held heap events' body and partner words, named (their addresses are their keys; pooled events are
    /// [`super::events::pool_ref_ranges`]' alone).
    fn heap_ref_ranges(&self) -> Vec<(Range<u32>, String)> {
        self.typed
            .borrow()
            .events
            .keys()
            .filter(|&&event| !super::events::is_pool_event(event))
            .flat_map(|&event| {
                [
                    (event + EVENT_PARTNER..event + EVENT_PARTNER + 4, format!("heap event {event:#x} partner")),
                    (event + EVENT_BODY..event + EVENT_BODY + 4, format!("heap event {event:#x} body")),
                ]
            })
            .collect()
    }

    /// The held records' words at their addresses, for the frame record's lay-over (`CarTyped::image_words`):
    /// the bodies' cell links inside the car and wheel spans. The counts, rows, grids' bytes and cell table lie
    /// outside those spans (the frame record filters), and a row's composed point stays current in the image.
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        self.links.image_words()
    }

    /// The held state as a store: its words here, the rest of the image in `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> CollisionView<'a> {
        CollisionView { mem, held: Some(self), entities: None, defs: None, stage: None }
    }

    /// The event record at `event`'s body and partner held as `EntityId`s: registered at the lift (the solver's
    /// live list) or at the event's initialisation, dropped at its release. A miss is a missed registration, not a
    /// zero: the image's word is retired and cannot back it up.
    pub fn event_entities(&self, event: u32) -> EventEntities {
        *self.typed.borrow().events.get(&event).expect("an event is registered at the lift or its initialisation")
    }

    /// The solid of `event` at `at` (`0xa0` body or `0x98` partner), resolved through the held `EntityId` table;
    /// any other word of the event is the image's.
    pub fn event_solid(&self, image: &Mem, entities: Option<&Entities>, event: u32, at: u32) -> u32 {
        let ev = self.event_entities(event);
        match at {
            EVENT_BODY => ev.body_addr(entities),
            EVENT_PARTNER => ev.partner_addr(entities),
            _ => on_image(image, |m| m.u32(event + at)),
        }
    }

    /// Records the body and partner of `event` after `init_event` writes them.
    fn record_event(&self, event: u32, body: u32, partner: u32, entities: Option<&Entities>) {
        self.typed.borrow_mut().events.insert(event, EventEntities::from_addrs(body, partner, entities));
    }

    /// Drops `event` from the held event map when it is released back to the free list.
    fn release_held_event(&self, event: u32) {
        self.typed.borrow_mut().events.remove(&event);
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
    pub fn contact(&self, mem: &Mem, at: u32) -> Option<Contact> {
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
        let composed = Vec4::load(mem, at + CONTACT_ROW_COMPOSED);
        Some(self.rows(k as usize, |r| r.rows[(first / CONTACT_ROW_SIZE) as usize].contact(composed)))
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
    defs: Option<&'a DefBlocks>,
    stage: Option<&'a StageBlocks>,
}

impl<'a> CollisionView<'a> {
    /// The image as the store (per call).
    pub fn image(mem: &'a mut Mem) -> Self {
        CollisionView { mem, held: None, entities: None, defs: None, stage: None }
    }

    /// The store with the step's held definitions (the world flags).
    pub fn with_defs(self, defs: Option<&'a DefBlocks>) -> Self {
        CollisionView { defs, ..self }
    }

    /// The store with the entity table held too (none: the bodies' words on the image).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        CollisionView { entities, ..self }
    }

    /// The store with the stage's held collision blocks too (none: the stage's data on the image).
    pub fn with_stage_blocks(self, stage: Option<&'a StageBlocks>) -> Self {
        CollisionView { stage, ..self }
    }

    /// The held stage bytes at `at..at+len` where a block holds them whole (an error past a block's end).
    #[inline]
    fn stage_slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        self.stage.and_then(|s| s.blocks().slice(at, len))
    }

    /// A word: a held stage block's where one holds it, else a body's word.
    #[inline]
    fn held_word(&self, at: u32) -> u32 {
        match self.stage_slice(at, 4) {
            Some(b) => u32::from_le_bytes(b.try_into().expect("four bytes")),
            None => self.body_word(at),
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
        self.entities.and_then(|e| e.read(at)).unwrap_or_else(|| self.mem.u32(at))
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

    #[inline]
    fn grid(&self, grid: u32) -> Option<(&'a CarCollision, usize)> {
        self.held.and_then(|h| Some((h, CollisionImage::grid_index(grid)?)))
    }

    /// The cells' lists and links held, if any.
    #[inline]
    fn links(&self) -> Option<&'a CellLinks> {
        self.held.map(|h| &h.links)
    }

    /// The grid's two sample bytes.
    fn hits(&self, grid: u32) -> [u8; 2] {
        match self.grid(grid) {
            Some((h, k)) => h.typed.borrow().grids[k],
            None => match self.stage.and_then(|s| s.grid_hits(grid)) {
                Some(hits) => hits,
                None => GridHitsObj::hits.load(self.mem, grid),
            },
        }
    }

    fn set_hits(&mut self, grid: u32, hits: [u8; 2]) {
        match self.grid(grid) {
            Some((h, k)) => h.typed.borrow_mut().grids[k] = hits,
            None => {
                if self.stage.is_none_or(|s| !s.set_grid_hits(grid, hits)) {
                    GridHitsObj::hits.store(self.mem, grid, hits);
                }
            }
        }
    }

    /// The ground hit of the ray from `from` along the unit `dir` up to `len` m (the world–car contract,
    /// `rerbr_car_contract::GroundHit`): the wheel probe's own mesh query (`collision::mesh::mesh_ray_query` over
    /// the stage's meshes, the probe's collision system) plus the material lookup as the probe derives it (the
    /// two surface tags with the 254 remap, the blend weight, and the blended wetness and soil thickness). Callable
    /// outside a step: the ray's vectors, query box, list and result record are staged in a scratch region at
    /// [`GROUND_SCRATCH`] (past the allocator heap, which no step maps), so the caller passes a memory it owns (a
    /// clone between steps, as the read API does). The region is mapped zeroed once (see
    /// [`prepare_ground_scratch`], called when it is not mapped yet) and reused: every byte a call reads it wrote
    /// earlier in the call. The probe's path is untouched.
    pub fn ground_hit(&mut self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<rerbr_car_contract::GroundHit> {
        use super::solver_hosts::SampleHost;
        use crate::collision::mesh::{mesh_ray_query, query_box_faces};
        use crate::entities::layout::sample_indexed;
        use crate::entities::material_table::Indexed;
        use crate::physics_core::layout::material;
        use crate::stage::layout::{CollisionQuery, MATERIAL_TABLE};

        /// The material samples, as the step's direct samples take them: the stage table's texel, else 0.
        struct GroundSamples(Mem);
        impl SampleHost for GroundSamples {
            fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
                match sample_indexed(&self.0, MATERIAL_TABLE, byte as u8, low, high) {
                    Indexed::Texel(texel) => texel,
                    _ => 0,
                }
            }
        }

        if !(len > 0.0) {
            return None;
        }
        const START: u32 = GROUND_SCRATCH;
        const END: u32 = GROUND_SCRATCH + 0x10;
        const OUT: u32 = GROUND_SCRATCH + 0x20;
        const LIST: u32 = GROUND_SCRATCH + 0x100;
        let end = std::array::from_fn(|k| dir[k] * len + from[k]);
        if self.mem.try_read(GROUND_SCRATCH, 4).is_none() {
            prepare_ground_scratch(self.mem);
        }
        for (at, v) in [(START, from), (END, end)] {
            for (k, lane) in v.into_iter().enumerate() {
                self.mem.set_f32(at + 4 * k as u32, lane);
            }
        }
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
        query_box_faces(self, grid, centre, half, LIST);
        let mut samples = GroundSamples(self.mem.clone());
        if mesh_ray_query(&mut samples, self, grid, START, END, OUT, LIST) == 0 {
            return None;
        }
        let mem = &*self.mem;
        let point = [0, 4, 8].map(|k| mem.f32(OUT + k));
        let normal = [0x10, 0x14, 0x18].map(|k| mem.f32(OUT + k));
        let weight = mem.f32(OUT + 0x24);
        let mut tags = [mem.u32(OUT + 0x28), mem.u32(OUT + 0x2c)];
        if tags[1] == 254 {
            tags[1] = tags[0];
        }
        // The probe's blend of the two entries (`wheel::layout::tag_blend`'s remap, `blend_ops`' plain words):
        // `(1 - w) * first + w * second` for the wetness and the soil thickness.
        let (wetness, soil_depth) = if mem.u32(material::PHYSICS_DEF) == 0 {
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
            point,
            normal,
            surface_tags: tags,
            surface_blend: weight,
            wetness,
            soil_depth,
        })
    }

    /// The ground mesh's triangles in the box `low..high` (world, m) into `out` (cleared first): the leaves
    /// `query_box_faces` lists over the probe's collision system (the tree [`CollisionView::ground_hit`] walks), the
    /// faces whose own bounds meet the box, as `[v0, v1, v2]` wound so that `(v2 - v0) x (v1 - v0)` is the face's outward
    /// normal (the side `ray_triangle` hits from). Staged in the same scratch, the probe's path untouched.
    pub fn ground_triangles(&mut self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        use crate::collision::mesh::query_box_faces;
        use crate::collision::mesh_hit::face_vertex;
        use crate::stage::layout::CollisionQuery;

        out.clear();
        const LIST: u32 = GROUND_SCRATCH + 0x100;
        if self.mem.try_read(GROUND_SCRATCH, 4).is_none() {
            prepare_ground_scratch(self.mem);
        }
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
        if query_box_faces(self, grid, centre, half, LIST) == 0 {
            return;
        }
        for index in 1..=self.list_len(LIST) {
            let record = self.list_record(LIST, index);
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

    /// A held stage block's byte where one holds it, else the image's.
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        self.stage_slice(at, 1).map_or_else(|| self.mem.u8(at), |b| b[0])
    }

    #[inline]
    fn u32(&self, at: u32) -> u32 {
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
        assert!(!self.stage_owns(at, 1), "a write to the held stage block at {at:#x}");
        self.mem.set_u8(at, value)
    }

    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        assert!(!self.stage_owns(at, 4), "a write to the held stage block at {at:#x}");
        self.mem.set_u32(at, value)
    }

    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        assert!(!self.stage_owns(at, 4), "a write to the held stage block at {at:#x}");
        self.mem.set_f32(at, value)
    }
}

impl CollisionStore for CollisionView<'_> {
    fn world_flags(&self) -> u32 {
        match self.defs {
            Some(defs) => defs.word(self.mem.u32(self.mem.u32(PHYSICS_GLOBAL) + 0x24) + 0x160cc),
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
                row.composed.store(self.mem, ContactRows::row_at(rows, index as usize) + CONTACT_ROW_COMPOSED);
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
                self.mem.set_u32(body + BODY_OFFSET_ROW, row);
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

    fn vec3(&self, at: u32) -> Vec3 {
        Vec3 { x: self.f32(at), y: self.f32(at + 4), z: self.f32(at + 8) }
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

    fn wall_latch(&self, wall: u32) -> u32 {
        self.body_word(wall + 0x214)
    }

    fn set_wall_latch(&mut self, wall: u32, value: u32) {
        self.set_body_word(wall + 0x214, value);
    }

    fn wall_mesh(&self, wall: u32) -> u32 {
        self.body_word(wall + 0x218)
    }

    fn event_body(&self, event: u32) -> u32 {
        match self.held {
            Some(h) => h.event_entities(event).body_addr(self.entities),
            None => CollisionStore::event_body(&*self.mem, event),
        }
    }

    fn event_partner(&self, event: u32) -> u32 {
        match self.held {
            Some(h) => h.event_entities(event).partner_addr(self.entities),
            None => CollisionStore::event_partner(&*self.mem, event),
        }
    }

    fn init_event(&mut self, event: u32, kind: u32, body: u32, tag: u32, payload: u32) {
        match self.held {
            // The held state records the refs (the pool events' words are retired: never written to the image;
            // the partner is the payload's word 14, at the event's +0x98).
            Some(h) => {
                self.mem.init_event_words(event, kind, tag, payload, None);
                let partner = self.mem.u32(payload + 4 * 14);
                h.record_event(event, body, partner, self.entities);
            }
            None => CollisionStore::init_event(self.mem, event, kind, body, tag, payload),
        }
    }

    fn release_event(&mut self, solver: u32, event: u32) {
        if let Some(h) = self.held {
            h.release_held_event(event);
        }
        CollisionStore::release_event(self.mem, solver, event);
    }

    fn refresh_event_materials(&mut self, event: u32) {
        let body = self.event_body(event);
        let partner = self.event_partner(event);
        let (body_flags, body_grid) = if body != 0 { (self.entity_flags(body), self.body_grid(body)) } else { (0, 0) };
        let (partner_flags, partner_grid) =
            if partner != 0 { (self.entity_flags(partner), self.body_grid(partner)) } else { (0, 0) };
        event_pool::refresh_materials_for(
            self.mem,
            event,
            body,
            body_flags,
            body_grid,
            partner,
            partner_flags,
            partner_grid,
        );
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

    fn copy_grid(&mut self, grid: u32, src: u32) {
        if self.grid(grid).is_none() && self.grid(src).is_none() {
            if let Some(stage) = self.stage {
                if let Some(bytes) = stage.blocks().slice(src, ColGrid::SIZE) {
                    let bytes = bytes.to_vec();
                    self.mem.map(grid, &bytes);
                    if let Some(hits) = stage.grid_hits(src) {
                        self.mem.map(grid + 0x688, &hits);
                    }
                    return;
                }
            }
            return CollisionStore::copy_grid(self.mem, grid, src);
        }
        // The grid's bytes, the image's around the held ones (two grids never overlap, so the parts copy as one).
        let hits_at = GridHitsObj::hits.at;
        let (after, words) = (hits_at + 2, hits_at + 4);
        self.mem.copy(grid, src, hits_at as usize);
        let hits = self.hits(src);
        self.set_hits(grid, hits);
        for k in after..words {
            self.mem.set_u8(grid + k, self.mem.u8(src + k));
        }
        self.mem.copy(grid + words, src + words, ColGrid::SIZE - words as usize);
    }

    fn clear_ray_seeds(&mut self, object: u32) {
        if self.grid(object).is_none() {
            // A held grid's seeds clear only its hit bytes (its other words are read only); the seeds run on
            // frame copies and ray objects, never on a held grid, so nothing else is cleared there.
            if self.stage.is_some_and(|s| s.set_grid_hits(object, [0, 0])) {
                return;
            }
            return CollisionStore::clear_ray_seeds(self.mem, object);
        }
        // The seeds' clears in the original's order; the sample bytes are the held grid's.
        self.set_hits(object, [0, 0]);
        for field in [0x680, 0x400, 0x408, 0x40c, 0x410] {
            self.mem.set_u32(object + field, 0);
        }
        for field in [0x68b, 0x68c, 0x68d, 0x68e] {
            self.mem.set_u8(object + field, 0);
        }
    }

    // The stage's data: meshes, trees, walls, grids and material entries. These bodies read through `Raw`,
    // which serves the held stage blocks first and the image for every other address (frame copies, scratch).

    fn tree_node(&self, node: u32) -> TreeNode {
        TreeNode { word: self.u32(node + 0x18), link: self.u32(node + 0x1c) }
    }

    fn child_pair(&self, link: u32) -> [(u32, u32); 2] {
        [(link, self.u32(link + 0x18)), (link + 0x20, self.u32(link + 0x38))]
    }

    fn tree_root(&self, owner: u32) -> u32 {
        self.u32(owner + 8)
    }

    fn list_len(&self, list: u32) -> u32 {
        self.u32(list)
    }

    fn list_record(&self, list: u32, index: u32) -> u32 {
        self.u32(list + 4 * index)
    }

    fn store_list_record(&mut self, list: u32, index: u32, record: u32) {
        self.set_u32(list + 4 * index, record)
    }

    fn mesh_table(&self, owner: u32, index: u32) -> u32 {
        self.u32(owner + 0xc + 4 * index)
    }

    fn mesh_vertex(&self, table: u32, slot: u16) -> Vec3 {
        let at = table + 12 * u32::from(slot);
        Vec3 { x: self.f32(at), y: self.f32(at + 4), z: self.f32(at + 8) }
    }

    fn face_bytes(&self, at: u32) -> [u8; 0x12] {
        match self.stage_slice(at, 0x12) {
            Some(b) => b.try_into().expect("0x12 face bytes"),
            None => std::array::from_fn(|i| self.u8(at + i as u32)),
        }
    }

    fn mesh_point(&self, block: u32, index: u32) -> Vec3 {
        let at = block + 16 * index;
        Vec3 { x: self.f32(at), y: self.f32(at + 4), z: self.f32(at + 8) }
    }

    fn mesh_tag(&self, object: u32, index: u32) -> u32 {
        self.u32(object + 0xb0 + 4 * index)
    }

    fn sat_box(&self, at: u32) -> SatBox {
        super::mesh_query::load_sat_box(self, at)
    }

    fn wall_node(&self, node: u32) -> (u32, u32) {
        (self.u32(node + 0x10), self.u32(node + 0x14))
    }

    fn wall_box(&self, node: u32) -> [f32; 4] {
        [0, 4, 8, 12].map(|k| self.f32(node + k))
    }

    fn manager_wall(&self, manager: u32) -> u32 {
        self.u32(manager + 4)
    }

    fn wall_segment(&self, mesh: u32, index: u32) -> [[f32; 2]; 4] {
        let base = mesh + 8 * index;
        std::array::from_fn(|k| {
            let at = base + 8 * k as u32;
            [self.f32(at), self.f32(at + 4)]
        })
    }

    fn leaf_count(&self, leaf: u32) -> u32 {
        self.u32(leaf + SEG_COUNT)
    }

    fn leaf_word(&self, leaf: u32, j: u32) -> u32 {
        u32::from(self.u16(self.u32(leaf + SEG_INDEX) + 2 * j))
    }

    fn collision_shape(&self, collision: u32) -> u32 {
        self.u32(collision + 0x680)
    }

    fn collision_is_sphere(&self, collision: u32) -> bool {
        self.u8(collision + 0x68a) & 4 != 0
    }

    fn collision_tag(&self, collision: u32) -> u8 {
        self.u8(collision + 0x68f)
    }

    fn shape_axis(&self, shape: u32, axis: u32) -> Vec4 {
        super::entry_box::shape_axis(self, shape, axis as usize)
    }

    fn shape_extent(&self, shape: u32, axis: u32) -> f32 {
        super::entry_box::shape_extent(self, shape, axis as usize)
    }

    fn grid_edge_count(&self, grid: u32) -> u8 {
        ColGrid::new(grid).edge_count(self)
    }

    fn grid_pair_count(&self, grid: u32) -> u8 {
        ColGrid::new(grid).pair_count(self)
    }

    fn grid_status_flag(&self, grid: u32) -> u8 {
        ColGrid::new(grid).status_flag(self)
    }

    fn grid_tag(&self, grid: u32) -> u32 {
        u32::from(ColGrid::new(grid).tag(self))
    }

    fn grid_active(&self, grid: u32) -> u8 {
        ColGrid::new(grid).active(self)
    }

    fn grid_pair(&self, grid: u32, index: u32) -> [u8; 6] {
        ColGrid::new(grid).pair(self, index as usize)
    }

    fn grid_bounds(&self, grid: u32) -> Bounds {
        grid_edges::edge_edge_bounds(self, grid)
    }

    fn grid_face_count(&self, grid: u32) -> u32 {
        grid_edges::edge_edge_face_count(self, grid)
    }

    fn grid_face_is_valid(&self, grid: u32, index: u32) -> bool {
        grid_edges::edge_edge_face_is_valid(self, grid, index)
    }

    fn grid_face(&self, grid: u32, index: u32) -> Face {
        grid_edges::edge_edge_face(self, grid, index)
    }

    fn grid_face_samples(&self, grid: u32, index: u32) -> [u8; 3] {
        grid_edges::edge_edge_sample_indices(self, grid, index)
    }

    fn grid_face_vertices(&self, grid: u32, indices: [u8; 3]) -> [Vec3; 3] {
        grid_edges::edge_edge_vertices(self, grid, indices)
    }

    fn grid_material(&self, grid: u32) -> u32 {
        grid_edges::edge_edge_hit_word(self, grid)
    }

    fn grid_sample_dimensions(&self, grid: u32) -> Option<(u16, u16)> {
        grid_edges::edge_edge_sample_dimensions(self, grid)
    }

    fn grid_vertex_samples(&self, grid: u32, indices: [u8; 3]) -> [[u8; 2]; 3] {
        grid_edges::edge_edge_vertex_samples(self, grid, indices)
    }

    fn grid_sample_bytes(&self, grid: u32, first: i32, second: i32) -> [u8; 2] {
        grid_edges::edge_edge_sample_bytes(self, grid, first, second)
    }

    fn grid_vertex(&self, grid: u32, slot: u8) -> Vec3 {
        let at = grid + (u32::from(slot) + 4) * 0x10;
        Vec3 { x: self.f32(at), y: self.f32(at + 4), z: self.f32(at + 8) }
    }

    fn grid_pair_row(&self, grid: u32, index: u32) -> [u8; 2] {
        let row = grid + index.wrapping_mul(6);
        [self.u8(row + 0x484), self.u8(row + 0x485)]
    }

    fn grid_sample_slot(&self, grid: u32, slot: u8) -> u8 {
        self.u8(grid + 0x690 + u32::from(slot))
    }

    fn grid_sample_pair(&self, grid: u32, sample: u8) -> [u8; 2] {
        let at = self.u32(grid + 0x400) + 2 * u32::from(sample);
        [self.u8(at), self.u8(at + 1)]
    }

    fn grid_half_scale(&self, grid: u32) -> f32 {
        self.f32(grid + 0x3c)
    }

    fn store_grid_bounds(&mut self, grid: u32, low: Vec4, high: Vec4, centre: Vec4, half: Vec4) {
        assert!(!self.stage_owns(grid, 0x40), "bounds stored on the held grid at {grid:#x}");
        CollisionStore::store_grid_bounds(self.mem, grid, low, high, centre, half);
    }

    fn side_suppresses(&self, event: u32, side: crate::collision::store::Side) -> bool {
        let id = match side {
            crate::collision::store::Side::Body => EVENT_MATERIAL_B,
            crate::collision::store::Side::Partner => EVENT_MATERIAL_A,
        };
        let entry = crate::physics_core::layout::material::tag_entry(
            self,
            super::mesh_query::material_manager(self),
            self.u32(event + id),
        );
        // The entry's flags word (`MATERIAL_FLAGS` in `mem_store`).
        self.u8(entry + 0x158) & 8 != 0
    }

    fn event_material(&self, event: u32) -> (u32, crate::collision::contact_solver::ContactMaterial) {
        let tag =
            crate::collision::contact_solver::pick_material_tag(super::mesh_query::load_material_pair(self, event));
        let entry =
            crate::physics_core::layout::material::tag_entry(self, super::mesh_query::material_manager(self), tag);
        let material = crate::collision::contact_solver::ContactMaterial {
            friction_fast: self.f32(entry + 0x108),
            friction_slow: self.f32(entry + 0x118),
            restitution_fast: self.f32(entry + 0x128),
            restitution_slow: self.f32(entry + 0x138),
        };
        (tag, material)
    }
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
}
