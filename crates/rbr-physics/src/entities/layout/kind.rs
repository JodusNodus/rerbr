//! The entity kind: which class an entity address holds, from its vtable word. The pilot's
//! dispatch (`rbr-step`'s `entities::dispatch`) matches on this instead of reading a virtual slot's
//! target and calling it by address. Only classes that receive the pilot's slots (0x80, 0x110, 0x118,
//! 0x10c; `data/entity-dispatch.md` section 2a) are listed; detectors, the solver, damage, scratch and
//! state classes are not. An unknown vtable panics: a class the pilot missed must be loud, never a
//! silent fallback.

use crate::mem::Mem;

/// `CCar`'s vtable (slot 0x80 `CSolid::E43Vf80`, 0x110/0x118 `CBody::Vf110/Vf118`, 0x114 `CBody::Vf114`).
pub const CCAR_VTABLE: u32 = 0x0073_8B44;
/// `CSolid`'s vtable (slot 0x80 `CSolid::E43Vf80`, 0x110/0x118 `CBody::Vf110/Vf118`, 0x114 `CBody::Vf114`).
pub const CSOLID_VTABLE: u32 = 0x0073_FC54;
/// `CCarBody`'s vtable (slot 0x80 `CCarBody::Vf80x`, 0x10c `CBody::Vf10C`).
pub const CCARBODY_VTABLE: u32 = 0x0073_8E9C;
/// `CHingedRigidBody`'s vtable (slot 0x80 `CSolid::E43Vf80`, 0x110/0x118 `CBody::Vf110/Vf118`).
pub const CHINGED_VTABLE: u32 = 0x0073_D23C;
/// `CMountedRigidBody`'s vtable (slot 0x80 `CSolid::E43Vf80`, 0x110/0x118 `CBody::Vf110/Vf118`).
pub const CMOUNTED_VTABLE: u32 = 0x0073_E62C;
/// `CWheel`'s vtable (slot 0x10c `CBody::Vf10C`).
pub const CWHEEL_VTABLE: u32 = 0x0074_288C;
/// `CGround`'s vtable (slot 0x80 `CEntity::E43Vf80`, 0x110/0x114 `CGround::Vf110/Vf114`, 0x118 `CEntity::Vf118`).
pub const CGROUND_VTABLE: u32 = 0x0073_CF1C;
/// `E34WallVf`'s vtable (slot 0x110 `CBrakeWall::Vf110`).
pub const WALL_VTABLE: u32 = 0x0073_7E04;
/// `CDummyObject`'s vtable (slot 0x110 `CDummyObject::Vf110`, 0x118 `CEntity::Vf118`).
pub const DUMMY_VTABLE: u32 = 0x0074_F64C;
/// `CCollisionMeshWater`'s vtable (slot 0x80 `CEntity::E43Vf80`, 0x110 `CCollisionMeshOpen::IsActive`, 0x118
/// `CEntity::Vf118`): the stage's water meshes, which the school's lessons 4 and 16 meet in the collect (the
/// five drives never do). Open meshes (`CCollisionMeshOpen`, 0x7395e4, same slots) are not added: nothing has
/// been seen receiving a pilot slot through them.
pub const WATER_VTABLE: u32 = 0x0073_974C;

/// A rigid body of the car's world: the car, a prop solid, the car body, a hinged or mounted body, a wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Car,
    Solid,
    CarBody,
    Hinged,
    Mounted,
    Wheel,
}

/// The world's entities: the ground, a brake wall, a dummy object, a water mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum World {
    Ground,
    Wall,
    Dummy,
    Water,
}

/// The kind of an entity address, from its vtable word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body(Body),
    World(World),
}

/// The kind of the entity at `entity`, from its vtable word. Panics on an unknown vtable: a class the
/// pilot missed must be loud, never a silent fallback.
pub fn kind_of(mem: &Mem, entity: u32) -> Kind {
    match mem.u32(entity) {
        CCAR_VTABLE => Kind::Body(Body::Car),
        CSOLID_VTABLE => Kind::Body(Body::Solid),
        CCARBODY_VTABLE => Kind::Body(Body::CarBody),
        CHINGED_VTABLE => Kind::Body(Body::Hinged),
        CMOUNTED_VTABLE => Kind::Body(Body::Mounted),
        CWHEEL_VTABLE => Kind::Body(Body::Wheel),
        CGROUND_VTABLE => Kind::World(World::Ground),
        WALL_VTABLE => Kind::World(World::Wall),
        DUMMY_VTABLE => Kind::World(World::Dummy),
        WATER_VTABLE => Kind::World(World::Water),
        vtable => panic!("unknown entity vtable {vtable:#x} for entity {entity:#x}"),
    }
}
