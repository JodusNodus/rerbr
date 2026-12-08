//! The collision entry: the sphere and box tests and the cell walk that collects contacts, generic over the store.

use super::layout;
use super::layout::entry::{collect_frame, COMPOSE, PAIR_WALK};
use super::obb::{self, ObbFrame};
use super::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};

/// A separated sphere writes nothing. Otherwise the contact at `index` takes the sphere as its input, then its
/// depth, position, cleared kind, and normal.
pub fn sphere_box<S: CollisionStore>(store: &mut S, object: u32, sphere_at: u32, index_at: u32) -> u32 {
    let frame: ObbFrame = store.obb_frame(object);
    let (sphere, radius) = store.sphere_input(sphere_at);
    if !obb::sphere_overlaps(&frame, sphere, radius) {
        return 0;
    }

    let index = store.u32(index_at);
    let fields = obb::sphere_contact(&frame, sphere, radius, store.contact_normal_w(object, index));
    store.store_sphere_contact(object, index, sphere, &fields);
    1
}

/// The second vector of the box test's input at `vector_at`: the lengths of the other box's three axes, its half
/// extents (the collector stores them there; the w lane stays as the frame held it).
pub fn set_obb_extents<S: CollisionStore>(store: &mut S, vector_at: u32, lengths: [f32; 3]) {
    for (at, length) in (layout::obb_input_extents(vector_at)..).step_by(4).zip(lengths) {
        store.set_f32(at, length);
    }
}

/// A separated pair writes nothing. Otherwise the contact at `index` takes its depth, the input vector, the
/// position (the position's w lane is kept), the metric, and the normal.
pub fn obb_test<S: CollisionStore>(store: &mut S, object: u32, vector_at: u32, index_at: u32) -> u32 {
    let frame = store.obb_frame(object);
    let [a, b, c, d, e] = store.obb_input(vector_at);
    if !obb::obb_overlaps(&frame, a, b, c, d, e) {
        return 0;
    }

    let index = store.u32(index_at);
    let fields = obb::obb_contact(&frame, a, b, store.contact_normal_w(object, index));
    store.store_obb_contact(object, index, a, &fields);
    1
}

/// The calls of [`collect`], as values. The implementation holds the collect's entry esp and places each call where
/// the original makes it.
pub trait CollectHost {
    /// The body's collision grid (its slot `GRID_SLOT`), or 0.
    fn collision_grid(&mut self, owner: u32) -> u32;
    /// The receiver of the body's transforms (its slot `TRANSFORM_SLOT`).
    fn transform_receiver(&mut self, owner: u32) -> u32;
    /// A transform of the entry's own frame through `body`'s receiver, heap to heap: `target` (`COMPOSE` or
    /// `PAIR_WALK`) of `from` to `to`.
    fn transform_entry(&mut self, target: u32, body: u32, from: u32, matrix: u32, to: u32);
    /// The shape's position at `hit`, transformed (`COMPOSE`).
    fn transform_shape(&mut self, receiver: u32, hit: u32, matrix: u32) -> Vec4;
    /// The box's scaled axis `axis` (0 to 2), transformed (`PAIR_WALK`).
    fn transform_scaled(&mut self, receiver: u32, axis: usize, scaled: Vec4, matrix: u32) -> Vec4;
    /// The cell query over the box `lo`..`hi`: the four list heads, in order.
    fn query_cells(&mut self, lo: Vec3, hi: Vec3) -> [u32; 4];
    /// The length of `vector`'s x, y and z.
    fn length(&mut self, vector: Vec4) -> f32;
}

/// Transforms the query box, traverses its four grid buckets, and collects box/sphere contacts. The body transforms,
/// the body virtuals, and the grid selector stay explicit host calls.
pub fn collect<S: CollisionStore>(
    store: &mut S,
    frame: u32,
    object: u32,
    body: u32,
    list_out: u32,
    count_out: u32,
    host: &mut impl CollectHost,
) -> u32 {
    // The box and the sphere the tests read are frame words: a callee's free stack is below the frame, so they keep
    // across the calls.
    let f = collect_frame(frame);
    let (box_at, sphere_at) = (f.box_input, f.sphere_input);
    let matrix = store.collide_matrix();
    let entry = store.entry_frame(object);

    store.set_u32(count_out, 0);
    if host.collision_grid(body) == 0 {
        return 0;
    }

    host.transform_entry(COMPOSE, body, entry.centre_in, matrix, entry.centre_out);
    for axis in 0..3 {
        host.transform_entry(PAIR_WALK, body, entry.axes_in[axis], matrix, entry.axes_out[axis]);
    }

    let [x, y, z] = store.entry_centre(object);
    let lo = Vec3 { x: x - 0.1, y: y - 0.1, z: z - 0.1 };
    let hi = Vec3 { x: x + 0.1, y: y + 0.1, z: z + 0.1 };
    for cell in host.query_cells(lo, hi) {
        if store.u32(count_out) > 7 {
            break;
        }
        let mut node = if cell == 0 { 0 } else { store.cell_first(cell) };
        while node != 0 && store.u32(count_out) < 8 {
            let owner = store.node_owner(node);
            let collision = host.collision_grid(owner);
            if collision != 0 {
                let hit = store.collision_shape(collision);
                if hit != 0 {
                    let receiver = host.transform_receiver(owner);
                    let position = host.transform_shape(receiver, hit, matrix);
                    let contact = if !store.collision_is_sphere(collision) {
                        store.store_vec4(box_at, position);
                        let axes = [0u32, 1, 2].map(|axis| {
                            let scaled = store.shape_axis(hit, axis).scale(store.shape_extent(hit, axis));
                            host.transform_scaled(receiver, axis as usize, scaled, matrix)
                        });
                        let lengths = axes.map(|axis| host.length(axis));
                        set_obb_extents(store, box_at, lengths);
                        for ((at, axis), length) in f.axes.into_iter().zip(axes).zip(lengths) {
                            store.store_vec4(at, axis.scale(1.0 / length));
                        }
                        obb_test(store, object, box_at, count_out) != 0
                    } else {
                        store.store_vec4(sphere_at, position);
                        let radius = store.shape_extent(hit, 0);
                        store.set_f32(layout::sphere_input_radius(sphere_at), radius);
                        sphere_box(store, object, sphere_at, count_out) != 0
                    };
                    if contact {
                        let output = store.u32(count_out);
                        let tag = store.collision_tag(collision);
                        store.store_contact_tag(object, output, tag);
                        store.set_u32(count_out, output.wrapping_add(1));
                    }
                }
            }
            node = store.node_next(node);
        }
    }

    let list = store.contact_list(object);
    store.set_u32(list_out, list);
    u32::from(store.u32(count_out) != 0)
}
