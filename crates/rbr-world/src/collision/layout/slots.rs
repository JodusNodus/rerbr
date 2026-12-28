//! The entity vtable slots (byte offsets in the vtable) the collision model calls through
//! `CollisionStore::vtable_slot`.

/// Slot 12 (0x30, `CEntity::Vf30`): the receiver of the entity's transforms, its own pointer in the entity tree.
pub const TRANSFORM_SLOT: u32 = 0x30;
/// Slot 0x138: the six-word query over an event's composed frames.
pub const DOT_PRODUCTS_SLOT: u32 = 0x138;
/// Slot 0x13c (`E47Solid::Vf79x`): the body's inverse mass.
pub const INVERSE_MASS_SLOT: u32 = 0x13c;
/// Slot 0x90 (`E47Solid::Vf36x`): the body's wake.
pub const WAKE_SLOT: u32 = 0x90;
