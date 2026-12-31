//! How deep a hit crushes the body: the step's impulses on it, gathered per hit, as a crush depth over the part of the
//! body the object reaches: the whole hit when it begins ([`crate::Give::told`]), however long the body gives to it.
//!
//! A hit of normal impulse `J` on the effective mass `m` takes the energy of the closing speed `v = J / (m (1 + e))`,
//! which a structure of stiffness `k` absorbs over the depth `v sqrt(m / k)`. The stiffness goes with the width `w`
//! that meets: `k = 0.70 MN/m² (w + 0.28 m)`, the frontal barrier tests' stiffness per width
//! (`jsheld-2017-frontal-crush-stiffness-trends`, 800-1250 kg cars), its edge term set so that a 0.219 m pole gives the
//! measured 0.35 MN/m (`brown-1995-festiva-rigid-pole-tests`: 0.34-0.39). The same law stands for the sides, the rear
//! and the roof (G). [`SPRINGBACK`] of the depth comes back.

use glam::Vec3;

use crate::find::{Contact, Source};
use crate::scenery::Hull;
use crate::solve::{restitution, Body};
use crate::BodyShape;

/// The stiffness per metre of contact width, N/m² (`jsheld-2017-frontal-crush-stiffness-trends`).
const STIFFNESS: f32 = 0.70e6;
/// The width the edges add, m, set to match a 0.219 m pole (`brown-1995-festiva-rigid-pole-tests`).
pub(crate) const EDGE: f32 = 0.28;
/// The stiffness of the pole tests' hit (`brown-1995-festiva-rigid-pole-tests`, 0.219 m wide), N/m: the hit the
/// damage's thresholds are stated for.
pub const POLE_STIFFNESS: f32 = STIFFNESS * (0.219 + EDGE);
/// The crush that springs back, m: the pole tests' 0.44-0.47 m at the most against 0.39-0.42 m left
/// (`brown-1995-festiva-rigid-pole-tests`).
pub const SPRINGBACK: f32 = 0.05;
/// Contacts whose normals are within this angle's cosine are one hit (the solver's setting).
pub(crate) const SAME_HIT_COS: f32 = 0.7;

/// A face within this cosine of head-on meets the object; the others only fold (the solver's setting).
const FACING_COS: f32 = 0.5;

/// A point of the body crushed for good: where (world), how deep, m, and whether its face met the object (what is behind
/// it takes the depth) or folded beside it (a dent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crush {
    pub point: Vec3,
    pub depth: f32,
    pub met: bool,
}

/// The stiffness of the body over a contact `width` wide, N/m.
pub(crate) fn stiffness(width: f32) -> f32 {
    STIFFNESS * (width + EDGE)
}

/// What the body can meet: the ground faces of the step's query, and an object's hull and inverse mass by its source.
pub struct Objects<'a> {
    pub ground: &'a [[[f32; 3]; 3]],
    pub hull: &'a dyn Fn(Source) -> Option<(&'a Hull, f32)>,
}

/// The crush of `shape` by the step's `impulses` (the contact's index and its impulse, N s) on `body`.
pub fn crush(
    shape: &BodyShape,
    body: &Body,
    contacts: &[Contact],
    impulses: &[(usize, Vec3)],
    objects: &Objects,
) -> Vec<Crush> {
    let mut out = Vec::new();
    // The normal shares, the strongest first: each opens a hit or joins one that pushes the same way.
    let mut rows: Vec<(&Contact, f32)> =
        impulses.iter().map(|&(k, j)| (&contacts[k], j.dot(contacts[k].normal))).filter(|r| r.1 > 0.0).collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    while let Some(&(first, _)) = rows.first() {
        let (hit, rest): (Vec<_>, Vec<_>) =
            rows.into_iter().partition(|(c, _)| c.normal.dot(first.normal) > SAME_HIT_COS);
        rows = rest;
        one(shape, body, first.normal, &hit, objects, &mut out);
    }
    out
}

/// One hit along `n`: its contacts with their normal impulses.
fn one(shape: &BodyShape, body: &Body, n: Vec3, hit: &[(&Contact, f32)], objects: &Objects, out: &mut Vec<Crush>) {
    let total: f32 = hit.iter().map(|&(_, j)| j).sum();
    let centre = hit.iter().map(|&(c, j)| c.point * j).sum::<Vec3>() / total;
    // An object that moves takes its share of the closing speed.
    let given = hit.iter().filter_map(|(c, _)| (objects.hull)(c.source)).map(|(_, m)| m).fold(0.0, f32::max);
    let mass = 1.0 / (body.inverse_along(centre, n) + given);
    let depth = |width: f32| {
        let speed = total / (mass * (1.0 + restitution(total / mass)));
        speed * (mass / stiffness(width)).sqrt()
    };
    if depth(0.0) <= SPRINGBACK {
        return;
    }
    // The contact's plane is at the point the most forward along the push; the body's slab lies ahead of it along `n`,
    // the object's behind it.
    let front = hit.iter().map(|(c, _)| n.dot(c.point)).fold(f32::MAX, f32::min);
    let side = if n.z.abs() < 0.9 { n.cross(Vec3::Z).normalize() } else { n.cross(Vec3::X).normalize() };
    let across = [side, n.cross(side)];
    let car = shape.hull();
    let overlap = |reach: f32| {
        let mut own = Span::default();
        own.add_slab(&car.vertices, &car.edges, n, front + reach, across);
        let mut met = Span::default();
        for &(c, _) in hit {
            met.add(c.point, across);
            if let Some((hull, _)) = (objects.hull)(c.source) {
                met.add_slab(&hull.vertices, &hull.edges, -n, reach - front, across);
            }
        }
        if hit.iter().any(|(c, _)| matches!(c.source, Source::Ground(_))) {
            for t in objects.ground {
                let [a, b, c] = t.map(Vec3::from_array);
                if (c - a).cross(b - a).normalize_or_zero().dot(n) > SAME_HIT_COS {
                    let triangle = [a, b, c];
                    // Only a face that reaches the body's part: a far one would widen the hit.
                    let mut face = Span::default();
                    face.add_slab(&triangle, &[(0, 1), (1, 2), (2, 0)], -n, reach - front, across);
                    if face.meets(&own) {
                        met.join(&face);
                    }
                }
            }
        }
        own.common(&met)
    };
    // The width sets the depth and the depth the width: from the deepest a hit can be, it settles in a few turns.
    let mut deepest = depth(0.0);
    let mut area = overlap(deepest);
    for _ in 0..3 {
        deepest = depth(area.width());
        area = overlap(deepest);
    }
    let left = deepest - SPRINGBACK;
    if left <= 0.0 {
        return;
    }
    out.extend(hit.iter().map(|(c, _)| Crush { point: shape.facing(c.point, n).1, depth: left, met: true }));
    // The rest of the body's surface the object reaches, less deep by how far it stands back.
    out.extend((0..shape.samples()).map(|k| shape.point(k)).filter(|&p| area.holds(p, across)).filter_map(|point| {
        let depth = left - (n.dot(point) - front).max(0.0);
        let (facing, point) = shape.facing(point, n);
        (depth > 0.0).then_some(Crush { point, depth, met: facing > FACING_COS })
    }));
}

/// The extent of a set of points across the push, along two axes.
#[derive(Clone, Copy, Debug)]
struct Span {
    low: [f32; 2],
    high: [f32; 2],
}

impl Default for Span {
    fn default() -> Span {
        Span { low: [f32::MAX; 2], high: [f32::MIN; 2] }
    }
}

impl Span {
    fn add(&mut self, p: Vec3, across: [Vec3; 2]) {
        for (k, axis) in across.into_iter().enumerate() {
            self.low[k] = self.low[k].min(axis.dot(p));
            self.high[k] = self.high[k].max(axis.dot(p));
        }
    }

    /// The part of a convex body with `m·x <= d`: its vertices there and its edges' crossings of the plane.
    fn add_slab(&mut self, vertices: &[Vec3], edges: &[(usize, usize)], m: Vec3, d: f32, across: [Vec3; 2]) {
        for &v in vertices.iter().filter(|v| m.dot(**v) <= d) {
            self.add(v, across);
        }
        for &(a, b) in edges {
            let (a, b) = (vertices[a], vertices[b]);
            let (da, db) = (m.dot(a) - d, m.dot(b) - d);
            if da * db < 0.0 {
                self.add(a + (b - a) * (da / (da - db)), across);
            }
        }
    }

    fn join(&mut self, other: &Span) {
        for k in 0..2 {
            self.low[k] = self.low[k].min(other.low[k]);
            self.high[k] = self.high[k].max(other.high[k]);
        }
    }

    fn meets(&self, other: &Span) -> bool {
        (0..2).all(|k| self.low[k] <= other.high[k] && other.low[k] <= self.high[k])
    }

    fn common(&self, other: &Span) -> Span {
        Span {
            low: std::array::from_fn(|k| self.low[k].max(other.low[k])),
            high: std::array::from_fn(|k| self.high[k].min(other.high[k])),
        }
    }

    /// The width along the first axis, the level one.
    fn width(&self) -> f32 {
        (self.high[0] - self.low[0]).max(0.0)
    }

    fn holds(&self, p: Vec3, across: [Vec3; 2]) -> bool {
        (0..2).all(|k| (self.low[k]..=self.high[k]).contains(&across[k].dot(p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find::lattice;
    use crate::{find, solve, Placement, Scenery};
    use glam::Mat3;

    const MASS: f32 = 1250.0;

    /// The deepest crush and how far across the car it reaches (m) of a 1.8 m wide box driven at `speed` m/s along +x
    /// into a block `width` m wide.
    fn into_block(speed: f32, width: f32) -> (f32, f32) {
        let half = Vec3::new(2.0, 0.9, 0.6);
        let shape = BodyShape::boxed(Vec3::new(0.0, 0.0, 0.8), Mat3::IDENTITY, half).unwrap();
        // Its front stands 2 cm inside the block's face.
        let (at, size) = (Vec3::new(2.98, 0.0, 1.0), Vec3::new(1.0, width / 2.0, 2.0));
        let corners: Vec<[f32; 3]> = lattice()
            .filter(|l| l.iter().all(|v| *v != 0))
            .map(|l| (at + Vec3::from(l.map(|v| v as f32)) * size).to_array())
            .collect();
        let block = Placement { key: 0, vertices: &corners, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] };
        let scenery = Scenery::of([block]);
        let mut body = Body {
            v: Vec3::X * speed,
            w: Vec3::ZERO,
            inv_mass: 1.0 / MASS,
            inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 500.0, 1.0 / 1800.0, 1.0 / 2000.0)),
            cg: Vec3::new(0.0, 0.0, 0.8),
        };
        let before = body;
        let contacts = find(&shape, None, &[], &scenery, &[]);
        let (impulses, _) = solve(&mut body, &contacts);
        let rows: Vec<(usize, Vec3)> =
            impulses.iter().map(|&(p, j)| (contacts.iter().position(|c| c.point == p).unwrap(), j)).collect();
        let hull = |s| match s {
            Source::Hull(k) => Some((scenery.hull(k), 0.0)),
            _ => None,
        };
        let out = crush(&shape, &before, &contacts, &rows, &Objects { ground: &[], hull: &hull });
        let y = |f: fn(f32, f32) -> f32, from| out.iter().map(|c| c.point.y).fold(from, f);
        let spread = if out.is_empty() { 0.0 } else { y(f32::max, f32::MIN) - y(f32::min, f32::MAX) };
        (out.iter().map(|c| c.depth).fold(0.0, f32::max), spread)
    }

    /// The Festiva's pole test (9.5 m/s, 816 kg, 0.41 m left) by the law's scaling with mass, and a wall crushes the whole
    /// front less deep.
    #[test]
    fn a_pole_crushes_deep_and_narrow_and_a_wall_shallow_and_wide() {
        let (pole, narrow) = into_block(9.5, 0.219);
        let measured = 0.455 * (MASS / 816.0f32).sqrt() - SPRINGBACK;
        assert!((pole / measured - 1.0).abs() < 0.12, "{pole} against {measured}");
        let (wall, wide) = into_block(9.5, 10.0);
        assert!(wall < 0.65 * pole && wall > 0.4 * pole, "{wall} against {pole}");
        assert!(narrow < 0.3 && wide > 1.7, "{narrow} {wide}");
    }

    /// Twice the speed crushes about twice as deep, whatever the points that touch, and a walking-pace touch nothing.
    #[test]
    fn the_crush_goes_with_the_speed_and_springs_back_when_small() {
        for width in [0.219, 10.0] {
            let depth = |speed| into_block(speed, width).0 + SPRINGBACK;
            assert!((depth(12.0) / depth(6.0) - 2.0).abs() < 0.2, "{} {}", depth(12.0), depth(6.0));
            assert_eq!(into_block(0.5, width).0, 0.0);
        }
    }
}
