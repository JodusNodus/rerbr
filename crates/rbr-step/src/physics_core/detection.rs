//! The detectors' `Vf04`s, the collide window and pass (`CPhysics::CollideWork`, `Work6a70`) and the penetration
//! detector's constructor.

use rbr_physics::entities::layout::ROOT_IDENTITY;
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::detect::Xy;
use rbr_physics::physics_core::layout;
use rbr_physics::physics_core::layout::detect_calls::{self as detect, PenetrationHost};
use rbr_physics::physics_core::layout::detector_hosts::{
    BoxOut, CL1Spec, CellOut, CollideHost, DetectorHost, GiantSpec, GridOps, KernelTest, L1CollL2, L1DetectorSpec,
    L1PenL2,
};

use super::slots::vslot;
use crate::collision::{BODY_GRID, E37_GRID_COPY, E45_CELL_QUERY};
use crate::entities::EXCLUSION_TEST;
use crate::probe_cache::BODY_OVERLAPS;
use crate::{Ctx, Decline, Host, Regs, Return};

/// The detectors' and the contact loop's calls on the original. The contact loop's calls run at the entry esp's
/// offsets (`CollideStack`); the detectors' calls still take the entry esp the port gives.
struct Detectors<'a> {
    mem: Mem,
    host: &'a dyn Host,
    entry: u32,
    /// The detector frame the port's slots live in, `None` for the entry-relative bindings.
    frame: Option<u32>,
    /// The probe kernel's last direct `CBody::VfCC` (`kernel_collect` writes none of the words its fetches read or
    /// write while it walks the cells), `None` elsewhere.
    vf_cc: Option<Option<crate::collision::VfCcCorners>>,
    /// The probe kernel's entity tests from what is known of the entities (runner).
    kernel: crate::probe_cache::KernelCall,
}

impl Detectors<'_> {
    fn new<'a>(ctx: &Ctx<'a>, entry: u32) -> Detectors<'a> {
        Detectors { mem: ctx.mem.clone(), host: ctx.host, entry, frame: None, vf_cc: None, kernel: Default::default() }
    }

    /// The detectors with their frame: `entry` with `locals` words of locals.
    fn with_frame<'a>(ctx: &Ctx<'a>, entry: u32, locals: u32) -> Detectors<'a> {
        let mut calls = Detectors::new(ctx, entry);
        calls.frame = Some(layout::detector_frame(entry, locals));
        calls
    }

    /// The frame the detector's calls run in.
    fn detector_frame(&self) -> u32 {
        self.frame.expect("a detector frame")
    }

    /// The contact loop's stack for the entry esp this struct holds.
    fn collide_stack(&self) -> layout::collide_work::CollideStack {
        layout::collide_work::CollideStack::new(self.entry)
    }

    fn slot(&self, sp: u32, entity: u32, offset: u32, args: &[u32]) -> u32 {
        let target = vslot(&self.mem, entity, offset);
        self.host.call_at(sp, target, entity, args).eax
    }
}

impl Detectors<'_> {
    /// The penetration check's L1 detector at the entry's object slot, staged from `spec`.
    fn stage_l1_detector(&mut self, spec: L1DetectorSpec) -> u32 {
        let detector = self.entry - 0x10;
        self.mem.set_u32(detector, L1_PEN_VTABLE);
        self.mem.set_f32(detector + 4, 1.0);
        self.mem.set_u32(detector + 8, spec.solver);
        self.mem.set_u32(detector + 0xc, spec.state);
        detector
    }

    /// The collision detectors' CL1 detector at the entry's object slot, staged from `spec`.
    fn stage_cl1(&mut self, spec: CL1Spec) -> u32 {
        let detector = self.entry - 0xc;
        self.mem.set_u32(detector, L1_COLLISION_VTABLE);
        self.mem.set_u32(detector + 4, spec.word);
        self.mem.set_u32(detector + 8, spec.solver);
        detector
    }

    /// The body-pair response both L2 collision halves run: the two grid ops with this run's frames and the
    /// detector's words, as slot 0xd4's seven arguments on `first`.
    fn body_pairs(&mut self, detector: u32, first: u32, second: u32, ops_c: u32, ops_d: u32) {
        let b = self.detector_frame();
        let frame = b - 0x14 - 0x20;
        let r1 = self.transform(frame - 4, second);
        let r2 = self.second_transform(frame - 4, second);
        let words = [self.mem.u32(detector + 0x20), self.mem.u32(detector + 0x24)];
        self.slot(frame - 0x20, first, 0xd4, &[ops_c, r2, ops_d, r1, second, words[0], words[1]]);
    }

    /// The giant detector at the frame's object slot, staged from `spec`.
    fn stage_giant(&mut self, spec: GiantSpec) -> u32 {
        let giant = self.detector_frame() + 0x40;
        self.mem.set_u32(giant, GIANT_VTABLE);
        self.mem.set_u32(giant + 4, spec.owner);
        self.mem.set_f32(giant + 0x10, spec.lo.x);
        self.mem.set_f32(giant + 0x10 + 4, spec.lo.y);
        self.mem.set_f32(giant + 0x10 + 8, spec.lo.z);
        self.mem.set_f32(giant + 0x10 + 12, spec.lo.w);
        self.mem.set_f32(giant + 0x20, spec.hi.x);
        self.mem.set_f32(giant + 0x20 + 4, spec.hi.y);
        self.mem.set_f32(giant + 0x20 + 8, spec.hi.z);
        self.mem.set_f32(giant + 0x20 + 12, spec.hi.w);
        self.mem.set_u32(giant + 0x30, 0);
        self.mem.set_u32(giant + 0x34, 0);
        self.mem.set_u32(giant + 0x38, spec.scale);
        self.mem.set_u32(giant + 0x3c, spec.word);
        giant
    }
}

impl Detectors<'_> {
    /// Slot 0x118 at `sp`: the entity's collision grid, read from the image for bodies.
    fn grid_at(&mut self, sp: u32, entity: u32) -> u32 {
        // A body's (the probes ask each body in their cells twice) is read here.
        // An entity's without a grid (`CEntity::Vf118`) is 0.
        let target = vslot(&self.mem, entity, 0x118);
        if matches!(target, BODY_GRID | crate::entities::ENTITY_VF118) && sp != 0 {
            return match target {
                BODY_GRID => rbr_physics::collision::layout::Body::new(entity).grid(&self.mem),
                _ => 0,
            };
        }
        self.slot(sp, entity, 0x118, &[])
    }
}

impl DetectorHost for Detectors<'_> {
    fn entity_grid(&mut self, entity: u32) -> u32 {
        let b = self.detector_frame();
        self.grid_at(b - 4, entity)
    }

    fn grid_active(&mut self, entity: u32) -> u32 {
        let sp = self.detector_frame() - 4;
        if vslot(&self.mem, entity, 0x110) == crate::collision::BODY_VF110 && sp != 0 {
            return rbr_physics::collision::layout::body_grid_active(&self.mem, entity) as u32;
        }
        self.slot(sp, entity, 0x110, &[])
    }

    fn has_grid(&mut self, entity: u32) -> u32 {
        self.slot(self.detector_frame() - 4, entity, 0x10c, &[])
    }

    fn transform(&mut self, sp: u32, entity: u32) -> u32 {
        crate::call_or_trivial(self.host, sp, vslot(&self.mem, entity, 0x30), entity, &[])
    }

    fn second_transform(&mut self, sp: u32, entity: u32) -> u32 {
        crate::call_or_trivial(self.host, sp, vslot(&self.mem, entity, 0x34), entity, &[])
    }

    fn entity_box(&mut self, entity: u32, which: BoxOut) -> (Vec4, Vec4) {
        let b = self.detector_frame();
        let (lo, hi) = match which {
            BoxOut::L1Pen => (b + 0x30, b + 0x20),
            BoxOut::L1Coll => (b + 0x40, b + 0x50),
            BoxOut::L2Pen => (b + 0x40, b + 0x30),
        };
        let sp = b - 0xc;
        // `CEntity::Vf120`'s jump to a body's `CBody::Vf11C` enters at its own esp, with its words.
        if !(vslot(&self.mem, entity, 0x120) == crate::entities::ENTITY_VF120
            && vslot(&self.mem, entity, 0x11c) == crate::collision::BODY_VF11C
            && crate::collision::body_box_direct(&mut self.mem, sp, entity, lo, hi))
        {
            self.slot(sp, entity, 0x120, &[lo, hi]);
        }
        (Vec4::load(&self.mem, lo), Vec4::load(&self.mem, hi))
    }

    fn overlaps_box(&mut self, sp: u32, entity: u32, lo: u32, hi: u32) -> u32 {
        if vslot(&self.mem, entity, 0xcc) == BODY_OVERLAPS {
            let mut none = None;
            let last = self.vf_cc.as_mut().unwrap_or(&mut none);
            if let Some(flag) = crate::collision::body_vf_cc_direct(self.host, &mut self.mem, sp, entity, lo, hi, last)
            {
                return flag;
            }
        }
        self.slot(sp, entity, 0xcc, &[lo, hi])
    }

    fn pair_response(&mut self, sp: u32, entity: u32, pair: u32, other: u32, extra: u32) -> u32 {
        self.slot(sp, entity, 0xd0, &[pair, other, extra])
    }

    fn l2coll_overlaps(&mut self, other: u32, lo: u32, hi: u32) -> u32 {
        let b = self.detector_frame();
        self.overlaps_box(b - 0xc, other, lo, hi)
    }

    fn l2coll_first_half(&mut self, detector: u32, owner: u32, other: u32, grid_d: u32, grid_b: u32) {
        let b = self.detector_frame();
        let identity = self.mem.u32(ROOT_IDENTITY);
        let m34 = self.second_transform(b - 4, other);
        self.grid_ops(b - 0x10, b + 0x1420, grid_d, identity, m34);
        let m30 = self.transform(b - 4, other);
        self.grid_ops(b - 0x10, b + 0x6c0, grid_b, identity, m30);
        self.body_pairs(detector, owner, other, b + 0x1420, b + 0x6c0);
    }

    fn kernel_overlaps(&mut self, entity: u32, lo: Vec3, hi: Vec3) -> u32 {
        let b = self.detector_frame();
        self.mem.set_f32(b + 0x30, lo.x);
        self.mem.set_f32(b + 0x30 + 4, lo.y);
        self.mem.set_f32(b + 0x30 + 8, lo.z);
        self.mem.set_f32(b + 0x40, hi.x);
        self.mem.set_f32(b + 0x40 + 4, hi.y);
        self.mem.set_f32(b + 0x40 + 8, hi.z);
        let identity = self.mem.u32(ROOT_IDENTITY);
        self.mem.set_u32(b + 0x28, b + 0x30);
        self.mem.set_u32(b + 0x28 + 4, identity);
        self.mem.set_u32(b + 0x20, b + 0x40);
        self.mem.set_u32(b + 0x20 + 4, identity);
        self.overlaps_box(b - 0xc, entity, b + 0x28, b + 0x20)
    }

    fn kernel_record(&mut self, entity: u32, record: u32) {
        let b = self.detector_frame();
        let identity = self.mem.u32(ROOT_IDENTITY);
        let frame = self.transform(b - 8, entity);
        let grid = self.grid_at(b - 0xc, entity);
        self.grid_ops(b - 0x10, record, grid, frame, identity);
    }

    fn l2coll_second_half(&mut self, detector: u32, owner: u32, other: u32) {
        let b = self.detector_frame();
        let a = self.second_transform(b - 4, owner);
        let inner = self.second_transform(b - 8, other);
        let gate = self.grid_at(b - 0xc, other);
        self.grid_ops(b - 0x10, b + 0x10, gate, inner, a);
        let b30 = self.transform(b - 4, owner);
        let inner2 = self.transform_with(b - 8, other, b30);
        let gate2 = self.grid_at(b - 0xc, other);
        self.grid_ops(b - 0x10, b + 0xd70, gate2, inner2, b30);
        self.body_pairs(detector, other, owner, b + 0x10, b + 0xd70);
    }

    fn child_gate(&mut self, entity: u32) -> u32 {
        self.slot(self.detector_frame() - 4, entity, 0x80, &[])
    }

    fn transform_with(&mut self, sp: u32, entity: u32, arg: u32) -> u32 {
        crate::call_or_trivial(self.host, sp, vslot(&self.mem, entity, 0x30), entity, &[arg])
    }

    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32 {
        let sp = self.detector_frame() - 8;
        if let Some(eax) = crate::entities::exclusion_test_direct(self.host, &mut self.mem, sp, entity, other) {
            return eax;
        }
        self.host.call_at(sp, EXCLUSION_TEST, entity, &[other]).eax
    }

    fn grid_ops(&mut self, sp: u32, at: u32, grid: u32, frame: u32, other_frame: u32) {
        crate::collision::call_grid(self.host, sp, E37_GRID_COPY, at, &[grid, frame, other_frame]);
    }

    fn min_max(&mut self, sp: u32, at: u32, other: u32, lo: u32, hi: u32) {
        self.host.call_at(sp, MIN_MAX, at, &[other, lo, hi]);
    }

    fn giant_boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4) {
        let b = self.detector_frame();
        let other_frame = self.second_transform(b - 4, other);
        let frame = self.second_transform(b - 8, owner);
        let grid = self.grid_at(b - 0xc, owner);
        self.grid_ops(b - 0x10, b + 0x6f0, grid, frame, other_frame);
        let other_frame = self.transform(b - 4, other);
        let frame = self.transform(b - 8, owner);
        let grid = self.grid_at(b - 0xc, owner);
        self.grid_ops(b - 0x10, b + 0x40, grid, frame, other_frame);
        self.min_max(b - 0x10, b + 0x6f0, b + 0x40, b + 0x30, b + 0x20);
        (Vec4::load(&self.mem, b + 0x30), Vec4::load(&self.mem, b + 0x20))
    }

    fn giant_overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32 {
        let b = self.detector_frame();
        self.mem.set_f32(b + 0x30, lo.x);
        self.mem.set_f32(b + 0x30 + 4, lo.y);
        self.mem.set_f32(b + 0x30 + 8, lo.z);
        self.mem.set_f32(b + 0x30 + 12, lo.w);
        self.mem.set_f32(b + 0x20, hi.x);
        self.mem.set_f32(b + 0x20 + 4, hi.y);
        self.mem.set_f32(b + 0x20 + 8, hi.z);
        self.mem.set_f32(b + 0x20 + 12, hi.w);
        self.mem.set_u32(b + 0x10, b + 0x20);
        self.mem.set_u32(b + 0x10 + 4, other);
        self.mem.set_u32(b + 0x18, b + 0x30);
        self.mem.set_u32(b + 0x18 + 4, other);
        self.overlaps_box(b - 0xc, other, b + 0x18, b + 0x10)
    }

    fn giant_pair_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        let b = self.detector_frame();
        self.mem.set_u32(b + 0x18, b + 0x40);
        self.mem.set_u32(b + 0x18 + 4, other);
        self.pair_response(b - 0x10, owner, b + 0x18, other, extra)
    }

    fn clear_ops(&mut self, which: GridOps) {
        let b = self.detector_frame();
        let at = match which {
            GridOps::GiantOps => b + 0x40,
            GridOps::GiantOldOps => b + 0x6f0,
            GridOps::L1PenL2Ops => b + 0x90 + 0x30,
            GridOps::L1CollOps => b + 0x80,
            GridOps::L1CollOldOps => b + 0x730,
            GridOps::L2PenOtherOps => b + 0x50,
            GridOps::L2PenOwnerOps => b + 0x700,
            GridOps::L2CollAOps => b + 0x10,
            GridOps::L2CollBOps => b + 0x6c0,
            GridOps::L2CollCOps => b + 0xd70,
            GridOps::L2CollDOps => b + 0x1420,
        };
        crate::collision::ray_clear_at(self.host, &mut self.mem, at);
    }

    fn cells(&mut self, lo: Xy, hi: Xy, out: CellOut) -> [u32; 4] {
        let f = self.detector_frame();
        let (clo, chi, cout) = match out {
            CellOut::L1Pen => (f + 0x30, f + 0x20, f + 0x80),
            CellOut::L1Coll => (f + 0x40, f + 0x50, f + 0x60),
            CellOut::Kernel => (f + 0x30, f + 0x40, f + 0x50),
        };
        self.mem.set_f32(clo, lo.x);
        self.mem.set_f32(clo + 4, lo.y);
        self.mem.set_f32(chi, hi.x);
        self.mem.set_f32(chi + 4, hi.y);
        match crate::collision::box_cells_direct(self.host, &mut self.mem, clo, chi) {
            Some(found) => {
                layout::set_cells(&mut self.mem, cout, found);
                found
            }
            None => {
                crate::collision::call_grid(self.host, f - 0x10, E45_CELL_QUERY, 0, &[clo, chi, cout]);
                [0, 1, 2, 3].map(|k| self.mem.u32(cout + 4 * k))
            }
        }
    }

    fn kernel_tests(&mut self, mem: &mut Mem, frame: u32, node: u32, mask: u32, excluded: u32) -> Option<KernelTest> {
        let last = self.vf_cc.as_ref()?;
        let ret = crate::runner::CALL_RET;
        let host = self.host;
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

    fn build_l1pen_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L1PenL2 {
        let b = self.detector_frame();
        self.mem.set_f32(b + 0x30, lo.x);
        self.mem.set_f32(b + 0x30 + 4, lo.y);
        self.mem.set_f32(b + 0x30 + 8, lo.z);
        self.mem.set_f32(b + 0x30 + 12, lo.w);
        self.mem.set_f32(b + 0x20, hi.x);
        self.mem.set_f32(b + 0x20 + 4, hi.y);
        self.mem.set_f32(b + 0x20 + 8, hi.z);
        self.mem.set_f32(b + 0x20 + 12, hi.w);
        self.host.call_at(b - 0x18, PENETRATION_CTOR, b + 0x90, &[owner, b + 0x30, b + 0x20, scale, word]);
        L1PenL2
    }

    fn notify_filtered(&mut self, sp: u32, cell: u32, detector: u32) {
        crate::collision::call_grid(self.host, sp, NOTIFY_FILTERED, cell, &[detector]);
    }

    fn notify_l1pen_cell(&mut self, cell: u32, _l2: L1PenL2) {
        let b = self.detector_frame();
        crate::collision::call_grid(self.host, b - 8, NOTIFY_FILTERED, cell, &[b + 0x90]);
    }

    fn detect_giant(&mut self, spec: GiantSpec, node: u32) {
        let b = self.detector_frame();
        let giant = self.stage_giant(spec);
        self.slot(b - 8, giant, 4, &[node]);
    }

    fn walk_giant(&mut self, entity: u32, spec: GiantSpec) {
        let b = self.detector_frame();
        let giant = self.stage_giant(spec);
        crate::entities::walk_at(self.host, &self.mem, b - 8, entity, crate::entities::EntityWalk::PreOrder(giant));
    }

    fn l1coll_grid_old_ops(&mut self, other: u32) {
        let b = self.detector_frame();
        let identity = self.mem.u32(ROOT_IDENTITY);
        let frame = self.second_transform(b - 8, other);
        let grid = self.grid_at(b - 0xc, other);
        self.grid_ops(b - 0x10, b + 0x730, grid, frame, identity);
    }

    fn l1coll_grid_ops(&mut self, other: u32) {
        let b = self.detector_frame();
        let identity = self.mem.u32(ROOT_IDENTITY);
        let frame = self.transform(b - 8, other);
        let grid = self.grid_at(b - 0xc, other);
        self.grid_ops(b - 0x10, b + 0x80, grid, frame, identity);
    }

    fn build_l1coll_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L1CollL2 {
        let b = self.detector_frame();
        self.mem.set_f32(b + 0x40, lo.x);
        self.mem.set_f32(b + 0x40 + 4, lo.y);
        self.mem.set_f32(b + 0x40 + 8, lo.z);
        self.mem.set_f32(b + 0x40 + 12, lo.w);
        self.mem.set_f32(b + 0x50, hi.x);
        self.mem.set_f32(b + 0x50 + 4, hi.y);
        self.mem.set_f32(b + 0x50 + 8, hi.z);
        self.mem.set_f32(b + 0x50 + 12, hi.w);
        let identity = self.mem.u32(ROOT_IDENTITY);
        let l2 = b + 0x18;
        self.mem.set_u32(l2, L2_VTABLE);
        self.mem.set_u32(l2 + 4, owner);
        self.mem.set_u32(l2 + 8, b + 0x40);
        self.mem.set_u32(l2 + 8 + 4, identity);
        self.mem.set_u32(l2 + 0x10, b + 0x50);
        self.mem.set_u32(l2 + 0x10 + 4, identity);
        self.mem.set_u32(l2 + 0x18, b + 0x730);
        self.mem.set_u32(l2 + 0x1c, b + 0x80);
        self.mem.set_u32(l2 + 0x20, scale);
        self.mem.set_u32(l2 + 0x24, word);
        L1CollL2
    }

    fn notify_l1coll_cell(&mut self, cell: u32, _l2: L1CollL2) {
        let b = self.detector_frame();
        crate::collision::call_grid(self.host, b - 8, NOTIFY_FILTERED, cell, &[b + 0x18]);
    }

    fn detect_l2(&mut self, _l2: L1CollL2, node: u32) {
        let b = self.detector_frame();
        self.slot(b - 0x18, b + 0x18, 4, &[node]);
    }

    fn walk_l2(&mut self, _l2: L1CollL2, node: u32) {
        let b = self.detector_frame();
        crate::entities::walk_at(self.host, &self.mem, b - 0x18, node, crate::entities::EntityWalk::PreOrder(b + 0x18));
    }

    fn detect_l1_detector(&mut self, spec: L1DetectorSpec, node: u32) {
        let detector = self.stage_l1_detector(spec);
        self.slot(self.entry - 0x1c, detector, 4, &[node]);
    }

    fn detect_cl1(&mut self, spec: CL1Spec, node: u32) {
        let detector = self.stage_cl1(spec);
        self.slot(self.entry - 0x18, detector, 4, &[node]);
    }

    fn walk_cl1(&mut self, spec: CL1Spec, node: u32) {
        let detector = self.stage_cl1(spec);
        crate::entities::walk_at(
            self.host,
            &self.mem,
            self.entry - 0x18,
            node,
            crate::entities::EntityWalk::PreOrder(detector),
        );
    }

    fn l2pen_owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        let b = self.detector_frame();
        let ignored30 = self.transform(b - 4, other);
        let pad30 = self.transform(b - 8, owner);
        let grid = self.grid_at(b - 0xc, owner);
        self.grid_ops(b - 0x10, b + 0x700, grid, pad30, ignored30);
        self.mem.set_u32(b + 0x18, b + 0x700);
        self.mem.set_u32(b + 0x18 + 4, other);
        self.pair_response(b - 0x10, owner, b + 0x18, other, extra)
    }

    fn l2pen_other_response(&mut self, owner: u32, other: u32, extra: u32) {
        let b = self.detector_frame();
        let pad30 = self.transform(b - 4, owner);
        let other30 = self.transform(b - 8, other);
        let grid = self.grid_at(b - 0xc, other);
        self.grid_ops(b - 0x10, b + 0x50, grid, other30, pad30);
        self.mem.set_u32(b + 0x20, b + 0x50);
        self.mem.set_u32(b + 0x20 + 4, owner);
        self.pair_response(b - 0x10, other, b + 0x20, owner, extra);
    }

    fn walk_l1_detector(&mut self, spec: L1DetectorSpec, node: u32) {
        let detector = self.stage_l1_detector(spec);
        crate::entities::walk_at(
            self.host,
            &self.mem,
            self.entry - 0x1c,
            node,
            crate::entities::EntityWalk::PreOrder(detector),
        );
    }
}

impl CollideHost for Detectors<'_> {
    fn chan_enter(&mut self, sp: u32, chan: u32, sample: u32, name: u32) {
        self.host.call_at(sp, 0x528880, chan, &[sample, name, 0]);
    }

    fn prof_exit(&mut self, sp: u32, chan: u32) {
        self.host.call_at(sp, 0x528690, chan, &[]);
    }

    fn run_collision_detectors(&mut self, physics: u32, word: u32) {
        self.host.call_at(self.collide_stack().worker_sp(), 0x526a70, physics, &[word]);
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
        self.host.call_at(self.collide_stack().call_sp(), 0x4fbc20, solver, &[]);
    }

    fn solver_fraction(&mut self, solver: u32) -> f64 {
        self.host.call_at(self.collide_stack().call_sp(), 0x4fc500, solver, &[]).st0
    }

    fn solver_hit_count(&mut self, solver: u32) -> u32 {
        self.host.call_at(self.collide_stack().call_sp(), 0x4fbca0, solver, &[]).eax
    }

    fn solver_pass(&mut self, solver: u32) {
        self.host.call_at(self.collide_stack().call_sp(), 0x4fca20, solver, &[]);
    }

    fn solver_post(&mut self, target: u32, solver: u32) {
        self.host.call_at(self.collide_stack().call_sp(), target, solver, &[]);
    }

    fn advance_contact_bodies(&mut self, physics: u32, fraction: f32) {
        self.host.call_at(self.collide_stack().worker_sp(), 0x525640, physics, &[fraction.to_bits()]);
    }

    fn advance_contact_bodies_remainder(&mut self, physics: u32, window: f32) {
        self.host.call_at(self.collide_stack().worker_sp(), 0x525760, physics, &[window.to_bits()]);
    }

    fn init_pass(&mut self, sp: u32, target: u32, node: u32) {
        self.host.call_at(sp, target, node, &[]);
    }

    fn post_contact(&mut self, target: u32, node: u32) {
        self.host.call_at(self.collide_stack().slot_sp(), target, node, &[]);
    }
}

const MIN_MAX: u32 = 0x4e0ae0;
pub(super) const PENETRATION_CTOR: u32 = 0x5235b0;
const GIANT_VTABLE: u32 = 0x0073_f5d0;
const L2_VTABLE: u32 = 0x0073_f5a8;
const L1_PEN_VTABLE: u32 = 0x0073_f5b4;
const L1_COLLISION_VTABLE: u32 = 0x0073_f7b0;
const NOTIFY_FILTERED: u32 = 0x4e0080;

/// thiscall `(other)`: `CL2GiganticPenetrationDetector::Vf04`.
pub(super) fn giant_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::with_frame(ctx, r.esp, layout::GIANT_LOCALS);
    layout::giant_penetration_detect(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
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

/// thiscall `(other)`: `CL2PenetrationDetector::Vf04`.
pub(super) fn penetration_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::with_frame(ctx, r.esp, layout::L2PEN_LOCALS);
    layout::l2_penetration_detect(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// thiscall `(other)`: `E46L2Detector::Vf04`.
pub(super) fn e46_l2_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::with_frame(ctx, r.esp, layout::L2COLL_LOCALS);
    layout::l2_collision_detect(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// thiscall `(other)`: `E46L1PenDetector::Vf04`.
pub(super) fn l1_pen_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::with_frame(ctx, r.esp, layout::L1PEN_LOCALS);
    layout::l1_penetration_detect(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// stdcall `(a, b, mask, excluded, out)`: `E46_Kernel5bd0`, whether it collected any entity (eax).
pub(super) fn kernel_5bd0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, mask, excluded, out, ..] = r.stack;
    let args = layout::KernelArgs { center: a, half_size: b, mask, excluded, out };
    let mut calls = Detectors { vf_cc: Some(None), ..Detectors::with_frame(ctx, r.esp, layout::KERNEL_LOCALS) };
    let any = layout::kernel_collect(&mut ctx.mem, &mut calls, args, r.esp);
    Ok(Return::void(any as u32, 0x14))
}

/// thiscall `(other)`: `CL1CollisionDetector::Vf04`.
pub(super) fn l1_collision_vf04(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::with_frame(ctx, r.esp, layout::L1COLL_LOCALS);
    layout::l1_collision_detect(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// thiscall `()`: `CPhysics::PenCheck`.
pub(super) fn penetration_check(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::new(ctx, r.esp);
    layout::penetration_check(&mut ctx.mem, &mut calls, r.ecx);
    Ok(Return::void(0, 0))
}

/// thiscall `(window)`: `CPhysics::CollideWork`, the pass count (eax).
pub(super) fn collide_window(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::new(ctx, r.esp);
    let window = f32::from_bits(r.stack[0]);
    let passes = super::on_core(ctx, |core| layout::collide_window(core, &mut calls, r.ecx, window, r.esp));
    Ok(Return::void(passes, 4))
}

/// thiscall `(word)`: `CPhysics::Work6a70`.
pub(super) fn run_collision_detectors(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Detectors::new(ctx, r.esp);
    layout::run_collision_detectors(&mut ctx.mem, &mut calls, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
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
