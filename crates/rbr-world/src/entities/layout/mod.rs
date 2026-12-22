//! The entity table's load side: the table lifted from the boot's blocks, its kinds, the held solids
//! and the car's slot arithmetic.

pub mod car_slots;
pub mod const_words;
pub mod kind;
pub mod solid;
pub mod solid_words;
pub mod table;

pub use kind::{kind_of, Body, Kind, World, ENTITY_DEF_VTABLE};
pub use solid::{HeldSolid, Hinged, Mounted, OwnTable, Solid, WheelState, HINGED_OWN, MOUNTED_OWN, WHEEL_OWN};
pub use table::{BootEntity, Entities, EntityId, EntitySeed, Exclusion, HeldDummy, HeldMesh, HeldWall, HeldWorld};
