//! The movable props (cones, posts, logs, signs: the stage's solids of inverse mass above 0) as rigid bodies of our
//! own: gravity, contacts with the ground faces, the fixed scenery, each other and the car, solved with the car's
//! contacts in one pass ([`Props::step`]), and sleep. A sleeping prop is filed in 8 m cells and costs nothing until a
//! moving body's bounds reach its cell and it is touched; an awake one is checked against the others' bounds.
//!
//! Mass, inertia and the sleep settings are the world's (the solid's definition); a definition without an inertia
//! takes a solid box's of the hull's bounds. The centre of mass is the solid's origin.

use std::collections::HashMap;

use glam::{DQuat, Mat3, Vec3};
use rerbr_car_contract::WorldQuery;

use crate::find::{faces, ground_contact, ground_frictions, Contact, Source, SHALLOW};
use crate::manifold::manifold;
use crate::scenery::{cell, Hull, Placement, Scenery};
use crate::solve::{solve_pairs, Body, Pair, Push, Solved};
use crate::{matrix, rotation, MARGIN};

/// Gravity, m/s² (standard).
const GRAVITY: f32 = 9.80665;
/// The sleep settings of a definition without them: the delay (s), the linear (m/s) and angular (rad/s) speeds
/// (the solver's settings, under the world's smallest stated ones: 0.75 s, 0.5 m/s, 1 rad/s).
const SLEEP: [f32; 3] = [0.75, 0.3, 0.5];
/// A prop this far under its boot height fell out of the world: it is frozen there (m).
const LOST_DEPTH: f32 = 30.0;

/// One movable solid as the world placed it.
#[derive(Clone, Copy, Debug)]
pub struct PropObject<'a> {
    pub placement: Placement<'a>,
    pub inverse_mass: f32,
    /// The inverse inertia diagonal in the solid's frame (zeros: the world states none).
    pub inverse_inertia: [f32; 3],
    /// The sleep delay (s) and the linear (m/s) and angular (rad/s) speeds under which it counts down; none: the
    /// world never puts it to sleep, ours does at [`SLEEP`].
    pub sleep: Option<[f32; 3]>,
    /// The picture's key for it (the solid's animation handle).
    pub handle: u32,
}

/// A prop's pose for the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropPose {
    pub handle: u32,
    pub position: [f32; 3],
    /// `[x, y, z, w]`.
    pub orientation: [f32; 4],
}

#[derive(Clone, Debug)]
struct Prop {
    handle: u32,
    /// Its hull in its own frame ([`Props::shapes`]).
    shape: usize,
    inv_mass: f32,
    inv_inertia: Vec3,
    sleep: [f32; 3],
    boot: (Vec3, DQuat),
    position: Vec3,
    orientation: DQuat,
    v: Vec3,
    w: Vec3,
    /// Its hull in the world now, and its vertices at the last step (for the crossings).
    hull: Hull,
    prev: Vec<Vec3>,
    /// How deep a vertex behind a ground face still counts as touching it (its size: a prop stands sunk in the ground
    /// at boot).
    reach: f32,
    timer: f32,
    awake: bool,
    lost: bool,
    /// Moved since the boot (its pose goes to the picture until a restart).
    moved: bool,
    /// The solver's slot this step (`usize::MAX`: not in it).
    slot: usize,
}

/// What a step of the props did, for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PropsStats {
    pub awake: usize,
    pub contacts: usize,
    /// The total impulse between the car and the props, N s.
    pub car_impulse: f32,
}

/// The stage's movable props.
#[derive(Clone, Debug, Default)]
pub struct Props {
    shapes: Vec<Hull>,
    props: Vec<Prop>,
    /// The sleeping props by cell.
    cells: HashMap<(i32, i32), Vec<u32>>,
    awake: Vec<u32>,
    pub last: PropsStats,
    ground: Vec<[[f32; 3]; 3]>,
}

/// What a step's solve made of the car's contacts.
#[derive(Clone, Debug, Default)]
pub struct CarSolve {
    /// The contact's index, its point (world) and the impulse the car takes there, N s.
    pub impulses: Vec<(usize, Vec3, Vec3)>,
    /// The impulses a body that does not give would take (the contact's index and its impulse, N s).
    pub rigid: Vec<(usize, Vec3)>,
    /// Each contact's: the speed it was met at where the body gives to it still, m/s.
    pub giving: Vec<Option<f32>>,
    /// The push that works the depth off.
    pub push: Push,
}

impl CarSolve {
    /// The impulses with their contacts alone.
    pub fn rows(&self) -> Vec<(usize, Vec3)> {
        self.impulses.iter().map(|&(k, _, j)| (k, j)).collect()
    }
}

impl Props {
    /// `objects` asleep at their poses (one whose points span no volume or plane is left out).
    pub fn of<'a>(objects: impl IntoIterator<Item = PropObject<'a>>) -> Props {
        let mut props = Props::default();
        let mut shape_of: HashMap<u32, Option<usize>> = HashMap::new();
        for o in objects {
            let p = o.placement;
            let shape = *shape_of.entry(p.key).or_insert_with(|| {
                let points: Vec<Vec3> = p.vertices.iter().map(|v| Vec3::from_array(*v)).collect();
                Hull::of(&points).map(|h| {
                    props.shapes.push(h);
                    props.shapes.len() - 1
                })
            });
            let Some(shape) = shape else { continue };
            if o.inverse_mass.is_nan() || o.inverse_mass <= 0.0 {
                continue;
            }
            let local = &props.shapes[shape];
            let size = local.high - local.low;
            let inv_inertia = Vec3::from_array(o.inverse_inertia);
            let inv_inertia = if inv_inertia.min_element() > 0.0 && inv_inertia.is_finite() {
                inv_inertia
            } else {
                // A solid box of the hull's bounds about its origin.
                let m = 1.0 / o.inverse_mass;
                let s = size * size;
                Vec3::new(s.y + s.z, s.x + s.z, s.x + s.y).map(|i| 12.0 / (m * i.max(1e-4)))
            };
            let at = (Vec3::from_array(p.position), rotation(p.orientation));
            let hull = local.moved(&matrix(at.1), at.0);
            let k = props.props.len() as u32;
            props.props.push(Prop {
                handle: o.handle,
                shape,
                inv_mass: o.inverse_mass,
                inv_inertia,
                sleep: o.sleep.unwrap_or(SLEEP),
                boot: at,
                position: at.0,
                orientation: at.1,
                v: Vec3::ZERO,
                w: Vec3::ZERO,
                prev: hull.vertices.clone(),
                hull,
                reach: size.max_element().max(SHALLOW),
                timer: 0.0,
                awake: false,
                lost: false,
                moved: false,
                slot: usize::MAX,
            });
            props.file(k);
        }
        props
    }

    pub fn len(&self) -> usize {
        self.props.len()
    }

    pub fn is_empty(&self) -> bool {
        self.props.is_empty()
    }

    /// Every prop back to its boot pose, asleep.
    pub fn reset(&mut self) {
        self.cells.clear();
        self.awake.clear();
        self.last = PropsStats::default();
        for k in 0..self.props.len() {
            let p = &mut self.props[k];
            (p.position, p.orientation) = p.boot;
            p.hull = self.shapes[p.shape].moved(&matrix(p.orientation), p.position);
            p.prev = p.hull.vertices.clone();
            (p.v, p.w, p.timer) = (Vec3::ZERO, Vec3::ZERO, 0.0);
            (p.awake, p.lost, p.moved) = (false, false, false);
            self.file(k as u32);
        }
    }

    /// The moved props whose bounds meet `low..high` back to their boot poses, asleep (the road cleared where a car is
    /// placed by an outside assistance; one left there would hold the placed car up off its wheels). Returns how many.
    pub fn clear(&mut self, low: Vec3, high: Vec3) -> usize {
        let ids: Vec<u32> = self.near_ids(low, high).into_iter().filter(|&k| self.props[k as usize].moved).collect();
        for &k in &ids {
            // Out of the awake list and its cells, then filed asleep at its boot pose.
            self.awake.retain(|&j| j != k);
            let (lo, hi) = (cell(self.props[k as usize].hull.low), cell(self.props[k as usize].hull.high));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    if let Some(list) = self.cells.get_mut(&(x, y)) {
                        list.retain(|&j| j != k);
                    }
                }
            }
            let p = &mut self.props[k as usize];
            (p.position, p.orientation) = p.boot;
            p.hull = self.shapes[p.shape].moved(&matrix(p.orientation), p.position);
            p.prev = p.hull.vertices.clone();
            (p.v, p.w, p.timer) = (Vec3::ZERO, Vec3::ZERO, 0.0);
            (p.awake, p.lost, p.moved) = (false, false, false);
            self.file(k);
        }
        ids.len()
    }

    /// The props moved since the boot or the last [`Props::reset`], at their poses now.
    pub fn moved(&self) -> impl Iterator<Item = PropPose> + '_ {
        self.props.iter().filter(|p| p.moved).map(|p| PropPose {
            handle: p.handle,
            position: p.position.to_array(),
            orientation: p.orientation.to_array().map(|x| x as f32),
        })
    }

    /// The props (asleep or awake) whose bounds meet `low..high`, with their hulls in the world.
    pub fn near(&self, low: Vec3, high: Vec3) -> Vec<(u32, &Hull)> {
        let mut ids = self.near_ids(low, high);
        ids.retain(|&k| !self.props[k as usize].lost);
        ids.into_iter().map(|k| (k, &self.props[k as usize].hull)).collect()
    }

    /// Prop `k`'s hull in the world and its inverse mass ([`Source::Prop`]).
    pub fn hull(&self, k: u32) -> (&Hull, f32) {
        let p = &self.props[k as usize];
        (&p.hull, p.inv_mass)
    }

    fn near_ids(&self, low: Vec3, high: Vec3) -> Vec<u32> {
        let (lo, hi) = (cell(low), cell(high));
        let mut ids: Vec<u32> = Vec::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                if let Some(list) = self.cells.get(&(x, y)) {
                    ids.extend(list);
                }
            }
        }
        ids.extend(&self.awake);
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|&k| {
            let h = &self.props[k as usize].hull;
            h.low.cmple(high).all() && h.high.cmpge(low).all()
        });
        ids
    }

    /// Files the sleeping prop `k` in the cells its bounds cover.
    fn file(&mut self, k: u32) {
        let h = &self.props[k as usize].hull;
        let (lo, hi) = (cell(h.low), cell(h.high));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                self.cells.entry((x, y)).or_default().push(k);
            }
        }
    }

    /// Wakes the sleeping prop `k`: out of its cells, into the awake list.
    fn wake(&mut self, k: u32) {
        let p = &mut self.props[k as usize];
        if p.awake || p.lost {
            return;
        }
        p.awake = true;
        p.timer = 0.0;
        p.prev = p.hull.vertices.clone();
        let (lo, hi) = (cell(p.hull.low), cell(p.hull.high));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                if let Some(list) = self.cells.get_mut(&(x, y)) {
                    list.retain(|&j| j != k);
                }
            }
        }
        self.awake.push(k);
    }

    fn body(&self, k: usize) -> Body {
        let p = &self.props[k];
        let r = matrix(p.orientation);
        Body {
            v: p.v,
            w: p.w,
            inv_mass: p.inv_mass,
            inv_inertia: r * Mat3::from_diagonal(p.inv_inertia) * r.transpose(),
            cg: p.position,
        }
    }

    /// One step after the car's: the props the car's `car_contacts` touch wake; every awake prop takes gravity and
    /// its contacts with the ground (`world`'s faces), the `scenery` and the other props (waking those it touches);
    /// all of them and the car's contacts are solved together; the awake props move and may fall asleep. The car
    /// (`car`, none: no car) is left with its velocities after the solve; the impulses on it (its contact's
    /// index, point, impulse; world)
    /// and its [`Push`] (the depth worked off on its pose, not in its velocity) are returned for the car to take. The
    /// props take theirs here.
    pub fn step(
        &mut self,
        dt: f32,
        car: Option<(&mut Body, &[Contact])>,
        world: &dyn WorldQuery,
        scenery: &Scenery,
    ) -> CarSolve {
        let (car, car_contacts) = match car {
            Some((body, contacts)) => (Some(body), contacts),
            None => (None, &[][..]),
        };
        for c in car_contacts {
            if let Source::Prop(k) = c.source {
                self.wake(k);
            }
        }
        // Slot 0 is the car (or nothing that moves); each awake prop takes the next.
        let mut bodies = vec![car.as_deref().copied().unwrap_or(Body::FIXED)];
        let mut pairs: Vec<Pair> = Vec::new();
        let mut ground = std::mem::take(&mut self.ground);
        // The awake list grows as props wake: each is taken once, its pairs with those taken before it are theirs.
        let mut i = 0;
        while i < self.awake.len() {
            let k = self.awake[i] as usize;
            i += 1;
            self.props[k].v.z -= GRAVITY * dt;
            self.props[k].slot = bodies.len();
            bodies.push(self.body(k));
            let mut found = self.contacts(k, world, scenery, &mut ground);
            ground_frictions(&mut found, world);
            // A sleeping prop it touches wakes only if this one moves faster than it may sleep at; else it holds
            // as the fixed world does (a stack falls asleep together).
            let p = &self.props[k];
            let [_, linear, angular] = p.sleep;
            let fast = p.v.length() >= linear || p.w.length() >= angular;
            for c in found {
                let b = match c.source {
                    Source::Prop(j) if fast || self.props[j as usize].awake => {
                        self.wake(j);
                        Some(j as usize)
                    }
                    _ => None,
                };
                pairs.push(Pair { a: k, b, c });
            }
        }
        self.ground = ground;
        // Props to slots; the car's contacts on slot 0.
        let slot = |props: &[Prop], k: usize| props[k].slot;
        for p in &mut pairs {
            p.a = slot(&self.props, p.a);
            p.b = p.b.map(|j| slot(&self.props, j));
        }
        let first_prop_pair = pairs.len();
        for &c in car_contacts {
            let b = match c.source {
                Source::Prop(j) => Some(slot(&self.props, j as usize)),
                _ => None,
            };
            pairs.push(Pair { a: 0, b, c });
        }
        // The car's rows last: with no prop awake, the car's solve is the one it had alone.
        let start = bodies.clone();
        let Solved { impulses, giving, push } = solve_pairs(&mut bodies, &pairs, false);
        let mut car_out = Vec::new();
        let mut car_impulse = Vec3::ZERO;
        for (row, at, j) in impulses {
            if row >= first_prop_pair {
                if pairs[row].b.is_some() {
                    car_impulse += j;
                }
                car_out.push((row - first_prop_pair, at, j));
            }
        }
        if let Some(car) = car {
            *car = bodies[0];
        }
        self.last = PropsStats {
            awake: self.awake.len(),
            contacts: pairs.len() - car_contacts.len(),
            car_impulse: car_impulse.length(),
        };
        self.integrate(dt, &bodies, &push, &pairs);
        let giving = giving[first_prop_pair..].to_vec();
        // The hit as a rigid body takes it, for what wears and sounds: the same where the body does not give.
        let rigid = if giving.iter().any(Option::is_some) {
            let whole = solve_pairs(&mut start.clone(), &pairs, true).impulses;
            whole.into_iter().filter(|r| r.0 >= first_prop_pair).map(|(k, _, j)| (k - first_prop_pair, j)).collect()
        } else {
            car_out.iter().map(|&(k, _, j)| (k, j)).collect()
        };
        CarSolve { impulses: car_out, rigid, giving, push: push[0] }
    }

    /// The contacts of the awake prop `k`: its vertices against the ground faces and the fixed hulls, and both ways
    /// with the props near it (each pair once: with a prop taken earlier this step, the earlier one found them).
    fn contacts(
        &self,
        k: usize,
        world: &dyn WorldQuery,
        scenery: &Scenery,
        ground: &mut Vec<[[f32; 3]; 3]>,
    ) -> Vec<Contact> {
        let p = &self.props[k];
        let was = p.prev.iter().copied().fold((p.hull.low, p.hull.high), |(l, h), v| (l.min(v), h.max(v)));
        let (low, high) = (was.0 - Vec3::splat(MARGIN), was.1 + Vec3::splat(MARGIN));
        world.ground_triangles(low.to_array(), high.to_array(), ground);
        let tris = faces(ground);
        let mut out = Vec::new();
        let on = |c: Contact| Contact { body: Some(k as u32), ..c };
        for (v, &now) in p.hull.vertices.iter().enumerate() {
            out.extend(ground_contact(now, Some(p.prev[v]), &tris, p.reach, None).map(on));
        }
        for (index, hull) in scenery.near(low, high) {
            out.extend(manifold(&p.hull, hull, Source::Hull(index)).into_iter().map(on));
        }
        for j in self.near_ids(low, high) {
            let q = &self.props[j as usize];
            if j as usize == k || q.lost || (q.awake && q.slot != usize::MAX && q.slot < p.slot) {
                continue;
            }
            out.extend(manifold(&p.hull, &q.hull, Source::Prop(j)).into_iter().map(on));
        }
        out
    }

    /// The awake props take their solved velocities, move by them and may fall asleep (a prop counts down only while
    /// it touches something and both speeds are under its settings).
    fn integrate(&mut self, dt: f32, bodies: &[Body], push: &[Push], pairs: &[Pair]) {
        let mut touching = vec![false; bodies.len()];
        for p in pairs {
            touching[p.a] = true;
            if let Some(b) = p.b {
                touching[b] = true;
            }
        }
        let mut asleep = Vec::new();
        for &k in &self.awake {
            let p = &mut self.props[k as usize];
            let body = bodies[p.slot];
            (p.v, p.w) = (body.v, body.w);
            // The push moves the pose for this step only; the velocities carry none of it.
            let push = push[p.slot];
            p.position += (p.v + push.v) * dt;
            let spin = DQuat::from_vec4(((p.w + push.w) * (0.5 * dt)).as_dvec3().extend(0.0)) * p.orientation;
            p.orientation = (p.orientation + spin).normalize();
            p.prev = std::mem::take(&mut p.hull.vertices);
            p.hull = self.shapes[p.shape].moved(&matrix(p.orientation), p.position);
            p.moved = true;
            let [delay, linear, angular] = p.sleep;
            if p.v.length() >= linear || p.w.length() >= angular {
                p.timer = 0.0;
            } else if touching[p.slot] {
                p.timer += dt;
            }
            p.lost = p.position.z < p.boot.0.z - LOST_DEPTH;
            if p.timer > delay || p.lost {
                (p.v, p.w, p.timer, p.awake) = (Vec3::ZERO, Vec3::ZERO, 0.0, false);
                asleep.push(k);
            }
            p.slot = usize::MAX;
        }
        self.awake.retain(|k| !asleep.contains(k));
        for k in asleep {
            if !self.props[k as usize].lost {
                self.file(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BodyShape;
    use glam::Quat;
    use rerbr_car_contract::{GroundHit, SurfaceRead};

    /// Flat tarmac at z = `0`, as faces and rays.
    struct Plane;

    impl WorldQuery for Plane {
        fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
            let t = -from[2] / dir[2];
            (dir[2] < 0.0 && (0.0..=len).contains(&t)).then(|| GroundHit {
                point: (Vec3::from_array(from) + Vec3::from_array(dir) * t).to_array(),
                normal: [0.0, 0.0, 1.0],
                surface_tags: [2, 2],
                surface_blend: 0.0,
                wetness: 0.0,
                soil_depth: 0.0,
                water_depth: None,
            })
        }

        fn surface(&self, tag: u32) -> SurfaceRead {
            SurfaceRead {
                class: tag,
                friction_static: 1.0,
                friction_kinetic: 1.0,
                wetness: 0.0,
                soil_depth: 0.0,
                resistance: 0.0,
            }
        }

        fn ground_triangles(&self, _: [f32; 3], _: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
            out.clear();
            out.push([[-100.0, -100.0, 0.0], [100.0, 100.0, 0.0], [100.0, -100.0, 0.0]]);
            out.push([[-100.0, -100.0, 0.0], [-100.0, 100.0, 0.0], [100.0, 100.0, 0.0]]);
        }
    }

    /// The box `half` about the origin, as a grid's vertices.
    fn block(half: Vec3) -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        for x in [-1.0, 1.0] {
            for y in [-1.0, 1.0] {
                for z in [-1.0, 1.0] {
                    out.push((Vec3::new(x, y, z) * half).to_array());
                }
            }
        }
        out
    }

    fn prop<'a>(key: u32, vertices: &'a [[f32; 3]], at: Vec3, q: Quat, mass: f32) -> PropObject<'a> {
        PropObject {
            placement: Placement { key, vertices, orientation: q.to_array(), position: at.to_array() },
            inverse_mass: 1.0 / mass,
            inverse_inertia: [0.0; 3],
            sleep: Some([0.75, 0.5, 1.0]),
            handle: 40000 + key,
        }
    }

    fn energy(props: &Props) -> f32 {
        props
            .props
            .iter()
            .map(|p| {
                let i = Vec3::ONE / p.inv_inertia;
                let wl = matrix(p.orientation).transpose() * p.w;
                0.5 * p.v.length_squared() / p.inv_mass
                    + 0.5 * (i * wl * wl).element_sum()
                    + GRAVITY * p.position.z / p.inv_mass
            })
            .sum()
    }

    /// A post (0.1 × 0.1 × 1 m, 20 kg) dropped tilted from 0.5 m and a stack of two crates: they come to rest on the
    /// ground and fall asleep, never sink more than a few centimetres, never gain energy; at both steps.
    #[test]
    fn props_dropped_on_the_ground_come_to_rest_and_sleep() {
        for dt in [1.0 / 720.0, 0.007] {
            let post = block(Vec3::new(0.05, 0.05, 0.5));
            let crate_ = block(Vec3::splat(0.3));
            let tilt = Quat::from_rotation_x(0.3);
            let mut props = Props::of([
                prop(1, &post, Vec3::new(0.0, 0.0, 1.0), tilt, 20.0),
                prop(2, &crate_, Vec3::new(3.0, 0.0, 0.31), Quat::IDENTITY, 30.0),
                prop(2, &crate_, Vec3::new(3.0, 0.0, 0.95), Quat::IDENTITY, 30.0),
            ]);
            for k in 0..3 {
                props.wake(k);
            }
            let e0 = energy(&props);
            let mut deepest = 0.0f32;
            let mut rise = f32::MIN;
            let steps = (6.0 / dt) as usize;
            for _ in 0..steps {
                props.step(dt, None, &Plane, &Scenery::default());
                for p in &props.props {
                    deepest = deepest.max(-p.hull.low.z);
                    assert!(p.position.is_finite() && p.v.length() < 20.0, "{dt}: {p:?}");
                }
                rise = rise.max(energy(&props) - e0);
            }
            assert!(
                props.awake.is_empty(),
                "{dt}: still awake {:?} {:?}",
                props.awake,
                props.props.iter().map(|p| (p.position, p.v, p.w, p.timer)).collect::<Vec<_>>()
            );
            // A post landing at 3.5 m/s goes one step's travel deep at most, and rests within the slop.
            assert!(deepest < 0.05, "{dt}: sank {deepest} m");
            let rest = props.props.iter().map(|p| -p.hull.low.z).fold(f32::MIN, f32::max);
            assert!(rest < 0.01, "{dt}: rests {rest} m deep");
            assert!(rise < 1.0, "{dt}: energy rose {rise} J");
            // The post lies down; the crates stay stacked.
            let [post, low, high] = [0, 1, 2].map(|k| &props.props[k]);
            assert!(post.hull.high.z < 0.15, "{dt}: post top at {}", post.hull.high.z);
            assert!(
                (low.position.z - 0.3).abs() < 0.02 && (high.position.z - 0.9).abs() < 0.03,
                "{dt}: stack {} {}",
                low.position,
                high.position
            );
            assert!(props.moved().count() == 3);
        }
    }

    /// The upper crate of a stack of two yawed against the lower one stays on it: it rests on the overlap of the two
    /// faces, its centre over the support, and neither tips nor slides, at both steps and at yaws from 0.05 to 0.7 rad
    /// (the finder gave the vertices alone, too few and one-sided support points there; `notes/physical-car.md`).
    #[test]
    fn a_yawed_stack_of_crates_stays_up() {
        let mut failed = Vec::new();
        for dt in [1.0 / 720.0, 0.007] {
            for yaw in [0.0f32, 0.05, 0.1, 0.2, 0.4, 0.7] {
                let crate_ = block(Vec3::splat(0.3));
                let mut props = Props::of([
                    prop(2, &crate_, Vec3::new(3.0, 0.0, 0.31), Quat::IDENTITY, 30.0),
                    prop(2, &crate_, Vec3::new(3.0, 0.0, 0.95), Quat::from_rotation_z(yaw), 30.0),
                ]);
                for k in 0..2 {
                    props.wake(k);
                }
                for _ in 0..(6.0 / dt) as usize {
                    props.step(dt, None, &Plane, &Scenery::default());
                }
                let [low, high] = [0, 1].map(|k| &props.props[k]);
                let slid = (high.position - Vec3::new(3.0, 0.0, high.position.z)).length();
                let tilt = (matrix(high.orientation) * Vec3::Z).dot(Vec3::Z).clamp(-1.0, 1.0).acos().to_degrees();
                let ok = props.awake.is_empty()
                    && slid < 0.01
                    && (high.position.z - 0.9).abs() < 0.03
                    && (low.position.z - 0.3).abs() < 0.02
                    && tilt < 0.5;
                if !ok {
                    failed.push((dt, yaw));
                }
            }
        }
        assert!(failed.is_empty(), "tipped or slid: {failed:?}");
    }

    /// A yawed crate overhanging the one under it stays while its centre is over the overlap and falls off when it is
    /// not (the support polygon's edge is where it tips): offset 0.2 m of a 0.6 m crate stays, 0.4 m goes.
    #[test]
    fn an_overhanging_crate_stays_while_its_centre_is_over_the_support() {
        for dt in [1.0 / 720.0, 0.007] {
            for (offset, stays) in [(0.1f32, true), (0.2, true), (0.4, false)] {
                let crate_ = block(Vec3::splat(0.3));
                let mut props = Props::of([
                    prop(2, &crate_, Vec3::new(3.0, 0.0, 0.3), Quat::IDENTITY, 30.0),
                    prop(2, &crate_, Vec3::new(3.0 + offset, 0.0, 0.902), Quat::from_rotation_z(0.3), 30.0),
                ]);
                for k in 0..2 {
                    props.wake(k);
                }
                for _ in 0..(6.0 / dt) as usize {
                    props.step(dt, None, &Plane, &Scenery::default());
                }
                let high = &props.props[1];
                let on_top = (high.position.z - 0.9).abs() < 0.03 && (high.position.x - 3.0 - offset).abs() < 0.01;
                assert_eq!(on_top, stays, "{dt} offset {offset}: {:?}", high.position);
            }
        }
    }

    /// Clearing an area puts back the moved props in it, asleep at their boot poses, and leaves the others: a crate
    /// that rolled into the area and one that moved elsewhere.
    #[test]
    fn clearing_an_area_puts_back_the_props_moved_into_it() {
        let crate_ = block(Vec3::splat(0.3));
        let mut props = Props::of([
            prop(1, &crate_, Vec3::new(20.0, 0.0, 0.3), Quat::IDENTITY, 30.0),
            prop(1, &crate_, Vec3::new(-20.0, 0.0, 0.3), Quat::IDENTITY, 30.0),
            prop(1, &crate_, Vec3::new(0.5, 0.0, 0.3), Quat::IDENTITY, 30.0),
        ]);
        for (k, to) in [(0usize, Vec3::new(1.0, 1.0, 0.3)), (1, Vec3::new(-30.0, 0.0, 0.3))] {
            props.wake(k as u32);
            let p = &mut props.props[k];
            p.position = to;
            p.hull = props.shapes[p.shape].moved(&matrix(p.orientation), to);
            p.moved = true;
        }
        assert_eq!(props.clear(Vec3::new(-3.0, -3.0, -1.0), Vec3::new(3.0, 3.0, 2.0)), 1, "only the moved one in it");
        let [into, elsewhere, still] = [0, 1, 2].map(|k| &props.props[k]);
        assert_eq!(into.position, Vec3::new(20.0, 0.0, 0.3));
        assert!(!into.awake && !into.moved && !props.awake.contains(&0));
        assert_eq!(elsewhere.position, Vec3::new(-30.0, 0.0, 0.3));
        assert_eq!(still.position, Vec3::new(0.5, 0.0, 0.3), "never moved: stays");
        // Back in its cell: found where it stands again, not where it was.
        assert!(props.near(Vec3::new(19.0, -1.0, 0.0), Vec3::new(21.0, 1.0, 1.0)).iter().any(|(k, _)| *k == 0));
        assert!(!props.near(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 1.0)).iter().any(|(k, _)| *k == 0));
    }

    /// A 1200 kg box at 10 m/s into a 10 kg crate standing in its way (no ground near): the impulse between them
    /// conserves momentum, the crate leaves faster than the car, and no kinetic energy is made.
    #[test]
    fn a_car_hitting_a_prop_conserves_momentum_and_throws_it() {
        let crate_ = block(Vec3::splat(0.3));
        let at = Vec3::new(0.0, -2.3, 100.0);
        let mut props = Props::of([prop(1, &crate_, at, Quat::IDENTITY, 10.0)]);
        let car_mass = 1200.0;
        let half = Vec3::new(0.9, 2.0, 0.6);
        let mut car = Body {
            v: Vec3::new(0.0, -10.0, 0.0),
            w: Vec3::ZERO,
            inv_mass: 1.0 / car_mass,
            inv_inertia: Mat3::from_diagonal(Vec3::new(1.0 / 2000.0, 1.0 / 600.0, 1.0 / 2200.0)),
            cg: Vec3::new(0.0, 0.0, 100.0),
        };
        let dt = 0.007;
        let mut prev: Option<BodyShape> = None;
        let mut touched = 0;
        for _ in 0..100 {
            car.cg += car.v * dt;
            let now = BodyShape::boxed(car.cg, Mat3::IDENTITY, half).unwrap();
            let (low, high) = crate::query_bounds(&now, prev.as_ref());
            let near = props.near(low, high);
            let contacts = crate::find(&now, prev.as_ref(), &[], &Scenery::default(), &near);
            let before = (car.v * car_mass, props.props[0].v / props.props[0].inv_mass);
            let ke = |car: &Body, props: &Props| {
                0.5 * car_mass * car.v.length_squared()
                    + 0.5 * props.props[0].v.length_squared() / props.props[0].inv_mass
            };
            let ke0 = ke(&car, &props);
            let impulses = props.step(dt, Some((&mut car, &contacts)), &Plane, &Scenery::default()).impulses;
            if !contacts.is_empty() {
                touched += 1;
                let total: Vec3 = impulses.iter().map(|(_, _, j)| *j).sum();
                assert!(((car.v * car_mass - before.0) - total).length() < 1e-2 * total.length().max(1.0));
                // The prop's change: the opposite impulse and one step's gravity.
                let prop = props.props[0].v / props.props[0].inv_mass;
                let gravity = Vec3::new(0.0, 0.0, -GRAVITY * dt) / props.props[0].inv_mass;
                let sum = (car.v * car_mass - before.0) + (prop - before.1 - gravity);
                assert!(sum.length() < 1e-2 * total.length().max(1.0), "momentum {sum:?} of {total:?}");
                assert!(ke(&car, &props) <= ke0 + 1.0, "energy made");
            }
            prev = Some(now);
        }
        assert!(touched > 0);
        let p = &props.props[0];
        assert!(p.v.y < car.v.y - 1.0, "the crate is thrown ahead: {} against {}", p.v.y, car.v.y);
        // 10 kg against 1200 kg: the car keeps nearly all its speed.
        assert!(car.v.y < -9.6 && car.v.y > -10.0, "{}", car.v.y);
    }

    /// A hull car against a prop: the contacts are the prop's, pushed along one normal that separates them (the car's
    /// front pushed back, the prop forward), and a hull the prop does not reach finds none.
    #[test]
    fn a_hull_meets_a_prop_along_one_normal() {
        let template = std::sync::Arc::new(
            crate::BodyTemplate::of_hull(
                &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                    .iter()
                    .flat_map(|&(sx, sy)| [[0.9 * sx, 2.0 * sy, -0.5], [0.7 * sx, 1.2 * sy, 0.5]])
                    .collect::<Vec<_>>(),
            )
            .unwrap(),
        );
        let at = |y: f32| {
            let pose = rerbr_car_contract::CarPose {
                position: [0.0, y, 1.0],
                orientation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
            };
            BodyShape::of(&template, &pose)
        };
        let post = block(Vec3::new(0.1, 0.1, 1.0));
        let props = Props::of([prop(1, &post, Vec3::new(0.0, 2.9, 1.0), Quat::IDENTITY, 2000.0)]);
        let (low, high) = crate::query_bounds(&at(0.0), None);
        // The car's front at y = 2.0; the post's near face at 2.8: clear. Moved 1 m on, the front is 0.2 m into the post.
        assert!(crate::find(&at(0.0), None, &[], &Scenery::default(), &props.near(low, high)).is_empty());
        let (low, high) = crate::query_bounds(&at(1.0), Some(&at(0.0)));
        let contacts = crate::find(&at(1.0), Some(&at(0.0)), &[], &Scenery::default(), &props.near(low, high));
        assert!(!contacts.is_empty() && contacts.iter().all(|c| c.source == Source::Prop(0)), "{contacts:?}");
        assert!(contacts.iter().all(|c| c.normal.dot(contacts[0].normal) > 0.999), "one normal: {contacts:?}");
        assert!(contacts[0].normal.y < -0.7, "the car is pushed back: {:?}", contacts[0].normal);
    }

    /// A crate the box swallowed deep (its centre inside the box, near the floor): every contact pushes along one
    /// normal, the box's floor's, the shortest way out.
    #[test]
    fn a_swallowed_prop_leaves_by_one_normal() {
        let crate_ = block(Vec3::splat(0.3));
        let props = Props::of([prop(1, &crate_, Vec3::new(0.2, -1.0, -0.45), Quat::from_rotation_z(0.4), 10.0)]);
        let now = BodyShape::boxed(Vec3::ZERO, Mat3::IDENTITY, Vec3::new(0.9, 2.0, 0.6)).unwrap();
        let near = props.near(Vec3::splat(-3.0), Vec3::splat(3.0));
        let contacts = crate::find(&now, None, &[], &Scenery::default(), &near);
        assert!(!contacts.is_empty());
        // The car is pushed up, the crate down.
        assert!(contacts.iter().all(|c| c.normal.z > 0.999 && c.source == Source::Prop(0)), "{contacts:?}");
    }

    /// 808 props asleep cost a cell lookup when nothing comes near.
    #[test]
    fn sleeping_props_are_not_stepped() {
        let crate_ = block(Vec3::splat(0.3));
        let objects: Vec<PropObject> = (0..808)
            .map(|k| {
                prop(1, &crate_, Vec3::new((k % 30) as f32 * 9.0, (k / 30) as f32 * 9.0, 0.3), Quat::IDENTITY, 10.0)
            })
            .collect();
        let mut props = Props::of(objects);
        assert_eq!(props.len(), 808);
        let t0 = std::time::Instant::now();
        for _ in 0..1000 {
            let near = props.near(Vec3::new(-50.0, -50.0, 0.0), Vec3::new(-45.0, -45.0, 2.0));
            assert!(near.is_empty());
            props.step(0.007, None, &Plane, &Scenery::default());
        }
        eprintln!("808 asleep: {:.2} us a step", t0.elapsed().as_secs_f64() * 1e3);
        assert!(props.awake.is_empty() && props.moved().count() == 0);
    }
}
