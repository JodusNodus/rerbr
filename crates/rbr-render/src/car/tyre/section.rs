//! A tyre's cross-section (ours): the outline from the outer bead over the tread to the inner bead, in metres along
//! the axle and from it, on the modelled tyre's beads, width and radius ([`Fit`]).
//!
//! Each wall is two curves: from the bead up to the widest point, and from there round the shoulder to the tread's
//! edge; the tread is a shallow crown between the edges. The band the tread's pattern covers runs over the crown and
//! a little down each shoulder ([`Shape::wrap`]).

use super::shell::Fit;
use glam::Vec2;

/// Where the wall is widest, as a share of its height from the bead.
const WIDEST: f32 = 0.55;
/// Points along each curve and intervals across the crown.
const WALL_STEPS: usize = 7;
const SHOULDER_STEPS: usize = 10;
const CROWN_STEPS: usize = 12;

/// A tyre kind's outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// The tread's width as a share of the section's.
    pub tread: f32,
    /// How far the tread's edges sit under its middle, m.
    pub crown: f32,
    /// The shoulder's corner: 0 a round one, 1 nearly square.
    pub square: f32,
    /// How far down each shoulder the pattern's band runs, m.
    pub wrap: f32,
}

/// The outline as points, each `(along the axle, radius)`, with its length from the outer bead.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    points: Vec<Vec2>,
    lengths: Vec<f32>,
    /// The band's ends, as lengths: the outer shoulder's and the inner's.
    band: [f32; 2],
}

impl Section {
    pub fn new(fit: &Fit, shape: &Shape) -> Section {
        let (radius, half) = (fit.radius, fit.width / 2.0);
        let wall = radius - fit.bead_radius;
        let tread = shape.tread * half;
        let edge = radius - shape.crown;
        let widest = fit.bead_radius + WIDEST * wall;
        // One wall, bead to tread edge, on side `side` (1 the outer).
        let wall_points = |side: f32, bead: f32| -> Vec<Vec2> {
            let bead = Vec2::new(side * (side * bead).clamp(0.3 * half, 0.96 * half), fit.bead_radius);
            let wide = Vec2::new(side * half, widest);
            let top = Vec2::new(side * tread, edge);
            let lower = [
                bead,
                bead + Vec2::new(0.0, 0.35 * (widest - bead.y)),
                wide - Vec2::new(0.0, 0.5 * (widest - bead.y)),
                wide,
            ];
            let out = (half - tread) * (0.55 + 0.4 * shape.square);
            let up = (edge - widest) * (0.55 + 0.35 * shape.square);
            let upper = [wide, wide + Vec2::new(0.0, up), top + Vec2::new(side * out, 0.0), top];
            let mut points: Vec<Vec2> = (0..WALL_STEPS).map(|k| bezier(lower, k as f32 / WALL_STEPS as f32)).collect();
            points.extend((0..=SHOULDER_STEPS).map(|k| bezier(upper, k as f32 / SHOULDER_STEPS as f32)));
            points
        };
        let outer = wall_points(1.0, fit.beads[0]);
        let mut inner = wall_points(-1.0, fit.beads[1]);
        inner.reverse();
        let mut points = outer;
        let outer_edge = points.len() - 1;
        points.extend((1..CROWN_STEPS).map(|k| {
            let x = 1.0 - 2.0 * k as f32 / CROWN_STEPS as f32;
            Vec2::new(tread * x, radius - shape.crown * x * x)
        }));
        let inner_edge = points.len();
        points.extend(inner);
        let mut lengths = vec![0.0; points.len()];
        for k in 1..points.len() {
            lengths[k] = lengths[k - 1] + points[k].distance(points[k - 1]);
        }
        let wrap = shape.wrap.min(0.6 * lengths[outer_edge]);
        let band = [lengths[outer_edge] - wrap, lengths[inner_edge] + wrap];
        Section { points, lengths, band }
    }

    /// The outline's length, bead to bead.
    pub fn length(&self) -> f32 {
        *self.lengths.last().expect("points")
    }

    /// The band's ends as lengths: the outer shoulder's, the inner's.
    pub fn band(&self) -> [f32; 2] {
        self.band
    }

    /// Half the band's length, m.
    pub fn band_half(&self) -> f32 {
        (self.band[1] - self.band[0]) / 2.0
    }

    /// The length at the band's place `v`: 1 its outer end, -1 its inner.
    pub fn band_at(&self, v: f32) -> f32 {
        let middle = (self.band[0] + self.band[1]) / 2.0;
        middle - v * self.band_half()
    }

    /// The outline's point and outward normal at `length` from the outer bead.
    pub fn at(&self, length: f32) -> (Vec2, Vec2) {
        let length = length.clamp(0.0, self.length());
        let k = self.lengths.partition_point(|l| *l < length).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let span = (self.lengths[k] - self.lengths[k - 1]).max(1e-9);
        let t = (length - self.lengths[k - 1]) / span;
        // The normal turns from the corner before to the corner after.
        let normal = self.corner_normal(k - 1).lerp(self.corner_normal(k), t).normalize_or(Vec2::Y);
        (a.lerp(b, t), normal)
    }

    /// The length at which the outer wall first reaches `radius` (0 at or under the bead).
    pub fn reach(&self, radius: f32) -> f32 {
        let k = self.points.partition_point(|p| p.x > 0.0 && p.y < radius).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let t = ((radius - a.y) / (b.y - a.y).max(1e-9)).clamp(0.0, 1.0);
        (self.lengths[k - 1] + (self.lengths[k] - self.lengths[k - 1]) * t).min(self.band[0])
    }

    /// The lengths of the outline's own points from `from` to `to`, with both ends.
    pub fn stops(&self, from: f32, to: f32) -> Vec<f32> {
        let mut stops = vec![from];
        stops.extend(self.lengths.iter().copied().filter(|l| *l > from + 1e-5 && *l < to - 1e-5));
        stops.push(to);
        stops
    }

    /// The outward normal at point `k`: the mean of its two sides'.
    fn corner_normal(&self, k: usize) -> Vec2 {
        let side = |a: usize, b: usize| {
            let t = self.points[b] - self.points[a];
            Vec2::new(t.y, -t.x).normalize_or_zero()
        };
        let before = if k > 0 { side(k - 1, k) } else { Vec2::ZERO };
        let after = if k + 1 < self.points.len() { side(k, k + 1) } else { Vec2::ZERO };
        (before + after).normalize_or(Vec2::Y)
    }
}

fn bezier(p: [Vec2; 4], t: f32) -> Vec2 {
    let s = 1.0 - t;
    p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    pub(crate) fn fit() -> Fit {
        Fit {
            centre: Vec3::new(0.75, 0.3, -1.2),
            axle: Vec3::X,
            radius: 0.32,
            width: 0.22,
            bead_radius: 0.2,
            rim_radius: 0.2,
            beads: [0.09, -0.09],
            ccw: true,
        }
    }

    #[test]
    fn the_outline_runs_bead_to_bead_inside_the_size() {
        let shape = Shape { tread: 0.84, crown: 0.004, square: 0.5, wrap: 0.012 };
        let section = Section::new(&fit(), &shape);
        let (first, _) = section.at(0.0);
        let (last, _) = section.at(section.length());
        assert!(first.distance(Vec2::new(0.09, 0.2)) < 1e-5 && last.distance(Vec2::new(-0.09, 0.2)) < 1e-5);
        let (top, up) = section.at(section.band_at(0.0));
        assert!(top.distance(Vec2::new(0.0, 0.32)) < 1e-4 && up.distance(Vec2::Y) < 1e-3, "{top} {up}");
        let mut widest = 0.0f32;
        for k in 0..=200 {
            let (p, n) = section.at(section.length() * k as f32 / 200.0);
            assert!(p.x.abs() <= 0.11 + 1e-5 && p.y <= 0.32 + 1e-5 && p.y >= 0.2 - 1e-5, "{p}");
            // Outward: away from the section's middle.
            assert!(n.dot(p - Vec2::new(0.0, 0.25)) > 0.0, "{p} {n}");
            widest = widest.max(p.x.abs());
        }
        assert!((widest - 0.11).abs() < 1e-3);
        // The band wraps the shoulders: its ends are below the tread's edge, on each side.
        let (outer, _) = section.at(section.band_at(1.0));
        let (inner, _) = section.at(section.band_at(-1.0));
        assert!(outer.x > 0.84 * 0.11 && inner.x < -0.84 * 0.11 && outer.y < 0.316 && inner.y < 0.316);
        // The outer wall reaches a rim's edge above the bead part of the way up.
        assert_eq!(section.reach(0.2), 0.0);
        let reach = section.reach(0.23);
        assert!((section.at(reach).0.y - 0.23).abs() < 1e-4 && section.at(reach).0.x > 0.0);
    }
}
