//! The detectors' `Vf04`s, the collide window and pass (`CPhysics::CollideWork`, `Work6a70`) and the penetration
//! detector's constructor.

use crate::collision::grid_copy::{FramedGrid, GridCopy};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::Xy;
use crate::physics_core::layout;
use crate::physics_core::layout::detect_calls::{self as detect, PenetrationHost};
use crate::physics_core::layout::detector_hosts::{
    CollideHost, CollisionRunHost, EntityGates, Giant, GiantHost, KernelHost, KernelTest, L1CollHost, L1PenHost,
    L2CollHost, L2PenHost, PenCheckHost,
};

use super::slots::vslot;
use crate::step::entities::EntityWalk;
use crate::step::{Ctx, Host};

/// A detector's calls on the original, holding its frame `b` (the original's esp after its prologue,
/// `layout::detector_frame`). Each call enters at the depth the original's pushes give, and what a callee takes by
/// address is staged in the frame's slots, which each detector's impl names.
struct Detector<'a> {
    mem: Mem,
    host: &'a dyn Host,
    b: u32,
    /// The probe kernel's last direct `CBody::VfCC` (`kernel_collect` writes none of the words its fetches read or
    /// write while it walks the cells), `None` elsewhere.
    vf_cc: Option<Option<crate::step::collision::VfCcCorners>>,
    /// An `E46L2Detector`'s two grids (its `+0x18` and `+0x1c`), the L1 detector's copies of `other`.
    grids: Option<&'a [GridCopy; 2]>,
}

/// The detector at `detector` on `node` (its `Vf04`, slot 1), then on `walked`'s children (`CEntity::E43_Walk1F0`,
/// 0x51a1f0), both entered at `sp`.
fn visit(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    detector: u32,
    grids: Option<&[GridCopy; 2]>,
    node: u32,
    walked: u32,
) {
    let target = vslot(mem, detector, 4);
    assert!(dispatch_detector_vf04(host, mem, sp, target, detector, grids, node), "unknown detector {target:#x}");
    crate::step::entities::walk_at(host, mem, sp, walked, EntityWalk::PreOrder(detector, grids));
}

impl Detector<'_> {
    /// The calls of the detector entered at `entry`, with `locals` words of locals.
    fn new_at<'a>(host: &'a dyn Host, mem: Mem, entry: u32, locals: u32) -> Detector<'a> {
        let b = layout::detector_frame(entry, locals);
        Detector { mem, host, b, vf_cc: None, grids: None }
    }

    /// Slot 0x118: the entity's collision grid, dispatched on its kind (the probes ask each body in their
    /// cells twice).
    fn grid_at(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, entity)
    }

    /// Slots 0x30 and 0x34: the entity's two frames, through the kind dispatch (the calls take no words).
    fn frame_of(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, entity)
    }

    fn second_frame_of(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::second_frame_of(self.host, &self.mem, entity)
    }

    /// `E37GridOps::M6610` (0x4f6610): `grid` from `frame` into `other_frame`, as a value.
    fn copy_of(&mut self, grid: u32, frame: u32, other_frame: u32) -> GridCopy {
        self.host.ran_direct();
        crate::step::collision::copy_grid_value_at(self.host, &mut self.mem, grid, frame, other_frame)
            .expect("a grid with one point, or none with a source")
    }

    /// `E37GridOps::M6610` on a grid the detector holds as a value.
    fn carried(&mut self, grid: &GridCopy, frame: u32, other_frame: u32) -> GridCopy {
        self.host.ran_direct();
        crate::step::collision::carry_grid_copy(self.host, &mut self.mem, grid.clone(), frame, other_frame)
            .expect("a grid with one point")
    }

    /// `E38RayClear` (0x4f6740) on a grid of the frame, which the detector holds as a value.
    fn cleared(&mut self) {
        self.host.ran_direct();
    }

    /// The pair object at `at`: its two words. Returns `at`.
    fn pair(&mut self, at: u32, first: u32, second: u32) -> u32 {
        self.mem.set_u32(at, first);
        self.mem.set_u32(at + 4, second);
        at
    }

    /// Slot 0xcc of `entity` with the pair objects at `lo` and `hi`: whether it overlaps their box.
    fn overlaps_box(&mut self, entity: u32, lo: u32, hi: u32) -> u32 {
        let mut none = None;
        let last = self.vf_cc.as_mut().unwrap_or(&mut none);
        crate::step::entities::dispatch::overlaps_box(self.host, &mut self.mem, entity, self.b - 0xc, lo, hi, last)
    }

    /// Slot 0xd0 of `entity`: the penetration response with `grid` (carried from `other`'s node), through the kind
    /// dispatch.
    fn response(&mut self, entity: u32, grid: &GridCopy, other: u32, extra: u32) -> u32 {
        crate::step::entities::dispatch::penetration_response(
            self.host,
            &mut self.mem,
            entity,
            self.b - 0x10,
            FramedGrid { grid, node: other },
            other,
            extra,
        )
    }

    /// Slot 0x120 of `entity`: its box, the corners into `lo` and `hi`, through the kind dispatch.
    fn box_into(&mut self, entity: u32, lo: u32, hi: u32) -> (Vec4, Vec4) {
        let sp = self.b - 0xc;
        crate::step::entities::dispatch::entity_box(self.host, &mut self.mem, entity, sp, lo, hi)
    }

    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi`, staged at `lo_at` and `hi_at`, into
    /// `out`.
    fn cells_into(&mut self, lo: Xy, hi: Xy, [lo_at, hi_at, out]: [u32; 3]) -> [u32; 4] {
        for (at, corner) in [(lo_at, lo), (hi_at, hi)] {
            self.mem.set_f32(at, corner.x);
            self.mem.set_f32(at + 4, corner.y);
        }
        match crate::step::collision::box_cells_direct(self.host, &mut self.mem, lo, hi) {
            Some(found) => {
                layout::set_cells(&mut self.mem, out, found);
                found
            }
            None => {
                super::box_cells_at(self.host, &mut self.mem, lo_at, hi_at, out);
                [0, 1, 2, 3].map(|k| self.mem.u32(out + 4 * k))
            }
        }
    }

    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the detector at `detector`.
    fn notify(&mut self, cell: u32, detector: u32, grids: Option<&[GridCopy; 2]>) {
        // The port, counted as its run: it enters no call's words, as the in-place call did.
        self.host.ran_direct();
        crate::step::collision::notify_filtered_at(self.host, &mut self.mem, self.b - 8, cell, detector, grids);
    }
}

impl EntityGates for Detector<'_> {
    fn entity_grid(&mut self, entity: u32) -> u32 {
        self.grid_at(entity)
    }

    fn grid_disabled(&mut self, grid: u32) -> bool {
        // The grid's word through the collision store: a bank grid's is a held block's.
        grid != 0 && crate::step::collision::grid_word_at(self.host, &self.mem, grid, 0x67c) != 0
    }

    fn grid_active(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::grid_active(self.host, &self.mem, entity)
    }

    fn has_grid(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::has_grid(self.host, &self.mem, entity)
    }

    fn child_gate(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::takes_part(self.host, &mut self.mem, entity)
    }

    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32 {
        crate::step::entities::exclusion_test_at(self.host, entity, other)
    }
}

/// `CL2GiganticPenetrationDetector::Vf04`'s frame: the pair objects at `+0x10` and `+0x18`, the box's high corner at
/// `+0x20` and low corner at `+0x30`; the owner's grid in `other`'s frame (`+0x40`) and in its second (`+0x6f0`) are
/// values.
impl GiantHost for Detector<'_> {
    fn boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4, GridCopy) {
        let other_frame = self.second_frame_of(other);
        let frame = self.second_frame_of(owner);
        let grid = self.grid_at(owner);
        let second = self.copy_of(grid, frame, other_frame);
        let other_frame = self.frame_of(other);
        let frame = self.frame_of(owner);
        let grid = self.grid_at(owner);
        let first = self.copy_of(grid, frame, other_frame);
        // `E33Vec4::MinMaxA` (0x4e0ae0) on the two grids' boxes: its binding reads nothing but its arguments, so it
        // runs here, counted as its run.
        self.host.ran_direct();
        (second.low.min_lanes(first.low), second.high.max_lanes(first.high), first)
    }

    fn overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32 {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x30);
        hi.store(&mut self.mem, b + 0x20);
        let hi = self.pair(b + 0x10, b + 0x20, other);
        let lo = self.pair(b + 0x18, b + 0x30, other);
        self.overlaps_box(other, lo, hi)
    }

    fn pair_response(&mut self, owner: u32, other: u32, extra: u32, grid: &GridCopy) -> u32 {
        self.response(owner, grid, other, extra)
    }

    fn clear_grids(&mut self) {
        self.cleared();
        self.cleared();
    }
}

/// `E46L1PenDetector::Vf04`'s frame: the box's high corner at `+0x20` and low corner at `+0x30`, the giant detector
/// at `+0x40`, the cells at `+0x80`, the L2 detector at `+0x90` (its grid at its `+0x30` is read by nothing).
impl L1PenHost for Detector<'_> {
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.box_into(entity, self.b + 0x30, self.b + 0x20)
    }

    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x30);
        hi.store(&mut self.mem, b + 0x20);
        // `CL2PenetrationDetector::Ctor`'s port, a leaf-shaped callee (its only calls seed rays and copy a
        // vector, neither of which moves the stack): no call words, counted as its run.
        self.host.ran_direct();
        let mut calls = Penetration { host: self.host };
        detect::l2_penetration_ctor(
            &mut self.mem,
            &mut calls,
            b + 0x90,
            owner,
            b + 0x30,
            b + 0x20,
            f32::from_bits(scale),
            word,
        );
    }

    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        self.cells_into(lo, hi, [self.b + 0x30, self.b + 0x20, self.b + 0x80])
    }

    fn notify_cell(&mut self, cell: u32) {
        self.notify(cell, self.b + 0x90, None);
    }

    fn visit_giant(&mut self, giant: Giant, node: u32) {
        let at = self.b + 0x40;
        self.mem.set_u32(at, GIANT_VTABLE);
        self.mem.set_u32(at + 4, giant.owner);
        giant.lo.store(&mut self.mem, at + 0x10);
        giant.hi.store(&mut self.mem, at + 0x20);
        self.mem.set_u32(at + 0x30, 0);
        self.mem.set_u32(at + 0x34, 0);
        self.mem.set_u32(at + 0x38, giant.scale);
        self.mem.set_u32(at + 0x3c, giant.word);
        let mut mem = self.mem.clone();
        visit(self.host, &mut mem, self.b - 8, at, None, node, giant.owner);
    }

    fn clear_grids(&mut self) {
        self.cleared();
    }
}

/// `CL1CollisionDetector::Vf04`'s frame: the L2 detector at `+0x18`, the box's low corner at `+0x40` and high corner
/// at `+0x50`, the cells at `+0x60`; the entity's grid in its frame (`+0x80`) and in its second (`+0x730`) are values
/// the L2 detector holds (`grids`).
impl L1CollHost for Detector<'_> {
    fn fill_grids(&mut self, other: u32) -> [GridCopy; 2] {
        let identity = crate::entities::layout::identity_root();
        let frame = self.second_frame_of(other);
        let grid = self.grid_at(other);
        let second = self.copy_of(grid, frame, identity);
        let frame = self.frame_of(other);
        let grid = self.grid_at(other);
        [second, self.copy_of(grid, frame, identity)]
    }

    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.box_into(entity, self.b + 0x40, self.b + 0x50)
    }

    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x40);
        hi.store(&mut self.mem, b + 0x50);
        let identity = crate::entities::layout::identity_root();
        let l2 = b + 0x18;
        self.mem.set_u32(l2, L2_VTABLE);
        self.mem.set_u32(l2 + 4, owner);
        self.pair(l2 + 8, b + 0x40, identity);
        self.pair(l2 + 0x10, b + 0x50, identity);
        self.mem.set_u32(l2 + 0x20, scale);
        self.mem.set_u32(l2 + 0x24, word);
    }

    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        self.cells_into(lo, hi, [self.b + 0x40, self.b + 0x50, self.b + 0x60])
    }

    fn notify_cell(&mut self, cell: u32, grids: &[GridCopy; 2]) {
        self.notify(cell, self.b + 0x18, Some(grids));
    }

    fn visit_l2(&mut self, node: u32, grids: &[GridCopy; 2]) {
        // `CPhysics::Visit470` enters at `-8`; its calls are two words and its saved registers below.
        let mut mem = self.mem.clone();
        visit(self.host, &mut mem, self.b - 0x18, self.b + 0x18, Some(grids), node, node);
    }

    fn clear_grids(&mut self) {
        self.cleared();
        self.cleared();
    }
}

/// `CL2PenetrationDetector::Vf04`'s frame: the pair objects at `+0x18` and `+0x20`, the box's high corner at `+0x30`
/// and low corner at `+0x40`; `other`'s grid in the owner's frame (`+0x50`) and the owner's in `other`'s (`+0x700`)
/// are values.
impl L2PenHost for Detector<'_> {
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.box_into(entity, self.b + 0x40, self.b + 0x30)
    }

    fn owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        let other_frame = self.frame_of(other);
        let owner_frame = self.frame_of(owner);
        let grid = self.grid_at(owner);
        let grid = self.copy_of(grid, owner_frame, other_frame);
        self.response(owner, &grid, other, extra)
    }

    fn other_response(&mut self, owner: u32, other: u32, extra: u32) {
        let owner_frame = self.frame_of(owner);
        let other_frame = self.frame_of(other);
        let grid = self.grid_at(other);
        let grid = self.copy_of(grid, other_frame, owner_frame);
        self.response(other, &grid, owner, extra);
    }

    fn clear_other_grid(&mut self) {
        self.cleared();
    }

    fn clear_owner_grid(&mut self) {
        self.cleared();
    }
}

/// `E46L2Detector::Vf04`'s frame: the detector's grids in `other`'s second frame (`+0x1420`) and in its frame
/// (`+0x6c0`), `other`'s grid in the owner's second frame (`+0x10`) and in its frame (`+0xd70`) are values.
impl L2CollHost for Detector<'_> {
    fn overlaps(&mut self, other: u32, lo: u32, hi: u32) -> u32 {
        self.overlaps_box(other, lo, hi)
    }

    fn owner_grids(&mut self, other: u32) -> [GridCopy; 2] {
        let identity = crate::entities::layout::identity_root();
        let [second_grid, grid] = self.grids.expect("the L2 detector's grids, held by the L1 detector that built it");
        let second_frame = self.second_frame_of(other);
        let second = self.carried(second_grid, identity, second_frame);
        let frame = self.frame_of(other);
        [second, self.carried(grid, identity, frame)]
    }

    fn other_grids(&mut self, owner: u32, other: u32) -> [GridCopy; 2] {
        let owner_frame = self.second_frame_of(owner);
        let frame = self.second_frame_of(other);
        let grid = self.grid_at(other);
        let second = self.copy_of(grid, frame, owner_frame);
        let owner_frame = self.frame_of(owner);
        // Slot 0x30 with one argument (`E34Call12_1::S30`).
        let frame = self.frame_of(other);
        let grid = self.grid_at(other);
        [second, self.copy_of(grid, frame, owner_frame)]
    }

    // `M4250` enters at `-0x14`; its frame is 0x20 below.
    fn frames(&mut self, entity: u32) -> (u32, u32) {
        (self.frame_of(entity), self.second_frame_of(entity))
    }

    fn body_pair_response(&mut self, entity: u32, pairs: [FramedGrid<'_>; 2], rest: [u32; 3]) {
        crate::step::entities::body_pair_response_at(
            self.host,
            &self.mem,
            entity,
            self.b - 0x14 - 0x20 - 0x20,
            pairs,
            rest,
        );
    }

    fn clear_other_grids(&mut self) {
        self.cleared();
        self.cleared();
    }

    fn clear_owner_grids(&mut self) {
        self.cleared();
        self.cleared();
    }
}

/// `E46_Kernel5bd0`'s frame: the pair objects at `+0x20` (high) and `+0x28` (low), the box's low corner at `+0x30`
/// and high corner at `+0x40`, the cells at `+0x50`.
impl KernelHost for Detector<'_> {
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        self.cells_into(lo, hi, [self.b + 0x30, self.b + 0x40, self.b + 0x50])
    }

    fn overlaps(&mut self, entity: u32, lo: Vec3, hi: Vec3) -> u32 {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x30);
        hi.store(&mut self.mem, b + 0x40);
        let identity = crate::entities::layout::identity_root();
        let lo = self.pair(b + 0x28, b + 0x30, identity);
        let hi = self.pair(b + 0x20, b + 0x40, identity);
        self.overlaps_box(entity, lo, hi)
    }

    fn record(&mut self, entity: u32) -> GridCopy {
        let identity = crate::entities::layout::identity_root();
        let frame = self.frame_of(entity);
        let grid = self.grid_at(entity);
        self.copy_of(grid, frame, identity)
    }

    fn tests(&mut self, _mem: &mut Mem, _node: u32, _mask: u32, _excluded: u32) -> Option<KernelTest> {
        // No shortcut: the kernel's own tests run (they write the frame words their callers leave).
        None
    }

    fn cell_first(&self, mem: &Mem, cell: u32) -> u32 {
        crate::step::collision::cell_word(self.host, mem, cell)
    }

    fn cell_next(&self, mem: &Mem, node: u32) -> u32 {
        crate::step::collision::cell_word(self.host, mem, node)
    }

    fn entity_flags(&self, mem: &Mem, entity: u32) -> u32 {
        self.host.typed().entities.flags_at(entity).unwrap_or_else(|| mem.u32(entity + 0x60))
    }
}

/// The calls of `CPhysics::PenCheck`, `Work6a70` and `CollideWork`, holding the entry esp: their detectors are built
/// just below it, and the contact loop's calls run at its offsets (`CollideStack`).
struct Passes<'a> {
    mem: Mem,
    host: &'a dyn Host,
    entry: u32,
}

impl Passes<'_> {
    fn new<'a>(ctx: &Ctx<'a>, entry: u32) -> Passes<'a> {
        Passes { mem: ctx.mem.clone(), host: ctx.host, entry }
    }

    fn collide_stack(&self) -> layout::collide_work::CollideStack {
        layout::collide_work::CollideStack::new(self.entry)
    }
}

impl PenCheckHost for Passes<'_> {
    fn visit(&mut self, solver: u32, state: u32, node: u32) {
        let detector = self.entry - 0x10;
        self.mem.set_u32(detector, L1_PEN_VTABLE);
        self.mem.set_f32(detector + 4, 1.0);
        self.mem.set_u32(detector + 8, solver);
        self.mem.set_u32(detector + 0xc, state);
        let mut mem = self.mem.clone();
        visit(self.host, &mut mem, self.entry - 0x1c, detector, None, node, node);
    }
}

impl CollisionRunHost for Passes<'_> {
    fn visit(&mut self, word: u32, solver: u32, node: u32) {
        let detector = self.entry - 0xc;
        self.mem.set_u32(detector, L1_COLLISION_VTABLE);
        self.mem.set_u32(detector + 4, word);
        self.mem.set_u32(detector + 8, solver);
        let mut mem = self.mem.clone();
        visit(self.host, &mut mem, self.entry - 0x18, detector, None, node, node);
    }
}

impl CollideHost for Passes<'_> {
    fn run_collision_detectors(&mut self, physics: u32, word: u32) {
        // `CPhysics::Work6a70`'s port, counted as its run.
        let sp = self.collide_stack().worker_sp();
        self.host.ran_direct();
        let mut ctx = Ctx { mem: self.mem.clone(), host: self.host };
        run_collision_detectors_at(&mut ctx, sp, physics, word);
    }

    fn telemetry_events(&mut self, receiver: u32, events: u32) {
        crate::step::call_or_trivial(self.host, self.collide_stack().worker_sp(), 0x499e70, receiver, &[events]);
    }

    fn telemetry_after_solve(&mut self, _receiver: u32) {
        // A `ret`; nothing reads its words after it (the respawn countdown's sample lane 3 that the direct dispatch
        // left the slot to is `crate::step::RESIDUE`). The call's esp is never zero, so this always skips it.
        self.host.ran_direct();
    }

    fn solver_sweep_events(&mut self, solver: u32) {
        // `E38_004FBC20`'s port, counted as its run. The call's return slot stays, as the call left it.
        self.host.ran_direct();
        crate::step::collision::refresh_events_at(self.host, &mut self.mem, solver);
    }

    fn solver_fraction(&mut self, solver: u32) -> f64 {
        // `E38_004FC500`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        f64::from(
            crate::collision::layout::min_contact_time(&mut self.mem, solver)
                .expect("a released event's slot 0x1c is not CCollisionEvent::Vf1Cx"),
        )
    }

    fn solver_hit_count(&mut self, solver: u32) -> u32 {
        // `E38_004FBCA0`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        crate::collision::layout::event_count(&self.mem, solver)
    }

    fn solver_pass(&mut self, solver: u32) {
        // `E38_004FCA20`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::solve_due_events_at(self.host, &mut self.mem, solver);
    }

    fn solver_post(&mut self, _target: u32, solver: u32) {
        crate::collision::layout::expect_solver(&self.mem, solver);
        crate::step::collision::drain_events_at(self.host, &mut self.mem, solver);
    }

    fn advance_contact_bodies(&mut self, physics: u32, _fraction: f32) {
        // `CPhysics::Work5640`'s port (it never reads its float argument), counted as its run.
        let sp = self.collide_stack().worker_sp();
        self.host.ran_direct();
        super::step_forward::advance_bodies_at(self.host, &mut self.mem, physics, sp);
    }

    fn advance_contact_bodies_remainder(&mut self, physics: u32, window: f32) {
        // `CPhysics::Work5760`'s port, counted as its run.
        let sp = self.collide_stack().worker_sp();
        self.host.ran_direct();
        super::step_forward::advance_bodies_remainder_at(self.host, &mut self.mem, physics, window, sp);
    }

    fn init_pass(&mut self, sp: u32, node: u32) {
        crate::step::entities::dispatch::init_pass(self.host, &mut self.mem, sp, node);
    }

    fn post_contact(&mut self, node: u32) {
        let sp = self.collide_stack().slot_sp();
        crate::step::entities::dispatch::post_contact(self.host, &mut self.mem, sp, node);
    }
}

const GIANT_VTABLE: u32 = 0x0073_f5d0;
const L2_VTABLE: u32 = 0x0073_f5a8;
const L1_PEN_VTABLE: u32 = 0x0073_f5b4;
const L1_COLLISION_VTABLE: u32 = 0x0073_f7b0;

/// Dispatches a detector's `Vf04` (slot 1) by its target address directly in Rust: the five collision/penetration
/// detectors (`CL2GiganticPenetrationDetector`, `CL2PenetrationDetector`, `E46L2Detector`, `E46L1PenDetector`,
/// `CL1CollisionDetector`). Returns `true` if handled.
pub(crate) fn dispatch_detector_vf04(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    target: u32,
    detector: u32,
    grids: Option<&[GridCopy; 2]>,
    other: u32,
) -> bool {
    let entry = || {
        host.ran_direct();
        host.call_esp(sp)
    };
    match target {
        0x5242c0 => {
            let mut calls = Detector::new_at(host, mem.clone(), entry(), layout::GIANT_LOCALS);
            crate::step::collision::on_collision(host, mem, |s| {
                layout::giant_penetration_detect(s, &mut calls, detector, other)
            });
            true
        }
        0x524480 => {
            let mut calls = Detector::new_at(host, mem.clone(), entry(), layout::L2PEN_LOCALS);
            super::on_core_in(host, mem, |core| layout::l2_penetration_detect(core, &mut calls, detector, other));
            true
        }
        0x5257e0 => {
            let mut calls = Detector { grids, ..Detector::new_at(host, mem.clone(), entry(), layout::L2COLL_LOCALS) };
            super::on_core_in(host, mem, |core| layout::l2_collision_detect(core, &mut calls, detector, other));
            true
        }
        0x525a20 => {
            let mut calls = Detector::new_at(host, mem.clone(), entry(), layout::L1PEN_LOCALS);
            super::on_core_in(host, mem, |core| layout::l1_penetration_detect(core, &mut calls, detector, other));
            true
        }
        0x526ad0 => {
            let mut calls = Detector::new_at(host, mem.clone(), entry(), layout::L1COLL_LOCALS);
            super::on_core_in(host, mem, |core| layout::l1_collision_detect(core, &mut calls, detector, other));
            true
        }
        _ => false,
    }
}

/// `E46_Kernel5bd0` on `mem` without the call (a direct caller): the kernel's collect.
pub(crate) fn kernel_collect_in(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    args: layout::KernelArgs,
) -> Vec<layout::KernelHit> {
    host.ran_direct();
    let mut calls = Detector { vf_cc: Some(None), ..Detector::new_at(host, mem.clone(), sp, layout::KERNEL_LOCALS) };
    crate::step::collision::on_collision(host, mem, |s| layout::kernel_collect(s, &mut calls, args))
}

/// `CPhysics::PenCheck` entered at `entry` on the physics, as the binding runs it.
pub(crate) fn penetration_check_at(ctx: &mut Ctx, entry: u32, physics: u32) {
    let mut calls = Passes::new(ctx, entry);
    super::on_core(ctx, |core| layout::penetration_check(core, &mut calls, physics));
}

/// `CPhysics::CollideWork` entered at `entry` on the physics with `window`, as the binding runs it.
pub(crate) fn collide_window_at(ctx: &mut Ctx, entry: u32, physics: u32, window: f32) -> u32 {
    let mut calls = Passes::new(ctx, entry);
    super::on_core(ctx, |core| layout::collide_window(core, &mut calls, physics, window, entry))
}

/// `CPhysics::Work6a70` entered at `entry` on the physics with `word`, as the binding runs it.
pub(crate) fn run_collision_detectors_at(ctx: &mut Ctx, entry: u32, physics: u32, word: u32) {
    let mut calls = Passes::new(ctx, entry);
    super::on_core(ctx, |core| layout::run_collision_detectors(core, &mut calls, physics, word));
}

/// The constructor's calls, at their entry stack pointers: `E38RaySeeds` below the saved esi, the copies below the
/// pushed source too.
struct Penetration<'a> {
    host: &'a dyn Host,
}

impl PenetrationHost for Penetration<'_> {
    fn ray_seeds(&mut self, _mem: &mut Mem, _seeds: u32) {
        // `E38RaySeeds` on the detector's sub-object at `+0x30`, counted as its run. Nothing reads the words it
        // seeds: the detector's `Vf04` reads the owner, the two corners and the word, and its response takes the
        // owner's grid in a frame of its own.
        self.host.ran_direct();
    }

    fn copy_vec4(&mut self, mem: &mut Mem, to: u32, from: u32) {
        crate::step::collision::copy_vec4(self.host, mem, to, from);
    }
}
