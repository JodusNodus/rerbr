//! The impulse solver: sequential impulses on the body's velocities over the contact rows, with restitution by the
//! closing speed and Coulomb friction, and a second pass that works the depth off as a push on the pose alone (split
//! impulse: Catto's pseudo-velocities), so the velocities carry only the collision's impulses.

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
/// (m/s): the pose's push, independent of the step (the solver's settings).
const SLOP: f32 = 0.005;
const PUSH_TIME: f32 = 0.05;
const PUSH_SPEED: f32 = 1.0;
/// The speed the solver pushes a contact of depth `depth` out at, m/s: `(depth - SLOP) / PUSH_TIME`, from 0 within the
/// slop to [`PUSH_SPEED`]. The pose moves by it for the step and the body's velocity never holds it ([`Push`]).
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
    pub(crate) fn inverse_along(&self, p: Vec3, n: Vec3) -> f32 {
        let r = p - self.cg;
        self.inv_mass + n.dot((self.inv_inertia * r.cross(n)).cross(r))
    }

    fn apply(&mut self, p: Vec3, j: Vec3) {
        self.v += j * self.inv_mass;
        self.w += self.inv_inertia * (p - self.cg).cross(j);
    }
}

/// The push that works the contacts' depth off: a linear (m/s) and an angular (rad/s) velocity about the centre of
/// gravity that moves the pose for one step and is then dropped. The caller multiplies by the step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    pub v: Vec3,
    pub w: Vec3,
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
/// give it, and the [`Push`] that works the depth off in time, not in steps, so the result does not depend on the step.
pub fn solve(body: &mut Body, contacts: &[Contact]) -> (Vec<(Vec3, Vec3)>, Push) {
    let mut bodies = [*body];
    let pairs: Vec<Pair> = contacts.iter().map(|&c| Pair { a: 0, b: None, c }).collect();
    let (impulses, push) = solve_pairs(&mut bodies, &pairs);
    *body = bodies[0];
    (impulses.into_iter().map(|(_, p, j)| (p, j)).collect(), push[0])
}

/// Sequential impulses over `bodies` and the contact `pairs` between them: a non-negative normal impulse on the
/// relative velocity, restitution by the closing speed, Coulomb friction; then a pass over the depths on pseudo-velocities
/// that start at rest and are not left in the bodies. Each pair's total impulse on its `a` (its `b` took the
/// opposite), with the pair's index, and each body's [`Push`].
pub(crate) fn solve_pairs(bodies: &mut [Body], pairs: &[Pair]) -> (Vec<(usize, Vec3, Vec3)>, Vec<Push>) {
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
            Row { p, t, k, target: bounce, j: [0.0; 3] }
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
    let impulses = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (i, r.p.c.point, r.p.c.normal * r.j[0] + r.t[0] * r.j[1] + r.t[1] * r.j[2]))
        .filter(|(_, _, j)| j.length_squared() > 0.0)
        .collect();
    (impulses, push_pass(bodies, &rows.iter().map(|r| (r.p, r.k[0])).collect::<Vec<_>>()))
}

/// The split impulse: the bodies' pseudo-velocities that open each row with depth past the slop at its
/// [`push_speed`] along the normal, a non-negative pseudo-impulse per row, no friction, from rest. `rows` are the
/// pairs with their normal's effective mass.
fn push_pass(bodies: &[Body], rows: &[(Pair, f32)]) -> Vec<Push> {
    let mut pseudo: Vec<Body> = bodies.iter().map(|b| Body { v: Vec3::ZERO, w: Vec3::ZERO, ..*b }).collect();
    let rows: Vec<(Pair, f32, f32)> =
        rows.iter().map(|&(p, k)| (p, k, push_speed(p.c.depth))).filter(|r| r.2 > 0.0).collect();
    let mut j = vec![0.0f32; rows.len()];
    for _ in 0..ITERATIONS {
        for (row, (p, k, target)) in rows.iter().enumerate() {
            let at = p.c.point;
            let vn =
                (pseudo[p.a].velocity_at(at) - p.b.map_or(Vec3::ZERO, |b| pseudo[b].velocity_at(at))).dot(p.c.normal);
            let total = (j[row] + k * (target - vn)).max(0.0);
            let dj = p.c.normal * (total - j[row]);
            j[row] = total;
            pseudo[p.a].apply(at, dj);
            if let Some(b) = p.b {
                pseudo[b].apply(at, -dj);
            }
        }
    }
    pseudo.iter().map(|b| Push { v: b.v, w: b.w }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{frustum, hull_at};
    use crate::{find, Placement, Scenery, Source};

    /// A body at rest on a plane 5.8 mm deep stays at rest: the depth is worked off by the push on its pose alone
    /// (`push_speed` along the normal), not by a velocity it keeps. A deep contact's push is capped, and the
    /// velocities carry none of it.
    #[test]
    fn a_body_resting_past_the_slop_is_pushed_out_without_velocity() {
        let mut body = Body {
            v: Vec3::ZERO,
            w: Vec3::ZERO,
            inv_mass: 1.0 / 1200.0,
            inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0)),
            cg: Vec3::new(0.0, 0.0, 0.5),
        };
        let at = |depth| Contact::new(Vec3::ZERO, Vec3::Z, depth, Source::Ground(0));
        let (impulses, push) = solve(&mut body, &[at(0.0058)]);
        assert_eq!((body.v, body.w), (Vec3::ZERO, Vec3::ZERO));
        assert!(impulses.is_empty());
        assert!((push.v.z - push_speed(0.0058)).abs() < 1e-4, "{}", push.v.z);
        assert!((push_speed(0.0058) - 0.016).abs() < 1e-6);
        // A point contact: the push opens that point along the normal at the speed (the body also turns).
        let opened = push.v + push.w.cross(Vec3::ZERO - body.cg);
        assert!((opened.z - push_speed(0.0058)).abs() < 1e-3, "{opened:?}");
        let (_, push) = solve(&mut body, &[at(0.004)]);
        assert_eq!(push, Push::default(), "within the slop nothing is pushed");
        let (_, push) = solve(&mut body, &[at(0.5)]);
        assert!(push.v.z <= PUSH_SPEED + 1e-4, "{}", push.v.z);
        assert_eq!(body.v, Vec3::ZERO, "a deep contact leaves no velocity out of the surface");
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
        let (impulses, _) = solve(&mut body, &contacts);
        let total: Vec3 = impulses.iter().map(|(_, j)| *j).sum();
        assert!(body.v.x < 0.0 && body.v.x > -restitution(5.0) * 5.0 - 0.2, "{}", body.v.x);
        assert!(total.x < 0.0 && (total.x / 1200.0 + 5.0 - body.v.x).abs() < 1e-3, "{total:?} {}", body.v.x);
    }

    /// A hull dropped on the ground and stepped as the car is (gravity, find, solve, the pose moved by the velocity and
    /// the push), at 1/720 s and 7 ms: it rests within the slop of the ground (never 5 mm and a bit under it), at
    /// rest to a millimetre a second (no velocity left by the depth's correction), after a rebound that does not
    /// climb above where it was dropped from. Started 3 cm under the road it is lifted out, never faster than the
    /// push speed, without any velocity once out.
    #[test]
    fn a_hull_on_the_ground_rests_within_the_slop_without_velocity() {
        let template = frustum();
        let flat = [
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        for dt in [1.0 / 720.0, 0.007] {
            for (start, from) in [(0.6, "dropped"), (0.47, "sunk")] {
                let mut z = start;
                let mut body = Body {
                    v: Vec3::ZERO,
                    w: Vec3::ZERO,
                    inv_mass: 1.0 / 1200.0,
                    inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0)),
                    cg: Vec3::new(0.0, 0.0, z),
                };
                let mut prev = None;
                let (mut peak, mut rest_speed, mut rest_spin) = (0.0f32, 0.0f32, 0.0f32);
                let steps = (4.0 / dt) as usize;
                for i in 0..steps {
                    body.v.z -= 9.81 * dt;
                    let now = hull_at(&template, Vec3::new(0.0, 0.0, z));
                    let contacts = find(&now, prev.as_ref(), &flat, &Scenery::default(), &[]);
                    let (_, push) = solve(&mut body, &contacts);
                    assert!(push.v.z <= PUSH_SPEED + 1e-4 && push.v.x.abs().max(push.v.y.abs()) < 1e-3, "{push:?}");
                    z += (body.v.z + push.v.z) * dt;
                    body.cg.z = z;
                    prev = Some(now);
                    if i > steps * 3 / 4 {
                        rest_speed = rest_speed.max(body.v.length());
                        rest_spin = rest_spin.max(body.w.length());
                    }
                    peak = peak.max(z);
                }
                // The frustum's floor is at the origin less 0.5 m: standing on the road at z = 0.5.
                let depth = 0.5 - z;
                assert!(depth > -1e-3 && depth < SLOP + 1e-3, "{dt} {from}: rests {depth} m deep");
                assert!(rest_speed < 1e-3 && rest_spin < 1e-3, "{dt} {from}: {rest_speed} m/s {rest_spin} rad/s");
                assert!(peak <= start.max(0.5) + 1e-3, "{dt} {from}: climbed to {peak}");
            }
        }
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
        let (impulses, _) = solve(&mut body, &contacts);
        let total: Vec3 = impulses.iter().map(|(_, j)| *j).sum();
        assert!(((body.v - before.v) / body.inv_mass - total).length() < 1e-2);
        assert!((body.v.z - restitution(3.0) * 3.0).abs() < 1e-3, "{}", body.v.z);
        // Friction: at most 0.4 of the normal impulse against the slide.
        assert!(total.x < 0.0 && -total.x <= 0.4 * total.z + 1e-3);
        let ke = |b: &Body| 0.5 * b.v.length_squared() / b.inv_mass + 0.5 * b.w.dot(b.inv_inertia.inverse() * b.w);
        assert!(ke(&body) < ke(&before));
    }
}
