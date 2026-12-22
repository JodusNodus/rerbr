//! The entity lists' words as a step reads them (`EntityListStore`), and the list push every store
//! takes (`push_item`): the four state lists' heads and every linked entity's links and child lists.
//! `Mem` implements it on the image; the held views route held words to the entity table
//! ([`crate::entities::layout::Entities`]) and the rest to the image.

use crate::mem::Mem;
use crate::store::Raw;

/// The list words a step reads and writes: the state lists' heads and every linked entity's links and child lists.
/// `Mem` implements it on the image (the boot and the per-call path); the held views route held words to
/// [`crate::entities::layout::Entities`] and the rest to the image, so one sequence function runs on both.
pub trait EntityListStore: Raw {
    /// The list word at `at` as a step leaves it: the held lists' where it is one of theirs, else the image's.
    fn list_word(&self, at: u32) -> u32;
    /// Stores the list word at `at`: into the held lists where it is one of theirs, else into the image.
    fn set_list_word(&mut self, at: u32, value: u32);
}

impl EntityListStore for Mem {
    #[inline]
    fn list_word(&self, at: u32) -> u32 {
        self.u32(at)
    }
    #[inline]
    fn set_list_word(&mut self, at: u32, value: u32) {
        self.set_u32(at, value)
    }
}

pub fn push_item(store: &mut impl EntityListStore, list: u32, item: u32) {
    let tail = store.list_word(list + 4);
    store.set_list_word(item + 0x14, tail);
    store.set_list_word(item + 0x10, 0);
    if tail != 0 {
        store.set_list_word(tail + 0x10, item);
    } else {
        store.set_list_word(list, item);
    }
    store.set_list_word(list + 4, item);
    store.set_list_word(item + 0x18, list);
    store.set_list_word(list + 8, store.list_word(list + 8).wrapping_add(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::layout::Entities;
    use crate::exe_view::PHYSICS_GLOBAL;

    const LIST_OFFSETS: [u32; 4] = [0x450, 0x460, 0x470, 0x480];
    const LINK_OFFSETS: [u32; 3] = [0x10, 0x14, 0x18];

    /// A lifted state with two bodies and one wall, as the boot leaves them.
    fn lifted_two_bodies() -> (Mem, u32, u32, u32, u32) {
        let (physics_at, state, a, b, w) = (0x30000, 0x31000, 0x20000, 0x21000, 0x22000);
        let mut mem = Mem::new();
        mem.map(PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(PHYSICS_GLOBAL, physics_at);
        mem.map(physics_at, &[0; 0x24]);
        mem.set_u32(physics_at + 0x20, state);
        mem.map(state, &[0; 0x490]);
        for at in [a, b, w] {
            mem.map(at, &[0; 0x3d0]);
            // Every test entity is a solid, so the table holds it.
            mem.set_u32(at, crate::entities::layout::kind::SOLID_VTABLE);
        }
        let bodies = state + LIST_OFFSETS[0];
        push_item(&mut mem, bodies, a);
        push_item(&mut mem, bodies, b);
        push_item(&mut mem, state + LIST_OFFSETS[2], w);
        (mem, state, a, b, w)
    }

    #[test]
    fn lift_holds_the_image_words() {
        let (mem, state, a, b, _w) = lifted_two_bodies();
        let heads = [mem.u32(state + LIST_OFFSETS[0]), mem.u32(a + 0x10), mem.u32(b + 0x10)];
        let lists = Entities::lift(&mem, 0, &[]);
        assert_eq!(lists.bodies_head(state), Some(a));
        assert_eq!(lists.node_next(a), Some(b));
        assert_eq!(lists.node_next(b), Some(0));
        assert_eq!(lists.second_head(state), Some(0));
        assert_eq!(lists.read(state + LIST_OFFSETS[0]), Some(heads[0]));
        assert_eq!(lists.read(a + 0x10), Some(heads[1]));
        assert_eq!(lists.read(b + 0x10), Some(heads[2]));
    }

    #[test]
    fn held_writes_change_the_held_words_only() {
        let (mem, state, a, b, _) = lifted_two_bodies();
        let image = mem.u32(state + LIST_OFFSETS[0]);
        let lists = Entities::lift(&mem, 0, &[]);
        assert!(lists.write(state + LIST_OFFSETS[0], b));
        assert!(lists.write(a + LINK_OFFSETS[0], 0));
        assert!(!lists.write(0x12345, 1));
        assert_eq!(lists.read(state + LIST_OFFSETS[0]), Some(b));
        assert_eq!(lists.read(a + LINK_OFFSETS[0]), Some(0));
        assert_eq!(mem.u32(state + LIST_OFFSETS[0]), image);
    }

    #[test]
    fn owned_names_every_held_word() {
        let (mem, state, a, b, w) = lifted_two_bodies();
        let lists = Entities::lift(&mem, 0, &[]);
        let owned = lists.owned();
        // Four state lists (head, tail, count each) and three entities (links and children each, plus a solid's words).
        assert!(owned.len() >= 4 + 3 * 2);
        for (range, _) in &owned {
            assert!(
                range.start == state + LIST_OFFSETS[0]
                    || range.start == state + LIST_OFFSETS[1]
                    || range.start == state + LIST_OFFSETS[2]
                    || range.start == state + LIST_OFFSETS[3]
                    || range.start == a + 0x10
                    || range.start == b + 0x10
                    || range.start == w + 0x10
                    || range.start == a + 0x48
                    || range.start == b + 0x48
                    || range.start == w + 0x48
                    // The held relations: every entry's parent (+0x44) and hinged/mounted owners (+0x3d0), and the
                    // car's body slots (car+0x470..).
                    || range.start == a + 0x44
                    || range.start == b + 0x44
                    || range.start == w + 0x44
                    || range.start == a + 0x3d0
                    || range.start == b + 0x3d0
                    || range.start == w + 0x3d0
                    || (0x470..0x470 + 4 * 12).contains(&range.start)
                    || (a..a + 0x3d0).contains(&range.start)
                    || (b..b + 0x3d0).contains(&range.start)
                    || (w..w + 0x3d0).contains(&range.start)
            );
        }
    }
}
