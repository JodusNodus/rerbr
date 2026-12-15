//! The stage's collision data a step reads, held read only off the image (see `crate::store::defs` for the
//! block store): the `.col` image whole (its in-image pointers stay valid at their image addresses), the
//! collision-grid bank's populated grids from id 10 (ids 1-9 are the car's, whose grids a step writes and
//! whose hit bytes are already typed), each such grid's face rows and shape record and sample arrays, and
//! the material manager's entries. Constant after the boot's stage load. The one mutable part of a
//! captured grid — its two hit bytes (`+0x688`), which the event builder takes and the edge tests leave —
//! is not held here: it is typed state beside the car grids' hit bytes (`CollisionTyped::bank_hits`), so a
//! `Typed` snapshot clones it by value like every other held word. (A mesh object's own list at `+0x1014`
//! is scratch a query collects into; no step path writes one on a held object — the view's write guard
//! refuses it.)
//!
//! A boot captures them where the stage load finishes ([`capture_geometry`]) and NGP's stage init finishes the
//! material manager ([`capture_materials`]); [`lift`] reads both from the image, for `Typed::lift`. A boot that builds the stage from
//! its files without an image can build the same blocks from the `.col` file with its own relocation
//! instead, replacing the lift's `.col` capture.

use crate::collision::layout::{col_grid_at, material_manager};
use crate::mem::Mem;
use crate::physics_core::layout::material;
use crate::store::defs::Blocks;

/// The first bank id the capture takes (1-9 are the car's grids).
const FIRST_CAPTURED_ID: u32 = 10;
/// The collision ids the bank holds (the alloc scan's limit).
const ID_LIMIT: u32 = 0x2000;
/// A grid's size in the bank.
const GRID_SIZE: u32 = 0x6b0;
/// A grid's sample-data array: two bytes per sample index (a byte).
const SAMPLE_DATA_SIZE: u32 = 512;
/// A shape record's size: a sphere's, or a box's (its three axis rows included).
const SHAPE_SPHERE: u32 = 0x20;
const SHAPE_BOX: u32 = 0x50;

/// Captures the stage's collision data from the post-load image into read-only blocks. `col` is the
/// `.col` image's address and file size from the typed [`Stage`](super::typed::Stage), recorded once
/// at the load (the image keeps the base but no length); a stage lifted from the image alone holds
/// none and captures no `.col` block.
pub fn lift(mem: &Mem, col: Option<(u32, u32)>) -> Blocks {
    let mut blocks = capture_geometry(mem, col);
    capture_materials(&mut blocks, mem);
    blocks
}

/// The material manager's entries, which the collision queries read a tag's entry from. NGP's stage init is their
/// last writer (it sets the surfaces' values), so the boot captures them after it.
pub fn capture_materials(blocks: &mut Blocks, mem: &Mem) {
    blocks.add(mem, material_manager(mem), 0xc + material::TAGS * material::SIZE, "material manager");
}

/// The `.col` image and the bank's grids with their arrays, as the stage load (`.col` and `.trk` writers) leaves them.
pub fn capture_geometry(mem: &Mem, col: Option<(u32, u32)>) -> Blocks {
    let mut blocks = Blocks::default();
    if let Some((at, len)) = col {
        blocks.add(mem, at, len, "stage .col image");
    }
    for id in FIRST_CAPTURED_ID..ID_LIMIT {
        let grid = col_grid_at(id);
        if mem.u8(grid + 0x68d) == 0 && mem.u32(grid + 0x680) == 0 {
            continue;
        }
        blocks.add(mem, grid, GRID_SIZE, "collision grid");
        let faces = mem.u32(grid + 0x410);
        if faces != 0 {
            blocks.add(mem, faces, u32::from(mem.u8(grid + 0x68b)) * 7, "grid faces");
        }
        let shape = mem.u32(grid + 0x680);
        if shape != 0 {
            let size = if mem.u8(grid + 0x68a) & 4 != 0 { SHAPE_SPHERE } else { SHAPE_BOX };
            blocks.add(mem, shape, size, "grid shape");
        }
        let sample_data = mem.u32(grid + 0x400);
        if sample_data != 0 {
            blocks.add(mem, sample_data, SAMPLE_DATA_SIZE, "grid sample data");
        }
        let (width, height) = (u32::from(mem.u16(grid + 0x404)), u32::from(mem.u16(grid + 0x406)));
        if width != 0 && height != 0 {
            for at in [mem.u32(grid + 0x408), mem.u32(grid + 0x40c)] {
                if at != 0 {
                    blocks.add(mem, at, width * height, "grid sample table");
                }
            }
        }
    }
    blocks
}
