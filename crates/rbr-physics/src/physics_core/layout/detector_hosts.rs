//! The calls the detectors and the contact loop make into the original's code (`RBR_E45_PhysB.cpp`,
//! `RBR_E46_Kernels.cpp`, `RBR_E46_Detectors.cpp`, `RBR_E46_Small.cpp`): `CL2GiganticPenetrationDetector::Vf04`
//! (0x5242c0), `E46L1PenDetector::Vf04` (0x525a20), `E46_Kernel5bd0` (0x525bd0), `CL1CollisionDetector::Vf04`
//! (0x526ad0), `CPhysics::PenCheck` (0x526cc0) and `CPhysics::CollideWork` (0x526d20). The detectors are stack
//! objects handed to the entity walk, so their frames are the original's (`detector_calls`); the calls they make are
//! the host's, at the original's entry stack pointers.

use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::Xy;

/// Which detector's box slots `entity_box` stages through (name ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BoxOut {
    L1Pen,
    L1Coll,
    L2Pen,
}

/// Which detector's cell slots `cells` stages through (name ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum CellOut {
    L1Pen,
    L1Coll,
    Kernel,
}

/// The L1 penetration detector's embedded L2 detector, built once per run: the port holds it opaquely,
/// the impl maps it to the frame slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L1PenL2;

/// The L1 collision detector's embedded L2 detector, built once per run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L1CollL2;

/// The penetration check's L1 detector, as values (name ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L1DetectorSpec {
    pub solver: u32,
    pub state: u32,
}

/// The collision detectors' CL1 detector, as values (name ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CL1Spec {
    pub word: u32,
    pub solver: u32,
}

/// The giant detector's frame-built object, as values (name ours).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GiantSpec {
    pub owner: u32,
    pub lo: Vec4,
    pub hi: Vec4,
    pub scale: u32,
    pub word: u32,
}
/// One grid-ops buffer of the detectors' frames (name ours). The fill (`grid_ops`) and the clear take one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum GridOps {
    GiantOps,
    GiantOldOps,
    L1PenL2Ops,
    L1CollOps,
    L1CollOldOps,
    L2PenOtherOps,
    L2PenOwnerOps,
    L2CollAOps,
    L2CollBOps,
    L2CollCOps,
    L2CollDOps,
}
/// The calls the detectors make, each with its callee's entry stack pointer `sp`. The entity slots are virtual (the
/// C++ names them by their vtable offset; their meanings are not all known).
pub trait DetectorHost {
    /// Slot 0x118: the entity's collision grid, 0 for none (name ours).
    fn collision_grid(&mut self, sp: u32, entity: u32) -> u32;
    /// Slot 0x110 (`CBody::Vf110`: its grid is active) and slot 0x10c (`CBody::Vf10C`: it has a grid), the gates the
    /// detectors test (nonzero passes).
    fn grid_active(&mut self, entity: u32) -> u32;
    fn has_grid(&mut self, entity: u32) -> u32;
    /// Slots 0x30 and 0x34: the entity's two transforms (`Vf30`, `Vf34`).
    fn transform(&mut self, sp: u32, entity: u32) -> u32;
    fn second_transform(&mut self, sp: u32, entity: u32) -> u32;
    /// Slot 0x120: the entity's box, its corners as values (staged through `which` slots).
    fn entity_box(&mut self, entity: u32, which: BoxOut) -> (Vec4, Vec4);
    /// Slot 0xcc: whether the entity overlaps the box of the two pair objects (name ours).
    fn overlaps_box(&mut self, sp: u32, entity: u32, lo: u32, hi: u32) -> u32;
    /// Slot 0x80: the entity's gate on its children and its parent's (nonzero passes) (name ours).
    fn child_gate(&mut self, entity: u32) -> u32;
    /// Slot 0x30 called with one argument (`E34Call12_1::S30`).
    fn transform_with(&mut self, sp: u32, entity: u32, arg: u32) -> u32;
    /// Slot 0xd0: the penetration response with the pair object, the other entity and the detector's word (eax).
    fn pair_response(&mut self, sp: u32, entity: u32, pair: u32, other: u32, extra: u32) -> u32;
    /// The L2 collision detector's box test on `other` with the detector's two pair objects.
    fn l2coll_overlaps(&mut self, other: u32, lo: u32, hi: u32) -> u32;
    /// The L2 collision detector's owner half: the owner's and `other`'s grid ops and their pair response.
    fn l2coll_first_half(&mut self, detector: u32, owner: u32, other: u32, grid_d: u32, grid_b: u32);
    /// The L2 collision detector's mirrored half, when `other`'s grid answers.
    fn l2coll_second_half(&mut self, detector: u32, owner: u32, other: u32);
    /// The kernel's box test on `entity` with the box corners.
    fn kernel_overlaps(&mut self, entity: u32, lo: Vec3, hi: Vec3) -> u32;
    /// The kernel's grid ops of `entity`'s frame to the heap `record`.
    fn kernel_record(&mut self, entity: u32, record: u32);
    /// `CEntity::E43_ExclF80` (0x519f80): 0 when the entity excludes `other`.
    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32;
    /// `E37GridOps::M6610` (0x4f6610) on the grid ops at `at`.
    fn grid_ops(&mut self, sp: u32, at: u32, grid: u32, frame: u32, other_frame: u32);
    /// `E33Vec4::MinMaxA` (0x4e0ae0) on the grid ops at `at`, with the other grid ops and the two outputs.
    fn min_max(&mut self, sp: u32, at: u32, other: u32, lo: u32, hi: u32);
    /// `E38RayClear` (0x4f6740) on one grid-ops buffer.
    fn clear_ops(&mut self, which: GridOps);
    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi` (staged through `out` slots).
    fn cells(&mut self, lo: Xy, hi: Xy, out: CellOut) -> [u32; 4];
    /// `CL2PenetrationDetector::Ctor` (0x5235b0): builds the L1 penetration detector's L2 detector from the
    /// box values (`scale` is the scale word's bits).
    fn build_l1pen_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L1PenL2;
    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the detector.
    fn notify_filtered(&mut self, sp: u32, cell: u32, detector: u32);
    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the L1 penetration detector's L2 detector.
    fn notify_l1pen_cell(&mut self, cell: u32, l2: L1PenL2);
    /// The giant detector on `node`, built from `spec`.
    fn detect_giant(&mut self, spec: GiantSpec, node: u32);
    /// The giant detector on `entity`'s children, rebuilt from `spec`.
    fn walk_giant(&mut self, entity: u32, spec: GiantSpec);
    /// The giant detector's two grid-ops fills and their box union, as values.
    fn giant_boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4);
    /// Whether `other` overlaps the box `(lo, hi)` (the giant's union).
    fn giant_overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32;
    /// The giant detector's penetration response with its grid ops and `other`.
    fn giant_pair_response(&mut self, owner: u32, other: u32, extra: u32) -> u32;
    /// The L1 collision detector's two grid-ops fills on `other`'s frames.
    fn l1coll_grid_old_ops(&mut self, other: u32);
    fn l1coll_grid_ops(&mut self, other: u32);
    /// The L1 collision detector's L2 detector, built from the box values (`scale` is the scale word's bits).
    fn build_l1coll_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L1CollL2;
    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the L1 collision detector's L2 detector.
    fn notify_l1coll_cell(&mut self, cell: u32, l2: L1CollL2);
    /// The L2 detector on `node` and on `node`'s children.
    fn detect_l2(&mut self, l2: L1CollL2, node: u32);
    fn walk_l2(&mut self, l2: L1CollL2, node: u32);
    /// The penetration check's L1 detector on `node` and on `node`'s children, from `spec`.
    fn detect_l1_detector(&mut self, spec: L1DetectorSpec, node: u32);
    fn walk_l1_detector(&mut self, spec: L1DetectorSpec, node: u32);
    /// The collision detectors' CL1 detector on `node` and on `node`'s children, from `spec`.
    fn detect_cl1(&mut self, spec: CL1Spec, node: u32);
    fn walk_cl1(&mut self, spec: CL1Spec, node: u32);
    /// The L2 penetration detector's owner response with its grid ops and `other`; answers nonzero when it ran.
    fn l2pen_owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32;
    /// The L2 penetration detector's other response with its grid ops and the owner.
    fn l2pen_other_response(&mut self, owner: u32, other: u32, extra: u32);
    /// The probe kernel's tests of the entity at the cell node `node` (`kernel_collect`, whose frame is `frame`: the
    /// flags against `mask` and `excluded`, the grid and its solid byte, the overlap with the box of the frame's
    /// pairs), answered by a host that knows how they come out, with the words their calls write written. `None`
    /// runs them.
    fn kernel_tests(
        &mut self,
        _mem: &mut Mem,
        _frame: u32,
        _node: u32,
        _mask: u32,
        _excluded: u32,
    ) -> Option<KernelTest> {
        None
    }
    /// A cell list's first link and a link's next as the step leaves them: the image's unless the host holds them
    /// (`collision::layout::cell_links`).
    fn cell_first(&self, mem: &Mem, cell: u32) -> u32 {
        mem.u32(cell)
    }
    fn cell_next(&self, mem: &Mem, node: u32) -> u32 {
        mem.u32(node)
    }
}

/// How the probe kernel's tests of an entity came out ([`DetectorHost::kernel_tests`]): it passes, or it fails and the
/// walk goes on at `next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelTest {
    Pass,
    Fail { next: u32 },
}

/// The calls `CPhysics::CollideWork` makes, at their entry stack pointers.
pub trait CollideHost {
    /// `E46ProfChan::Enter` (0x528880) and `ProfExit` (0x528690) on the channel at `chan`.
    fn chan_enter(&mut self, sp: u32, chan: u32, sample: u32, name: u32);
    fn prof_exit(&mut self, sp: u32, chan: u32);
    /// `CPhysics::Work6a70` (0x526a70): the collision detectors over the entities.
    fn run_collision_detectors(&mut self, physics: u32, word: u32);
    /// The telemetry hooks (named by what they are given): 0x499e70 with the event list, 0x499e90 after the solver.
    fn telemetry_events(&mut self, receiver: u32, events: u32);
    fn telemetry_after_solve(&mut self, receiver: u32);
    /// The solver's sweep (0x4fbc20), its fraction (0x4fc500, the x87 result), its hit count (0x4fbca0), its pass
    /// (0x4fca20) and its slot 2 (`target`).
    fn solver_sweep_events(&mut self, solver: u32);
    fn solver_fraction(&mut self, solver: u32) -> f64;
    fn solver_hit_count(&mut self, solver: u32) -> u32;
    fn solver_pass(&mut self, solver: u32);
    fn solver_post(&mut self, target: u32, solver: u32);
    /// `CPhysics::Work5640` (0x525640) with the fraction and `Work5760` (0x525760) with the window.
    fn advance_contact_bodies(&mut self, physics: u32, fraction: f32);
    fn advance_contact_bodies_remainder(&mut self, physics: u32, window: f32);
    /// The entity slots 0x48 and 0x54 (`target`) on `node` (`layout::INIT_PASS_SLOT`, `POST_CONTACT_SLOT`).
    fn init_pass(&mut self, sp: u32, target: u32, node: u32);
    fn post_contact(&mut self, target: u32, node: u32);
}
