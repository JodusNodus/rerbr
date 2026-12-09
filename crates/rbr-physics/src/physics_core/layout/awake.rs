//! The already-stepped awake solids for the picture's scenery, detached parts
//! and doors: the bodies of `CPhysics::CState`'s +0x450 list, in list order.

use crate::mem::Mem;

use super::globals::{entity_list, physics_global, state_of};
use super::lists::{item_next, list_head};
use crate::rigid_body::layout::{Body, PARENT};

/// The list's count word (+8).
const LIST_COUNT: u32 = 8;

/// The interactive objects' handles run from here to the animation's object
/// count (`interactive_handle_end`, from the stage's objects).
pub const INTERACTIVE_HANDLE_BASE: u32 = 0x9c40;

/// An awake body with whether its parent is cleared.
#[derive(Clone, Debug, PartialEq)]
pub struct AwakeBody {
    pub body: Body,
    pub parent_cleared: bool,
}

/// The already-stepped awake solids: `CSolid::Vf28` sends the same key,
/// position (+0x140) and orientation (+0x100) in `CSigSolidGeneralState`.
pub fn awake_bodies(mem: &Mem) -> Vec<AwakeBody> {
    let physics = physics_global(mem);
    if physics == 0 {
        return Vec::new();
    }
    let state = state_of(mem, physics);
    if state == 0 {
        return Vec::new();
    }
    let list = entity_list(state, false, true, false);
    let mut node = list_head(mem, list);
    let count = mem.u32(list + LIST_COUNT).min(100_000);
    let mut out = Vec::new();
    for _ in 0..count {
        if node == 0 {
            break;
        }
        let body = Body::load(mem, node);
        out.push(AwakeBody { body, parent_cleared: mem.u32(node + PARENT) == 0 });
        node = item_next(mem, node);
    }
    out
}
