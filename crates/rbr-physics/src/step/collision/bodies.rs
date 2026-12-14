//! `CBody`'s own slots and links: the grid, the corners (`VfCC`), `Vf40`, the bounds and the filtered notify.

use crate::collision::layout::body_hosts::{BodyResetHost, ClearGridHost, CornerHost};
use crate::collision::layout::cell_links::{self, HeldLinks};
use crate::collision::layout::links::{self, NotifyFilteredHost};
use crate::collision::layout::state::StateHost;
use crate::collision::layout::{self, Body, CellLink, Vec4};
use crate::collision::overlap;
use crate::mem::Mem;
use crate::physics_core::layout::detect_calls::{self as detect, GridHost};

use super::Callees;
use crate::step::Host;

/// The original callees of `CBody::CState::Unk44`: the owner's slot 12 (thiscall, `+0x30` of its vtable), and the wall
/// sync (E37, `CColGrid::SyncGrid`), at `sp` (0: placed by the host). `mem` reads the owner's vtable.
struct StateCallees<'a> {
    host: &'a dyn Host,
    mem: Mem,
    sp: u32,
}

impl StateHost for StateCallees<'_> {
    fn owner_transform(&mut self, owner: u32) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, owner)
    }

    fn owner_grid(&mut self, mem: &Mem, owner: u32) -> u32 {
        self.host.typed().entities.grid_at(owner).unwrap_or_else(|| Body::new(owner).grid(mem))
    }

    fn reset_bounds_words(&mut self, mem: &mut Mem, lower: u32, upper: u32, lower_val: u32, upper_val: u32) {
        let entities = &self.host.typed().entities;
        for lane in 0..3 {
            entities.set_word(mem, lower + lane * 4, lower_val);
            entities.set_word(mem, upper + lane * 4, upper_val);
        }
    }

    fn sync_grid(&mut self, wall: u32, body: u32, vec_a: u32, vec_b: u32) -> u32 {
        self.host.ran_direct();
        super::sync_grid_at(self.host, &mut self.mem, wall, body, vec_a, vec_b)
            .expect("edge count above the scratch window")
    }
}

/// `CBody::CState::Unk44` (0x4e33e0) on `state` as a call at `sp` (0: placed by the host) makes it, run here as its
/// binding runs it, its calls where they land below the call's entry, counted as a run ([`Host::ran_direct`]).
pub(crate) fn reset_state_at(host: &dyn Host, mem: &Mem, state: u32) -> u32 {
    let mut mem = mem.clone();
    let below = (crate::step::enter(host, 0) - 0x1000) & !0xf;
    let mut calls = StateCallees { host, mem: mem.clone(), sp: below };
    layout::reset_bounds(&mut calls, &mut mem, state)
}

/// `run` on the cells' lists a step holds (`CellLinks::view`) when the link at `link` moves between cells' lists
/// (`to` the list it goes to, 0 for none: `CellLinks::moves`); `None` per call and for any other list, which is the
/// image's.
pub(crate) fn on_cell_links<T>(
    host: &dyn Host,
    mem: &Mem,
    link: u32,
    to: u32,
    run: impl FnOnce(&mut HeldLinks) -> T,
) -> Option<T> {
    let typed = host.typed();
    let links = &typed.car.collision.links;
    links.moves(mem, link, to).then(|| run(&mut links.view(mem)))
}

/// A cell list's first link or a link's next (the word at `at`) as the step leaves it: the held record's while a step
/// holds the cells' lists, else the image's.
pub(crate) fn cell_word(host: &dyn Host, mem: &Mem, at: u32) -> u32 {
    host.typed().car.collision.links.next(mem, at)
}

/// `CLink::Unlink` (0x47d160) on the link, as the binding runs it: the pointer the original read last. A cell's
/// link unlinks from the held lists while a step holds them.
pub(crate) fn unlink_at(host: &dyn Host, mem: &mut Mem, link: u32) -> u32 {
    on_cell_links(host, mem, link, 0, |l| cell_links::unlink(l, link)).unwrap_or_else(|| layout::unlink(mem, link))
}

/// A body's cell link moved to `cell`, as the binding moves it: on the held lists while a step holds them, else
/// the image's.
pub(crate) fn move_to_cell_at(host: &dyn Host, mem: &mut Mem, link: u32, cell: u32) {
    if on_cell_links(host, mem, link, cell, |l| cell_links::move_to_cell(l, link, cell)).is_none() {
        layout::move_to_cell(mem, link, cell);
    }
}

/// `CCellGrid::LookupTwin` (0x4e03b0) on `grid` with `(x, y)`: the point's link, lazily building the cell block on
/// the held table while a step holds it, else on the image.
pub(crate) fn lookup_twin_at(host: &dyn Host, mem: &mut Mem, grid: u32, x: f32, y: f32) -> u32 {
    host.ran_direct();
    let mut alloc = Callees(host);
    let t = host.typed();
    let c = &t.car.collision;
    let held = c.cells.link_or_build(&mut alloc, mem, grid, x, y, |block, image| c.links.add_block(image, block));
    drop(t);
    held.unwrap_or_else(|| layout::cell_link_at(&mut alloc, mem, grid, x, y))
}

/// The cell registration of the pose and window steps on the cell table and lists a step holds: `CCellGrid::LookupTwin`
/// on the grid at `grid` at `(x, y)`, then `CCar::AppendA980` of the link at `link` to the point's cell, without the
/// calls or their words (placed at `sp`: none is read after them, residue audit), counted as two runs. False (nothing
/// done) per call and for a cell with no link block yet, where the caller calls.
pub(crate) fn register_cell_direct(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    grid: u32,
    link: u32,
    x: f32,
    y: f32,
) -> bool {
    let typed = host.typed();
    let c = &typed.car.collision;
    let Some(CellLink::Link(cell)) = c.cells.link_at(grid, x, y) else {
        return false;
    };
    if !c.links.moves(mem, link, cell) || sp == 0 {
        return false;
    }
    cell_links::move_to_cell(&mut c.links.view(mem), link, cell);
    host.ran_direct();
    host.ran_direct();
    true
}

/// `E45_M40C0` (`lo`, `hi`, `out`) entered at `sp` (0: placed by the host) on the cell table a step holds, as values:
/// the box's four cells (`physics_core::layout::detect_calls::box_cells_of`), each corner's link read from the held
/// table, without the binding, the lookups or their words (none is read after them: residue audit). The caller writes
/// the cells to its frame. `None` (nothing done) per call, for another grid and for a
/// corner whose cell has no link block yet, where the caller calls.
pub(crate) fn box_cells_direct(host: &dyn Host, mem: &mut Mem, lo: u32, hi: u32) -> Option<[u32; 4]> {
    struct Held<'a> {
        cells: &'a crate::collision::layout::CellTable,
        found: u32,
        all: bool,
    }
    impl GridHost for Held<'_> {
        fn cell_link_at(&mut self, grid: u32, x: f32, y: f32) -> u32 {
            match self.cells.link_at(grid, x, y) {
                Some(CellLink::Link(link)) => {
                    self.found += 1;
                    link
                }
                _ => {
                    self.all = false;
                    0
                }
            }
        }
    }
    let typed = host.typed();
    let mut held = Held { cells: &typed.car.collision.cells, found: 0, all: true };
    let cells = detect::box_cells_of(mem, &typed.defs.blocks, &mut held, lo, hi);
    let (all, found) = (held.all, held.found);
    if !all {
        return None;
    }
    // Counted as the run of M40C0 and of each lookup, as the in-place calls were.
    for _ in 0..=found {
        host.ran_direct();
    }
    Some(cells)
}

/// `CBody::Vf40` (0x4e1120) on `body` entered at `sp`; returns the base walk's result.
pub(crate) fn body_vf40_at(host: &dyn Host, mem: &Mem, body: u32) -> u32 {
    host.ran_direct();
    let esp = host.call_esp(0);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    layout::reset_body(&mut Vf40Callees { host, mem, sp: esp }, body)
}

/// The original callees of CBody's own methods, run through the host: thiscall on the state and on the body, and
/// `E33Mat34::FetchX` on a corner matrix.
pub(crate) struct BodyCallees<'a>(pub(crate) &'a dyn Host);

impl ClearGridHost for BodyCallees<'_> {
    fn sync_grid(&mut self, grid: u32, source: u32, lower: u32, upper: u32) -> u32 {
        self.0.ran_direct();
        let mut out = 0;
        self.0.with_image(&mut |mem| {
            out = super::sync_grid_at(self.0, mem, grid, source, lower, upper)
                .expect("edge count above the scratch window");
            None
        });
        out
    }
}

impl CornerHost for BodyCallees<'_> {
    fn fetch_x(&mut self, matrix: u32, out: u32, worker: u32) -> u32 {
        self.0
            .with_image(&mut |mem| {
                let done = crate::step::entities::fetch_x(self.0, mem, matrix, worker, out);
                crate::step::entities::store_row(self.0, mem, out, done);
                Some(out)
            })
            .expect("FetchX requires runner image")
    }
}

/// `CBody::VfCC` (thiscall on `body`, `(first, second)`) entered at `sp`, run here (the probes call it on each body
/// in their cells): none of the call's words written, then [`body_vf_cc`]'s
/// port, its `FetchX` calls placed where the runner places a call below the entry and done here when they can
/// ([`crate::step::entities::fetch_x_direct`]). Returns the flag (eax); `None` (nothing written) on a host that runs the
/// original.
///
/// `last` is the call before it in the same probe kernel, whose corners are the same: while nothing has run since
/// ([`Host::entered`]) and its fetches were direct, this call's fetches would write the words they wrote, so only the
/// call's own words are written and its corners tested.
pub(crate) fn body_vf_cc_direct(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    body: u32,
    first: u32,
    second: u32,
    last: &mut Option<VfCcCorners>,
) -> Option<u32> {
    if sp == 0 {
        return None;
    }
    let key = (sp, first, second, host.entered());
    if let Some(VfCcCorners { corners: [lo, hi], .. }) = last.filter(|c| c.key == key) {
        return Some(u32::from({
            let (lower, upper) = match host.typed().entities.bounds_at(body) {
                Some((l, u)) => (Vec4::from(l), Vec4::from(u)),
                None => {
                    let b = Body::new(body).bounds(mem);
                    (b.lower, b.upper)
                }
            };
            overlap::corners_overlap_bounds(lower, upper, lo, hi)
        }));
    }
    let scratch = sp - 0x800;
    let mut calls = DirectVfCcCalls { mem: mem.clone(), host, direct: true };
    let flag = super::on_collision(host, mem, |s| layout::aabb_pretest(&mut calls, s, body, first, second, scratch));
    *last = calls.direct.then(|| VfCcCorners {
        key: (sp, first, second, host.entered()),
        corners: [Vec4::load(mem, scratch), Vec4::load(mem, scratch + 16)],
    });
    Some(flag)
}

/// The corners a direct `CBody::VfCC` fetched ([`body_vf_cc_direct`]), keyed by its entry sp, its two corner
/// arguments and the host's runs entered after it.
#[derive(Clone, Copy)]
pub(crate) struct VfCcCorners {
    key: (u32, u32, u32, u64),
    corners: [Vec4; 2],
}

impl VfCcCorners {
    /// The corners, for a call at `sp` with the corner arguments `first` and `second` while the host has entered
    /// `entered` runs: what that call's fetches would give.
    pub(crate) fn for_call(&self, sp: u32, first: u32, second: u32, entered: u64) -> Option<[Vec4; 2]> {
        (self.key == (sp, first, second, entered)).then_some(self.corners)
    }
}

/// [`body_vf_cc_direct`]'s `FetchX` calls on values; `direct` until one is run by the host.
struct DirectVfCcCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    direct: bool,
}

impl CornerHost for DirectVfCcCalls<'_> {
    fn fetch_x(&mut self, matrix: u32, out: u32, worker: u32) -> u32 {
        match crate::step::entities::fetch_x_direct(self.host, &mut self.mem, matrix, out, worker) {
            Some(eax) => eax,
            None => {
                self.direct = false;
                let done = crate::step::entities::fetch_x(self.host, &mut self.mem, matrix, worker, out);
                crate::step::entities::store_row(self.host, &mut self.mem, out, done);
                out
            }
        }
    }
}

/// `CBody::Vf40`'s two calls at the original's stack pointers, from its entry `sp`: the state's slot 0x44 below the
/// return address and the saved esi, then the tail jump to `CEntity::Vf40` at the entry itself.
pub(crate) struct Vf40Callees<'a> {
    pub(crate) host: &'a dyn Host,
    pub(crate) mem: &'a Mem,
    pub(crate) sp: u32,
}

impl BodyResetHost for Vf40Callees<'_> {
    fn reset_state(&mut self, state: u32) -> u32 {
        reset_state_at(self.host, self.mem, state)
    }

    fn reset_entity(&mut self, body: u32) -> u32 {
        crate::step::entities::walk_at(self.host, self.mem, self.sp, body, crate::step::entities::EntityWalk::Name)
    }
}

/// The visitor's slot 1 (`Vf04`, thiscall with the body) that `CBodyLink::NotifyFiltered` calls, at its entry stack
/// pointer: below the return address, the saved esi and edi and the pushed body.
struct Notify<'a> {
    host: &'a dyn Host,
    sp: u32,
}

impl NotifyFilteredHost for Notify<'_> {
    fn first(&self, mem: &Mem, head: u32) -> u32 {
        cell_word(self.host, mem, head)
    }

    fn next(&self, mem: &Mem, link: u32) -> u32 {
        cell_word(self.host, mem, link)
    }

    fn visit(&mut self, mem: &mut Mem, visitor: u32, body: u32) -> u32 {
        let target = mem.u32(mem.u32(visitor) + 4);
        assert!(
            crate::step::physics_core::dispatch_detector_vf04(self.host, mem, self.sp, target, visitor, body),
            "unknown body-link visitor {target:#x}"
        );
        0
    }
}

/// `CBodyLink::NotifyFiltered` entered at `esp` on the list head with the visitor, as the binding runs it.
pub(crate) fn notify_filtered_at(host: &dyn Host, mem: &mut Mem, esp: u32, head: u32, visitor: u32) {
    let mut calls = Notify { host, sp: esp - 0x10 };
    links::notify_filtered(mem, head, visitor, &mut calls);
}

/// `CBody::Vf11C` on `body` with `(lo, hi)` entered at `sp`, run here, its two copies too, none of
/// the calls' words written; false (nothing done) without a given `sp`.
pub(crate) fn body_box_direct(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32, lo: u32, hi: u32) -> bool {
    if sp == 0 {
        return false;
    }
    let (lower, upper) = Body::new(body).bounds_at();
    crate::step::rigid_body::with_solids(host, mem, |s| {
        for (to, from) in [(lo, lower), (hi, upper)] {
            layout::vec4_copy_from(s, to, from);
        }
    });
    true
}
