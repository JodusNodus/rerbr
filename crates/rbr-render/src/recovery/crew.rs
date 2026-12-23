//! The people who put the car back (ours): who holds it where, how each leans into it, steps after it, lets go, backs
//! off, turns and runs off the road, and cheers from there. Everyone has a [`Manner`], so no two do it alike. Planned
//! whole when the scene starts ([`Helper::holding`], [`Helper::waving`]), so a moment of it ([`Helper::at`]) is read,
//! not stepped. Stage axes (y up), seconds since the call.

use super::body::{Foot, Hold, Rig, Stance};
use super::car::Motion;
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// The plan's keys, a second, and its end: everybody stands by the road by then.
const RATE: f32 = 30.0;
const PLAN: f32 = 7.5;
/// The hip height of the figure the lengths here are for, metres (the others' scale with theirs).
const HIP: f32 = 0.895;
/// The feet stand this far to each side of the middle; a step's time and lift.
const STANCE: f32 = 0.12;
const STEP: f32 = 0.3;
const LIFT: f32 = 0.07;
/// A braced foot's ball ahead of the hips and the other's behind them, and both's standing, metres.
const BRACED: [f32; 2] = [0.24, -0.42];
const STANDING: [f32; 2] = [0.16, 0.08];
/// A hold higher than this is let go, metres.
const HIGHEST: f32 = 1.62;
/// Walking ahead faster than this, m/s, the feet pass each other; slower they shuffle.
const WALKING: f32 = 0.35;
/// The ground a turn of the walk and of the run clip covers, metres (measured on their planted feet).
const STRIDES: [f32; 2] = [1.35, 2.5];
/// Between these paces ahead, m/s, the planned steps give way to the walk clip, and that to the run.
const WALKS: [f32; 2] = [0.6, 1.4];
const RUNS: [f32; 2] = [1.5, 2.6];
/// The hips keep this far from the falling car, up to the hips' height, metres; a hold that takes them nearer by more
/// than that is let go.
const KEEPS_OFF: f32 = 0.34;
const STRETCH: f32 = 0.15;
/// How fast somebody jumps back from it, m/s.
const JUMPS: f32 = 3.2;
/// People on their way keep this far from each other, metres, by going aside at up to this pace, m/s.
const ELBOWS: f32 = 1.1;
const ASIDE: f32 = 2.6;
/// How fast somebody gathers and loses speed, m/s2.
const GATHERS: f32 = 6.5;
const SLOWS: f32 = 3.6;
/// The last of a run up to the car, seconds, and its pace against the car, m/s.
const PULLS_UP: f32 = 0.35;
const COMES: f32 = 3.0;

/// A draw for `n` of `seed`, -1 to 1 (SplitMix64).
pub fn vary(seed: u32, n: u32) -> f32 {
    let mut z = (u64::from(seed) << 32 | u64::from(n)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// How one of the crew goes about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Manner {
    /// How long behind the heave it pushes and lets go, seconds, and how hard, 1 the most.
    pub lag: f32,
    pub strength: f32,
    /// How far its hips are turned to its left from the way it pushes, a shoulder first, radians.
    pub turn: f32,
    /// How much lower its hips are, metres, and how long it stands, against [`BRACED`].
    pub low: f32,
    pub long: f32,
    /// It runs up from the roadside and has its hands on the car then, seconds since the call.
    pub joins: Option<f32>,
    /// It turns to run this long after the car needs nobody, having backed off this fast, m/s.
    pub goes: f32,
    pub backs: f32,
    /// How fast it runs, m/s.
    pub pace: f32,
    /// An arm up as it runs, waving the driver on; a look back over its shoulder.
    pub waves: bool,
    pub glances: bool,
    /// How long it stands by the road before it cheers, seconds.
    pub pause: f32,
    /// What its small differences are drawn by.
    pub seed: u32,
}

/// The four at the car: one low and hard at it, one with a shoulder in, one who comes running for the last heave, one
/// careful.
const MANNERS: [Manner; 4] = [
    Manner {
        lag: 0.0,
        strength: 1.0,
        turn: 0.12,
        low: 0.07,
        long: 1.2,
        joins: None,
        goes: 0.2,
        backs: 0.7,
        pace: 3.0,
        waves: false,
        glances: true,
        pause: 0.2,
        seed: 0,
    },
    Manner {
        lag: 0.05,
        strength: 0.9,
        turn: 0.75,
        low: 0.02,
        long: 0.9,
        joins: None,
        goes: 0.02,
        backs: 1.0,
        pace: 3.6,
        waves: false,
        glances: false,
        pause: 0.5,
        seed: 0,
    },
    Manner {
        lag: 0.03,
        strength: 0.95,
        turn: -0.2,
        low: 0.0,
        long: 1.05,
        joins: Some(1.38),
        goes: 0.36,
        backs: 0.55,
        pace: 3.3,
        waves: true,
        glances: false,
        pause: 0.0,
        seed: 0,
    },
    Manner {
        lag: 0.13,
        strength: 0.5,
        turn: -0.5,
        low: -0.03,
        long: 0.65,
        joins: None,
        goes: 0.08,
        backs: 1.25,
        pace: 2.6,
        waves: false,
        glances: true,
        pause: 0.9,
        seed: 0,
    },
];

impl Manner {
    /// Manner `n` of a recovery drawn by `seed`: one of the four, a little of its own.
    pub fn of(seed: u32, n: usize) -> Manner {
        let own = seed.wrapping_mul(31).wrapping_add(n as u32);
        let by = |k: u32, share: f32| 1.0 + share * vary(own, k);
        let manner = MANNERS[n % MANNERS.len()];
        Manner {
            lag: manner.lag * by(0, 0.4),
            strength: manner.strength * by(1, 0.1),
            turn: manner.turn * by(2, 0.3) * vary(own, 3).signum(),
            low: manner.low + 0.02 * vary(own, 4),
            long: manner.long * by(5, 0.1),
            joins: manner.joins.map(|at| at + 0.06 * vary(own, 6)),
            goes: manner.goes + 0.07 * vary(own, 7),
            backs: manner.backs * by(8, 0.2),
            pace: manner.pace * by(9, 0.08),
            pause: manner.pause * by(10, 0.4),
            seed: own,
            ..manner
        }
    }

    /// Something of its own that comes and goes with time, -1 to 1.
    fn sway(&self, n: u32, t: f32) -> f32 {
        let wave =
            |k: u32, pace: f32| (t * pace * (1.0 + 0.2 * vary(self.seed, k)) + PI * vary(self.seed, k + 1)).sin();
        0.5 * wave(n * 10 + 100, 1.7) + 0.3 * wave(n * 10 + 102, 3.9) + 0.2 * wave(n * 10 + 104, 7.3)
    }
}

/// A hand's place on the car: the point and the way out of it, in the body's frame.
pub type Grip = (Vec3, Vec3);

/// Where a helper takes hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Post {
    /// The hands' places, left first.
    pub grips: [Option<Grip>; 2],
    /// The way they push, in the standing body's frame.
    pub push: Vec3,
    /// How far the body stands aside of the hands, to its left, metres.
    pub aside: f32,
}

/// What the crew's plan reads of the place.
pub struct Place<'a> {
    /// The ground's height under a point near its height; `None` off it.
    pub ground: &'a dyn Fn(Vec3) -> Option<f32>,
    /// Whether someone can run straight between two places on the ground.
    pub open: &'a dyn Fn(Vec3, Vec3) -> bool,
    /// Where someone gets out of the car's way to from a place; `None` when it is best off there.
    pub aside: &'a mut dyn FnMut(Vec3) -> Option<Vec3>,
    /// Which way, and how hard (0 to 1), the others press someone at a place then to keep clear of them.
    pub press: &'a dyn Fn(f32, Vec3) -> Vec3,
    /// What they watch from there.
    pub face: Vec3,
}

/// How the `crew` planned before someone at `at` at `t` presses them ([`Place::press`]).
pub fn press(crew: &[Option<Helper>], t: f32, at: Vec3) -> Vec3 {
    let from = |helper: &Helper| {
        let way = flat(at) - flat(helper.key(t).pelvis);
        way.normalize_or(Vec3::X) * (1.0 - way.length() / ELBOWS).max(0.0)
    };
    crew.iter().flatten().map(from).sum::<Vec3>().clamp_length_max(1.0)
}

/// The body's course at a key.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    pelvis: Vec3,
    /// The ground's height under it; before [`Helper::finish`] a height near it, and `pelvis` is over that.
    ground: f32,
    /// Its turn about y; past a whole turn it counts on.
    yaw: f32,
    lean: f32,
    twist: f32,
    /// 1 braced against the car, 0 standing.
    braced: f32,
    /// The hands on the car.
    hold: f32,
    /// How much of it is the walk and run clips', how much of that the run's, and how many turns of them are through.
    gait: f32,
    run: f32,
    turns: f32,
}

/// A foot on the ground from `to`, on its way there from `from`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    from: f32,
    to: f32,
    at: Vec3,
    yaw: f32,
}

/// One of the crew.
#[derive(Debug, Clone)]
pub struct Helper {
    keys: Vec<Key>,
    steps: [Vec<Step>; 2],
    grips: [Option<Grip>; 2],
    manner: Manner,
    /// When it turns to run, when it stands by the road, and when its reaction clip starts there.
    goes: f32,
    there: f32,
    cheer: f32,
    /// Whom it waves at until it goes, stage axes; `None`: it watches the car.
    toward: Option<Vec3>,
}

/// A helper at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// The figure's frame (it faces -z) to the stage.
    pub placement: Mat4,
    pub stance: Stance,
    /// How much of its reaction clip shows standing, 0 to 1, and since when.
    pub cheer: f32,
    pub since: f32,
    pub gait: Gait,
}

/// The part of a helper that walks or runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gait {
    /// How much of the pose it is, how much of it the run's (the rest the walk's), and how far through the clip.
    pub weight: f32,
    pub run: f32,
    pub turn: f32,
    /// How much its arm waves by the reaction clip, and its head turns to what the stance looks at.
    pub waves: f32,
    pub glance: f32,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn between([from, to]: [f32; 2], x: f32) -> f32 {
    smooth((x - from) / (to - from))
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// The turn about y of a figure facing `ahead`.
fn yaw(ahead: Vec3) -> f32 {
    (-ahead.x).atan2(-ahead.z)
}

/// The way a figure turned by `yaw` faces.
fn facing(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

/// The shorter turn from `from` to `to`.
fn turn_to(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// The figure's left, facing `ahead` (stage axes are left-handed).
fn left(ahead: Vec3) -> Vec3 {
    ahead.cross(Vec3::Y)
}

impl Helper {
    /// Helper with body `rig` at `post` of the car moving by `motion` to stand at `stand` (the body's frame to the
    /// stage), in its `manner`, at a `place`.
    pub fn holding(
        rig: &Rig,
        post: &Post,
        manner: &Manner,
        motion: &Motion,
        stand: &Mat4,
        place: &mut Place,
    ) -> Helper {
        let scale = rig.hip() / HIP;
        let ahead = flat(stand.transform_vector3(post.push)).normalize_or(Vec3::Z);
        let hands = |t: f32| {
            let car = *stand * motion.at(t).body;
            let held: Vec<Vec3> = post.grips.iter().flatten().map(|g| car.transform_point3(g.0)).collect();
            held.iter().sum::<Vec3>() / held.len().max(1) as f32
        };
        // The ground where it stands: the car's own is higher or lower on a slope.
        let floor = {
            let under = stand.transform_point3(Vec3::Z * motion.shape().ground()).y;
            (place.ground)(flat(hands(0.0)) - ahead * 0.5 + Vec3::Y * under).unwrap_or(under)
        };
        let effort = |t: f32| manner.strength * motion.effort(t - manner.lag);
        // Its hips leaning into its hands at `t`: the lower the hands, the deeper the lean.
        let braced = |t: f32| {
            let (hands, effort) = (hands(t), effort(t));
            let height = ((hands.y - floor) / scale - 0.8) / 0.8;
            let lean = mix(0.85, 0.2, height.clamp(0.0, 1.0)) + 0.14 * effort - 0.05 + 0.03 * manner.sway(0, t);
            let lean = lean.max(0.12);
            let up = mix(0.74, 0.9, smooth(height * 1.4)) * scale - 0.04 * effort - manner.low;
            let shoulder = up + lean.cos() * rig.trunk();
            let reach = rig.arm() * mix(0.68, 0.94, effort);
            let drop = hands.y - floor - shoulder;
            let out = (reach * reach - drop * drop).max(0.01).sqrt();
            // A shoulder first, it stands closer.
            let back = (out + 0.09) * (1.0 - 0.3 * manner.turn.abs()) + lean.sin() * rig.trunk();
            let aside = post.aside + 0.02 * manner.sway(1, t);
            (flat(hands) - ahead * back + left(ahead) * aside, up, lean)
        };
        let on_ground = |at: Vec3| flat(at) + Vec3::Y * floor;
        // How far too near the falling car someone at `at` is at `t`.
        let along =
            post.grips.iter().flatten().map(|g| g.0.y).sum::<f32>() / post.grips.iter().flatten().count() as f32;
        let slice = motion.side().map(|side| (side, motion.shape().slice(along, 0.45)));
        let own = stand.inverse();
        let inside = |t: f32, at: Vec3| {
            let out = slice.as_ref().and_then(|(side, slice)| {
                Some(motion.stands_out(slice, t, 0.95 * scale)? - own.transform_point3(on_ground(at)).x * side)
            });
            out.map_or(0.0, |out| (out + KEEPS_OFF).max(0.0))
        };
        let let_go = (0..(PLAN * RATE) as usize)
            .map(|k| k as f32 / RATE)
            .find(|&t| {
                t >= motion.let_go() + 0.8 * manner.lag
                    || hands(t).y - floor > HIGHEST * scale
                    || (t > 1.0 && inside(t, braced(t).0) > STRETCH)
            })
            .unwrap_or(PLAN);

        // Coming to the car: from behind where it pushes, by the way that is open.
        let way = manner.joins.filter(|&joins| joins < let_go - 0.2).and_then(|joins| {
            let end = braced(joins).0;
            let far = COMES * (joins - 0.3);
            let bent = vary(manner.seed, 20) * 0.5;
            // From the end of the car it is nearer to, where there is no room behind it.
            let back = flat(stand.transform_vector3(Vec3::Y));
            let near = post.grips.iter().flatten().map(|g| g.0.y).sum::<f32>();
            let ended = |a: f32| (Quat::from_rotation_y(a) * -ahead).dot(back) * near >= 0.0;
            let a = if ended(1.0) { 1.0 } else { -1.0 };
            let ways = [bent, 0.9 * a, -0.9 * a, 1.35 * a, -1.35 * a];
            let mut ways = ways.into_iter().map(|a| Quat::from_rotation_y(a) * -ahead);
            ways.find(|&way| (place.open)(on_ground(end), on_ground(end + way * far)))
        });
        let joins = way.and(manner.joins);
        // How far it still is from the car at `t`.
        let to_come = |t: f32| {
            let left = (joins.unwrap_or(-1.0) - t).max(0.0);
            COMES * if left < PULLS_UP { left * left / (2.0 * PULLS_UP) } else { left - 0.5 * PULLS_UP }
        };
        let grabs = joins.map_or(0.45 + 2.0 * manner.lag, |joins| joins + 0.04);
        let pushes = yaw(ahead) - manner.turn;

        let mut keys: Vec<Key> = (0..=(let_go * RATE) as usize)
            .map(|k| {
                let t = k as f32 / RATE;
                let (at, up, lean) = braced(t);
                let at = at - ahead * inside(t, at);
                let away = to_come(t);
                let near = 1.0 - smooth(away / 0.5);
                // Facing the way it runs until it pulls up.
                let turned = way.map_or(0.0, |way| turn_to(pushes, yaw(-way)) * (1.0 - near));
                Key {
                    pelvis: at + way.unwrap_or(Vec3::ZERO) * away + Vec3::Y * mix(rig.hip() * 0.97, up, near),
                    ground: floor,
                    yaw: pushes + turned,
                    lean: mix(0.12, lean, near),
                    // The trunk turned back to the hands.
                    twist: near * (0.55 * manner.turn + 0.07 * manner.sway(2, t)),
                    braced: near,
                    hold: smooth((t - grabs + 0.25) / 0.25),
                    gait: 0.0,
                    run: 0.0,
                    turns: 0.0,
                }
            })
            .collect();
        let goes = motion.freed().max(let_go) + manner.goes.max(0.02);
        let backs = if motion.side().is_some() { -ahead * manner.backs } else { Vec3::ZERO };
        let clear = |t: f32, at: Vec3| -ahead * if t < goes + 0.3 { inside(t, at) } else { 0.0 };
        let there = Helper::leave(rig, &mut keys, floor, (goes, backs, &clear), manner, place);
        let cheer = there + manner.pause;
        Helper::finish(rig, keys, post.grips, *manner, [goes, there, cheer], None, place)
    }

    /// A marshal standing at `at` (stage axes, on the ground), waving at who comes from `toward`, until it runs off the
    /// road itself at `goes`.
    pub fn waving(rig: &Rig, at: Vec3, toward: Vec3, goes: f32, manner: &Manner, place: &mut Place) -> Helper {
        let key = Key {
            pelvis: at + Vec3::Y * rig.hip() * 0.985,
            ground: at.y,
            yaw: yaw(flat(toward - at).normalize_or(Vec3::Z)),
            lean: 0.04,
            twist: 0.0,
            braced: 0.0,
            hold: 0.0,
            gait: 0.0,
            run: 0.0,
            turns: 0.0,
        };
        let mut keys = vec![key; (goes * RATE) as usize + 1];
        let manner = Manner { waves: true, ..*manner };
        let there = Helper::leave(rig, &mut keys, at.y, (goes, Vec3::ZERO, &|_, _| Vec3::ZERO), &manner, place);
        Helper::finish(rig, keys, [None; 2], manner, [goes, there, -1.0], Some(toward), place)
    }

    /// Carries `keys` on from the last, on ground near the height `floor`: backing off at `backs` (m/s) with its eyes
    /// on the car, `clear` of it (the way out from a place at a time), at `goes` turning to run to its place aside, and
    /// standing there turned to the car. When it got there.
    fn leave(
        rig: &Rig,
        keys: &mut Vec<Key>,
        floor: f32,
        (goes, backs, clear): (f32, Vec3, &dyn Fn(f32, Vec3) -> Vec3),
        manner: &Manner,
        place: &mut Place,
    ) -> f32 {
        const PARTS: usize = 4;
        const DT: f32 = 1.0 / (RATE * PARTS as f32);
        let from = keys[keys.len() - 1];
        let before = keys[keys.len().saturating_sub(4)];
        let start = (keys.len() - 1) as f32 / RATE;
        let mut at = flat(from.pelvis);
        let up = from.pelvis.y;
        let mut speed = (at - flat(before.pelvis)) * RATE / 3.0;
        let (mut turned, mut turning) = (from.yaw, 0.0f32);
        let mut goal: Option<Option<Vec3>> = None;
        let mut there = None;
        // It runs in a bow, and turns as briskly as it likes.
        let bow = 0.35 * vary(manner.seed, 30);
        let brisk = 9.0 + 2.0 * vary(manner.seed, 31);
        while keys.len() <= (PLAN * RATE) as usize {
            let t = keys.len() as f32 / RATE;
            let pressed = if there.is_none() { (place.press)(t, at) * ASIDE } else { Vec3::ZERO };
            for _ in 0..PARTS {
                if t >= goes && goal.is_none() {
                    goal = Some((place.aside)(at + Vec3::Y * floor));
                }
                let watches = yaw(flat(place.face - at).normalize_or(Vec3::Z)) + 0.25 * vary(manner.seed, 32);
                let (wanted, looks) = match goal {
                    None => (backs, from.yaw),
                    Some(Some(to)) if there.is_none() => {
                        let way = flat(to) - at;
                        let far = way.length();
                        if far < 0.12 {
                            there = Some(t);
                        }
                        let bent = Quat::from_rotation_y(bow * smooth(far / 3.0)) * way.normalize_or(Vec3::Z);
                        // As fast as it is turned that way, and slower for the stop.
                        let with = smooth(0.5 + 0.6 * facing(turned).dot(bent));
                        let pace = manner.pace * mix(0.2, 1.0, with) * (1.0 + 0.06 * manner.sway(3, t));
                        (bent * pace.min((2.0 * SLOWS * far).sqrt()), if far > 0.4 { yaw(bent) } else { watches })
                    }
                    Some(_) => {
                        there.get_or_insert(t);
                        (Vec3::ZERO, watches)
                    }
                };
                speed += (wanted + pressed - speed).clamp_length_max(GATHERS * DT);
                at += speed * DT;
                turning += (brisk * brisk * turn_to(turned, looks) - 2.0 * brisk * turning) * DT;
                turned += turning * DT;
            }
            at += clear(t, at).clamp_length_max(JUMPS / RATE);
            let since = t - start;
            keys.push(Key {
                pelvis: at + Vec3::Y * mix(up, rig.hip() * 0.985, smooth(since / 0.6)),
                ground: floor,
                yaw: turned,
                lean: mix(from.lean, 0.04, smooth(since / 0.5)),
                twist: from.twist * (1.0 - smooth(since / 0.4)) + 0.06 * manner.sway(2, t) * smooth(since / 0.4),
                braced: from.braced * (1.0 - smooth(since / 0.45)),
                hold: from.hold * (1.0 - smooth(since / 0.24)),
                gait: 0.0,
                run: 0.0,
                turns: 0.0,
            });
        }
        there.unwrap_or(PLAN)
    }

    /// The helper of `keys`: the ground under them, the part of them that walks and runs, and the steps of the rest.
    fn finish(
        rig: &Rig,
        mut keys: Vec<Key>,
        grips: [Option<Grip>; 2],
        manner: Manner,
        [goes, there, cheer]: [f32; 3],
        toward: Option<Vec3>,
        place: &Place,
    ) -> Helper {
        // Found every few keys, straight between.
        let every = 6;
        let mut last = keys[0].ground;
        let mut found: Vec<f32> = Vec::with_capacity(keys.len() / every + 2);
        for key in keys.iter().step_by(every) {
            last = (place.ground)(flat(key.pelvis) + Vec3::Y * last).unwrap_or(last);
            found.push(last);
        }
        for (k, key) in keys.iter_mut().enumerate() {
            let (i, f) = (k / every, (k % every) as f32 / every as f32);
            key.ground = mix(found[i], found[(i + 1).min(found.len() - 1)], f);
            key.pelvis.y += key.ground;
        }
        let strides = STRIDES.map(|long| long * rig.hip() / HIP);
        let mut turns = 0.5 + 0.5 * vary(manner.seed, 40);
        for k in 0..keys.len() {
            let (a, b) = (keys[k.saturating_sub(2)], keys[(k + 2).min(keys.len() - 1)]);
            let across = (k + 2).min(keys.len() - 1) - k.saturating_sub(2);
            let speed = (flat(b.pelvis) - flat(a.pelvis)) * RATE / across.max(1) as f32;
            let key = &mut keys[k];
            let ahead = speed.dot(facing(key.yaw)).max(0.0);
            key.gait = between(WALKS, ahead) * (1.0 - key.braced);
            key.run = between(RUNS, ahead);
            turns += ahead / mix(strides[0], strides[1], key.run) / RATE;
            key.turns = turns;
        }
        let mut helper = Helper { keys, steps: [Vec::new(), Vec::new()], grips, manner, goes, there, cheer, toward };
        helper.walk(place.ground);
        helper
    }

    fn key(&self, t: f32) -> Key {
        let last = self.keys.len() - 1;
        let at = t.max(0.0) * RATE;
        let (a, b, f) = (self.keys[(at as usize).min(last)], self.keys[(at as usize + 1).min(last)], at.fract());
        Key {
            pelvis: a.pelvis.lerp(b.pelvis, f),
            ground: mix(a.ground, b.ground, f),
            yaw: mix(a.yaw, b.yaw, f),
            lean: mix(a.lean, b.lean, f),
            twist: mix(a.twist, b.twist, f),
            braced: mix(a.braced, b.braced, f),
            hold: mix(a.hold, b.hold, f),
            gait: mix(a.gait, b.gait, f),
            run: mix(a.run, b.run, f),
            turns: mix(a.turns, b.turns, f),
        }
    }

    /// Plans the steps the feet take to stay under the hips: on the ground until left behind, one at a time.
    fn walk(&mut self, ground: &dyn Fn(Vec3) -> Option<f32>) {
        let (long, wide) = (self.manner.long, STANCE * (1.0 + 0.35 * vary(self.manner.seed, 50)));
        // Which foot is the one ahead.
        let mut lead = usize::from(vary(self.manner.seed, 51) > 0.0);
        let standing = |helper: &Helper, k: usize, lead: usize, t: f32| {
            let key = helper.key(t);
            let ahead = facing(key.yaw);
            let i = usize::from(k != lead);
            let side = left(ahead) * wide * [1.0, -1.0][k];
            flat(key.pelvis) + ahead * mix(STANDING[i], BRACED[i] * long, key.braced) + side
        };
        let put = |helper: &Helper, at: Vec3, from: f32, to: f32| {
            let near = helper.key(to).ground;
            let up = ground(at + Vec3::Y * near).filter(|h| (h - near).abs() < 0.4).unwrap_or(near);
            Step { from, to, at: at + Vec3::Y * up, yaw: helper.key(to).yaw }
        };
        for k in 0..2 {
            let first = put(self, standing(self, k, lead, 0.0), -1.0, 0.0);
            self.steps[k].push(Step { to: -1.0, ..first });
        }
        for tick in 0..(PLAN * 60.0) as usize {
            let t = tick as f32 / 60.0;
            if self.steps.iter().any(|steps| steps.last().is_some_and(|s| t < s.to)) {
                continue;
            }
            let key = self.key(t);
            let (hips, ahead) = (flat(key.pelvis), facing(key.yaw));
            let moving = (flat(self.key(t + 0.15).pelvis) - hips) / 0.15;
            let speed = moving.dot(ahead);
            let walking = speed > WALKING;
            // It walks the way it goes, however it is turned.
            let way = moving.normalize_or(ahead);
            // The faster the body goes or turns, the quicker the feet.
            let turning = turn_to(key.yaw, self.key(t + 0.15).yaw).abs() / 0.15;
            let long = STEP * mix(1.0, 0.6, smooth(moving.length() / 1.8 + turning / 6.0));
            let behind = |k: usize| {
                let foot = self.steps[k].last().expect("planted");
                let ball = flat(foot.at);
                if walking {
                    -0.3 - (ball - hips).dot(way)
                } else {
                    let twisted = 0.2 * turn_to(foot.yaw, self.key(t + 0.5 * long).yaw).abs();
                    ball.distance(standing(self, k, lead, t + 0.5 * long)) + twisted - 0.13
                }
            };
            let k = usize::from(behind(1) > behind(0));
            if behind(k) <= 0.0 {
                continue;
            }
            let to = t + long;
            let at = if walking {
                lead = k;
                let key = self.key(to);
                let ahead = facing(key.yaw);
                flat(key.pelvis) + way * (0.2 + 0.14 * moving.length()) + left(ahead) * wide * [1.0, -1.0][k]
            } else {
                // Under the hips halfway through its stand, while the other foot steps.
                standing(self, k, lead, to + 0.7 * long)
            };
            let step = put(self, at, t, to);
            self.steps[k].push(step);
        }
    }

    /// Foot `k` at `t`: where its ball is, its turn and how far its heel is up, stage axes.
    fn foot(&self, k: usize, t: f32, key: &Key) -> (Vec3, f32, f32) {
        let steps = &self.steps[k];
        let i = steps.partition_point(|s| s.from <= t).max(1) - 1;
        let step = steps[i];
        let (hips, ahead) = (flat(key.pelvis), facing(key.yaw));
        let trailing = |at: Vec3| (((hips - at).dot(ahead) - 0.1) * 1.3).clamp(0.0, 0.8);
        if t >= step.to || i == 0 {
            return (step.at, step.yaw, trailing(step.at));
        }
        let from = steps[i - 1];
        let x = (t - step.from) / (step.to - step.from);
        let lifted = (PI * x).sin();
        let at = from.at.lerp(step.at, smooth(x)) + Vec3::Y * LIFT * lifted;
        (at, mix(from.yaw, step.yaw, smooth(x)), trailing(from.at) * (1.0 - x) + 0.3 * lifted)
    }

    /// The point between its eyes and its chest (the camera's subject).
    pub fn chest(&self, t: f32) -> Vec3 {
        let key = self.key(t);
        key.pelvis + (Vec3::Y * key.lean.cos() + facing(key.yaw) * key.lean.sin()) * 0.5
    }

    /// The point between its knees.
    pub fn knees(&self, t: f32) -> Vec3 {
        let key = self.key(t);
        Vec3::new(key.pelvis.x, 0.5 * (key.pelvis.y + key.ground), key.pelvis.z)
    }

    /// Where it is at `t`, on the ground.
    pub fn stands(&self, t: f32) -> Vec3 {
        let key = self.key(t);
        flat(key.pelvis) + Vec3::Y * key.ground
    }

    /// The helper at `t` with the car's body at `car` (its frame to the stage).
    pub fn at(&self, t: f32, car: &Mat4) -> Moment {
        let (key, manner) = (self.key(t), &self.manner);
        let placement = Mat4::from_translation(flat(key.pelvis) + Vec3::Y * key.ground)
            * Mat4::from_quat(Quat::from_rotation_y(key.yaw));
        let own = placement.inverse();
        let feet = [0, 1].map(|k| {
            let (ball, turn, heel) = self.foot(k, t, &key);
            Foot { ball: own.transform_point3(ball), yaw: turn_to(key.yaw, turn) + [-0.12, 0.12][k], heel }
        });
        // One hand comes on and off before the other.
        let first = usize::from(vary(manner.seed, 60) > 0.0);
        let hands = [0, 1].map(|k| {
            let (at, out) = self.grips[k]?;
            let hold = Hold {
                at: own.transform_point3(car.transform_point3(at)),
                out: own.transform_vector3(car.transform_vector3(out)),
                fingers: Vec3::Y + Vec3::NEG_Z * 0.5,
                weight: self.key(if k == first { t } else { t - 0.09 }).hold,
            };
            (hold.weight > 0.0).then_some(hold)
        });
        // It looks at its hands' work, down between its arms the harder it pushes, then in at the driver.
        let seat = own.transform_point3(car.transform_point3(Vec3::new(0.0, 0.1, 0.35)));
        let down = 0.3 + 0.3 * vary(manner.seed, 61) + 0.25 * manner.sway(4, t);
        let mut look = seat.lerp(Vec3::new(0.0, 0.7, -1.4), down.clamp(0.0, 0.9) * key.hold);
        if let Some(toward) = self.toward.filter(|_| t < self.goes) {
            look = own.transform_point3(toward + Vec3::Y * 1.5);
        }
        look += Vec3::new(manner.sway(5, t), 0.5 * manner.sway(6, t), 0.0) * 0.12 * look.length();
        let stance =
            Stance { pelvis: own.transform_point3(key.pelvis), lean: key.lean, twist: key.twist, feet, hands, look };
        // Waving, the clip runs on from the run to its stand.
        let since = if manner.waves { self.cheer.min(self.goes) } else { self.cheer };
        let glance = if manner.glances { between([0.25, 0.5], t - self.goes) } else { 0.0 };
        let gait = Gait {
            weight: key.gait,
            run: key.run,
            turn: key.turns.fract(),
            waves: if manner.waves { smooth((t - self.goes.min(self.there)) / 0.3) } else { 0.0 },
            glance: glance * (1.0 - between([0.7, 1.0], t - self.goes)),
        };
        Moment { placement, stance, cheer: smooth((t - self.cheer) / 0.45), since, gait }
    }
}

#[cfg(test)]
mod tests {
    use super::super::body::tests::figure;
    use super::super::car::tests::car;
    use super::*;

    /// The body's frame to stage axes, on ground at height 0.
    fn stand(motion: &Motion) -> Mat4 {
        crate::coords::physics_to_stage() * Mat4::from_translation(Vec3::Z * -motion.shape().ground())
    }

    fn roof(side: f32) -> Post {
        let grip = |y: f32| Some((Vec3::new(-0.1 * side, y, 0.9), Vec3::Z));
        // Facing the car from its left, the left hand is the one to its front.
        let grips = if side > 0.0 { [grip(0.1), grip(0.5)] } else { [grip(0.5), grip(0.1)] };
        Post { grips, push: Vec3::X * -side, aside: 0.0 }
    }

    fn helper(post: &Post, n: usize, motion: &Motion, stand: &Mat4, to: Option<Vec3>) -> Helper {
        let mut place = Place {
            ground: &|_| Some(0.0),
            open: &|_, _| true,
            aside: &mut |_| to,
            press: &|_, _| Vec3::ZERO,
            face: Vec3::ZERO,
        };
        Helper::holding(&figure(), post, &Manner::of(7, n), motion, stand, &mut place)
    }

    #[test]
    fn everyone_stays_on_their_feet_with_their_hands_on_the_car_and_runs_off() {
        for (side, n) in [(1.0, 0), (1.0, 1), (1.0, 2), (1.0, 3), (-1.0, 0), (-1.0, 1), (-1.0, 2), (-1.0, 3)] {
            let motion = Motion::righted(car(), side);
            let (rig, stand) = (figure(), stand(&motion));
            let to = stand.transform_point3(Vec3::new(6.0 * side, 1.0, motion.shape().ground()));
            let helper = helper(&roof(side), n, &motion, &stand, Some(to));
            let mut last: Option<Moment> = None;
            for k in 0..(PLAN * 60.0) as usize {
                let t = k as f32 / 60.0;
                let now = helper.at(t, &(stand * motion.at(t).body));
                // Its hands in reach of its shoulders while they hold.
                let shoulders =
                    now.stance.pelvis + Vec3::new(0.0, now.stance.lean.cos(), -now.stance.lean.sin()) * rig.trunk();
                for hold in now.stance.hands.iter().flatten().filter(|hold| hold.weight > 0.99) {
                    let far = hold.at.distance(shoulders);
                    assert!(far < rig.arm() + 0.25, "{n}: a hand {far} away at {t}");
                }
                for foot in now.stance.feet.iter().filter(|_| now.gait.weight < 0.3) {
                    let leg = now.stance.pelvis.distance(foot.ball);
                    assert!((0.55..1.2).contains(&leg), "{n}: a foot {leg} from the hips at {t}");
                    assert!(foot.ball.y > -1e-3);
                }
                if let Some(last) = last {
                    let moved = (now.placement.w_axis - last.placement.w_axis).length();
                    assert!(moved < 4.2 / 60.0, "{n}: {moved} at {t}");
                }
                last = Some(now);
            }
            assert!(helper.there < 4.6, "{n} gets there at {}", helper.there);
            assert!(helper.stands(PLAN).distance(to) < 0.25, "{n} ends at {}", helper.stands(PLAN));
        }
    }

    #[test]
    fn a_hillside_changes_little() {
        let motion = Motion::righted(car(), 1.0);
        let level = stand(&motion);
        let hillside = Mat4::from_translation(Vec3::Y * 200.0) * Mat4::from_rotation_z(0.05) * level;
        // How far off the car's middle helper `n` is at `t`, on ground at height `up` rising by `rise`.
        let off = |stand: &Mat4, up: f32, rise: f32, n: usize, t: f32| {
            let mut place = Place {
                ground: &|p: Vec3| Some(up + p.x * rise),
                open: &|_, _| true,
                aside: &mut |_| None,
                press: &|_, _| Vec3::ZERO,
                face: Vec3::Y * up,
            };
            let helper = Helper::holding(&figure(), &roof(1.0), &Manner::of(7, n), &motion, stand, &mut place);
            stand.inverse().transform_point3(helper.stands(t)).x
        };
        for (n, t) in (0..4).flat_map(|n| [1.0, 1.4, 1.8, 2.4].map(|t| (n, t))) {
            let (flat, tilted) = (off(&level, 0.0, 0.0, n, t), off(&hillside, 200.0, 0.05f32.tan(), n, t));
            // They let go a little sooner or later.
            let most = if t < 1.5 { 0.12 } else { 0.35 };
            assert!((flat - tilted).abs() < most, "{n} at {t}: {tilted} off the car, {flat} on the level");
        }
    }

    #[test]
    fn two_on_the_same_way_keep_apart() {
        let motion = Motion::righted(car(), 1.0);
        let stand = stand(&motion);
        let to = stand.transform_point3(Vec3::new(6.0, 0.5, motion.shape().ground()));
        let first = helper(&roof(1.0), 0, &motion, &stand, Some(to));
        let crew = [Some(first.clone())];
        let beside = to + Vec3::Z * 1.2;
        let mut place = Place {
            ground: &|_| Some(0.0),
            open: &|_, _| true,
            aside: &mut |_| Some(beside),
            press: &|t, at| press(&crew, t, at),
            face: Vec3::ZERO,
        };
        let manner = Manner { goes: first.goes - motion.freed(), ..Manner::of(7, 0) };
        let second = Helper::holding(&figure(), &roof(1.0), &manner, &motion, &stand, &mut place);
        // From one and the same place at the car.
        let apart = |t: f32| first.stands(t).distance(second.stands(t));
        assert!(apart(1.0) < 0.1 && (30..60).all(|k| apart(k as f32 * 0.1) > 0.55), "{} {}", apart(3.0), apart(3.4));
    }

    #[test]
    fn no_two_do_it_alike() {
        let motion = Motion::righted(car(), 1.0);
        let stand = stand(&motion);
        let crew: Vec<Helper> = (0..4).map(|n| helper(&roof(1.0), n, &motion, &stand, Some(Vec3::X * 6.0))).collect();
        for (i, a) in crew.iter().enumerate() {
            for b in &crew[..i] {
                assert!((a.goes - b.goes).abs() > 0.02, "they turn together at {} and {}", a.goes, b.goes);
                let apart = [1.0, 1.5].map(|t| {
                    let (a, b) = (a.key(t), b.key(t));
                    (a.lean - b.lean).abs() + turn_to(a.yaw, b.yaw).abs() + (a.pelvis - b.pelvis).length()
                });
                assert!(apart.iter().sum::<f32>() > 0.15, "{apart:?}");
            }
        }
        // One comes running, and the next call's crew does it its own way.
        assert_eq!(crew.iter().filter(|h| h.key(0.7).gait > 0.9).count(), 1);
        assert_ne!(Manner::of(7, 0), Manner::of(8, 0));
    }

    #[test]
    fn a_pusher_walks_after_the_car() {
        let motion = Motion::pushed(car(), |d| Some(Mat4::from_translation(Vec3::Y * d)));
        let stand = stand(&motion);
        let grip = |x: f32| Some((Vec3::new(x, 2.0, 0.3), Vec3::Y));
        let post = Post { grips: [grip(0.2), grip(-0.2)], push: Vec3::NEG_Y, aside: 0.0 };
        let helper = helper(&post, 0, &motion, &stand, None);
        let stepped = helper.steps.iter().map(|steps| steps.iter().filter(|s| s.to < motion.let_go()).count());
        assert!(stepped.clone().all(|n| (3..9).contains(&n)), "{:?} steps", stepped.collect::<Vec<_>>());
        let walked = helper.key(0.0).pelvis.distance(helper.key(PLAN).pelvis);
        assert!(walked > 1.5, "walked {walked}");
    }
}
