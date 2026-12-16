//! The collision entry: the sphere and box tests and the cell walk that collects contacts, generic over the store.

use super::layout::entry::{COMPOSE, PAIR_WALK};
use super::layout::EntrySlot;
use super::obb::{self, ObbFrame};
use super::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};

/// A separated sphere writes nothing. Otherwise the contact at `index` takes the sphere as its input, its depth,
/// position and normal, and a cleared factor.
pub fn sphere_box<S: CollisionStore>(
    store: &mut S,
    object: u32,
    frame: &ObbFrame,
    sphere: Vec4,
    radius: f32,
    index: u32,
) -> u32 {
    if !obb::sphere_overlaps(frame, sphere, radius) {
        return 0;
    }

    let mut slot = store.entry_slot(object, index);
    let fields = obb::sphere_contact(frame, sphere, radius, slot.normal.w);
    slot.input = sphere;
    slot.depth = fields.depth;
    slot.position = fields.position;
    slot.factor = 0.0;
    slot.normal = fields.normal;
    store.set_entry_slot(object, index, &slot);
    1
}

/// A separated pair writes nothing. Otherwise the contact at `index` takes its depth, the input vector, the
/// position (the position's w lane is kept), the metric as its factor, and the normal.
pub fn obb_test<S: CollisionStore>(store: &mut S, object: u32, frame: &ObbFrame, input: [Vec4; 5], index: u32) -> u32 {
    let [a, b, c, d, e] = input;
    if !obb::obb_overlaps(frame, a, b, c, d, e) {
        return 0;
    }

    let mut slot = store.entry_slot(object, index);
    let fields = obb::obb_contact(frame, a, b, slot.normal.w);
    slot.depth = fields.depth;
    slot.input = a;
    slot.position = fields.position.extend(slot.position.w);
    slot.factor = fields.metric;
    slot.normal = fields.normal;
    store.set_entry_slot(object, index, &slot);
    1
}

/// The calls of [`collect`], as values. The implementation holds the collect's entry esp and places each call where
/// the original makes it.
pub trait CollectHost {
    /// The body's collision grid (its slot `GRID_SLOT`), or 0.
    fn collision_grid(&mut self, owner: u32) -> u32;
    /// The receiver of the body's transforms (its slot `TRANSFORM_SLOT`).
    fn transform_receiver(&mut self, owner: u32) -> u32;
    /// A transform of the entry's own frame through `body`'s receiver: `target` (`COMPOSE` or `PAIR_WALK`) of the
    /// row `from` (the original's writes the entry's output words, which the collect alone reads).
    fn transform_entry(&mut self, target: u32, body: u32, from: Vec4, matrix: u32) -> Vec4;
    /// The shape's position at `hit`, transformed (`COMPOSE`).
    fn transform_shape(&mut self, receiver: u32, hit: u32, matrix: u32) -> Vec4;
    /// The box's scaled axis `axis` (0 to 2), transformed (`PAIR_WALK`).
    fn transform_scaled(&mut self, receiver: u32, axis: usize, scaled: Vec4, matrix: u32) -> Vec4;
    /// The cell query over the box `lo`..`hi`: the four list heads, in order.
    fn query_cells(&mut self, lo: Vec3, hi: Vec3) -> [u32; 4];
    /// The length of `vector`'s x, y and z.
    fn length(&mut self, vector: Vec4) -> f32;
}

/// Transforms the query box, traverses its four grid buckets, and collects box/sphere contacts: the object's filled
/// contact slots, `None` for none (the original's `list**` and `count*` outputs, in its caller's frame). The body
/// transforms, the body virtuals, and the grid selector stay explicit host calls.
pub fn collect<S: CollisionStore>(
    store: &mut S,
    object: u32,
    body: u32,
    host: &mut impl CollectHost,
) -> Option<Vec<EntrySlot>> {
    let matrix = store.collide_matrix();
    let entry = store.entry_frame(object);

    let mut count = 0u32;
    if host.collision_grid(body) == 0 {
        return None;
    }

    let centre = host.transform_entry(COMPOSE, body, store.vec4(entry.centre_in), matrix);
    let axes = entry.axes_in.map(|at| host.transform_entry(PAIR_WALK, body, store.vec4(at), matrix));
    let frame = ObbFrame { center: centre, extents: store.entry_extents(object), basis: axes.map(|a| [a.x, a.y, a.z]) };

    let Vec4 { x, y, z, .. } = centre;
    let lo = Vec3 { x: x - 0.1, y: y - 0.1, z: z - 0.1 };
    let hi = Vec3 { x: x + 0.1, y: y + 0.1, z: z + 0.1 };
    for cell in host.query_cells(lo, hi) {
        if count > 7 {
            break;
        }
        let mut node = if cell == 0 { 0 } else { store.cell_first(cell) };
        while node != 0 && count < 8 {
            let owner = store.node_owner(node);
            let collision = host.collision_grid(owner);
            if collision != 0 {
                let hit = store.collision_shape(collision);
                if hit != 0 {
                    let receiver = host.transform_receiver(owner);
                    let position = host.transform_shape(receiver, hit, matrix);
                    let contact = if !store.collision_is_sphere(collision) {
                        let axes = [0u32, 1, 2].map(|axis| {
                            let scaled = store.shape_axis(hit, axis).scale(store.shape_extent(hit, axis));
                            host.transform_scaled(receiver, axis as usize, scaled, matrix)
                        });
                        let lengths = axes.map(|axis| host.length(axis));
                        // The box test's input: the centre, the half extents (the w lane is not read), the unit axes.
                        let half = Vec4 { x: lengths[0], y: lengths[1], z: lengths[2], w: 0.0 };
                        let [x, y, z] = [0, 1, 2].map(|k| axes[k].scale(1.0 / lengths[k]));
                        obb_test(store, object, &frame, [position, half, x, y, z], count) != 0
                    } else {
                        let radius = store.shape_extent(hit, 0);
                        sphere_box(store, object, &frame, position, radius, count) != 0
                    };
                    if contact {
                        let tag = store.collision_tag(collision);
                        let mut slot = store.entry_slot(object, count);
                        slot.kind = slot.kind & !0xff | u32::from(tag);
                        store.set_entry_slot(object, count, &slot);
                        count += 1;
                    }
                }
            }
            node = store.node_next(node);
        }
    }

    (count != 0).then(|| (0..count).map(|k| store.entry_slot(object, k)).collect())
}
