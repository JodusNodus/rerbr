//! The contact finder: the shape's sample points against the ground faces and the scenery's hulls, the stage's
//! corners and edges inside the shape, and the props by one separating normal.

use glam::Vec3;
use rerbr_car_contract::WorldQuery;

use crate::manifold::manifold;
use crate::scenery::{Hull, Scenery};
use crate::{BodyShape, SCENERY_FRICTION};

/// The body's sliding friction on the ground by NGP's material class (0 the fallback material, 1 gravel, 2 tarmac,
/// 3 snow, 4 rock, 5 ice on a hard surface and grass on soil): a car on its roof or side slides at tarmac 0.4
/// (static about 0.55), gravel 0.55, dry grass 0.5, snow 0.15-0.3 (`tn:warner-1983-sae830612`,
/// `mumford-1997-inverted-vehicle-drag-tests`, `jhscientific-rollover-reconstruction`). Snow takes 0.2 inside its
/// band; ice 0.1, rock and the fallback tarmac's are guesses. One Coulomb coefficient, the sliding one.
pub fn ground_friction(class: u32, on_soil: bool) -> f32 {
    match class {
        1 => 0.55,
        3 => 0.2,
        5 if on_soil => 0.5,
        5 => 0.1,
        _ => 0.4,
    }
}

/// A point behind a ground face counts as touching only this shallow (m), unless it crossed the face since the last
/// step: deeper is the other side of the ground mesh, not a contact (the solver's setting).
pub(crate) const SHALLOW: f32 = 0.25;
/// A ground face looking up more than this (its normal's z) is a floor: what is above it is outside, whichever way a point
/// came to be under it. A setting of ours: the 60 degrees past which the wheels take a face for a wall.
const FLOOR: f32 = 0.5;
/// A point keeps the side it was met at ([`held`]): a face or plane within this angle's cosine of that normal is taken
/// before a less deep one that is not (the solver's setting: a point inside a thin wall past its middle would otherwise be
/// pushed on through it, and the car pinned between the wall's two sides).
const HELD_COS: f32 = 0.7;
/// A point no deeper than this slides along what it touches, and its side goes with it, m (the solver's setting).
const MET_DEPTH: f32 = 0.03;
/// A solid's side the body reaches past by no more than this is only grazed, m ([`slide_off`]): sheet metal folds or slides
/// off so little of an edge (a car's corners are rounded over some 0.2 m, so what meets it there faces mostly aside) and
/// cannot carry the car's momentum through it. A guess: between the 1 to 3 cm two wall panels stand off each other and
/// an overlap that holds the car.
const GRAZE: f32 = 0.05;
/// How far below a ground ceiling a floor looking back up still makes the pair one road sheet (a gap no wider than a
/// coin), m. A setting of ours; the pair seen is 1.6 cm.
const SHEET_GAP: f32 = 0.05;

/// The 26 lattice points on the box's surface (the corners, the edges' middles, the faces' centres).
pub(crate) fn lattice() -> impl Iterator<Item = [i32; 3]> {
    (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [i, j, k]))).filter(|l| *l != [0, 0, 0])
}

/// One contact: the point (world), the normal the car is pushed along, the depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub point: Vec3,
    pub normal: Vec3,
    pub depth: f32,
    /// What the box met.
    pub source: Source,
    /// The Coulomb coefficient [`solve`] uses: [`SCENERY_FRICTION`] for a hull, tarmac's [`ground_friction`] for a
    /// ground face until the caller sets the face's material's ([`ground_frictions`]).
    pub friction: f32,
    /// The body pushed along the normal: the car (`None`) or a prop (its index in [`Props`]).
    pub body: Option<u32>,
    /// The body's sample point it is at (its index in the template's samples), for [`held`]; none for the stage's
    /// corners and edges inside the body and for the props' own contacts.
    pub lattice: Option<u32>,
    /// The most it pushes along the normal in this step, N s: infinite for a rigid one ([`crate::Give::limit`]).
    pub most: f32,
    /// The speed it was met at, while the body still gives to that hit, m/s; else 0.
    pub met: f32,
    /// The body only grazes the solid and is pushed off its side ([`slide_off`]): the point is held there from now on.
    pub slid: bool,
}

/// The side each of the body's sample points is held to: the normal it was pushed along when it was last shallow
/// ([`MET_DEPTH`]; none: not in contact; a point past the end: none).
pub type Held = Vec<Option<Vec3>>;

/// The sides `contacts` (one step's [`find_held`], made with `last`) hold the sample points to, for the next step. A point
/// sunk past [`MET_DEPTH`] keeps the side it was met at: by its last normal alone, a point beside a pole would go from face
/// to face round it and be pushed out at its back, the car drawn into the pole.
pub fn held(contacts: &[Contact], last: &[Option<Vec3>]) -> Held {
    let mut out: Held = Vec::new();
    for c in contacts {
        if let (Some(k), None) = (c.lattice, c.body) {
            let k = k as usize;
            if out.len() <= k {
                out.resize(k + 1, None);
            }
            let met = last.get(k).copied().flatten().filter(|_| c.depth > MET_DEPTH && !c.slid);
            out[k] = Some(met.unwrap_or(c.normal));
        }
    }
    out
}

/// How a candidate face or plane ranks for a point held to the side `held` (smaller first): one within
/// [`HELD_COS`] of it before one that is not, then the least deep.
fn rank(normal: Vec3, depth: f32, held: Option<Vec3>) -> (bool, f32) {
    (held.is_some_and(|h| normal.dot(h) < HELD_COS), depth)
}

fn before(a: (bool, f32), b: (bool, f32)) -> bool {
    a < b
}

/// What a contact is with: a ground face (its index in the query's faces), a scenery hull (its index) or a prop (its
/// index in [`Props`]), which takes the opposite impulse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Ground(u32),
    Hull(u32),
    Prop(u32),
}

impl Contact {
    pub(crate) fn new(point: Vec3, normal: Vec3, depth: f32, source: Source) -> Contact {
        let friction = match source {
            Source::Ground(_) => ground_friction(2, false),
            Source::Hull(_) | Source::Prop(_) => SCENERY_FRICTION,
        };
        let (most, met) = (f32::INFINITY, 0.0);
        Contact { point, normal, depth, source, friction, body: None, lattice: None, most, met, slid: false }
    }
}

/// Sets each ground contact's friction to the material's under its face ([`ground_friction`] of the world's class
/// there, one ray down the face's normal per face). `contacts` must come from one query's faces.
pub fn ground_frictions(contacts: &mut [Contact], world: &dyn WorldQuery) {
    let mut frictions: std::collections::HashMap<u32, f32> = std::collections::HashMap::new();
    for c in contacts {
        if let Source::Ground(face) = c.source {
            c.friction = *frictions.entry(face).or_insert_with(|| {
                let from = c.point + c.normal * 0.5;
                world.ground(from.to_array(), (-c.normal).to_array(), 1.0 + c.depth).map_or(c.friction, |hit| {
                    ground_friction(world.surface(hit.surface_tags[0]).class, hit.soil_depth > 0.0)
                })
            });
        }
    }
}

/// The bounds to query the ground and scenery over: the box now and at the last step, with the margin, and
/// [`SHEET_GAP`] more below (the floor under a ceiling is part of the road's sheet, [`shielded`]).
pub fn query_bounds(now: &BodyShape, prev: Option<&BodyShape>) -> (Vec3, Vec3) {
    let (mut low, mut high) = now.bounds();
    if let Some(prev) = prev {
        let (l, h) = prev.bounds();
        (low, high) = (low.min(l), high.max(h));
    }
    (low - Vec3::Z * SHEET_GAP, high)
}

/// The box's contacts with the `ground` faces (each `[v0, v1, v2]` with `(v2 - v0) x (v1 - v0)` outward) and the
/// `scenery` (`prev`: the box at the last step, for the crossings), and with the `props` near it ([`Props::near`])
/// this step.
pub fn find(
    now: &BodyShape,
    prev: Option<&BodyShape>,
    ground: &[[[f32; 3]; 3]],
    scenery: &Scenery,
    props: &[(u32, &Hull)],
) -> Vec<Contact> {
    find_held(now, prev, &[], ground, scenery, props)
}

/// [`find`] with the sides the sample points are held to since the last step ([`held`]): each point keeps its
/// side of a face or plane ([`HELD_COS`]).
pub fn find_held(
    now: &BodyShape,
    prev: Option<&BodyShape>,
    held: &[Option<Vec3>],
    ground: &[[[f32; 3]; 3]],
    scenery: &Scenery,
    props: &[(u32, &Hull)],
) -> Vec<Contact> {
    let (low, high) = query_bounds(now, prev);
    let hulls: Vec<(Source, &Hull)> = scenery.near(low, high).into_iter().map(|(k, h)| (Source::Hull(k), h)).collect();
    // The props, which move, along one manifold per prop (`manifold`): a prop the box swallowed in a
    // step still leaves by its shortest way out, not by whichever face each of its points is nearest.
    let mut out = Vec::new();
    if !props.is_empty() {
        let car = now.hull();
        for &(k, hull) in props {
            out.extend(manifold(&car, hull, Source::Prop(k)));
        }
    }
    // The box's points against the ground faces: the nearest face each is behind.
    let tris = faces(ground);
    let reach = reaches(&tris, SHALLOW);
    for k in 0..now.samples() {
        let p = now.point(k);
        let was = prev.filter(|b| b.samples() == now.samples()).map(|b| b.point(k));
        let h = held.get(k).copied().flatten();
        let mut best = scan(p, was, &tris, Some(&reach), SHALLOW, h, was.filter(|_| h.is_none()));
        // ... and against the hulls: the face it is least deep behind (its held side first), or the face it crossed.
        let better = |best: &Option<Contact>, n: Vec3, depth: f32| {
            best.is_none_or(|q| before(rank(n, depth, h), rank(q.normal, q.depth, h)))
        };
        for &(source, hull) in &hulls {
            if let Some((n, depth)) = inside_hull(hull, p, h) {
                if better(&best, n, depth) {
                    best = Some(Contact::new(p, n, depth, source));
                }
            } else if let Some(w) = was {
                if let Some((n, depth)) = crossed_hull(hull, w, p) {
                    if better(&best, n, depth) && !past_the_edge(now, hull, p, n) {
                        best = Some(Contact::new(p, n, depth, source));
                    }
                }
            }
        }
        let hull = |c: &Contact| hulls.iter().find(|(s, _)| *s == c.source).map(|(_, h)| *h);
        let way = was.map_or(Vec3::ZERO, |w| p - w);
        let best = best.map(|c| slide_off(now, &c, way, hull(&c), &tris).unwrap_or(c));
        out.extend(best.map(|c| Contact { lattice: Some(k as u32), ..c }));
    }
    // A ground feature inside the body can only push along a supporting normal of the terrain.
    // In particular a road seam under the nose cannot push backwards along the bumper normal.
    for &(a, b, c, _, source) in &tris {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if let Some((face, depth)) = now.inside(p) {
                if supports(&tris, p, p, -face) {
                    out.push(Contact::new(p, -face, depth, source));
                }
            }
            if let Some(m) = now.clip(p, q) {
                if let Some((face, depth)) = now.inside(m) {
                    // An edge can only push perpendicular to its tangent. Project the body's
                    // response into that plane before testing the adjoining faces.
                    let edge = q - p;
                    let n = edge.cross(edge.cross(face)).normalize_or_zero();
                    if n != Vec3::ZERO && supports(&tris, p, q, n) {
                        out.push(Contact::new(m, n, depth, source));
                    }
                }
            }
        }
    }
    let mut inside = |p: Vec3, source: Source| {
        if let Some((face, depth)) = now.inside(p) {
            out.push(Contact::new(p, -face, depth, source));
        }
    };
    for &(source, hull) in &hulls {
        for &p in &hull.vertices {
            inside(p, source);
        }
        for &(i, j) in &hull.edges {
            if let Some(m) = now.clip(hull.vertices[i], hull.vertices[j]) {
                inside(m, source);
            }
        }
    }
    dedup(out)
}

/// Every triangle incident to the vertex (a == b) or edge must lie behind its contact plane.
/// Check only features that actually penetrated. The mesh query returns shared vertices in world
/// coordinates, so exact endpoint matches preserve narrow gaps between distinct surfaces.
fn supports(tris: &[Face], a: Vec3, b: Vec3, normal: Vec3) -> bool {
    tris.iter().all(|&(p, q, r, _, _)| {
        let corners = [p, q, r];
        !corners.contains(&a)
            || !corners.contains(&b)
            || corners.iter().all(|&v| normal.dot(v - a) <= 1e-5 * (v - a).length())
    })
}

/// A ground face: its corners, its outward normal and its source.
pub(crate) type Face = (Vec3, Vec3, Vec3, Vec3, Source);

/// The `ground` faces with their normals (degenerate ones left out).
pub(crate) fn faces(ground: &[[[f32; 3]; 3]]) -> Vec<Face> {
    ground
        .iter()
        .enumerate()
        .filter_map(|(k, t)| {
            let [a, b, c] = t.map(Vec3::from_array);
            let n = (c - a).cross(b - a);
            (n.length() > 1e-9).then(|| (a, b, c, n.normalize(), Source::Ground(k as u32)))
        })
        .collect()
}

/// The point `p` (at `was` the last step, pushed along `held` then) against the ground faces: the nearest face it is
/// behind inside its prism (its held side first, [`rank`]), either under `shallow` deep with nothing of the ground in
/// between ([`shielded`]) or having crossed it since the last step.
pub(crate) fn ground_contact(
    p: Vec3,
    was: Option<Vec3>,
    tris: &[Face],
    shallow: f32,
    held: Option<Vec3>,
) -> Option<Contact> {
    scan(p, was, tris, None, shallow, held, None)
}

/// Each face's bounds grown by `shallow` and a margin for the float error of the tests below: where a point behind the
/// face, within `shallow`, inside its prism (or the line from its last place to its place crossing it) can be.
pub(crate) fn reaches(tris: &[Face], shallow: f32) -> Vec<(Vec3, Vec3)> {
    let grow = Vec3::splat(shallow + 0.01);
    tris.iter().map(|&(a, b, c, ..)| (a.min(b).min(c) - grow, a.max(b).max(c) + grow)).collect()
}

/// [`ground_contact`] over `tris`, those whose `reach` box (`reaches`) the point's and its last place's bounds miss
/// skipped: they could not have been a hit (a miss changes nothing), so the result is the same, found faster. `free` is where
/// the point was at the last step if it touched nothing there: a steep face or a ceiling it was behind then is one it comes at
/// from its back (a sheet wound the other way, the road's underside), which does not take it.
fn scan(
    p: Vec3,
    was: Option<Vec3>,
    tris: &[Face],
    reach: Option<&[(Vec3, Vec3)]>,
    shallow: f32,
    held: Option<Vec3>,
    free: Option<Vec3>,
) -> Option<Contact> {
    let (low, high) = was.map_or((p, p), |w| (p.min(w), p.max(w)));
    let mut best: Option<Contact> = None;
    for (k, &(a, b, c, n, source)) in tris.iter().enumerate() {
        if let Some(&(l, h)) = reach.map(|r| &r[k]) {
            if low.z > h.z || high.z < l.z || low.x > h.x || high.x < l.x || low.y > h.y || high.y < l.y {
                continue;
            }
        }
        let d = n.dot(p - a);
        if d >= 0.0 || best.is_some_and(|q| !before(rank(n, -d, held), rank(q.normal, q.depth, held))) {
            continue;
        }
        let crossed = was.is_some_and(|w| {
            let dw = n.dot(w - a);
            dw >= 0.0 && in_triangle(w + (p - w) * (dw / (dw - d)), a, b, c, n)
        });
        // A crossing counts even through a thin wall; not up through a ceiling over its own floor (the road's sheet).
        let hit = match crossed {
            true => n.z >= 0.0 || !shielded(p, n, -d, tris),
            false => {
                -d < shallow
                    && (n.z > FLOOR || free.is_none_or(|w| n.dot(w - a) >= 0.0))
                    && in_triangle(p, a, b, c, n)
                    && !shielded(p, n, -d, tris)
            }
        };
        if hit {
            best = Some(Contact::new(p, n, -d, source));
        }
    }
    best
}

/// Whether the way out from `p` along `n` (the outward normal of a face `depth` away that `p` is behind) passes into
/// another face from its front side first: `p` is then in front of the ground there, outside it, not inside the solid
/// behind the face. A thin wall or slab of the ground mesh (two faces back to back closer than the shallow reach) has
/// a point in front of its near side behind its far side; without this the far side pulls the point through the wall.
/// The same for a ceiling (a face looking down) with a floor within [`SHEET_GAP`] below it, looking back up at `p`: a
/// road built twice with opposite windings, the down-facing copy 1.6 cm above the up-facing one (TM_spa26_chevron).
/// A point above both is on the road, not behind the upper copy (which pushed the box down into the road); a point
/// under both is still behind the floor.
fn shielded(p: Vec3, n: Vec3, depth: f32, tris: &[Face]) -> bool {
    let reach = if n.z < 0.0 { SHEET_GAP } else { 0.0 };
    tris.iter().any(|&(a, b, c, m, _)| {
        let rate = m.dot(n);
        let ahead = m.dot(p - a);
        if rate >= -1e-6 || ahead < 0.0 {
            return false;
        }
        let t = ahead / -rate;
        t < depth + reach && in_triangle(p + n * t, a, b, c, m)
    })
}

/// For a point inside every plane of `hull`: the outward normal of the plane it is least deep behind (one within
/// [`HELD_COS`] of `held` first) and its depth.
pub(crate) fn inside_hull(hull: &Hull, p: Vec3, held: Option<Vec3>) -> Option<(Vec3, f32)> {
    let mut best: Option<(Vec3, f32)> = None;
    for &(n, d) in &hull.planes {
        let depth = d - n.dot(p);
        if depth <= 0.0 {
            return None;
        }
        if best.is_none_or(|(m, b)| before(rank(n, depth, held), rank(m, b, held))) {
            best = Some((n, depth));
        }
    }
    best
}

/// Whether two sides of a solid meet at an edge a point could be on either side of: neither the same side ([`HELD_COS`])
/// nor its back.
fn across(n: Vec3, m: Vec3) -> bool {
    (-0.5..HELD_COS).contains(&n.dot(m))
}

/// Whether the body only grazes the side `n` of a solid that its point `p` is `depth` past, having come in by the side
/// `met`: at the point, and over the little of the body that follows it in, it reaches no further than [`GRAZE`].
fn grazes(body: &BodyShape, p: Vec3, (n, depth): (Vec3, f32), met: Vec3) -> bool {
    const FOLLOWS: [f32; 4] = [0.0, 0.05, 0.1, 0.15]; // m, the solver's settings
    let reach = |back: &f32| body.goes_on(p + met * *back, -n).map(|on| depth + on - back * met.dot(n));
    depth <= GRAZE && FOLLOWS.iter().filter_map(reach).all(|r| r <= GRAZE)
}

/// The contact `c` of a point of `body` turned to the side of the solid the body only grazes ([`grazes`]), where there is one
/// round the edge from the side it was found at: a corner of the car that meets the end of a wall panel standing a
/// centimetre proud of the one before it slides along the panel and does not stop at its end. `way` is the point's since
/// the last step: a side it moves into faster than the one it was found at is the one it is meeting, not one it grazes.
/// `hull` is the solid, or it is one of the ground's `tris`.
fn slide_off(body: &BodyShape, c: &Contact, way: Vec3, hull: Option<&Hull>, tris: &[Face]) -> Option<Contact> {
    let p = c.point;
    let turned = |n: Vec3, depth: f32, source: Source| Contact { slid: true, ..Contact::new(p, n, depth, source) };
    let grazed = |n: Vec3, depth: f32| {
        depth > 0.0
            && depth < c.depth
            && across(n, c.normal)
            && way.dot(n) >= way.dot(c.normal)
            && grazes(body, p, (n, depth), c.normal)
    };
    let least = |a: &Contact, b: &Contact| a.depth.total_cmp(&b.depth);
    if let Some(hull) = hull {
        let sides = hull.planes.iter().map(|&(n, d)| (n, d - n.dot(p)));
        return sides.filter(|&(n, depth)| grazed(n, depth)).map(|(n, depth)| turned(n, depth, c.source)).min_by(least);
    }
    let Source::Ground(_) = c.source else { return None };
    tris.iter()
        .filter_map(|&(a, b, d, n, source)| {
            let depth = n.dot(a - p);
            if !grazed(n, depth) || !in_triangle(p, a, b, d, n) {
                return None;
            }
            // Round an edge that stands out: the way out by that side leads out of the ground (at a wall's foot it does not).
            let out = p + n * (depth + 0.005);
            ground_contact(out, None, tris, c.depth + 0.01, None).is_none().then(|| turned(n, depth, source))
        })
        .min_by(least)
}

/// Whether the point `p` of `body`, which went into `hull` by its side `n` and out again in one step, only cut an edge the
/// body grazes ([`grazes`]).
fn past_the_edge(body: &BodyShape, hull: &Hull, p: Vec3, n: Vec3) -> bool {
    let out = |&(m, d): &(Vec3, f32)| across(n, m) && m.dot(p) >= d && grazes(body, p, (m, d - m.dot(p)), n);
    hull.planes.iter().any(out)
}

/// Whether `p` (on or near the plane of `a b c`, normal `n`) projects inside the triangle.
pub(crate) fn in_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3, n: Vec3) -> bool {
    let side = |u: Vec3, v: Vec3| (v - u).cross(p - u).dot(n);
    let (s0, s1, s2) = (side(a, b), side(b, c), side(c, a));
    (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)
}

/// For a point that went from `was` (outside the hull) to `now` (outside again, through it): the face it entered by
/// and its depth behind it now.
fn crossed_hull(hull: &Hull, was: Vec3, now: Vec3) -> Option<(Vec3, f32)> {
    let d = now - was;
    let (mut t0, mut t1, mut entry) = (0.0f32, 1.0f32, None);
    for &(n, off) in &hull.planes {
        let (start, rate) = (n.dot(was) - off, n.dot(d));
        if rate.abs() < 1e-9 {
            if start > 0.0 {
                return None;
            }
            continue;
        }
        let t = -start / rate;
        if rate < 0.0 {
            if t > t0 {
                t0 = t;
                entry = Some(n);
            }
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return None;
        }
    }
    let n = entry?;
    let (_, off) = hull.planes.iter().copied().find(|(m, _)| *m == n)?;
    let depth = off - n.dot(now);
    (depth > 0.0).then_some((n, depth))
}

/// Contacts at one point (within a millimetre) kept once, the deepest.
fn dedup(mut contacts: Vec<Contact>) -> Vec<Contact> {
    contacts.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let mut kept: Vec<Contact> = Vec::new();
    for c in contacts {
        if !kept.iter().any(|k| (k.point - c.point).length() < 1e-3 && k.normal.dot(c.normal) > 0.99) {
            kept.push(c);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{boxed, cube, frustum, hull_at};
    use crate::{BodyShape, Placement};
    use glam::Mat3;

    /// The reach boxes only skip faces that cannot be hit: over many faces (up, down, slanted, thin) and points with
    /// and without a last place, the boxed scan finds what the plain one does.
    #[test]
    fn the_reach_boxes_do_not_change_what_a_point_finds() {
        let mut seed = 12345u32;
        let mut next = move |range: f32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * range
        };
        let mut found = 0;
        for _ in 0..40 {
            let ground: Vec<[[f32; 3]; 3]> = (0..24)
                .map(|_| {
                    let a = Vec3::new(next(8.0), next(8.0), next(1.0));
                    [a, a + Vec3::new(next(3.0), next(3.0), next(0.6)), a + Vec3::new(next(3.0), next(3.0), next(0.6))]
                        .map(|v| v.to_array())
                })
                .collect();
            let tris = faces(&ground);
            let reach = reaches(&tris, SHALLOW);
            for k in 0..200 {
                let p = Vec3::new(next(10.0), next(10.0), next(1.5));
                let was = (k % 2 == 0).then(|| p + Vec3::new(next(0.6), next(0.6), next(0.6)));
                let held = (k % 3 == 0).then_some(Vec3::Z);
                let free = was.filter(|_| k % 4 == 0);
                let plain = scan(p, was, &tris, None, SHALLOW, held, free);
                assert_eq!(scan(p, was, &tris, Some(&reach), SHALLOW, held, free), plain, "{p:?} {was:?}");
                found += usize::from(plain.is_some());
            }
        }
        assert!(found > 100, "only {found} points met a face: the test says little");
    }

    #[test]
    fn internal_road_edges_and_vertices_cannot_catch_the_nose() {
        let now = boxed(Vec3::new(0., 0., 0.45), Vec3::new(2., 1., 0.5));
        // A seam 1 cm inside the nose, closer to the front face than the floor.
        for split in [false, true] {
            let mut road = Vec::new();
            let ys: &[f32] = if split { &[-4., 0., 4.] } else { &[-4., 4.] };
            for y in ys.windows(2) {
                for (a, b) in [(-5., 1.99), (1.99, 5.)] {
                    let [p, q, r, s] = [[a, y[0], 0.], [a, y[1], 0.], [b, y[1], 0.], [b, y[0], 0.]];
                    road.extend([[p, q, r], [p, r, s]]);
                }
            }
            let contacts = find(&now, None, &road, &Scenery::default(), &[]);
            assert!(!contacts.is_empty());
            assert!(contacts.iter().all(|c| c.normal.z > 0.999), "{contacts:?}");
        }
    }

    #[test]
    fn a_box_sunk_in_flat_ground_is_pushed_up_and_a_post_through_it_sideways() {
        let now = boxed(Vec3::new(0.0, 0.0, 0.45), Vec3::new(2.0, 1.0, 0.5));
        // Ground at z = 0 (two triangles wound so the outward normal is +z).
        let g = [
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        let tri_n = (Vec3::from_array(g[0][2]) - Vec3::from_array(g[0][0]))
            .cross(Vec3::from_array(g[0][1]) - Vec3::from_array(g[0][0]));
        assert!(tri_n.z > 0.0);
        let contacts = find(&now, None, &g, &Scenery::default(), &[]);
        assert!(!contacts.is_empty());
        assert!(contacts.iter().all(|c| c.normal.z > 0.99 && (c.depth - 0.05).abs() < 1e-4), "{contacts:?}");
        // A thin post (0.1 m) standing through the box's side, away from every lattice point.
        let mut post = cube(Vec3::ZERO, 0.05);
        for p in &mut post {
            *p = Vec3::new(p.x + 1.5, p.y + 0.6, p.z * 40.0 + 1.0);
        }
        let post: Vec<[f32; 3]> = post.iter().map(|p| p.to_array()).collect();
        let placed = Placement { key: 1, vertices: &post, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] };
        let scenery = Scenery::of([placed]);
        assert_eq!(scenery.len(), 1);
        let contacts = find(&now, None, &[], &scenery, &[]);
        assert!(contacts.iter().all(|c| c.source == Source::Hull(0) && c.friction == SCENERY_FRICTION));
        assert!(!contacts.is_empty());
        assert!(contacts.iter().all(|c| c.normal.dot(Vec3::Y) < -0.99), "{contacts:?}");
    }

    /// A thin wall of the ground mesh (RSF 504 has them: two faces back to back 0.1 m apart): the box's points just in
    /// front of its near side are behind its far side within the shallow reach, and must not be pulled through it.
    /// Before, the far side's face took them and the car was pinned against the wall by both sides, vibrating.
    #[test]
    fn a_thin_ground_wall_does_not_pull_the_box_through_it() {
        // Near side at x = 0 facing -x, far side at x = 0.1 facing +x, both 20 m square (wound outward).
        let quad = |x: f32, out: f32| {
            let (lo, hi) = (-10.0f32, 10.0f32);
            let v = |y: f32, z: f32| [x, y, z];
            let (a, b, c, d) = (v(lo, lo), v(hi, lo), v(hi, hi), v(lo, hi));
            let tris = [[a, b, c], [a, c, d]];
            tris.map(|t| {
                let [p, q, r] = t.map(Vec3::from_array);
                if (r - p).cross(q - p).x * out > 0.0 {
                    t
                } else {
                    [t[0], t[2], t[1]]
                }
            })
        };
        let mut g: Vec<[[f32; 3]; 3]> = quad(0.0, -1.0).to_vec();
        g.extend(quad(0.1, 1.0));
        // The box's front face 5 cm short of the near side.
        let now = boxed(Vec3::new(-2.05, 0.0, 0.5), Vec3::new(2.0, 1.0, 0.5));
        let contacts = find(&now, None, &g, &Scenery::default(), &[]);
        assert!(contacts.iter().all(|c| c.normal.x < 0.5), "pulled through: {contacts:?}");
        // 4 cm into the near side: pushed back by it.
        let now = boxed(Vec3::new(-1.96, 0.0, 0.5), Vec3::new(2.0, 1.0, 0.5));
        let contacts = find(&now, None, &g, &Scenery::default(), &[]);
        assert!(!contacts.is_empty() && contacts.iter().all(|c| c.normal.x < -0.99), "{contacts:?}");
        // On, 7 cm in (past the wall's middle): the far side is the nearer way out, but the points keep the side they
        // were pushed out by. Without that the car went on through, pinned by both sides (RSF 504's wall by prop 198).
        let held = super::held(&contacts, &[]);
        let now = boxed(Vec3::new(-1.93, 0.0, 0.5), Vec3::new(2.0, 1.0, 0.5));
        let fresh = find(&now, None, &g, &Scenery::default(), &[]);
        assert!(fresh.iter().any(|c| c.lattice.is_some() && c.normal.x > 0.99), "the far side, unheld: {fresh:?}");
        let kept = find_held(&now, None, &held, &g, &Scenery::default(), &[]);
        let points: Vec<&Contact> = kept.iter().filter(|c| c.lattice.is_some()).collect();
        assert!(!points.is_empty() && points.iter().all(|c| c.normal.x < -0.99), "{kept:?}");
    }

    /// The back of a sheet of the ground mesh (AC's walls, a wall of one side only) does not take a point that comes at it
    /// from behind or passes by; its front stops one, on which the point then stays.
    #[test]
    fn a_ground_sheet_does_not_pull_in_what_comes_from_behind_it() {
        // At x = 0, looking along +x (the box comes from -x) or back at the box.
        let sheet = |out: f32| {
            let v = [[0.0, -10.0, -10.0], [0.0, 10.0, -10.0], [0.0, 0.0, 20.0]];
            let [p, q, r] = v.map(Vec3::from_array);
            if (r - p).cross(q - p).x * out > 0.0 {
                [v]
            } else {
                [[v[0], v[2], v[1]]]
            }
        };
        let box_at = |x: f32| boxed(Vec3::new(x - 2.0, 0.0, 0.5), Vec3::new(2.0, 1.0, 0.5));
        let mut met = [0, 0];
        for (k, out) in [1.0, -1.0].into_iter().enumerate() {
            let ground = sheet(out);
            let (mut prev, mut held) = (box_at(-0.4), Vec::new());
            for step in 1..60 {
                let now = box_at(-0.4 + 0.01 * step as f32);
                let contacts = find_held(&now, Some(&prev), &held, &ground, &Scenery::default(), &[]);
                assert!(contacts.iter().all(|c| c.normal.x < 0.0), "facing {out}, step {step}: {contacts:?}");
                met[k] += usize::from(!contacts.is_empty());
                held = super::held(&contacts, &held);
                prev = now;
            }
        }
        assert!(met[0] == 0 && met[1] > 15, "{met:?}");
    }

    /// A car's front sinking onto a pole past its middle: the points beside the pole are pushed aside or back, none on
    /// round it and out at its far side.
    #[test]
    fn a_point_sunk_beside_a_pole_keeps_the_side_it_was_met_at() {
        let v: Vec<[f32; 3]> = (0..12)
            .map(|k| (k as f32 * std::f32::consts::TAU / 12.0).sin_cos())
            .flat_map(|(s, c)| [-2.0, 2.0].map(|z| [0.15 * c, 0.15 * s, z]))
            .collect();
        let pole =
            Scenery::of([Placement { key: 1, vertices: &v, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] }]);
        let template = frustum();
        let (mut held, mut beside) = (Vec::new(), 0);
        for aside in [0.05, 0.08, 0.11, 0.13] {
            held.clear();
            for step in 0..25 {
                // The sample at the front's left corner, `aside` of the pole's middle, from its near side on.
                let now = hull_at(&template, Vec3::new(-0.9 - 0.15 + 0.01 * step as f32, 2.0 - aside, 0.5));
                let contacts = find_held(&now, None, &held, &[], &pole, &[]);
                held = super::held(&contacts, &held);
                for c in contacts.iter().filter(|c| c.lattice.is_some() && c.depth > MET_DEPTH) {
                    beside += 1;
                    assert!(c.normal.x < 0.3, "{aside} m aside, step {step}: {c:?}");
                }
            }
        }
        assert!(beside > 20, "{beside}");
    }

    /// A road built twice with opposite windings, the down-facing copy 1.6 cm above the up-facing one (TM_spa26_chevron):
    /// a box on it is on the road, not pushed down through it by the upper copy; one sunk under it is pushed up by the
    /// lower copy, and one that rose through the upper copy since the last step is not caught by it.
    #[test]
    fn a_road_sheet_with_its_copy_above_does_not_press_the_box_down() {
        let quad = |z: f32, up: bool| {
            let (lo, hi) = (-10.0f32, 10.0f32);
            let v = |x: f32, y: f32| [x, y, z];
            let (a, b, c, d) = (v(lo, lo), v(hi, lo), v(hi, hi), v(lo, hi));
            [[a, b, c], [a, c, d]].map(|t| {
                let [p, q, r] = t.map(Vec3::from_array);
                if ((r - p).cross(q - p).z > 0.0) == up {
                    t
                } else {
                    [t[0], t[2], t[1]]
                }
            })
        };
        let mut g: Vec<[[f32; 3]; 3]> = quad(0.0, true).to_vec();
        g.extend(quad(0.016, false));
        let box_at = |z: f32| boxed(Vec3::new(0.0, 0.0, z), Vec3::new(2.0, 1.0, 0.5));
        // Bottom 5 cm over the road: nothing.
        let above = find(&box_at(0.55), None, &g, &Scenery::default(), &[]);
        assert!(above.is_empty(), "{above:?}");
        // Bottom 3 cm under it: pushed up.
        let sunk = find(&box_at(0.47), None, &g, &Scenery::default(), &[]);
        assert!(!sunk.is_empty() && sunk.iter().filter(|c| c.lattice.is_some()).all(|c| c.normal.z > 0.99), "{sunk:?}");
        // Came up through the sheet in one step: nothing.
        let rose = find(&box_at(0.55), Some(&box_at(0.30)), &g, &Scenery::default(), &[]);
        assert!(rose.iter().all(|c| c.normal.z > 0.0), "{rose:?}");
    }

    #[test]
    fn a_point_that_crossed_a_thin_hull_is_caught() {
        let wall = Hull::of(&cube(Vec3::ZERO, 0.05)).unwrap();
        let hit = crossed_hull(&wall, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.06, 0.0, 0.0));
        let (n, depth) = hit.expect("crossed");
        assert!(n.x < -0.99 && (depth - 0.11).abs() < 1e-5, "{n:?} {depth}");
        assert!(crossed_hull(&wall, Vec3::new(-1.0, 1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).is_none());
    }

    /// A ground ridge along y between x = 0 and 0.9, 10 cm high at x = 0.45, over a flat road at z = 0 (wound so the
    /// normals point up).
    fn ridge() -> Vec<[[f32; 3]; 3]> {
        let (lo, hi) = (-6.0, 6.0);
        let strip = |x0: f32, z0: f32, x1: f32, z1: f32| {
            let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z).to_array();
            [[v(x0, lo, z0), v(x1, lo, z1), v(x1, hi, z1)], [v(x0, lo, z0), v(x1, hi, z1), v(x0, hi, z0)]]
        };
        let mut g: Vec<[[f32; 3]; 3]> =
            [(-9.0, 0.0, 0.0, 0.0), (0.0, 0.0, 0.45, 0.1), (0.45, 0.1, 0.9, 0.0), (0.9, 0.0, 11.0, 0.0)]
                .iter()
                .flat_map(|&(x0, z0, x1, z1)| strip(x0, z0, x1, z1))
                .collect();
        for t in &mut g {
            let [a, b, c] = t.map(Vec3::from_array);
            if (c - a).cross(b - a).z < 0.0 {
                t.swap(1, 2);
            }
        }
        g
    }

    /// A hull standing on the ground rests on it (every contact up, depth the sink), and a face resting across a ridge
    /// that falls between the box's lattice points is met by the hull's sample points as well, which the box's lattice
    /// passes over (the crest's edge inside the shape is found either way).
    #[test]
    fn a_hull_rests_on_the_ground_and_across_a_ridge() {
        let template = frustum();
        let flat = [
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        // The floor 3 cm under the road.
        let sunk = find(&hull_at(&template, Vec3::new(0.0, 0.0, 0.47)), None, &flat, &Scenery::default(), &[]);
        assert!(sunk.len() >= 4, "{sunk:?}");
        assert!(sunk.iter().all(|c| c.normal.z > 0.99 && (c.depth - 0.03).abs() < 1e-4), "{sunk:?}");
        // The floor 5 cm over the road and 5 cm under the ridge's crest at x = 0.45, which lies between the box's lattice
        // points (x = -0.9, 0, 0.9: all on the road) and over the hull's sample points.
        let over_ridge = hull_at(&template, Vec3::new(0.0, 0.0, 0.55));
        let found = find(&over_ridge, None, &ridge(), &Scenery::default(), &[]);
        assert!(!found.is_empty() && found.iter().all(|c| c.normal.z > 0.9), "{found:?}");
        assert!(
            found.iter().any(|c| c.lattice.is_some() && c.depth > 0.02),
            "a sample point meets the crest: {found:?}"
        );
        assert!(found.iter().all(|c| c.point.x > 0.0 && c.point.x < 0.9), "{found:?}");
        let boxed = BodyShape::boxed(Vec3::new(0.0, 0.0, 0.55), Mat3::IDENTITY, Vec3::new(0.9, 2.0, 0.5)).unwrap();
        let missed = find(&boxed, None, &ridge(), &Scenery::default(), &[]);
        // The box's points pass over it; only the crest's edge clipped to the box meets it.
        assert!(missed.iter().all(|c| c.lattice.is_none()), "{missed:?}");
    }
}
