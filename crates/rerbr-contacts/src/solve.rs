//! The impulse solver: sequential impulses on the body's velocities over the contact rows, with restitution by the
//! closing speed, Coulomb friction and a capped velocity bias on the depth.

use glam::{Mat3, Quat, Vec3};
use rerbr_car_contract::{BodyRead, CarPose};

use crate::find::Contact;

/// Restitution below this closing speed is 0 (m/s): resting and grazing contacts do not bounce. The solver's
/// setting, not a measurement (the measured fit starts at 1 m/s).
const BOUNCE_SPEED: f32 = 0.5;
/// The floor of [`restitution`] at high closing speed: rigid-barrier tests at 47-57 km/h give 0.11-0.19, NHTSA
/// car-to-car 0.09-0.16 (`rose-2006-restitution-crush-analysis`, `arxiv-2006-car-collision-restitution`).
const RESTITUTION_FLOOR: f32 = 0.12;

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
/// The speed the solver pushes a contact of depth `depth` out at, m/s: `(depth - SLOP) / PUSH_TIME`, from 0 within the
/// slop to [`PUSH_SPEED`]. It is the body's real velocity along the normal, so a body held against a surface a little
/// past the slop reads this speed while it does not move (5.8 mm: 16 mm/s, 0.058 km/h).
pub fn push_speed(depth: f32) -> f32 {
    ((depth - SLOP).max(0.0) / PUSH_TIME).min(PUSH_SPEED)
}

/// Solver iterations per step (the solver's setting).
const ITERATIONS: usize = 10;

/// The body as the solver sees it: velocities (world), inverse mass and inverse inertia (world), centre of gravity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub(crate) v: Vec3,
    pub(crate) w: Vec3,
    pub(crate) inv_mass: f32,
    pub(crate) inv_inertia: Mat3,
    pub(crate) cg: Vec3,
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
    pub(crate) const FIXED: Body =
        Body { v: Vec3::ZERO, w: Vec3::ZERO, inv_mass: 0.0, inv_inertia: Mat3::ZERO, cg: Vec3::ZERO };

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
pub(crate) struct Pair {
    pub(crate) a: usize,
    pub(crate) b: Option<usize>,
    pub(crate) c: Contact,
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
pub(crate) fn solve_pairs(bodies: &mut [Body], pairs: &[Pair]) -> Vec<(usize, Vec3, Vec3)> {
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
            let push = push_speed(c.depth);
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
    use crate::fixtures::{frustum, hull_at};
    use crate::{find, Placement, Scenery, Source};

    /// A body at rest on a plane 5.8 mm deep is left moving along the normal at the push speed, not at rest: the depth's
    /// bias is its velocity (so a car held by its tyres against scenery reads that speed, `push_speed`).
    #[test]
    fn a_body_resting_past_the_slop_keeps_the_push_speed() {
        let mut body = Body {
            v: Vec3::ZERO,
            w: Vec3::ZERO,
            inv_mass: 1.0 / 1200.0,
            inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0)),
            cg: Vec3::new(0.0, 0.0, 0.5),
        };
        let at = |depth| Contact::new(Vec3::ZERO, Vec3::Z, depth, Source::Ground(0));
        solve(&mut body, &[at(0.0058)]);
        assert!((body.v.z - push_speed(0.0058)).abs() < 1e-4, "{}", body.v.z);
        assert!((push_speed(0.0058) - 0.016).abs() < 1e-6);
        let mut body = Body { v: Vec3::ZERO, ..body };
        solve(&mut body, &[at(0.004)]);
        assert_eq!(body.v, Vec3::ZERO, "within the slop nothing is pushed");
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
