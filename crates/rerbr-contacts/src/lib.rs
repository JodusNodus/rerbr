//! Body contacts (ours, contract item 5; `notes/physical-car.md` "Body contacts"): a car's collision shape (the convex
//! hull of its model's body, else a box) against the world's triangles and convex hulls, and the impulses that resolve
//! the contacts. Pure functions over plain
//! shapes: the world reads its geometry (`rbr-physics`' read side) and the glue (`rbr-standalone`'s
//! `physics/physical.rs`) hands it here and applies the impulses through `CarPhysics::apply_impulse`; this crate
//! knows no image, no stage and no car model.
//!
//! - [`find`]: the shape's sample points ([`BodyTemplate`]: a box's 26 lattice points, a hull's vertices and points on
//!   its edges and faces) against the ground triangles (behind a face, inside its prism, either shallow or having
//!   crossed it since the last step; the nearest face per point) and against the hulls (inside every plane, or having
//!   crossed one since the last step); the triangles' and hulls' vertices, and their edges clipped to the shape,
//!   inside the shape, pushed out through its nearest plane; the props by one separating normal.
//! - [`solve`]: sequential impulses on a copy of the body's velocities: a non-negative normal impulse, restitution by
//!   closing speed ([`restitution`]), Coulomb friction per contact ([`ground_friction`], [`SCENERY_FRICTION`]), and
//!   a capped velocity bias that works the penetration off in time, not in steps.
//!
//! - [`Props`] (`props`): the movable props as bodies of their own, stepped with the car's contacts in one solve.
//!
//! Material values: `notes/vehicle-dynamics-evidence.md` (source ids there); the solver's own settings are labelled
//! as such.

use glam::{Mat3, Quat, Vec3};
use rerbr_car_contract::{BodyRead, CarPose, WorldQuery};

mod body;
mod props;
pub use body::{BodyShape, BodyTemplate, SAMPLE_SPACING};
pub use props::{PropObject, PropPose, Props, PropsStats};

/// Restitution below this closing speed is 0 (m/s): resting and grazing contacts do not bounce. The solver's
/// setting, not a measurement (the measured fit starts at 1 m/s).
const BOUNCE_SPEED: f32 = 0.5;
/// The floor of [`restitution`] at high closing speed: rigid-barrier tests at 47-57 km/h give 0.11-0.19, NHTSA
/// car-to-car 0.09-0.16 (`rose-2006-restitution-crush-analysis`, `arxiv-2006-car-collision-restitution`).
const RESTITUTION_FLOOR: f32 = 0.12;
/// The body's sliding friction on the scenery (trees, rocks, posts, walls): concrete by the side-slide analogy
/// 0.3-0.4 (`tn:warner-1983-sae830612`); bark and rock are not measured there, so the upper end stands for them, a
/// guess.
pub const SCENERY_FRICTION: f32 = 0.4;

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

/// The coefficient of restitution at closing speed `v` (m/s, along the normal): the bumper-test fit
/// `0.5992 exp(-0.2508 v + 0.01934 v^2 - 0.001279 v^3)` (0.47 at 1 m/s, 0.24 at 5, 0.15 at 8;
/// `cipriani-2002-low-speed-collinear-impact`, `brach-2003-low-speed-front-rear-impacts`), floored at
/// [`RESTITUTION_FLOOR`] and held there past 8 m/s, where the cubic turns; 0 under [`BOUNCE_SPEED`]. The same curve
/// for the ground, rocks, trees and barriers (the evidence note's choice).
pub fn restitution(v: f32) -> f32 {
    if v < BOUNCE_SPEED {
        return 0.0;
    }
    let v = v.min(8.0);
    let e = 0.5992 * (-0.2508 * v + 0.01934 * v * v - 0.001279 * v * v * v).exp();
    e.max(RESTITUTION_FLOOR)
}

/// Penetration left alone (m), the time over which the rest is worked off (s), and the fastest it is pushed out
/// (m/s): a velocity bias independent of the step (the solver's settings).
const SLOP: f32 = 0.005;
const PUSH_TIME: f32 = 0.05;
const PUSH_SPEED: f32 = 1.0;
/// A point behind a ground face counts as touching only this shallow (m), unless it crossed the face since the last
/// step: deeper is the other side of the ground mesh, not a contact.
const SHALLOW: f32 = 0.25;
/// A point keeps the side it was pushed out by at the last step: a face or plane within this angle's cosine of its
/// last normal is taken before a less deep one that is not (the solver's setting: a point inside a thin wall past its
/// middle would otherwise be pushed on through it, and the car pinned between the wall's two sides).
const HELD_COS: f32 = 0.7;
/// How far below a ground ceiling a floor looking back up still makes the pair one road sheet (a gap no wider than a
/// coin), m. A guess; the pair seen is 1.6 cm.
const SHEET_GAP: f32 = 0.05;
/// Solver iterations per step (the solver's setting).
const ITERATIONS: usize = 10;
/// The box's query margin, m.
const MARGIN: f32 = 0.1;
/// The scenery's lookup cells, m.
const CELL: f32 = 8.0;

/// A fixed convex object in world space: its outward planes (`n·x = d`), vertices and edges, and its bounds.
#[derive(Clone, Debug)]
pub struct Hull {
    planes: Vec<(Vec3, f32)>,
    vertices: Vec<Vec3>,
    edges: Vec<(usize, usize)>,
    low: Vec3,
    high: Vec3,
}

impl Hull {
    /// The convex hull of `points` (at most a collision grid's 30): every plane through three of them with all the
    /// others behind it. A flat set (a wall panel, a sign) is thickened 5 cm either side first.
    pub fn of(points: &[Vec3]) -> Option<Hull> {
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
    pub fn moved(&self, q: Quat, at: Vec3) -> Hull {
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

/// One placed object: its collision mesh's vertices in its own frame (`key` names the mesh: placements of one mesh
/// share its hull) and its pose.
#[derive(Clone, Copy, Debug)]
pub struct Placement<'a> {
    pub key: u32,
    pub vertices: &'a [[f32; 3]],
    /// Orientation quaternion `[x, y, z, w]`, the object's frame to the world.
    pub orientation: [f32; 4],
    pub position: [f32; 3],
}

/// The fixed scenery as hulls, found by 2D cells.
#[derive(Clone, Debug, Default)]
pub struct Scenery {
    hulls: Vec<Hull>,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
}

impl Scenery {
    /// `objects` as world-space hulls at their poses (a mesh whose points span no volume or plane is left out).
    pub fn of<'a>(objects: impl IntoIterator<Item = Placement<'a>>) -> Scenery {
        let mut scenery = Scenery::default();
        // One hull per mesh, in its own frame; each placement moves it.
        let mut local: std::collections::HashMap<u32, Option<Hull>> = std::collections::HashMap::new();
        for o in objects {
            let hull = local
                .entry(o.key)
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
    pub fn len(&self) -> usize {
        self.hulls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hulls.is_empty()
    }

    /// The hulls whose bounds meet `low..high`, each once, with their index.
    fn near(&self, low: Vec3, high: Vec3) -> Vec<(u32, &Hull)> {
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
            .map(|k| (k, &self.hulls[k as usize]))
            .filter(|(_, h)| h.low.cmple(high).all() && h.high.cmpge(low).all())
            .collect()
    }
}

fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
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
}

/// The normal each of the body's sample points was pushed along at the last step (none: not in contact; a point
/// past the end: none).
pub type Held = Vec<Option<Vec3>>;

/// The normals `contacts` (one step's [`find_held`]) pushed the sample points along, for the next step.
pub fn held(contacts: &[Contact]) -> Held {
    let mut out: Held = Vec::new();
    for c in contacts {
        if let (Some(k), None) = (c.lattice, c.body) {
            if out.len() <= k as usize {
                out.resize(k as usize + 1, None);
            }
            out[k as usize] = Some(c.normal);
        }
    }
    out
}

/// How a candidate face or plane ranks for a point last pushed along `held` (smaller first): one within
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
    fn new(point: Vec3, normal: Vec3, depth: f32, source: Source) -> Contact {
        let friction = match source {
            Source::Ground(_) => ground_friction(2, false),
            Source::Hull(_) | Source::Prop(_) => SCENERY_FRICTION,
        };
        Contact { point, normal, depth, source, friction, body: None, lattice: None }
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

/// [`find`] with the normals the lattice points were pushed along at the last step ([`held`]): each point keeps its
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
    // The props, which move, along one separating normal a prop (`props::pierce`): a prop the box swallowed in a
    // step still leaves by its shortest way out, not by whichever face each of its points is nearest.
    let mut out = Vec::new();
    if !props.is_empty() {
        let car = now.hull();
        for &(k, hull) in props {
            out.extend(props::pierce(&car, hull, Source::Prop(k)));
        }
    }
    // The box's points against the ground faces: the nearest face each is behind.
    let tris = faces(ground);
    for k in 0..now.samples() {
        let p = now.point(k);
        let was = prev.filter(|b| b.samples() == now.samples()).map(|b| b.point(k));
        let h = held.get(k).copied().flatten();
        let mut best = ground_contact(p, was, &tris, SHALLOW, h);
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
                    if better(&best, n, depth) {
                        best = Some(Contact::new(p, n, depth, source));
                    }
                }
            }
        }
        out.extend(best.map(|c| Contact { lattice: Some(k as u32), ..c }));
    }
    // The stage's corners and edges inside the box, out through the box's nearest face.
    let mut inside = |p: Vec3, source: Source| {
        if let Some((face, depth)) = now.inside(p) {
            out.push(Contact::new(p, -face, depth, source));
        }
    };
    for &(a, b, c, _, source) in &tris {
        for p in [a, b, c] {
            inside(p, source);
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if let Some(m) = now.clip(p, q) {
                inside(m, source);
            }
        }
    }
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

/// A ground face: its corners, its outward normal and its source.
type Face = (Vec3, Vec3, Vec3, Vec3, Source);

/// The `ground` faces with their normals (degenerate ones left out).
fn faces(ground: &[[[f32; 3]; 3]]) -> Vec<Face> {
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
fn ground_contact(p: Vec3, was: Option<Vec3>, tris: &[Face], shallow: f32, held: Option<Vec3>) -> Option<Contact> {
    let mut best: Option<Contact> = None;
    for &(a, b, c, n, source) in tris {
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
            false => -d < shallow && in_triangle(p, a, b, c, n) && !shielded(p, n, -d, tris),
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
fn inside_hull(hull: &Hull, p: Vec3, held: Option<Vec3>) -> Option<(Vec3, f32)> {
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    v: Vec3,
    w: Vec3,
    inv_mass: f32,
    inv_inertia: Mat3,
    cg: Vec3,
}

impl Body {
    /// The body `body` at `pose` (the contract's reads).
    pub fn of(body: &BodyRead, pose: &CarPose) -> Body {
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

    /// Nothing that moves: the other side of a contact with the fixed world.
    const FIXED: Body = Body { v: Vec3::ZERO, w: Vec3::ZERO, inv_mass: 0.0, inv_inertia: Mat3::ZERO, cg: Vec3::ZERO };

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

/// One contact row between two of the solver's bodies: `a` is pushed along the normal, `b` (none: the fixed world)
/// the other way.
#[derive(Clone, Copy, Debug)]
struct Pair {
    a: usize,
    b: Option<usize>,
    c: Contact,
}

/// The impulses (point, impulse; world) that resolve `contacts` on `body`, which is left with the velocities they
/// give it. The bias works off the depth in time, not in steps, so the result does not depend on the step.
pub fn solve(body: &mut Body, contacts: &[Contact]) -> Vec<(Vec3, Vec3)> {
    let mut bodies = [*body];
    let pairs: Vec<Pair> = contacts.iter().map(|&c| Pair { a: 0, b: None, c }).collect();
    let out = solve_pairs(&mut bodies, &pairs);
    *body = bodies[0];
    out.into_iter().map(|(_, p, j)| (p, j)).collect()
}

/// Sequential impulses over `bodies` and the contact `pairs` between them: a non-negative normal impulse on the
/// relative velocity, restitution by the closing speed, Coulomb friction, the depth's bias. Each pair's total impulse
/// on its `a` (its `b` took the opposite), with the pair's index.
fn solve_pairs(bodies: &mut [Body], pairs: &[Pair]) -> Vec<(usize, Vec3, Vec3)> {
    struct Row {
        p: Pair,
        t: [Vec3; 2],
        k: [f32; 3],
        target: f32,
        j: [f32; 3],
    }
    let relative = |bodies: &[Body], p: &Pair| {
        let va = bodies[p.a].velocity_at(p.c.point);
        va - p.b.map_or(Vec3::ZERO, |b| bodies[b].velocity_at(p.c.point))
    };
    let mut rows: Vec<Row> = pairs
        .iter()
        .map(|&p| {
            let c = p.c;
            let t0 = c.normal.any_orthonormal_vector();
            let t = [t0, c.normal.cross(t0)];
            let other = p.b.map_or(Body::FIXED, |b| bodies[b]);
            let k = [c.normal, t[0], t[1]].map(|d| {
                let inv = bodies[p.a].inverse_along(c.point, d) + other.inverse_along(c.point, d);
                if inv > 0.0 {
                    1.0 / inv
                } else {
                    0.0
                }
            });
            let approach = relative(bodies, &p).dot(c.normal);
            let bounce = -restitution(-approach) * approach;
            let push = ((c.depth - SLOP).max(0.0) / PUSH_TIME).min(PUSH_SPEED);
            Row { p, t, k, target: bounce.max(push), j: [0.0; 3] }
        })
        .collect();
    let apply = |bodies: &mut [Body], p: &Pair, j: Vec3| {
        bodies[p.a].apply(p.c.point, j);
        if let Some(b) = p.b {
            bodies[b].apply(p.c.point, -j);
        }
    };
    for _ in 0..ITERATIONS {
        for row in &mut rows {
            let n = row.p.c.normal;
            let vn = relative(bodies, &row.p).dot(n);
            let total = (row.j[0] + row.k[0] * (row.target - vn)).max(0.0);
            let dj = total - row.j[0];
            row.j[0] = total;
            apply(bodies, &row.p, n * dj);
            let limit = row.p.c.friction * row.j[0];
            for a in 0..2 {
                let vt = relative(bodies, &row.p).dot(row.t[a]);
                let total = (row.j[1 + a] - row.k[1 + a] * vt).clamp(-limit, limit);
                let dj = total - row.j[1 + a];
                row.j[1 + a] = total;
                apply(bodies, &row.p, row.t[a] * dj);
            }
        }
    }
    rows.iter()
        .enumerate()
        .map(|(i, r)| (i, r.p.c.point, r.p.c.normal * r.j[0] + r.t[0] * r.j[1] + r.t[1] * r.j[2]))
        .filter(|(_, _, j)| j.length_squared() > 0.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// An upright box at `centre`.
    fn boxed(centre: Vec3, half: Vec3) -> BodyShape {
        BodyShape::boxed(centre, Mat3::IDENTITY, half).unwrap()
    }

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
    fn the_box_s_hull_is_its_hull() {
        let axes = Mat3::from_quat(Quat::from_rotation_z(0.3) * Quat::from_rotation_x(0.2));
        let now = BodyShape::boxed(Vec3::new(1.0, 2.0, 3.0), axes, Vec3::new(0.9, 2.0, 0.6)).unwrap();
        let fast = now.hull();
        let slow = Hull::of(&fast.vertices).unwrap();
        assert_eq!((fast.planes.len(), fast.edges.len()), (slow.planes.len(), slow.edges.len()));
        for &(n, d) in &fast.planes {
            assert!(slow.planes.iter().any(|&(m, e)| m.dot(n) > 0.9999 && (e - d).abs() < 1e-4), "{n} {d}");
        }
        assert!((fast.low - slow.low).length() < 1e-4 && (fast.high - slow.high).length() < 1e-4);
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
        let held = super::held(&contacts);
        let now = boxed(Vec3::new(-1.93, 0.0, 0.5), Vec3::new(2.0, 1.0, 0.5));
        let fresh = find(&now, None, &g, &Scenery::default(), &[]);
        assert!(fresh.iter().any(|c| c.lattice.is_some() && c.normal.x > 0.99), "the far side, unheld: {fresh:?}");
        let kept = find_held(&now, None, &held, &g, &Scenery::default(), &[]);
        let points: Vec<&Contact> = kept.iter().filter(|c| c.lattice.is_some()).collect();
        assert!(!points.is_empty() && points.iter().all(|c| c.normal.x < -0.99), "{kept:?}");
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

    /// A car-like hull about the origin: a 1.8 x 4 m floor under a 1.4 x 2.4 m roof, 1 m tall (a frustum).
    fn frustum() -> Arc<BodyTemplate> {
        let corner = |x: f32, y: f32, z: f32| [x, y, z];
        let mut v = Vec::new();
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            v.push(corner(0.9 * sx, 2.0 * sy, -0.5));
            v.push(corner(0.7 * sx, 1.2 * sy, 0.5));
        }
        Arc::new(BodyTemplate::of_hull(&v).unwrap())
    }

    fn hull_at(template: &Arc<BodyTemplate>, at: Vec3) -> BodyShape {
        BodyShape::of(
            template,
            &CarPose { position: at.to_array(), orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] },
        )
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

    /// A hull driven at a wall stops against it: the contacts' normals face back along the way it came, and the solve
    /// takes the closing speed off.
    #[test]
    fn a_hull_sliding_into_a_wall_is_stopped_by_it() {
        let template = frustum();
        // A wall 0.4 m thick at x = 1.5 to 1.9, 10 m long and 3 m tall.
        let wall: Vec<[f32; 3]> = [1.5, 1.9]
            .iter()
            .flat_map(|&x| [-5.0, 5.0].iter().flat_map(move |&y| [0.0, 3.0].map(move |z| [x, y, z])))
            .collect();
        let scenery =
            Scenery::of([Placement { key: 1, vertices: &wall, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] }]);
        // The hull's side is 0.9 wide at the floor: its centre at x = 0.7 puts the side 0.1 m into the wall. Beside it
        // (x = 0.6 gives 0) nothing touches.
        let (before, now) =
            (hull_at(&template, Vec3::new(0.4, 0.0, 1.0)), hull_at(&template, Vec3::new(0.7, 0.0, 1.0)));
        assert!(find(&hull_at(&template, Vec3::new(0.5, 0.0, 1.0)), None, &[], &scenery, &[]).is_empty());
        let contacts = find(&now, Some(&before), &[], &scenery, &[]);
        assert!(
            !contacts.is_empty() && contacts.iter().all(|c| c.normal.x < -0.99 && c.source == Source::Hull(0)),
            "{contacts:?}"
        );
        let mut body = Body {
            v: Vec3::new(5.0, 0.0, 0.0),
            w: Vec3::ZERO,
            inv_mass: 1.0 / 1200.0,
            inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0)),
            cg: Vec3::new(0.7, 0.0, 1.0),
        };
        let impulses = solve(&mut body, &contacts);
        let total: Vec3 = impulses.iter().map(|(_, j)| *j).sum();
        assert!(body.v.x < 0.0 && body.v.x > -restitution(5.0) * 5.0 - 0.2, "{}", body.v.x);
        assert!(total.x < 0.0 && (total.x / 1200.0 + 5.0 - body.v.x).abs() < 1e-3, "{total:?} {}", body.v.x);
    }

    #[test]
    fn restitution_follows_the_bumper_fit_and_its_floor() {
        assert_eq!(restitution(0.3), 0.0);
        for (v, e) in [(1.0, 0.47), (2.0, 0.39), (5.0, 0.24), (8.0, 0.15)] {
            assert!((restitution(v) - e).abs() < 0.01, "{v}: {}", restitution(v));
        }
        assert_eq!(restitution(30.0), restitution(8.0));
        assert!(restitution(30.0) >= RESTITUTION_FLOOR);
    }

    /// A body falling flat onto the ground at 3 m/s: after the solve its contact points leave at `e(3)` times the
    /// speed, the momentum changed by the sum of the impulses, and no kinetic energy was made.
    #[test]
    fn a_flat_landing_rebounds_by_the_restitution_and_loses_energy() {
        let inertia = Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0));
        let mut body = Body {
            v: Vec3::new(2.0, 0.0, -3.0),
            w: Vec3::ZERO,
            inv_mass: 1.0 / 1200.0,
            inv_inertia: inertia,
            cg: Vec3::new(0.0, 0.0, 0.5),
        };
        let before = body;
        let corners = [(-1.0, -2.0), (1.0, -2.0), (-1.0, 2.0), (1.0, 2.0)];
        let contacts: Vec<Contact> =
            corners.iter().map(|&(x, y)| Contact::new(Vec3::new(x, y, 0.0), Vec3::Z, 0.0, Source::Ground(0))).collect();
        let impulses = solve(&mut body, &contacts);
        let total: Vec3 = impulses.iter().map(|(_, j)| *j).sum();
        assert!(((body.v - before.v) / body.inv_mass - total).length() < 1e-2);
        assert!((body.v.z - restitution(3.0) * 3.0).abs() < 1e-3, "{}", body.v.z);
        // Friction: at most 0.4 of the normal impulse against the slide.
        assert!(total.x < 0.0 && -total.x <= 0.4 * total.z + 1e-3);
        let ke = |b: &Body| 0.5 * b.v.length_squared() / b.inv_mass + 0.5 * b.w.dot(b.inv_inertia.inverse() * b.w);
        assert!(ke(&body) < ke(&before));
    }
}
