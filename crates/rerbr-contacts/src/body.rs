//! The car's collision shape for the finder: a [`BodyTemplate`] (a convex hull in the pose's body frame and the points
//! on its surface the ground is tested at, built once) and a [`BodyShape`] (the template at one step's pose).
//!
//! The shape is the convex hull of the car model's collision body (`c_e_body`), or the guessed box where the car has no
//! model. A box is the same thing with 8 vertices and the 26 lattice points as its samples.

use std::sync::Arc;

use glam::{DVec3, Mat3, Vec3};
use rerbr_car_contract::{BodyRead, CarPose, CollisionBox};

use crate::find::lattice;
use crate::scenery::Hull;
use crate::{matrix, rotation, MARGIN};

/// The spacing of the sample points along a hull's edges and over its faces, m (a setting of ours): finer than the box
/// lattice's (a half extent, 0.6 to 2 m), so that a face resting across a ridge of the ground, or a bumper's lip on a
/// kerb, is met by a sample where the box's lattice would pass over it. Cost goes with the sample count, 255 to 317 a
/// car (Body contacts in `notes/physical-car.md`).
pub const SAMPLE_SPACING: f32 = 0.5;

/// Vertices closer than this are one (m; the solver's setting).
const MERGE: f32 = 1e-5;
/// How far in front of a face a point must be to see it while the hull is built (m): a point nearer is inside (the
/// solver's setting).
const VISIBLE: f64 = 1e-7;

/// A body's shape in the pose's body frame: the hull and the points the ground is tested at.
#[derive(Clone, Debug)]
pub struct BodyTemplate {
    hull: Hull,
    samples: Vec<Vec3>,
}

impl BodyTemplate {
    /// The box `shape` (centre and half extents in the body frame) with its 26 lattice points as samples; none for a
    /// box without extent.
    pub fn of_box(shape: &CollisionBox) -> Option<BodyTemplate> {
        let (centre, half) = (Vec3::from_array(shape.centre), Vec3::from_array(shape.half));
        if half.min_element() <= 0.0 {
            return None;
        }
        let point = |l: [i32; 3]| centre + Vec3::new(l[0] as f32, l[1] as f32, l[2] as f32) * half;
        let corners: Vec<[i32; 3]> = lattice().filter(|l| l.iter().all(|v| *v != 0)).collect();
        let vertices: Vec<Vec3> = corners.iter().map(|&l| point(l)).collect();
        let planes = (0..3)
            .flat_map(|k| {
                let n = Vec3::AXES[k];
                [(n, n.dot(centre) + half[k]), (-n, -n.dot(centre) + half[k])]
            })
            .collect();
        let mut edges = Vec::new();
        for i in 0..corners.len() {
            for j in i + 1..corners.len() {
                if (0..3).filter(|&k| corners[i][k] != corners[j][k]).count() == 1 {
                    edges.push((i, j));
                }
            }
        }
        let hull = Hull { planes, vertices, edges, low: centre - half, high: centre + half };
        Some(BodyTemplate { hull, samples: lattice().map(point).collect() })
    }

    /// The convex hull of `vertices` (body frame) with samples on its vertices, edges and faces at
    /// [`SAMPLE_SPACING`]; none for a set that spans no volume.
    pub fn of_hull(vertices: &[[f32; 3]]) -> Option<BodyTemplate> {
        BodyTemplate::of_hull_spaced(vertices, SAMPLE_SPACING)
    }

    fn of_hull_spaced(vertices: &[[f32; 3]], spacing: f32) -> Option<BodyTemplate> {
        let points = merged(vertices);
        let triangles = convex_triangles(&points)?;
        let hull = hull_of(&points, &triangles);
        let samples = surface_samples(&points, &triangles, spacing);
        Some(BodyTemplate { hull, samples })
    }

    /// The template for a body: the hull `hull` where it has one that spans a volume, else the box of the body's
    /// `shape`; none for a body with neither.
    pub fn of_body(body: &BodyRead, hull: Option<&[[f32; 3]]>) -> Option<BodyTemplate> {
        hull.and_then(BodyTemplate::of_hull).or_else(|| BodyTemplate::of_box(&body.shape))
    }

    /// How many sample points it has.
    pub fn samples(&self) -> usize {
        self.samples.len()
    }

    /// How many vertices its hull has.
    pub fn vertices(&self) -> usize {
        self.hull.vertices.len()
    }

    /// How many distinct planes its hull has.
    pub fn planes(&self) -> usize {
        self.hull.planes.len()
    }

    /// Its hull's bounds in the body frame.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        (self.hull.low, self.hull.high)
    }
}

/// `vertices` with those within [`MERGE`] of an earlier one dropped.
fn merged(vertices: &[[f32; 3]]) -> Vec<Vec3> {
    let mut seen: std::collections::HashSet<[i64; 3]> = std::collections::HashSet::new();
    vertices
        .iter()
        .map(|v| Vec3::from_array(*v))
        .filter(|v| v.is_finite() && seen.insert(v.to_array().map(|c| (c / MERGE).round() as i64)))
        .collect()
}

/// One face of the hull while it is built: its corners (counter-clockwise seen from outside), its unit normal and
/// offset.
#[derive(Clone, Copy)]
struct Face {
    v: [usize; 3],
    n: DVec3,
    d: f64,
}

impl Face {
    fn of(points: &[DVec3], v: [usize; 3], inside: DVec3) -> Face {
        let (a, b, c) = (points[v[0]], points[v[1]], points[v[2]]);
        let n = (b - a).cross(c - a).normalize_or_zero();
        let face = Face { v, n, d: n.dot(a) };
        if face.n.dot(inside) - face.d > 0.0 {
            Face { v: [v[0], v[2], v[1]], n: -n, d: -face.d }
        } else {
            face
        }
    }
}

/// The triangles (vertex indices, outward winding) of the convex hull of `points`, by adding each point to the hull
/// of the ones before it; none for a set that is flat or has under four points.
fn convex_triangles(points: &[Vec3]) -> Option<Vec<[usize; 3]>> {
    let p: Vec<DVec3> = points.iter().map(|v| v.as_dvec3()).collect();
    // A tetrahedron to start from: the extremes along x, then the farthest from the line, then from the plane.
    let first = (0..p.len()).min_by(|&a, &b| p[a].x.total_cmp(&p[b].x))?;
    let second = (0..p.len()).max_by(|&a, &b| (p[a] - p[first]).length().total_cmp(&(p[b] - p[first]).length()))?;
    let line = (p[second] - p[first]).normalize_or_zero();
    let away = |i: usize| (p[i] - p[first]).cross(line).length();
    let third = (0..p.len()).max_by(|&a, &b| away(a).total_cmp(&away(b)))?;
    let normal = (p[second] - p[first]).cross(p[third] - p[first]).normalize_or_zero();
    let above = |i: usize| normal.dot(p[i] - p[first]).abs();
    let fourth = (0..p.len()).max_by(|&a, &b| above(a).total_cmp(&above(b)))?;
    if normal == DVec3::ZERO || above(fourth) < 1e-4 {
        return None;
    }
    let start = [first, second, third, fourth];
    let centre = start.iter().map(|&i| p[i]).sum::<DVec3>() / 4.0;
    let mut faces: Vec<Face> = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]
        .iter()
        .map(|f| Face::of(&p, f.map(|k| start[k]), centre))
        .collect();
    for i in 0..p.len() {
        if start.contains(&i) {
            continue;
        }
        let seen: Vec<bool> = faces.iter().map(|f| f.n.dot(p[i]) - f.d > VISIBLE).collect();
        if !seen.contains(&true) {
            continue;
        }
        // The edges of the visible faces whose other side is not visible bound the hole the point fills.
        let edges: Vec<(usize, usize)> = faces
            .iter()
            .zip(&seen)
            .filter(|(_, &s)| s)
            .flat_map(|(f, _)| [(f.v[0], f.v[1]), (f.v[1], f.v[2]), (f.v[2], f.v[0])])
            .collect();
        let horizon: Vec<(usize, usize)> = edges.iter().copied().filter(|&(a, b)| !edges.contains(&(b, a))).collect();
        let mut k = 0;
        faces.retain(|_| {
            k += 1;
            !seen[k - 1]
        });
        faces.extend(horizon.into_iter().map(|(a, b)| Face::of(&p, [a, b, i], centre)));
    }
    Some(faces.iter().map(|f| f.v).collect())
}

/// The hull of `points` with the triangles `triangles`: its distinct planes, the points on it as vertices and the
/// edges where two faces meet at an angle.
fn hull_of(points: &[Vec3], triangles: &[[usize; 3]]) -> Hull {
    let normal = |t: &[usize; 3]| {
        let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
        (b - a).cross(c - a).normalize_or_zero()
    };
    let mut planes: Vec<(Vec3, f32)> = Vec::new();
    for t in triangles {
        let (n, d) = (normal(t), normal(t).dot(points[t[0]]));
        if !planes.iter().any(|(m, e)| m.dot(n) > 0.9999 && (e - d).abs() < 1e-3) {
            planes.push((n, d));
        }
    }
    let mut used: Vec<usize> = triangles.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let vertices: Vec<Vec3> = used.iter().map(|&i| points[i]).collect();
    let index = |i: usize| used.binary_search(&i).unwrap_or(0);
    // An edge is a hull edge where its two triangles do not lie in one plane.
    let mut sides: std::collections::HashMap<(usize, usize), Vec<Vec3>> = std::collections::HashMap::new();
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            sides.entry((a.min(b), a.max(b))).or_default().push(normal(t));
        }
    }
    let mut edges: Vec<(usize, usize)> = sides
        .into_iter()
        .filter(|(_, n)| n.len() < 2 || n[0].dot(n[1]) < 0.9999)
        .map(|((a, b), _)| (index(a), index(b)))
        .collect();
    edges.sort_unstable();
    let low = vertices.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
    let high = vertices.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
    Hull { planes, vertices, edges, low, high }
}

/// The points the ground is tested at: the hull's vertices, the triangles' edges cut at `spacing` and the triangles'
/// insides on a grid of about `spacing`.
fn surface_samples(points: &[Vec3], triangles: &[[usize; 3]], spacing: f32) -> Vec<Vec3> {
    let mut used: Vec<usize> = triangles.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let mut out: Vec<Vec3> = used.iter().map(|&i| points[i]).collect();
    let mut edges: Vec<(usize, usize)> = triangles
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    for (a, b) in edges {
        let cuts = ((points[a] - points[b]).length() / spacing).ceil() as usize;
        out.extend((1..cuts).map(|k| points[a].lerp(points[b], k as f32 / cuts as f32)));
    }
    for t in triangles {
        let [a, b, c] = t.map(|i| points[i]);
        let longest = (a - b).length().max((b - c).length()).max((c - a).length());
        let m = (longest / spacing).ceil() as usize;
        for i in 1..m {
            for j in 1..m - i {
                let (u, v) = (i as f32 / m as f32, j as f32 / m as f32);
                out.push(a + (b - a) * u + (c - a) * v);
            }
        }
    }
    out
}

/// A body's shape at one step: its template moved by the pose (`world = origin + axes * body`).
#[derive(Clone, Debug)]
pub struct BodyShape {
    template: Arc<BodyTemplate>,
    origin: Vec3,
    axes: Mat3,
}

impl BodyShape {
    /// The template at `pose`.
    pub fn of(template: &Arc<BodyTemplate>, pose: &CarPose) -> BodyShape {
        BodyShape {
            template: template.clone(),
            origin: Vec3::from_array(pose.position),
            axes: matrix(rotation(pose.orientation)),
        }
    }

    /// A box with its centre at `centre` and its axes the columns of `axes`, half extents `half` (for tests and
    /// tools); none without extent.
    pub fn boxed(centre: Vec3, axes: Mat3, half: Vec3) -> Option<BodyShape> {
        let template = BodyTemplate::of_box(&CollisionBox { centre: [0.0; 3], half: half.to_array() })?;
        Some(BodyShape { template: Arc::new(template), origin: centre, axes })
    }

    /// How many sample points it has.
    pub fn samples(&self) -> usize {
        self.template.samples.len()
    }

    /// Sample point `k` in the world.
    pub fn point(&self, k: usize) -> Vec3 {
        self.origin + self.axes * self.template.samples[k]
    }

    /// How squarely the face `p` (world, on the surface) lies on meets an object that pushes along `n` (1 head-on, 0
    /// edge-on), taking the squarest of an edge's faces, and `p` moved a little onto that face, off its edges.
    pub(crate) fn facing(&self, p: Vec3, n: Vec3) -> (f32, Vec3) {
        const ON: f32 = 0.02; // m, the solver's setting
        const INWARDS: f32 = 0.05; // m, the solver's setting
        let (l, against) = (self.local(p), -(self.axes.transpose() * n));
        let hull = &self.template.hull;
        let on = |q: Vec3, (m, d): (Vec3, f32), within: f32| (m.dot(q) - d).abs() < within;
        let Some(&face) = hull
            .planes
            .iter()
            .filter(|&&plane| on(l, plane, ON))
            .max_by(|a, b| a.0.dot(against).total_cmp(&b.0.dot(against)))
        else {
            // Inside the body: an object's corner that entered it.
            return (1.0, p);
        };
        let corners: Vec<Vec3> = hull.vertices.iter().copied().filter(|&v| on(v, face, 1e-3)).collect();
        let middle = corners.iter().sum::<Vec3>() / corners.len().max(1) as f32;
        (face.0.dot(against), p + self.axes * ((middle - l) * INWARDS))
    }

    fn local(&self, p: Vec3) -> Vec3 {
        self.axes.transpose() * (p - self.origin)
    }

    /// How far the shape goes on from `p` along the unit `way` (world), m; none where that line misses it. `p` may be
    /// outside: less than nothing where the shape ends before it.
    pub(crate) fn goes_on(&self, p: Vec3, way: Vec3) -> Option<f32> {
        const FAR: f32 = 20.0; // m, the solver's setting
        let (at, along) = (self.local(p), self.axes.transpose() * way * (2.0 * FAR));
        let (_, end) = crate::wheel::within(at - along * 0.5, along, self.template.hull.planes.iter().copied())?;
        Some((end - 0.5) * 2.0 * FAR)
    }

    /// The shape as a hull in the world: its planes, vertices and edges moved, and its bounds.
    pub(crate) fn hull(&self) -> Hull {
        self.template.hull.moved(&self.axes, self.origin)
    }

    /// Its world bounds with the query margin.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let (low, high) = (self.template.hull.low, self.template.hull.high);
        let (centre, half) = ((low + high) * 0.5, (high - low) * 0.5);
        let reach = self.axes.abs() * half + Vec3::splat(MARGIN);
        let centre = self.origin + self.axes * centre;
        (centre - reach, centre + reach)
    }

    /// Whether a sphere of `radius` at `centre` touches the shape: within `radius` of its bounds and of each of its
    /// planes (exact against a face, a little generous at an edge or a corner).
    pub fn reaches(&self, centre: Vec3, radius: f32) -> bool {
        let l = self.local(centre);
        let (low, high) = (self.template.hull.low, self.template.hull.high);
        (low - l).max(l - high).max(Vec3::ZERO).length() <= radius
            && self.template.hull.planes.iter().all(|&(n, d)| n.dot(l) - d <= radius)
    }

    /// For a point inside the shape: the outward normal of its nearest face (world) and its depth below it; none
    /// outside.
    pub(crate) fn inside(&self, p: Vec3) -> Option<(Vec3, f32)> {
        let l = self.local(p);
        let (low, high) = (self.template.hull.low, self.template.hull.high);
        if l.cmple(low).any() || l.cmpge(high).any() {
            return None;
        }
        let mut best: Option<(Vec3, f32)> = None;
        for &(n, d) in &self.template.hull.planes {
            let depth = d - n.dot(l);
            if depth <= 0.0 {
                return None;
            }
            if best.is_none_or(|(_, b)| depth < b) {
                best = Some((n, depth));
            }
        }
        best.map(|(n, depth)| (self.axes * n, depth))
    }

    /// The part of the segment `a..b` inside the shape, as its middle point; none when it misses.
    pub(crate) fn clip(&self, a: Vec3, b: Vec3) -> Option<Vec3> {
        let (la, lb) = (self.local(a), self.local(b));
        let d = lb - la;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let (low, high) = (self.template.hull.low, self.template.hull.high);
        // The bounds first, which most segments miss.
        for k in 0..3 {
            if d[k].abs() < 1e-9 {
                if la[k] <= low[k] || la[k] >= high[k] {
                    return None;
                }
                continue;
            }
            let (mut e, mut x) = ((low[k] - la[k]) / d[k], (high[k] - la[k]) / d[k]);
            if e > x {
                std::mem::swap(&mut e, &mut x);
            }
            t0 = t0.max(e);
            t1 = t1.min(x);
            if t0 >= t1 {
                return None;
            }
        }
        for &(n, off) in &self.template.hull.planes {
            let (start, rate) = (n.dot(la) - off, n.dot(d));
            if rate.abs() < 1e-9 {
                if start >= 0.0 {
                    return None;
                }
                continue;
            }
            let t = -start / rate;
            if rate < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 >= t1 {
                return None;
            }
        }
        Some(a + (b - a) * ((t0 + t1) * 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    /// A box's 8 corners.
    fn corners(half: Vec3) -> Vec<[f32; 3]> {
        lattice()
            .filter(|l| l.iter().all(|v| *v != 0))
            .map(|l| (Vec3::new(l[0] as f32, l[1] as f32, l[2] as f32) * half).to_array())
            .collect()
    }

    #[test]
    fn a_sphere_reaches_a_box_by_its_radius() {
        let shape = BodyShape::boxed(Vec3::new(0.0, 0.0, 1.0), Mat3::IDENTITY, Vec3::new(0.9, 2.0, 0.6)).unwrap();
        // 0.25 m off a face is within 0.3 m, 0.35 m is not; the body's own centre and the sphere past a corner.
        assert!(shape.reaches(Vec3::new(1.15, 0.0, 1.0), 0.3) && !shape.reaches(Vec3::new(1.25, 0.0, 1.0), 0.3));
        assert!(shape.reaches(Vec3::new(0.0, 0.0, 1.0), 0.3));
        assert!(!shape.reaches(Vec3::new(1.15, 2.25, 1.0), 0.3), "the corner is 0.35 m away");
    }

    #[test]
    fn a_box_of_points_is_a_hull_of_six_planes_and_twelve_edges() {
        let t = BodyTemplate::of_hull_spaced(&corners(Vec3::new(1.0, 2.0, 0.5)), 10.0).unwrap();
        assert_eq!((t.planes(), t.vertices(), t.hull.edges.len()), (6, 8, 12));
        assert_eq!(t.bounds(), (Vec3::new(-1.0, -2.0, -0.5), Vec3::new(1.0, 2.0, 0.5)));
        // Spacing over the box's size leaves the corners and each triangle's edge middles.
        assert!(t.samples() >= 8);
    }

    #[test]
    fn a_hull_ignores_interior_points_and_finds_a_dented_one_s_outside() {
        let mut points = corners(Vec3::splat(1.0));
        points.extend([[0.0, 0.0, 0.0], [0.5, 0.2, -0.3], [0.99, 0.0, 0.0]]);
        let t = BodyTemplate::of_hull(&points).unwrap();
        assert_eq!((t.planes(), t.vertices()), (6, 8));
        // A point pulled out of one face makes a pyramid on it.
        points.push([0.0, 0.0, 1.5]);
        let t = BodyTemplate::of_hull(&points).unwrap();
        assert_eq!(t.vertices(), 9);
        assert!(t.bounds().1.z > 1.49);
    }

    #[test]
    fn a_flat_set_has_no_hull() {
        let flat = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.5, 0.5, 0.0]];
        assert!(BodyTemplate::of_hull(&flat).is_none());
    }

    #[test]
    fn samples_cover_the_faces_at_the_spacing() {
        let t = BodyTemplate::of_hull_spaced(&corners(Vec3::new(1.0, 2.0, 0.5)), 0.5).unwrap();
        // Every sample is on the surface, and the 2 x 4 m top has points well inside it.
        let on = |p: Vec3| t.hull.planes.iter().any(|&(n, d)| (n.dot(p) - d).abs() < 1e-4);
        assert!(t.samples.iter().all(|&p| on(p)));
        let top: Vec<&Vec3> = t.samples.iter().filter(|p| p.z > 0.499).collect();
        assert!(top.iter().any(|p| p.x.abs() < 0.3 && p.y.abs() < 0.3), "{}", top.len());
        // No point of a 2 x 4 m face is farther than the spacing from a sample.
        for (x, y) in [(0.0, 0.0), (0.5, 1.0), (-0.7, -1.7), (0.9, 1.9)] {
            let p = Vec3::new(x, y, 0.5);
            let near = t.samples.iter().map(|s| s.distance(p)).fold(f32::MAX, f32::min);
            assert!(near < 0.5, "{p}: {near}");
        }
    }

    #[test]
    fn a_shape_is_inside_and_clipped_like_its_box() {
        let shape = BodyShape::boxed(
            Vec3::new(1.0, 2.0, 3.0),
            Mat3::from_quat(Quat::from_rotation_z(0.3)),
            Vec3::new(0.9, 2.0, 0.6),
        )
        .unwrap();
        let hull = BodyTemplate::of_hull(&corners(Vec3::new(0.9, 2.0, 0.6))).unwrap();
        let same = BodyShape { template: Arc::new(hull), origin: shape.origin, axes: shape.axes };
        for p in [Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.5, 2.5, 3.5), Vec3::new(5.0, 2.0, 3.0)] {
            let (a, b) = (shape.inside(p), same.inside(p));
            assert_eq!(a.is_some(), b.is_some(), "{p}");
            if let (Some((n, d)), Some((m, e))) = (a, b) {
                assert!(n.dot(m) > 0.999 && (d - e).abs() < 1e-4);
            }
        }
        let (a, b) = (Vec3::new(-3.0, 2.0, 3.0), Vec3::new(5.0, 2.0, 3.0));
        assert!(shape.clip(a, b).unwrap().distance(same.clip(a, b).unwrap()) < 1e-4);
        assert!(shape.clip(a, a + Vec3::Z).is_none());
        let (lo, hi) = shape.bounds();
        let (lo2, hi2) = same.bounds();
        assert!((lo - lo2).length() < 1e-4 && (hi - hi2).length() < 1e-4);
    }
}
