//! The entities' matrix and pair-walk ops (`crate::entities::{transform, walk, carry}`, 0x51ab70-0x51b780) as
//! Rust calls with values on the runner: rows in and out as [`Vec4`] values ([`compose_a`], [`fetch_x`],
//! [`copy_blocks`], [`fetch_y`]), node handles (`this`, `o2`, `arg`) as addresses, the destination address
//! (`out_at`) named only where the carry's passage test needs the range the caller stores to. The walk models
//! every passage on held state (the step-0 inventory found no back-out on the recorded drives), so there is one
//! path: no walk in place, no frame of its own, no `Mem` clone.

use std::cell::Ref;
use std::ops::Range;

use crate::collision::grid_copy::GridCopy;
use crate::entities::carry::{carry, carry_grid, Frames, Passage};
use crate::entities::frame::Hook;
use crate::entities::layout::Entities;
use crate::entities::layout::{self, GRID_FIRST_BOXES, GRID_SECOND_BOXES, GRID_STRIDE};
use crate::entities::store::EntityStore;
use crate::entities::walk::{Node, Walker};
use crate::mem::Mem;
use crate::rigid_body::layout::{SolidView, Vec4};
use crate::rigid_body::store::RigidStore;

use super::walks::walk_depth;
use crate::step::rigid_body::held_entities;
use crate::step::Host;

/// The row buffer a `CopyBlocks` caller sizes for: a row count is a byte in the grids (at most 255).
pub(crate) const ROWS_BUF: usize = 256;

/// The row at `at` through the held entities' view (a held solid's words read typed, the rest the image's).
/// Counted as a run when the row is a held solid's ([`Host::ran_direct`]: the call memo sees only the image).
pub(crate) fn load_row(host: &dyn Host, mem: &mut Mem, at: u32) -> Vec4 {
    let entities = held_entities(host);
    if entities.read(at).is_some() {
        host.ran_direct();
    }
    SolidView::new(mem, &entities).row(at)
}

/// The rows at `at` (see [`load_row`]).
pub(crate) fn load_rows(host: &dyn Host, mem: &mut Mem, at: u32, rows: &mut [Vec4]) {
    let entities = held_entities(host);
    if (0..rows.len() as u32).any(|k| entities.read(at + 16 * k).is_some()) {
        host.ran_direct();
    }
    let view = SolidView::new(mem, &entities);
    for (k, row) in rows.iter_mut().enumerate() {
        *row = view.row(at + 16 * k as u32);
    }
}

/// The row stored at `at` (see [`load_row`]).
pub(crate) fn store_row(host: &dyn Host, mem: &mut Mem, at: u32, row: Vec4) {
    let entities = held_entities(host);
    if entities.read(at).is_some() {
        host.ran_direct();
    }
    SolidView::new(mem, &entities).store_row(at, row);
}

/// The rows stored at `at` (see [`load_row`]).
pub(crate) fn store_rows(host: &dyn Host, mem: &mut Mem, at: u32, rows: &[Vec4]) {
    let entities = held_entities(host);
    if (0..rows.len() as u32).any(|k| entities.read(at + 16 * k).is_some()) {
        host.ran_direct();
    }
    let mut view = SolidView::new(mem, &entities);
    for (k, row) in rows.iter().enumerate() {
        view.store_row(at + 16 * k as u32, *row);
    }
}

/// `MB560` on values: `row` carried from `this`'s frame to `o2`'s (Three-Four); the caller stores the result
/// at `out_at` (named for the passage test's range).
pub(crate) fn mb560(host: &dyn Host, mem: &mut Mem, this: u32, row: Vec4, o2: u32, out_at: u32) -> Vec4 {
    let mut out = [Vec4::default()];
    carried(host, mem, Walker::RoutePairThreeFour, this, o2, &[row], out_at, &mut out);
    out[0]
}

/// `ComposeA` on values (One-Two); see [`mb560`].
pub(crate) fn compose_a(host: &dyn Host, mem: &mut Mem, this: u32, row: Vec4, o2: u32, out_at: u32) -> Vec4 {
    let mut out = [Vec4::default()];
    carried(host, mem, Walker::RoutePairOneTwo, this, o2, &[row], out_at, &mut out);
    out[0]
}

/// `ComposeB` on values (Five-Six); see [`mb560`].
pub(crate) fn compose_b(host: &dyn Host, mem: &mut Mem, this: u32, row: Vec4, o2: u32, out_at: u32) -> Vec4 {
    let mut out = [Vec4::default()];
    carried(host, mem, Walker::RoutePairFiveSix, this, o2, &[row], out_at, &mut out);
    out[0]
}

/// `FetchX` on values: the transform `this`'s matrix row carried from its node's frame to `arg`'s (One-Two).
pub(crate) fn fetch_x(host: &dyn Host, mem: &mut Mem, this: u32, arg: u32, out_at: u32) -> Vec4 {
    let t = mem.load_transform(this);
    let row = load_row(host, mem, t.matrix);
    compose_a(host, mem, t.node, row, arg, out_at)
}

/// `CopyBlocks` on values: `rows` carried from `this`'s frame to `o2`'s (One-Two, or Three-Four with
/// `three_four`) into `out` (at least as many rows as `rows`); the caller stores them at `out_at`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_blocks(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    rows: &[Vec4],
    o2: u32,
    three_four: bool,
    out_at: u32,
    out: &mut [Vec4],
) {
    let route = [Walker::RoutePairOneTwo, Walker::RoutePairThreeFour][usize::from(three_four)];
    carried(host, mem, route, this, o2, rows, out_at, out);
}

/// `FetchY` on values: the transform `this`'s contact grid copied to `out_at` (the plain copy the original
/// makes), its box tables carried from the transform's node's frame to `arg`'s into `first`/`second`; the
/// caller stores the tables at `out_at`'s box offsets. Returns the box count.
pub(crate) fn fetch_y(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    out_at: u32,
    arg: u32,
    first: &mut [Vec4],
    second: &mut [Vec4],
) -> usize {
    let t = mem.load_transform(this);
    assert!(out_at != 0, "FetchY with a null out grid");
    layout::copy_grid(mem, out_at, t.matrix);
    let count = mem.grid_count(out_at) as usize;
    assert!(count <= first.len() && count <= second.len(), "FetchY boxes {count} exceed the caller's tables");
    let mut frames = HeldFrames {
        mem,
        esp: 0,
        walk_depth: WALK_CALL,
        entities: held_entities(host),
        out: out_at..out_at + GRID_STRIDE,
        on_held: false,
    };
    frames.load(out_at + GRID_FIRST_BOXES, &mut first[..count]);
    frames.load(out_at + GRID_SECOND_BOXES, &mut second[..count]);
    assert!(
        carry_grid(&mut frames, t.node, arg, out_at, &mut first[..count], &mut second[..count]),
        "the FetchY grid walk backs out at node {:#x} to {:#x}",
        t.node,
        arg
    );
    if frames.on_held {
        host.ran_direct();
    }
    count
}

/// [`fetch_y`] with the tables on the stack and stored at `out`'s box offsets: the address form's FetchY, for
/// callers that already hold the destination. Returns `out` (eax).
pub(crate) fn fetch_y_at(host: &dyn Host, mem: &mut Mem, this: u32, out: u32, arg: u32) -> u32 {
    let (mut first, mut second) = ([Vec4::default(); GRID_BOXES], [Vec4::default(); GRID_BOXES]);
    let count = fetch_y(host, mem, this, out, arg, &mut first, &mut second);
    store_rows(host, mem, out + GRID_FIRST_BOXES, &first[..count]);
    store_rows(host, mem, out + GRID_SECOND_BOXES, &second[..count]);
    out
}

/// [`fetch_y`] as a value: the grid of the transform `this` as a copy in `arg`'s frame, the points carried (the box and
/// the rest the plain copy's). The second table's carry runs for its calls' sake: nothing reads its rows.
pub(crate) fn fetch_grid(host: &dyn Host, mem: &mut Mem, this: u32, arg: u32) -> GridCopy {
    let t = mem.load_transform(this);
    let mut grid = GridCopy::snapshot(&*mem, t.matrix);
    let count = usize::from(grid.count);
    assert!(count <= GRID_BOXES, "FetchY boxes {count} exceed the caller's tables");
    let mut unread = [Vec4::default(); GRID_BOXES];
    let mut frames = HeldFrames {
        mem,
        esp: 0,
        walk_depth: WALK_CALL,
        entities: held_entities(host),
        out: 0..0,
        on_held: false,
    };
    assert!(
        carry_grid(&mut frames, t.node, arg, 0, &mut grid.points[..count], &mut unread[..count]),
        "the FetchY grid walk backs out at node {:#x} to {:#x}",
        t.node,
        arg
    );
    if frames.on_held {
        host.ran_direct();
    }
    grid
}

/// The frames of a carry on the runner: the frame words and vtables on the image, the owners' poses the held
/// entities'.
struct HeldFrames<'a> {
    mem: &'a mut Mem,
    /// The walk marks only: where a walk in place would have entered and how far below it a child walk enters.
    /// No word is written at them (the child walks' words stay unwritten, as [`crate::entities::carry`] leaves
    /// them: their one reader was the passenger step's walk point, whose lane 3 is `crate::step::RESIDUE`).
    esp: u32,
    walk_depth: u32,
    entities: Ref<'a, Entities>,
    out: Range<u32>,
    /// Whether the carry read a held solid's pose words (as `not_kept_on_held`).
    on_held: bool,
}

impl HeldFrames<'_> {
    fn held(&self, at: u32) -> bool {
        self.entities.read(at).is_some()
    }

    fn view(&mut self) -> SolidView<'_> {
        SolidView::new(self.mem, &self.entities)
    }

    /// The `n` rows at `at`, read through the entities' view.
    fn load(&mut self, at: u32, rows: &mut [Vec4]) {
        self.on_held |= (0..rows.len() as u32).any(|k| self.held(at + 16 * k));
        let view = self.view();
        for (k, row) in (0..).zip(rows.iter_mut()) {
            *row = view.row(at + 16 * k);
        }
    }
}

impl Frames for HeldFrames<'_> {
    type Mark = (u32, u32);

    fn node(&self, at: u32) -> Node {
        self.entities.identity_node(at).unwrap_or_else(|| self.mem.load_node(at))
    }

    fn passage(&mut self, at: u32, hook: Hook) -> Option<Passage> {
        // The root identity node: its hooks keep the rows (the walk's equal-node termination means
        // no hook is called there; this answers without reading the node's words).
        if self.entities.identity_node(at).is_some() {
            return Some(Passage::Unchanged);
        }
        // The hook's call, its gate's and its owner slot's as a walk in place enters them: none of their words
        // is written here. `Passage::Points` (`CCarBody`'s scatter) is a call of the walk in place too, but no
        // reader reads its words (the tyre noise payload's `+0x46c` is `RESIDUE`, see `to_world`), so they stay
        // unwritten.
        let out = self.out.clone();
        let passage = layout::passage(&self.view(), at, hook, &out);
        if matches!(passage, Some(Passage::Body(_))) {
            let owner = self.mem.load_entity_frame(at).owner;
            self.on_held |= self.held(owner + crate::rigid_body::layout::POSITION);
        }
        passage
    }

    fn descend(&mut self, which: Walker, _receiver: u32, _o2: u32, _a: u32, _b: u32) -> (u32, u32) {
        let mark = (self.esp, self.walk_depth);
        let sp = self.esp.wrapping_sub(self.walk_depth);
        (self.esp, self.walk_depth) = (sp, walk_depth(which));
        mark
    }

    fn ascend(&mut self, (esp, walk_depth): (u32, u32)) {
        (self.esp, self.walk_depth) = (esp, walk_depth);
    }
}

/// Where an op's walk enters below its entry esp: the original pushes two saved registers (or the copy's), then the
/// walk's three words (`FetchX`: `1`, `out`, `arg`). Marks only now (see [`HeldFrames`]).
const WALK_CALL: u32 = 24;

/// The most boxes of a grid a carry takes: the first table's room before the second's.
pub(crate) const GRID_BOXES: usize = ((GRID_SECOND_BOXES - GRID_FIRST_BOXES) / 16) as usize;

/// `rows` copied into `out` and carried from `receiver`'s frame to `o2`'s by the dispatcher `route`
/// (`entities::carry`), the destination range `out_at` named for the passage test. Panics where the walk
/// backs out: a frame's hook, gate or owner slot not modelled by `layout::passage` — model it there (the
/// step-0 inventory found none on the recorded drives). Counted as a run when the carry read a held solid's
/// pose words ([`Host::ran_direct`]: the call memo sees only the image; the caller's loads and stores count
/// their own held rows).
#[allow(clippy::too_many_arguments)]
fn carried(
    host: &dyn Host,
    mem: &mut Mem,
    route: Walker,
    receiver: u32,
    o2: u32,
    rows: &[Vec4],
    out_at: u32,
    out: &mut [Vec4],
) {
    assert!(out.len() >= rows.len(), "the carry's out rows hold {} rows, asked {}", out.len(), rows.len());
    out[..rows.len()].copy_from_slice(rows);
    let mut frames = HeldFrames {
        mem,
        esp: 0,
        walk_depth: WALK_CALL,
        entities: held_entities(host),
        out: out_at..out_at + 16 * rows.len() as u32,
        on_held: false,
    };
    assert!(
        carry(&mut frames, route, receiver, o2, out_at, &mut out[..rows.len()]),
        "the value walk backs out: route {route:?} receiver {receiver:#x} o2 {o2:#x} out_at {out_at:#x}"
    );
    if frames.on_held {
        host.ran_direct();
    }
}

/// `E33Mat34::FetchX` (thiscall on `matrix`, `(out, arg)`) done here when its walk is of a node and itself, as
/// the probes' identity walks are: none of the call's words or its walk's is written and the matrix is copied;
/// returns `out` (eax). `None` when the walk would run.
pub(crate) fn fetch_x_direct(host: &dyn Host, mem: &mut Mem, matrix: u32, arg: u32) -> Option<Vec4> {
    let t = mem.load_transform(matrix);
    if t.node != arg {
        return None;
    }
    Some(load_row(host, mem, t.matrix))
}

/// `E33Mat34::M51B4C0` (`args[0]` row, thiscall on `this` with `(src, o2, out)`) or `E43PairWalk::MB560`
/// (`(a, b, c)`) run here on values; false (nothing done) for another target.
pub(crate) fn transform_direct(host: &dyn Host, mem: &mut Mem, target: u32, this: u32, args: [u32; 3]) -> bool {
    if !matches!(target, super::COPY16_WALK | super::MB560) {
        return false;
    }
    let [a, b, c] = args;
    let row = load_row(host, mem, a);
    let done =
        if target == super::MB560 { mb560(host, mem, this, row, b, c) } else { compose_a(host, mem, this, row, b, c) };
    store_row(host, mem, c, done);
    true
}
