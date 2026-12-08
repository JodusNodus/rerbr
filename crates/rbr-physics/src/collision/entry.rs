//! The collision entry: the sphere and box tests and the cell walk that collects contacts, generic over the store.

use super::layout;
use super::layout::entry::{collect_frame, COMPOSE, PAIR_WALK};
use super::obb::{self, ObbFrame};
use super::store::CollisionStore;
use crate::mem::Mem;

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

/// The host calls of [`collect`]. `sp` is the callee's frame pointer at the call site: the callee reads the
/// arguments pushed there, and leaves below `sp` what the caller reads back.
use crate::math::vec::{Vec3, Vec4};

/// The body's collision grid, or 0; the transform's receiver, as the original's virtual calls answer them.
/// The implementation holds the collect's entry esp and places each call where it was. The transform's extra
/// arguments (`a`, `matrix`, `c`) are left for its own call: the receiver lookup ignores them, as the original's
/// slot does.
pub trait CollectHost<S = Mem> {
    /// The body's grid (`GRID_SLOT`): direct on held state, else the host call. The entry esp being non-zero
    /// keeps the getter-direct path the original takes (its `sp != 0`).
    fn collision_grid(&mut self, store: &mut S, owner: u32) -> u32;
    /// The transform's receiver (`TRANSFORM_SLOT` on `owner`).
    fn transform_receiver(&mut self, store: &mut S, owner: u32) -> u32;
    /// The entry's transforms (centre and axes, heap to heap): `target` is `COMPOSE`/`PAIR_WALK`.
    /// The implementation holds the entry esp and places the call at the transform's stack pointer.
    fn transform_entry(&mut self, store: &mut S, target: u32, receiver: u32, a: u32, matrix: u32, c: u32);
    /// The shape's transform (`COMPOSE` with the heap `hit`): the box/sphere input, as a value.
    /// The implementation reuses the cell slots as scratch, free since the query.
    fn transform_shape(&mut self, receiver: u32, hit: u32, matrix: u32) -> Vec4;
    fn transform(&mut self, mem: &mut S, sp: u32, target: u32, this: u32, a: u32, b: u32, c: u32);
    /// The cell query over the box `lo`..`hi`, as values; the four list heads, in order.
    fn query_cells(&mut self, store: &mut S, lo: Vec3, hi: Vec3) -> [u32; 4];
    /// The length of `vector`.
    fn length(&mut self, vector: Vec4) -> f32;
}

fn transform_entry<S: CollisionStore>(
    store: &mut S,
    owner: u32,
    a: u32,
    matrix: u32,
    c: u32,
    finish: u32,
    host: &mut impl CollectHost<S>,
) {
    let receiver = host.transform_receiver(store, owner);
    host.transform_entry(store, finish, receiver, a, matrix, c);
}

fn transform<S: CollisionStore>(
    store: &mut S,
    owner: u32,
    a: u32,
    matrix: u32,
    c: u32,
    finish: u32,
    sp: u32,
    host: &mut impl CollectHost<S>,
) {
    // The receiver lookup ignores `a`, `matrix` and `c`, as the original's slot does; they are left for the
    // transform's own call.
    let receiver = host.transform_receiver(store, owner);
    host.transform(store, sp, finish, receiver, a, matrix, c);
}

fn collision_pointer<S: CollisionStore>(store: &mut S, owner: u32, host: &mut impl CollectHost<S>) -> u32 {
    host.collision_grid(store, owner)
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
    host: &mut impl CollectHost<S>,
) -> u32 {
    // The box and the sphere are frame words: a callee's free stack is below the frame, so they keep across the
    // host calls. The box's trailing words are reused for the scaled vectors and the first three transformed axes
    // before the SAT input.
    let f = collect_frame(frame);
    let (box_at, sphere_at) = (f.box_input, f.sphere_input);
    let [axis_x, axis_y, axis_z] = f.axes;
    let [scaled_x, scaled_y, scaled_z] = f.scaled;
    let matrix = store.collide_matrix();
    let entry = store.entry_frame(object);

    store.set_u32(count_out, 0);
    if collision_pointer(store, body, host) == 0 {
        return 0;
    }

    transform_entry(store, body, entry.centre_in, matrix, entry.centre_out, COMPOSE, host);
    for axis in 0..3 {
        transform_entry(store, body, entry.axes_in[axis], matrix, entry.axes_out[axis], PAIR_WALK, host);
    }

    let centre = store.entry_centre(object);
    let lo = Vec3 { x: centre[0] - 0.1, y: centre[1] - 0.1, z: centre[2] - 0.1 };
    let hi = Vec3 { x: centre[0] + 0.1, y: centre[1] + 0.1, z: centre[2] + 0.1 };
    let found = host.query_cells(store, lo, hi);

    for index in 0..4 {
        if store.u32(count_out) > 7 {
            break;
        }
        let cell = found[index];
        let mut node = if cell == 0 { 0 } else { store.cell_first(cell) };
        while node != 0 && store.u32(count_out) < 8 {
            let owner = store.node_owner(node);
            let collision = collision_pointer(store, owner, host);
            if collision != 0 {
                let hit = store.collision_shape(collision);
                if hit != 0 {
                    let contact = if !store.collision_is_sphere(collision) {
                        let receiver = host.transform_receiver(store, owner);
                        let value = host.transform_shape(receiver, hit, matrix);
                        store.store_vec4(box_at, value);
                        let scaled = store.shape_axis(hit, 0).scale(store.shape_extent(hit, 0));
                        store.store_vec4(scaled_x, scaled);
                        transform(store, owner, scaled_x, matrix, axis_x, PAIR_WALK, f.transform_sp, host);
                        let scaled = store.shape_axis(hit, 1).scale(store.shape_extent(hit, 1));
                        store.store_vec4(scaled_y, scaled);
                        transform(store, owner, scaled_y, matrix, axis_y, PAIR_WALK, f.transform_sp, host);
                        let scaled = store.shape_axis(hit, 2).scale(store.shape_extent(hit, 2));
                        store.store_vec4(scaled_z, scaled);
                        transform(store, owner, scaled_z, matrix, axis_z, PAIR_WALK, f.transform_sp, host);
                        let lengths = [
                            host.length(store.vec4(axis_x)),
                            host.length(store.vec4(axis_y)),
                            host.length(store.vec4(axis_z)),
                        ];
                        set_obb_extents(store, box_at, lengths);
                        for (vector, length) in [(axis_x, lengths[0]), (axis_y, lengths[1]), (axis_z, lengths[2])] {
                            let reciprocal = 1.0 / length;
                            for lane in 0..4 {
                                let value = store.f32(vector + lane * 4);
                                store.set_f32(vector + lane * 4, reciprocal * value);
                            }
                        }
                        obb_test(store, object, box_at, count_out) != 0
                    } else {
                        let receiver = host.transform_receiver(store, owner);
                        let value = host.transform_shape(receiver, hit, matrix);
                        store.store_vec4(sphere_at, value);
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
