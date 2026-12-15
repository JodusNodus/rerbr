//! E33 intrusive broadphase and cell links.

use crate::collision::layout::typed::CollisionView;
use crate::mem::Mem;
use crate::store::Raw;

use super::Link;

/// The visitor's slot 1 (`Vf04`) that CBodyLink::NotifyFiltered (0x4e0080) calls on each body.
/// The list's first link and a link's next are the image's unless the host holds them (`cell_links`).
pub trait NotifyFilteredHost {
    fn visit(&mut self, mem: &mut Mem, visitor: u32, body: u32) -> u32;
    fn first(&self, mem: &Mem, head: u32) -> u32 {
        mem.u32(head)
    }
    fn next(&self, mem: &Mem, link: u32) -> u32 {
        mem.u32(link)
    }
}

/// CBodyLink::Head (0x4e0000).
pub fn head(mem: &Mem, link: u32) -> u32 {
    mem.u32(link)
}

/// CCellLink::CCellLink (0x4e01d0), returning the constructor's `this` value.
pub fn cell_link_ctor(mem: &mut Mem, link: u32) -> u32 {
    Link::default().store(mem, link);
    link
}

/// CBodyLink::NotifyFiltered (0x4e0080): visit unfiltered, non-null bodies after this head, on the
/// collision store (the filed body and its flags word from the held state where held).
pub fn notify_filtered(view: &mut CollisionView, head: u32, visitor: u32, host: &mut impl NotifyFilteredHost) {
    let mut link = host.first(view.mem(), head);
    while link != 0 {
        let body = view.link_body(link);
        if body != 0 && view.held(body + 0x60) & 0x20 == 0 {
            let _ = host.visit(view.mem_mut(), visitor, body);
        }
        link = host.next(view.mem(), link);
    }
}
