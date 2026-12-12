//! The world's contacts for our physical car's body (contract item 5, `notes/physical-car.md` "Body contacts"): the
//! world finds where the car's collision box ([`rerbr_car_contract::BodyRead::shape`]) meets the stage and resolves
//! those contacts as impulses, which the car takes through [`CarPhysics::apply_impulse`]. The car only integrates
//! them.
//!
//! The stage's geometry is the world's, read only: the ground mesh's triangles under the box
//! ([`WorldQuery::ground_triangles`], the probe's collision tree) and the fixed scenery's collision grids (trees,
//! rocks, posts, walls placed from the `.trk` collision meshes: solids of inverse mass 0,
//! [`rbr_physics::step::read::scenery`]) as world-space convex hulls, built once at the boot pose. NGP's own solver
//! (`CollideWork`, the contact rows, events and cells on the image) is not run for our car: it would need our car as
//! a `CSolid` in the image and the world step around it. Props that move (cones, logs, signs, fence posts) are left
//! out here (they would need their own bodies stepped).
//!
//! Detection, per step after the car's: the box's 26 surface lattice points against the ground triangles (behind a
//! face, inside its prism, either shallow or having crossed it since the last step) and against the hulls (inside
//! every plane, or having crossed one since the last step); the triangles' and hulls' vertices and edges that sit
//! inside the box, pushed out through the box's nearest face. Resolution: sequential impulses on a copy of the body's
//! velocities (normal impulse non-negative, restitution above a speed, Coulomb friction, a capped velocity bias that
//! works off the penetration), then each contact's total impulse applied to the car.

use glam::{Mat3, Quat, Vec3};
use rbr_physics::step::read::SceneryObject;
use rerbr_car_contract::{CarPhysics, WorldQuery};

/// Restitution of the body against the stage, and the approach speed under which none applies (resting contacts
/// do not bounce), m/s.
const RESTITUTION: f32 = 0.2;
const BOUNCE_SPEED: f32 = 1.0;
/// Coulomb friction of the body against the stage (painted steel on tarmac, rock or bark). Guess.
const FRICTION: f32 = 0.5;
/// Penetration left alone (m), the time over which the rest is worked off (s), and the fastest it is pushed out
/// (m/s): a velocity bias independent of the step.
const SLOP: f32 = 0.005;
const PUSH_TIME: f32 = 0.05;
const PUSH_SPEED: f32 = 1.0;
/// A point behind a ground face counts as touching only this shallow (m), unless it crossed the face since the last
/// step: deeper is the other side of the ground mesh, not a contact.
const SHALLOW: f32 = 0.25;
/// Solver iterations per step.
const ITERATIONS: usize = 10;
/// The box's query margin, m.
const MARGIN: f32 = 0.1;
/// The scenery's lookup cells, m.
const CELL: f32 = 8.0;

/// A fixed convex object in world space: its outward planes (`n·x = d`), vertices and edges, and its bounds.
#[derive(Clone, Debug)]
struct Hull {
    planes: Vec<(Vec3, f32)>,
    vertices: Vec<Vec3>,
    edges: Vec<(usize, usize)>,
    low: Vec3,
    high: Vec3,
}

impl Hull {
    /// The convex hull of `points` (at most a collision grid's 30): every plane through three of them with all the
    /// others behind it. A flat set (a wall panel, a sign) is thickened 5 cm either side first.
    fn of(points: &[Vec3]) -> Option<Hull> {
        let planes = hull_planes(points);
        let points: Vec<Vec3> = if planes.is_empty() {
            let n = flat_normal(points)?;
            points.iter().flat_map(|&p| [p + n * 0.05, p - n * 0.05]).collect()
        } else {
            points.to_vec()
        };
        let planes = if planes.is_empty() { hull_planes(&points) } else { planes };
        if planes.len() < 4 {
            return None;
        }
        let on = |p: Vec3, (n, d): (Vec3, f32)| (n.dot(p) - d).abs() < 1e-3;
        let vertices: Vec<Vec3> = points.iter().copied().filter(|&p| planes.iter().any(|&pl| on(p, pl))).collect();
        let mut edges = Vec::new();
        for i in 0..vertices.len() {
            for j in i + 1..vertices.len() {
                let shared = planes.iter().filter(|&&pl| on(vertices[i], pl) && on(vertices[j], pl)).count();
                if shared >= 2 && (vertices[i] - vertices[j]).length() > 1e-3 {
                    edges.push((i, j));
                }
            }
        }
        let low = vertices.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
        let high = vertices.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
        Some(Hull { planes, vertices, edges, low, high })
    }
}

impl Hull {
    /// The hull turned by `q` and moved to `at`.
    fn moved(&self, q: Quat, at: Vec3) -> Hull {
        let vertices: Vec<Vec3> = self.vertices.iter().map(|&v| at + q * v).collect();
        let planes = self.planes.iter().map(|&(n, d)| (q * n, d + (q * n).dot(at))).collect();
        let low = vertices.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
        let high = vertices.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
        Hull { planes, vertices, edges: self.edges.clone(), low, high }
    }
}

/// The distinct outward planes of the convex hull of `points` (none for a flat or degenerate set).
fn hull_planes(points: &[Vec3]) -> Vec<(Vec3, f32)> {
    let mut planes: Vec<(Vec3, f32)> = Vec::new();
    let n = points.len();
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                let normal = (points[j] - points[i]).cross(points[k] - points[i]);
                if normal.length() < 1e-6 {
                    continue;
                }
                let normal = normal.normalize();
                for normal in [normal, -normal] {
                    let d = normal.dot(points[i]);
                    let behind = points.iter().all(|p| normal.dot(*p) - d <= 1e-4);
                    let ahead = points.iter().any(|p| normal.dot(*p) - d < -1e-3);
                    if behind && ahead && !planes.iter().any(|(m, e)| m.dot(normal) > 0.9999 && (e - d).abs() < 1e-3) {
                        planes.push((normal, d));
                    }
                }
            }
        }
    }
    planes
}

/// The normal of a flat set of points, if they span a plane.
fn flat_normal(points: &[Vec3]) -> Option<Vec3> {
    let a = *points.first()?;
    let b = points.iter().copied().max_by(|p, q| (*p - a).length().total_cmp(&(*q - a).length()))?;
    let c = points
        .iter()
        .copied()
        .max_by(|p, q| (b - a).cross(*p - a).length().total_cmp(&(b - a).cross(*q - a).length()))?;
    let n = (b - a).cross(c - a);
    (n.length() > 1e-6).then(|| n.normalize())
}

/// The stage's fixed scenery as hulls, found by 2D cells.
#[derive(Clone, Debug, Default)]
pub struct Scenery {
    hulls: Vec<Hull>,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
}

impl Scenery {
    /// The fixed objects of `objects` (inverse mass 0) as world-space hulls at their poses.
    pub fn of(objects: &[SceneryObject]) -> Scenery {
        let mut scenery = Scenery::default();
        // One hull per grid, in its own frame; each placement moves it.
        let mut local: std::collections::HashMap<u32, Option<Hull>> = std::collections::HashMap::new();
        for o in objects.iter().filter(|o| o.inverse_mass == 0.0) {
            let hull = local
                .entry(o.grid)
                .or_insert_with(|| Hull::of(&o.vertices.iter().map(|v| Vec3::from_array(*v)).collect::<Vec<_>>()));
            let Some(hull) = hull.as_ref() else { continue };
            let hull = hull.moved(Quat::from_array(o.orientation).normalize(), Vec3::from_array(o.position));
            let k = scenery.hulls.len() as u32;
            let (lo, hi) = (cell(hull.low), cell(hull.high));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    scenery.cells.entry((x, y)).or_default().push(k);
                }
            }
            scenery.hulls.push(hull);
        }
        scenery
    }

    /// How many hulls it holds.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.hulls.len()
    }

    /// The hulls whose bounds meet `low..high`, each once.
    fn near(&self, low: Vec3, high: Vec3) -> Vec<&Hull> {
        let (lo, hi) = (cell(low), cell(high));
        let mut ids: Vec<u32> = Vec::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                if let Some(list) = self.cells.get(&(x, y)) {
                    ids.extend(list);
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|k| &self.hulls[k as usize])
            .filter(|h| h.low.cmple(high).all() && h.high.cmpge(low).all())
            .collect()
    }
}

fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// The car's box in the world at one step.
#[derive(Clone, Copy, Debug)]
struct BoxWorld {
    centre: Vec3,
    axes: Mat3,
    half: Vec3,
}

impl BoxWorld {
    fn of(car: &dyn CarPhysics) -> Option<BoxWorld> {
        let body = car.body();
        let half = Vec3::from_array(body.shape.half);
        if half.min_element() <= 0.0 {
            return None;
        }
        let pose = car.pose();
        let q = Quat::from_array(pose.orientation).normalize();
        Some(BoxWorld { centre: Vec3::from_array(pose.to_world(body.shape.centre)), axes: Mat3::from_quat(q), half })
    }

    /// The lattice point `(i, j, k)` in `-1..=1`.
    fn point(&self, l: [i32; 3]) -> Vec3 {
        self.centre + self.axes * (Vec3::new(l[0] as f32, l[1] as f32, l[2] as f32) * self.half)
    }

    fn local(&self, p: Vec3) -> Vec3 {
        self.axes.transpose() * (p - self.centre)
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let reach = self.axes.abs() * self.half + Vec3::splat(MARGIN);
        (self.centre - reach, self.centre + reach)
    }

    /// For a point inside the box: the outward normal of its nearest face (world) and its depth below it; none
    /// outside.
    fn inside(&self, p: Vec3) -> Option<(Vec3, f32)> {
        let l = self.local(p);
        let gap = self.half - l.abs();
        if gap.min_element() <= 0.0 {
            return None;
        }
        let axis = if gap.x <= gap.y && gap.x <= gap.z {
            0
        } else if gap.y <= gap.z {
            1
        } else {
            2
        };
        Some((self.axes.col(axis) * l[axis].signum(), gap[axis]))
    }

    /// The part of the segment `a..b` inside the box, as its middle point; none when it misses.
    fn clip(&self, a: Vec3, b: Vec3) -> Option<Vec3> {
        let (la, lb) = (self.local(a), self.local(b));
        let d = lb - la;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for k in 0..3 {
            if d[k].abs() < 1e-9 {
                if la[k].abs() >= self.half[k] {
                    return None;
                }
                continue;
            }
            let (mut e, mut x) = ((-self.half[k] - la[k]) / d[k], (self.half[k] - la[k]) / d[k]);
            if e > x {
                std::mem::swap(&mut e, &mut x);
            }
            t0 = t0.max(e);
            t1 = t1.min(x);
            if t0 >= t1 {
                return None;
            }
        }
        Some(a + (b - a) * ((t0 + t1) * 0.5))
    }
}

/// The 26 lattice points on the box's surface (the corners, the edges' middles, the faces' centres).
fn lattice() -> impl Iterator<Item = [i32; 3]> {
    (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [i, j, k]))).filter(|l| *l != [0, 0, 0])
}

/// One contact: the point (world), the normal the car is pushed along, the depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub point: Vec3,
    pub normal: Vec3,
    pub depth: f32,
}

/// The car's contacts with the stage this step (`prev`: the box at the last step, for the crossings).
fn find(now: &BoxWorld, prev: Option<&BoxWorld>, ground: &[[[f32; 3]; 3]], hulls: &[&Hull]) -> Vec<Contact> {
    let mut out = Vec::new();
    // The box's points against the ground faces: the nearest face each is behind.
    let tris: Vec<(Vec3, Vec3, Vec3, Vec3)> = ground
        .iter()
        .filter_map(|t| {
            let [a, b, c] = t.map(Vec3::from_array);
            let n = (c - a).cross(b - a);
            (n.length() > 1e-9).then(|| (a, b, c, n.normalize()))
        })
        .collect();
    for l in lattice() {
        let p = now.point(l);
        let was = prev.map(|b| b.point(l));
        let mut best: Option<Contact> = None;
        for &(a, b, c, n) in &tris {
            let d = n.dot(p - a);
            if d >= 0.0 {
                continue;
            }
            let crossed = was.is_some_and(|w| {
                let dw = n.dot(w - a);
                dw >= 0.0 && in_triangle(w + (p - w) * (dw / (dw - d)), a, b, c, n)
            });
            if ((-d < SHALLOW && in_triangle(p, a, b, c, n)) || crossed) && best.is_none_or(|q| -d < q.depth) {
                best = Some(Contact { point: p, normal: n, depth: -d });
            }
        }
        // ... and against the hulls: the face it is least deep behind, or the face it crossed.
        for hull in hulls {
            let depths: Vec<f32> = hull.planes.iter().map(|(n, d)| n.dot(p) - d).collect();
            if depths.iter().all(|&d| d < 0.0) {
                let (k, &d) = depths.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)).expect("planes");
                let c = Contact { point: p, normal: hull.planes[k].0, depth: -d };
                if best.is_none_or(|q| c.depth < q.depth) {
                    best = Some(c);
                }
            } else if let Some(w) = was {
                if let Some((n, depth)) = crossed_hull(hull, w, p) {
                    if best.is_none_or(|q| depth < q.depth) {
                        best = Some(Contact { point: p, normal: n, depth });
                    }
                }
            }
        }
        out.extend(best);
    }
    // The stage's corners and edges inside the box, out through the box's nearest face.
    let mut inside = |p: Vec3| {
        if let Some((face, depth)) = now.inside(p) {
            out.push(Contact { point: p, normal: -face, depth });
        }
    };
    for &(a, b, c, _) in &tris {
        for p in [a, b, c] {
            inside(p);
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if let Some(m) = now.clip(p, q) {
                inside(m);
            }
        }
    }
    for hull in hulls {
        for &p in &hull.vertices {
            inside(p);
        }
        for &(i, j) in &hull.edges {
            if let Some(m) = now.clip(hull.vertices[i], hull.vertices[j]) {
                inside(m);
            }
        }
    }
    dedup(out)
}

/// Whether `p` (on or near the plane of `a b c`, normal `n`) projects inside the triangle.
fn in_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3, n: Vec3) -> bool {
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

/// The body as the solver sees it: velocities (world), inverse mass and inverse inertia (world), centre of gravity.
struct Body {
    v: Vec3,
    w: Vec3,
    inv_mass: f32,
    inv_inertia: Mat3,
    cg: Vec3,
}

impl Body {
    fn of(car: &dyn CarPhysics) -> Body {
        let body = car.body();
        let pose = car.pose();
        let r = Mat3::from_quat(Quat::from_array(pose.orientation).normalize());
        // The contract's inertia is about the forward (body -y), left (body x) and up (body z) axes.
        let [roll, pitch, yaw] = body.inertia;
        let inv_body = Mat3::from_diagonal(Vec3::new(1.0 / pitch, 1.0 / roll, 1.0 / yaw));
        let cg = Vec3::from_array(pose.to_world(body.cg));
        let w = r * Vec3::from_array(body.angular_velocity);
        // The pose's velocity is the body origin's: the centre of gravity's is it plus ω × (cg - origin).
        let v = Vec3::from_array(pose.velocity) + w.cross(cg - Vec3::from_array(pose.position));
        Body { v, w, inv_mass: 1.0 / body.mass, inv_inertia: r * inv_body * r.transpose(), cg }
    }

    fn velocity_at(&self, p: Vec3) -> Vec3 {
        self.v + self.w.cross(p - self.cg)
    }

    /// The inverse effective mass along `n` at `p`.
    fn inverse_along(&self, p: Vec3, n: Vec3) -> f32 {
        let r = p - self.cg;
        self.inv_mass + n.dot((self.inv_inertia * r.cross(n)).cross(r))
    }

    fn apply(&mut self, p: Vec3, j: Vec3) {
        self.v += j * self.inv_mass;
        self.w += self.inv_inertia * (p - self.cg).cross(j);
    }
}

/// The impulses (point, impulse, world) that resolve `contacts` on `body` (the bias is in time, not steps).
fn solve(body: &mut Body, contacts: &[Contact]) -> Vec<(Vec3, Vec3)> {
    struct Row {
        c: Contact,
        t: [Vec3; 2],
        k: [f32; 3],
        target: f32,
        j: [f32; 3],
    }
    let mut rows: Vec<Row> = contacts
        .iter()
        .map(|&c| {
            let t0 = c.normal.any_orthonormal_vector();
            let t = [t0, c.normal.cross(t0)];
            let k = [c.normal, t[0], t[1]].map(|d| {
                let inv = body.inverse_along(c.point, d);
                if inv > 0.0 {
                    1.0 / inv
                } else {
                    0.0
                }
            });
            let approach = body.velocity_at(c.point).dot(c.normal);
            let bounce = if approach < -BOUNCE_SPEED { -RESTITUTION * approach } else { 0.0 };
            let push = ((c.depth - SLOP).max(0.0) / PUSH_TIME).min(PUSH_SPEED);
            Row { c, t, k, target: bounce.max(push), j: [0.0; 3] }
        })
        .collect();
    for _ in 0..ITERATIONS {
        for row in &mut rows {
            let n = row.c.normal;
            let vn = body.velocity_at(row.c.point).dot(n);
            let total = (row.j[0] + row.k[0] * (row.target - vn)).max(0.0);
            let dj = total - row.j[0];
            row.j[0] = total;
            body.apply(row.c.point, n * dj);
            let limit = FRICTION * row.j[0];
            for a in 0..2 {
                let vt = body.velocity_at(row.c.point).dot(row.t[a]);
                let total = (row.j[1 + a] - row.k[1 + a] * vt).clamp(-limit, limit);
                let dj = total - row.j[1 + a];
                row.j[1 + a] = total;
                body.apply(row.c.point, row.t[a] * dj);
            }
        }
    }
    rows.iter()
        .map(|r| (r.c.point, r.c.normal * r.j[0] + r.t[0] * r.j[1] + r.t[1] * r.j[2]))
        .filter(|(_, j)| j.length_squared() > 0.0)
        .collect()
}

/// What a step's contacts did, for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepContacts {
    pub count: usize,
    pub deepest: f32,
    /// The total impulse's size, N s.
    pub impulse: f32,
}

/// The world's contact step for one car: the scenery, the box at the last step, and scratch.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    scenery: std::sync::Arc<Scenery>,
    prev: Option<BoxWorld>,
    ground: Vec<[[f32; 3]; 3]>,
    pub last: StepContacts,
}

impl Contacts {
    pub fn new(scenery: std::sync::Arc<Scenery>) -> Contacts {
        Contacts { scenery, ..Contacts::default() }
    }

    /// Forget the last step's box (after a placement: the car did not travel there).
    pub fn reset(&mut self) {
        self.prev = None;
        self.last = StepContacts::default();
    }

    /// Finds `car`'s contacts with `world`'s ground and the scenery after its step and applies their impulses.
    pub fn step(&mut self, car: &mut dyn CarPhysics, world: &dyn WorldQuery) -> StepContacts {
        let Some(now) = BoxWorld::of(car) else {
            self.last = StepContacts::default();
            return self.last;
        };
        // The query box covers the swept box: a crossing since the last step is found too.
        let (mut low, mut high) = now.bounds();
        if let Some(prev) = &self.prev {
            let (l, h) = prev.bounds();
            (low, high) = (low.min(l), high.max(h));
        }
        world.ground_triangles(low.to_array(), high.to_array(), &mut self.ground);
        let hulls = self.scenery.near(low, high);
        let contacts = find(&now, self.prev.as_ref(), &self.ground, &hulls);
        let mut stats = StepContacts {
            count: contacts.len(),
            deepest: contacts.iter().map(|c| c.depth).fold(0.0, f32::max),
            impulse: 0.0,
        };
        if !contacts.is_empty() {
            let mut body = Body::of(car);
            let mut total = Vec3::ZERO;
            for (at, j) in solve(&mut body, &contacts) {
                car.apply_impulse(at.to_array(), j.to_array());
                total += j;
            }
            stats.impulse = total.length();
        }
        // The box after the impulses is where it is now: the next step's crossings start here.
        self.prev = Some(now);
        self.last = stats;
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(at: Vec3, half: f32) -> Vec<Vec3> {
        lattice()
            .filter(|l| l.iter().all(|v| *v != 0))
            .map(|l| at + Vec3::new(l[0] as f32, l[1] as f32, l[2] as f32) * half)
            .collect()
    }

    #[test]
    fn a_cube_s_hull_has_six_planes_and_twelve_edges() {
        let hull = Hull::of(&cube(Vec3::new(1.0, 2.0, 3.0), 0.5)).unwrap();
        assert_eq!(hull.planes.len(), 6);
        assert_eq!(hull.vertices.len(), 8);
        assert_eq!(hull.edges.len(), 12);
    }

    #[test]
    fn a_flat_panel_is_thickened() {
        let panel = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0), Vec3::Z];
        let hull = Hull::of(&panel).unwrap();
        assert_eq!(hull.planes.len(), 6);
        assert!((hull.high.y - 0.05).abs() < 1e-6 && (hull.low.y + 0.05).abs() < 1e-6);
    }

    #[test]
    fn a_box_sunk_in_flat_ground_is_pushed_up_and_a_post_through_it_sideways() {
        let now = BoxWorld { centre: Vec3::new(0.0, 0.0, 0.45), axes: Mat3::IDENTITY, half: Vec3::new(2.0, 1.0, 0.5) };
        // Ground at z = 0 (two triangles wound so the outward normal is +z).
        let g = [
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        let tri_n = (Vec3::from_array(g[0][2]) - Vec3::from_array(g[0][0]))
            .cross(Vec3::from_array(g[0][1]) - Vec3::from_array(g[0][0]));
        assert!(tri_n.z > 0.0);
        let contacts = find(&now, None, &g, &[]);
        assert!(!contacts.is_empty());
        assert!(contacts.iter().all(|c| c.normal.z > 0.99 && (c.depth - 0.05).abs() < 1e-4), "{contacts:?}");
        // A thin post (0.1 m) standing through the box's side, away from every lattice point.
        let mut post = cube(Vec3::ZERO, 0.05);
        for p in &mut post {
            *p = Vec3::new(p.x + 1.5, p.y + 0.6, p.z * 40.0 + 1.0);
        }
        let hull = Hull::of(&post).unwrap();
        let contacts = find(&now, None, &[], &[&hull]);
        assert!(!contacts.is_empty());
        assert!(contacts.iter().all(|c| c.normal.dot(Vec3::Y) < -0.99), "{contacts:?}");
    }

    #[test]
    fn a_point_that_crossed_a_thin_hull_is_caught() {
        let wall = Hull::of(&cube(Vec3::ZERO, 0.05)).unwrap();
        let hit = crossed_hull(&wall, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.06, 0.0, 0.0));
        let (n, depth) = hit.expect("crossed");
        assert!(n.x < -0.99 && (depth - 0.11).abs() < 1e-5, "{n:?} {depth}");
        assert!(crossed_hull(&wall, Vec3::new(-1.0, 1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).is_none());
    }
}
