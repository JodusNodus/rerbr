//! `E90Group`'s build (0x601270-0x602fe0), lean: the allocation and the carved segment addresses are
//! kept (the allocator's later bases and the dummy span/post words depend on them); the cloth fills
//! nothing reads are not built (`entities::layout::fence`). The calls remain, run-counted as the
//! original's entered calls were.

use crate::entities::layout;
use crate::mem::Mem;

use crate::step::Host;

/// The segment stride.
const SEG_SIZE: u32 = 0x78;

/// The group build's calls: allocations on the runner's heap, the dummy words through the held entity
/// table, the cloth's kept words in the typed fences.
struct E90BuildHost<'a> {
    host: &'a dyn Host,
}

impl crate::entities::layout::FenceGroupCalls for E90BuildHost<'_> {
    fn allocate(&mut self, size: u32) -> u32 {
        self.host.alloc(size)
    }

    /// `E90SegPool::Init` (0x601270) over the given block: its cursor, the segments' end — arithmetic
    /// only now (the pool header nothing reads is not written).
    fn init(&mut self, _pool: u32, count: u32, mem: u32) -> u32 {
        self.host.ran_direct();
        mem.wrapping_add(count.wrapping_mul(SEG_SIZE))
    }

    /// `CFenceHandler::BuildPost` (0x602fe0): the first post and the loop's posts.
    fn build_first_post(&mut self, _handler: u32, _segment: u32, _dummies: u32, mem: u32) -> u32 {
        self.host.ran_direct();
        mem
    }

    fn build_next_post(&mut self, _handler: u32, _segment: u32, _dummies: u32, mem: u32) -> u32 {
        self.host.ran_direct();
        mem
    }

    /// `CFenceHandler::BuildSpan` (0x6029b0).
    fn build_span(&mut self, _handler: u32, _span: u32, _prev: u32, _post: u32, _dummy: u32, mem: u32) -> u32 {
        self.host.ran_direct();
        mem
    }

    fn dummy_word(&self, mem: &Mem, at: u32) -> u32 {
        self.host.typed().entities.word(mem, at)
    }

    fn set_dummy_word(&mut self, mem: &mut Mem, at: u32, value: u32) {
        self.host.typed().entities.set_word(mem, at, value);
    }

    fn header(&self, _mem: &Mem, group: u32) -> crate::entities::layout::GroupHeader {
        self.host.typed().fences.borrow().header(group)
    }

    fn built(&self, group: u32) -> bool {
        self.host.typed().fences.borrow().built(group)
    }

    fn note_group(&mut self, group: u32, base: u32) {
        self.host.typed().fences.borrow_mut().note_group(group, base);
    }

    fn register_segment(&mut self, segment: u32) {
        self.host.typed().fences.borrow_mut().note_segment(segment);
    }
}

/// `E90Group::Build` (0x601470), called at `sp` as the host would call it. Allocations use the runner's heap;
/// the group loop and its segment/dummy links run through the typed layout port.
pub(super) fn build(host: &dyn Host, mem: &mut Mem, _sp: u32, group: u32) {
    host.ran_direct();
    layout::build_fence_group(mem, group, &mut E90BuildHost { host });
}
