//! The camera the recovery is seen through (ours): someone standing by the road, picked among a ring of places round
//! the car for what it sees of the car and of the people at it, with a lens to fit them, held by hand.

use super::car::Motion;
use super::crew::Helper;
use super::END;
use crate::camera::Lens;
use crate::stage_probe::StageProbe;
use glam::{Mat4, Vec2, Vec3};

/// The places tried: from the car's middle to the front along the car, to the lying side (or the helpers') across it,
/// and how much each is liked. Metres.
const RIGHTING: [(f32, f32, f32); 10] = [
    (6.4, 2.2, 1.0),
    (6.0, 3.6, 0.97),
    (6.6, 0.4, 0.93),
    (-6.6, 2.2, 0.9),
    (-6.2, 3.6, 0.87),
    (-6.8, 0.4, 0.84),
    (5.0, 5.2, 0.8),
    (-5.0, 5.2, 0.75),
    (5.6, -3.2, 0.7),
    (-5.6, -3.2, 0.66),
];
const PUSHING: [(f32, f32, f32); 10] = [
    (-1.2, 6.4, 1.0),
    (-1.2, -6.4, 0.99),
    (-3.4, 5.6, 0.97),
    (-3.4, -5.6, 0.96),
    (1.6, 6.2, 0.92),
    (1.6, -6.2, 0.91),
    (-5.6, 4.2, 0.88),
    (-5.6, -4.2, 0.87),
    (4.6, 4.4, 0.8),
    (4.6, -4.4, 0.79),
];
/// How near the car each is tried, of those distances.
const NEARER: [f32; 3] = [1.0, 0.85, 0.7];
/// The eye's height over the ground, metres.
const EYE: [f32; 2] = [1.35, 2.1];
/// The lens, horizontal, radians: as long as it may be and as wide.
const LENS: [f32; 2] = [0.55, 1.25];
/// Half of someone's breadth, metres.
const BODY: f32 = 0.3;
/// The room the subjects leave at the picture's edges.
const MARGIN: f32 = 1.12;
/// The times a place is judged by, seconds since the call.
const TIMES: [f32; 5] = [0.7, 1.3, 1.9, 2.6, 3.4];
/// The look follows the car and the people at this step, evened over this many steps to each side, seconds.
const LOOK: f32 = 0.1;
const EVENED: usize = 4;
/// People this far apart in the picture are told apart, radians, and how much of the score that is.
const APART: f32 = 0.09;
const TOLD_APART: f32 = 0.2;

/// The camera's place and lens through the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    eye: Vec3,
    /// The way it drifts over the scene, metres.
    drift: Vec3,
    /// Where it looks, every [`LOOK`] seconds from the call.
    looks: Vec<Vec3>,
    fov: f32,
    /// When the car lands and shakes it.
    thud: Option<f32>,
    /// How well it sees the scene, 1 at best.
    pub score: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Whether a segment passes through a box about the origin's axes.
fn crosses(a: Vec3, b: Vec3, low: Vec3, high: Vec3) -> bool {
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

/// What the scene shows at one of [`TIMES`]: the car's frame and the points to see, the people's first.
struct Subject {
    car: Mat4,
    people: Vec<Vec3>,
    body: Vec<Vec3>,
    /// The people's knees and the wheels, which a sign or a bank may hide.
    low: Vec<Vec3>,
}

impl Camera {
    /// The best place to see the car of `motion` come to stand at `stand` (the body's frame to the stage) with the
    /// `crew` at it, `side` the side of the car most of them are on; `blocks` is what stands about (stage axes swapped
    /// to z up, both faces), `others` where people stand and `ground` the height under a point near its height.
    pub fn find(
        motion: &Motion,
        crew: &[&Helper],
        stand: &Mat4,
        side: f32,
        (blocks, others): (&StageProbe, &[Vec3]),
        ground: &(dyn Fn(Vec3) -> Option<f32> + Sync),
    ) -> Camera {
        use rayon::prelude::*;
        let shape = motion.shape();
        let (low, high) = (shape.low, shape.high);
        let subject = |t: f32| {
            let car = *stand * motion.at(t).body;
            let ends = [low.y * 0.95, high.y * 0.95].into_iter();
            let body = ends.flat_map(|y| [low.x, high.x].map(|x| Vec3::new(x * 0.8, y, 0.5 * high.z)));
            let body = body.map(|p| car.transform_point3(p)).collect();
            let wheels = shape.wheels.iter().map(|&w| car.transform_point3(w));
            let low = crew.iter().map(|h| h.knees(t)).chain(wheels).collect();
            Subject { car, people: crew.iter().map(|h| h.chest(t)).collect(), body, low }
        };
        let subjects = TIMES.map(subject);
        let swap = |v: Vec3| Vec3::new(v.x, v.z, v.y);
        let clear = |eye: Vec3, to: Vec3| {
            let (from, way) = (Vec2::new(eye.x, eye.z), Vec2::new(to.x - eye.x, to.z - eye.z));
            others.iter().all(|other| {
                let at = Vec2::new(other.x, other.z) - from;
                let along = (at.dot(way) / way.length_squared()).clamp(0.0, 0.94);
                at.distance(way * along) > BODY || eye.lerp(to, along).y > other.y + 1.9
            })
        };
        let sees =
            |eye: Vec3, to: Vec3| clear(eye, to) && blocks.segment(swap(eye), swap(eye.lerp(to, 0.94))).is_none();
        // The car hides who is behind it: its body to the sills' height and its cabin.
        let hidden = |s: &Subject, eye: Vec3, to: Vec3| {
            let own = s.car.inverse();
            let (a, b) = (own.transform_point3(eye), own.transform_point3(eye.lerp(to, 0.94)));
            let waist = low.z + 0.6 * (high.z - low.z);
            let long = high.y - low.y;
            crosses(a, b, low * 0.95, Vec3::new(high.x * 0.95, high.y * 0.95, waist))
                || crosses(
                    a,
                    b,
                    Vec3::new(low.x * 0.7, low.y + 0.35 * long, waist),
                    Vec3::new(high.x * 0.7, high.y - 0.15 * long, high.z * 0.95),
                )
        };
        let places = if motion.side().is_some() { &RIGHTING } else { &PUSHING };
        let floor = shape.ground();
        let middle = stand.transform_point3(Vec3::Z * floor);
        let tried: Vec<(f32, f32)> =
            places.iter().flat_map(|&(along, across, _)| NEARER.map(|near| (along * near, across * near))).collect();
        let best = tried
            .par_iter()
            .enumerate()
            .filter_map(|(i, &(along, across))| {
                let near = NEARER[i % NEARER.len()];
                let liked = places[i / NEARER.len()].2 * (0.75 + 0.25 * near);
                let at = stand.transform_point3(Vec3::new(across * side, -along, floor));
                let h = ground(at).filter(|h| (-1.2..1.8).contains(&(h - middle.y)))?;
                let eyes = EYE.map(|up| Vec3::new(at.x, h + up, at.z));
                let score = |eye: Vec3| {
                    let mut seen = 0.0;
                    let mut of = 0.0;
                    for s in &subjects {
                        for &p in &s.people {
                            of += 1.0;
                            seen += f32::from(u8::from(sees(eye, p))) * if hidden(s, eye, p) { 0.35 } else { 1.0 };
                        }
                        for &p in &s.body {
                            of += 1.0;
                            seen += f32::from(u8::from(sees(eye, p)));
                        }
                        for &p in &s.low {
                            of += 0.4;
                            seen += 0.4 * f32::from(u8::from(sees(eye, p)));
                        }
                    }
                    // How well the people are told apart.
                    let mut apart = 0.0;
                    for s in &subjects {
                        let mut bearings: Vec<f32> =
                            s.people.iter().map(|p| (p.x - eye.x).atan2(p.z - eye.z)).collect();
                        let first = bearings.first().copied().unwrap_or(0.0);
                        // Against the first one's, so none lies across the turn's end.
                        bearings.iter_mut().for_each(|b| *b = (*b - first).sin());
                        bearings.sort_by(f32::total_cmp);
                        let gaps = bearings.windows(2).map(|w| ((w[1] - w[0]) / APART).min(1.0));
                        apart += gaps.sum::<f32>() / (s.people.len().max(2) - 1) as f32 / subjects.len() as f32;
                    }
                    // Room about the eye itself.
                    let free = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::Y]
                        .iter()
                        .all(|&way| blocks.segment(swap(eye), swap(eye + way * 0.45)).is_none())
                        && others.iter().all(|other| Vec2::new(other.x - eye.x, other.z - eye.z).length() > 1.2);
                    liked * (seen / of).powi(2) * mix(1.0 - TOLD_APART, 1.0, apart) * if free { 1.0 } else { 0.4 }
                };
                let lifted = [score(eyes[0]), 0.97 * score(eyes[1])];
                let k = usize::from(lifted[1] > lifted[0]);
                Some((lifted[k], i, eyes[k]))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let front = stand.transform_vector3(Vec3::NEG_Y);
        let eye = best.map_or(middle + front * 6.0 + Vec3::Y * 1.8, |(_, _, eye)| eye);
        let followed: Vec<Subject> = (0..=(END / LOOK) as usize).map(|k| subject(k as f32 * LOOK)).collect();
        let score = best.map_or(0.0, |(score, ..)| score);
        Camera { score, ..Camera::framing(eye, &followed, middle, motion.landed()) }
    }

    /// The lens at `eye` that fits the subjects, following them; one every [`LOOK`] seconds.
    fn framing(eye: Vec3, subjects: &[Subject], middle: Vec3, thud: Option<f32>) -> Camera {
        let centre = |s: &Subject| {
            let points = || s.people.iter().chain(&s.body);
            let (lo, hi) = points().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            let c = 0.5 * (lo + hi);
            Vec3::new(c.x, middle.y + 0.8, c.z)
        };
        let centres: Vec<Vec3> = subjects.iter().map(centre).collect();
        let last = centres.len() - 1;
        let looks: Vec<Vec3> = (0..centres.len())
            .map(|k| {
                let about = (0..=2 * EVENED).map(|i| centres[(k + i).saturating_sub(EVENED).min(last)]);
                about.sum::<Vec3>() / (2 * EVENED + 1) as f32
            })
            .collect();
        // The widest the subjects stand off the middle of the picture, across; and up, over a 16:9 picture's height.
        let mut wide = 0.0f32;
        for (s, &look) in subjects.iter().zip(&looks) {
            let ahead = (look - eye).normalize_or(Vec3::Z);
            let right = Vec3::Y.cross(ahead).normalize_or(Vec3::X);
            let up = ahead.cross(right);
            for p in s.people.iter().chain(&s.body) {
                let to = *p - eye;
                let deep = to.dot(ahead).max(0.5);
                wide = wide.max(to.dot(right).abs() / deep).max((to.dot(up).abs() + 0.45) / deep * 16.0 / 9.0);
            }
        }
        let fov = (2.0 * (wide * MARGIN).atan()).clamp(LENS[0], LENS[1]);
        // A slow step aside and in, as whoever films follows the car.
        let to = looks[last] - eye;
        let aside = Vec2::new(to.z, -to.x).normalize_or(Vec2::X) * 0.3;
        let drift = Vec3::new(aside.x, 0.0, aside.y) + to.normalize_or(Vec3::Z) * 0.25;
        Camera { eye, drift, looks, fov, thud, score: 0.0 }
    }

    /// The lens at `t` of a scene from `from` to `to`.
    pub fn at(&self, t: f32, [from, to]: [f32; 2]) -> Lens {
        let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
        let eye = self.eye + self.drift * x;
        let along = t.max(0.0) / LOOK;
        let key = |k: usize| self.looks[k.min(self.looks.len() - 1)];
        let look = key(along as usize).lerp(key(along as usize + 1), along.fract());
        let ahead = (look - eye).normalize_or(Vec3::Z);
        let right = Vec3::Y.cross(ahead).normalize_or(Vec3::X);
        // Hands are never still; the landing comes through the ground.
        let sway = |a: f32, b: f32, c: f32| (t * a).sin() + 0.6 * (t * b + 1.3).sin() + 0.3 * (t * c + 0.4).sin();
        let since = self.thud.map_or(-1.0, |at| t - at - 0.02);
        let kick = if since > 0.0 { 0.012 * (-since * 6.0).exp() * (since * 38.0).sin() } else { 0.0 };
        let turn = right * 0.0035 * sway(2.1, 4.7, 9.1) + Vec3::Y * (0.003 * sway(1.7, 5.3, 8.3) + kick);
        let forward = (ahead + turn).normalize();
        Lens {
            eye,
            forward,
            up: (Vec3::Y + right * 0.004 * sway(1.3, 3.1, 6.7)).normalize(),
            fov: self.fov,
            near: crate::coords::NEAR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_through_a_box_crosses_it() {
        let (low, high) = (Vec3::splat(-1.0), Vec3::ONE);
        assert!(crosses(Vec3::X * -3.0, Vec3::X * 3.0, low, high));
        assert!(!crosses(Vec3::new(-3.0, 1.5, 0.0), Vec3::new(3.0, 1.5, 0.0), low, high));
        assert!(!crosses(Vec3::X * -3.0, Vec3::X * -2.0, low, high));
    }
}
