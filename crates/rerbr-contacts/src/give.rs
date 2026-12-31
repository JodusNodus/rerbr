//! The body gives where it is hit: a contact with the fixed world pushes no harder than the structure behind it carries,
//! so a hit is spread over the time and the way it takes to crush it (some 50 ms) instead of stopping its point, and
//! turning the car about it, in one step.
//!
//! The force a hit of width `w` carries at the depth `d` is the frontal barrier tests' `(A + B d)(w + 0.28 m)`
//! ([`crate::crush`]'s law with its preload, `jsheld-2017-frontal-crush-stiffness-trends`: A 52 kN/m, B 0.70 MN/m²), shared by the
//! hit's points, the same for the sides, the belly and the roof (G). It grows without bound towards [`ROOM`], so a body
//! is never further in than that, and less where the object is thin: a point must not come out on its far side. The
//! preload carries the car at rest: it stands and slides as on a rigid body.
//!
//! What hears and wears a hit (the damage, the sound) takes it whole and once ([`Give::told`]), as the rigid solve has it
//! when it begins, not as the pushes it is spread over.

use glam::Vec3;

use crate::crush::{stiffness, Objects, EDGE, SAME_HIT_COS};
use crate::find::{in_triangle, Contact, Source};

/// The force per metre of contact width before a structure yields, N/m (`jsheld-2017-frontal-crush-stiffness-trends`).
const PRELOAD: f32 = 52.0e3;
/// The deepest the body gives, m: inside [`crate::find::SHALLOW`], past which a point is no contact. The solver's setting (a real
/// front gives 0.5 m); the rest of a harder hit is rigid.
const ROOM: f32 = 0.2;
/// The part of a thin object's thickness a point may go into (the solver's setting).
const THIN: f32 = 0.4;

/// What the body remembers of the hits it is still giving to.
#[derive(Clone, Debug, Default)]
pub struct Give {
    /// The speed each sample point was met at while it still gives, m/s: its rebound is that hit's.
    met: Vec<f32>,
    /// What is left to come of the impulse already told, N s.
    left: f32,
}

impl Give {
    /// Limits `contacts` (the car's with the fixed world) for a step of `dt` to what the body carries there, and hands each
    /// the speed it was met at.
    pub fn limit(&self, contacts: &mut [Contact], objects: &Objects, dt: f32) {
        let mut taken = vec![false; contacts.len()];
        for first in 0..contacts.len() {
            if taken[first] || matches!(contacts[first].source, Source::Prop(_)) {
                continue;
            }
            let n = contacts[first].normal;
            let hit: Vec<usize> = (first..contacts.len())
                .filter(|&k| {
                    let c = &contacts[k];
                    !taken[k] && !matches!(c.source, Source::Prop(_)) && c.normal.dot(n) > SAME_HIT_COS
                })
                .collect();
            let side = n.any_orthonormal_vector();
            let width = [side, n.cross(side)].map(|axis| {
                let along = hit.iter().map(|&k| axis.dot(contacts[k].point));
                let (low, high) = along.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
                high - low
            });
            let width = width[0].max(width[1]);
            for &k in &hit {
                taken[k] = true;
                let c = &mut contacts[k];
                let room = ROOM.min(THIN * thickness(c, objects));
                let used = c.depth / room;
                c.most = if used < 1.0 {
                    let force = PRELOAD * (width + EDGE) + stiffness(width) * c.depth;
                    force / (hit.len() as f32 * (1.0 - used * used)) * dt
                } else {
                    f32::INFINITY
                };
                c.met = c.lattice.and_then(|l| self.met.get(l as usize)).copied().unwrap_or(0.0);
            }
        }
    }

    /// Takes what the solve made of `contacts`: `giving`, the speed each was met at where it pushed its most. Then the
    /// impulses to tell of: the rigid solve's (`rigid`; the contact's index and its impulse) less what was told before and is
    /// still to come (`pushed`, the step's own, is that much less).
    pub fn told(
        &mut self,
        contacts: &[Contact],
        giving: &[Option<f32>],
        rigid: &[(usize, Vec3)],
        pushed: &[(usize, Vec3)],
    ) -> Vec<(usize, Vec3)> {
        self.met.clear();
        for (c, met) in contacts.iter().zip(giving) {
            if let (Some(k), Some(met)) = (c.lattice, *met) {
                let k = k as usize;
                self.met.resize(self.met.len().max(k + 1), 0.0);
                self.met[k] = met;
            }
        }
        // What the hit does to the car, not the sum of its points' pushes: a rigid body held from two sides (a pole in the
        // wheel arch) is pushed many times its own momentum by each, against the other.
        let net = |rows: &[(usize, Vec3)]| rows.iter().map(|r| r.1).sum::<Vec3>().length();
        let sum: f32 = rigid.iter().map(|&(k, j)| j.dot(contacts[k].normal)).sum();
        let whole = net(rigid).min(sum);
        let fresh = if sum > 0.0 { (whole - self.left).max(0.0) / sum } else { 0.0 };
        self.left =
            if giving.iter().any(Option::is_some) { (self.left.max(whole) - net(pushed)).max(0.0) } else { 0.0 };
        rigid.iter().map(|&(k, j)| (k, j * fresh)).filter(|(_, j)| *j != Vec3::ZERO).collect()
    }
}

/// How thick what `c` meets is along its normal, m; infinite for the ground's body.
fn thickness(c: &Contact, objects: &Objects) -> f32 {
    if let Some((hull, _)) = (objects.hull)(c.source) {
        let along = hull.vertices.iter().map(|v| c.normal.dot(*v));
        let (low, high) = along.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        return high - low;
    }
    // The ground mesh's thin walls and slabs: a face looking the other way behind the one met.
    let surface = c.point + c.normal * c.depth;
    objects.ground.iter().fold(f32::INFINITY, |thin, t| {
        let [a, b, d] = t.map(Vec3::from_array);
        let Some(n) = (d - a).cross(b - a).try_normalize() else { return thin };
        let away = -n.dot(c.normal);
        if away < 0.5 {
            return thin;
        }
        let far = n.dot(a - surface) / away;
        let through = far > 1e-3 && far < thin && in_triangle(surface - c.normal * far, a, b, d, n);
        if through {
            far
        } else {
            thin
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{frustum, hull_at};
    use crate::solve::{solve_giving, Body};
    use crate::{find_held, held, Placement, Scenery};
    use glam::Mat3;

    fn car(at: Vec3, v: Vec3) -> Body {
        Body {
            v,
            w: Vec3::ZERO,
            inv_mass: 1.0 / 1200.0,
            // It cannot turn: the whole hit is its way and its speed.
            inv_inertia: Mat3::ZERO,
            cg: at,
        }
    }

    /// The frustum moved into `scenery` or the `ground`, `steps` of `dt`: its way, the deepest it went,
    /// the most speed a step took, and all the impulse told.
    fn drive(start: Body, ground: &[[[f32; 3]; 3]], scenery: &Scenery, dt: f32, seconds: f32) -> (Body, f32, f32, f32) {
        let template = frustum();
        let (mut body, mut give, mut prev, mut keep) = (start, Give::default(), None, Vec::new());
        let (mut deepest, mut jolt, mut told) = (0.0f32, 0.0f32, 0.0f32);
        for _ in 0..(seconds / dt) as usize {
            let now = hull_at(&template, body.cg);
            let mut contacts = find_held(&now, prev.as_ref(), &keep, ground, scenery, &[]);
            keep = held(&contacts, &keep);
            let hull = |s| match s {
                Source::Hull(k) => Some((scenery.hull(k), 0.0)),
                _ => None,
            };
            give.limit(&mut contacts, &Objects { ground, hull: &hull }, dt);
            let was = body.v;
            let out = solve_giving(&mut body, &contacts);
            jolt = jolt.max((body.v - was).length());
            deepest = contacts.iter().map(|c| c.depth).fold(deepest, f32::max);
            told += give
                .told(&contacts, &out.giving, &out.rigid, &out.rows())
                .iter()
                .map(|&(k, j)| j.dot(contacts[k].normal))
                .sum::<f32>();
            body.cg += (body.v + out.push.v) * dt;
            prev = Some(now);
        }
        (body, deepest, jolt, told)
    }

    fn wall(thick: f32) -> Scenery {
        let v: Vec<[f32; 3]> = [2.0, 2.0 + thick]
            .iter()
            .flat_map(|&x| [-5.0, 5.0].iter().flat_map(move |&y| [0.0, 3.0].map(move |z| [x, y, z])))
            .collect();
        Scenery::of([Placement { key: 1, vertices: &v, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] }])
    }

    #[test]
    fn a_hit_takes_time_and_way_and_is_told_once() {
        let at = Vec3::new(0.0, 0.0, 1.0);
        for dt in [1.0 / 2880.0, 1.0 / 720.0, 0.007] {
            let (body, deepest, jolt, told) = drive(car(at, Vec3::X * 5.0), &[], &wall(1.0), dt, 1.0);
            // 15 kJ on a 0.18 MN preload and 2.4 MN/m: 4 to 15 cm, at some 30 g whatever the step.
            assert!(deepest > 0.04 && deepest < 0.15, "{dt}: {deepest} m");
            assert!(jolt / dt < 35.0 * 9.81, "{dt}: {:.0} g", jolt / dt / 9.81);
            // It comes back as the rigid hit does, and is told of as that one hit.
            let e = crate::restitution(5.0);
            assert!((body.v.x + 5.0 * e).abs() < 0.15, "{dt}: leaves at {}", body.v.x);
            let whole = 1200.0 * 5.0 * (1.0 + e);
            assert!((told / whole - 1.0).abs() < 0.05, "{dt}: told {told} of {whole}");
        }
    }

    #[test]
    fn nothing_goes_through_a_thin_wall_or_deeper_than_the_room() {
        for speed in [5.0, 15.0, 30.0, 50.0] {
            for thick in [0.1, 0.3, 1.0] {
                let start = car(Vec3::new(0.0, 0.0, 1.0), Vec3::X * speed);
                let (body, deepest, ..) = drive(start, &[], &wall(thick), 1.0 / 720.0, 0.5);
                assert!(body.v.x <= 0.0 && body.cg.x < 1.6, "{speed} m/s, {thick} m: {:?}", body.cg);
                let step = speed / 720.0;
                assert!(deepest < ROOM.min(THIN * thick) + step + 0.01, "{speed} m/s, {thick} m: {deepest} m");
            }
        }
    }

    /// Into a pole narrower than the body's sample points are apart, some of them pass its middle: none is pushed out at
    /// its back, and the points held against each other from its two sides are not told of as so many hits.
    #[test]
    fn a_pole_pushes_the_car_back_and_is_told_as_one_hit() {
        for speed in [5.0, 10.0, 20.0] {
            for aside in [0.0, 0.1, 0.3, 0.6] {
                let v: Vec<[f32; 3]> = (0..12)
                    .map(|k| (k as f32 * std::f32::consts::TAU / 12.0).sin_cos())
                    .flat_map(|(s, c)| [-0.5, 3.0].map(|z| [2.5 + 0.15 * c, aside + 0.15 * s, z]))
                    .collect();
                let pole = Scenery::of([Placement {
                    key: 1,
                    vertices: &v,
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    position: [0.0; 3],
                }]);
                let start = car(Vec3::new(0.0, 0.0, 1.0), Vec3::X * speed);
                let (body, _, _, told) = drive(start, &[], &pole, 1.0 / 720.0, 0.5);
                let whole = start.v.length() / start.inv_mass;
                assert!(body.v.x <= 0.0, "{speed} m/s, {aside} m aside: on at {}", body.v);
                assert!(told > 0.8 * whole && told < 1.5 * whole, "{speed} m/s, {aside} m aside: {told} of {whole}");
            }
        }
    }

    /// A square trunk of the ground mesh, 0.31 m a side with a corner to the car, as the Playground's stand, wound to look
    /// outwards or inwards.
    fn trunk([x, y]: [f32; 2], outwards: bool) -> Vec<[[f32; 3]; 3]> {
        let ring = [[x - 0.22, y], [x, y - 0.22], [x + 0.22, y], [x, y + 0.22]];
        (0..4)
            .flat_map(|k| {
                let at = |k: usize, z: f32| [ring[k % 4][0], ring[k % 4][1], z];
                let [a, b, c, d] = [at(k, -0.5), at(k + 1, -0.5), at(k + 1, 3.0), at(k, 3.0)];
                [[a, c, b], [a, d, c]]
            })
            .map(|[a, b, c]| if outwards { [a, b, c] } else { [a, c, b] })
            .collect()
    }

    #[test]
    fn a_trunk_of_the_ground_mesh_stops_what_hits_it_and_leaves_what_passes_it() {
        let at = Vec3::new(0.0, 0.0, 1.0);
        for speed in [3.0, 10.0, 20.0] {
            for aside in [0.0, 0.1, 0.3, 0.6] {
                let ground = trunk([aside, 3.0], true);
                let start = car(at, Vec3::Y * speed);
                let (body, ..) = drive(start, &ground, &Scenery::default(), 1.0 / 720.0, 1.0);
                // Its front met the bark at 0.8 m and gives 0.4 m to an edge; it may rest there, hooked by a corner it cannot turn.
                assert!(body.v.y < 0.2 && body.cg.y < 1.25, "{speed} m/s, {aside} m aside: {} {}", body.cg, body.v);
            }
            // Its side is 0.9 m of the middle: it passes 2 to 24 cm clear of the bark. The bark is not to draw it in, whichever
            // way it is wound (it did from 25 cm where wound inwards: the car hung in the tree).
            for clear in [0.02, 0.1, 0.24] {
                for outwards in [true, false] {
                    let ground = trunk([0.9 + 0.22 + clear, 3.0], outwards);
                    let (body, ..) = drive(car(at, Vec3::Y * speed), &ground, &Scenery::default(), 1.0 / 720.0, 1.5);
                    assert_eq!(body.v, Vec3::Y * speed, "{clear} m clear, outwards {outwards}");
                    assert_eq!(body.cg.x, 0.0, "{clear} m clear, outwards {outwards}");
                }
            }
        }
    }

    /// A wall of 2 m panels along y, every other one standing `step` proud of the rest, whose front is `aside` of the
    /// middle: as hulls, or as faces of the ground.
    fn panels(aside: f32, step: f32, mesh: bool) -> (Scenery, Vec<[[f32; 3]; 3]>) {
        let boxes: Vec<Vec<[f32; 3]>> = (0..20)
            .map(|k| {
                let (x, y) = (aside + if k % 2 == 0 { step } else { 0.0 }, 2.5 + 2.0 * k as f32);
                (0..8).map(|c| [[x, x + 0.5][c & 1], [y, y + 2.0][c >> 1 & 1], [-0.5, 3.0][c >> 2]]).collect()
            })
            .collect();
        if !mesh {
            let at = |(k, v)| Placement { key: k, vertices: v, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] };
            return (Scenery::of((1..).zip(boxes.iter().map(Vec::as_slice)).map(at)), Vec::new());
        }
        // Each panel's front and its two ends.
        let faces = boxes.iter().flat_map(|v| {
            let q = |c: [usize; 4]| [[c[0], c[1], c[2]], [c[0], c[2], c[3]]].map(|t| t.map(|k| v[k]));
            [q([0, 2, 6, 4]), q([1, 0, 4, 5]), q([2, 3, 7, 6])].concat()
        });
        (Scenery::default(), faces.collect())
    }

    /// The frustum's side is 0.9 m of its middle. Where it runs into a panel's end by a few centimetres it slides off along
    /// it, on hulls and on the ground's faces; by more the end stops it.
    #[test]
    fn a_corner_slides_past_a_panel_a_centimetre_proud_and_stops_at_a_wall_s_end() {
        let v = Vec3::new(1.0, 20.0, 0.0);
        for mesh in [false, true] {
            // It has come 2.5 cm nearer when it reaches the first panel.
            for step in [0.0, 0.01, 0.02, 0.03] {
                let (scenery, ground) = panels(0.9, step, mesh);
                let start = car(Vec3::new(0.0, 0.0, 1.0), v);
                let (body, ..) = drive(start, &ground, &scenery, 1.0 / 720.0, 1.0);
                assert!(body.v.y > 18.0, "mesh {mesh}, {step} m proud: {}", body.v);
                assert!(body.v.x <= 0.0, "mesh {mesh}, {step} m proud: {}", body.v);
            }
            for overlap in [0.12, 0.3, 0.9] {
                let (scenery, ground) = panels(0.9 - overlap, 0.0, mesh);
                let start = car(Vec3::new(0.0, 0.0, 1.0), Vec3::Y * 20.0);
                let (body, ..) = drive(start, &ground, &scenery, 1.0 / 720.0, 0.5);
                assert!(body.v.y <= 0.0, "mesh {mesh}, {overlap} m in: on at {}", body.v);
            }
        }
    }

    #[test]
    fn a_thin_ground_wall_is_as_thick_as_the_way_to_its_back() {
        // Two faces back to back, 0.1 m apart, the front one looking along -x.
        let front = [[2.0, -5.0, 0.0], [2.0, 5.0, 0.0], [2.0, 0.0, 9.0]];
        let back = [[2.1, -5.0, 0.0], [2.1, 0.0, 9.0], [2.1, 5.0, 0.0]];
        let normal = |t: [[f32; 3]; 3]| {
            let [a, b, c] = t.map(Vec3::from_array);
            (c - a).cross(b - a).normalize()
        };
        let n = normal(front);
        assert!(n.x.abs() > 0.99 && normal(back).dot(n) < -0.99);
        let ground = if n.x < 0.0 {
            [front, back]
        } else {
            [back.map(|v| [v[0] - 0.1, v[1], v[2]]), front.map(|v| [v[0] + 0.1, v[1], v[2]])]
        };
        let c = Contact::new(Vec3::new(2.03, 0.0, 1.0), -Vec3::X, 0.03, Source::Ground(0));
        let objects = Objects { ground: &ground, hull: &|_| None };
        assert!((thickness(&c, &objects) - 0.1).abs() < 1e-3, "{}", thickness(&c, &objects));
        assert_eq!(thickness(&c, &Objects { ground: &ground[..1], hull: &|_| None }), f32::INFINITY);
    }
}
