//! The contact manifold of two convex hulls (props against props, a prop against the car's hull; the fixed scenery is
//! the sample points' own): the separating axis test over both hulls' face normals and the cross products of their
//! edges, then the face contact's support polygon (the incident face clipped to the reference face's side planes) or the
//! edge contact's one point. The standard construction (Gregorius, "The Separating Axis Test between convex polyhedra",
//! GDC 2013, and "Robust contact creation for physics simulations", GDC 2015; Catto's Box2D `b2CollidePolygons` and
//! Bullet's box-box): a box resting yawed on another stands on the two faces' overlap polygon, which the hulls'
//! vertices alone do not give (corners outside the other's footprint are no contact, the other's corners under the
//! first's overhang are inside by a hair or not).

use glam::Vec3;

use crate::find::{Contact, Source};
use crate::scenery::Hull;

/// An edge axis wins over the best face axis only when its overlap is under this fraction of the face's, less
/// [`ABSOLUTE`] (Gregorius's `0.95` and an absolute slack; faces are the stabler manifold, so an edge must be clearly
/// shallower). A setting of ours after his; it must stay under 1.
const RELATIVE: f32 = 0.95;
/// The absolute slack of that rule and of the choice between the two hulls' faces, m (a setting of ours).
const ABSOLUTE: f32 = 1e-4;
/// Two edges whose cross product is under this sine of the angle between them are parallel: no edge axis (a face axis
/// covers them; the solver's setting).
const PARALLEL: f32 = 1e-3;
/// A vertex within this of a plane is on it (as [`Hull::of`] decides it), m (the solver's setting).
const ON_PLANE: f32 = 1e-3;
/// The most points a face contact keeps (Bullet's and ODE's four, G).
const POINTS: usize = 4;
/// Clipped points above the reference face by more than this are not in contact, m (a setting of ours, for rounding).
const REACH: f32 = 1e-5;

/// The least and greatest of `n·v` over the hull's vertices.
fn span(h: &Hull, n: Vec3) -> (f32, f32) {
    h.vertices.iter().fold((f32::MAX, f32::MIN), |(l, u), v| (l.min(n.dot(*v)), u.max(n.dot(*v))))
}

/// The least overlap of `a` and `b` along `n` or `-n` (the one it is smaller along), and that axis oriented so that
/// pushing `a` along it clears them.
fn overlap(a: &Hull, b: &Hull, n: Vec3) -> (f32, Vec3) {
    let ((a_low, a_high), (b_low, b_high)) = (span(a, n), span(b, n));
    let (up, down) = (b_high - a_low, a_high - b_low);
    if up <= down {
        (up, n)
    } else {
        (down, -n)
    }
}

/// The contacts between the hull `a`, which is pushed along their normals, and `b` (the other way): none if they are
/// apart, else the support polygon of a face contact (each point as deep as it is under the reference face) or the one
/// point of an edge contact, all along one normal. `source` is what `b` is.
pub(crate) fn manifold(a: &Hull, b: &Hull, source: Source) -> Vec<Contact> {
    if !(a.low.cmple(b.high).all() && a.high.cmpge(b.low).all()) {
        return Vec::new();
    }
    // The faces: each hull's own plane the other reaches over by the least. Along `b`'s the push on `a` is its normal,
    // along `a`'s it is the opposite (`a`'s high side against `b`'s low).
    let best_face = |from: &Hull, to: &Hull| -> Option<(f32, usize)> {
        let mut best: Option<(f32, usize)> = None;
        for (k, &(n, _)) in from.planes.iter().enumerate() {
            let o = span(from, n).1 - span(to, n).0;
            if o <= 0.0 {
                return None;
            }
            if best.is_none_or(|(m, _)| o < m) {
                best = Some((o, k));
            }
        }
        best
    };
    let (Some((o_b, face_b)), Some((o_a, face_a))) = (best_face(b, a), best_face(a, b)) else {
        return Vec::new();
    };
    // `b`'s face on a tie: the choice must not flicker between steps.
    let (o_face, reference_is_b) = if o_a < RELATIVE * o_b - ABSOLUTE { (o_a, false) } else { (o_b, true) };
    // The edges: each pair's cross product, a candidate only if it clears the faces by [`RELATIVE`].
    let mut edge: Option<(f32, Vec3, (usize, usize))> = None;
    for (ia, &(a0, a1)) in a.edges.iter().enumerate() {
        let da = a.vertices[a1] - a.vertices[a0];
        for (ib, &(b0, b1)) in b.edges.iter().enumerate() {
            let db = b.vertices[b1] - b.vertices[b0];
            let axis = da.cross(db);
            let scale = da.length() * db.length();
            if scale < 1e-12 || axis.length() < PARALLEL * scale {
                continue;
            }
            let (o, n) = overlap(a, b, axis / axis.length());
            if o <= 0.0 {
                return Vec::new();
            }
            // Only the edges that are the hulls' extremes along the axis meet there (the pair is a face of the
            // Minkowski difference); the others' crossing is not the contact.
            let (a_low, b_high) = (span(a, n).0, span(b, n).1);
            if [a0, a1].iter().any(|&i| n.dot(a.vertices[i]) > a_low + ON_PLANE)
                || [b0, b1].iter().any(|&i| n.dot(b.vertices[i]) < b_high - ON_PLANE)
            {
                continue;
            }
            if edge.is_none_or(|(m, _, _)| o < m) {
                edge = Some((o, n, (ia, ib)));
            }
        }
    }
    if let Some((o, n, (ia, ib))) = edge {
        if o < RELATIVE * o_face - ABSOLUTE {
            let (a0, a1) = a.edges[ia];
            let (b0, b1) = b.edges[ib];
            let (p, q) = closest(a.vertices[a0], a.vertices[a1], b.vertices[b0], b.vertices[b1]);
            return vec![Contact::new((p + q) * 0.5, n, o, source)];
        }
    }
    face_contacts(a, b, reference_is_b, if reference_is_b { face_b } else { face_a }, source)
}

/// The face contact: the reference face `face` of `b` (or of `a`), the other hull's face most against it clipped to the
/// reference face's side planes, the points under the reference plane kept.
fn face_contacts(a: &Hull, b: &Hull, reference_is_b: bool, face: usize, source: Source) -> Vec<Contact> {
    let (reference, incident) = if reference_is_b { (b, a) } else { (a, b) };
    let (n, d) = reference.planes[face];
    // The incident face: the plane most against the reference normal.
    let Some(&(m, e)) = incident.planes.iter().min_by(|x, y| x.0.dot(n).total_cmp(&y.0.dot(n))) else {
        return Vec::new();
    };
    let mut polygon = ring(incident, m, e);
    let sides = ring(reference, n, d);
    let centre = sides.iter().copied().sum::<Vec3>() / sides.len().max(1) as f32;
    for (k, &p) in sides.iter().enumerate() {
        let q = sides[(k + 1) % sides.len()];
        let edge = q - p;
        if edge.length() < 1e-6 {
            continue;
        }
        let mut out = n.cross(edge).normalize();
        if out.dot(centre - p) > 0.0 {
            out = -out;
        }
        polygon = clip(&polygon, out, out.dot(p));
    }
    // The contacts push `a` along `n` (the reference is `b`'s) or against it (`a`'s).
    let push = if reference_is_b { n } else { -n };
    let mut out: Vec<Contact> = polygon
        .iter()
        .filter_map(|&p| {
            let depth = d - n.dot(p);
            (depth > -REACH).then(|| Contact::new(p + n * (0.5 * depth), push, depth.max(0.0), source))
        })
        .collect();
    if out.is_empty() {
        // Clipped to nothing (a rounding case): the incident hull's deepest vertex under the reference plane.
        let deepest = incident.vertices.iter().copied().min_by(|x, y| n.dot(*x).total_cmp(&n.dot(*y)));
        if let Some(p) = deepest {
            let depth = d - n.dot(p);
            if depth > 0.0 {
                out.push(Contact::new(p + n * (0.5 * depth), push, depth, source));
            }
        }
    }
    reduce(out, n)
}

/// At most [`POINTS`] of the contacts `all` (the polygon's), the ones that span the most: the deepest, the farthest from
/// it, and the two that make the largest triangles with that pair on either side (Bullet's and ODE's reduction, Box2D
/// keeps 2): a face contact of eight points makes the sequential solver rock the body, which four do not.
fn reduce(all: Vec<Contact>, n: Vec3) -> Vec<Contact> {
    if all.len() <= POINTS {
        return all;
    }
    let first = (0..all.len()).max_by(|&i, &j| all[i].depth.total_cmp(&all[j].depth)).unwrap_or(0);
    let at = |i: usize| all[i].point;
    let far = |from: usize| {
        (0..all.len())
            .filter(|&i| i != from)
            .max_by(|&i, &j| (at(i) - at(from)).length_squared().total_cmp(&(at(j) - at(from)).length_squared()))
    };
    let Some(second) = far(first) else { return all };
    // Twice the signed area of the triangle (first, second, i) about the face normal.
    let area = |i: usize| (at(second) - at(first)).cross(at(i) - at(first)).dot(n);
    let mut keep = vec![first, second];
    for sign in [1.0f32, -1.0] {
        let best =
            (0..all.len()).filter(|i| !keep.contains(i)).max_by(|&i, &j| (sign * area(i)).total_cmp(&(sign * area(j))));
        keep.extend(best.filter(|&i| sign * area(i) > 0.0));
    }
    // A polygon all on one side of the pair (a triangle): the next farthest.
    while keep.len() < POINTS.min(all.len()) {
        let next = (0..all.len()).filter(|i| !keep.contains(i)).max_by(|&i, &j| {
            let d = |i: usize| keep.iter().map(|&k| (at(i) - at(k)).length_squared()).fold(f32::MAX, f32::min);
            d(i).total_cmp(&d(j))
        });
        match next {
            Some(i) => keep.push(i),
            None => break,
        }
    }
    keep.into_iter().map(|i| all[i]).collect()
}

/// The vertices of `hull` on the plane `n·x = d`, in order around the face.
fn ring(hull: &Hull, n: Vec3, d: f32) -> Vec<Vec3> {
    let mut on: Vec<Vec3> = hull.vertices.iter().copied().filter(|v| (n.dot(*v) - d).abs() < ON_PLANE).collect();
    if on.len() < 3 {
        return on;
    }
    let centre = on.iter().copied().sum::<Vec3>() / on.len() as f32;
    let u = (on[0] - centre).normalize_or_zero();
    let w = n.cross(u);
    on.sort_by(|p, q| {
        let angle = |v: &Vec3| libm::atan2f((*v - centre).dot(w), (*v - centre).dot(u));
        angle(p).total_cmp(&angle(q))
    });
    on
}

/// The convex `polygon` cut to the side of the plane `n·x = d` that `n·x <= d` is on (Sutherland-Hodgman).
fn clip(polygon: &[Vec3], n: Vec3, d: f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(polygon.len() + 2);
    for (k, &p) in polygon.iter().enumerate() {
        let q = polygon[(k + 1) % polygon.len()];
        let (dp, dq) = (n.dot(p) - d, n.dot(q) - d);
        if dp <= 0.0 {
            out.push(p);
        }
        if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
            out.push(p + (q - p) * (dp / (dp - dq)));
        }
    }
    out
}

/// The closest points of the segments `p0 p1` and `q0 q1` (Ericson, "Real-Time Collision Detection" 5.1.9).
fn closest(p0: Vec3, p1: Vec3, q0: Vec3, q1: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let c = d1.dot(r);
    let b = d1.dot(d2);
    let denom = a * e - b * b;
    let mut s = if denom > 1e-12 { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (p0 + d1 * s, q0 + d2 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::cube;
    use glam::{Mat3, Quat};

    fn block(at: Vec3, q: Quat) -> Hull {
        Hull::of(&cube(Vec3::ZERO, 0.3)).unwrap().moved(&Mat3::from_quat(q), at)
    }

    /// Two aligned crates overlapping by half a width: the contact is the overlap's four corners, 5 mm deep, pushing the
    /// upper crate up.
    #[test]
    fn aligned_faces_give_the_overlap_polygon() {
        let (a, b) = (block(Vec3::new(0.2, 0.0, 0.595), Quat::IDENTITY), block(Vec3::ZERO, Quat::IDENTITY));
        let c = manifold(&a, &b, Source::Prop(0));
        assert_eq!(c.len(), 4, "{c:?}");
        for c in &c {
            assert!(c.normal.z > 0.999 && (c.depth - 0.005).abs() < 1e-4, "{c:?}");
            assert!((c.point.x - -0.1).abs() < 1e-4 || (c.point.x - 0.3).abs() < 1e-4, "{c:?}");
            assert!((c.point.y.abs() - 0.3).abs() < 1e-4, "{c:?}");
        }
        // The other way round: the lower crate is pushed down.
        let c = manifold(&b, &a, Source::Prop(0));
        assert!(c.len() == 4 && c.iter().all(|c| c.normal.z < -0.999), "{c:?}");
    }

    /// A yawed crate on another: the points span the overlap polygon (the support), on both sides of its centre, which
    /// the crates' corners inside each other's footprint do not.
    #[test]
    fn a_yawed_face_is_supported_on_both_sides() {
        let (a, b) = (block(Vec3::new(0.0, 0.0, 0.595), Quat::from_rotation_z(0.4)), block(Vec3::ZERO, Quat::IDENTITY));
        let c = manifold(&a, &b, Source::Prop(0));
        assert_eq!(c.len(), 4, "{c:?}");
        assert!(c.iter().all(|c| c.normal.z > 0.999 && c.point.x.abs() < 0.3001 && c.point.y.abs() < 0.3001), "{c:?}");
        let low = c.iter().fold(Vec3::MAX, |l, c| l.min(c.point));
        let high = c.iter().fold(Vec3::MIN, |u, c| u.max(c.point));
        assert!(low.x < -0.2 && high.x > 0.2 && low.y < -0.2 && high.y > 0.15, "{low} {high}");
    }

    /// Two crates crossing edge on edge (one on its x edge, the other on its y edge): one contact at the crossing along
    /// the cross product of the edges.
    #[test]
    fn crossed_edges_give_one_point() {
        let r = std::f32::consts::FRAC_PI_4;
        let a = block(Vec3::new(0.0, 0.0, 0.3 * 2.0 * 2f32.sqrt() - 0.01), Quat::from_rotation_x(r));
        let b = block(Vec3::ZERO, Quat::from_rotation_y(r));
        let c = manifold(&a, &b, Source::Prop(0));
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].normal.z > 0.999 && (c[0].depth - 0.01).abs() < 1e-3, "{:?}", c[0]);
        assert!(c[0].point.x.abs() < 1e-3 && c[0].point.y.abs() < 1e-3, "{:?}", c[0]);
    }

    #[test]
    fn hulls_apart_have_no_contact() {
        let (a, b) = (block(Vec3::new(0.0, 0.0, 0.61), Quat::from_rotation_z(0.4)), block(Vec3::ZERO, Quat::IDENTITY));
        assert!(manifold(&a, &b, Source::Prop(0)).is_empty());
        let a = block(Vec3::new(0.0, 0.0, 0.8), Quat::from_rotation_x(0.5));
        assert!(manifold(&a, &b, Source::Prop(0)).is_empty());
    }
}
