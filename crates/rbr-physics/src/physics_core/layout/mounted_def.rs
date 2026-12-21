//! The mounted body's definition (`CMountedRigidBody::CDef`) words a step reads, decoded at the boot's end
//! (`store::typed::Typed::finish_boot`): the definition is constant after the boot. The solid head is the solids'
//! (`rigid_body::layout::Def`).

use crate::math::vec::Vec4;
use crate::mem::Mem;

/// The row the mounted pose composes into the owner's frame (the vector tweak's value, `+0x210`) and the mount point
/// (`+0x220`).
const CAR_BLOCK: u32 = 0x210;
const MOUNT_POINT: u32 = 0x220;

/// The words of a mounted definition a step reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MountedDef {
    /// The vector the pose update composes by the owner (`+0x210`).
    pub car_block: Vec4,
    /// The mount point on the car (`+0x220`).
    pub mount_point: Vec4,
}

impl MountedDef {
    /// The definition at `def`, from the image.
    pub fn lift(mem: &Mem, def: u32) -> Self {
        MountedDef { car_block: Vec4::load(mem, def + CAR_BLOCK), mount_point: Vec4::load(mem, def + MOUNT_POINT) }
    }
}
