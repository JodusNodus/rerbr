//! The fixed scenery as convex hulls: a hull's planes, vertices and edges, and the placed objects found by 2D cells.

use glam::{Mat3, Vec3};

use crate::{matrix, rotation};

/// The scenery's lookup cells, m (a setting).
const CELL: f32 = 8.0;

/// A fixed convex object in world space: its outward planes (`n·x = d`), vertices and edges, and its bounds.
#[derive(Clone, Debug)]
pub struct Hull {
    pub(crate) planes: Vec<(Vec3, f32)>,
    pub(crate) vertices: Vec<Vec3>,
    pub(crate) edges: Vec<(usize, usize)>,
    pub(crate) low: Vec3,
    pub(crate) high: Vec3,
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
    /// The hull turned by `r` and moved to `at`.
    pub fn moved(&self, r: &Mat3, at: Vec3) -> Hull {
        let vertices: Vec<Vec3> = self.vertices.iter().map(|&v| at + *r * v).collect();
        let planes = self.planes.iter().map(|&(n, d)| (*r * n, d + (*r * n).dot(at))).collect();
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
            let hull = hull.moved(&matrix(rotation(o.orientation)), Vec3::from_array(o.position));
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

    /// Hull `k` ([`crate::Source::Hull`]).
    pub fn hull(&self, k: u32) -> &Hull {
        &self.hulls[k as usize]
    }

    /// How many hulls it holds.
    pub fn len(&self) -> usize {
        self.hulls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hulls.is_empty()
    }

    /// The hulls whose bounds meet `low..high`, each once, with their index.
    pub(crate) fn near(&self, low: Vec3, high: Vec3) -> Vec<(u32, &Hull)> {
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

pub(crate) fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::cube;
    use crate::BodyShape;
    use glam::Mat3;
    use glam::Quat;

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
}
