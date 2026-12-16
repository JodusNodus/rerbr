//! The bodies' boot-built member words a step reads and no typed home holds yet ([`crate::store::const_blocks`]), by
//! kind: the `+0x5c` member's vtable of a solid, a hinged and a mounted body (a dispatching read), a mounted body's state pointer
//! (`+0x580`), a car body's owner definition (`+0x34`) and its state's owner (`+0x110`, the state at `+0xd0`), and
//! the vtable of each solid's contact hook (`+0x3cc`, a car body and a wheel have none; the object an impulse's hook call dispatches on).

use std::ops::Range;

use super::{Body, Entities, Kind};
use crate::mem::Mem;

const SOLID_MEMBER: u32 = 0x5c;
const MOUNTED_STATE: u32 = 0x580;
const CONTACT_HOOK: u32 = 0x3cc;
const CAR_BODY_WORDS: [(u32, &str); 2] = [(0x34, "car body definition"), (0x110, "car body state's owner")];

/// The ranges of the table's bodies, their hooks as `mem` holds them.
pub fn const_ranges(mem: &Mem, entities: &Entities) -> Vec<(Range<u32>, &'static str)> {
    let word = |at: u32, name| (at..at + 4, name);
    entities
        .ids()
        .flat_map(|id| {
            let at = entities.address(id);
            let kind = entities.kind(id);
            let hook = match kind {
                Kind::Body(Body::Wheel | Body::CarBody) | Kind::World(_) => 0,
                Kind::Body(_) => mem.u32(at + CONTACT_HOOK),
            };
            let hook = (hook != 0).then(|| word(hook, "contact hook vtable"));
            let member = word(at + SOLID_MEMBER, "solid member vtable (+0x5c)");
            let words: Vec<_> = match kind {
                Kind::Body(Body::Solid | Body::Hinged) => vec![member],
                Kind::Body(Body::Mounted) => vec![member, word(at + MOUNTED_STATE, "mounted body state")],
                Kind::Body(Body::CarBody) => CAR_BODY_WORDS.iter().map(|&(off, name)| word(at + off, name)).collect(),
                _ => Vec::new(),
            };
            words.into_iter().chain(hook)
        })
        .collect()
}
