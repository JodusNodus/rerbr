//! The detectors' `Vf04`s, the collide window and pass (`CPhysics::CollideWork`, `Work6a70`) and the penetration
//! detector's constructor.

use rbr_physics::entities::layout::ROOT_IDENTITY;
use rbr_physics::entities::layout::{kind_of, Kind, World};
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::detect::Xy;
use rbr_physics::physics_core::layout;
use rbr_physics::physics_core::layout::detect_calls::{self as detect, PenetrationHost};
use rbr_physics::physics_core::layout::detector_hosts::{
    CollideHost, CollisionRunHost, EntityGates, Giant, GiantHost, KernelHost, KernelTest, L1CollHost, L1PenHost,
    L2CollHost, L2PenHost, PenCheckHost,
};

use super::slots::vslot;
use crate::collision::{E37_GRID_COPY, E45_CELL_QUERY};
use crate::entities::{EntityWalk, EXCLUSION_TEST};
use crate::probe_cache::BODY_OVERLAPS;
use crate::{Ctx, Decline, Host, Regs, Return};

/// A detector's calls on the original, holding its frame `b` (the original's esp after its prologue,
/// `layout::detector_frame`). Each call enters at the depth the original's pushes give, and what a callee takes by
/// address is staged in the frame's slots, which each detector's impl names.
struct Detector<'a> {
    mem: Mem,
    host: &'a dyn Host,
    b: u32,
    /// The probe kernel's last direct `CBody::VfCC` (`kernel_collect` writes none of the words its fetches read or
    /// write while it walks the cells), `None` elsewhere.
    vf_cc: Option<Option<crate::collision::VfCcCorners>>,
    /// The probe kernel's entity tests from what is known of the entities (runner).
    kernel: crate::probe_cache::KernelCall,
}

/// A collision detector by its vtable: the L2, L1 and giant detectors only ever receive slot 4, so the slot is
/// answered here, not read from the vtable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetectorKind {
    /// `CL2GiganticPenetrationDetector`.
    Giant,
    /// `CL2PenetrationDetector` (built by the L1 penetration detector).
    L2Pen,
    /// `E46L2Detector`.
    L2,
    /// `E46L1PenDetector`.
    L1Pen,
    /// `CL1CollisionDetector`.
    L1Coll,
}

/// The kind of the detector at `detector`, from its vtable word.
fn detector_kind_of(mem: &Mem, detector: u32) -> DetectorKind {
    match mem.u32(detector) {
        GIANT_VTABLE => DetectorKind::Giant,
        detect::L2_PENETRATION_VTABLE => DetectorKind::L2Pen,
        L2_VTABLE => DetectorKind::L2,
        L1_PEN_VTABLE => DetectorKind::L1Pen,
        L1_COLLISION_VTABLE => DetectorKind::L1Coll,
        vtable => panic!("unknown detector vtable {vtable:#x} at {detector:#x}"),
    }
}

/// The detector's slot 4 on `node`: its `Vf04` by its kind, entered at `sp`.
fn run_detector_vf04(host: &dyn Host, mem: &mut Mem, sp: u32, detector: u32, node: u32) {
    match detector_kind_of(mem, detector) {
        DetectorKind::Giant => giant_vf04_at(host, mem, sp, detector, node),
        DetectorKind::L2Pen => penetration_vf04_at(host, mem, sp, detector, node),
        DetectorKind::L2 => e46_l2_vf04_at(host, mem, sp, detector, node),
        DetectorKind::L1Pen => l1_pen_vf04_at(host, mem, sp, detector, node),
        DetectorKind::L1Coll => l1_collision_vf04_at(host, mem, sp, detector, node),
    }
}

/// The detector at `detector` on `node` (its `Vf04`, slot 1), then on `walked`'s children (`CEntity::E43_Walk1F0`,
/// 0x51a1f0), both entered at `sp`.
fn visit(host: &dyn Host, mem: &mut Mem, sp: u32, detector: u32, node: u32, walked: u32) {
    run_detector_vf04(host, mem, sp, detector, node);
    crate::entities::walk_at(host, mem, sp, walked, EntityWalk::PreOrder(detector));
}

impl Detector<'_> {
    /// [`new_at`](Detector::new_at) on `ctx` without the call.
    fn new_at<'a>(host: &'a dyn Host, mem: Mem, entry: u32, locals: u32) -> Detector<'a> {
        let b = layout::detector_frame(entry, locals);
        Detector { mem, host, b, vf_cc: None, kernel: Default::default() }
    }

    fn slot(&self, sp: u32, entity: u32, offset: u32, args: &[u32]) -> u32 {
        self.host.call_at(sp, vslot(&self.mem, entity, offset), entity, args).eax
    }

    /// Slot 0x118: the entity's collision grid, dispatched on its kind (the probes ask each body in their
    /// cells twice).
    fn grid_at(&mut self, entity: u32) -> u32 {
        crate::entities::dispatch::entity_grid(self.host, &self.mem, entity)
    }

    /// Slots 0x30 and 0x34: the entity's two frames, through the kind dispatch (the calls take no words).
    fn frame_of(&mut self, _sp: u32, entity: u32) -> u32 {
        crate::entities::dispatch::frame_of(self.host, &self.mem, entity)
    }

    fn second_frame_of(&mut self, _sp: u32, entity: u32) -> u32 {
        crate::entities::dispatch::second_frame_of(self.host, &self.mem, entity)
    }

    /// `E37GridOps::M6610` (0x4f6610) into the grid at `at`: `grid` from `frame` into `other_frame`.
    fn fill_grid(&mut self, at: u32, grid: u32, frame: u32, other_frame: u32) {
        // The port, counted as its run. The binding declines nothing here that the port does not.
        let esp = crate::enter(self.host, self.b - 0x10);
        match crate::collision::copy_grid_at(self.host, &mut self.mem, esp, at, grid, frame, other_frame) {
            Some(_) => {}
            None => {
                self.host.call_at(self.b - 0x10, E37_GRID_COPY, at, &[grid, frame, other_frame]);
            }
        }
    }

    /// `E38RayClear` (0x4f6740) on the grid at `at`.
    fn clear_grid(&mut self, at: u32) {
        crate::collision::ray_clear_at(self.host, &mut self.mem, at);
    }

    /// The pair object at `at`: its two words. Returns `at`.
    fn pair(&mut self, at: u32, first: u32, second: u32) -> u32 {
        self.mem.set_u32(at, first);
        self.mem.set_u32(at + 4, second);
        at
    }

    /// Slot 0xcc of `entity` with the pair objects at `lo` and `hi`: whether it overlaps their box. Bodies
    /// keep the fast path (the probe kernel's cache); a wall, a dummy, the ground and a mesh answer by kind.
    fn overlaps_box(&mut self, entity: u32, lo: u32, hi: u32) -> u32 {
        let sp = self.b - 0xc;
        match kind_of(&self.mem, entity) {
            Kind::Body(_) => {
                if vslot(&self.mem, entity, 0xcc) == BODY_OVERLAPS {
                    let mut none = None;
                    let last = self.vf_cc.as_mut().unwrap_or(&mut none);
                    if let Some(flag) =
                        crate::collision::body_vf_cc_direct(self.host, &mut self.mem, sp, entity, lo, hi, last)
                    {
                        return flag;
                    }
                }
                self.slot(sp, entity, 0xcc, &[lo, hi])
            }
            Kind::World(World::Wall) => {
                let entry = crate::enter(self.host, sp);
                crate::collision::wall_vf_cc_at(self.host, &mut self.mem, entity, entry, lo, hi)
            }
            Kind::World(World::Dummy) => {
                let entry = crate::enter(self.host, sp);
                crate::entities::dummy_vf_cc_at(self.host, &mut self.mem, entity, entry, lo, hi)
            }
            Kind::World(World::Ground) => {
                // `CGround::VfCC` ignores its arguments: present (eax 1).
                crate::enter(self.host, sp);
                u32::from(rbr_physics::entities::ground::present())
            }
            Kind::World(World::Mesh) => {
                // `CEntity::VfCC` (eax 1).
                crate::enter(self.host, sp);
                rbr_physics::entities::layout::overlaps_box()
            }
        }
    }

    /// Slot 0xd0 of `entity`: the penetration response, through the kind dispatch.
    fn response(&mut self, entity: u32, pair: u32, other: u32, extra: u32) -> u32 {
        crate::entities::dispatch::penetration_response(
            self.host,
            &mut self.mem,
            entity,
            self.b - 0x10,
            pair,
            other,
            extra,
        )
    }

    /// Slot 0x120 of `entity`: its box, the corners into `lo` and `hi`, through the kind dispatch.
    fn box_into(&mut self, entity: u32, lo: u32, hi: u32) -> (Vec4, Vec4) {
        let sp = self.b - 0xc;
        crate::entities::dispatch::entity_box(self.host, &mut self.mem, entity, sp, lo, hi);
        (Vec4::load(&self.mem, lo), Vec4::load(&self.mem, hi))
    }

    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi`, staged at `lo_at` and `hi_at`, into
    /// `out`.
    fn cells_into(&mut self, lo: Xy, hi: Xy, [lo_at, hi_at, out]: [u32; 3]) -> [u32; 4] {
        for (at, corner) in [(lo_at, lo), (hi_at, hi)] {
            self.mem.set_f32(at, corner.x);
            self.mem.set_f32(at + 4, corner.y);
        }
        match crate::collision::box_cells_direct(self.host, &mut self.mem, lo_at, hi_at) {
            Some(found) => {
                layout::set_cells(&mut self.mem, out, found);
                found
            }
            None => {
                crate::collision::call_grid(self.host, self.b - 0x10, E45_CELL_QUERY, 0, &[lo_at, hi_at, out]);
                [0, 1, 2, 3].map(|k| self.mem.u32(out + 4 * k))
            }
        }
    }

    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the detector at `detector`.
    fn notify(&mut self, cell: u32, detector: u32) {
        // The port, counted as its run: it enters no call's words, as the in-place call did.
        self.host.ran_direct();
        crate::collision::notify_filtered_at(self.host, &mut self.mem, self.b - 8, cell, detector);
    }
}

impl EntityGates for Detector<'_> {
    fn entity_grid(&mut self, entity: u32) -> u32 {
        self.grid_at(entity)
    }

    fn grid_active(&mut self, entity: u32) -> u32 {
        crate::entities::dispatch::grid_active(self.host, &self.mem, entity)
    }

    fn has_grid(&mut self, entity: u32) -> u32 {
        crate::entities::dispatch::has_grid(self.host, &self.mem, entity)
    }

    fn child_gate(&mut self, entity: u32) -> u32 {
        crate::entities::dispatch::takes_part(self.host, &mut self.mem, entity)
    }

    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32 {
        let sp = self.b - 8;
        if let Some(eax) = crate::entities::exclusion_test_direct(self.host, &mut self.mem, sp, entity, other) {
            return eax;
        }
        self.host.call_at(sp, EXCLUSION_TEST, entity, &[other]).eax
    }
}

/// `CL2GiganticPenetrationDetector::Vf04`'s frame: the pair objects at `+0x10` and `+0x18`, the box's high corner at
/// `+0x20` and low corner at `+0x30`, the owner's grid in `other`'s frame at `+0x40` and in its second at `+0x6f0`.
impl GiantHost for Detector<'_> {
    fn boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4) {
        let b = self.b;
        let other_frame = self.second_frame_of(b - 4, other);
        let frame = self.second_frame_of(b - 8, owner);
        let grid = self.grid_at(owner);
        self.fill_grid(b + 0x6f0, grid, frame, other_frame);
        let other_frame = self.frame_of(b - 4, other);
        let frame = self.frame_of(b - 8, owner);
        let grid = self.grid_at(owner);
        self.fill_grid(b + 0x40, grid, frame, other_frame);
        // `E33Vec4::MinMaxA` (0x4e0ae0) on the pair at `b + 0x6f0`: its binding reads nothing but
        // its arguments, so it runs here, counted as its run.
        self.host.ran_direct();
        rbr_physics::collision::layout::bounds_union(&mut self.mem, b + 0x6f0, b + 0x40, b + 0x30, b + 0x20);
        (Vec4::load(&self.mem, b + 0x30), Vec4::load(&self.mem, b + 0x20))
    }

    fn overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32 {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x30);
        hi.store(&mut self.mem, b + 0x20);
        let hi = self.pair(b + 0x10, b + 0x20, other);
        let lo = self.pair(b + 0x18, b + 0x30, other);
        self.overlaps_box(other, lo, hi)
    }

    fn pair_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        let pair = self.pair(self.b + 0x18, self.b + 0x40, other);
        self.response(owner, pair, other, extra)
    }

    fn clear_grids(&mut self) {
        self.clear_grid(self.b + 0x40);
        self.clear_grid(self.b + 0x6f0);
    }
}

/// `E46L1PenDetector::Vf04`'s frame: the box's high corner at `+0x20` and low corner at `+0x30`, the giant detector
/// at `+0x40`, the cells at `+0x80`, the L2 detector at `+0x90` (its grid at its `+0x30`).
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
        self.notify(cell, self.b + 0x90);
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
        visit(self.host, &mut self.mem, self.b - 8, at, node, giant.owner);
    }

    fn clear_grids(&mut self) {
        self.clear_grid(self.b + 0x90 + 0x30);
    }
}

/// `CL1CollisionDetector::Vf04`'s frame: the L2 detector at `+0x18`, the box's low corner at `+0x40` and high corner
/// at `+0x50`, the cells at `+0x60`, the entity's grid in its frame at `+0x80` and in its second at `+0x730`.
impl L1CollHost for Detector<'_> {
    fn fill_grids(&mut self, other: u32) {
        let b = self.b;
        let identity = self.mem.u32(ROOT_IDENTITY);
        let frame = self.second_frame_of(b - 8, other);
        let grid = self.grid_at(other);
        self.fill_grid(b + 0x730, grid, frame, identity);
        let frame = self.frame_of(b - 8, other);
        let grid = self.grid_at(other);
        self.fill_grid(b + 0x80, grid, frame, identity);
    }

    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.box_into(entity, self.b + 0x40, self.b + 0x50)
    }

    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) {
        let b = self.b;
        lo.store(&mut self.mem, b + 0x40);
        hi.store(&mut self.mem, b + 0x50);
        let identity = self.mem.u32(ROOT_IDENTITY);
        let l2 = b + 0x18;
        self.mem.set_u32(l2, L2_VTABLE);
        self.mem.set_u32(l2 + 4, owner);
        self.pair(l2 + 8, b + 0x40, identity);
        self.pair(l2 + 0x10, b + 0x50, identity);
        self.mem.set_u32(l2 + 0x18, b + 0x730);
        self.mem.set_u32(l2 + 0x1c, b + 0x80);
        self.mem.set_u32(l2 + 0x20, scale);
        self.mem.set_u32(l2 + 0x24, word);
    }

    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        self.cells_into(lo, hi, [self.b + 0x40, self.b + 0x50, self.b + 0x60])
    }

    fn notify_cell(&mut self, cell: u32) {
        self.notify(cell, self.b + 0x18);
    }

    fn visit_l2(&mut self, node: u32) {
        // `CPhysics::Visit470` enters at `-8`; its calls are two words and its saved registers below.
        visit(self.host, &mut self.mem, self.b - 0x18, self.b + 0x18, node, node);
    }

    fn clear_grids(&mut self) {
        self.clear_grid(self.b + 0x80);
        self.clear_grid(self.b + 0x730);
    }
}

/// `CL2PenetrationDetector::Vf04`'s frame: the pair objects at `+0x18` and `+0x20`, the box's high corner at `+0x30`
/// and low corner at `+0x40`, `other`'s grid in the owner's frame at `+0x50`, the owner's in `other`'s at `+0x700`.
impl L2PenHost for Detector<'_> {
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.box_into(entity, self.b + 0x40, self.b + 0x30)
    }

    fn owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        let b = self.b;
        let other_frame = self.frame_of(b - 4, other);
        let owner_frame = self.frame_of(b - 8, owner);
        let grid = self.grid_at(owner);
        self.fill_grid(b + 0x700, grid, owner_frame, other_frame);
        let pair = self.pair(b + 0x18, b + 0x700, other);
        self.response(owner, pair, other, extra)
    }

    fn other_response(&mut self, owner: u32, other: u32, extra: u32) {
        let b = self.b;
        let owner_frame = self.frame_of(b - 4, owner);
        let other_frame = self.frame_of(b - 8, other);
        let grid = self.grid_at(other);
        self.fill_grid(b + 0x50, grid, other_frame, owner_frame);
        let pair = self.pair(b + 0x20, b + 0x50, owner);
        self.response(other, pair, owner, extra);
    }

    fn clear_other_grid(&mut self) {
        self.clear_grid(self.b + 0x50);
    }

    fn clear_owner_grid(&mut self) {
        self.clear_grid(self.b + 0x700);
    }
}

/// `E46L2Detector::Vf04`'s frame: the detector's grids in `other`'s second frame at `+0x1420` and in its frame at
/// `+0x6c0`; `other`'s grid in the owner's second frame at `+0x10` and in its frame at `+0xd70`.
impl L2CollHost for Detector<'_> {
    fn overlaps(&mut self, other: u32, lo: u32, hi: u32) -> u32 {
        self.overlaps_box(other, lo, hi)
    }

    fn owner_grids(&mut self, detector: u32, other: u32) -> [u32; 2] {
        let b = self.b;
        let identity = self.mem.u32(ROOT_IDENTITY);
        let [second_grid, grid] = [0x18, 0x1c].map(|at| self.mem.u32(detector + at));
        let second_frame = self.second_frame_of(b - 4, other);
        self.fill_grid(b + 0x1420, second_grid, identity, second_frame);
        let frame = self.frame_of(b - 4, other);
        self.fill_grid(b + 0x6c0, grid, identity, frame);
        [b + 0x1420, b + 0x6c0]
    }

    fn other_grids(&mut self, owner: u32, other: u32) -> [u32; 2] {
        let b = self.b;
        let owner_frame = self.second_frame_of(b - 4, owner);
        let frame = self.second_frame_of(b - 8, other);
        let grid = self.grid_at(other);
        self.fill_grid(b + 0x10, grid, frame, owner_frame);
        let owner_frame = self.frame_of(b - 4, owner);
        // Slot 0x30 with one argument (`E34Call12_1::S30`).
        let frame = crate::call_or_trivial(self.host, b - 8, vslot(&self.mem, other, 0x30), other, &[owner_frame]);
        let grid = self.grid_at(other);
        self.fill_grid(b + 0xd70, grid, frame, owner_frame);
        [b + 0x10, b + 0xd70]
    }

    // `M4250` enters at `-0x14`; its frame is 0x20 below.
    fn frames(&mut self, entity: u32) -> (u32, u32) {
        let sp = self.b - 0x14 - 0x20 - 4;
        (self.frame_of(sp, entity), self.second_frame_of(sp, entity))
    }

    fn body_pair_response(&mut self, entity: u32, args: [u32; 7]) {
        // Slot 0xd4 goes to the kind dispatch, so its target is never reached by address.
        crate::entities::dispatch::flag_dispatch(self.host, &mut self.mem, entity, self.b - 0x14 - 0x20 - 0x20, args);
    }

    fn clear_other_grids(&mut self) {
        self.clear_grid(self.b + 0xd70);
        self.clear_grid(self.b + 0x10);
    }

    fn clear_owner_grids(&mut self) {
        self.clear_grid(self.b + 0x6c0);
        self.clear_grid(self.b + 0x1420);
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
        let identity = self.mem.u32(ROOT_IDENTITY);
        let lo = self.pair(b + 0x28, b + 0x30, identity);
        let hi = self.pair(b + 0x20, b + 0x40, identity);
        self.overlaps_box(entity, lo, hi)
    }

    fn record(&mut self, entity: u32, record: u32) {
        let b = self.b;
        let identity = self.mem.u32(ROOT_IDENTITY);
        let frame = self.frame_of(b - 8, entity);
        let grid = self.grid_at(entity);
        self.fill_grid(record, grid, frame, identity);
    }

    fn tests(&mut self, mem: &mut Mem, node: u32, mask: u32, excluded: u32) -> Option<KernelTest> {
        let last = self.vf_cc.as_ref()?;
        let (ret, host, frame) = (crate::runner::CALL_RET, self.host, self.b);
        let corners = || last.and_then(|c| c.for_call(frame - 0xc, frame + 0x28, frame + 0x20, host.entered()));
        let next = |mem: &Mem, node| crate::collision::cell_word(host, mem, node);
        self.kernel.tests(mem, ret, frame, node, (mask, excluded), (corners, next))
    }

    fn cell_first(&self, mem: &Mem, cell: u32) -> u32 {
        crate::collision::cell_word(self.host, mem, cell)
    }

    fn cell_next(&self, mem: &Mem, node: u32) -> u32 {
        crate::collision::cell_word(self.host, mem, node)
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
        visit(self.host, &mut self.mem, self.entry - 0x1c, detector, node, node);
    }
}

impl CollisionRunHost for Passes<'_> {
    fn visit(&mut self, word: u32, solver: u32, node: u32) {
        let detector = self.entry - 0xc;
        self.mem.set_u32(detector, L1_COLLISION_VTABLE);
        self.mem.set_u32(detector + 4, word);
        self.mem.set_u32(detector + 8, solver);
        visit(self.host, &mut self.mem, self.entry - 0x18, detector, node, node);
    }
}

impl CollideHost for Passes<'_> {
    fn chan_enter(&mut self, sp: u32, chan: u32, sample: u32, name: u32) {
        // `E46ProfChan::Enter`'s port, counted as its run.
        crate::enter(self.host, sp);
        let mut timer = super::step_forward::Timer { host: self.host, mem: self.mem.clone() };
        layout::prof_chan_enter(&mut timer, &mut self.mem, chan, sample, name, 0);
    }

    fn prof_exit(&mut self, sp: u32, chan: u32) {
        // `ProfExit`'s port, counted as its run. The call's return slot stays, as the call left it.
        crate::enter(self.host, sp);
        let mut timer = super::step_forward::Timer { host: self.host, mem: self.mem.clone() };
        layout::prof_exit(&mut timer, &mut self.mem, chan, sp - 8);
    }

    fn run_collision_detectors(&mut self, physics: u32, word: u32) {
        // `CPhysics::Work6a70`'s port, counted as its run.
        let sp = self.collide_stack().worker_sp();
        crate::enter(self.host, sp);
        let mut ctx = Ctx { mem: self.mem.clone(), host: self.host };
        run_collision_detectors_at(&mut ctx, sp, physics, word);
    }

    fn telemetry_events(&mut self, receiver: u32, events: u32) {
        crate::call_or_trivial(self.host, self.collide_stack().worker_sp(), 0x499e70, receiver, &[events]);
    }

    fn telemetry_after_solve(&mut self, _receiver: u32) {
        // A `ret`; nothing reads its words after it (the respawn countdown's sample lane 3 that the direct dispatch
        // left the slot to is `crate::RESIDUE`). The call's esp is never zero, so this always skips it.
        self.host.ran_direct();
    }

    fn solver_sweep_events(&mut self, solver: u32) {
        // `E38_004FBC20`'s port, counted as its run. The call's return slot stays, as the call left it.
        let sp = self.collide_stack().call_sp();
        crate::enter(self.host, sp);
        crate::collision::refresh_events_at(self.host, &mut self.mem, solver);
    }

    fn solver_fraction(&mut self, solver: u32) -> f64 {
        // `E38_004FC500`'s port, a leaf binding: counted as its run. The fallback is the binding, which
        // declines where the port does.
        match rbr_physics::collision::layout::min_contact_time(&mut self.mem, solver) {
            Some(fraction) => {
                self.host.ran_direct();
                f64::from(fraction)
            }
            None => self.host.call_at(self.collide_stack().call_sp(), 0x4fc500, solver, &[]).st0,
        }
    }

    fn solver_hit_count(&mut self, solver: u32) -> u32 {
        // `E38_004FBCA0`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        rbr_physics::collision::layout::event_count(&self.mem, solver)
    }

    fn solver_pass(&mut self, solver: u32) {
        // `E38_004FCA20`'s port, counted as its run.
        let sp = self.collide_stack().call_sp();
        crate::enter(self.host, sp);
        crate::collision::solve_due_events_at(self.host, &mut self.mem, sp, solver);
    }

    fn solver_post(&mut self, target: u32, solver: u32) {
        self.host.call_at(self.collide_stack().call_sp(), target, solver, &[]);
    }

    fn advance_contact_bodies(&mut self, physics: u32, _fraction: f32) {
        // `CPhysics::Work5640`'s port (it never reads its float argument), counted as its run.
        let sp = self.collide_stack().worker_sp();
        crate::enter(self.host, sp);
        super::step_forward::advance_bodies_at(self.host, &mut self.mem, physics, sp);
    }

    fn advance_contact_bodies_remainder(&mut self, physics: u32, window: f32) {
        // `CPhysics::Work5760`'s port, counted as its run.
        let sp = self.collide_stack().worker_sp();
        crate::enter(self.host, sp);
        super::step_forward::advance_bodies_remainder_at(self.host, &mut self.mem, physics, window, sp);
    }

    fn init_pass(&mut self, sp: u32, target: u32, node: u32) {
        self.host.call_at(sp, target, node, &[]);
    }

    fn post_contact(&mut self, target: u32, node: u32) {
        self.host.call_at(self.collide_stack().slot_sp(), target, node, &[]);
    }
}

pub(super) const PENETRATION_CTOR: u32 = 0x5235b0;
const GIANT_VTABLE: u32 = 0x0073_f5d0;
const L2_VTABLE: u32 = 0x0073_f5a8;
const L1_PEN_VTABLE: u32 = 0x0073_f5b4;
const L1_COLLISION_VTABLE: u32 = 0x0073_f7b0;

/// `CL2GiganticPenetrationDetector::Vf04` on the detector entered at `entry` with `other`, as the binding runs
/// it.
pub(crate) fn giant_vf04_at(host: &dyn Host, mem: &mut Mem, entry: u32, detector: u32, other: u32) {
    host.ran_direct();
    let mut calls = Detector::new_at(host, mem.clone(), entry, layout::GIANT_LOCALS);
    layout::giant_penetration_detect(mem, &mut calls, detector, other);
}

/// thiscall `(other)`: `CL2GiganticPenetrationDetector::Vf04`.
pub(super) fn giant_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    giant_vf04_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// The binding of a detector's `Vf04` at `target` that a caller may run in place of its call (it declines nothing
/// and reads only `ecx`, `esp` and its argument): `CL2GiganticPenetrationDetector`'s, `CL2PenetrationDetector`'s and
/// `E46L2Detector`'s, which `CBodyLink::NotifyFiltered` calls on each body of a cell.
pub(crate) fn detector_vf04(target: u32) -> Option<crate::BindingFn> {
    match target {
        0x5242c0 => Some(giant_vf04),
        0x524480 => Some(penetration_vf04),
        0x5257e0 => Some(e46_l2_vf04),
        _ => None,
    }
}

/// `CL2PenetrationDetector::Vf04` on the detector entered at `entry` with `other`, as the binding runs it.
pub(crate) fn penetration_vf04_at(host: &dyn Host, mem: &mut Mem, entry: u32, detector: u32, other: u32) {
    host.ran_direct();
    let mut calls = Detector::new_at(host, mem.clone(), entry, layout::L2PEN_LOCALS);
    layout::l2_penetration_detect(mem, &mut calls, detector, other);
}

/// thiscall `(other)`: `CL2PenetrationDetector::Vf04`.
pub(super) fn penetration_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    penetration_vf04_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `E46L2Detector::Vf04` on the detector entered at `entry` with `other`, as the binding runs it.
pub(crate) fn e46_l2_vf04_at(host: &dyn Host, mem: &mut Mem, entry: u32, detector: u32, other: u32) {
    host.ran_direct();
    let mut calls = Detector::new_at(host, mem.clone(), entry, layout::L2COLL_LOCALS);
    layout::l2_collision_detect(mem, &mut calls, detector, other);
}

/// thiscall `(other)`: `E46L2Detector::Vf04`.
pub(super) fn e46_l2_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    e46_l2_vf04_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `E46L1PenDetector::Vf04` on the detector entered at `entry` with `other`, as the binding runs it.
pub(crate) fn l1_pen_vf04_at(host: &dyn Host, mem: &mut Mem, entry: u32, detector: u32, other: u32) {
    host.ran_direct();
    let mut calls = Detector::new_at(host, mem.clone(), entry, layout::L1PEN_LOCALS);
    let mut ctx = Ctx { mem: mem.clone(), host };
    super::on_core(&mut ctx, |core| layout::l1_penetration_detect(core, &mut calls, detector, other));
}

/// thiscall `(other)`: `E46L1PenDetector::Vf04`.
pub(super) fn l1_pen_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    l1_pen_vf04_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `E46_Kernel5bd0` on `mem` without the call (a direct caller): the kernel's collect at the entry `sp`.
pub(crate) fn kernel_collect_in(host: &dyn Host, mem: &mut Mem, sp: u32, args: layout::KernelArgs) -> u32 {
    host.ran_direct();
    let mut calls = Detector { vf_cc: Some(None), ..Detector::new_at(host, mem.clone(), sp, layout::KERNEL_LOCALS) };
    layout::kernel_collect(mem, &mut calls, args) as u32
}

/// `CL1CollisionDetector::Vf04` on the detector entered at `entry` with `other`, as the binding runs it.
pub(crate) fn l1_collision_vf04_at(host: &dyn Host, mem: &mut Mem, entry: u32, detector: u32, other: u32) {
    host.ran_direct();
    let mut calls = Detector::new_at(host, mem.clone(), entry, layout::L1COLL_LOCALS);
    let mut ctx = Ctx { mem: mem.clone(), host };
    super::on_core(&mut ctx, |core| layout::l1_collision_detect(core, &mut calls, detector, other));
}

/// thiscall `(other)`: `CL1CollisionDetector::Vf04`.
pub(super) fn l1_collision_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    l1_collision_vf04_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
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
    fn ray_seeds(&mut self, mem: &mut Mem, seeds: u32) {
        crate::collision::ray_seeds_at(self.host, mem, seeds);
    }

    fn copy_vec4(&mut self, mem: &mut Mem, to: u32, from: u32) {
        crate::collision::copy_vec4(self.host, mem, to, from);
    }
}

/// thiscall `(owner, lo, hi, scale, word)`: `CL2PenetrationDetector::Ctor`, eax the detector.
pub(super) fn penetration_ctor(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [owner, lo, hi, scale, word, ..] = r.stack;
    let mut calls = Penetration { host: ctx.host };
    let eax = detect::l2_penetration_ctor(&mut ctx.mem, &mut calls, r.ecx, owner, lo, hi, f32::from_bits(scale), word);
    Ok(Return::void(eax, 0x14))
}
