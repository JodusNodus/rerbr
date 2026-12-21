//! Resetting a body's grid: the state's flag is set, the owner's grid is cleared over the bounds, then the two bound
//! vectors are copied into the state. The order is the original's. Lane 3 of the two bounds is `RESIDUE`: the original
//! copies it from its frame, which the bounds' three-lane stores leave as it was (zero on the boot's stack).

use crate::math::vec::{Vec3, Vec4};

/// The grid's bound, m: lanes 0 to 2 of the two vectors are `+BOUND` (plus) and `-BOUND` (minus).
pub const BOUND: f32 = 999999.875;

/// The calls the reset makes, on values. The owner returns its grid; the clear gives the lanewise min and max of the
/// grid's transformed edges (`None` without a grid or edges: the bounds stay); a vector copy writes `value` at `dst`
/// and returns `dst`.
pub trait GridCalls {
    fn grid(&mut self, owner: u32) -> u32;
    fn clear_grid(&mut self, owner: u32, grid: u32) -> Option<[Vec4; 2]>;
    fn copy_from(&mut self, dst: u32, value: Vec4) -> u32;
}

/// The two vectors the grid is cleared over: `(plus, minus)`.
pub fn grid_bounds() -> (Vec3, Vec3) {
    (Vec3 { x: BOUND, y: BOUND, z: BOUND }, Vec3 { x: -BOUND, y: -BOUND, z: -BOUND })
}
