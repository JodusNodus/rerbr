//! The stage's reads on the image: the collision-system selection, and `Mem`'s [`StageStore`].

#[cfg(test)]
use crate::mem::Mem;

pub use rbr_world::collision::query::CollisionQuery;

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
