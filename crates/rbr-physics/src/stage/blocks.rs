//! The stage's collision data a step reads, held read only off the image (see `crate::store::defs` for the
//! block store): the `.col` image whole (its in-image pointers stay valid at their image addresses), the
//! collision-grid bank's populated grids from id 10 (ids 1-9 are the car's, whose grids a step writes and
//! whose hit bytes are already typed), each such grid's face rows and shape record and sample arrays, and
//! the material manager's entries. Constant after the boot's stage load; the mutable parts are a grid's
//! two hit bytes (`+0x688`), which the event builder takes and the edge tests leave (their typed home is
//! here, per grid, [`StageBlocks::grid_hits`]). (A mesh object's own list at `+0x1014` is scratch a query
//! collects into; no step path writes one on a held object — the view's write guard refuses it.)
//!
//! [`StageBlocks::lift`] reads the image once, at `Typed::lift`/`Typed::from_boot`. A boot that builds the
//! stage from its files without an image can build the same blocks from the `.col` file with its own
//! relocation instead, replacing the lift's `.col` capture.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Mutex;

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

/// The stage's held collision blocks and the bank grids' mutable hit bytes.
#[derive(Debug)]
pub struct StageBlocks {
    blocks: Blocks,
    grid_hits: Mutex<HashMap<u32, [u8; 2]>>,
}

impl PartialEq for StageBlocks {
    fn eq(&self, other: &Self) -> bool {
        self.blocks == other.blocks
            && *self.grid_hits.lock().expect("the grid hits lock")
                == *other.grid_hits.lock().expect("the grid hits lock")
    }
}

impl StageBlocks {
    /// Captures the stage's collision data from the post-load image. `col` is the `.col` image's address
    /// and file size where the boot that placed it knows them (the boot-construction lift, which has no
    /// placement to name, passes `None` and holds no `.col` block).
    pub fn lift(mem: &Mem, col: Option<(u32, u32)>) -> Self {
        let mut blocks = Blocks::default();
        if let Some((at, len)) = col {
            blocks.add(mem, at, len, "stage .col image");
        }
        // The material manager's entries, which the collision queries read a tag's entry from.
        let manager = material_manager(mem);
        blocks.add(mem, manager, 0xc + material::TAGS * material::SIZE, "material manager");
        let mut grid_hits = HashMap::new();
        for id in FIRST_CAPTURED_ID..ID_LIMIT {
            let grid = col_grid_at(id);
            if mem.u8(grid + 0x68d) == 0 && mem.u32(grid + 0x680) == 0 {
                continue;
            }
            blocks.add(mem, grid, GRID_SIZE, "collision grid");
            grid_hits.insert(grid, [mem.u8(grid + 0x688), mem.u8(grid + 0x689)]);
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
        StageBlocks { blocks, grid_hits: Mutex::new(grid_hits) }
    }

    /// The held blocks.
    pub fn blocks(&self) -> &Blocks {
        &self.blocks
    }

    /// A captured grid's hit bytes, where the grid is captured.
    pub fn grid_hits(&self, grid: u32) -> Option<[u8; 2]> {
        self.grid_hits.lock().expect("the grid hits lock").get(&grid).copied()
    }

    /// Sets a captured grid's hit bytes; false where the grid is not captured.
    pub fn set_grid_hits(&self, grid: u32, hits: [u8; 2]) -> bool {
        self.grid_hits.lock().expect("the grid hits lock").get_mut(&grid).is_some_and(|held| {
            *held = hits;
            true
        })
    }

    /// The byte ranges the blocks stand for, named (also [`StageBlocks::owned`]).
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        self.blocks.watched().collect()
    }

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        self.retired()
    }

    /// The byte ranges a step must not write: the blocks'.
    pub fn watched(&self) -> Vec<(Range<u32>, String)> {
        self.retired()
    }
}
