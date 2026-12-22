//! The stage's reads on the image: the collision-system selection, and `Mem`'s [`StageStore`].

use crate::mem::Mem;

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
            None => mem.u32(super::COLLISION_SYSTEM),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ngp::layout::runtime::Runtime;

    #[test]
    fn boot_queries_use_the_same_copy_without_instruction_bytes() {
        let mut mem = Mem::new();
        mem.set_ngp_runtime(Runtime::new([0x1000, 0x2000, 0x3000], 1));
        for query in [
            CollisionQuery::EntityCollision,
            CollisionQuery::GroundProbe,
            CollisionQuery::CarProbe,
            CollisionQuery::BodyProbe,
            CollisionQuery::WheelProbe,
        ] {
            assert_eq!(query.system(&mem), 0x1000);
        }
        assert!(mem.try_read(0x53d5e0, 4).is_none());
    }
}
