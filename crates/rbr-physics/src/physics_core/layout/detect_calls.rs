//! The collision grid and detector objects in the game's memory (`RBR_E45_PhysB.cpp`): `E45_M40C0` (0x5240c0), which
//! looks up the cells of a box's corners on the collision grid, `E45_M46A0` (0x5246a0), which tests the box's edge
//! pairs against a work list, the penetration detector's constructor (0x5235b0) and the grid build `E45_MD60`
//! (0x523d60). The grid's `LookupTwin` (0x4e03b0) and the edge test `EdgeEdge` (0x4f8280) are the caller's (`GridHost`,
//! `EdgeHost`).

use crate::collision::grid_copy::GridCopy;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::{self, EdgeHit, Xy};
use crate::physics_core::layout;
use crate::physics_core::layout::detector_hosts::L2Pen;
use crate::physics_core::layout::KernelHit;
use crate::store::defs::DefBlocks;

/// The CDef flag that widens the cell lookup (`0x2000` of the CDef's flags, +0x160cc).
const CELL_WIDEN_FLAG: u32 = 0x2000;

/// The caller's side of the cell lookup: `CCellGrid::LookupTwin(x, y)` (thiscall on the grid, two float stack
/// arguments), which returns the cell's handle, 0 for none.
pub trait GridHost {
    fn cell_link_at(&mut self, grid: u32, x: f32, y: f32) -> u32;
}

/// `E45_M40C0` (0x5240c0, cdecl): the four cells of the box between the corners `a` and `b` (the original takes them
/// by address and writes the cells to its `out`). The grid is the cell grid global, and the box is widened when the
/// CDef's flags have `0x2000` (the drive's flags do).
pub fn box_cells(mem: &Mem, defs: &DefBlocks, host: &mut impl GridHost, a: Xy, b: Xy) -> [u32; 4] {
    let grid = layout::cell_grid(mem);
    let widened = layout::held_def_flags(mem, defs) & CELL_WIDEN_FLAG != 0;
    detect::box_cells(|x, y| host.cell_link_at(grid, x, y), a, b, widened)
}

/// The caller's side of the edge test: `E37GridOps::EdgeEdge` on a collected grid with the corners `a` and `b`
/// (thiscall, six stack pointers). A hit returns its point, distance, normal and hit word and leaves the grid's hit
/// bytes; a miss returns `None`.
pub trait EdgeHost {
    fn edge_edge(&mut self, grid: &mut GridCopy, a: Vec4, b: Vec3) -> Option<EdgeHit>;
}

/// `E45_M46A0` (0x5246a0, fastcall with ecx = self, which the port does not read; four stack arguments): sweeps the
/// edge pairs of the collected `list` between the corners `a` and `b`; the best hit, `None` when nothing hit.
pub fn sweep_edges_of(host: &mut impl EdgeHost, a: Vec4, b: Vec3, list: &mut [KernelHit]) -> Option<detect::EdgeBest> {
    let pairs: Vec<(usize, u32)> = list.iter().enumerate().map(|(i, hit)| (i, hit.entity)).collect();
    detect::edge_sweep(|i| host.edge_edge(&mut list[i].grid, a, b), &pairs)
}

/// The caller's side of the penetration detector's constructor: `E38RaySeeds` (0x4f6550, thiscall on the sub-object at
/// +0x30, which it clears), and `E01Vec4::CopyFrom` (0x43c5b0, thiscall: the 16 bytes at `from` go to `to`).
pub trait PenetrationHost {
    fn ray_seeds(&mut self);
    fn copy_vec4(&mut self, from: Vec4) -> Vec4;
}

/// `CL2PenetrationDetector::Ctor` (0x5235b0, thiscall, five stack arguments) as the detector's `Vf04` reads it: the
/// owner `a` at +4, the vectors `b` and `c` at +0x10 and +0x20 and the word `e` at +0x6e4. The vtable, the seeded
/// rays at +0x30, the float `d` at +0x6e0 and the zero at +0x6e8 are read by nothing.
pub fn l2_penetration_ctor(host: &mut impl PenetrationHost, owner: u32, b: Vec4, c: Vec4, e: u32) -> L2Pen {
    host.ray_seeds();
    let lo = host.copy_vec4(b).xyz();
    let hi = host.copy_vec4(c).xyz();
    L2Pen { owner, lo, hi, word: e }
}

/// The caller's side of the grid build: `CBrakeWallManager::QueryWall` (0x4e4140, thiscall; the two corners of the walls,
/// returned when it answers nonzero), `operator new(0x14)` (0x70bec2), and `CCellGrid::CCellGrid` (0x4e0550, thiscall
/// on the new object, four float arguments; returns the object).
pub trait GridBuildHost {
    fn query_wall(&mut self, mem: &mut Mem, wall: u32) -> Option<[Xy; 2]>;
    fn alloc_grid(&mut self, mem: &mut Mem) -> u32;
    fn construct_grid(&mut self, mem: &mut Mem, object: u32, min: Xy, width: f32, height: f32) -> u32;
}

/// `E45_MD60` (0x523d60, cdecl, no arguments): builds the cell grid from the walls' bounds when the grid global is clear
/// (the default bounds when QueryWall answers 0), and stores the grid. A failed allocation stores 0. A set grid returns
/// at once.
pub fn build_cell_grid(mem: &mut Mem, host: &mut impl GridBuildHost) {
    if layout::cell_grid(mem) != 0 {
        return;
    }
    let walls = host.query_wall(mem, layout::wall_manager());
    let (min, width, height) = detect::grid_bounds(walls);
    let object = host.alloc_grid(mem);
    let grid = if object == 0 { 0 } else { host.construct_grid(mem, object, min, width, height) };
    layout::set_cell_grid(mem, grid);
}
