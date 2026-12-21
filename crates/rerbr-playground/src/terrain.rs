//! A single triangulation across the gravel/grass seams of the east quarry.
//! Coordinates in this module are SVG units east and south, then height.
use super::{gravel, Mesh};
use geo::{BooleanOps, Contains, MultiPolygon, Point, Rect};
use rbr_btb_writer::road::{self, Line};
use spade::{Point2, Triangulation};

pub(super) fn ease(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Smooth, reproducible variation in world space, including across tile edges.
pub(super) fn field(x: f64, y: f64, scale: f64, salt: u64) -> f64 {
    let (u, v) = (x / scale, y / scale);
    let (i, j) = (u.floor() as i64, v.floor() as i64);
    let row = |k| {
        let at = |n| super::banks::hash(n, k, salt);
        at(i) + (at(i + 1) - at(i)) * ease(u - u.floor())
    };
    2. * (row(j) + (row(j + 1) - row(j)) * ease(v - v.floor())) - 1.
}

// Keep the base landform continuous into the surrounding woodland.
pub fn land(x: f64, y: f64) -> f64 {
    let mound = |cx: f64, cy: f64, w: f64, h: f64| (-((x - cx) / w).powi(2) - ((y - cy) / h).powi(2)).exp();
    let ridge = 21. * mound(843., 34., 145., 138.) + 7. * mound(980., 100., 90., 130.);
    let pit = 8. * mound(758., 193., 69., 54.) - 5. * mound(873., 193., 68., 46.);
    let hook = 6. * mound(803., 271., 102., 68.) - 3. * mound(855., 390., 125., 48.);
    let folds = 2.4 * field(x, y, 38., 1) + 0.78 * field(x, y, 14., 2) + 0.23 * field(x, y, 5., 3);
    (ridge + pit + hook + folds) * ease((x - 610.) / 95.) * ease((450. - y) / 52.)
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
    links: Vec<Line>,
}

impl Quarry {
    pub fn new(path: &geo::LineString, links: impl Iterator<Item = geo::LineString>) -> Self {
        let line = |path: &geo::LineString| Line::new(path.0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
        Self { line: line(path), links: links.map(|p| line(&p)).collect() }
    }

    fn surface(&self, x: f64, y: f64) -> gravel::Surface {
        if y >= 450. {
            return gravel::Surface::default();
        }
        let main = gravel::sample(&self.line, x, y);
        // Take the higher profile where two crowns meet. Fade the
        // connectors before the pads and suspension test corridor.
        let pad = (x - 140.).hypot(y - 130.);
        // Repeated constant-radius runs scour two bands around each
        // measuring ring. Keep the whole skidpad level for comparison.
        if pad < super::plan::PAD + 4. {
            let radius = pad + 0.85 * field(x, y, 19., 91);
            let rings = (radius - 22.5).abs().min((radius - 45.).abs());
            let through = ((y - 130.).abs() - 1.2).abs();
            let track = ease(1. - (rings - 1.2).abs() / 2.).max(ease(1. - through / 1.6) * ease((x - 103.) / 27.));
            let wear = 0.24 + 0.32 * field(x, y, 9., 92) + track * (0.54 + 0.23 * field(x, y, 4., 93));
            let shoulder = ease((pad - 51. + 1.8 * field(x, y, 4., 98)) / 5.) * ease((60. - pad) / 4.);
            let exits = ease((y - 130.).abs() / 9.) * ease((x - 140.).abs() / 9.);
            return gravel::Surface {
                rise: 0.,
                wear: (wear.clamp(0., 1.) * ease((super::plan::PAD - pad) / 5.)) as f32,
                edge: (shoulder * exits) as f32,
            };
        }
        let mask = ease((pad - super::plan::PAD - 4.) / 10.) * ease((450. - y) / 18.);
        let mut result = main;
        for link in &self.links {
            let other = gravel::sample(link, x, y).fade(mask);
            result.edge = result.edge.max(other.edge);
            if other.rise != 0. && (result.rise == 0. || other.rise > result.rise) {
                result.rise = other.rise;
                result.wear = other.wear;
            }
        }
        result
    }

    pub fn height(&self, x: f64, y: f64) -> f64 {
        self.grade(x, y) + self.surface(x, y).rise
    }

    fn grade(&self, x: f64, y: f64) -> f64 {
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
        // A wandering shallow drain, with broken banks behind it. The
        // changes start outside the seven-metre road.
        let width = field(x, y, 16., 4);
        let rough = field(x, y, 5., 5);
        let t = d + verge * (width + 0.38 * rough) * ease((d - 6.) / 3.) * ease((20. - d) / 4.);
        let drain = (0.34 + 0.22 * field(x, y, 23., 6)) * ease((t - 6.5) / 3.) * ease((13. - t) / 3.5);
        let bank_height = 0.88 + 1.04 * field(x, y, 32., 7) + 0.45 * rough;
        let shoulder = bank_height * ease((t - 9.) / 5.) * ease((20. - t) / 6.);
        road + (base - road) * ease((t - 7.) / 13.) + verge * (shoulder - drain)
    }

    pub fn meshes(
        &self,
        grass: &MultiPolygon,
        gravel: &MultiPolygon,
        tarmac: &MultiPolygon,
    ) -> Result<(Mesh, Mesh), String> {
        let patch = Rect::new((610., 0.), (1000., 450.)).to_polygon();
        let north = Rect::new((0., 0.), (1000., 450.)).to_polygon();
        let road = gravel.intersection(&north);
        let mut turf = super::shoulders::infield(&grass.difference(&patch).difference(&super::lanes::shoulders()))?;
        let mut dirt = super::lanes::gravel(&gravel.difference(&north), &mut turf);
        dirt.wear.resize(dirt.positions.len(), 0.);
        dirt.edge.resize(dirt.positions.len(), 0.);
        turf.edge.resize(turf.positions.len(), 0.);
        let mut cdt = gravel::Tin::new();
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
        for radius in [19., 21.3, 22.5, 23.7, 26., 41., 43.8, 45., 46.2, 49., 52.] {
            let count = (std::f64::consts::TAU * radius / 2.).ceil() as usize;
            for i in 0..count {
                let a = std::f64::consts::TAU * i as f64 / count as f64;
                cdt.insert(Point2::new(140. + radius * a.cos(), 130. + radius * a.sin())).map_err(|e| e.to_string())?;
            }
        }
        // Match the 10-unit woodland grid on the outside boundary.
        for x in (610..=1000).step_by(2) {
            for y in (0..=450).step_by(2) {
                if (y == 0 && x % 10 != 0) || (x == 1000 && y % 10 != 0) {
                    continue;
                }
                cdt.insert(Point2::new(x as f64, y as f64)).map_err(|e| e.to_string())?;
            }
        }
        // Constrain the seam with the flat western grass. The loose
        // shortcut crosses it, so split any intersecting road boundaries.
        let from = cdt.insert(Point2::new(610., 0.)).map_err(|e| e.to_string())?;
        let to = cdt.insert(Point2::new(610., 450.)).map_err(|e| e.to_string())?;
        cdt.add_constraint_and_split(from, to, |p| p);
        for line in std::iter::once(&self.line).chain(&self.links) {
            gravel::refine(&mut cdt, line)?;
        }
        let vertices: Vec<_> = cdt
            .vertices()
            .map(|v| {
                let Point2 { x, y } = v.position();
                let surface = self.surface(x, y);
                ([x as f32, (self.grade(x, y) + surface.rise) as f32, -(y as f32)], surface.wear, surface.edge)
            })
            .collect();
        for face in cdt.inner_faces() {
            let c = face.center();
            let triangle = face.vertices().map(|v| vertices[v.index()]);
            let points = triangle.map(|v| v.0);
            if road.contains(&Point::new(c.x, c.y)) {
                dirt.face(points);
                if dirt.positions.len() > dirt.wear.len() {
                    dirt.wear.extend(triangle.map(|v| v.1));
                    dirt.edge.extend(triangle.map(|v| v.2));
                }
            } else if c.x >= 610. {
                turf.face(points);
                if turf.positions.len() > turf.edge.len() {
                    turf.edge.extend(triangle.map(|v| v.2));
                }
            }
        }
        super::shoulders::shape(&mut turf, tarmac, gravel);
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
            let z = q.grade(x, y);
            assert!((z - previous).abs() < 0.12, "grade at {i} m");
            previous = z;
            let right = q.grade(x - 3. * dir[1], y + 3. * dir[0]);
            let left = q.grade(x + 3. * dir[1], y - 3. * dir[0]);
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
    fn relief_follows_the_loop_and_links_but_leaves_the_pad_level() {
        let q = plan::build().quarry;
        for (x, y) in [(640., 110.), (600., 280.), (250., 130.)] {
            assert!(q.height(x, y) > q.grade(x, y) + 0.01);
        }
        for x in 84..=196 {
            assert_eq!(q.height(x as f64, 130.), 0.);
        }
    }

    #[test]
    fn loose_pad_keeps_the_rings_clear_of_shoulder_stones() {
        let q = plan::build().quarry;
        for i in 0..360 {
            let a = (i as f64).to_radians();
            for r in [22.5, 45.] {
                let s = q.surface(140. + r * a.cos(), 130. + r * a.sin());
                assert_eq!((s.rise, s.edge), (0., 0.));
            }
        }
        assert!(q.surface(180., 170.).edge > 0.5);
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
            assert_eq!(q.grade(610., y), 0.);
            if (74. ..=186.).contains(&y) {
                assert_eq!(q.height(140., y), 0.);
            }
        }
    }
}
