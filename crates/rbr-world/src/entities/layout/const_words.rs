//! The bodies' boot-built member words a step reads and no typed home holds yet ([`crate::store::const_blocks`]), by
//! kind: the `+0x5c` member's vtable of a solid, a hinged and a mounted body (a dispatching read), a mounted body's
//! a car body's owner definition (`+0x34`) and its state's owner (`+0x110`, the state at
//! `+0xd0`), and the vtable of each solid's contact hook (`+0x3cc`, a car body and a wheel have none; the object an
//! impulse's hook call dispatches on). They are decoded with the entity (`EntitySeed`), as values: the handover
//! inserts them into the constant blocks ([`super::Entities::const_words`]).

use super::{Body, Kind};
use crate::mem::Mem;

const SOLID_MEMBER: u32 = 0x5c;
/// A mounted body's state pointer (typed on its entity: [`super::Entities`]).
pub(super) const MOUNTED_STATE: u32 = 0x580;
const CONTACT_HOOK: u32 = 0x3cc;
const CAR_BODY_WORDS: [(u32, &str); 2] = [(0x34, "car body definition"), (0x110, "car body state's owner")];

/// The constant words of the entity of `kind` at `at` as `view` holds them (address, value, owner).
pub(super) fn member_words(view: &Mem, at: u32, kind: Kind) -> Vec<(u32, u32, &'static str)> {
    let word = |at: u32, name| (at, view.u32(at), name);
    let member = || word(at + SOLID_MEMBER, "solid member vtable (+0x5c)");
    let mut words = match kind {
        Kind::Body(Body::Solid | Body::Hinged | Body::Mounted) => vec![member()],
        Kind::Body(Body::CarBody) => CAR_BODY_WORDS.iter().map(|&(off, name)| word(at + off, name)).collect(),
        _ => Vec::new(),
    };
    let hook = match kind {
        Kind::Body(Body::Wheel | Body::CarBody) | Kind::World(_) => 0,
        Kind::Body(_) => view.u32(at + CONTACT_HOOK),
    };
    if hook != 0 {
        words.push(word(hook, "contact hook vtable"));
    }
    words
}

/// A frame's parent word (+0x04), depth word (+0x08) and owner word (+0x0c).
pub const FRAME_PARENT: u32 = 0x04;
pub const FRAME_DEPTH: u32 = 0x08;
pub const FRAME_OWNER: u32 = 0x0c;

/// The root identity object (`g_7cbb00`): the parent of a frame with no entity.
pub const ROOT_IDENTITY: u32 = 0x007cbb00;

/// The root identity object's address: exe data (the pointer word retires from the image after the boot).
pub fn identity_root() -> u32 {
    rbr_formats::exe_data::u32(ROOT_IDENTITY).expect("the identity-node pointer is exe data")
}
