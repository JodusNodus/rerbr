//! The collision-system selection: which copy of the collision system a query reads (NGP's first
//! copy, which the boot's runtime holds, else 1.02's).

use crate::mem::Mem;

/// The exe's collision system object (`0x7c755c`): the system 1.02's queries read.
pub const COLLISION_SYSTEM: u32 = 0x007c_755c;

/// Readers of NGP's first collision-system copy (in the original, the operands NGP patches at 0x51bda4, 0x51c726,
/// 0x4e54e8, 0x529d5a and 0x53d5e0).
#[derive(Clone, Copy)]
pub enum CollisionQuery {
    EntityCollision,
    GroundProbe,
    CarProbe,
    BodyProbe,
    WheelProbe,
}

impl CollisionQuery {
    /// The collision system the query's reader uses: NGP's first copy, which the boot's runtime holds, else 1.02's.
    pub fn system(self, mem: &Mem) -> u32 {
        match mem.ngp_runtime() {
            Some(runtime) => runtime.collision_systems[0],
            None => mem.u32(COLLISION_SYSTEM),
        }
    }
}
