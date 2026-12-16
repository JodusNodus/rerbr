//! The stage's collision data a step reads, held read only off the image (see `crate::store::defs` for the
//! block store): the `.col` image whole (its in-image pointers stay valid at their image addresses), the
//! collision-grid bank's populated grids from id 10, the collision meshes' face rows and shape records, NGP's
//! three copies of the collision system, the brake wall's root node, and the material manager's entries; and the
//! car's grids' arrays (below id 10: their face rows, shape records and sample arrays; their inline spans are the
//! collision state's typed home, `CollisionTyped::car_grids`). Constant after the boot's stage load. The one
//! mutable part of a held grid — its two hit bytes (`+0x688`), which the event builder takes and the edge tests
//! leave — is not held here: it is typed state beside the car grids' hit bytes (`CollisionTyped::bank_hits`), so a
//! `Typed` snapshot clones it by value like every other held word. (A mesh object's own list at `+0x1014`, which
//! the original's queries collect into, is a value in the port: the walk returns its leaves.)
//!
//! The boot builds the stage's blocks as values where the stage load makes them and holds them in its store
//! (`store::boot_store::BootStore::hold`, which its memory reads them from): the `.col` image relocated
//! (`stage::layout::load_col`), the meshes' rows, shapes and grids (`load_collision_meshes`, a dynamic placement's
//! grid through `NotifyHost::store_grid`), the wall's root node (`set_wall`), the system copies
//! (`collision_copies`); NGP's stage init builds the material manager's entries (`stage_init`). The car's grids'
//! arrays are captured from the image after the car load ([`capture_car_arrays`]) until the car's grids are built
//! as values too.

use crate::collision::layout::col_grid_at;
use crate::mem::Mem;
use crate::store::defs::Blocks;

/// The car's grid ids (1 to 9; the stage's start at 10).
const CAR_IDS: std::ops::Range<u32> = 1..10;
/// A grid's sample-data array: two bytes per sample index (a byte).
const SAMPLE_DATA_SIZE: u32 = 512;
/// A shape record's size: a sphere's, or a box's (its three axis rows included).
const SHAPE_SPHERE: u32 = 0x20;
const SHAPE_BOX: u32 = 0x50;

/// The car's grids' arrays, as the car load leaves them, added to `blocks`.
pub fn capture_car_arrays(blocks: &mut Blocks, mem: &Mem) {
    for grid in CAR_IDS.map(col_grid_at) {
        if mem.u8(grid + 0x68d) == 0 && mem.u32(grid + 0x680) == 0 {
            continue;
        }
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
        // The sample tables are square: the first `width` by `width`, the second `height` by `height`
        // (`cells::sample_index`).
        let (width, height) = (u32::from(mem.u16(grid + 0x404)), u32::from(mem.u16(grid + 0x406)));
        for (at, side) in [(mem.u32(grid + 0x408), width), (mem.u32(grid + 0x40c), height)] {
            if at != 0 && side != 0 {
                blocks.add(mem, at, side * side, "grid sample table");
            }
        }
    }
}
