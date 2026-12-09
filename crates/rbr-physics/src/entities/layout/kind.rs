//! An entity's kind: which class sits at an entity's address, from its vtable word. The dispatch on it
//! (`rbr-step`'s `entities::dispatch`) replaces reading a virtual slot's target and calling it by address.

use crate::mem::Mem;

const CAR_VTABLE: u32 = 0x0073_8B44;
const SOLID_VTABLE: u32 = 0x0073_FC54;
const CAR_BODY_VTABLE: u32 = 0x0073_8E9C;
const HINGED_VTABLE: u32 = 0x0073_D23C;
const MOUNTED_VTABLE: u32 = 0x0073_E62C;
const WHEEL_VTABLE: u32 = 0x0074_288C;
const GROUND_VTABLE: u32 = 0x0073_CF1C;
/// `E34WallVf`, a brake wall.
const WALL_VTABLE: u32 = 0x0073_7E04;
const DUMMY_VTABLE: u32 = 0x0074_F64C;
/// `CCollisionSolver` (its slot 1 appends an event).
const SOLVER_VTABLE: u32 = 0x0073_9978;
/// `CCollisionMeshOpen` and `CCollisionMeshWater`: the two hold the same functions in every slot dispatched so far
/// (0x80, 0x10c, 0x110, 0x114, 0x118).
const OPEN_MESH_VTABLE: u32 = 0x0073_95E4;
const WATER_MESH_VTABLE: u32 = 0x0073_974C;

/// A rigid body: the car, a prop solid, the car body, a hinged or a mounted body, a wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Car,
    Solid,
    CarBody,
    Hinged,
    Mounted,
    Wheel,
}

/// An entity of the world that is no rigid body: the ground, a brake wall, a dummy object, a collision mesh (open
/// or water).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum World {
    Ground,
    Wall,
    Dummy,
    Mesh,
    Solver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body(Body),
    World(World),
}

/// The kind of the entity at `entity`. A vtable that is none of these panics with its address: a class the dispatch
/// does not know must not get another class's answer.
pub fn kind_of(mem: &Mem, entity: u32) -> Kind {
    match mem.u32(entity) {
        CAR_VTABLE => Kind::Body(Body::Car),
        SOLID_VTABLE => Kind::Body(Body::Solid),
        CAR_BODY_VTABLE => Kind::Body(Body::CarBody),
        HINGED_VTABLE => Kind::Body(Body::Hinged),
        MOUNTED_VTABLE => Kind::Body(Body::Mounted),
        WHEEL_VTABLE => Kind::Body(Body::Wheel),
        GROUND_VTABLE => Kind::World(World::Ground),
        WALL_VTABLE => Kind::World(World::Wall),
        DUMMY_VTABLE => Kind::World(World::Dummy),
        OPEN_MESH_VTABLE | WATER_MESH_VTABLE => Kind::World(World::Mesh),
        SOLVER_VTABLE => Kind::World(World::Solver),
        vtable => panic!("unknown entity vtable {vtable:#x} for entity {entity:#x}"),
    }
}
