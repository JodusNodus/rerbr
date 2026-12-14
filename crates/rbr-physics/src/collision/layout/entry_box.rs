//! The collision entry's box (E36's collision object) and contact slots, and the sphere and OBB test inputs.

use crate::mem::Mem;
use crate::store::Raw;

use crate::collision::obb::ObbFrame;
use crate::math::vec::Vec4;

/// The collision entry's box (E36's collision object): an OBB frame, half-extents, and four 0x40-byte contact records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryBox {
    base: u32,
}

impl EntryBox {
    pub const fn new(base: u32) -> Self {
        Self { base }
    }

    pub fn center(self, mem: &Mem) -> Vec4 {
        Vec4::load(mem, self.base + 0x10)
    }

    pub fn extent(self, mem: &Mem, axis: usize) -> f32 {
        mem.f32(self.base + 0x20 + axis as u32 * 4)
    }

    pub fn basis(self, mem: &Mem, axis: usize) -> [f32; 3] {
        let at = self.base + 0x30 + axis as u32 * 0x10;
        [mem.f32(at), mem.f32(at + 4), mem.f32(at + 8)]
    }

    pub fn contact(self, index: u32) -> EntryContact {
        EntryContact::new(self.base + index * 0x40)
    }

    /// The OBB frame: the centre, the half extents, and the basis rows.
    pub fn frame(self, mem: &Mem) -> ObbFrame {
        ObbFrame {
            center: self.center(mem),
            extents: [self.extent(mem, 0), self.extent(mem, 1), self.extent(mem, 2)],
            basis: [self.basis(mem, 0), self.basis(mem, 1), self.basis(mem, 2)],
        }
    }
}

/// One contact slot of the entry (an E36 result slot), relative to the start of an `EntryBox`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryContact {
    base: u32,
}

impl EntryContact {
    const POSITION: u32 = 0x90;
    const NORMAL: u32 = 0xA0;
    const INPUT: u32 = 0xB0;
    const DEPTH: u32 = 0xC0;
    const KIND: u32 = 0xC8;

    pub const fn new(base: u32) -> Self {
        Self { base }
    }

    pub fn position(self, mem: &Mem) -> Vec4 {
        Vec4::load(mem, self.base + Self::POSITION)
    }

    pub fn set_position(self, mem: &mut Mem, value: Vec4) {
        value.store(mem, self.base + Self::POSITION);
    }

    pub fn normal(self, mem: &Mem) -> Vec4 {
        Vec4::load(mem, self.base + Self::NORMAL)
    }

    pub fn set_normal(self, mem: &mut Mem, value: Vec4) {
        value.store(mem, self.base + Self::NORMAL);
    }

    pub fn set_input(self, mem: &mut Mem, value: Vec4) {
        value.store(mem, self.base + Self::INPUT);
    }

    pub fn set_depth(self, mem: &mut Mem, value: f32) {
        mem.set_f32(self.base + Self::DEPTH, value);
    }

    pub fn set_metric(self, mem: &mut Mem, value: f32) {
        mem.set_f32(self.base + Self::KIND, value);
    }

    pub fn clear_kind(self, mem: &mut Mem) {
        mem.set_u32(self.base + Self::KIND, 0);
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

/// The half extents of the box test's input at `at` (its second vector; the collector stores them there).
pub fn obb_input_extents(at: u32) -> u32 {
    at + 0x10
}

/// The radius of the sphere test's input at `at`, after its centre.
pub fn sphere_input_radius(at: u32) -> u32 {
    at + 0x10
}
