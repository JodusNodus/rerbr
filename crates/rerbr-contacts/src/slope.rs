//! The ground under a wheel where it is not one plane to it: the foot and the crest of a bank or a kerb with a sloped face.
//!
//! The car stands each wheel on the plane of the face under its hub. Where that face meets one turned well away from it, the
//! tyre touches the next face before the hub is over it (a slope of `a` at `R tan(a/2)` before its foot), and stays on
//! the last one's edge after its plane has gone. Here the tyre is a ball of its radius against the faces themselves, so the load
//! builds and falls away as the wheel rolls over the edge, and goes from one face to the next without a jump. On ground
//! whose faces turn less than [`TURN`] nothing is found and the plane under the hub stands.

use glam::Vec3;
use rerbr_car_contract::{WheelDisc, WheelObstacle};

use crate::find::in_triangle;
use crate::wheel::{clip, nearest};

/// Two faces turned from each other by less than this angle's cosine are one ground to a tyre (15 degrees: its contact
/// patch, some 0.15 m of a 0.3 m tyre, covers twice that). A setting of ours.
const TURN: f32 = 0.966;
/// A face that stands no higher than this over another's plane anywhere is not in front of it, m (the solver's
/// setting).
const OVER: f32 = 0.002;
/// The faces that matter to a wheel are within this many times its reach: the plane of a bank of up to 60 degrees, run
/// on past the bank's end, comes to a wheel that high over it (the solver's setting).
pub const FAR: f32 = 2.0;

/// A face of the ground: its corners, its unit normal and its bounds.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub corners: [Vec3; 3],
    pub normal: Vec3,
    low: Vec3,
    high: Vec3,
}

impl Face {
    /// The face `[v0, v1, v2]`, outward `(v2 - v0) x (v1 - v0)`; none for a degenerate one.
    pub fn of(tri: &[[f32; 3]; 3]) -> Option<Face> {
        let [a, b, c] = tri.map(Vec3::from_array);
        let normal = (c - a).cross(b - a).try_normalize()?;
        Some(Face { corners: [a, b, c], normal, low: a.min(b).min(c), high: a.max(b).max(c) })
    }

    fn over(&self, p: Vec3) -> f32 {
        self.normal.dot(p - self.corners[0])
    }

    /// The point of it nearest `p` (Ericson, Real-Time Collision Detection, 5.1.5).
    fn nearest(&self, p: Vec3) -> Vec3 {
        let [a, b, c] = self.corners;
        let foot = p - self.normal * self.over(p);
        if in_triangle(foot, a, b, c, self.normal) {
            return foot;
        }
        [(a, b), (b, c), (c, a)]
            .map(|(u, v)| p + nearest(u - p, v - p))
            .into_iter()
            .min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p)))
            .unwrap_or(a)
    }

    /// Whether some of it stands in front of the plane through `at` with the normal `n`.
    fn before(&self, at: Vec3, n: Vec3) -> bool {
        self.corners.iter().any(|&v| n.dot(v - at) > OVER)
    }
}

/// How far a wheel's tread may come in a step of `dt`, and a margin, m.
fn reach(wheel: &WheelDisc, dt: f32) -> f32 {
    Vec3::from_array(wheel.velocity).length() * dt + 0.01
}

/// The box round `wheel` with the faces that matter to it.
fn around(wheel: &WheelDisc, dt: f32) -> impl Fn(&Face) -> bool {
    let (centre, far) = (Vec3::from_array(wheel.centre), Vec3::splat(FAR * (wheel.radius + reach(wheel, dt))));
    let (low, high) = (centre - far, centre + far);
    move |f| f.low.cmple(high).all() && f.high.cmpge(low).all()
}

/// Whether a face of `faces` near `wheel` is turned from the ground it was on at the last step, so that [`under`] has
/// something to look at.
pub fn broken<'a>(wheel: &WheelDisc, dt: f32, faces: impl IntoIterator<Item = &'a Face>) -> bool {
    let around = around(wheel, dt);
    let ground = wheel.ground.map(|(_, n)| Vec3::from_array(n));
    faces.into_iter().any(|f| ground.is_none_or(|n| f.normal.dot(n) < TURN) && around(f))
}

/// A part of the ground the tread is on: how deep, where, along what, and the face it is on.
struct Patch {
    depth: f32,
    at: Vec3,
    push: Vec3,
    face: Vec3,
}

/// What `wheel` touches of the ground `faces` (those a wheel can stand on), or will within `dt`, where the plane under its
/// hub (`point`, `normal`) is not all of it: that contact first, then the faces in front of it. None where that plane is
/// the whole ground.
pub fn under<'a>(
    wheel: &WheelDisc,
    dt: f32,
    (point, normal): (Vec3, Vec3),
    faces: impl IntoIterator<Item = &'a Face>,
) -> Vec<WheelObstacle> {
    let (centre, radius, reach) = (Vec3::from_array(wheel.centre), wheel.radius, reach(wheel, dt));
    let around = around(wheel, dt);
    let (own, turned): (Vec<&Face>, Vec<&Face>) =
        faces.into_iter().filter(|f| around(f) && f.over(centre) > 0.0).partition(|f| f.normal.dot(normal) >= TURN);
    let mut patches: Vec<Patch> = turned
        .iter()
        .filter(|f| f.before(point, normal))
        .filter_map(|f| {
            let at = f.nearest(centre);
            let distance = at.distance(centre);
            // Beside the tread a ball reaches further than the wheel.
            let depth = (radius - distance).min(radius - from_axle(wheel, f)?);
            (depth > -reach && distance > 1e-3).then(|| Patch {
                depth,
                at,
                push: (centre - at) / distance,
                face: f.normal,
            })
        })
        .collect();
    let gap = normal.dot(centre - point);
    let foot = centre - normal * gap;
    // Out of the wheel's reach the plane under the hub has no edge to it.
    let whole = gap > radius + reach
        || own.iter().any(|f| {
            let [a, b, c] = f.corners;
            f.over(foot).abs() < 10.0 * OVER && in_triangle(foot, a, b, c, f.normal)
        });
    if patches.is_empty() && (whole || turned.is_empty()) {
        return Vec::new();
    }
    // Past the end of the ground under the hub the tread is on its edge.
    let edge = own.iter().map(|f| f.nearest(centre)).min_by(|p, q| p.distance(centre).total_cmp(&q.distance(centre)));
    let (at, push) =
        edge.filter(|_| !whole).and_then(|at| Some((at, (centre - at).try_normalize()?))).unwrap_or((point, normal));
    let hub = Patch { depth: radius - push.dot(centre - at), at, push, face: normal };
    patches.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let (mut met, mut seen) = (vec![hub], vec![(at, normal)]);
    for p in patches {
        // One part of the tread is on one face: not on a second that goes on where the first ends, or behind it.
        if seen.iter().any(|(at, face)| face.dot(p.at - *at) <= OVER) {
            continue;
        }
        seen.push((p.at, p.face));
        if met.iter().all(|q| p.push.dot(q.push) < TURN) {
            met.push(p);
        }
    }
    met.iter()
        .enumerate()
        .map(|(k, p)| WheelObstacle::Ground {
            at: p.at.to_array(),
            normal: p.push.to_array(),
            reach: if k == 0 { radius } else { p.push.dot(centre - p.at) + p.depth },
            under: k == 0,
        })
        .collect()
}

/// How near the axle `face` comes within the tyre's width, m; none where it does not reach that.
fn from_axle(wheel: &WheelDisc, face: &Face) -> Option<f32> {
    let (centre, axle) = (Vec3::from_array(wheel.centre), Vec3::from_array(wheel.axle));
    let (mut shape, mut spare) = (face.corners.map(|v| v - centre).to_vec(), Vec::new());
    for side in [axle, -axle] {
        clip(&mut shape, &mut spare, side, wheel.half_width);
    }
    let across = |v: Vec3| v - axle * axle.dot(v);
    (0..shape.len()).map(|k| nearest(across(shape[k]), across(shape[(k + 1) % shape.len()])).length()).reduce(f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f32 = 0.3;

    /// The ground through the points `(y, z)`, from +y to -y, across x.
    fn ground(line: &[(f32, f32)]) -> Vec<Face> {
        line.windows(2)
            .flat_map(|w| {
                let at = |x: f32, (y, z): (f32, f32)| [x, y, z];
                let [a, b, c, d] = [at(-9.0, w[0]), at(9.0, w[0]), at(9.0, w[1]), at(-9.0, w[1])];
                [[a, b, c], [a, c, d]].map(|t| Face::of(&t).unwrap())
            })
            .collect()
    }

    /// A bank of `deg` that rises `h` from `y` 0 on, the way to -y.
    fn bank(deg: f32, h: f32) -> Vec<Face> {
        ground(&[(9.0, 0.0), (0.0, 0.0), (-h / deg.to_radians().tan(), h), (-9.0, h)])
    }

    /// A wheel at `(y, z)` and the plane of the face of `faces` under its hub.
    fn over(faces: &[Face], y: f32, z: f32) -> (WheelDisc, (Vec3, Vec3)) {
        let centre = Vec3::new(0.0, y, z);
        let (height, normal) = faces
            .iter()
            .filter(|f| f.low.y <= y && y <= f.high.y)
            .map(|f| (f.over(centre) / f.normal.z, f.normal))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        let point = centre - Vec3::Z * height;
        let wheel = WheelDisc {
            centre: centre.to_array(),
            axle: [1.0, 0.0, 0.0],
            velocity: [0.0; 3],
            radius: RADIUS,
            half_width: 0.1,
            ground: Some((point.to_array(), normal.to_array())),
        };
        (wheel, (point, normal))
    }

    /// The parts of `faces` a wheel at `(y, z)` is on, each its depth and its push; the plane under the hub's first.
    fn met(faces: &[Face], y: f32, z: f32) -> Vec<(f32, Vec3)> {
        let (wheel, (point, normal)) = over(faces, y, z);
        let centre = Vec3::from_array(wheel.centre);
        let found = if broken(&wheel, 0.0, faces) { under(&wheel, 0.0, (point, normal), faces) } else { Vec::new() };
        if found.is_empty() {
            return vec![(RADIUS - normal.dot(centre - point), normal)];
        }
        let part = |o: &WheelObstacle| {
            let WheelObstacle::Ground { at, normal, reach, .. } = *o else { panic!("{o:?}") };
            let n = Vec3::from_array(normal);
            (reach - n.dot(centre - Vec3::from_array(at)), n)
        };
        found.iter().map(part).collect()
    }

    fn deepest(parts: &[(f32, Vec3)]) -> f32 {
        parts.iter().map(|p| p.0).fold(f32::MIN, f32::max)
    }

    #[test]
    fn a_wheel_touches_a_bank_before_its_foot_by_its_radius_and_the_tangent_of_half_the_angle() {
        for deg in [20.0f32, 30.0, 45.0, 59.0] {
            let faces = bank(deg, 0.3);
            // Rolling on the flat, just off it.
            let first =
                (0..4000).map(|k| 0.4 - k as f32 * 1e-4).find(|&y| deepest(&met(&faces, y, RADIUS + 1e-4)) > 0.0);
            let (first, due) = (first.unwrap(), RADIUS * (0.5 * deg.to_radians()).tan());
            assert!((first - due).abs() < 2e-3, "{deg}: {first} {due}");
        }
    }

    #[test]
    fn a_wheel_rolls_over_a_bank_with_no_jump_at_its_foot_or_its_crest() {
        for (deg, h) in [(20.0f32, 0.1f32), (30.0, 0.05), (45.0, 0.1), (59.0, 0.15), (45.0, -0.1), (59.0, -0.15)] {
            let faces = bank(deg.copysign(h), h);
            // The way of a wheel pressed 1 cm deep, and what it is pressed by there.
            let (mut last, mut most, mut steepest) = (None::<(f32, Vec3)>, 0.0f32, 0.0f32);
            for k in 0..1000 {
                let y = 0.4 - k as f32 * 1e-3;
                let (mut low, mut high) = (h.min(0.0) + 0.1, h.max(0.0) + 0.5);
                for _ in 0..30 {
                    let z = 0.5 * (low + high);
                    (low, high) = if deepest(&met(&faces, y, z)) > 0.01 { (z, high) } else { (low, z) };
                }
                let push: Vec3 = met(&faces, y, high).iter().map(|&(d, n)| n * d.max(0.0)).sum();
                if let Some((z, p)) = last {
                    (most, steepest) = (most.max((push - p).length()), steepest.max((high - z).abs()));
                }
                last = Some((high, push));
            }
            // It climbs a face of 59 degrees 1.7 mm a step. On the plane under the hub alone it jumps by centimetres at the
            // foot and the crest.
            assert!(most < 2e-3 && steepest < 2e-3, "{deg} {h}: push {most}, height {steepest}");
            assert!((last.unwrap().0 - (h + RADIUS - 0.01)).abs() < 1e-3);
        }
    }

    #[test]
    fn a_bank_s_plane_does_not_reach_a_wheel_past_its_crest() {
        // Over the bank's last centimetre, 2 cm above its top.
        let faces = bank(59.0, 0.1);
        let crest = -0.1 / 59.0f32.to_radians().tan();
        assert!(deepest(&met(&faces, crest + 0.01, 0.1 + RADIUS + 0.02)) < 0.0);
    }

    #[test]
    fn gentle_ground_is_the_plane_under_the_hub_s() {
        // Up at 11 degrees, over the top and down at 13.
        let crest = ground(&[(9.0, 0.0), (0.0, 0.0), (-1.0, 0.2), (-3.0, 0.2), (-9.0, -1.2)]);
        for k in 0..600 {
            let (wheel, _) = over(&crest, 1.0 - k as f32 * 0.01, 0.4);
            assert!(!broken(&WheelDisc { velocity: [0.0, -30.0, 0.0], ..wheel }, 1.0 / 720.0, &crest));
        }
    }
}
