//! The exclusion set of an entity (a count and the members, allocated once). The exclusion test decides whether two
//! entities may meet, from the smaller of their sets; the allocation makes the set.

use super::layout::{EntityId, Exclusion};
use super::store::EntityStore;

/// An entity as the exclusion test sees it: its id, its parent id (None for none) and its held set (None until
/// the set is allocated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excluder<'a> {
    pub id: EntityId,
    pub parent: Option<EntityId>,
    pub members: Option<Exclusion<'a>>,
}

/// The one call the test makes on another entity: the parent's own exclusion test.
pub trait ParentTest {
    fn parent_test(&mut self, parent: EntityId, other: EntityId) -> u32;
}

/// The exclusion test: 0 when the parent's test is 0, when both are the same entity, or when
/// the smaller of the two sets holds the entity on the other side; else 1. A missing set gives 1.
pub fn exclusion_test(t: &mut impl ParentTest, this: &Excluder, other: &Excluder) -> u32 {
    if this.parent.is_some_and(|parent| t.parent_test(parent, other.id) == 0) {
        return 0;
    }
    let (Some(mine), Some(theirs)) = (this.members, other.members) else {
        return 1;
    };
    if this.id == other.id {
        return 0;
    }
    // The smaller set is searched for the entity on the other side; on a tie, other's set is searched for this.
    let found = if mine.count < theirs.count { mine.holds(other.id) } else { theirs.holds(this.id) };
    u32::from(!found)
}

/// Asks the game for `bytes` of memory.
pub trait Heap {
    fn allocate(&mut self, bytes: u32) -> u32;
}

/// The allocation: with no set yet, allocates `n` words for it and returns the array (the
/// caller stores it and the count 0); with a set already, returns `None` and allocates nothing.
pub fn alloc_exclusion(heap: &mut impl Heap, has_set: bool, n: u32) -> Option<u32> {
    (!has_set).then(|| heap.allocate(n * 4))
}

/// Allocates the entity's exclusion set at `at` from `heap` (the array's pointer, then its count 0).
/// Returns 1 when it allocated, 0 when the entity had a set.
pub fn alloc_exclusion_at<S: EntityStore>(store: &mut S, at: u32, n: u32, heap: &mut impl Heap) -> u32 {
    let has_set = store.exclusion_set(at) != 0;
    match alloc_exclusion(heap, has_set, n) {
        Some(array) => {
            store.store_exclusion_set(at, array);
            store.store_exclusion_count(array, 0);
            1
        }
        None => 0,
    }
}

/// Appends `member` to the entity's set at `at` (it does not check the array's size). Returns 1.
pub fn add_exclusion_at<S: EntityStore>(store: &mut S, at: u32, member: u32) -> u32 {
    let set = store.exclusion_set(at);
    let count = store.exclusion_count(set);
    store.store_exclusion_member(set, count, member);
    store.store_exclusion_count(set, count + 1);
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The parent's test with a fixed answer; panics if asked when no parent is set.
    struct Parent(u32);

    impl ParentTest for Parent {
        fn parent_test(&mut self, _parent: EntityId, _other: EntityId) -> u32 {
            self.0
        }
    }

    fn excl<'a>(
        id: u32,
        parent: Option<u32>,
        set: u32,
        count: u32,
        members: &'a [Cell<Option<EntityId>>],
    ) -> Excluder<'a> {
        Excluder { id: EntityId(id), parent: parent.map(EntityId), members: Some(Exclusion { set, count, members }) }
    }

    fn cells(ids: &[Option<u32>]) -> Vec<Cell<Option<EntityId>>> {
        ids.iter().map(|id| Cell::new(id.map(EntityId))).collect()
    }

    #[test]
    fn smaller_set_decides_both_ways() {
        // 10 is not in the other's (smaller) set, 40 is not in 10's: free.
        let (mine, theirs) = (cells(&[Some(20), Some(30)]), cells(&[Some(50)]));
        let (this, other) = (excl(10, None, 1, 2, &mine), excl(40, None, 2, 1, &theirs));
        assert_eq!(exclusion_test(&mut Parent(1), &this, &other), 1);
        // On a tie, other's set is searched for this entity: found, so excluded.
        let (mine, theirs) = (cells(&[Some(60)]), cells(&[Some(10)]));
        let (this, other) = (excl(10, None, 1, 1, &mine), excl(40, None, 2, 1, &theirs));
        assert_eq!(exclusion_test(&mut Parent(1), &this, &other), 0);
        // The smaller set is this one: other is searched in it.
        let (mine, theirs) = (cells(&[Some(40)]), cells(&[Some(11), Some(12)]));
        let (this, other) = (excl(10, None, 1, 1, &mine), excl(40, None, 2, 2, &theirs));
        assert_eq!(exclusion_test(&mut Parent(1), &this, &other), 0);
    }

    #[test]
    fn parent_refusal_and_missing_sets() {
        let mine = cells(&[Some(60)]);
        let (this, other) =
            (excl(10, Some(7), 1, 1, &mine), Excluder { id: EntityId(40), parent: None, members: None });
        assert_eq!(exclusion_test(&mut Parent(0), &this, &other), 0);
        let (this, other) = (
            Excluder { id: EntityId(10), parent: None, members: None },
            Excluder { id: EntityId(40), parent: None, members: None },
        );
        assert_eq!(exclusion_test(&mut Parent(1), &this, &other), 1);
    }

    #[test]
    fn allocation_only_without_a_set() {
        struct NoHeap;
        impl Heap for NoHeap {
            fn allocate(&mut self, _: u32) -> u32 {
                panic!("a set exists: nothing is allocated")
            }
        }
        assert_eq!(alloc_exclusion(&mut NoHeap, true, 8), None);
    }
}
