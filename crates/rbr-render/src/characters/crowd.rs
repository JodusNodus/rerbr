//! Our crowd (ours): spectators, photographers and marshals standing where the stage's author put people (the `.lbs`
//! `(2, 14)` items whose model is a person, [`super::load::person`], after their `(2, 15)` group and their load script
//! pick them as the game does), moved by their own clips ([`super::figures`]); and the five car-flip helpers. No
//! retail person model, clip or texture is read, and the retail run and trigger scripts do not run for them. A stage
//! with no hand-placed people has no crowd.
//!
//! Each figure stands at its item's point, snapped to the collision ground under it, turned as the item (about y
//! only; an item whose load script is missing, toward the road), and is picked by the item's id, so a stage always
//! looks the same. Two items on one point stand side by side. Motion ([`Mind`]): idle by default (each
//! figure at its own phase), waving while the car is near, a few steps back (turned away, walking) when it comes close,
//! then waving again from there. Marshals stay and wave.

use super::figures::{Cast, Kind};
use super::load::{Assets, Loaded, Person, Role, Spawn};
use crate::roadside::Post;
use crate::stage::Stage;
use crate::stage_probe::StageProbe;
use glam::{Vec2, Vec3};
use rbr_formats::data::Data;
use std::collections::HashMap;

/// The clips of a crowd figure, in [`super::figures::Cast::figure`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clip {
    Idle = 0,
    /// Its reaction: a cheer, a wave, clapping, or a photographer's picture.
    Cheer = 1,
    Walk = 2,
    Push = 3,
}

/// One placed figure (stage axes, y up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub kind: Kind,
    pub position: Vec3,
    /// Turn about y, radians (a figure faces -z).
    pub yaw: f32,
    /// Behind it, unit, horizontal.
    pub back: Vec3,
    /// How far it can step back on level open ground, metres (at most [`STEP_BACK`]).
    pub room: f32,
}

/// The ground under `p` (physics axes, z up) between `above` and `below` metres about `around`: its height and normal.
fn ground(probe: &StageProbe, p: Vec2, around: f32, (above, below): (f32, f32)) -> Option<(f32, Vec3)> {
    let hit = probe.segment(p.extend(around + above), p.extend(around - below))?;
    Some((hit.point.z, hit.normal))
}

/// The ground's normal at least this far up to step back on.
const WALKABLE: f32 = 0.8;

/// How far a figure at `spot` (height `h`, physics axes) can step back along `side` on near level ground clear of
/// scenery posts, metres, at most [`STEP_BACK`].
fn room(probe: &StageProbe, posts: &[Post], spot: Vec2, h: f32, side: Vec2) -> f32 {
    let mut x = 0.0;
    while x < STEP_BACK {
        let p = spot + side * (x + 0.4);
        let clear = ground(probe, p, h, (2.0, 2.0)).is_some_and(|(hx, n)| (hx - h).abs() < 0.35 && n.z >= WALKABLE)
            && !posts.iter().any(|q| q.at.distance(p) < q.radius + 0.5 && q.bottom < h + 2.0 && q.top > h);
        if !clear {
            break;
        }
        x += 0.4;
    }
    x.min(STEP_BACK)
}

/// Where our figure stands for a hand-placed person (stage axes): the item's point, its height snapped to the
/// collision ground found from [`SNAP`] above to as far below it (else the item's own), turned as the item about y
/// or, with [`Person::face_road`], toward the nearest point of the driveline `road`.
fn spot(person: &Person, probe: Option<&StageProbe>, posts: &[Post], road: &[Vec3]) -> Spot {
    let p = person.position;
    let flat = Vec2::new(p.x, p.z);
    let h = probe.and_then(|probe| ground(probe, flat, p.y, (SNAP, SNAP))).map_or(p.y, |(h, _)| h);
    let to = |q: Vec3| Vec3::new(q.x - p.x, 0.0, q.z - p.z);
    let nearest = road
        .windows(2)
        .map(|w| {
            w[0] + (w[1] - w[0])
                * ((p - w[0]).dot(w[1] - w[0]) / (w[1] - w[0]).length_squared().max(1e-6)).clamp(0.0, 1.0)
        })
        .min_by(|a, b| to(*a).length().total_cmp(&to(*b).length()))
        .filter(|q| person.face_road && to(*q).length() > 0.1);
    let yaw = nearest.map_or(person.degrees.y * 0.01745, |q| yaw(to(q)));
    let back = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let room = probe.map_or(0.0, |probe| room(probe, posts, flat, h, Vec2::new(back.x, back.z)));
    Spot { kind: person.kind, position: Vec3::new(p.x, h, p.z), yaw, back, room }
}

/// How far above and below an item's point its ground is looked for, metres.
const SNAP: f32 = 1.5;
/// Figures stand at least this far apart, metres.
const APART: f32 = 0.8;

/// Our crowd's object ids start here (clear of the `.lbs` items' and the triggers').
const FIRST_ID: u32 = 0x4352_0000;
/// What a figure's load script starts with; what it is there for follows ([`Kind`]'s name).
pub(super) const LOAD: &str = "ours:crowd:";
/// Figures further than this from every eye are not drawn, metres.
pub(super) const FAR: f32 = 250.0;

/// Figures nearer than this to an eye are re-skinned every frame, metres; the farther ones one frame in
/// [`FAR_EVERY`] (CPU skinning costs about half a millisecond a figure).
pub(super) const NEAR_SKIN: f32 = 50.0;
/// Figures nearer than this to an eye draw their full meshes, the farther ones their decimated ones, metres.
pub(super) const LOD_NEAR: f32 = 30.0;
pub(super) const FAR_EVERY: usize = 4;

/// The car-flip helpers (`E03CarFlipInit`'s five spectators, ours): who each is.
const FLIP_HELPERS: [Kind; 5] = [Kind::Marshal, Kind::Spectator, Kind::Marshal, Kind::Spectator, Kind::Marshal];

/// A figure's draw for item `id` (SplitMix64 of the id): the same item, the same figure and phase.
fn draw(id: u32, salt: u64) -> u64 {
    let mut z = (u64::from(id) ^ salt).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Adds our figures for the stage's hand-placed people ([`Loaded::people`]) to `loaded` (models and clips, textures
/// to `stage`): each figure's mind by its spawn id. With `flip`, the five car-flip helpers too ([`Role::Flip`], placed
/// by the event, [`super::Characters`]). `probe`, `posts` and `road`: the stage's collision mesh, scenery posts and
/// driveline points (the figures' ground, room to step back and, unturned, facing). `winter`: a snow stage.
pub(super) fn spawn(
    loaded: &mut Loaded,
    data: &Data,
    stage: &mut Stage,
    (probe, posts, road): (Option<&StageProbe>, &[Post], &[Vec3]),
    (winter, flip): (bool, bool),
) -> HashMap<u32, Mind> {
    let mut minds = HashMap::new();
    let mut cast = Cast::new(winter);
    let mut assets = Assets::new(data, stage);
    for (n, kind) in FLIP_HELPERS.iter().enumerate().filter(|_| flip) {
        let Some((model, clips)) = cast.figure(*kind, 3 * n + 1, &mut loaded.models, &mut loaded.clips, &mut assets)
        else {
            continue;
        };
        loaded.spawns.push(Spawn {
            id: n as u32 + 1,
            key: format!("flip_{n}"),
            load: "ours:flip".into(),
            run: None,
            position: Vec3::ZERO,
            degrees: Vec3::ZERO,
            scale: 1.0,
            model,
            clips,
            role: Role::Flip(n),
        });
    }
    let dump = std::env::var_os("RERBR_CROWD_DUMP").is_some();
    let mut taken: Vec<Vec3> = Vec::new();
    for (n, mut person) in std::mem::take(&mut loaded.people).into_iter().enumerate() {
        // Two items on one point (the finish walkers, who walked apart in the game): side by side.
        let yaw = person.degrees.y * 0.01745;
        while taken.iter().any(|t| t.distance(person.position) < APART) {
            person.position += Vec3::new(yaw.cos(), 0.0, -yaw.sin()) * APART;
        }
        taken.push(person.position);
        let person = &person;
        let spot = spot(person, probe, posts, road);
        let pick = (draw(person.id, 0x6669_6775_7265) % 64) as usize;
        let Some((model, clips)) = cast.figure(spot.kind, pick, &mut loaded.models, &mut loaded.clips, &mut assets)
        else {
            continue;
        };
        if dump {
            let (p, q) = (person.position, spot.position);
            eprintln!(
                "crowd: item {} {:?} at {p:.1} (ground {:+.2}) room {:.1}",
                person.id,
                spot.kind,
                q.y - p.y,
                spot.room
            );
        }
        let id = FIRST_ID + n as u32;
        loaded.spawns.push(Spawn {
            id,
            key: format!("crowd_{}", person.id),
            load: format!("{LOAD}{:?}", spot.kind),
            run: None,
            position: spot.position,
            degrees: Vec3::new(0.0, spot.yaw / 0.01745, 0.0),
            scale: 1.0,
            model,
            clips,
            role: Role::Stage,
        });
        let phase = (draw(person.id, 0x0070_6861_7365) >> 40) as f32 / (1u64 << 24) as f32 * 4.0;
        minds.insert(id, Mind::new(&spot, phase));
    }
    stage.textures.extend(assets.textures);
    eprintln!(
        "crowd (ours): {} figures by hand ({} marshals, {} photographers)",
        minds.len(),
        minds.values().filter(|m| m.kind == Kind::Marshal).count(),
        minds.values().filter(|m| m.kind == Kind::Media).count()
    );
    minds
}

/// Where flip helper `k` (0..3 of its group) stands to push the car at `car` (stage axes, y up) back onto its wheels
/// and its turn about y: on the side of the car toward the driveline point `road` (where they came from; with the car
/// on the line, the side `turn` picks), 1.6 m from the car's middle, the three 0.85 m apart along the driveline
/// direction `along`, facing the car, on the `ground` under them (its height, else 0.7 m under the car's middle).
pub(super) fn flip_spot(
    car: Vec3,
    road: Vec3,
    along: Vec3,
    turn: bool,
    k: usize,
    ground: impl Fn(Vec3) -> Option<f32>,
) -> (Vec3, f32) {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let along = flat(along).normalize_or(Vec3::Z);
    let across = Vec3::new(-along.z, 0.0, along.x) * if turn { -1.0 } else { 1.0 };
    let away = flat(car - road);
    let into = if away.length() > 0.5 { away.normalize() } else { across };
    let at = car - into * 1.6 + along * (k as f32 - 1.0) * 0.85;
    let y = ground(at).unwrap_or(car.y - 0.7);
    (Vec3::new(at.x, y, at.z), yaw(into))
}

/// The turn about y that faces a figure (facing -z once mirrored) along `f` (stage axes, horizontal).
pub(super) fn yaw(f: Vec3) -> f32 {
    (-f.x).atan2(-f.z)
}

/// How far a spectator steps back, metres, and how fast, m/s.
const STEP_BACK: f32 = 1.8;
const WALK_SPEED: f32 = 1.1;
/// The car within this many metres: waving; beyond [`CALM`]: idle again.
const NEAR: f32 = 70.0;
const CALM: f32 = 90.0;
/// The car within this many metres: stepping back.
const CLOSE: f32 = 18.0;

/// What a crowd figure is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mood {
    Idle,
    Cheer,
    Back,
}

/// A crowd figure's behaviour (ours).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mind {
    pub kind: Kind,
    pub home: Vec3,
    pub yaw: f32,
    pub back: Vec3,
    pub mood: Mood,
    /// How far it can step back, metres ([`Spot::room`]).
    pub room: f32,
    /// How far it has stepped back, metres.
    pub stepped: f32,
    /// Its clips' phase, seconds, so the crowd does not move in step.
    pub phase: f32,
}

impl Mind {
    pub(super) fn new(spot: &Spot, phase: f32) -> Mind {
        Mind {
            kind: spot.kind,
            home: spot.position,
            yaw: spot.yaw,
            back: spot.back,
            room: spot.room,
            mood: Mood::Idle,
            stepped: 0.0,
            phase,
        }
    }

    pub(super) fn reset(&mut self) {
        (self.mood, self.stepped) = (Mood::Idle, 0.0);
    }

    /// One step of `dt` seconds with the car at `car` (stage axes; `None`: no car): the mood after it.
    pub(super) fn step(&mut self, dt: f32, car: Option<Vec3>) -> Mood {
        let near = car.map_or(f32::INFINITY, |c| c.distance(self.home + self.back * self.stepped));
        self.mood = match (self.kind, self.mood) {
            (Kind::Spectator, _) if near < CLOSE && self.stepped < self.room => Mood::Back,
            (_, Mood::Idle) if near < NEAR => Mood::Cheer,
            (_, Mood::Cheer | Mood::Back) if near > CALM => Mood::Idle,
            (_, Mood::Back) => Mood::Cheer,
            (_, mood) => mood,
        };
        if self.mood == Mood::Back {
            self.stepped = (self.stepped + WALK_SPEED * dt).min(self.room);
        }
        self.mood
    }

    /// Where it stands now and its turn about y: walking back it faces away from the road.
    pub(super) fn pose(&self) -> (Vec3, f32) {
        let turn = if self.mood == Mood::Back { yaw(self.back) } else { self.yaw };
        (self.home + self.back * self.stepped, turn)
    }

    pub(super) fn clip(&self) -> Clip {
        match self.mood {
            Mood::Idle => Clip::Idle,
            Mood::Cheer => Clip::Cheer,
            Mood::Back => Clip::Walk,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_stands_on_the_ground_turned_as_its_item_or_to_the_road() {
        // Flat ground at height 2 (physics z), 50 m about the origin; front faces look up.
        let c = |x: f32, y: f32| Vec3::new(x, y, 2.0);
        let probe = StageProbe::from_triangles(&[
            [c(-50.0, -50.0), c(50.0, 50.0), c(50.0, -50.0)],
            [c(-50.0, -50.0), c(-50.0, 50.0), c(50.0, 50.0)],
        ]);
        let mut person = Person {
            id: 1,
            kind: Kind::Spectator,
            position: Vec3::new(3.0, 2.6, 4.0),
            degrees: Vec3::new(0.0, 90.0, 0.0),
            face_road: false,
        };
        // The road runs along stage x = 10.
        let road = [Vec3::new(10.0, 2.0, -20.0), Vec3::new(10.0, 2.0, 20.0)];
        let s = spot(&person, Some(&probe), &[], &road);
        assert!((s.position - Vec3::new(3.0, 2.0, 4.0)).length() < 1e-4, "{s:?}");
        assert!((s.yaw - 90.0 * 0.01745).abs() < 1e-4);
        assert_eq!(s.room, STEP_BACK);
        person.face_road = true;
        let s = spot(&person, Some(&probe), &[], &road);
        // Facing +x: its back toward -x.
        assert!((s.back - Vec3::NEG_X).length() < 1e-4, "{s:?}");
    }

    #[test]
    fn spectators_step_back_and_cheer() {
        let spot = Spot { kind: Kind::Spectator, position: Vec3::ZERO, yaw: 0.0, back: Vec3::X, room: STEP_BACK };
        let mut mind = Mind::new(&spot, 0.0);
        assert_eq!(mind.step(0.1, None), Mood::Idle);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-50.0, 0.0, 0.0))), Mood::Cheer);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-10.0, 0.0, 0.0))), Mood::Back);
        for _ in 0..40 {
            mind.step(0.1, Some(Vec3::new(-10.0, 0.0, 0.0)));
        }
        assert_eq!(mind.stepped, STEP_BACK);
        assert_eq!(mind.mood, Mood::Cheer);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-200.0, 0.0, 0.0))), Mood::Idle);
    }
}
