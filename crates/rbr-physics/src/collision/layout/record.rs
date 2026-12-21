//! The contact record `CBody::VfD8` keeps in its frame (`payload`, 16 words): the other entity's slot 0xe8 (the body's
//! edge test, the ground's probe, a brake wall's crossing) writes a hit into it, `ComposeA` reads its point and
//! `InitFull` copies it whole into the event. A value here: the frame's words were never read by anything else.

use crate::collision::brake_wall::EdgeCross;
use crate::collision::grid_edge::EdgeEdgeHit;
use crate::entities::ground::Contact;
use crate::math::vec::Vec4;

/// The record's words. The ones no writer reaches before `InitFull` copies them (the last word always; the point's
/// `w` after a wall's hit; any word before the first hit) are the stack's in the original, `RESIDUE` here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactRecord([u32; 16]);

/// The point (+0x00), the plane (+0x10: the normal and its offset), the surface blend (+0x20: two tags and the
/// weight), the grid flags (+0x2c, +0x30), the hit's parameter (+0x34) and the entity hit (+0x38).
const POINT: usize = 0;
const PLANE: usize = 4;
const BLEND: usize = 8;
const FLAGS: usize = 11;
const T: usize = 13;
const OWNER: usize = 14;

impl ContactRecord {
    /// The frame's record before `CE36SubBlock::Init`.
    pub fn new() -> Self {
        ContactRecord([crate::step::RESIDUE; 16])
    }

    /// The 16 words `InitFull` copies.
    pub fn words(&self) -> [u32; 16] {
        self.0
    }

    fn vec4(&self, at: usize) -> Vec4 {
        let [x, y, z, w] = std::array::from_fn(|k| f32::from_bits(self.0[at + k]));
        Vec4 { x, y, z, w }
    }

    fn set_vec4(&mut self, at: usize, v: Vec4) {
        self.0[at..at + 4].copy_from_slice(&[v.x, v.y, v.z, v.w].map(f32::to_bits));
    }

    pub fn point(&self) -> Vec4 {
        self.vec4(POINT)
    }

    pub fn set_point(&mut self, v: Vec4) {
        self.set_vec4(POINT, v);
    }

    pub fn plane(&self) -> Vec4 {
        self.vec4(PLANE)
    }

    pub fn set_plane(&mut self, v: Vec4) {
        self.set_vec4(PLANE, v);
    }

    /// `CE36SubBlock::Init` on the surface blend: its two tags and its weight zeroed.
    pub fn clear_blend(&mut self) {
        self.0[BLEND..BLEND + 3].fill(0);
    }

    /// `EdgeEdge`'s hit: the parameter, the normal as the plane, the point and the material as the blend's first tag.
    pub fn set_edge_hit(&mut self, hit: &EdgeEdgeHit) {
        self.0[T] = hit.distance.to_bits();
        self.set_plane(hit.normal);
        self.set_point(hit.point);
        self.0[BLEND] = hit.material;
    }

    /// `CBody::VfF4`'s hit words: the blend's second tag takes the first, its weight is cleared to 0.0.
    pub fn set_single_surface(&mut self) {
        self.0[BLEND + 1] = self.0[BLEND];
        self.0[BLEND + 2] = 0.0f32.to_bits();
    }

    /// `CBody::VfE8`'s hit words: the grid's two flags and the body.
    pub fn set_grid_hit(&mut self, (first, second): (u32, u32), body: u32) {
        self.0[FLAGS] = first;
        self.0[FLAGS + 1] = second;
        self.0[OWNER] = body;
    }

    /// `CGround::VfE8`'s scatter of its query (after the point's copy): the plane, the blend, the flags cleared, the
    /// depth and the ground.
    pub fn set_probe(&mut self, contact: &Contact) {
        self.0[PLANE..PLANE + 4].copy_from_slice(&contact.second.map(f32::to_bits));
        self.0[BLEND..BLEND + 3].copy_from_slice(&contact.point.map(f32::to_bits));
        self.0[FLAGS..FLAGS + 2].fill(0);
        self.0[T] = contact.depth.to_bits();
        self.0[OWNER] = contact.owner;
    }

    /// `CBrakeWall::VfE8`'s crossing: the point's three lanes, the plane (the edge normal, 0.0, the offset), the
    /// parameter and the wall.
    pub fn set_wall_crossing(&mut self, hit: &EdgeCross, wall: u32) {
        self.0[POINT..POINT + 3].copy_from_slice(&hit.point.map(f32::to_bits));
        let [nx, ny] = hit.normal;
        self.0[PLANE..PLANE + 4].copy_from_slice(&[nx, ny, 0.0, hit.offset].map(f32::to_bits));
        self.0[T] = hit.t.to_bits();
        self.0[OWNER] = wall;
    }
}

impl Default for ContactRecord {
    fn default() -> Self {
        Self::new()
    }
}
