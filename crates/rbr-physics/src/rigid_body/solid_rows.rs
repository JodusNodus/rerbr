//! The body's row and point calls over the store: the map of a row transform, the inverse mass, the point
//! velocity, the response and the velocity clamp.

use super::dot::{self, ResponseInput};
use super::response::ResponseHost;
use super::rows::{RowKind, RowMap};
use super::store::RigidStore;
use super::{impulse, response};
use crate::math::vec::Vec3;
use crate::rigid_body::layout::Vec4;

/// The body's map of `kind` with the pose it reads now: what a row call does to rows that are not the body's own
/// words, as a value.
pub fn row_map<S: RigidStore>(store: &S, this: u32, kind: RowKind) -> RowMap {
    match kind {
        RowKind::PointsOut => RowMap::PointsOut { matrix: store.matrix(this), origin: store.position(this) },
        RowKind::PointsIn => RowMap::PointsIn { origin: store.position(this), matrix: store.matrix_words(this) },
        RowKind::Rows => RowMap::Rows(store.row_frame(this)),
        RowKind::Rows3 => RowMap::Rows3(store.row_frame(this)),
        RowKind::StartPointsOut => {
            RowMap::StartPointsOut { orientation: store.start_orientation(this), offset: store.start_offset(this) }
        }
        RowKind::StartPointsIn => {
            RowMap::StartPointsIn { orientation: store.start_orientation(this), offset: store.start_offset(this) }
        }
        RowKind::StartRows => RowMap::StartRows(store.start_orientation(this)),
        RowKind::StartRows3 => RowMap::StartRows3(store.start_orientation(this)),
        RowKind::Fold => RowMap::Fold(store.row_frame(this)),
    }
}

/// The definition's inverse mass.
pub fn solid_inverse_mass(store: &impl RigidStore, this: u32) -> f32 {
    store.inverse_mass(this)
}

/// `(point - pos) x w + v`, the velocity of `point` (a value) on the body: three lanes, as the address form read
/// and wrote them.
pub fn point_velocity_at<S: RigidStore>(store: &S, this: u32, point: Vec4) -> crate::math::vec::Vec3 {
    let motion = store.motion(this);
    let d = point.xyz() - motion.position;
    d.cross3(motion.angular_velocity) + motion.linear_velocity
}

/// Whether the body's definition is very soft.
pub fn def_flag(store: &impl RigidStore, this: u32) -> bool {
    store.def_very_soft(this)
}

/// The dot-product response on the vectors `a`, `b`, `c`, with the slip `gate` and the two running floats `acc` (the
/// original's `e` and `f`, updated in place): their new values, with the definition's local inverse inertia diagonal
/// and inverse mass.
pub fn response_combine_at<S: RigidStore>(
    store: &mut S,
    this: u32,
    [a, b, c]: [Vec4; 3],
    gate: u32,
    acc: [f32; 2],
) -> [f32; 2] {
    let def = store.definition(this);
    let input = ResponseInput { a, b, c, inverse_inertia: def.local_inverse_inertia, inverse_mass: def.inverse_mass };
    let (f_out, e_out) = dot::response_combine(&input, gate, acc[1], acc[0]);
    [e_out, f_out]
}

/// The response at `point`: the velocity of the body there (the original writes its three lanes to the caller's
/// output; the fourth is the caller's).
pub fn solid_response<S: RigidStore>(store: &mut S, this: u32, point: Vec4, host: &mut impl ResponseHost) -> Vec3 {
    let body = store.body(this);
    response::response(&body, point, host).xyz()
}

/// Clamps the velocity along `dir` with the impulse limits: the axis and accumulator share one word, and `dir`'s
/// fourth lane is read as supplied, including any stale stack value.
pub fn clamp_velocity_along<S: RigidStore>(
    store: &mut S,
    this: u32,
    direction: Vec4,
    penetration: f32,
    mu: f32,
) -> u32 {
    let (limit, scale) = store.impulse_limits();
    let accumulator = store.linear_velocity(this);
    if let Some(updated) = impulse::contact_impulse(accumulator, direction, penetration, limit, scale, mu) {
        store.store_linear_velocity(this, updated);
    }
    store.linear_velocity_at(this)
}

/// Scales the `n` rows at `dst` by the matrix, then adds the origin to them. Returns `dst`. The matrix and origin are
/// read before the rows are written, so `dst` must not overlap them (the recorded calls never do).
pub fn scale_add_rows<S: RigidStore>(store: &mut S, this: u32, dst: u32, n: u32) -> u32 {
    let matrix = store.matrix(this);
    let origin = store.position(this);
    // Row by row, with no buffer: each row's sums are its own.
    for at in (0..n).map(|i| dst + 16 * i) {
        let mut row = [store.row(at)];
        matrix.scale_rows(&mut row);
        for lane in &mut row {
            *lane = *lane + origin;
        }
        store.store_row(at, row[0]);
    }
    dst
}
