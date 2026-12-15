//! The Mem store of the collision subsystem: the layout's reads and writes behind `CollisionStore`.

use super::col_grids::{ColGrid, PHYSICS_GLOBAL};
use super::entry_box::EntryBox;
use super::solver::{
    BODY_CONTACT_ROW, BODY_CONTACT_ROW_SIZE, BODY_OFFSET_ROW, BODY_POSITION, BODY_PROGRESS, SOLVER_CONTACT_COUNT,
    SOLVER_CONTACT_ROW, SOLVER_CONTACT_ROWS, SOLVER_OFFSET_COUNT, SOLVER_OFFSET_ROW, SOLVER_OFFSET_ROWS,
};
use super::walls::{HITS_COUNT, PENETRATION_EMITTER, WALL_LATCH, WALL_LEAVES, WALL_MESH};
use super::{take_grid_flags, Body};
use crate::collision::brake_wall::EdgeCross;
use crate::collision::contact_solver::ContactRow;
use crate::collision::obb::{ObbContact, ObbFrame, SphereContact};
use crate::collision::store::{CollisionStore, EntryFrame, RayHit, SurfaceRecord};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::layout::{vtable_target, SIGNAL_MANAGER};

const BODY_FLAGS: u32 = 0x60;

/// The header of the contact rows at `rows` opened for `body`: the body, and no rows.
pub(super) fn open_rows_header(mem: &mut Mem, rows: u32, body: u32) {
    mem.set_u32(rows, body);
    mem.set_u32(rows + 4, 0);
}

impl CollisionStore for Mem {
    fn vtable_slot(&self, object: u32, slot: u32) -> u32 {
        vtable_target(self, object, slot)
    }

    fn body_active(&self, body: u32) -> bool {
        self.u8(body + BODY_FLAGS) & 4 != 0
    }

    fn body_progress(&self, body: u32) -> f32 {
        self.f32(body + BODY_PROGRESS)
    }

    fn body_position(&self, body: u32) -> Vec4 {
        Vec4::load(self, body + BODY_POSITION)
    }

    fn store_body_position(&mut self, body: u32, value: Vec4) {
        value.store(self, body + BODY_POSITION);
    }

    fn body_contact_rows(&self, body: u32) -> u32 {
        self.u32(body + BODY_CONTACT_ROW)
    }

    fn set_body_contact_rows(&mut self, body: u32, rows: u32) {
        self.set_u32(body + BODY_CONTACT_ROW, rows);
    }

    fn body_offset_row(&self, body: u32) -> u32 {
        self.u32(body + BODY_OFFSET_ROW)
    }

    fn set_body_offset_row(&mut self, body: u32, row: u32) {
        self.set_u32(body + BODY_OFFSET_ROW, row);
    }

    fn frame_root(&self) -> u32 {
        crate::entities::layout::identity_root()
    }

    fn solver_contact_count(&self, solver: u32) -> u32 {
        self.u32(solver + SOLVER_CONTACT_COUNT)
    }

    fn set_solver_contact_count(&mut self, solver: u32, count: u32) {
        self.set_u32(solver + SOLVER_CONTACT_COUNT, count);
    }

    fn solver_contact_body(&self, solver: u32, index: u32) -> u32 {
        self.u32(solver + SOLVER_CONTACT_ROWS + index * SOLVER_CONTACT_ROW)
    }

    fn solver_contact_row(&self, solver: u32, index: u32) -> u32 {
        solver + SOLVER_CONTACT_ROWS + index * SOLVER_CONTACT_ROW
    }

    fn open_contact_row(&mut self, rows: u32, body: u32) {
        open_rows_header(self, rows, body);
        self.set_u32(body + BODY_CONTACT_ROW, rows);
    }

    fn contact_row_count(&self, rows: u32) -> u32 {
        self.u32(rows + 4)
    }

    fn set_contact_row_count(&mut self, rows: u32, count: u32) {
        self.set_u32(rows + 4, count);
    }

    fn store_contact_row(&mut self, rows: u32, index: u32, row: &ContactRow) {
        let at = rows + 0x10 + index * BODY_CONTACT_ROW_SIZE;
        let words = [
            row.suppressed,
            row.tag,
            row.ids[0],
            row.ids[1],
            row.restitution[0].to_bits(),
            row.restitution[1].to_bits(),
            row.friction[0].to_bits(),
            row.friction[1].to_bits(),
        ];
        for (i, word) in words.into_iter().enumerate() {
            self.set_u32(at + 4 * i as u32, word);
        }
        for (i, v) in [row.point, row.plane, row.composed, row.other].into_iter().enumerate() {
            v.store(self, at + 0x20 + 0x10 * i as u32);
        }
    }

    fn solver_offset_count(&self, solver: u32) -> u32 {
        self.u32(solver + SOLVER_OFFSET_COUNT)
    }

    fn set_solver_offset_count(&mut self, solver: u32, count: u32) {
        self.set_u32(solver + SOLVER_OFFSET_COUNT, count);
    }

    fn solver_offset_row(&self, solver: u32, index: u32) -> u32 {
        solver + SOLVER_OFFSET_ROWS + SOLVER_OFFSET_ROW * index
    }

    fn offset_row_body(&self, row: u32) -> u32 {
        self.u32(row)
    }

    fn offset_row_count(&self, row: u32) -> u32 {
        self.u32(row + 4)
    }

    fn set_offset_row_count(&mut self, row: u32, count: u32) {
        self.set_u32(row + 4, count);
    }

    fn offset(&self, row: u32, index: u32) -> Vec4 {
        Vec4::load(self, row + 0x10 + 0x10 * index)
    }

    fn store_offset(&mut self, row: u32, index: u32, value: Vec4) {
        value.store(self, row + 0x10 + 0x10 * index);
    }

    fn open_offset_row(&mut self, row: u32, body: u32) {
        self.set_u32(row, body);
        self.set_u32(body + BODY_OFFSET_ROW, row);
        self.set_u32(row + 4, 1);
    }

    fn obb_frame(&self, object: u32) -> ObbFrame {
        EntryBox::new(object).frame(self)
    }

    fn contact_normal_w(&self, object: u32, index: u32) -> f32 {
        EntryBox::new(object).contact(index).normal(self).w
    }

    fn store_sphere_contact(&mut self, object: u32, index: u32, input: Vec4, contact: &SphereContact) {
        let slot = EntryBox::new(object).contact(index);
        slot.set_input(self, input);
        slot.set_depth(self, contact.depth);
        slot.set_position(self, contact.position);
        slot.clear_kind(self);
        slot.set_normal(self, contact.normal);
    }

    fn store_obb_contact(&mut self, object: u32, index: u32, input: Vec4, contact: &ObbContact) {
        let slot = EntryBox::new(object).contact(index);
        let position_w = slot.position(self).w;
        slot.set_depth(self, contact.depth);
        slot.set_input(self, input);
        slot.set_position(self, contact.position.extend(position_w));
        slot.set_metric(self, contact.metric);
        slot.set_normal(self, contact.normal);
    }

    fn store_contact_tag(&mut self, object: u32, index: u32, tag: u8) {
        self.map(object.wrapping_add(index.wrapping_mul(0x40)).wrapping_add(0xC4), &[tag]);
    }

    fn entry_frame(&self, object: u32) -> EntryFrame {
        EntryFrame {
            centre_in: object,
            centre_out: object + 0x10,
            axes_in: [object + 0x60, object + 0x70, object + 0x80],
            axes_out: [object + 0x30, object + 0x40, object + 0x50],
        }
    }

    fn entry_centre(&self, object: u32) -> [f32; 3] {
        [0, 4, 8].map(|lane| self.f32(object + 0x10 + lane))
    }

    fn contact_list(&self, object: u32) -> u32 {
        object.wrapping_add(0x90)
    }

    fn collide_matrix(&self) -> u32 {
        // The identity-matrix pointer is exe data (`0x7cbb00`), constant in the image the boot maps.
        rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity matrix pointer is exe data")
    }

    fn cell_first(&self, cell: u32) -> u32 {
        self.u32(cell)
    }

    fn node_next(&self, node: u32) -> u32 {
        self.u32(node)
    }

    fn node_owner(&self, node: u32) -> u32 {
        self.u32(node + 12)
    }

    fn entity_flags(&self, entity: u32) -> u8 {
        self.u8(entity + BODY_FLAGS)
    }

    fn world_flags(&self) -> u32 {
        self.u32(self.u32(self.u32(PHYSICS_GLOBAL) + 0x24) + 0x160cc)
    }

    fn body_grid(&self, body: u32) -> u32 {
        Body::new(body).grid(self)
    }

    fn grid_edge(&self, grid: u32, index: u32) -> u32 {
        ColGrid::new(grid).edge(index)
    }

    fn take_body_grid_flags(&mut self, body: u32) -> (u32, u32) {
        take_grid_flags(self, body)
    }

    fn own_list(&self, owner: u32) -> u32 {
        owner + 0x1014
    }

    fn query_box_half(&self, query: u32) -> u32 {
        query + 12
    }

    fn tree_face(&self, link: u32, index: u32) -> u32 {
        link + 0x12 * index
    }

    fn clear_ray_seeds(&mut self, object: u32) {
        self.set_u8(object + 0x688, 0);
        self.set_u8(object + 0x689, 0);
        self.set_u32(object + 0x680, 0);
        self.set_u32(object + 0x400, 0);
        self.set_u32(object + 0x408, 0);
        self.set_u32(object + 0x40c, 0);
        self.set_u32(object + 0x410, 0);
        self.set_u8(object + 0x68b, 0);
        self.set_u8(object + 0x68c, 0);
        self.set_u8(object + 0x68d, 0);
        self.set_u8(object + 0x68e, 0);
    }

    fn ray_vectors(&self, object: u32) -> (u32, u32) {
        (object, object + 0x10)
    }

    fn clear_ray(&mut self, object: u32) {
        self.set_u32(object + 0x400, 0);
        self.set_u32(object + 0x408, 0);
        self.set_u32(object + 0x40c, 0);
        self.set_u8(object + 0x68b, 0);
        self.set_u8(object + 0x68d, 0);
        self.set_u32(object + 0x680, 0);
    }

    fn store_surface_record(&mut self, out: u32, record: &SurfaceRecord) {
        record.point.store(self, out);
        record.normal.store(self, out + 0x10);
        self.set_f32(out + 0x1c, record.plane_offset);
        self.set_f32(out + 0x20, record.channels[0]);
        self.set_f32(out + 0x24, record.channels[1]);
        self.set_u32(out + 0x28, record.surfaces[0]);
        self.set_u32(out + 0x2c, record.surfaces[1]);
        self.set_f32(out + 0x30, record.t);
        self.set_u32(out + 0x34, record.flags[0]);
        self.set_u32(out + 0x38, record.flags[1]);
    }

    fn ray_hit(&self, hit: u32) -> RayHit {
        RayHit {
            normal: Vec3::load(self, hit + 0xc),
            face: self.u32(hit + 0x18),
            table: self.u32(hit + 0x1c),
            t: self.f32(hit + 0x20),
            u: self.f32(hit + 0x24),
            v: self.f32(hit + 0x28),
        }
    }

    fn store_ray_hit(&mut self, hit: u32, value: &RayHit) {
        value.normal.store(self, hit + 0xc);
        self.set_f32(hit + 0x20, value.t);
        self.set_f32(hit + 0x24, value.u);
        self.set_f32(hit + 0x28, value.v);
        self.set_u32(hit + 0x1c, value.table);
        self.set_u32(hit + 0x18, value.face);
    }

    fn ray_hit_t(&self, hit: u32) -> f32 {
        self.f32(hit + 0x20)
    }

    fn set_ray_hit_t(&mut self, hit: u32, t: f32) {
        self.set_f32(hit + 0x20, t);
    }

    fn store_ray_hit_normal(&mut self, hit: u32, normal: Vec3) {
        normal.store(self, hit + 0xc);
    }

    fn wall_root(&self, wall: u32) -> u32 {
        wall + 0x64
    }

    fn wall_children(&self, link: u32) -> [u32; 2] {
        [link, link + 0x18]
    }

    fn clear_collector(&mut self, collector: u32) {
        self.set_u32(collector + HITS_COUNT, 0);
    }

    fn collector_count(&self, collector: u32) -> u32 {
        self.u32(collector + HITS_COUNT)
    }

    fn collector_push(&mut self, collector: u32, node: u32) {
        let count = self.u32(collector + HITS_COUNT);
        self.set_u32(collector + count * 4, node);
        self.set_u32(collector + HITS_COUNT, count + 1);
    }

    fn collector_leaf(&self, collector: u32, index: u32) -> u32 {
        self.u32(collector + 4 * index)
    }

    fn wall_latch(&self, wall: u32) -> u32 {
        self.u32(wall + WALL_LATCH)
    }

    fn set_wall_latch(&mut self, wall: u32, value: u32) {
        self.set_u32(wall + WALL_LATCH, value);
    }

    fn wall_leaves(&self, wall: u32) -> u32 {
        wall + WALL_LEAVES
    }

    fn store_probe_point(&mut self, at: u32, [x, y]: [u32; 2]) {
        self.set_u32(at, x);
        self.set_u32(at + 4, y);
    }

    fn wall_mesh(&self, wall: u32) -> u32 {
        self.u32(wall + WALL_MESH)
    }

    fn penetration_emitter(&self) -> u32 {
        self.u32(SIGNAL_MANAGER) + PENETRATION_EMITTER
    }

    fn store_wall_crossing(&mut self, out: u32, wall: u32, hit: &EdgeCross) {
        for (k, v) in hit.point.into_iter().enumerate() {
            self.set_f32(out + 4 * k as u32, v);
        }
        self.set_f32(out + 0x10, hit.normal[0]);
        self.set_f32(out + 0x14, hit.normal[1]);
        self.set_f32(out + 0x18, 0.0);
        self.set_f32(out + 0x1c, hit.offset);
        self.set_f32(out + 0x34, hit.t);
        self.set_u32(out + 0x38, wall);
    }

    fn body_bounds(&self, body: u32) -> (Vec4, Vec4) {
        let bounds = Body::new(body).bounds(self);
        (bounds.lower, bounds.upper)
    }
}
