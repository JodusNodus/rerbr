//! What stands against a wheel beside the ground under it: the fixed scenery's hulls and the ground's steep faces against
//! the tyre as a cylinder. Only where, not how hard: the car's own step makes the force from it
//! ([`rerbr_car_contract::WheelObstacle`]).
//!
//! The obstacle meets the tread (the point of it nearest the axle, within the tyre's width) or one of the wheel's faces
//! (its point furthest past the face, within the tread's circle), whichever the wheel's way took it past last. A contact
//! keeps its kind while it lasts, so a kerb the wheel climbs is not turned into a push along the axle on the way. A flat
//! face the wheel's shoulder runs into at an angle (a wall it brushes) pushes it off along the face's own normal, where
//! that is the shorter way out: the tread's way out of a wall alongside is back and up.

use glam::Vec3;
use rerbr_car_contract::{WheelDisc, WheelObstacle};

use crate::scenery::{Hull, Scenery};
use crate::Source;

/// Two obstacles that push a wheel within this angle's cosine of each other are one: the deeper (a wall's two
/// triangles; the solver's setting).
const SAME_PUSH: f32 = 0.7;
/// A flat face turned less than this (the sine) from the tread is the tread's to meet: 10 degrees, a setting of ours.
const SHOULDER: f32 = 0.17;
/// A push within this angle's cosine of the axle is the wheel's own face's: some 3 degrees (the solver's setting).
const ALONGSIDE: f32 = 0.9986;

/// One obstacle and what it is part of.
pub type Against = (Source, WheelObstacle);

/// A steep ground face `[v0, v1, v2]` (outward `(v2 - v0) x (v1 - v0)`) as a flat solid; none for a degenerate one.
pub fn face(tri: &[[f32; 3]; 3]) -> Option<Hull> {
    let [a, b, c] = tri.map(Vec3::from_array);
    let n = (c - a).cross(b - a).try_normalize()?;
    let mut planes = vec![(n, n.dot(a)), (-n, -n.dot(a))];
    for (p, q, other) in [(a, b, c), (b, c, a), (c, a, b)] {
        let side = (q - p).cross(n).try_normalize()?;
        let side = if side.dot(other - p) > 0.0 { -side } else { side };
        planes.push((side, side.dot(p)));
    }
    Some(Hull {
        planes,
        vertices: vec![a, b, c],
        edges: vec![(0, 1), (1, 2), (2, 0)],
        low: a.min(b).min(c),
        high: a.max(b).max(c),
    })
}

/// What stands against `wheel` or will within `dt`, the deepest first: the hulls of `scenery` and the steep ground `faces`
/// ([`face`]). `held` is the last step's.
pub fn against(wheel: &WheelDisc, dt: f32, held: &[Against], faces: &[Hull], scenery: &Scenery) -> Vec<Against> {
    let centre = Vec3::from_array(wheel.centre);
    let reach = Vec3::from_array(wheel.velocity).length() * dt + 0.01;
    let far = Vec3::splat(libm::hypotf(wheel.radius, wheel.half_width) + reach);
    let (low, high) = (centre - far, centre + far);
    let frame = Frame::of(wheel);
    let grounds = faces
        .iter()
        .filter(|f| f.low.cmple(high).all() && f.high.cmpge(low).all())
        // From the front only: a wheel on a kerb's top is behind the kerb's face.
        .filter(|f| f.planes[0].0.dot(centre) > f.planes[0].1)
        .map(|f| (Source::Ground(0), f));
    let hulls = scenery.near(low, high).into_iter().map(|(k, h)| (Source::Hull(k), h));
    let mut found: Vec<(f32, Vec3, &Hull, Against)> = grounds
        .chain(hulls)
        .filter_map(|(source, solid)| {
            let was = held.iter().find(|(s, _)| *s == source).map(|(_, o)| o);
            let (depth, push, obstacle) = frame.meet(solid, was, reach)?;
            (depth > -reach).then_some((depth, push, solid, (source, obstacle)))
        })
        .collect();
    // What lies behind a face the wheel is pushed off is met by that push already (the wall's next triangle or panel).
    let walls: Vec<(Vec3, f32)> = found
        .iter()
        .filter_map(|&(_, _, _, (_, o))| match o {
            WheelObstacle::Face { at, normal, .. } => {
                let n = Vec3::from_array(normal);
                Some((n, n.dot(Vec3::from_array(at)) + 0.01))
            }
            _ => None,
        })
        .collect();
    found.retain(|&(_, _, solid, (_, o))| {
        matches!(o, WheelObstacle::Face { .. })
            || !walls.iter().any(|&(n, d)| solid.vertices.iter().all(|v| n.dot(*v) <= d))
    });
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(Vec3, Against)> = Vec::new();
    for (_, push, _, against) in found {
        if out.iter().all(|(p, _)| p.dot(push) < SAME_PUSH) {
            out.push((push, against));
        }
    }
    out.into_iter().map(|(_, a)| a).collect()
}

/// A way to meet an obstacle: the depth (negative: the gap left), the direction it pushes the wheel, and the obstacle.
type Meeting = (f32, Vec3, WheelObstacle);

/// The wheel's own axes: along the axle, and two across it.
struct Frame<'a> {
    wheel: &'a WheelDisc,
    centre: Vec3,
    axes: [Vec3; 3],
}

impl Frame<'_> {
    fn of(wheel: &WheelDisc) -> Frame<'_> {
        let axle = Vec3::from_array(wheel.axle);
        let u = axle.any_orthonormal_vector();
        Frame { wheel, centre: Vec3::from_array(wheel.centre), axes: [axle, u, axle.cross(u)] }
    }

    fn local(&self, p: Vec3) -> Vec3 {
        let d = p - self.centre;
        Vec3::from_array(self.axes.map(|a| a.dot(d)))
    }

    fn world(&self, l: Vec3) -> Vec3 {
        self.centre + self.axes[0] * l.x + self.axes[1] * l.y + self.axes[2] * l.z
    }

    /// Whether the obstacle's point `p` stands over the wheel's ground.
    fn stands(&self, p: Vec3) -> bool {
        self.wheel
            .ground
            .is_none_or(|(at, n)| Vec3::from_array(n).dot(p - Vec3::from_array(at)) > WheelObstacle::STANDS)
    }

    /// How `solid` meets the wheel, or will within `reach`; `held` is how it met it at the last step.
    fn meet(&self, solid: &Hull, held: Option<&WheelObstacle>, reach: f32) -> Option<Meeting> {
        let points: Vec<Vec3> = solid.vertices.iter().map(|&v| self.local(v)).collect();
        let tread = self.tread(solid, &points);
        let side = self.side(solid, &points);
        let kept =
            |c: &Meeting| c.0 > 0.0 && held.is_some_and(|h| std::mem::discriminant(h) == std::mem::discriminant(&c.2));
        let edge = match (tread, side) {
            (Some(t), Some(s)) => {
                // The prism the faces are cut to is around the tread's circle: past it and clear of the tread is a gap.
                let clear = t.0 <= 0.0 && s.0 > 0.0;
                Some(if clear || kept(&t) || !kept(&s) && self.since(&t) <= self.since(&s) { t } else { s })
            }
            (t, s) => t.or(s),
        }?;
        if edge.0 <= -reach {
            return None;
        }
        let Some(face) = self.face(solid, reach, edge.0.abs()) else { return Some(edge) };
        // The face is a shorter way out than the edge's, or a nearer gap.
        let shorter = |share: f32| face.0 * edge.0 >= 0.0 && face.0.abs() < share * edge.0.abs();
        let takes = match edge.2 {
            WheelObstacle::Side { .. } => shorter(1.0) && face.1.dot(edge.1) < ALONGSIDE,
            // An obstacle the tread ran into keeps it, but for one the wheel would slip off to the side: the tread's way out
            // of a wall alongside is many times the wall's.
            _ if kept(&edge) => shorter(0.5),
            _ => shorter(1.0) && (kept(&face) || shorter(0.5) || self.since(&face) <= 2.0 * self.since(&edge)),
        };
        Some(if takes { face } else { edge })
    }

    /// How long the wheel has been past `meeting`'s side of the obstacle, s: the obstacle was met through the side it came
    /// past last. A gap counts as just touched: how fast the wheel moves there tells which side is next (the gap's own time
    /// does not: a wheel driving at a kerb never closes the gap to its face).
    fn since(&self, (depth, push, _): &Meeting) -> f32 {
        // At the first touch both depths are next to nothing: this much of each leaves the choice to the speeds, m (the
        // solver's setting).
        const TOUCH: f32 = 0.002;
        // Slower than this the wheel stands there, m/s: the shallower side is the one it is at (the solver's setting).
        const STILL: f32 = 0.1;
        let closing = -push.dot(Vec3::from_array(self.wheel.velocity));
        (depth.max(0.0) + TOUCH) / closing.max(STILL)
    }

    /// Against the tread: the solid cut to the tyre's width, seen along the axle, and the line on it nearest the axle.
    fn tread(&self, solid: &Hull, points: &[Vec3]) -> Option<Meeting> {
        let half = self.wheel.half_width;
        let mut cut: Vec<Vec3> = points.iter().copied().filter(|p| p.x.abs() <= half).collect();
        for &(i, j) in &solid.edges {
            let (a, b) = (points[i], points[j]);
            for x in [-half, half] {
                if (a.x - x) * (b.x - x) < 0.0 {
                    cut.push(a + (b - a) * ((x - a.x) / (b.x - a.x)));
                }
            }
        }
        // The nearest point of the points' hull to the axle is on the line between two of them; of the lines that share it
        // (an edge along the axle, or one that ends there), the one the tread presses most of.
        let width = |a: Vec3, b: Vec3, d: f32| {
            const JUST_IN: f32 = 0.005; // m, the solver's setting
            let radius = self.wheel.radius.max(d.sqrt()) + JUST_IN;
            let [start, end] = WheelObstacle::pressed([a.y, a.z], [b.y - a.y, b.z - a.z], radius);
            (b.x - a.x).abs() * (end - start)
        };
        let mut best: Option<(f32, Vec3, [Vec3; 2])> = None;
        for (k, &a) in cut.iter().enumerate() {
            for &b in &cut[k..] {
                let near = nearest(a.with_x(0.0), b.with_x(0.0));
                let d = near.length_squared();
                let better = best.is_none_or(|(e, _, [p, q])| {
                    d < e * (1.0 - 1e-5) || d <= e * (1.0 + 1e-5) && width(a, b, d) > width(p, q, e)
                });
                if better {
                    best = Some((d, near, [a, b]));
                }
            }
        }
        let (d2, near, line) = best?;
        // The axle inside the solid: no side of it is nearer than another.
        if d2 < 1e-6 || cut.iter().any(|p| p.with_x(0.0).dot(near) < d2 * 0.99) {
            return None;
        }
        let distance = d2.sqrt();
        // Where along the line, for its height over the ground.
        let run = (line[1] - line[0]).with_x(0.0).length_squared();
        let t = if run < 1e-12 { 0.0 } else { (near - line[0].with_x(0.0)).dot((line[1] - line[0]).with_x(0.0)) / run };
        if !self.stands(self.world(line[0].lerp(line[1], t))) {
            return None;
        }
        let push = (self.world(-near) - self.centre) / distance;
        Some((self.wheel.radius - distance, push, WheelObstacle::Tread(line.map(|p| self.world(p).to_array()))))
    }

    /// Against a face: the solid cut to the tread's circle (an eight-sided prism around it), as far past the nearer face as
    /// its furthest point and at the middle of what is past it (a kerb along the wheel meets the whole length of it, not
    /// one end).
    fn side(&self, solid: &Hull, points: &[Vec3]) -> Option<Meeting> {
        const SIDES: usize = 8;
        let turn = std::f32::consts::TAU / SIDES as f32;
        let flat = self.wheel.radius;
        let corner = flat / libm::cosf(0.5 * turn);
        let walls: [Vec3; SIDES] = std::array::from_fn(|k| {
            let (s, c) = libm::sincosf(turn * k as f32);
            Vec3::new(0.0, c, s)
        });
        // The extremes are at the solid's corners in the prism, where its edges leave the prism, and where the prism's edges
        // cross the solid.
        let mut ends: Vec<Vec3> = Vec::new();
        for &(i, j) in &solid.edges {
            if let Some((t0, t1)) = within(points[i], points[j] - points[i], walls.iter().map(|&w| (w, flat))) {
                ends.extend([t0, t1].map(|t| points[i].lerp(points[j], t)));
            }
        }
        let reach = self.wheel.half_width * 4.0;
        for k in 0..SIDES {
            let (s, c) = libm::sincosf(turn * (k as f32 + 0.5));
            let from = Vec3::new(-reach, corner * c, corner * s);
            let along = Vec3::X * (2.0 * reach);
            let planes = solid
                .planes
                .iter()
                .map(|&(n, d)| (Vec3::from_array(self.axes.map(|a| a.dot(n))), d - n.dot(self.centre)));
            if let Some((t0, t1)) = within(from, along, planes) {
                ends.extend([t0, t1].map(|t| from + along * t));
            }
        }
        ends.retain(|&p| self.stands(self.world(p)));
        let low = ends.iter().copied().min_by(|a, b| a.x.total_cmp(&b.x))?;
        let high = ends.iter().copied().max_by(|a, b| a.x.total_cmp(&b.x))?;
        let half = self.wheel.half_width;
        let (outer, inner) = (half - low.x, high.x + half);
        let middle = |furthest: Vec3, past: &dyn Fn(Vec3) -> f32| {
            let (sum, weight) = ends.iter().fold((Vec3::ZERO, 0.0), |(sum, weight), &p| {
                let w = past(p).max(0.0);
                (sum + p * w, weight + w)
            });
            let at = if weight > 0.0 { (sum / weight).with_x(furthest.x) } else { furthest };
            self.world(at).to_array()
        };
        // Further in than the wheel is wide, the solid's edge is past it: the wheel is on the solid, whose top meets the
        // tread. By the way back to that edge a wheel sliding across a wide slab was pushed ever harder, and thrown on past
        // the middle.
        if outer.min(inner) > 2.0 * half {
            return None;
        }
        Some(if outer < inner {
            (outer, -self.axes[0], WheelObstacle::Side { at: middle(low, &|p| half - p.x), outer: true })
        } else {
            (inner, self.axes[0], WheelObstacle::Side { at: middle(high, &|p| p.x + half), outer: false })
        })
    }

    /// Against a flat face of the solid turned to the wheel: the wheel's own nearer face (its rim is the shoulder) cut to
    /// the solid, as far as its deepest point has to go along the normal to leave it. Of several faces the shortest way,
    /// where it is shorter than `least`.
    fn face(&self, solid: &Hull, reach: f32, mut least: f32) -> Option<Meeting> {
        const RIM: usize = 16;
        let (axle, radius) = (self.axes[0], self.wheel.radius);
        // About the wheel's centre, world axes.
        let planes: Vec<(Vec3, f32)> = solid.planes.iter().map(|&(n, d)| (n, d - n.dot(self.centre))).collect();
        let ground = self.wheel.ground.map(|(at, n)| {
            let n = Vec3::from_array(n);
            (-n, n.dot(self.centre - Vec3::from_array(at)) - WheelObstacle::STANDS)
        });
        let turns: [(f32, f32); RIM] =
            std::array::from_fn(|r| libm::sincosf(std::f32::consts::TAU / RIM as f32 * r as f32));
        let (mut shape, mut spare) = (Vec::with_capacity(2 * RIM), Vec::with_capacity(2 * RIM));
        let mut best = None;
        'faces: for (k, &(n, d)) in planes.iter().enumerate() {
            let lean = n.dot(axle);
            if d >= 0.0 || lean.abs() < SHOULDER {
                continue;
            }
            let near = -axle * (self.wheel.half_width * lean.signum());
            let down = (axle * lean - n).try_normalize().unwrap_or(self.axes[1]);
            let across = axle.cross(down);
            // Moved up to the solid by the reach, so that one not touched yet is found at its gap.
            shape.clear();
            shape.extend(turns.iter().map(|&(s, c)| near + (down * c + across * s) * radius - n * reach));
            // The solid's far side does not count: a triangle has no thickness.
            let sides =
                planes.iter().enumerate().filter(|&(j, (m, _))| j != k && m.dot(n) > -0.5).map(|(_, side)| side);
            for &(m, d) in ground.iter().chain(sides) {
                clip(&mut shape, &mut spare, m, d);
            }
            let out = |p: Vec3| {
                let way = |&(m, d): &(Vec3, f32)| (m.dot(n) > 1e-3).then(|| (d - m.dot(p)) / m.dot(n));
                planes.iter().filter_map(way).fold(f32::MAX, f32::min) - reach
            };
            let mut depth = -reach;
            for &p in &shape {
                depth = depth.max(out(p));
                if depth >= least {
                    continue 'faces;
                }
            }
            if depth <= -reach {
                continue;
            }
            least = depth;
            let (sum, weight) = shape.iter().fold((Vec3::ZERO, 0.0), |(sum, weight), &p| {
                // Not touching yet, the point that will first.
                let w = if depth > 0.0 { out(p).max(0.0) } else { f32::from(u8::from(out(p) >= depth)) };
                (sum + p * w, weight + w)
            });
            let middle = sum / weight;
            let at = self.centre + middle + n * (d - n.dot(middle));
            best = Some((depth, n, WheelObstacle::Face { at: at.to_array(), normal: n.to_array(), reach: depth - d }));
        }
        best
    }
}

/// Cuts the convex polygon `shape` to `n . p <= d`; `spare` is scratch.
pub(crate) fn clip(shape: &mut Vec<Vec3>, spare: &mut Vec<Vec3>, n: Vec3, d: f32) {
    if shape.iter().all(|p| n.dot(*p) <= d) {
        return;
    }
    spare.clear();
    for (k, &p) in shape.iter().enumerate() {
        let q = shape[(k + 1) % shape.len()];
        let (past, next) = (n.dot(p) - d, n.dot(q) - d);
        if past <= 0.0 {
            spare.push(p);
        }
        if past * next < 0.0 {
            spare.push(p.lerp(q, past / (past - next)));
        }
    }
    std::mem::swap(shape, spare);
}

/// The point of the segment `a..b` nearest the origin.
pub(crate) fn nearest(a: Vec3, b: Vec3) -> Vec3 {
    let d = b - a;
    let l = d.length_squared();
    if l < 1e-12 {
        a
    } else {
        a + d * (-a.dot(d) / l).clamp(0.0, 1.0)
    }
}

/// The part `t0..t1` of `from + along t`, `t` in 0..1, behind every plane.
pub(crate) fn within(from: Vec3, along: Vec3, planes: impl Iterator<Item = (Vec3, f32)>) -> Option<(f32, f32)> {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (n, d) in planes {
        let (start, rate) = (n.dot(from) - d, n.dot(along));
        if rate.abs() < 1e-7 {
            if start > 1e-4 {
                return None;
            }
        } else if rate < 0.0 {
            t0 = t0.max(-start / rate);
        } else {
            t1 = t1.min(-start / rate);
        }
        // A flat solid's two sides cross a line at one point.
        if t0 > t1 + 1e-4 {
            return None;
        }
    }
    Some((t0, t1.max(t0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Placement;

    const RADIUS: f32 = 0.32;
    const HALF: f32 = 0.1;

    /// A wheel standing on z = 0 at `x`, `y`, its axle along +x, driving along -y at `v`.
    fn wheel(x: f32, y: f32, v: f32) -> WheelDisc {
        WheelDisc {
            centre: [x, y, RADIUS],
            axle: [1.0, 0.0, 0.0],
            velocity: [0.0, -v, 0.0],
            radius: RADIUS,
            half_width: HALF,
            ground: Some(([x, y, 0.0], [0.0, 0.0, 1.0])),
        }
    }

    /// A block `low..high` as scenery.
    fn block(low: [f32; 3], high: [f32; 3]) -> Scenery {
        let v: Vec<[f32; 3]> =
            (0..8).map(|k| std::array::from_fn(|a| if k >> a & 1 == 0 { low[a] } else { high[a] })).collect();
        Scenery::of([Placement { key: 0, vertices: &v, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] }])
    }

    fn only(found: Vec<Against>) -> WheelObstacle {
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].1
    }

    /// The point a tread obstacle meets the wheel at.
    fn met(w: &WheelDisc, line: [[f32; 3]; 2]) -> Vec3 {
        let c = Vec3::from_array(w.centre).with_x(0.0);
        nearest(Vec3::from_array(line[0]).with_x(0.0) - c, Vec3::from_array(line[1]).with_x(0.0) - c) + c
    }

    #[test]
    fn a_kerb_ahead_meets_the_tread_at_its_top_edge_and_not_once_it_is_the_ground() {
        let kerb = block([-1.0, -5.0, -0.5], [1.0, -0.5, 0.1]);
        // The tread reaches a 0.1 m edge 0.232 m ahead of the axle.
        assert!(against(&wheel(0.0, -0.25, 0.0), 0.007, &[], &[], &kerb).is_empty());
        let w = wheel(0.0, -0.3, 0.0);
        let WheelObstacle::Tread(line) = only(against(&w, 0.007, &[], &[], &kerb)) else { panic!("the tread") };
        assert!((met(&w, line) - Vec3::new(0.0, -0.5, 0.1)).length() < 1e-4, "{line:?}");
        // The whole width of it, square on or turned a little.
        for turn in [0.0f32, 0.02, -0.02] {
            let turned = WheelDisc { axle: [turn.cos(), turn.sin(), 0.0], ..w };
            let WheelObstacle::Tread(line) = only(against(&turned, 0.007, &[], &[], &kerb)) else {
                panic!("the tread")
            };
            let mut ends = line.map(|p| p[0]);
            ends.sort_by(f32::total_cmp);
            assert!((ends[0] + HALF).abs() < 5e-3 && (ends[1] - HALF).abs() < 5e-3, "{turn}: {line:?}");
        }
        // Coming at speed it is reported a step early.
        assert_eq!(against(&wheel(0.0, -0.2, 20.0), 0.007, &[], &[], &kerb).len(), 1);
        // On top, the kerb is the ground under the wheel.
        let mut up = wheel(0.0, -0.6, 0.0);
        up.centre[2] += 0.1;
        up.ground = Some(([0.0, -0.6, 0.1], [0.0, 0.0, 1.0]));
        assert!(against(&up, 0.007, &[], &[], &kerb).is_empty());
    }

    #[test]
    fn a_kerb_alongside_meets_the_face_it_stands_at() {
        let kerb = block([0.08, -5.0, -0.5], [1.0, 5.0, 0.12]);
        let WheelObstacle::Side { at, outer } = only(against(&wheel(0.0, 0.0, 0.0), 0.007, &[], &[], &kerb)) else {
            panic!("a face")
        };
        assert!(outer && (at[0] - 0.08).abs() < 1e-4 && at[2] <= 0.12 + 1e-4, "{at:?}");
        // Along its whole length: in the middle, not at the wheel's front or back.
        assert!(at[1].abs() < 1e-3, "{at:?}");
        // On the other side it is the inner face's.
        let kerb = block([-1.0, -5.0, -0.5], [-0.08, 5.0, 0.12]);
        assert!(matches!(
            only(against(&wheel(0.0, 0.0, 0.0), 0.007, &[], &[], &kerb)),
            WheelObstacle::Side { outer: false, .. }
        ));
        // Clear of the wheel, nothing.
        let kerb = block([0.12, -5.0, -0.5], [1.0, 5.0, 0.12]);
        assert!(against(&wheel(0.0, 0.0, 0.0), 0.007, &[], &[], &kerb).is_empty());
    }

    /// Sliding sideways onto a wide low slab, the wheel is pushed back by its edge until that has gone under the whole wheel,
    /// then up by its top, all the way across.
    #[test]
    fn a_wheel_that_slid_onto_a_wide_slab_is_pushed_up_by_it_not_back_to_its_edge() {
        let slab = block([0.0, -5.0, -0.5], [4.0, 5.0, 0.1]);
        let (mut held, mut aside) = (Vec::new(), 0.0f32);
        for step in 0..400 {
            let deep = 0.01 * step as f32;
            let mut w = wheel(deep - HALF, 0.0, 0.0);
            w.velocity = [7.2, 0.0, 0.0];
            held = against(&w, 1.0 / 720.0, &held, &[], &slab);
            match only(held.clone()) {
                WheelObstacle::Side { outer: true, .. } => aside = deep,
                WheelObstacle::Tread(line) => {
                    let near = line.map(Vec3::from_array);
                    assert!(near.iter().all(|p| (p.z - 0.1).abs() < 1e-4), "{deep} m on: {line:?}");
                }
                WheelObstacle::Face { normal, .. } => assert!(normal[2] > 0.99, "{deep} m on: {normal:?}"),
                other => panic!("{deep} m on: {other:?}"),
            }
        }
        assert!(aside > 0.05 && aside < 2.0 * HALF + 0.011, "pushed back to {aside} m on");
    }

    #[test]
    fn a_contact_is_made_on_the_side_the_wheel_came_past_last() {
        // Turned a degree, the wheel meets a kerb ahead at the tread's end by its inner face: the tread is still what met it.
        let kerb = block([-1.0, -5.0, -0.5], [1.0, -0.5, 0.15]);
        let mut w = wheel(0.0, 0.0, 2.0);
        let (s, c) = 1f32.to_radians().sin_cos();
        w.axle = [c, s, 0.0];
        w.centre[1] = -0.5 + (RADIUS * RADIUS - 0.17f32 * 0.17).sqrt() + 0.001;
        for step in 0..12 {
            w.centre[1] -= 2.0 / 720.0;
            w.ground = Some(([0.0, w.centre[1], 0.0], [0.0, 0.0, 1.0]));
            let found = against(&w, 1.0 / 720.0, &[], &[], &kerb);
            assert!(matches!(only(found.clone()), WheelObstacle::Tread(_)), "step {step}: {found:?}");
        }
    }

    #[test]
    fn a_contact_keeps_its_kind_while_it_lasts() {
        // A block 0.05 m into the tread's width that the wheel is 0.06 m into: at rest the face is the less deep.
        let b = block([0.05, -5.0, -0.5], [1.0, -0.26, 1.0]);
        let w = wheel(0.0, 0.0, 0.0);
        let first = against(&w, 0.007, &[], &[], &b);
        assert!(matches!(only(first.clone()), WheelObstacle::Side { .. }), "{first:?}");
        let tread = [(Source::Hull(0), WheelObstacle::Tread([[0.0; 3]; 2]))];
        assert!(matches!(only(against(&w, 0.007, &tread, &[], &b)), WheelObstacle::Tread(_)));
    }

    #[test]
    fn a_steep_ground_face_is_met_from_its_front_alone_and_its_triangles_are_one() {
        // A kerb's face at y = -0.3, 0.15 m high, facing the wheel (+y), as two triangles.
        let (l, r, t) = ([-1.0, -0.3, 0.0], [1.0, -0.3, 0.0], 0.15);
        let up = |p: [f32; 3]| [p[0], p[1], t];
        let quad = |flip: bool| {
            let tris = [[l, r, up(r)], [l, up(r), up(l)]];
            tris.map(|[a, b, c]| face(&if flip { [a, c, b] } else { [a, b, c] }).unwrap()).to_vec()
        };
        let front: Vec<Hull> = quad(true);
        let (front, back) = if front[0].planes[0].0.y > 0.0 { (front, quad(false)) } else { (quad(false), front) };
        let w = wheel(0.0, -0.1, 0.0);
        let WheelObstacle::Tread(line) = only(against(&w, 0.007, &[], &front, &Scenery::default())) else {
            panic!("the tread")
        };
        assert!((met(&w, line) - Vec3::new(0.0, -0.3, 0.15)).length() < 1e-4, "{line:?}");
        assert!(against(&w, 0.007, &[], &back, &Scenery::default()).is_empty());
    }

    #[test]
    fn a_leaning_wheel_sliding_into_a_post_meets_it_with_its_face() {
        let post = block([0.0, -0.1, -0.5], [0.3, 0.1, 3.0]);
        let (s, c) = 1.4f32.to_radians().sin_cos();
        let mut held = Vec::new();
        for step in 0..12 {
            let mut w = wheel(-HALF - 0.012 + 2.8 / 720.0 * step as f32, 0.03, 0.0);
            (w.axle, w.velocity) = ([c, 0.0, s], [2.8, 0.0, 0.0]);
            held = against(&w, 1.0 / 720.0, &held, &[], &post);
            assert!(held.iter().all(|(_, o)| matches!(o, WheelObstacle::Side { outer: true, .. })), "{step}: {held:?}");
        }
        assert_eq!(held.len(), 1);
    }

    #[test]
    fn a_thin_post_beside_the_wheel_is_found_between_the_prism_s_corners() {
        let post = block([0.09, -0.02, -0.5], [0.13, 0.02, 1.5]);
        assert!(matches!(
            only(against(&wheel(0.0, 0.0, 0.0), 0.007, &[], &[], &post)),
            WheelObstacle::Side { outer: true, .. }
        ));
    }

    #[test]
    fn a_kerb_ahead_of_a_cambered_wheel_is_the_tread_s_from_the_first_step_it_is_in_reach() {
        let kerb = block([-1.0, -5.0, -0.5], [1.0, -0.5, 0.1]);
        // The wheel comes up to the kerb's edge a hair at a time: its lean takes the edge out of the prism at its inner face.
        for k in 0..400 {
            let mut w = wheel(0.0, -0.2 - 0.0002 * k as f32, 32.4);
            w.axle = Vec3::new(1.0, 0.004, 0.08).normalize().to_array();
            let found = against(&w, 1.0 / 720.0, &[], &[], &kerb);
            assert!(found.iter().all(|(_, o)| matches!(o, WheelObstacle::Tread(_))), "{k}: {found:?}");
        }
    }

    #[test]
    fn a_wheel_drifting_off_a_post_beside_it_grazes_it_with_its_face() {
        let post = block([0.0, -0.1, -0.5], [0.3, 0.1, 3.0]);
        for (away, down) in [(0.4, 0.04), (0.0, 0.0), (-0.02, 0.3)] {
            let mut w = wheel(-HALF + 0.0005, 0.03, 0.0);
            w.velocity = [-away, 0.0, -down];
            let found = only(against(&w, 1.0 / 720.0, &[], &[], &post));
            assert!(matches!(found, WheelObstacle::Side { outer: true, .. }), "{away} {down}: {found:?}");
        }
    }

    /// The wall `x = 0` from the ground to `high`, facing the wheel (-x), as the ground mesh's two triangles.
    fn wall(high: f32) -> Vec<Hull> {
        let (near, far) = ([0.0, 5.0, 0.0], [0.0, -5.0, 0.0]);
        let up = |p: [f32; 3]| [p[0], p[1], high];
        [[near, up(far), far], [near, up(near), up(far)]].map(|t| face(&t).unwrap()).to_vec()
    }

    /// A wheel heading `deg` into the wall at `v` whose shoulder is `deep` past it.
    fn heading(deg: f32, deep: f32, v: f32) -> WheelDisc {
        let (s, c) = deg.to_radians().sin_cos();
        let mut w = wheel(deep - HALF * c - RADIUS * s, 0.0, 0.0);
        (w.axle, w.velocity) = ([c, s, 0.0], [v * s, -v * c, 0.0]);
        w
    }

    #[test]
    fn a_wall_met_at_an_angle_pushes_the_wheel_straight_off_it() {
        let faces = wall(1.0);
        assert!(faces.iter().all(|f| (f.planes[0].0 + Vec3::X).length() < 1e-6));
        let solid = block([0.0, -5.0, -0.5], [1.0, 5.0, 1.0]);
        for deg in [4.0f32, 8.0, 15.0, 30.0, 45.0, 60.0] {
            for (faces, scenery) in [(&faces[..], &Scenery::default()), (&[][..], &solid)] {
                let mut held = Vec::new();
                for deep in [-0.0004, 0.001, 0.01, 0.03] {
                    let w = heading(deg, deep, 8.0);
                    held = against(&w, 1.0 / 720.0, &held, faces, scenery);
                    let WheelObstacle::Face { at, normal, reach } = only(held.clone()) else {
                        panic!("{deg} {deep}: {held:?}")
                    };
                    let (at, normal) = (Vec3::from_array(at), Vec3::from_array(normal));
                    assert!((normal + Vec3::X).length() < 1e-5 && at.x.abs() < 1e-5, "{deg} {deep}: {at} {normal}");
                    let found = reach - normal.dot(Vec3::from_array(w.centre) - at);
                    assert!((found - deep).abs() < 1e-4, "{deg} {deep}: {found}");
                    // Pressed at the front of the wheel, about its hub's height.
                    assert!(at.y < 0.0 && (at.z - RADIUS).abs() < 0.1, "{deg} {deep}: {at}");
                }
            }
        }
    }

    #[test]
    fn a_wall_alongside_is_not_kept_by_the_tread_that_met_it_first() {
        let tread = [(Source::Ground(0), WheelObstacle::Tread([[0.0; 3]; 2]))];
        let found = against(&heading(5.0, 0.01, 8.0), 1.0 / 720.0, &tread, &wall(1.0), &Scenery::default());
        assert!(matches!(only(found.clone()), WheelObstacle::Face { .. }), "{found:?}");
        // Nearly straight on, the wall is the tread's.
        let found = against(&heading(85.0, 0.01, 8.0), 1.0 / 720.0, &[], &wall(1.0), &Scenery::default());
        assert!(matches!(only(found.clone()), WheelObstacle::Tread(_)), "{found:?}");
    }

    #[test]
    fn a_kerb_met_at_an_angle_presses_what_stands_below_its_top() {
        // The shoulder reaches less far forward at the kerb's height than at the hub's.
        let (deg, high) = (8.0f32, 0.1f32);
        let w = heading(deg, 0.02, 8.0);
        let found = only(against(&w, 1.0 / 720.0, &[], &wall(high), &Scenery::default()));
        let WheelObstacle::Face { at, normal, reach } = found else { panic!("{found:?}") };
        let depth = reach - Vec3::from_array(normal).dot(Vec3::from_array(w.centre) - Vec3::from_array(at));
        let forward = (RADIUS * RADIUS - (RADIUS - high).powi(2)).sqrt();
        let expected = 0.02 - (RADIUS - forward) * deg.to_radians().sin();
        assert!((depth - expected).abs() < 1.5e-3 && at[2] < high, "{depth} {expected} {at:?}");
    }
}
