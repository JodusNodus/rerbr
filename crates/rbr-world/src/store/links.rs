//! The car's connection lists: appending a link to a list and unlinking it. A list head has first, last and count; a link has next, prev and owner, the list it is in (none when it is
//! free). The original's objects are addressed by their memory address. `LinkRef` and `ListRef` are opaque handles to
//! those addresses, and `Links` is the store the ports read and write through (`layout.rs` implements it on the
//! memory). The writes happen in the original's order.

/// The address of a body link (12 bytes). Never null: a free link has no owner, not a null link.
use crate::mem::Mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub struct LinkRef(u32);

impl LinkRef {
    pub fn new(addr: u32) -> Self {
        LinkRef(addr)
    }

    pub fn addr(self) -> u32 {
        self.0
    }
}

/// The address of a list head (12 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListRef(u32);

impl ListRef {
    pub fn new(addr: u32) -> Self {
        ListRef(addr)
    }

    pub fn addr(self) -> u32 {
        self.0
    }
}

/// A link: the neighbours in its list and the list it is in (`None` for the null pointers the original stores).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub next: Option<LinkRef>,
    pub prev: Option<LinkRef>,
    pub owner: Option<ListRef>,
}

/// A list head: its first and last links, and the number of links in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub first: Option<LinkRef>,
    pub last: Option<LinkRef>,
    pub count: u32,
}

/// The words the list code reads and writes, by handle. A neighbour is changed one word at a time (as the original does),
/// so a neighbour is read only where the original reads it.
pub trait Links {
    fn link(&self, at: LinkRef) -> Link;
    fn set_link(&mut self, at: LinkRef, link: Link);
    fn set_next(&mut self, at: LinkRef, next: Option<LinkRef>);
    fn set_prev(&mut self, at: LinkRef, prev: Option<LinkRef>);
    fn list(&self, at: ListRef) -> List;
    fn set_list(&mut self, at: ListRef, list: List);
}

/// Takes `a` out of its list (if it has one) and clears its three words. It writes
/// the neighbours' links and the list's first or last (both cleared when `a` was the only member).
pub fn unlink(store: &mut impl Links, a: LinkRef) {
    let link = store.link(a);
    if let Some(owner) = link.owner {
        let mut list = store.list(owner);
        match (link.next, link.prev) {
            (Some(next), prev) => {
                store.set_prev(next, prev);
                match prev {
                    Some(prev) => store.set_next(prev, Some(next)),
                    None => list.first = Some(next),
                }
            }
            (None, Some(prev)) => {
                store.set_next(prev, None);
                list.last = Some(prev);
            }
            (None, None) => {
                list.first = None;
                list.last = None;
            }
        }
        store.set_list(owner, list);
    }
    store.set_link(a, Link::default());
}

/// Appends `a` to the list `head`: takes `a` out of its current list first (its owner's count
/// goes down, then `unlink`), then puts it at the front of `head` and counts it. The head is read after the unlink, so
/// `a` can come back to the list it was in. A null car (`None`) only takes `a` out, as the original skips the append.
pub fn append(store: &mut impl Links, head: Option<ListRef>, a: LinkRef) {
    if let Some(owner) = store.link(a).owner {
        let mut list = store.list(owner);
        list.count = list.count.wrapping_sub(1);
        store.set_list(owner, list);
        unlink(store, a);
    }
    let Some(head) = head else {
        return;
    };
    let mut list = store.list(head);
    let first = list.first;
    store.set_link(a, Link { next: first, prev: None, owner: Some(head) });
    match first {
        Some(front) => store.set_prev(front, Some(a)),
        None => list.last = Some(a),
    }
    list.first = Some(a);
    list.count = list.count.wrapping_add(1);
    store.set_list(head, list);
}

/// The signal connections' `push_back` of the free link `a` on the list `head`: `a`
/// goes after the list's last link, and the list counts it.
pub fn push_back(store: &mut impl Links, head: ListRef, a: LinkRef) {
    let mut list = store.list(head);
    let last = list.last;
    store.set_link(a, Link { next: None, prev: last, owner: Some(head) });
    match last {
        Some(back) => store.set_next(back, Some(a)),
        None => list.first = Some(a),
    }
    list.last = Some(a);
    list.count = list.count.wrapping_add(1);
    store.set_list(head, list);
}

/// The link words: next at +0, prev at +4, owner at +8 (`CBodyLink`); zero is no pointer.
fn optional(word: u32) -> Option<u32> {
    (word != 0).then_some(word)
}

impl Links for Mem {
    fn link(&self, at: LinkRef) -> Link {
        let at = at.addr();
        Link {
            next: optional(self.u32(at)).map(LinkRef::new),
            prev: optional(self.u32(at + 4)).map(LinkRef::new),
            owner: optional(self.u32(at + 8)).map(ListRef::new),
        }
    }

    fn set_link(&mut self, at: LinkRef, link: Link) {
        self.set_next(at, link.next);
        self.set_prev(at, link.prev);
        self.set_u32(at.addr() + 8, link.owner.map_or(0, ListRef::addr));
    }

    fn set_next(&mut self, at: LinkRef, next: Option<LinkRef>) {
        self.set_u32(at.addr(), next.map_or(0, LinkRef::addr));
    }

    fn set_prev(&mut self, at: LinkRef, prev: Option<LinkRef>) {
        self.set_u32(at.addr() + 4, prev.map_or(0, LinkRef::addr));
    }

    /// The list head words: first at +0, last at +4, count at +8 (`E34LinkList10`).
    fn list(&self, at: ListRef) -> List {
        let at = at.addr();
        List {
            first: optional(self.u32(at)).map(LinkRef::new),
            last: optional(self.u32(at + 4)).map(LinkRef::new),
            count: self.u32(at + 8),
        }
    }

    fn set_list(&mut self, at: ListRef, list: List) {
        let at = at.addr();
        self.set_u32(at, list.first.map_or(0, LinkRef::addr));
        self.set_u32(at + 4, list.last.map_or(0, LinkRef::addr));
        self.set_u32(at + 8, list.count);
    }
}
