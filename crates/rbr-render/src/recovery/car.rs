//! The car as the recovery handles it (ours): its outside as people lay hands on it, and how it moves. A car that went
//! over lies on its side, is rocked up past its balance, falls on its own weight and settles on its springs
//! ([`Motion::righted`]); one still on its wheels is pushed along the road to where it stands ([`Motion::pushed`]).
//! Pure, in the body's frame (`x` its left, `y` back, `z` up, the centre of gravity at the origin); times are seconds
//! since the call.

use crate::stage_probe::ray_triangle_t;
use glam::{Mat4, Quat, Vec2, Vec3};
use rayon::prelude::*;
use std::sync::Arc;

const GRAVITY: f32 = 9.81;
/// The motion's steps, seconds.
const DT: f32 = 1.0 / 240.0;

/// Whether a segment passes through a box about the origin's axes.
pub fn crosses(a: Vec3, b: Vec3, low: Vec3, high: Vec3) -> bool {
    let way = b - a;
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for k in 0..3 {
        if way[k].abs() < 1e-6 {
            if a[k] < low[k] || a[k] > high[k] {
                return false;
            }
            continue;
        }
        let (t, u) = ((low[k] - a[k]) / way[k], (high[k] - a[k]) / way[k]);
        (from, to) = (from.max(t.min(u)), to.min(t.max(u)));
    }
    from < to
}

/// Triangles, with the box about each [`CHUNK`] of them: a car model's lie by its parts, and it has up to 700,000,
/// for a few dozen touches.
struct Faces {
    triangles: Vec<[Vec3; 3]>,
    boxes: Vec<(Vec3, Vec3)>,
}

const CHUNK: usize = 64;

fn bounds<'a>(points: impl Iterator<Item = &'a Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)))
}

impl Faces {
    fn new(triangles: Vec<[Vec3; 3]>) -> Faces {
        let boxes = triangles.chunks(CHUNK).map(|chunk| bounds(chunk.iter().flatten())).collect();
        Faces { triangles, boxes }
    }

    /// The chunks with their boxes, side by side (each query walks them all).
    fn chunks(&self) -> impl ParallelIterator<Item = (&[[Vec3; 3]], &(Vec3, Vec3))> {
        self.triangles.par_chunks(CHUNK).zip(&self.boxes).with_min_len(512)
    }

    /// The first face, from either side, between `from` and `to`: the point and the normal toward `from`.
    fn segment(&self, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3)> {
        let way = to - from;
        let hit = |&[a, b, c]: &[Vec3; 3]| {
            let t = ray_triangle_t(from, way, a, b, c).or_else(|| ray_triangle_t(from, way, a, c, b))?;
            (0.0..=1.0).contains(&t).then_some((t, (b - a).cross(c - a)))
        };
        let hits: Vec<(f32, Vec3)> = self
            .chunks()
            .filter(|(_, (lo, hi))| crosses(from, to, *lo - 1e-3, *hi + 1e-3))
            .flat_map_iter(|(chunk, _)| chunk.iter().filter_map(hit))
            .collect();
        let (t, normal) = hits.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        let normal = normal.normalize_or_zero();
        Some((from + way * t, if normal.dot(way) > 0.0 { -normal } else { normal }))
    }
}

/// The car's outside, standing on its wheels.
#[derive(Clone)]
pub struct Shape {
    faces: Arc<Faces>,
    /// The outline seen from behind (x, z), convex, anticlockwise.
    outline: Vec<Vec2>,
    pub wheels: [Vec3; 4],
    pub radius: f32,
    pub low: Vec3,
    pub high: Vec3,
}

impl Shape {
    /// The shape of the outside's `triangles` and its `wheels`' middles, `radius` across half.
    pub fn new(triangles: Vec<[Vec3; 3]>, wheels: [Vec3; 4], radius: f32) -> Shape {
        let (low, high) = bounds(triangles.iter().flatten());
        Shape {
            outline: outline(triangles.iter().flatten().map(|p| Vec2::new(p.x, p.z)), low.x, high.x),
            faces: Arc::new(Faces::new(triangles)),
            wheels,
            radius,
            low,
            high,
        }
    }

    /// The ground's height under the standing car.
    pub fn ground(&self) -> f32 {
        self.wheels.iter().map(|w| w.z).sum::<f32>() * 0.25 - self.radius
    }

    /// Where a hand coming from `from` toward `to` meets the outside, and the way out of it there.
    pub fn touch(&self, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3)> {
        self.faces.segment(from, to)
    }

    /// The outline of the car's `half` to each side of `y` along it, as [`Shape::outline`].
    pub fn slice(&self, y: f32, half: f32) -> Vec<Vec2> {
        let (from, to) = (y - half, y + half);
        let cut = |p: Vec3, q: Vec3| {
            let edge = p.y.clamp(from, to);
            let at = if edge == p.y { p } else { p.lerp(q, (edge - p.y) / (q.y - p.y)) };
            Vec2::new(at.x, at.z)
        };
        // Of each face's edges what lies in between.
        let points: Vec<Vec2> = self
            .faces
            .chunks()
            .filter(|(_, (lo, hi))| hi.y > from && lo.y < to)
            .flat_map_iter(|(chunk, _)| chunk.iter().flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]]))
            .filter(|[a, b]| a.y.max(b.y) > from && a.y.min(b.y) < to)
            .flat_map_iter(|[a, b]| [cut(a, b), cut(b, a)])
            .collect();
        outline(points.into_iter(), self.low.x, self.high.x)
    }

    /// The outline's lowest height with the car leant by `angle` toward side `side`.
    fn lowest(&self, side: f32, angle: f32) -> f32 {
        let (sin, cos) = angle.sin_cos();
        self.outline.iter().map(|p| p.y * cos - side * p.x * sin).fold(f32::MAX, f32::min)
    }

    /// The outer edge of the tyres on side `side` (1 left, -1 right): the line the car turns about as it is righted.
    fn edge(&self, side: f32) -> f32 {
        let near = self.ground() + 0.04;
        self.outline.iter().filter(|p| p.y < near).map(|p| p.x * side).fold(0.6, f32::max)
    }
}

/// The convex outline of `points` from `low` to `high` across, anticlockwise; the points are thinned to 2 cm columns
/// first.
fn outline(points: impl Iterator<Item = Vec2>, low: f32, high: f32) -> Vec<Vec2> {
    let mut columns = vec![None; ((high - low).clamp(0.0, 20.0) * 50.0) as usize + 1];
    let last = columns.len() - 1;
    for p in points {
        let c = columns[(((p.x - low) * 50.0) as usize).min(last)].get_or_insert([p, p]);
        if p.y < c[0].y {
            c[0] = p;
        }
        if p.y > c[1].y {
            c[1] = p;
        }
    }
    let mut sorted: Vec<Vec2> = columns.into_iter().flatten().flatten().collect();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut hull: Vec<Vec2> = Vec::new();
        for p in points {
            while hull.len() > 1
                && (hull[hull.len() - 1] - hull[hull.len() - 2]).perp_dot(p - hull[hull.len() - 1]) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };
    let mut hull = half(&mut sorted.iter().copied());
    hull.extend(half(&mut sorted.iter().rev().copied()));
    hull
}

/// The car at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// Its body against where it will stand, in the standing body's frame.
    pub body: Mat4,
    /// How far each wheel stands up into its arch (negative: hangs), metres.
    pub travel: [f32; 4],
    /// How far the wheels have still to roll ahead, metres.
    pub roll: f32,
}

/// A car standing.
impl Default for Moment {
    fn default() -> Moment {
        Moment { body: Mat4::IDENTITY, travel: [0.0; 4], roll: 0.0 }
    }
}

/// How far the wheels hang off the ground and how far they come up on landing, metres.
const DROOP: f32 = 0.07;
const BUMP: f32 = 0.08;

/// Righting: the first heave rocks the car, the second takes it past its balance (from, to; seconds since the call).
const ROCK: [f32; 2] = [0.45, 1.05];
const HEAVE: [f32; 2] = [1.05, 1.75];
/// How far the first heave gets, radians, and how fast the car goes over its balance, radians a second.
const ROCKED: f32 = 0.2;
const OVER: f32 = 0.95;
/// The car's roll inertia over its mass, m2 (450 kg m2 at 1200 kg).
const INERTIA: f32 = 0.375;
/// The springs it lands on: their pace, radians a second, and damping, and the share of the fall's speed they take.
const SPRING: f32 = 12.0;
const DAMPING: f32 = 0.3;
const LANDING: f32 = 0.55;

/// Pushing: from rest at the call's `from` the car gathers speed to `fast`, m/s, and is braked to stand at `stand`.
const PUSH_FROM: f32 = 0.3;
const PUSH_FAST: f32 = 1.5;
const PUSH_LET_GO: f32 = 2.05;
const PUSH_STAND: f32 = 2.75;
/// The road is measured under the pushed car this often, metres.
const ROAD_STEP: f32 = 0.1;

enum Way {
    /// Per step the lean, radians, and how far the centre of gravity is off its standing place (across toward the
    /// lean's side, up); the time it is past its balance and the time it lands.
    Righted { side: f32, steps: Vec<[f32; 3]>, over: f32, landed: f32 },
    /// Per step the metres left to go and the nose's dive, radians; every [`ROAD_STEP`] metres back the standing
    /// body's place against its last.
    Pushed { steps: Vec<[f32; 2]>, road: Vec<(Quat, Vec3)> },
}

/// The car's motion through the scene.
pub struct Motion {
    shape: Shape,
    way: Way,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How far `t` is through `span`, 0 to 1.
fn through([from, to]: [f32; 2], t: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

impl Motion {
    /// The car lying on its `side` (1 left, -1 right) put back on its wheels.
    pub fn righted(shape: Shape, side: f32) -> Motion {
        let (edge, ground) = (shape.edge(side), shape.ground());
        // The centre of gravity's place leant about the tyres' edge, lifted so nothing is under the ground.
        let leant = |angle: f32| {
            let (sin, cos) = angle.sin_cos();
            let pivot = Vec2::new(edge, ground);
            let across = pivot.x - (pivot.x * cos + pivot.y * sin);
            let lift = ground - shape.lowest(side, angle);
            Vec2::new(across, lift)
        };
        let degrees = |d: i32| (d as f32).to_radians();
        // It balances where the centre of gravity is highest and lies where it is lowest past that.
        let balance =
            (25..75).max_by(|&a, &b| leant(degrees(a)).y.total_cmp(&leant(degrees(b)).y)).map_or(1.0, degrees);
        let lying = (balance.to_degrees() as i32 + 10..125)
            .min_by(|&a, &b| leant(degrees(a)).y.total_cmp(&leant(degrees(b)).y))
            .map_or(1.5, degrees);

        let mut steps = Vec::new();
        let (mut angle, mut speed, mut landed, mut over) = (lying, 0.0f32, None, HEAVE[1]);
        let mut place = leant(lying);
        let mut drift = Vec2::ZERO;
        for k in 0.. {
            let t = k as f32 * DT;
            if landed.is_none() {
                if t < ROCK[1] {
                    // Up on the first heave and most of the way back.
                    let x = through(ROCK, t);
                    angle = lying - ROCKED * ((std::f32::consts::PI * x).sin().powi(2) * 0.75 + 0.25 * smooth(x));
                } else if t < HEAVE[1] {
                    // A cubic from rest to its balance, going over at [`OVER`].
                    let (x, long) = (through(HEAVE, t), HEAVE[1] - HEAVE[0]);
                    let (from, to) = (lying - 0.25 * ROCKED, balance - 0.03);
                    let along = x * x * (3.0 - 2.0 * x);
                    let slope = x * x * (x - 1.0) * long * -OVER;
                    let next = from + (to - from) * along + slope;
                    speed = (next - angle) / DT;
                    angle = next;
                    over = t;
                } else {
                    // Falling about the tyres' edge.
                    let arm = Vec2::new(edge, -ground);
                    let lever = (edge - leant(angle).x).max(0.0);
                    speed -= GRAVITY * lever / (INERTIA + arm.length_squared()) * DT;
                    angle += speed * DT;
                    // The far wheels hang and touch first.
                    if angle < DROOP / (2.0 * edge) {
                        landed = Some(t);
                        drift = Vec2::new(0.0, (speed * edge * LANDING).max(-1.4));
                        speed *= LANDING;
                    }
                }
                place = leant(angle);
            } else {
                let spring = |x: f32, v: f32| v - (SPRING * SPRING * x + 2.0 * DAMPING * SPRING * v) * DT;
                speed = spring(angle, speed);
                angle += speed * DT;
                drift.y = spring(place.y, drift.y);
                place = Vec2::new(place.x * (1.0 - 8.0 * DT), place.y + drift.y * DT);
            }
            steps.push([angle, place.x, place.y]);
            if landed.is_some_and(|at| t > at + 2.5) || t > 8.0 {
                break;
            }
        }
        let landed = landed.unwrap_or(8.0);
        Motion { shape, way: Way::Righted { side, steps, over, landed } }
    }

    /// The car pushed ahead to where it stands; `road(back)` is the standing body `back` metres behind that against its
    /// last place, `None` where it cannot stand.
    pub fn pushed(shape: Shape, road: impl Fn(f32) -> Option<Mat4>) -> Motion {
        let speed = |t: f32| match t {
            // The pushers' strides pulse in the speed.
            t if t < PUSH_LET_GO => {
                let gathered = PUSH_FAST * smooth(through([PUSH_FROM, 1.5], t)).max(0.12);
                gathered * (1.0 + 0.1 * (t * 11.0).sin())
            }
            t => PUSH_FAST * (1.0 - through([PUSH_LET_GO, PUSH_STAND], t).powi(2)),
        };
        let count = (PUSH_STAND / DT) as usize;
        let whole: f32 = (0..count).map(|k| speed(k as f32 * DT) * DT).sum();
        let mut places = vec![(Quat::IDENTITY, Vec3::ZERO)];
        while (places.len() as f32 - 1.0) * ROAD_STEP < whole {
            let Some(place) = road(places.len() as f32 * ROAD_STEP) else { break };
            let (_, turn, at) = place.to_scale_rotation_translation();
            places.push((turn, at));
        }
        // Short of road behind, the whole push is as much shorter.
        let share = ((places.len() - 1) as f32 * ROAD_STEP / whole).min(1.0);
        let (mut left, mut dive, mut diving) = (whole * share, 0.0f32, 0.0f32);
        let mut steps = Vec::with_capacity(count);
        for k in 0..count + 480 {
            let t = k as f32 * DT;
            let braked = if (PUSH_LET_GO + 0.25..PUSH_STAND).contains(&t) { 2.6 } else { 0.0 };
            diving += (braked * share - SPRING * SPRING * dive - 2.0 * DAMPING * SPRING * diving) * DT;
            dive += diving * DT;
            steps.push([left, dive]);
            if k < count {
                left = (left - speed(t) * DT * share).max(0.0);
            }
        }
        Motion { shape, way: Way::Pushed { steps, road: places } }
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// The side the car lies on at first (1 left, -1 right); `None` for a pushed one.
    pub fn side(&self) -> Option<f32> {
        match self.way {
            Way::Righted { side, .. } => Some(side),
            Way::Pushed { .. } => None,
        }
    }

    /// When it lands on its wheels; `None` for a pushed one.
    pub fn landed(&self) -> Option<f32> {
        match self.way {
            Way::Righted { landed, .. } => Some(landed),
            Way::Pushed { .. } => None,
        }
    }

    /// When the car needs no more pushing: past its balance, or rolling on to its place.
    pub fn let_go(&self) -> f32 {
        match self.way {
            Way::Righted { over, .. } => over + 0.12,
            Way::Pushed { .. } => PUSH_LET_GO,
        }
    }

    /// When it needs nobody near it any more: landed, or rolling on by itself.
    pub fn freed(&self) -> f32 {
        self.landed().unwrap_or(self.let_go() + 0.15)
    }

    /// How far to its side the leaning car's `slice` ([`Shape::slice`]) stands out over the ground at `t`, up to `high`,
    /// from the standing body's middle; `None` for a pushed one.
    pub fn stands_out(&self, slice: &[Vec2], t: f32, high: f32) -> Option<f32> {
        let side = self.side()?;
        let body = self.at(t).body;
        let floor = self.shape.ground();
        let leant: Vec<Vec2> = slice
            .iter()
            .map(|p| body.transform_point3(Vec3::new(p.x, 0.0, p.y)))
            .map(|p| Vec2::new(p.x * side, p.z - floor))
            .collect();
        let edges = leant.iter().zip(leant.iter().cycle().skip(1));
        // Of each edge what is under `high`.
        let under = edges.filter(|(a, b)| a.y.min(b.y) < high).flat_map(|(a, b)| {
            let cut = |p: Vec2, q: Vec2| if p.y <= high { p } else { q + (p - q) * ((high - q.y) / (p.y - q.y)) };
            [cut(*a, *b).x, cut(*b, *a).x]
        });
        under.max_by(f32::total_cmp)
    }

    /// How hard it is pushed at `t`, 0 to 1.
    pub fn effort(&self, t: f32) -> f32 {
        let swell = |span: [f32; 2]| (std::f32::consts::PI * through(span, t)).sin().max(0.0).sqrt();
        match self.way {
            Way::Righted { .. } => swell([ROCK[0] - 0.1, ROCK[1] - 0.15]).max(swell([HEAVE[0], HEAVE[1] + 0.3])),
            Way::Pushed { .. } => 0.75 + 0.25 * (t * 11.0).sin(),
        }
    }

    /// The car at `t`.
    pub fn at(&self, t: f32) -> Moment {
        let at = t.max(0.0) / DT;
        let (k, f) = (at as usize, at.fract());
        match &self.way {
            Way::Righted { side, steps, .. } => {
                let last = steps.len() - 1;
                let (a, b) = (steps[k.min(last)], steps[(k + 1).min(last)]);
                let [angle, across, up] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f);
                let body = Mat4::from_rotation_translation(
                    Quat::from_axis_angle(Vec3::Y * *side, angle),
                    Vec3::new(across * side, 0.0, up),
                );
                Moment { body, travel: self.travel(&body), roll: 0.0 }
            }
            Way::Pushed { steps, road } => {
                let last = steps.len() - 1;
                let (a, b) = (steps[k.min(last)], steps[(k + 1).min(last)]);
                let [left, dive] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f);
                let along = left / ROAD_STEP;
                let i = (along as usize).min(road.len() - 1);
                let (from, to) = (road[i], road[(i + 1).min(road.len() - 1)]);
                let turn = from.0.slerp(to.0, along.fract());
                let place = Mat4::from_rotation_translation(turn, from.1.lerp(to.1, along.fract()));
                let nose = Mat4::from_quat(Quat::from_rotation_x(dive));
                let travel = self.travel(&nose);
                Moment { body: place * nose, travel, roll: left }
            }
        }
    }

    /// Each wheel's travel with the body at `body`: down as far as it hangs or to the ground.
    fn travel(&self, body: &Mat4) -> [f32; 4] {
        let upright = body.z_axis.z.max(0.3);
        self.shape.wheels.map(|wheel| {
            let over = body.transform_point3(wheel).z - self.shape.ground() - self.shape.radius;
            (-over / upright).clamp(-DROOP, BUMP)
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn a_segment_through_a_box_crosses_it() {
        let (low, high) = (Vec3::splat(-1.0), Vec3::ONE);
        assert!(crosses(Vec3::X * -3.0, Vec3::X * 3.0, low, high));
        assert!(!crosses(Vec3::new(-3.0, 1.5, 0.0), Vec3::new(3.0, 1.5, 0.0), low, high));
        assert!(!crosses(Vec3::X * -3.0, Vec3::X * -2.0, low, high));
    }

    /// A car of boxes: 1.7 m wide, 1.4 m high, 4 m long, the centre of gravity 0.5 m up.
    pub fn car() -> Shape {
        let mut triangles = Vec::new();
        let mut block = |low: [f32; 3], high: [f32; 3]| {
            let p =
                |i: usize| Vec3::from_array(std::array::from_fn(|k| if i >> k & 1 == 0 { low[k] } else { high[k] }));
            for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
                triangles.extend([[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]]);
            }
        };
        block([-0.85, -2.0, -0.3], [0.85, 2.0, 0.35]);
        block([-0.6, -0.6, 0.35], [0.6, 1.3, 0.9]);
        let wheels = [(0.75, -1.25), (-0.75, -1.25), (0.75, 1.25), (-0.75, 1.25)].map(|(x, y)| Vec3::new(x, y, -0.2));
        for w in wheels {
            block([w.x - 0.1, w.y - 0.3, -0.5], [w.x + 0.1, w.y + 0.3, 0.1]);
        }
        Shape::new(triangles, wheels, 0.3)
    }

    #[test]
    fn a_car_on_its_side_is_rocked_falls_and_stands_where_it_was_put() {
        for side in [1.0, -1.0] {
            let motion = Motion::righted(car(), side);
            let up = |t: f32| motion.at(t).body.transform_vector3(Vec3::Z);
            // On its side, its roof toward it.
            assert!(up(0.3).x * side > 0.95, "{}", up(0.3));
            let landed = motion.landed().unwrap();
            assert!((2.0..2.8).contains(&landed), "landed at {landed}");
            assert!(up(landed + 0.02).z > 0.99);
            let last = motion.at(landed + 2.0);
            assert!((last.body.w_axis.truncate()).length() < 0.005, "{last:?}");
            assert!(last.body.z_axis.z > 0.9999 && last.travel.iter().all(|t| t.abs() < 0.005), "{last:?}");
            for k in 0..500 {
                let t = k as f32 * 0.01;
                let (a, b) = (motion.at(t).body, motion.at(t + 0.01).body);
                // Nothing jumps, and nothing goes under the ground but the tyres into their arches.
                assert!((a.w_axis - b.w_axis).length() < 0.05, "at {t}");
                if t < landed {
                    let low = motion.shape().faces_low(&a);
                    assert!(low > motion.shape().ground() - 0.01, "{low} at {t}");
                }
            }
        }
    }

    impl Shape {
        fn faces_low(&self, body: &Mat4) -> f32 {
            let point = |p: &Vec2| body.transform_point3(Vec3::new(p.x, 0.0, p.y)).z;
            self.outline.iter().map(point).fold(f32::MAX, f32::min)
        }
    }

    #[test]
    fn a_leaning_car_stands_out_over_its_side() {
        let motion = Motion::righted(car(), 1.0);
        let slice = |y: f32| motion.shape().slice(y, 0.3);
        let at = |y: f32, t: f32| motion.stands_out(&slice(y), t, 1.0).unwrap();
        // Lying flat on its side, 0.85 m from its middle, as far out as its bonnet (0.85 m) and its roof (1.4 m) are
        // high; standing, its side.
        assert!((at(-1.5, 0.0) - 1.7).abs() < 0.03, "{}", at(-1.5, 0.0));
        assert!((at(0.4, 0.0) - 2.25).abs() < 0.03, "{}", at(0.4, 0.0));
        assert!((at(-1.5, 6.0) - 0.85).abs() < 0.03, "{}", at(-1.5, 6.0));
    }

    #[test]
    fn a_pushed_car_rolls_up_to_its_place() {
        let back = |d: f32| Some(Mat4::from_translation(Vec3::new(0.0, d, 0.0)));
        let motion = Motion::pushed(car(), back);
        let left = |t: f32| motion.at(t).body.w_axis.y;
        assert!((1.5..3.5).contains(&left(0.3)), "{}", left(0.3));
        assert!((0..300).all(|k| left(k as f32 * 0.01 + 0.01) <= left(k as f32 * 0.01) + 1e-4));
        assert!(left(3.0).abs() < 1e-3 && motion.at(3.0).roll.abs() < 1e-3);
        // Only half a metre of road behind it.
        let short = Motion::pushed(car(), |d| (d < 0.55).then(|| Mat4::from_translation(Vec3::Y * d)));
        assert!((0.4..0.55).contains(&short.at(0.0).body.w_axis.y), "{}", short.at(0.0).body.w_axis.y);
    }
}
