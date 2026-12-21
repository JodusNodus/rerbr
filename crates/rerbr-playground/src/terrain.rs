//! A single triangulation across the gravel/grass seams of the east quarry.
//! Coordinates in this module are metres east and south, then height.
use super::Mesh;
use geo::{BooleanOps, Contains, MultiPolygon, Point, Rect};
use rbr_btb_writer::road::{self, Line};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

fn ease(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Keep the base landform continuous into the surrounding woodland.
pub fn land(x: f64, y: f64) -> f64 {
    let mound = |cx: f64, cy: f64, w: f64, h: f64| (-((x - cx) / w).powi(2) - ((y - cy) / h).powi(2)).exp();
    let ridge = 21. * mound(843., 34., 145., 138.) + 7. * mound(980., 100., 90., 130.);
    let pit = 8. * mound(758., 193., 69., 54.) - 5. * mound(873., 193., 68., 46.);
    let hook = 6. * mound(803., 271., 102., 68.) - 3. * mound(855., 390., 125., 48.);
    (ridge + pit + hook) * ease((x - 610.) / 95.) * ease((450. - y) / 52.)
}

// Longitudinal high and low points, measured from the north gate along
// the gravel spline. Ease to level at each crest and compression.
fn profile(s: f64) -> f64 {
    let knots = [
        (0., 0.),
        (26., 0.),
        (285., 18.),
        (535., 3.),
        (665., 8.),
        (900., -2.),
        (1090., 2.),
        (1210., 0.),
        (1440., 8.),
        (1590., 3.),
        (1740., 0.),
    ];
    for ((a, h), (b, k)) in knots.into_iter().zip(knots.into_iter().skip(1)) {
        if s <= b {
            return h + (k - h) * ease((s - a) / (b - a));
        }
    }
    0.
}

pub struct Quarry {
    line: Line,
}

impl Quarry {
    pub fn new(path: &geo::LineString) -> Self {
        let points = path.0.iter().map(|p| [p.x, p.y, 0.]).collect();
        Self { line: Line::new(points, vec![]) }
    }

    pub fn height(&self, x: f64, y: f64) -> f64 {
        if x <= 610. || y >= 450. {
            return 0.;
        }
        let base = land(x, y);
        let (s, d) = road::project(&self.line, [x, y, 0.]);
        if d >= 20. {
            return base;
        }
        // Chords on either side of the projected point smooth the turn
        // through the Bézier samples. Positive lateral is to the right,
        // so a right turn should fall towards positive lateral.
        let (a, _) = self.line.sample(s - 18.);
        let (b, _) = self.line.sample(s + 18.);
        let (p, _) = self.line.sample(s);
        let heading = (b[1] - a[1]).atan2(b[0] - a[0]);
        let lateral = (y - p[1]) * heading.cos() - (x - p[0]) * heading.sin();
        let curvature = ((p[1] - a[1]) * (b[0] - p[0]) - (p[0] - a[0]) * (b[1] - p[1])) / 18_f64.powi(2);
        let bank = 0.055 * (2.5 * curvature).tanh();
        let road = profile(s) + bank * lateral;
        // Feather into the access roads on grade, with no ditch at junctions.
        let verge = ease((s - 50.) / 65.)
            * (1. - ease((s - 750.) / 55.) + ease((s - 940.) / 60.))
            * (1. - ease((s - 1460.) / 60.));
        let drain = 0.42 * ease((d - 7.) / 3.) * (1. - ease((d - 10.) / 3.));
        // Vary the cut along each side. Leave openings to see across the pit.
        let bank_height = 0.85 + 0.58 * (x / 38. + y / 49.).sin() + 0.22 * (x / 17. - y / 21.).cos();
        let shoulder = bank_height * ease((d - 10.) / 5.) * (1. - ease((d - 15.) / 5.));
        base + (road - base) * (1. - ease((d - 7.) / 13.)) + verge * (shoulder - drain)
    }

    pub fn meshes(&self, grass: &MultiPolygon, gravel: &MultiPolygon) -> Result<(Mesh, Mesh), String> {
        let patch = Rect::new((610., 0.), (1000., 450.)).to_polygon();
        let road = gravel.intersection(&patch);
        let mut turf = Mesh::flat(&grass.difference(&patch));
        let mut dirt = super::lanes::gravel(&gravel.difference(&patch));
        let mut cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
        // Pin both sides of each material boundary to the same vertices.
        for ring in road.iter().flat_map(|p| p.rings()) {
            let mut edge = vec![];
            for segment in ring.lines() {
                let n = (segment.dx().hypot(segment.dy()) / 2.).ceil() as usize;
                for i in 0..n {
                    let p = segment.start + segment.delta() * (i as f64 / n as f64);
                    edge.push(Point2::new(p.x, p.y));
                }
            }
            cdt.add_constraint_edges(edge, true).map_err(|e| e.to_string())?;
        }
        // Match the 10 m woodland grid on the outside boundary.
        for x in (610..=1000).step_by(2) {
            for y in (0..=450).step_by(2) {
                if (y == 0 && x % 10 != 0) || (x == 1000 && y % 10 != 0) {
                    continue;
                }
                cdt.insert(Point2::new(x as f64, y as f64)).map_err(|e| e.to_string())?;
            }
        }
        let vertices: Vec<_> = cdt
            .vertices()
            .map(|v| {
                let Point2 { x, y } = v.position();
                [x as f32, self.height(x, y) as f32, -(y as f32)]
            })
            .collect();
        for face in cdt.inner_faces() {
            let c = face.center();
            let mesh = if road.contains(&Point::new(c.x, c.y)) { &mut dirt } else { &mut turf };
            mesh.face(face.vertices().map(|v| vertices[v.index()]));
        }
        Ok((turf, dirt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan;

    #[test]
    fn loop_has_a_climb_a_dip_and_inward_bank() {
        let q = plan::build().quarry;
        let mut previous = 0.;
        let mut max_bank = 0_f64;
        for i in 0..q.line.length() as usize {
            let ([x, y, _], dir) = q.line.sample(i as f64);
            let z = q.height(x, y);
            assert!((z - previous).abs() < 0.12, "grade at {i} m");
            previous = z;
            let right = q.height(x - 3. * dir[1], y + 3. * dir[0]);
            let left = q.height(x + 3. * dir[1], y - 3. * dir[0]);
            max_bank = max_bank.max((right - left).abs() / 6.);
            if i == 285 {
                assert!((z - 18.).abs() < 0.01);
            }
            if i == 395 {
                assert!(right < left);
            }
            if i == 900 {
                assert!((z + 2.).abs() < 0.01);
            }
        }
        assert!((0.045..0.06).contains(&max_bank));
    }

    #[test]
    fn edges_meet_the_woods_and_flat_test_floor() {
        let q = plan::build().quarry;
        for x in 0..=1000 {
            let x = x as f64;
            assert_eq!(q.height(x, 0.), land(x, 0.));
            assert_eq!(q.height(x, 450.), 0.);
            assert_eq!(q.height(x, 559.), 0.);
            assert_eq!(q.height(x, 603.), 0.);
        }
        for y in 0..=450 {
            let y = y as f64;
            assert_eq!(q.height(1000., y), land(1000., y));
            assert_eq!(q.height(610., y), 0.);
            assert_eq!(q.height(140., y), 0.);
        }
    }
}
