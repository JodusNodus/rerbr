//! The collision state a step holds typed (`notes/physics.md` "Store seam"): the solver's contact and offset rows with
//! their counts, and the step-written bytes of the car's grids (the sample bytes the edge tests leave, which the event
//! builder and the grid hit take). Their tables ([`RowsHeadObj`] and [`ContactRowObj`] in [`ContactRows`],
//! [`OffsetRowObj`], the counts, [`GridHitsObj`]), the storage a step holds ([`CarCollision`]), its store
//! ([`CollisionView`]).
//!
//! The solver's rows are 59 KB and a step touches few of them (none in most steps), so a row is lifted whole when the
//! step first touches it and only lifted rows are lowered; the counts and the grids' bytes are lifted with the rest.
//! Per call (no step holds them) the view is the image. The rest stays in the image: the grids' load-time words (the
//! vertices the bodies' transforms read at their addresses, the edges, counts and sample tables), the solver's event
//! list and the events, the bodies' offset-row link (`+0x3b0`), and each contact row's composed point (`+0x40`): the
//! rigid body's contact composes it, samples it and hands it to the body's hook at its address (`CSolid::BigA`'s
//! `ComposeA`, `Sample` and slot-2 calls). The bodies' position, progress and contact-row link (`+0x140`, `+0x290`,
//! `+0x274`) are the entities' words: held ones through [`CollisionView::with_entities`], else the image.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use super::cell_links::CellLinks;
use super::cell_table::CellTable;
use super::col_grids::{col_grid_at, ColGrid};
use super::event_pool::{self, EVENT_BODY, EVENT_PARTNER};
use super::mem_store::open_rows_header;
use super::solver::{
    BODY_CONTACT_ROW, BODY_OFFSET_ROW, BODY_POSITION, BODY_PROGRESS, SOLVER_CONTACT_ROW, SOLVER_CONTACT_ROWS,
    SOLVER_OFFSET_COUNT, SOLVER_OFFSET_ROW, SOLVER_OFFSET_ROWS,
};
use crate::collision::contact_solver::ContactRow;
use crate::collision::store::CollisionStore;
use crate::entities::layout::{Entities, EntityId};
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout::PHYSICS_GLOBAL;
use crate::rigid_body::contact::Contact;
use crate::store::{Object, Raw, Tabled};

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

    /// The tables of the rows at `at`, named after `k`.
    fn tabled(k: usize, at: u32) -> impl Iterator<Item = Tabled> {
        std::iter::once(Tabled::of::<RowsHeadObj>(format!("solver rows {k}"), at)).chain(
            (0..CONTACT_ROWS)
                .map(move |j| Tabled::of::<ContactRowObj>(format!("solver rows {k} row {j}"), Self::row_at(at, j))),
        )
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

    /// The tables of the held state at their addresses: the counts, every row, the car's grids.
    pub fn tabled(&self) -> Vec<Tabled> {
        let mut out: Vec<Tabled> = (0..CAR_GRIDS)
            .map(|k| Tabled::of::<GridHitsObj>(format!("collision grid {}", k + 1), col_grid_at(k as u32 + 1)))
            .collect();
        if self.solver != 0 {
            out.push(Tabled::of::<ContactCountObj>("solver contact count", self.solver));
            out.push(Tabled::of::<OffsetCountObj>("solver offset count", self.solver + SOLVER_OFFSET_COUNT));
            out.extend((0..ROWS).flat_map(|k| ContactRows::tabled(k, self.contact_rows_at(k))));
            out.extend(
                (0..ROWS).map(|k| Tabled::of::<OffsetRowObj>(format!("solver offset row {k}"), self.offset_row_at(k))),
            );
        }
        out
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

/// The rows a step touched so far, by index, in the order it touched them (any other is still in the image). A step
/// touches few, so they are found by a walk.
#[derive(Clone, Debug, PartialEq)]
pub struct Touched<T>(Vec<(usize, T)>);

impl<T> Default for Touched<T> {
    fn default() -> Self {
        Touched(Vec::new())
    }
}

impl<T> Touched<T> {
    /// Row `k`, `lift`ed first when the step had not touched it.
    fn get(&mut self, k: usize, lift: impl FnOnce() -> T) -> &mut T {
        let at = match self.0.iter().position(|(j, _)| *j == k) {
            Some(at) => at,
            None => {
                self.0.push((k, lift()));
                self.0.len() - 1
            }
        };
        &mut self.0[at].1
    }

    /// The touched rows with their indices.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.0.iter().map(|(k, t)| (*k, t))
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

/// The held state: the counts and the car's grids' bytes, the rows a step touched so far, and the event records'
/// entity references (`+0xa0`, `+0x98`) held as `EntityId`s over a step.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionTyped {
    pub contact_count: u32,
    pub offset_count: u32,
    pub contact_rows: Touched<ContactRows>,
    pub offset_rows: Touched<HeldOffsetRow>,
    pub events: HashMap<u32, EventEntities>,
    pub grids: [[u8; 2]; CAR_GRIDS],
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
    /// Initialises a fresh [`CarCollision`] directly at boot for `solver` (counts and car-grid hit bytes start zero),
    /// with the cell grid's table and links built alongside the boot's entities.
    pub fn new_at_boot(solver: u32, cells: CellTable, links: CellLinks) -> Self {
        let image = CollisionImage { solver };
        let typed = CollisionTyped {
            contact_count: 0,
            offset_count: 0,
            contact_rows: Touched::default(),
            offset_rows: Touched::default(),
            events: HashMap::new(),
            grids: [[0; 2]; CAR_GRIDS],
        };
        CarCollision { image, typed: RefCell::new(typed), cells, links }
    }

    /// `UpdateA720` may have moved the known car links and filled more slots after the initial boot construction.
    pub fn finish_boot(&mut self, mem: &Mem, entities: &Entities) {
        self.cells.finish_boot(mem);
        self.links = CellLinks::new_at_boot(mem, &self.cells, entities);
    }

    /// The world's collision state for a step, lifted from the image: the counts and the grids' bytes (the rows when
    /// touched).
    pub fn lift(mem: &Mem) -> Self {
        let image = CollisionImage::of(mem);
        let (contact_count, offset_count) = if image.solver == 0 {
            (0, 0)
        } else {
            (
                ContactCountObj::contact_count.load(mem, image.solver),
                OffsetCountObj::offset_count.load(mem, image.solver + SOLVER_OFFSET_COUNT),
            )
        };
        let grids = std::array::from_fn(|k| GridHitsObj::hits.load(mem, col_grid_at(k as u32 + 1)));
        let typed = CollisionTyped {
            contact_count,
            offset_count,
            contact_rows: Touched::default(),
            offset_rows: Touched::default(),
            events: HashMap::new(),
            grids,
        };
        let cells = CellTable::lift(mem);
        let links = CellLinks::lift(mem, &cells);
        CarCollision { image, typed: RefCell::new(typed), cells, links }
    }

    /// Writes the held state back: the counts, the grids' bytes and every lifted row.
    pub fn lower(&self, mem: &mut Mem, entities: &Entities) {
        self.cells.lower(mem);
        self.links.lower(mem);
        let t = self.typed.borrow();
        for (k, hits) in t.grids.iter().enumerate() {
            GridHitsObj::hits.store(mem, col_grid_at(k as u32 + 1), *hits);
        }
        let image = self.image;
        if image.solver == 0 {
            return;
        }
        ContactCountObj::contact_count.store(mem, image.solver, t.contact_count);
        OffsetCountObj::offset_count.store(mem, image.solver + SOLVER_OFFSET_COUNT, t.offset_count);
        for (k, rows) in t.contact_rows.iter() {
            rows.lower(mem, image.contact_rows_at(k), entities);
        }
        for (k, row) in t.offset_rows.iter() {
            row.lower(mem, image.offset_row_at(k), entities);
        }
        for (&event, &ev) in &t.events {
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

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned = self.image.owned();
        owned.extend(self.cells.owned());
        owned.extend(self.links.owned());
        owned
    }

    /// The held state as a store: its words here, the rest of the image in `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> CollisionView<'a> {
        CollisionView { mem, held: Some(self), entities: None }
    }

    /// The event record at `event`'s body and partner held as `EntityId`s (lifted from `image` on first touch).
    pub fn event_entities(&self, image: &Mem, entities: Option<&Entities>, event: u32) -> EventEntities {
        let mut t = self.typed.borrow_mut();
        *t.events.entry(event).or_insert_with(|| {
            let body = on_image(image, |m| m.u32(event + EVENT_BODY));
            let partner = on_image(image, |m| m.u32(event + EVENT_PARTNER));
            EventEntities::from_addrs(body, partner, entities)
        })
    }

    /// The solid of `event` at `at` (`0xa0` body or `0x98` partner), resolved through the held `EntityId` table.
    pub fn event_solid(&self, image: &Mem, entities: Option<&Entities>, event: u32, at: u32) -> u32 {
        let ev = self.event_entities(image, entities, event);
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

    /// The contact rows `k`, lifted from `image` when the step had not touched them.
    fn rows<T>(&self, image: &Mem, entities: Option<&Entities>, k: usize, f: impl FnOnce(&mut ContactRows) -> T) -> T {
        let mut t = self.typed.borrow_mut();
        let at = self.image.contact_rows_at(k);
        f(t.contact_rows.get(k, || on_image(image, |m| ContactRows::lift(m, at, entities))))
    }

    /// The offset row `k`, lifted from `image` when the step had not touched it.
    fn offset_row<T>(
        &self,
        image: &Mem,
        entities: Option<&Entities>,
        k: usize,
        f: impl FnOnce(&mut HeldOffsetRow) -> T,
    ) -> T {
        let mut t = self.typed.borrow_mut();
        let at = self.image.offset_row_at(k);
        f(t.offset_rows.get(k, || on_image(image, |m| HeldOffsetRow::lift(m, at, entities))))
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
        Some(self.rows(mem, None, k as usize, |r| r.rows[(first / CONTACT_ROW_SIZE) as usize].contact(composed)))
    }

    /// The count of the contact rows at `rows`, when they are the held solver's.
    pub fn row_count(&self, mem: &Mem, rows: u32) -> Option<u32> {
        let k = self.image.contact_index(rows)?;
        Some(self.rows(mem, None, k, |r| r.head.count))
    }

    /// Clears the body word of the contact rows at `rows` (the car's respawn), when they are the held solver's; false
    /// for any other address.
    pub fn clear_row_body(&self, mem: &Mem, rows: u32) -> bool {
        let Some(k) = self.image.contact_index(rows) else {
            return false;
        };
        self.rows(mem, None, k, |r| {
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
}

impl<'a> CollisionView<'a> {
    /// The image as the store (per call).
    pub fn image(mem: &'a mut Mem) -> Self {
        CollisionView { mem, held: None, entities: None }
    }

    /// The store with the entity table held too (none: the bodies' words on the image).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        CollisionView { entities, ..self }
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
            None => GridHitsObj::hits.load(self.mem, grid),
        }
    }

    fn set_hits(&mut self, grid: u32, hits: [u8; 2]) {
        match self.grid(grid) {
            Some((h, k)) => h.typed.borrow_mut().grids[k] = hits,
            None => GridHitsObj::hits.store(self.mem, grid, hits),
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
        const CENTRE: u32 = GROUND_SCRATCH + 0x60;
        const HALF: u32 = GROUND_SCRATCH + 0x70;
        const TMP: u32 = GROUND_SCRATCH + 0x80;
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
        for k in 0..3 {
            self.mem.set_f32(CENTRE + 4 * k as u32, from[k] + dir[k] * len * 0.5);
            self.mem.set_f32(HALF + 4 * k as u32, (dir[k] * len * 0.5).abs());
        }
        let grid = CollisionQuery::WheelProbe.system(self.mem);
        query_box_faces(self, grid, CENTRE, HALF, LIST, TMP);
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
            let manager = material::manager(mem);
            let blended = |at: u32| {
                let first = mem.f32(material::tag_entry(mem, manager, tags[0]) + at);
                let second = mem.f32(material::tag_entry(mem, manager, tags[1]) + at);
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
        const CENTRE: u32 = GROUND_SCRATCH + 0x60;
        const HALF: u32 = GROUND_SCRATCH + 0x70;
        const TMP: u32 = GROUND_SCRATCH + 0x80;
        const LIST: u32 = GROUND_SCRATCH + 0x100;
        if self.mem.try_read(GROUND_SCRATCH, 4).is_none() {
            prepare_ground_scratch(self.mem);
        }
        let centre: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let half: [f32; 3] = std::array::from_fn(|k| (high[k] - low[k]).abs() * 0.5);
        for k in 0..3 {
            self.mem.set_f32(CENTRE + 4 * k as u32, centre[k]);
            self.mem.set_f32(HALF + 4 * k as u32, half[k]);
        }
        let grid = CollisionQuery::WheelProbe.system(self.mem);
        if query_box_faces(self, grid, CENTRE, HALF, LIST, TMP) == 0 {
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
}

impl CollisionStore for CollisionView<'_> {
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
            Some(h) => h.rows(self.mem, self.entities, index as usize, |r| r.body_addr(self.entities)),
            None => CollisionStore::solver_contact_body(&*self.mem, solver, index),
        }
    }

    fn open_contact_row(&mut self, rows: u32, body: u32) {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(self.mem, self.entities, k, |r| {
                r.set_body(body, self.entities);
                r.head.count = 0;
            }),
            None => open_rows_header(self.mem, rows, body),
        }
        self.set_body_contact_rows(body, rows);
    }

    fn contact_row_count(&self, rows: u32) -> u32 {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(self.mem, self.entities, k, |r| r.head.count),
            None => CollisionStore::contact_row_count(&*self.mem, rows),
        }
    }

    fn set_contact_row_count(&mut self, rows: u32, count: u32) {
        match self.contact_rows(rows) {
            Some((h, k)) => h.rows(self.mem, self.entities, k, |r| r.head.count = count),
            None => CollisionStore::set_contact_row_count(self.mem, rows, count),
        }
    }

    fn store_contact_row(&mut self, rows: u32, index: u32, row: &ContactRow) {
        match self.contact_rows(rows).filter(|_| index < CONTACT_ROWS as u32) {
            Some((h, k)) => {
                h.rows(self.mem, self.entities, k, |r| r.rows[index as usize] = ContactRowObj::of(row));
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
            Some((h, k)) => h.offset_row(self.mem, self.entities, k, |r| r.body_addr(self.entities)),
            None => CollisionStore::offset_row_body(&*self.mem, row),
        }
    }

    fn offset_row_count(&self, row: u32) -> u32 {
        match self.offset_row(row) {
            Some((h, k)) => h.offset_row(self.mem, self.entities, k, |r| r.row.count),
            None => CollisionStore::offset_row_count(&*self.mem, row),
        }
    }

    fn set_offset_row_count(&mut self, row: u32, count: u32) {
        match self.offset_row(row) {
            Some((h, k)) => h.offset_row(self.mem, self.entities, k, |r| r.row.count = count),
            None => CollisionStore::set_offset_row_count(self.mem, row, count),
        }
    }

    fn offset(&self, row: u32, index: u32) -> Vec4 {
        match self.offset_row(row).filter(|_| index < 8) {
            Some((h, k)) => h.offset_row(self.mem, self.entities, k, |r| r.row.offsets[index as usize]),
            None => CollisionStore::offset(&*self.mem, row, index),
        }
    }

    fn store_offset(&mut self, row: u32, index: u32, value: Vec4) {
        match self.offset_row(row).filter(|_| index < 8) {
            Some((h, k)) => h.offset_row(self.mem, self.entities, k, |r| r.row.offsets[index as usize] = value),
            None => CollisionStore::store_offset(self.mem, row, index, value),
        }
    }

    fn open_offset_row(&mut self, row: u32, body: u32) {
        match self.offset_row(row) {
            Some((h, k)) => {
                h.offset_row(self.mem, self.entities, k, |r| {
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
        Vec4::from([0, 4, 8, 12].map(|k| f32::from_bits(self.body_word(at + k))))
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
        self.body_word(object + 0x60)
    }

    fn mesh_block(&self, object: u32) -> u32 {
        self.body_word(object + 0xa0)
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
            Some(h) => h.event_entities(self.mem, self.entities, event).body_addr(self.entities),
            None => CollisionStore::event_body(&*self.mem, event),
        }
    }

    fn event_partner(&self, event: u32) -> u32 {
        match self.held {
            Some(h) => h.event_entities(self.mem, self.entities, event).partner_addr(self.entities),
            None => CollisionStore::event_partner(&*self.mem, event),
        }
    }

    fn init_event(&mut self, event: u32, kind: u32, body: u32, tag: u32, payload: u32) {
        CollisionStore::init_event(self.mem, event, kind, body, tag, payload);
        if let Some(h) = self.held {
            let partner = self.mem.u32(event + EVENT_PARTNER);
            h.record_event(event, body, partner, self.entities);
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
