//! The fence cloth (`E90Group`'s build, 0x601270-0x606070): the fence posts and spans of a group, the segment, particle,
//! spring, pin and bend pools.
//!
//! What a step keeps of the cloth is only what anything reads back: the group's block base (the built marker, the
//! image's `+0x3c` word on the group, retired once the group is built), the segment addresses the build carves (the keys the
//! dummy span/post words hold), and each segment's `+0x5c` flags — [`Fences`], held clone-by-value. The
//! rest of the build (the block zero-fill, the pool inits, the particle/spring/pin/bend fills, the
//! segment plane and links) wrote words nothing in the step, the collision queries, the frame record or
//! presentation reads — the renderer's cloth is its own simulation from the stage data — so the lean
//! build allocates the block at the same size, in the same call order, and carves the same segment
//! addresses, and writes none of it. The allocator's later bases are therefore unchanged.

use std::collections::HashMap;

use crate::mem::Mem;

/// The fence types (`0x7d81a0`, 0x2c bytes each): the spring kind (+4), columns (+8), rows (+0xc), height (+0x10), layers
/// (+0x24) and layer step (+0x28).
const FENCE_TYPES: u32 = 0x7d81a0;
const FENCE_TYPE_STRIDE: u32 = 0x2c;
/// The fence handler (`g_fenceHandler`), the `this` of the post and span builds.
const FENCE_HANDLER: u32 = 0x167ea90;
/// A fence post (`NStickSystem::CDummyObject`, 0xb4 bytes).
const DUMMY_SIZE: u32 = 0xb4;

/// The cloth's records: a segment (`E90Seg`), a particle, a spring, a bend and a pool's pointer entry.
const SEGMENT_SIZE: u32 = 0x78;
const PARTICLE_SIZE: u32 = 0x28;
const SPRING_SIZE: u32 = 0x20;
const BEND_SIZE: u32 = 0xc;
const POINTER_SIZE: u32 = 4;
/// A span's inner particle with its pin (0x2c), a spring with its table pointer (0x24), and a post's particle with its
/// bend (0x34).
const PINNED_PARTICLE: u32 = PARTICLE_SIZE + POINTER_SIZE;
const SPRING_ENTRY: u32 = SPRING_SIZE + POINTER_SIZE;
const BENT_PARTICLE: u32 = PARTICLE_SIZE + BEND_SIZE;
/// A post's records besides its bent particles (0x140): the segment, three particles, two springs, the fixed spring's
/// and the pin's pointers.
const POST_BASE: u32 = SEGMENT_SIZE + 3 * PARTICLE_SIZE + 2 * SPRING_ENTRY + 2 * POINTER_SIZE;
const _: () = assert!(PINNED_PARTICLE == 0x2c && SPRING_ENTRY == 0x24 && BENT_PARTICLE == 0x34 && POST_BASE == 0x140);

/// The size of a group's zeroed block for `n` posts (`n - 1` spans) of a type with `cols`, `rows` and `layers`. Each step
/// is the original's wrapping 32-bit arithmetic.
fn group_block_size(n: u32, cols: u32, rows: u32, layers: u32) -> u32 {
    let spans = n.wrapping_sub(1);
    let a = cols.wrapping_sub(2).wrapping_mul(PINNED_PARTICLE).wrapping_add(SPRING_ENTRY);
    let b = cols
        .wrapping_sub(4)
        .wrapping_add(rows.wrapping_sub(1).wrapping_mul(cols.wrapping_sub(1)).wrapping_mul(4))
        .wrapping_mul(SPRING_ENTRY);
    let span_size = a.wrapping_mul(rows).wrapping_add(b).wrapping_mul(layers).wrapping_add(SEGMENT_SIZE);
    let post_size = layers.wrapping_mul(rows).wrapping_mul(BENT_PARTICLE).wrapping_add(POST_BASE).wrapping_mul(n);
    span_size.wrapping_mul(spans).wrapping_add(post_size)
}

/// The fence cloth a step keeps: per group its block base, per segment (by the address the build carved
/// for it) its `+0x5c` flags word. Cloned by value with `Typed`, so a snapshot restore rolls the cloth
/// back with the allocator heap's bookkeeping.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fences {
    /// A group's header words the build reads, captured at the handover.
    pub headers: HashMap<u32, GroupHeader>,
    /// A group's block base, from its build's allocation.
    pub groups: HashMap<u32, u32>,
    /// A segment's flags word (`+0x5c`), by segment address.
    pub flags: HashMap<u32, u32>,
}

/// The words of a group (`E90Group`) its build reads: its post count (`+0`, its dummy pool's), its dummies (`+0xc`)
/// and its fence type (`+0x2c`). The stage's fence load writes them and nothing changes them after.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupHeader {
    pub posts: u32,
    pub dummies: u32,
    pub fence_type: u32,
}

const GROUP_POSTS: u32 = 0x0;
const GROUP_DUMMIES: u32 = 0xc;
const GROUP_TYPE: u32 = 0x2c;
/// The fence handler's group pool (`+0x720`): its count (`+0`) and data (`+0xc`); a group is 0x50 bytes.
const HANDLER_GROUPS: u32 = 0x720;
const GROUP_SIZE: u32 = 0x50;

impl GroupHeader {
    /// The header of the group at `group` in `mem`.
    pub fn lift(mem: &Mem, group: u32) -> Self {
        Self {
            posts: mem.u32(group + GROUP_POSTS),
            dummies: mem.u32(group + GROUP_DUMMIES),
            fence_type: mem.u32(group + GROUP_TYPE),
        }
    }
}

impl Fences {
    /// The headers of the fence handler's groups as `mem` holds them (none where the handler is not mapped).
    pub fn lift(mem: &Mem) -> Self {
        let pool = FENCE_HANDLER + HANDLER_GROUPS;
        let word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
        let (count, data) = (word(pool).unwrap_or(0), word(pool + 0xc).unwrap_or(0));
        let headers = (0..count).map(|k| data + k * GROUP_SIZE).map(|g| (g, GroupHeader::lift(mem, g))).collect();
        Self { headers, ..Self::default() }
    }

    /// A captured group's header.
    pub fn header(&self, group: u32) -> GroupHeader {
        *self.headers.get(&group).unwrap_or_else(|| panic!("fence group {group:#x} has no captured header"))
    }

    /// Whether the group's block is allocated (it is built).
    pub fn built(&self, group: u32) -> bool {
        self.groups.contains_key(&group)
    }

    /// The built groups' allocation words (`+0x3c`), retired from the image.
    pub fn retired(&self) -> impl Iterator<Item = (std::ops::Range<u32>, String)> + '_ {
        let built = self.groups.keys().map(|&group| (group + 0x3c..group + 0x40, "fence group allocation".to_string()));
        let headers = self.headers.keys().flat_map(|&group| {
            [GROUP_POSTS, GROUP_DUMMIES, GROUP_TYPE]
                .map(|at| (group + at..group + at + 4, "fence group header".to_string()))
        });
        built.chain(headers)
    }

    /// Records a group's build allocation.
    pub fn note_group(&mut self, group: u32, base: u32) {
        self.groups.insert(group, base);
    }

    /// Records a carved segment, its flags starting cleared.
    pub fn note_segment(&mut self, segment: u32) {
        self.flags.entry(segment).or_insert(0);
    }

    /// A segment's flags word (0 where the build never carved it).
    pub fn flags(&self, segment: u32) -> u32 {
        self.flags.get(&segment).copied().unwrap_or(0)
    }

    /// Sets flag bits on a segment's flags word, as a hit leaves them.
    pub fn or_flags(&mut self, segment: u32, bits: u32) {
        *self.flags.entry(segment).or_insert(0) |= bits;
    }
}

/// The group build's calls into the original. Each stack pointer is relative to the build's entry, before the call
/// instruction.
pub trait FenceGroupCalls {
    /// The impl holds the group build's entry frame, which places each call
    /// but `build_post` (two depths: the first post and the loop's) at the
    /// original's depth.
    fn allocate(&mut self, size: u32) -> u32;
    fn init(&mut self, pool: u32, count: u32, mem: u32) -> u32;
    /// The first post enters at `frame - 0x30`, the loop's posts at `frame - 0x34`.
    fn build_first_post(&mut self, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32;
    fn build_next_post(&mut self, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32;
    fn build_span(&mut self, handler: u32, span: u32, prev: u32, post: u32, dummy: u32, mem: u32) -> u32;
    /// Reads a dummy word (`+0x64` next, `+0xb0` group) through the held entity table when present.
    fn dummy_word(&self, mem: &Mem, at: u32) -> u32 {
        mem.u32(at)
    }
    /// Stores a dummy segment word (`+0x7c` span, `+0x80` post) through the held entity table when present.
    fn set_dummy_word(&mut self, mem: &mut Mem, at: u32, value: u32) {
        mem.set_u32(at, value);
    }
    /// The group's header words.
    fn header(&self, mem: &Mem, group: u32) -> GroupHeader {
        GroupHeader::lift(mem, group)
    }
    /// Whether the group is built (its block allocated).
    fn built(&self, group: u32) -> bool;
    /// Records the group's block base in the held cloth.
    fn note_group(&mut self, _group: u32, _base: u32) {}
    /// Records a carved segment in the held cloth.
    fn register_segment(&mut self, _segment: u32) {}
}

/// `E90Group::Build` (0x601470), lean: allocate and mark the block, then build and link posts and spans —
/// in the original's call order and at its carved segment addresses, keeping only the words a later
/// reader reads (the dummy span/post words; the segments' flags start cleared in [`Fences`]).
pub fn build_fence_group(mem: &mut Mem, group: u32, calls: &mut impl FenceGroupCalls) {
    if calls.built(group) {
        return;
    }
    let header = calls.header(mem, group);
    let n = header.posts;
    let type_at = FENCE_TYPES.wrapping_add(header.fence_type.wrapping_mul(FENCE_TYPE_STRIDE));
    let fence_type = |at: u32| crate::exe_view::static_word(at).expect("a fence type word is in the exe's table");
    let cols = fence_type(type_at + 8);
    let rows = fence_type(type_at + 0xc);
    let layers = fence_type(type_at + 0x24);
    let bytes = group_block_size(n, cols, rows, layers);
    let allocation = calls.allocate(bytes);
    calls.note_group(group, allocation);

    let pool = group + 0x40;
    let mem_end = calls.init(pool, n.wrapping_add(n.wrapping_sub(1)), allocation);
    let dummies = header.dummies;
    let mut prev = allocation;
    calls.register_segment(prev);
    let mut cursor = calls.build_first_post(FENCE_HANDLER, prev, dummies, mem_end);

    for i in 0..n.wrapping_sub(1) {
        let dummy = dummies.wrapping_add(i.wrapping_mul(DUMMY_SIZE));
        let span = allocation.wrapping_add((2 * i + 1).wrapping_mul(SEGMENT_SIZE));
        let post = allocation.wrapping_add((2 * i + 2).wrapping_mul(SEGMENT_SIZE));
        calls.register_segment(span);
        calls.register_segment(post);
        cursor = calls.build_next_post(FENCE_HANDLER, post, calls.dummy_word(mem, dummy + 0x64), cursor);
        cursor = calls.build_span(FENCE_HANDLER, span, prev, post, dummy, cursor);
        calls.set_dummy_word(mem, dummy + 0x7c, span);
        calls.set_dummy_word(mem, dummy + 0x80, prev);
        prev = post;
    }
    calls.set_dummy_word(mem, dummies + n.wrapping_sub(1).wrapping_mul(DUMMY_SIZE) + 0x80, prev);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build host recording its calls: the allocation, the carved segments and the dummy links.
    #[derive(Default)]
    struct Recording {
        allocations: Vec<u32>,
        segments: Vec<u32>,
        groups: Vec<(u32, u32)>,
        dummy_words: Vec<(u32, u32)>,
    }

    impl FenceGroupCalls for Recording {
        fn allocate(&mut self, size: u32) -> u32 {
            self.allocations.push(size);
            0x7f00_0000
        }

        fn init(&mut self, _pool: u32, count: u32, mem: u32) -> u32 {
            mem.wrapping_add(count.wrapping_mul(SEGMENT_SIZE))
        }

        fn build_first_post(&mut self, _handler: u32, _segment: u32, _dummies: u32, mem: u32) -> u32 {
            mem
        }

        fn build_next_post(&mut self, _handler: u32, _segment: u32, _dummies: u32, mem: u32) -> u32 {
            mem
        }

        fn build_span(&mut self, _handler: u32, _span: u32, _prev: u32, _post: u32, _dummy: u32, mem: u32) -> u32 {
            mem
        }

        fn set_dummy_word(&mut self, _mem: &mut Mem, at: u32, value: u32) {
            self.dummy_words.push((at, value));
        }

        fn built(&self, group: u32) -> bool {
            self.groups.iter().any(|&(g, _)| g == group)
        }

        fn note_group(&mut self, group: u32, base: u32) {
            self.groups.push((group, base));
        }

        fn register_segment(&mut self, segment: u32) {
            self.segments.push(segment);
        }
    }

    /// The lean build allocates the original's block size once, carves the segments in the original's
    /// order, links the dummies to them, and a second build allocates nothing.
    #[test]
    fn the_lean_build_allocates_carves_and_links() {
        let mut mem = Mem::new();
        mem.map(0x7d81a0, &vec![0; FENCE_TYPE_STRIDE as usize]);
        // Type 0: cols 9, rows 2, layers 1 (track-10's fence type).
        mem.set_u32(0x7d81a0 + 8, 9);
        mem.set_u32(0x7d81a0 + 0xc, 2);
        mem.set_u32(0x7d81a0 + 0x24, 1);
        let (group, dummies) = (0x1000u32, 0x2000u32);
        mem.map(group, &[0; 0x50]);
        mem.map(dummies, &vec![0; 3 * DUMMY_SIZE as usize]);
        mem.set_u32(group, 3);
        mem.set_u32(group + 0xc, dummies);
        let mut calls = Recording::default();
        build_fence_group(&mut mem, group, &mut calls);
        assert_eq!(calls.allocations, vec![group_block_size(3, 9, 2, 1)]);
        assert_eq!(calls.groups, vec![(group, 0x7f00_0000)]);
        let base = 0x7f00_0000u32;
        assert_eq!(calls.segments, vec![base, base + 0x78, base + 0xf0, base + 0x168, base + 0x1e0]);
        assert_eq!(calls.dummy_words.len(), 5);
        assert_eq!(calls.dummy_words[0], (dummies + 0x7c, base + 0x78));
        assert_eq!(calls.dummy_words[1], (dummies + 0x80, base));
        assert_eq!(calls.dummy_words[4], (dummies + 2 * DUMMY_SIZE + 0x80, base + 0x1e0));
        build_fence_group(&mut mem, group, &mut calls);
        assert_eq!(calls.allocations.len(), 1, "a built group allocates nothing more");
    }

    #[test]
    fn constants_are_the_originals() {
        assert_eq!(0.1_f32.to_bits(), 0x3dcc_cccd);
    }
}
