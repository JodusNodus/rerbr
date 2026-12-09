//! The entities' small slots: the `CEntity` hooks and flags, `CDummyObject`'s box and span test, the exclusion set
//! and `CCar::Clear480`.

use crate::entities::exclusion::{Excluder, Members};
use crate::mem::Mem;

/// A hook that answers 0 (`CEntity` 0x519ac0: `xor eax, eax; ret`).
pub fn zero_hook() -> u32 {
    0
}

/// The entity's box overlap test (slot 51 at +0xcc, named by use: the detectors' overlap test, see
/// `physics_core::layout::detector_hosts`): `CEntity::VfCC` (0x519e90, ret 8) answers 1 whatever its two arguments are.
pub fn overlaps_box() -> u32 {
    1
}

/// The entity's penetration response (slot 52 at +0xd0, named by use: the detectors' response call):
/// `CEntity::VfD0` (0x519ea0, ret 12) answers 0 whatever its three arguments are.
pub fn penetration_response() -> u32 {
    0
}

/// The exclusion set (`+0x2c`, `[count, members...]`) and the parent (`+0x44`) of a CEntity (`ExclusionTest`).
pub(super) const EXCL_SET: u32 = 0x2c;
pub(super) const PARENT: u32 = 0x44;

/// The parent of the entity at `at` as an address: the held parent id's address while `entities` holds it, else the
/// image's.
pub fn parent_address(entities: &crate::entities::layout::Entities, mem: &Mem, at: u32) -> u32 {
    entities
        .id(at)
        .map_or_else(|| mem.u32(at + PARENT), |id| entities.parent(id).map_or(0, |pid| entities.address(pid)))
}

/// The entity at `at` as the exclusion test sees it, with its parent already resolved (the held parent id's address
/// while held, else the image's).
pub fn load_excluder(mem: &Mem, at: u32, parent: u32) -> Excluder<SetInMem<'_>> {
    let set = mem.u32(at + EXCL_SET);
    let members = (set != 0).then(|| SetInMem { mem, set, count: mem.u32(set) });
    Excluder { handle: at, parent, members }
}

/// An exclusion set read where it is (`[count, members...]` at `set`) instead of copied: the step tests dozens.
pub struct SetInMem<'a> {
    mem: &'a Mem,
    set: u32,
    count: u32,
}

impl Members for SetInMem<'_> {
    fn count(&self) -> u32 {
        self.count
    }

    fn holds(&self, entity: u32) -> bool {
        (1..=self.count).any(|i| self.mem.u32(self.set + 4 * i) == entity)
    }
}
