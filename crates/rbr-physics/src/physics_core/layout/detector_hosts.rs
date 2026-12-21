//! The calls the detectors and the contact loop make into the original's code (`RBR_E45_PhysB.cpp`,
//! `RBR_E46_Kernels.cpp`, `RBR_E46_Detectors.cpp`, `RBR_E46_Small.cpp`): `CL2GiganticPenetrationDetector::Vf04`
//! (0x5242c0), `CL2PenetrationDetector::Vf04` (0x524480), `E46L2Detector::Vf04` (0x5257e0),
//! `E46L1PenDetector::Vf04` (0x525a20), `E46_Kernel5bd0` (0x525bd0), `CL1CollisionDetector::Vf04` (0x526ad0),
//! `CPhysics::PenCheck` (0x526cc0), `Work6a70` (0x526a70) and `CollideWork` (0x526d20). One trait a detector, with
//! values in and out. The detectors are stack objects in the original, handed to the entity walk by address; here
//! they are values ([`DetectorValue`]) with the words their `Vf04`s read, and the impl enters each call at the
//! original's depth.

use crate::collision::grid_copy::{ContactEnd, FramedGrid, GridCopy};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::Xy;

/// The gates the detectors ask of an entity. The slots are virtual (the C++ names them by their vtable offset; their
/// meanings are not all known); nonzero passes.
pub trait EntityGates {
    /// Slot 0x118: the entity's collision grid, 0 for none (name ours).
    fn entity_grid(&mut self, entity: u32) -> u32;
    /// Whether the grid is a collision grid with its disabling word set (`E37Get67C`).
    fn grid_disabled(&mut self, grid: u32) -> bool;
    /// Slot 0x110 (`CBody::Vf110`): its grid is active.
    fn grid_active(&mut self, entity: u32) -> u32;
    /// Slot 0x10c (`CBody::Vf10C`): it has a grid.
    fn has_grid(&mut self, entity: u32) -> u32;
    /// Slot 0x80: the entity's gate on its children and its parent's (name ours).
    fn child_gate(&mut self, entity: u32) -> u32;
    /// `CEntity::E43_ExclF80` (0x519f80): 0 when the entity excludes `other`.
    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32;
}

/// What an `E46L2Detector` holds that the detectors read by address in the original: its two grids (`+0x18`, `+0x1c`:
/// `other`'s in its second frame and its frame) and the pair objects of its box (`+0x8`, `+0x10`), as values.
#[derive(Clone, Debug)]
pub struct L2Held {
    pub grids: [GridCopy; 2],
    pub lo: ContactEnd,
    pub hi: ContactEnd,
}

/// A `CL2GiganticPenetrationDetector`: its owner, the owner's box, and the scale and word of the L1 detector that
/// builds it (name ours).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Giant {
    pub owner: u32,
    pub lo: Vec4,
    pub hi: Vec4,
    pub scale: u32,
    pub word: u32,
}

/// A `CL2PenetrationDetector` as its `Vf04` reads it: the owner (`+4`), the owner's box corners (`+0x10`, `+0x20`)
/// and the word its response takes (`+0x6e4`). The constructor's scale (`+0x6e0`) and seeded rays (`+0x30`) are read
/// by nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct L2Pen {
    pub owner: u32,
    pub lo: Vec3,
    pub hi: Vec3,
    pub word: u32,
}

/// An `E46L2Detector`'s words: the owner (`+4`) and the scale and word of the L1 detector that builds it (`+0x20`,
/// `+0x24`); its grids and box are [`L2Held`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L2Coll {
    pub owner: u32,
    pub scale: u32,
    pub word: u32,
}

/// An `E46L1PenDetector`'s words: the scale (`+4`, 1.0's bits from `PenCheck`), the solver (`+8`) and the state
/// (`+0xc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L1Pen {
    pub scale: u32,
    pub solver: u32,
    pub state: u32,
}

/// A `CL1CollisionDetector`'s words: the word (`+4`) and the solver (`+8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L1Coll {
    pub word: u32,
    pub solver: u32,
}

/// A detector the entity walk and the cell notify hand on (the original's stack object, by its class).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetectorValue {
    Giant(Giant),
    L2Pen(L2Pen),
    L2Coll(L2Coll),
    L1Pen(L1Pen),
    L1Coll(L1Coll),
}

/// The calls of `CL2GiganticPenetrationDetector::Vf04`.
pub trait GiantHost: EntityGates {
    /// The owner's grid in `other`'s two frames (`E37GridOps::M6610`, slots 0x34 and 0x30) and the box around both
    /// (`E33Vec4::MinMaxA`, 0x4e0ae0): the box and the grid in `other`'s frame.
    fn boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4, GridCopy);
    /// Slot 0xcc of `other` with the box: whether it overlaps.
    fn overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32;
    /// Slot 0xd0 of the owner: the penetration response with its grid in `other`'s frame (`boxes`'), `other` and the
    /// detector's word.
    fn pair_response(&mut self, owner: u32, other: u32, extra: u32, grid: &GridCopy) -> u32;
    /// `E38RayClear` (0x4f6740) on the two grids `boxes` filled.
    fn clear_grids(&mut self);
}

/// The calls of `E46L1PenDetector::Vf04`.
pub trait L1PenHost: EntityGates {
    /// Slot 0x120: the entity's box, its two corners.
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4);
    /// `CL2PenetrationDetector::Ctor` (0x5235b0): the L2 detector on the owner's box (`scale` is the scale word's
    /// bits).
    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L2Pen;
    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi`.
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4];
    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the L2 detector.
    fn notify_cell(&mut self, cell: u32, l2: L2Pen);
    /// A giant detector on the wall `node`, then on its owner's children (`CEntity::E43_Walk1F0`, 0x51a1f0).
    fn visit_giant(&mut self, giant: Giant, node: u32);
    /// `E38RayClear` on the L2 detector's grid.
    fn clear_grids(&mut self);
}

/// The calls of `CL1CollisionDetector::Vf04`.
pub trait L1CollHost: EntityGates {
    /// `other`'s grid in its second frame (slot 0x34) and in its frame (slot 0x30): the L2 detector's two grids.
    fn fill_grids(&mut self, other: u32) -> [GridCopy; 2];
    /// Slot 0x120: the entity's box, its two corners.
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4);
    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi`.
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4];
    /// `CBodyLink::NotifyFiltered` (0x4e0080): the cell's bodies to the L2 detector, which holds `held`.
    fn notify_cell(&mut self, cell: u32, l2: L2Coll, held: &L2Held);
    /// The L2 detector, which holds `held`, on the wall `node`, then on its children.
    fn visit_l2(&mut self, node: u32, l2: L2Coll, held: &L2Held);
    /// `E38RayClear` on the two grids.
    fn clear_grids(&mut self);
}

/// The calls of `CL2PenetrationDetector::Vf04`.
pub trait L2PenHost: EntityGates {
    /// Slot 0x120: the entity's box, its two corners.
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4);
    /// The owner's grid in `other`'s frame, then slot 0xd0 of the owner with it, `other` and the detector's word:
    /// nonzero when it responded.
    fn owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32;
    /// The same from `other`'s side: its grid in the owner's frame, then its slot 0xd0.
    fn other_response(&mut self, owner: u32, other: u32, extra: u32);
    /// `E38RayClear` on the grid of `other_response`, and on that of `owner_response`.
    fn clear_other_grid(&mut self);
    fn clear_owner_grid(&mut self);
}

/// The calls of `E46L2Detector::Vf04`.
pub trait L2CollHost: EntityGates {
    /// Slot 0xcc of `other` with the detector's two pair objects (the held `lo` and `hi`): whether it overlaps.
    fn overlaps(&mut self, other: u32) -> u32;
    /// The detector's two grids (the ones it holds) in `other`'s second frame and frame: the two filled grids.
    fn owner_grids(&mut self, other: u32) -> [GridCopy; 2];
    /// `other`'s grid in the owner's second frame and frame: the two filled grids.
    fn other_grids(&mut self, owner: u32, other: u32) -> [GridCopy; 2];
    /// Slots 0x30 and 0x34 of `entity` from `E45PhysBody::M4250`: its frame and its second frame.
    fn frames(&mut self, entity: u32) -> (u32, u32);
    /// Slot 0xd4 of `entity` from `E45PhysBody::M4250`: the body-pair response with its two grid objects (the first
    /// pair's `a`, the second's `c`) and its other three arguments.
    fn body_pair_response(&mut self, entity: u32, pairs: [FramedGrid<'_>; 2], rest: [u32; 3]);
    /// `E38RayClear` on the two grids of `other_grids`, and on the two of `owner_grids`.
    fn clear_other_grids(&mut self);
    fn clear_owner_grids(&mut self);
}

/// The calls of the probe kernel (`E46_Kernel5bd0`).
pub trait KernelHost: EntityGates {
    /// `E45_M40C0` (0x5240c0): the four cells of the box between `lo` and `hi`.
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4];
    /// Slot 0xcc of `entity` with the probe's box: whether it overlaps.
    fn overlaps(&mut self, entity: u32, lo: Vec3, hi: Vec3) -> u32;
    /// `entity`'s grid in its frame (`E37GridOps::M6610`): the output's record.
    fn record(&mut self, entity: u32) -> GridCopy;
    /// The kernel's tests of the entity at the cell node `node` (the flags against `mask` and `excluded`, the grid
    /// and its solid byte, the overlap with the probe's box), answered by a host that knows how they come out, with
    /// the words their calls write written. `None` runs them.
    fn tests(&mut self, _mem: &mut Mem, _node: u32, _mask: u32, _excluded: u32) -> Option<KernelTest> {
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
    /// The entity's flags word (+0x60), read from held `Entities` when present.
    fn entity_flags(&self, mem: &Mem, entity: u32) -> u32 {
        mem.u32(entity + 0x60)
    }
}

/// The call of `CPhysics::PenCheck`.
pub trait PenCheckHost {
    /// An `E46L1PenDetector` (scale 1, the solver, the state) on the body `node`, then on its children.
    fn visit(&mut self, solver: u32, state: u32, node: u32);
}

/// The call of `CPhysics::Work6a70`.
pub trait CollisionRunHost {
    /// A `CL1CollisionDetector` (the word, the solver) on the body `node`, then on its children.
    fn visit(&mut self, word: u32, solver: u32, node: u32);
}

/// How the probe kernel's tests of an entity came out ([`KernelHost::tests`]): it passes, or it fails and the
/// walk goes on at `next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelTest {
    Pass,
    Fail { next: u32 },
}

/// The calls `CPhysics::CollideWork` makes, at their entry stack pointers.
pub trait CollideHost {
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
    /// The entity's init and post-contact passes (slots 0x48 and 0x54), dispatched by kind.
    fn init_pass(&mut self, sp: u32, node: u32);
    fn post_contact(&mut self, node: u32);
}
