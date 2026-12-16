//! The collision entry's box (E36's collision object) and contact slots, and the sphere and OBB test inputs.

use crate::mem::Mem;
use crate::store::Raw;

use crate::math::vec::Vec4;
use std::ops::Range;

/// The collision entry's box (E36's collision object): an OBB frame, half-extents, and eight 0x40-byte contact slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryBox {
    base: u32,
}

impl EntryBox {
    /// The slots' offset in the object.
    const SLOTS: u32 = 0x90;
    const SLOT: u32 = 0x40;
    pub const SLOT_COUNT: usize = 8;

    pub const fn new(base: u32) -> Self {
        Self { base }
    }

    /// The half extents (+0x20); the frame's centre (+0x10) and basis (+0x30) are the collect's transform outputs.
    pub fn extents(self, mem: &Mem) -> [f32; 3] {
        [0, 1, 2].map(|axis| mem.f32(self.base + 0x20 + axis * 4))
    }

    fn slot_at(self, index: u32) -> u32 {
        self.base + Self::SLOTS + index * Self::SLOT
    }

    /// Contact slot `index` as the image holds it.
    pub fn slot(self, mem: &Mem, index: u32) -> EntrySlot {
        let at = self.slot_at(index);
        EntrySlot {
            position: Vec4::load(mem, at),
            normal: Vec4::load(mem, at + 0x10),
            input: Vec4::load(mem, at + 0x20),
            depth: mem.f32(at + 0x30),
            kind: mem.u32(at + 0x34),
            factor: mem.f32(at + 0x38),
            spare: mem.u32(at + 0x3c),
        }
    }

    /// Stores contact slot `index` in the image.
    pub fn set_slot(self, mem: &mut Mem, index: u32, slot: &EntrySlot) {
        let at = self.slot_at(index);
        for (k, v) in [slot.position, slot.normal, slot.input].iter().enumerate() {
            v.store(mem, at + 0x10 * k as u32);
        }
        mem.set_f32(at + 0x30, slot.depth);
        mem.set_u32(at + 0x34, slot.kind);
        mem.set_f32(at + 0x38, slot.factor);
        mem.set_u32(at + 0x3c, slot.spare);
    }

    /// The slots' bytes.
    pub fn slots_range(self) -> Range<u32> {
        self.slot_at(0)..self.slot_at(Self::SLOT_COUNT as u32)
    }
}

/// One contact slot of the entry (an E36 result record, 0x40 bytes): what a contact writes and what the slot keeps
/// from an earlier one (the position's w for a box, the normal's w the normalisation scales, the kind word's upper
/// bytes, the factor a sphere clears).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntrySlot {
    pub position: Vec4,
    pub normal: Vec4,
    pub input: Vec4,
    pub depth: f32,
    /// The surface tag in the low byte.
    pub kind: u32,
    pub factor: f32,
    pub spare: u32,
}

/// The entry's contact slots, held after boot (lifted from the image the boot built): the collect writes them here
/// alone and returns the ones it filled.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryContacts {
    pub object: u32,
    pub slots: [EntrySlot; EntryBox::SLOT_COUNT],
}

impl EntryContacts {
    pub fn lift(mem: &Mem, object: u32) -> Self {
        let entry = EntryBox::new(object);
        EntryContacts { object, slots: std::array::from_fn(|k| entry.slot(mem, k as u32)) }
    }

    /// The slots' bytes, retired after boot.
    pub fn owned(&self) -> (Range<u32>, String) {
        (EntryBox::new(self.object).slots_range(), "collect entry contact slots".to_string())
    }
}

/// The OBB axis `axis` (0 to 2) of a collision shape: its direction vector at +0x20, +0x30, +0x40.
pub fn shape_axis<R: Raw + ?Sized>(mem: &R, shape: u32, axis: usize) -> Vec4 {
    let at = shape + 0x20 + axis as u32 * 0x10;
    Vec4 { x: mem.f32(at), y: mem.f32(at + 4), z: mem.f32(at + 8), w: mem.f32(at + 12) }
}

/// The half-length of OBB axis `axis` (0 to 2) of a collision shape: the float at +0x10, +0x14, +0x18.
pub fn shape_extent<R: Raw + ?Sized>(mem: &R, shape: u32, axis: usize) -> f32 {
    mem.f32(shape + 0x10 + axis as u32 * 4)
}
