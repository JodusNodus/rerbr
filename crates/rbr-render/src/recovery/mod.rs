//! The outside assistance as the player sees it (ours, `notes/renderer.md` "Recovery"): the picture fades out on the
//! call, people put the car back on its wheels, or push it on when it still stands on them, and the player sits in it
//! again before its controls come back.
//!
//! Presentation only. The physics places the car half a second after the call and holds its controls for 4 s
//! (`rbr_standalone::physics::rescue`, NGP's words); the scene plays in that time ([`END`]) and ends with the car drawn
//! where the physics has it. The car
//! shown moves by [`car::Motion`], the people by [`crew::Helper`] on the figures' [`body::Rig`], seen by
//! [`camera::Camera`]. Everything is planned when the car is placed ([`Scene::plan`]) and read after that by the time
//! since the call.

pub mod body;
pub mod camera;
pub mod car;
pub mod crew;

use crate::camera::Lens;
use crate::coords::physics_to_stage;
use crate::stage_probe::StageProbe;
use body::Rig;
use camera::Camera;
use car::{Motion, Shape};
use crew::{Grip, Helper, Post};
use glam::{Mat4, Quat, Vec3};
use rbr_recording::pose::CarPose;

/// The people at a recovery.
pub const CREW: usize = 5;
/// The scene ends in time for the player to see the road before the physics gives the controls back at 4 s, seconds
/// since the call.
pub const END: f32 = 3.6;
/// The picture's fades, seconds since the call: out of the player's view, into the scene, out of it and back.
const OUT: [f32; 2] = [0.05, 0.4];
const IN: [f32; 2] = [0.6, 0.9];
const AWAY: [f32; 2] = [3.3, 3.55];
const BACK: [f32; 2] = [3.63, 3.95];
/// A call the physics did not place the car for by now shows the player's view again.
const GIVEN_UP: f32 = 1.0;
/// The people stay by the road this long, or until the car is this far, metres.
const LINGER: f32 = 14.0;
const GONE: f32 = 70.0;
/// The drawn car goes from the planned place to the physics' own between these times.
const SETTLED: [f32; 2] = [1.4, 2.2];
/// A scene seen this well is not tried on the car's other side ([`Camera::score`]): righting, where the side the car
/// lay on is kept if it can be, and pushing.
const SEEN: [f32; 2] = [0.6, 0.86];
/// The stage's faces within this many metres of the car are looked at.
pub const REACH: f32 = 13.0;

/// The outside assistance called.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Call {
    /// The drive's time then, seconds.
    pub at: f64,
    /// It did not stand on its wheels ([`crate::characters::scripted::Assist::emitted`]'s code 1).
    pub over: bool,
    /// The side it lay on (1 left, -1 right), when on one.
    pub side: Option<f32>,
}

/// The car as the scene draws it over the physics' ([`crate::playback::Playback::stage_car`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Staged {
    pub car: CarPose,
    /// How far each wheel stands up into its arch, metres.
    pub travel: [f32; 4],
    /// How far the wheels have still to turn, rolling ahead, radians.
    pub roll: f32,
}

fn smooth(span: [f32; 2], t: f32) -> f32 {
    let x = ((t - span[0]) / (span[1] - span[0])).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How dark the picture is `t` seconds after a call, 0 to 1; `shown` when its scene is.
fn shade(t: f32, shown: bool) -> f32 {
    let lit = if shown { smooth(IN, t) } else { smooth([GIVEN_UP, GIVEN_UP + 0.35], t) };
    let first = smooth(OUT, t) * (1.0 - lit);
    if shown {
        first.max(smooth(AWAY, t) * (1.0 - smooth(BACK, t)))
    } else {
        first
    }
}

/// The outside assistance from its call until nothing of it is left to see.
pub struct Recovery {
    pub call: Call,
    /// Its scene, planned once the physics has placed the car; `None` with `planned`: it has no place there.
    pub scene: Option<Scene>,
    pub planned: bool,
}

impl Recovery {
    pub fn new(call: Call) -> Recovery {
        Recovery { call, scene: None, planned: false }
    }

    /// The seconds since the call at the drive's `time`.
    pub fn since(&self, time: f64) -> f32 {
        (time - self.call.at) as f32
    }

    /// How dark its cuts make the picture, 0 to 1.
    pub fn shade(&self, time: f64) -> f32 {
        shade(self.since(time), self.scene.is_some())
    }

    /// Whether nothing of it is left to show with the car at `car` (stage axes).
    pub fn over(&self, time: f64, car: Vec3) -> bool {
        let t = self.since(time);
        match &self.scene {
            Some(scene) => t > LINGER || (t > END && car.distance(scene.place()) > GONE),
            None => t > if self.planned { GIVEN_UP + 0.35 } else { END },
        }
    }
}

/// A recovery's scene.
pub struct Scene {
    motion: Motion,
    /// The standing body's frame to the stage.
    stand: Mat4,
    crew: [Option<Helper>; CREW],
    /// Where they stand after it, clear of the car's way and of the chase camera's.
    after: [Option<Helper>; CREW],
    camera: Camera,
}

/// What the plan reads of the stage about the car: its ground, and all that hides things from the camera (z up, both
/// faces).
pub struct About {
    pub ground: StageProbe,
    pub blocks: StageProbe,
    /// Where people stand, stage axes.
    pub people: Vec<Vec3>,
}

impl About {
    /// The ground's height under `at` (stage axes), from a step over its height to a step under it.
    fn height(&self, at: Vec3) -> Option<f32> {
        let from = Vec3::new(at.x, at.z, at.y + 0.9);
        self.ground.segment(from, from - Vec3::Z * 2.2).map(|hit| hit.point.z)
    }

    /// Whether a person can stand at `at`, near the height it has, with nothing solid between it and `car`.
    fn room(&self, at: Vec3, car: Vec3) -> bool {
        let swap = |v: Vec3| Vec3::new(v.x, v.z, v.y);
        self.height(at).is_some_and(|h| {
            let chest = Vec3::new(at.x, h + 1.0, at.z);
            (h - at.y).abs() < 0.4 && self.ground.segment(swap(car + Vec3::Y * 0.4), swap(chest)).is_none()
        })
    }
}

/// The body's frame of `shape` standing on the `about`'s ground at `at`, its back to `back` (both stage axes).
fn standing(shape: &Shape, at: Vec3, back: Vec3, about: &About) -> Option<Mat4> {
    let back = Vec3::new(back.x, 0.0, back.z).try_normalize()?;
    let left = Vec3::Y.cross(back);
    let mut under = [Vec3::ZERO; 4];
    for (place, wheel) in under.iter_mut().zip(shape.wheels) {
        let p = at + left * wheel.x + back * wheel.y;
        *place = Vec3::new(p.x, about.height(p + Vec3::Y * shape.ground())?, p.z);
    }
    let [a, b, c, d] = under;
    let up = (a - d).cross(b - c).try_normalize()?;
    let up = if up.y < 0.0 { -up } else { up };
    if up.y < 0.7 {
        return None;
    }
    let left = up.cross(back).normalize();
    let back = left.cross(up);
    let middle = 0.25 * shape.wheels.iter().sum::<Vec3>();
    let origin = 0.25 * (a + b + c + d) - left * middle.x - back * middle.y - up * shape.ground();
    Some(Mat4::from_cols(left.extend(0.0), back.extend(0.0), up.extend(0.0), origin.extend(1.0)))
}

/// The figure's left for one pushing toward `push` (the body's frame, level).
fn left_of(push: Vec3) -> Vec3 {
    Vec3::new(-push.y, push.x, 0.0)
}

/// Half the width between a helper's hands, metres.
const HANDS: f32 = 0.17;

/// Where the four who right a car lying on its `side` take hold: three along the roof, one at the bonnet.
fn righting(shape: &Shape, side: f32) -> [Option<Post>; CREW - 1] {
    let above = |x: f32, y: f32| shape.touch(Vec3::new(x, y, shape.high.z + 0.5), Vec3::new(x, y, shape.ground()));
    let steps = ((shape.high.y - shape.low.y) / 0.1) as usize;
    let line: Vec<(f32, f32)> = (0..=steps)
        .map(|k| shape.low.y + k as f32 * 0.1)
        .filter_map(|y| above(0.25 * side, y).map(|(p, _)| (y, p.z)))
        .collect();
    let mut heights: Vec<f32> = line.iter().map(|p| p.1).collect();
    heights.sort_by(f32::total_cmp);
    // The roof's height, over an aerial or a scoop.
    let top = heights.get(heights.len() * 9 / 10).copied().unwrap_or(shape.high.z);
    let roof = || line.iter().filter(|p| p.1 > top - 0.12).map(|p| p.0);
    let (front, rear) = (roof().fold(f32::MAX, f32::min), roof().fold(f32::MIN, f32::max));
    if front > rear {
        return [None; CREW - 1];
    }
    let middle = 0.5 * (front + rear);
    let push = Vec3::X * -side;
    let bonnet = (front - 1.1).max(shape.low.y + 0.45);
    // Along the car, how low the hands are on its roof as it lies, how late.
    [(middle, 0.02, 0.0), (middle - 0.6, -0.06, 0.05), (middle + 0.6, 0.07, 0.1), (bonnet, 0.0, 0.07)].map(
        |(y, lower, late)| {
            let across = (-0.14 + lower) * side;
            let hand = |way: f32| above(across, y + left_of(push).y * HANDS * way);
            Some(Post {
                grips: [Some(hand(1.0)?), Some(hand(-1.0)?)],
                push,
                aside: 0.0,
                after: Vec3::new((shape.high.x + 1.05 + 1.5 * late) * side, y * 1.08, 0.0),
                late,
            })
        },
    )
}

/// Where the four who push a car take hold: three abreast at its back, one at its `side`'s pillar.
fn pushing(shape: &Shape, side: f32) -> [Option<Post>; CREW - 1] {
    let push = Vec3::NEG_Y;
    let floor = shape.ground();
    let behind = |x: f32, up: f32| -> Option<Grip> {
        let z = floor + up;
        shape
            .touch(Vec3::new(x, shape.high.y + 1.0, z), Vec3::new(x, 0.0, z))
            .filter(|(p, out)| p.y > 0.4 * shape.high.y && out.y > 0.3)
    };
    let back = |x: f32, late: f32| {
        let (left, right) = (x + HANDS, x - HANDS);
        let up = [1.0, 0.94, 0.88, 0.82, 0.76, 0.7, 0.62];
        let grips = up.iter().find_map(|&up| Some([Some(behind(left, up)?), Some(behind(right, up)?)]))?;
        let y = grips.iter().flatten().map(|g| g.0.y).fold(f32::MIN, f32::max);
        Some(Post { grips, push, aside: 0.0, after: Vec3::new(x * 1.25, y + 1.0, 0.0), late })
    };
    let pillar = || {
        let z = floor + 0.78 * (shape.high.z - floor);
        let grip = shape.touch(Vec3::new(3.0 * side, 0.45, z), Vec3::new(0.0, 0.45, z))?;
        let grips = if side > 0.0 { [None, Some(grip)] } else { [Some(grip), None] };
        let after = Vec3::new((shape.high.x + 0.85) * side, 1.1, 0.0);
        Some(Post { grips, push, aside: 0.4 * side, after, late: 0.05 })
    };
    [back(0.0, 0.0), back(0.52, 0.06), back(-0.52, 0.1), pillar()]
}

impl Scene {
    /// The scene of `call` for the car of `shape`, whose body the physics has just placed at `car` (its frame to the
    /// stage), among what stands `about` it, with the crew's `rigs`. `None` where no car can stand or nobody can
    /// help. A car that went over lies on the side it lay on, unless the scene is seen far better on the other.
    pub fn plan(call: &Call, shape: &Shape, car: &Mat4, rigs: &[Option<Rig>; CREW], about: &About) -> Option<Scene> {
        let stand = standing(shape, car.w_axis.truncate(), car.y_axis.truncate(), about)?;
        let on = |side: f32| Scene::on(call.over, side, shape.clone(), stand, rigs, about);
        let side = call.side.unwrap_or(1.0);
        let first = on(side);
        if first.as_ref().is_some_and(|scene| scene.camera.score > SEEN[usize::from(!call.over)]) {
            return first;
        }
        let other = on(-side);
        let score = |scene: &Option<Scene>| scene.as_ref().map_or(-1.0, |scene| scene.camera.score);
        if score(&other) > score(&first) {
            other
        } else {
            first
        }
    }

    /// The scene with the most of the crew on the car's `side`.
    fn on(
        over: bool,
        side: f32,
        shape: Shape,
        stand: Mat4,
        rigs: &[Option<Rig>; CREW],
        about: &About,
    ) -> Option<Scene> {
        let on = |p: Vec3| stand.transform_point3(p + Vec3::Z * shape.ground());
        let seat = stand.transform_point3(Vec3::Z * 0.2);
        let wide = shape.high.x;
        let places = [1.0, 1.7].into_iter().flat_map(|a| [-1.3, 0.0, 1.3].map(|y| (wide + a, y)));
        let room = places.filter(|&(a, y)| about.room(on(Vec3::new(a * side, y, 0.0)), seat)).count();
        let posts = if over { righting(&shape, side) } else { pushing(&shape, side) };
        let motion = if over {
            Motion::righted(shape, side)
        } else {
            let own = stand.inverse();
            // The road behind it: along the way it came, as far as a car can stand and nothing solid is.
            let place = |d: f32| {
                let behind = stand.transform_point3(Vec3::Y * d);
                let place = standing(&shape, behind, stand.y_axis.truncate(), about)?;
                let swap = |v: Vec3| Vec3::new(v.x, v.z, v.y);
                let bumper = stand.transform_point3(Vec3::new(0.0, d + shape.high.y + 0.3, 0.3));
                let level = place.z_axis.truncate().dot(stand.z_axis.truncate()) > 0.97;
                (level && about.ground.segment(swap(seat), swap(bumper)).is_none()).then(|| own * place)
            };
            let places: Vec<Option<Mat4>> = (0..50).map(|k| place(k as f32 * 0.1)).collect();
            Motion::pushed(shape, |d| places.get((d * 10.0).round() as usize).copied().flatten())
        };
        let shape = motion.shape();
        let ground = |p: Vec3| about.height(p);
        let on = |p: Vec3| stand.transform_point3(p + Vec3::Z * shape.ground());
        let grounded = |p: Vec3| about.height(on(p)).map(|h| Vec3::new(on(p).x, h, on(p).z));
        let mut crew: [Option<Helper>; CREW] = std::array::from_fn(|k| {
            let rig = rigs[k].as_ref()?;
            let post = posts.get(k)?.as_ref()?;
            Some(Helper::holding(rig, post, &motion, &stand, &ground))
        });
        let holders: Vec<&Helper> = crew.iter().flatten().collect();
        if holders.is_empty() {
            return None;
        }
        let mut camera = Camera::find(&motion, &holders, &stand, side, (&about.blocks, &about.people), &ground);
        // Short of room to stand the crew is in the bushes, or worse.
        camera.score *= room as f32 / 6.0;
        // A marshal warns who comes up the road behind, or waves the pushed car on.
        let marshal = if over {
            grounded(Vec3::new(1.7 * side, 8.0, 0.0)).zip(Some(on(Vec3::Y * 40.0)))
        } else {
            grounded(Vec3::new(-2.2 * side, -7.0, 0.0)).zip(Some(seat))
        };
        crew[CREW - 1] =
            rigs[CREW - 1].as_ref().zip(marshal).map(|(rig, (at, toward))| Helper::waving(rig, at, toward));
        let nose = on(Vec3::Y * -2.2);
        let after = std::array::from_fn(|k| {
            let helper = crew[k].as_ref()?;
            let rig = rigs[k].as_ref()?;
            if k == CREW - 1 {
                return Some(helper.clone());
            }
            let here = helper.stands();
            // Beside the car, on the side with room, not behind it.
            let own = stand.inverse().transform_point3(here);
            let beside = Vec3::new((wide + 1.0 + 0.25 * (k % 2) as f32) * side, [0.2, 0.9, 1.6, -0.6][k], 0.0);
            let at = if own.x * side > wide + 0.7 { Some(here) } else { grounded(beside) }?;
            about.room(at, seat).then(|| Helper::cheering(rig, at, nose))
        });
        Some(Scene { motion, stand, crew, after, camera })
    }

    /// Where the car stands, stage axes.
    pub fn place(&self) -> Vec3 {
        self.stand.w_axis.truncate()
    }

    /// When the car lands on its wheels, seconds since the call; `None` for a pushed one.
    pub fn landed(&self) -> Option<f32> {
        self.motion.landed()
    }

    /// How well its camera sees it, 1 at best.
    pub fn score(&self) -> f32 {
        self.camera.score
    }

    /// Whether the crew cheers at `t`: from the landing, or from when the car rolls on by itself.
    pub fn cheers(&self, t: f32) -> bool {
        t > self.motion.landed().unwrap_or(self.motion.let_go() + 0.4)
    }

    /// The wheels the landing car falls on and where they hit the ground, physics axes.
    pub fn falls_on(&self) -> Vec<(usize, Vec3)> {
        let shape = self.motion.shape();
        let stage = physics_to_stage() * self.stand;
        let far = |wheel: &Vec3| self.motion.side().is_some_and(|side| wheel.x * side < 0.0);
        let wheels = shape.wheels.iter().enumerate().filter(|(_, wheel)| far(wheel));
        wheels.map(|(k, w)| (k, stage.transform_point3(Vec3::new(w.x, w.y, shape.ground())))).collect()
    }

    /// The car's body (its frame to the stage) at `t` with the physics' at `actual`, and its wheels.
    fn body(&self, t: f32, actual: &Mat4) -> (Mat4, car::Moment) {
        // Taken over by the physics' own place, once that car stands too.
        let near = (actual.w_axis - self.stand.w_axis).length() < 1.0 && actual.z_axis.y > 0.8;
        let taken = if near { smooth(SETTLED, t) } else { 0.0 };
        let proper = |m: &Mat4| {
            let (_, turn, at) = (physics_to_stage() * *m).to_scale_rotation_translation();
            (turn, at)
        };
        let ((a, p), (b, q)) = (proper(&self.stand), proper(actual));
        let stand = physics_to_stage() * Mat4::from_rotation_translation(a.slerp(b, taken), p.lerp(q, taken));
        let moment = self.motion.at(t);
        (stand * moment.body, moment)
    }

    /// The car to draw at `t` with the physics' at `actual`; `None` once the scene is over.
    pub fn car(&self, t: f32, actual: &Mat4) -> Option<Staged> {
        if t >= END {
            return None;
        }
        let (body, moment) = self.body(t, actual);
        let (_, turn, at) = (physics_to_stage() * body).to_scale_rotation_translation();
        let turn: Quat = turn.normalize();
        let car = CarPose { position: at.to_array(), orientation: turn.to_array(), velocity: [0.0; 3] };
        Some(Staged { car, travel: moment.travel, roll: moment.roll / self.motion.shape().radius })
    }

    /// Helper `k` at `t` with the physics' car at `actual`; `None` when it is not there, or where that car now is.
    pub fn helper(&self, k: usize, t: f32, actual: &Mat4) -> Option<crew::Moment> {
        if t < END {
            let (body, _) = self.body(t, actual);
            return Some(self.crew[k].as_ref()?.at(t, &body));
        }
        let helper = self.after[k].as_ref()?;
        let shape = self.motion.shape();
        let own = actual.inverse().transform_point3(helper.stands());
        let clear = own.x.abs() > shape.high.x + 0.25 || own.y > shape.high.y + 0.25 || own.y < shape.low.y - 0.25;
        clear.then(|| helper.at(t, actual))
    }

    /// The camera at `t`; `None` outside the scene.
    pub fn lens(&self, t: f32) -> Option<Lens> {
        (t < END).then(|| self.camera.at(t, [IN[0], END]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Level ground at height 0, 40 m about the origin.
    fn about() -> About {
        let c = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let floor =
            [[c(-40.0, -40.0), c(40.0, 40.0), c(40.0, -40.0)], [c(-40.0, -40.0), c(-40.0, 40.0), c(40.0, 40.0)]];
        let probe = || StageProbe::from_triangles(&floor);
        About { ground: probe(), blocks: probe(), people: Vec::new() }
    }

    fn scene(over: bool, side: Option<f32>) -> (Scene, Mat4) {
        let rigs = std::array::from_fn(|_| Some(body::tests::figure()));
        // Facing north-east, dropped a little over the ground by the physics.
        let pose = Mat4::from_rotation_translation(Quat::from_rotation_z(-0.8), Vec3::new(3.0, -4.0, 0.6));
        let car = physics_to_stage() * pose;
        let call = Call { at: 0.0, over, side };
        (Scene::plan(&call, &car::tests::car(), &car, &rigs, &about()).expect("a scene"), car)
    }

    #[test]
    fn a_righted_car_ends_where_the_physics_has_it() {
        for side in [1.0, -1.0] {
            let (scene, car) = scene(true, Some(side));
            let mut settled = car;
            settled.w_axis.y = 0.5;
            let up = |t: f32| {
                let pose = scene.car(t, &settled).unwrap().car;
                Quat::from_array(pose.orientation) * Vec3::Z
            };
            assert!(up(0.6).z < 0.35 && up(3.5).z > 0.999, "{} {}", up(0.6), up(3.5));
            let last = Vec3::from(scene.car(3.55, &settled).unwrap().car.position);
            assert!(last.distance(Vec3::new(3.0, -4.0, 0.5)) < 0.01, "{last}");
            assert!(scene.car(END, &settled).is_none() && scene.lens(END).is_none());
            assert_eq!((0..CREW).filter(|&k| scene.helper(k, 1.0, &settled).is_some()).count(), CREW);
        }
    }

    /// The way from the car to the camera, and how far, halfway through the scene.
    fn seen_from(scene: &Scene) -> Vec3 {
        let lens = scene.lens(2.0).expect("a camera");
        assert!(lens.forward.dot((scene.place() - lens.eye).normalize()) > 0.8, "it looks at the car");
        lens.eye - scene.place()
    }

    #[test]
    fn the_camera_keeps_clear_of_walls_and_people() {
        let (open, car) = scene(true, Some(1.0));
        let free = seen_from(&open);
        let call = Call { at: 0.0, over: true, side: Some(1.0) };
        let rigs = std::array::from_fn(|_| Some(body::tests::figure()));
        let plan = |about: &About| Scene::plan(&call, &car::tests::car(), &car, &rigs, about).expect("a scene");
        // Someone where it stood.
        let mut crowded = about();
        let eye = open.place() + free;
        crowded.people.push(Vec3::new(eye.x, 0.0, eye.z));
        assert!((seen_from(&plan(&crowded)) - free).length() > 1.0);
        // A wall between it and the car.
        let (middle, across) = (open.place() + 0.8 * free, free.cross(Vec3::Y).normalize() * 1.5);
        let corner = |way: f32, up: f32| {
            let p = middle + across * way;
            Vec3::new(p.x, p.z, up)
        };
        let (a, b, c) = (corner(-1.0, 0.0), corner(1.0, 0.0), corner(0.0, 6.0));
        let ground = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let floor = [ground(-40.0, -40.0), ground(40.0, 40.0), ground(40.0, -40.0)];
        let walled = About { blocks: StageProbe::from_triangles(&[floor, [a, b, c], [a, c, b]]), ..about() };
        assert!((seen_from(&plan(&walled)) - free).length() > 1.0);
    }

    #[test]
    fn a_standing_car_is_pushed_up_the_road() {
        let (scene, mut car) = scene(false, None);
        car.w_axis.y = 0.5;
        let at = |t: f32| Vec3::from(scene.car(t, &car).unwrap().car.position);
        let last = Vec3::new(3.0, -4.0, 0.5);
        assert!((1.0..3.5).contains(&at(0.6).distance(last)), "{}", at(0.6));
        assert!(at(3.0).distance(last) < 0.01, "{}", at(3.0));
        // The people stay until the car drives into where they stand.
        let stands = scene.helper(3, END + 1.0, &car).expect("by the road").placement.w_axis;
        let mut over = car;
        over.w_axis = stands;
        assert!(scene.helper(3, END + 1.0, &over).is_none());
    }

    #[test]
    fn the_picture_is_dark_only_over_the_cuts() {
        for placed in [true, false] {
            assert_eq!(shade(0.0, placed), 0.0);
            assert!(shade(0.5, placed) > 0.99, "the car is placed in the dark");
        }
        assert!(shade(1.0, true) == 0.0 && shade(3.2, true) == 0.0 && shade(END, true) > 0.99);
        assert!(shade(4.0, true) == 0.0 && shade(1.4, false) == 0.0);
    }

    #[test]
    fn the_crew_stays_until_the_car_is_gone() {
        let (scene, car) = scene(true, Some(1.0));
        let at = car.w_axis.truncate();
        let mut recovery = Recovery::new(Call { at: 10.0, over: true, side: Some(1.0) });
        assert!(!recovery.over(11.0, at) && recovery.over(14.0, at), "not planned by its end");
        recovery.planned = true;
        assert!(recovery.over(11.5, at), "no place for it");
        recovery.scene = Some(scene);
        assert!(!recovery.over(15.0, at) && recovery.over(15.0, at + Vec3::X * 80.0) && recovery.over(30.0, at));
    }
}
