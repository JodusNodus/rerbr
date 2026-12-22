//! The mounted body's pose update (`CMountedRigidBody::E45_M1980`, 0x521980, `src/rbr/RBR_E45_MountedA.cpp`): the
//! base's dirty call and flag from the enable state, the owner's pose composition on the car's block, the two vector
//! copies from the car's pose, and 16 bytes of the body's own vector copied to +0x2a0. The calls are the caller's
//! (`PoseHost`).

use crate::math::vec::Vec4;
use crate::mem::Mem;

pub use crate::physics_core::pose::pose_update;

/// The calls the pose update makes into code outside this port, in the original's order. Each gets the address of the
/// object it works on.
pub trait PoseHost<S = Mem> {
    /// `NTweak::CBase::SetDirty` (0x52f450) on the base at `base`.
    fn set_dirty(&mut self, mem: &mut S, base: u32);
    /// `CCar::BodyCompose(a, b)` (0x4e6a30) on the owner `owner`.
    fn body_compose(&mut self, mem: &mut S, owner: u32, a: Vec4, b: u32);
    /// `E01Vec4::CopyFrom(src)` (0x43c5b0) on the vector at `to`.
    fn copy_from(&mut self, mem: &mut S, to: u32, src: u32);
}

#[cfg(test)]
mod tests {
    use super::super::CoreView;
    use super::*;
    use crate::entities::layout::Entities;
    use crate::entities::layout::EntityId;

    /// A host whose calls write nothing (the caller's code does that).
    struct Silent;

    impl PoseHost<CoreView<'_>> for Silent {
        fn set_dirty(&mut self, _: &mut CoreView, _: u32) {}

        fn body_compose(&mut self, _: &mut CoreView, _: u32, _: Vec4, _: u32) {}

        fn copy_from(&mut self, _: &mut CoreView, _: u32, _: u32) {}
    }

    const DIRTY_AT: u32 = 0x1dc;
    const SOURCE_AT: u32 = 0x100;
    const TARGET_AT: u32 = 0x2a0;
    const BODY: u32 = 0x1000;
    const CAR: u32 = 0x2000;
    const STATE: u32 = 0x3000;

    /// A mounted body on a car: the state word, the car's slot and the entity table with the body's id. The table
    /// holds every relation the port reads (the owner and parent are none, the car is the body's car).
    fn mounted(state: u32) -> (Mem, Entities, EntityId) {
        let mut mem = Mem::new();
        mem.map(crate::physics_core::layout::PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(crate::physics_core::layout::PHYSICS_GLOBAL, 0x4000);
        mem.map(0x4000, &[0; 0x24]);
        mem.set_u32(0x4000 + 0x20, STATE);
        mem.map(STATE, &[0; 0x490]);
        mem.map(BODY, &[0; 0x590]);
        mem.map(CAR, &[0; 0x1d60]);
        mem.set_u32(BODY, 0x0073_e62c);
        mem.set_u32(CAR, 0x0073_8b44);
        mem.set_u32(BODY + 0x580, STATE);
        mem.set_u32(STATE, state);
        mem.set_u32(CAR + 0x490, BODY);
        let entities = Entities::lift(&mem, CAR, &[]);
        let body = entities.id(BODY).expect("the mounted body is in the entity table");
        (mem, entities, body)
    }

    /// The held definitions of a mounted body whose `+0x34` definition is the null one (words 0).
    fn defs() -> crate::store::defs::Defs {
        crate::store::defs::Defs {
            world: rbr_world::store::defs::WorldDefs {
                mounted: vec![crate::store::defs::Held { at: 0, def: super::super::MountedDef::default() }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn dirty_flag_is_set_for_any_enabled_state() {
        for (state, dirty) in [(0, 0), (1, 1), (2, 1)] {
            let (mut mem, entities, body) = mounted(state);
            pose_update(
                &mut CoreView::new(&mut mem, None).with_defs(Some(&defs().world)).with_entities(Some(&entities)),
                &mut Silent,
                body,
            );
            assert_eq!(entities.word(&mem, BODY + DIRTY_AT), dirty, "state {state}");
        }
    }

    #[test]
    fn copies_the_last_vector_bits() {
        let (mut mem, entities, body) = mounted(0);
        // The source is a held word: write it through the table, as the step does.
        entities.write(BODY + SOURCE_AT, 0x3f80_0000);
        entities.write(BODY + SOURCE_AT + 12, 0x7fc0_0001);
        pose_update(
            &mut CoreView::new(&mut mem, None).with_defs(Some(&defs().world)).with_entities(Some(&entities)),
            &mut Silent,
            body,
        );
        assert_eq!(entities.word(&mem, BODY + TARGET_AT), 0x3f80_0000);
        assert_eq!(entities.word(&mem, BODY + TARGET_AT + 12), 0x7fc0_0001);
    }
}
