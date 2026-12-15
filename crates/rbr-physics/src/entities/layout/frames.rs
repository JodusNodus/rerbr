//! `CFrame`, `CEntityFrame` and `CEntityOldFrame`: the constructors and the frame hooks.

use crate::entities::frame::{self, Owner, Under};
use crate::mem::Mem;

const FRAME_PARENT: u32 = 0x04;
const FRAME_DEPTH: u32 = 0x08;

/// `CEntityFrame` and `CEntityOldFrame` (vtables 0x73cb64 and 0x73cb84): the base frame, then the owner at +0xc.
const ENTITY_FRAME_VTABLE: u32 = 0x73cb64;
const OLD_FRAME_VTABLE: u32 = 0x73cb84;
const OWNER: u32 = 0x0c;
/// The root identity object (`g_7cbb00`): the parent of a frame with no entity.
pub const ROOT_IDENTITY: u32 = 0x007cbb00;

/// The root identity object's address: exe data (the pointer word retires from the image after the boot).
pub fn identity_root() -> u32 {
    rbr_formats::exe_data::u32(ROOT_IDENTITY).expect("the identity-node pointer is exe data")
}

/// `CEntityFrame::CEntityFrame(owner, ent)` (0x5194b0), or the old frame's (0x519650, `old`), at `at`. With
/// an entity the frame hangs under `ent`'s frame, which the original asks for twice (base constructor and
/// body); with none, under the root identity object.
pub fn construct_entity_frame(mem: &mut Mem, at: u32, owner: u32, ent: u32, old: bool, calls: &mut impl Owner) {
    let under = if ent == 0 {
        Under::Root { identity: identity_root() }
    } else {
        let mut parent = || {
            if old {
                calls.old_frame_of(ent)
            } else {
                calls.frame_of(ent)
            }
        };
        parent();
        let frame = parent();
        Under::Frame { frame, frame_depth: crate::exe_view::node_depth(mem, frame) }
    };
    let base = frame::under_frame(&under);
    mem.set_u32(at, if old { OLD_FRAME_VTABLE } else { ENTITY_FRAME_VTABLE });
    mem.set_u32(at + FRAME_PARENT, base.parent);
    mem.set_u32(at + FRAME_DEPTH, base.depth);
    mem.set_u32(at + OWNER, owner);
}
