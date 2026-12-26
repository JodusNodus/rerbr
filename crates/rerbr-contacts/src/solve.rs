//! The impulse solver: sequential impulses on the body's velocities over the contact rows, with restitution by the
//! closing speed and Coulomb friction, and a second pass that works the depth off as a push on the pose alone (split
//! impulse: Catto's pseudo-velocities), so the velocities carry only the collision's impulses.

use glam::{Mat3, Quat, Vec2, Vec3};
use rerbr_car_contract::{BodyRead, CarPose};

use crate::find::Contact;

/// Restitution below this closing speed is 0 (m/s): resting and grazing contacts do not bounce. The solver's
/// setting, not a measurement.
const BOUNCE_SPEED: f32 = 0.5;
/// The coefficient of restitution by closing speed (m/s): a car's body against a barrier, a pole or misaligned against another
/// car (`monson-1997-planar-restitution-thesis`: 0.22 at 4.4, 0.17 at 11, 0.12 at 18, 0.075 at 21;
/// `ircobi-2023-low-speed-restitution`: 0.17 misaligned), not the bumper-to-bumper fits, which bounce twice as much.
const RESTITUTION: [(f32, f32); 3] = [(5.0, 0.2), (13.0, 0.15), (21.0, 0.08)];

/// The coefficient of restitution at closing speed `v` (m/s, along the normal): [`RESTITUTION`]'s points joined, its ends
/// held; 0 under [`BOUNCE_SPEED`]. The same curve for the ground, rocks, trees and barriers.
pub fn restitution(v: f32) -> f32 {
    if v < BOUNCE_SPEED {
        return 0.0;
    }
    let [(slow, first), .., (fast, last)] = RESTITUTION;
    if v <= slow {
        return first;
    }
    let between = RESTITUTION.windows(2).find(|w| v <= w[1].0);
    between.map_or(if v >= fast { last } else { first }, |w| {
        let ((v0, e0), (v1, e1)) = (w[0], w[1]);
        e0 + (e1 - e0) * (v - v0) / (v1 - v0)
    })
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

/// What a solve made of its rows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Solved {
    /// Each pushing row's index, its point and its total impulse on its `a` (its `b` took the opposite).
    pub(crate) impulses: Vec<(usize, Vec3, Vec3)>,
    /// Each row's: the speed it was met at while the body gives there, until it has come back from it.
    pub(crate) giving: Vec<Option<f32>>,
    /// Each body's [`Push`].
    pub(crate) push: Vec<Push>,
}

/// The impulses (point, impulse; world) that resolve `contacts` on `body`, which is left with the velocities they
/// give it, and the [`Push`] that works the depth off in time, not in steps, so the result does not depend on the step.
pub fn solve(body: &mut Body, contacts: &[Contact]) -> (Vec<(Vec3, Vec3)>, Push) {
    let mut bodies = [*body];
    let solved = solve_pairs(&mut bodies, &alone(contacts), false);
    *body = bodies[0];
    (solved.impulses.into_iter().map(|(_, p, j)| (p, j)).collect(), solved.push[0])
}

fn alone(contacts: &[Contact]) -> Vec<Pair> {
    contacts.iter().map(|&c| Pair { a: 0, b: None, c }).collect()
}

/// [`solve`] with what [`crate::Give::told`] takes of it.
#[cfg(test)]
pub(crate) fn solve_giving(body: &mut Body, contacts: &[Contact]) -> crate::CarSolve {
    let (mut bodies, mut stiff) = ([*body], [*body]);
    let solved = solve_pairs(&mut bodies, &alone(contacts), false);
    let rigid = solve_pairs(&mut stiff, &alone(contacts), true);
    *body = bodies[0];
    crate::CarSolve {
        impulses: solved.impulses,
        rigid: rigid.impulses.iter().map(|&(k, _, j)| (k, j)).collect(),
        giving: solved.giving,
        push: solved.push[0],
    }
}

/// Sequential impulses over `bodies` and the contact `pairs` between them: a normal impulse from 0 to the row's most (any,
/// when `rigid`) on the relative velocity, restitution by the speed it was met at, Coulomb friction against the slide; then a
/// pass over the depths of the rows that do not give any more, on pseudo-velocities that start at rest and are not left in
/// the bodies.
pub(crate) fn solve_pairs(bodies: &mut [Body], pairs: &[Pair], rigid: bool) -> Solved {
    struct Row {
        p: Pair,
        t: [Vec3; 2],
        k: [f32; 3],
        met: f32,
        most: f32,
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
            let v = relative(bodies, &p);
            // One axis along the slide, so the result does not hang on the world's.
            let slide = v - c.normal * v.dot(c.normal);
            let t0 = if slide.length() > 1e-3 { slide.normalize() } else { c.normal.any_orthonormal_vector() };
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
            let met = c.met.max(-v.dot(c.normal)).max(0.0);
            let most = if rigid { f32::INFINITY } else { c.most };
            Row { p, t, k, met, most, target: restitution(met) * met, j: [0.0; 3] }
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
            let total = (row.j[0] + row.k[0] * (row.target - vn)).clamp(0.0, row.most);
            let dj = total - row.j[0];
            row.j[0] = total;
            apply(bodies, &row.p, n * dj);
            // The friction's size is limited, not its share along either axis.
            let v = relative(bodies, &row.p);
            let want = Vec2::new(row.j[1] - row.k[1] * v.dot(row.t[0]), row.j[2] - row.k[2] * v.dot(row.t[1]));
            let total = want.clamp_length_max(row.p.c.friction * row.j[0]);
            let dj = total - Vec2::new(row.j[1], row.j[2]);
            (row.j[1], row.j[2]) = (total.x, total.y);
            apply(bodies, &row.p, row.t[0] * dj.x + row.t[1] * dj.y);
        }
    }
    let impulses = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (i, r.p.c.point, r.p.c.normal * r.j[0] + r.t[0] * r.j[1] + r.t[1] * r.j[2]))
        .filter(|(_, _, j)| j.length_squared() > 0.0)
        .collect();
    let limited = |r: &Row| r.j[0] >= r.most;
    let giving = rows
        .iter()
        .map(|r| {
            let short = r.p.c.met > 0.0 && relative(bodies, &r.p).dot(r.p.c.normal) < 0.95 * r.target;
            (limited(r) || short).then_some(r.met)
        })
        .collect();
    let settled: Vec<(Pair, f32)> = rows.iter().filter(|r| !limited(r)).map(|r| (r.p, r.k[0])).collect();
    Solved { impulses, push: push_pass(bodies, &settled), giving }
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
    fn restitution_is_a_body_s_against_a_barrier() {
        assert_eq!(restitution(0.3), 0.0);
        for (v, e) in [(1.0, 0.2), (4.4, 0.218), (11.1, 0.166), (13.0, 0.15), (18.0, 0.117), (21.4, 0.075)] {
            assert!((restitution(v) - e).abs() < 0.02, "{v}: {}", restitution(v));
        }
        assert_eq!(restitution(60.0), restitution(21.0));
    }

    /// The friction on a sliding body is against its slide, whichever way that is, and no more than the coefficient has.
    #[test]
    fn friction_opposes_the_slide_and_keeps_to_its_size_whichever_way_the_body_goes() {
        for k in 0..16 {
            let way = Vec3::new((k as f32 * 0.4).cos(), (k as f32 * 0.4).sin(), 0.0);
            let cg = Vec3::new(0.0, 0.0, 0.5);
            let inv_inertia = Mat3::from_diagonal(Vec3::splat(1.0 / 2000.0));
            let mut body =
                Body { v: way * 10.0 - Vec3::Z * 3.0, w: Vec3::ZERO, inv_mass: 1.0 / 1200.0, inv_inertia, cg };
            let c = Contact::new(Vec3::ZERO, Vec3::Z, 0.0, Source::Ground(0));
            let (impulses, _) = solve(&mut body, &[c]);
            let j = impulses[0].1;
            let across = j.with_z(0.0);
            assert!((across.length() / j.z - c.friction).abs() < 1e-3, "{k}: {j}");
            assert!(across.normalize().dot(way) < -0.9999, "{k}: {j}");
        }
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
