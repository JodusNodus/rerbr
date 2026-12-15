//! The already-stepped awake solids for the picture's scenery, detached parts
//! and doors: the bodies of `CPhysics::CState`'s +0x450 list, in list order.

use crate::mem::Mem;

use super::globals::{entity_list, physics_global, state_of};
use super::lists::{item_next, list_head};
use crate::entities::layout::Entities;
use crate::rigid_body::layout::{Body, SolidView, PARENT};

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

/// [`awake_bodies`] on the held entity table: the +0x450 list's head and links and each body's words are the
/// entities' (retired from the image), the rest the image's (`mem`, unheld). `mem` is borrowed per body.
pub fn awake_bodies_held(
    mem: &mut Mem,
    entities: &Entities,
    car: Option<&crate::car_body::layout::CarOwn>,
) -> Vec<AwakeBody> {
    let physics = physics_global(mem);
    if physics == 0 {
        return Vec::new();
    }
    let state = state_of(mem, physics);
    if state == 0 {
        return Vec::new();
    }
    let Some(mut node) = entities.bodies_head(state) else { return Vec::new() };
    let mut out = Vec::new();
    while node != 0 && out.len() < 100_000 {
        let body = {
            let view = SolidView::new(mem, entities).with_car(car);
            Body::read(&view, node)
        };
        node = entities.node_next(node).unwrap_or(0);
        out.push(AwakeBody { parent_cleared: body.parent == 0, body });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics_core::layout::lists::push_item;
    use crate::physics_core::layout::PHYSICS_GLOBAL;

    /// Every body of the +0x450 list, in list order, through the entity link.
    #[test]
    fn walks_every_awake_body() {
        let (physics, state, a, b) = (0x30000, 0x31000, 0x20000, 0x21000);
        let mut mem = Mem::new();
        mem.map(PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(PHYSICS_GLOBAL, physics);
        mem.map(physics, &[0; 0x24]);
        mem.set_u32(physics + 0x20, state);
        mem.map(state, &[0; 0x490]);
        mem.map(a, &[0; 0x400]);
        mem.map(b, &[0; 0x400]);
        mem.set_u32(a + 4, 0x1234);
        let list = entity_list(state, false, true, false);
        push_item(&mut mem, list, a);
        push_item(&mut mem, list, b);
        assert_eq!(awake_bodies(&mem).len(), 2);
    }
}
