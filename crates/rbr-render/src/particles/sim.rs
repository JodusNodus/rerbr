//! The particles' CPU side: emitter pools (ours, [`super::builtin`]), emission and the work queued for the GPU, which
//! moves, sorts and draws them ([`super::compute`], `particles_sim.wgsl`). Pure and deterministic for a seed: no GPU,
//! no clock, no global random state; every random draw of a birth is made here, so the GPU's state is a function of
//! the queued work. Positions and velocities are in the game's particle space, the physics frame (z up, gravity
//! `0 0 -9.81`).
//!
//! Each emitter has a shape, forces and a ring of slots on the GPU; each particle class colours, sizes, life, trail,
//! blend and sprite (`notes/renderer.md` "Particles"). The launch directions, the drag from the air friction and the
//! class weight, the size variance, the ground kill and the billboard placement are ours.

use glam::Vec3;

/// How an emitter launches its particles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// At rest where it is born.
    Point,
    /// In a cone about straight down (the files' signs: a negative speed throws up), `diversion` wide.
    Cone { speed: f32, diversion: f32 },
}

/// A small deterministic generator (xorshift32).
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed.max(1))
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Uniform in [-1, 1).
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    /// A point of the unit disc.
    pub fn disc(&mut self) -> (f32, f32) {
        loop {
            let (x, y) = (self.signed(), self.signed());
            if x * x + y * y <= 1.0 {
                return (x, y);
            }
        }
    }
}

/// A particle class's look over its life.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub sprite: u32,
    pub colors: [[f32; 4]; 3],
    pub color_at: f32,
    pub sizes: [[f32; 2]; 3],
    pub size_at: f32,
    pub size_variance: f32,
    pub life: f32,
    pub weight: f32,
    pub trail: f32,
    pub additive: bool,
    pub attenuation: [f32; 2],
    /// Where the particle's point is on the sprite, from its bottom (0.5: the centre).
    pub offset_height: f32,
    /// A thrown stone: drawn small and dark ([`STONE_SHADE`]), and flies without the spray's kick.
    pub stone: bool,
    /// A spark (ours, `car::spark_look`): drawn as small as it is.
    pub spark: bool,
    /// A wisp (ours, the wheel spray's mist): a faint cloud the shader leaves uneroded and fades near the eye.
    pub wisp: bool,
}

impl Look {
    /// The colour at `t`, the fraction of the life gone: start, to the intermediate colour at `color_at`, to the end.
    pub fn color(&self, t: f32) -> [f32; 4] {
        let [a, b, c] = self.colors;
        let (from, to, f) = three_keys(a, b, c, self.color_at, t);
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f)
    }

    /// The size (width, height) at `t`, as [`Look::color`].
    pub fn size(&self, t: f32) -> [f32; 2] {
        let [a, b, c] = self.sizes;
        let (from, to, f) = three_keys(a, b, c, self.size_at, t);
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f)
    }
}

/// The keys around `t` of a start, intermediate (at `at`) and end key, and the fraction between them. An
/// intermediate at 0 is not a key (the files' "set-in 0": start to end).
fn three_keys<const N: usize>(a: [f32; N], b: [f32; N], c: [f32; N], at: f32, t: f32) -> ([f32; N], [f32; N], f32) {
    let t = t.clamp(0.0, 1.0);
    if at <= 0.0 || at >= 1.0 {
        (a, c, t)
    } else if t < at {
        (a, b, t / at)
    } else {
        (b, c, (t - at) / (1.0 - at))
    }
}

/// An emitter: its pool size, shape, forces and its particles' look.
#[derive(Debug, Clone, PartialEq)]
pub struct EmitterDef {
    pub name: String,
    pub max: usize,
    pub emit_rate: f32,
    pub shape: Shape,
    pub force_variance: f32,
    pub look: Look,
    pub acceleration: Vec3,
    pub friction: f32,
    pub wind: f32,
    /// The particles stop where they reach their floor and rest there (the debris: `E83System::Update`'s ground test
    /// for emitters 14 to 17) instead of dying.
    pub lands: bool,
    /// The water's splash (`g_splash*`).
    pub water: bool,
}

impl EmitterDef {
    /// A launch offset and velocity of the shape (ours: the directions spread about straight down, which the files'
    /// signs imply: rain falls with a positive force, spray rises with a negative one).
    fn launch(&self, rng: &mut Rng) -> (Vec3, Vec3) {
        let spread = |rng: &mut Rng, deviation: f32| {
            let (x, y) = rng.disc();
            Vec3::new(x * deviation, y * deviation, -1.0).normalize()
        };
        let variance = 1.0 + self.force_variance * rng.signed();
        match self.shape {
            Shape::Point => (Vec3::ZERO, Vec3::ZERO),
            Shape::Cone { speed, diversion } => (Vec3::ZERO, spread(rng, diversion) * speed * variance),
        }
    }
}

/// A particle's birth, which the GPU writes into its `slot` before step `step` of the work moves it
/// (`particles_sim.wgsl`'s `Birth`; its `Particle` holds the same at age 0).
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Birth {
    pub position: [f32; 3],
    pub life: f32,
    pub velocity: [f32; 3],
    /// The size factor drawn at birth (the class's size variance).
    pub scale: f32,
    /// Below this height the particle dies (the ground it was thrown from; `f32::MIN`: none).
    pub floor: f32,
    pub pool: u32,
    /// Its pool's first slot plus the pool's ring cursor.
    pub slot: u32,
    /// The step of the work it is born before ([`Work::steps`]); `u32::MAX` until its step is queued.
    pub step: u32,
}

/// One step of the GPU's motion (`particles_sim.wgsl`'s `Step`): `dt` seconds over the slots
/// `first_slot..first_slot + slot_count` (every pool's, or one's), after the births of the step.
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Step {
    /// The wind (m/s, physics axes) and `dt`.
    pub wind: [f32; 4],
    pub first_slot: u32,
    pub slot_count: u32,
    pub pad: [u32; 2],
}

/// A pool's motion and look as the GPU reads them (`particles_sim.wgsl`'s `Pool`).
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct PoolGpu {
    pub colors: [[f32; 4]; 3],
    /// Start width, height, intermediate width, height.
    pub sizes: [f32; 4],
    /// End width, height, `color_at`, `size_at`.
    pub sizes_end: [f32; 4],
    /// Acceleration (physics axes) and the drag per second.
    pub motion: [f32; 4],
    /// Wind follow, lands (0 or 1), trail seconds, offset height.
    pub behaviour: [f32; 4],
    /// Texture layer (-1: not drawn), the billboard's kind ([`Billboard::additive`]), the alpha factor (light classes
    /// drawn denser) and the colour's shade.
    pub draw: [f32; 4],
    /// The least size, the most size per metre from the eye (0: none), the attenuation's start and end.
    pub limits: [f32; 4],
}

/// The work [`Simulation::take`] hands the GPU: whether to clear every slot first, the births (in the order made)
/// and the steps, the pools' table, the slots in all and whether any particle may live.
#[derive(Debug, Clone, Default)]
pub struct Work {
    pub clear: bool,
    pub births: Vec<Birth>,
    pub steps: Vec<Step>,
    pub pools: Vec<PoolGpu>,
    pub capacity: u32,
    pub live: bool,
}

/// An emitter's definition and its ring of slots on the GPU: `max` slots from `first`, the next born overwriting the
/// one `next` points at (the oldest once the ring has gone round).
#[derive(Debug, Clone)]
pub struct Pool {
    pub def: EmitterDef,
    /// Its index in [`Simulation::pools`].
    index: u32,
    first: u32,
    next: usize,
    /// The emission's fraction not emitted yet.
    carry: f32,
    /// The longest life left of any particle born, seconds: none live past it.
    left: f32,
}

impl Pool {
    fn spawn(
        &mut self,
        rng: &mut Rng,
        out: &mut Vec<Birth>,
        launch: Vec3,
        count: f32,
        floor: f32,
        mut place: impl FnMut(&mut Rng) -> Vec3,
    ) {
        if self.def.max == 0 || count.is_nan() || count <= 0.0 {
            return;
        }
        self.carry += count;
        // More than a full pool in one call would only overwrite itself.
        let n = (self.carry.floor() as usize).min(self.def.max);
        self.carry -= self.carry.floor();
        for _ in 0..n {
            let at = place(rng);
            let (offset, velocity) = self.def.launch(rng);
            let variance = self.def.look.size_variance;
            let life = self.def.look.life * (0.8 + 0.4 * rng.unit());
            let scale = (1.0 + variance * 0.25 * rng.signed()).max(0.2);
            self.left = self.left.max(life);
            out.push(Birth {
                position: (at + offset).to_array(),
                life,
                velocity: (velocity + launch).to_array(),
                scale,
                floor,
                pool: self.index,
                slot: self.first + self.next as u32,
                step: u32::MAX,
            });
            self.next = (self.next + 1) % self.def.max;
        }
    }

    /// The pool's row of the GPU's table; `layer` maps a sprite id to its texture layer.
    fn gpu(&self, air_friction: f32, layer: &impl Fn(u32) -> Option<u32>) -> PoolGpu {
        let (def, look) = (&self.def, &self.def.look);
        let drag = (air_friction * DRAG_SCALE / look.weight.max(0.01) + def.friction).max(0.0);
        let kind = if look.sprite == DUST_SPRITE {
            -3.0
        } else if look.wisp && look.sprite == WISP_SPRITE {
            -2.0
        } else if look.wisp {
            -1.0
        } else {
            f32::from(u8::from(look.additive))
        };
        let dense = look.weight <= SMOKE_WEIGHT && !look.additive && !def.water;
        let least = if look.stone {
            MIN_STONE_SIZE
        } else if look.spark {
            MIN_SPARK_SIZE
        } else {
            MIN_SIZE
        };
        let [a, b, c] = look.sizes;
        let attenuation = if look.attenuation[1] > look.attenuation[0] { look.attenuation } else { [0.0, 0.0] };
        PoolGpu {
            colors: look.colors,
            sizes: [a[0], a[1], b[0], b[1]],
            sizes_end: [c[0], c[1], look.color_at, look.size_at],
            motion: [def.acceleration.x, def.acceleration.y, def.acceleration.z, drag],
            behaviour: [def.wind, f32::from(u8::from(def.lands)), look.trail, look.offset_height],
            draw: [
                layer(look.sprite).map_or(-1.0, |l| l as f32),
                kind,
                if dense { SMOKE_DENSITY } else { 1.0 },
                if look.stone { STONE_SHADE } else { 1.0 },
            ],
            limits: [
                least,
                if look.sprite == STONE_SPRITE { STONE_SCREEN } else { 0.0 },
                attenuation[0],
                attenuation[1],
            ],
        }
    }
}

/// Every emitter, the births and steps queued for the GPU since the last [`Simulation::take`], and the generator.
#[derive(Debug, Clone)]
pub struct Simulation {
    pub pools: Vec<Pool>,
    pub air_friction: f32,
    /// The weather's wind, m/s, which the emitters with a wind force follow.
    pub wind: Vec3,
    rng: Rng,
    births: Vec<Birth>,
    steps: Vec<Step>,
    /// The births up to here belong to a queued step.
    stepped: usize,
    clear: bool,
}

/// Ours: the drag per second is the air friction times this, over the class weight.
const DRAG_SCALE: f32 = 0.01;

impl Simulation {
    /// No pools, with the generator at `seed`: the built-in particles' [`super::builtin`] adds its own pools.
    /// The air friction matches the crate's test fixture (10.0); the built-in pools carry their own friction.
    pub fn empty(seed: u32) -> Simulation {
        Simulation {
            pools: Vec::new(),
            air_friction: 10.0,
            wind: Vec3::ZERO,
            rng: Rng::new(seed),
            births: Vec::new(),
            steps: Vec::new(),
            stepped: 0,
            clear: false,
        }
    }

    /// The pool of the emitter named `name`.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.pools.iter().position(|p| p.def.name.eq_ignore_ascii_case(name))
    }

    /// Adds an empty pool of `def`, its slots after the others'.
    pub fn add_pool(&mut self, def: EmitterDef) -> usize {
        let index = self.pools.len() as u32;
        self.pools.push(Pool { def, index, first: self.capacity(), next: 0, carry: 0.0, left: 0.0 });
        self.pools.len() - 1
    }

    /// Puts `def` in place of the pool of its name when it has as many slots (its particles keep their slots), else
    /// adds it.
    pub fn put_pool(&mut self, def: EmitterDef) -> usize {
        match self.find(&def.name).filter(|&i| self.pools[i].def.max == def.max) {
            Some(i) => {
                self.pools[i].def = def;
                i
            }
            None => self.add_pool(def),
        }
    }

    /// The slots of every pool.
    pub fn capacity(&self) -> u32 {
        self.pools.iter().map(|p| p.def.max as u32).sum()
    }

    /// The births queued since the last [`Simulation::take`].
    pub fn spawned(&self) -> &[Birth] {
        &self.births
    }

    /// Removes every particle: the GPU clears its slots before the next steps.
    pub fn clear(&mut self) {
        for pool in &mut self.pools {
            (pool.carry, pool.next, pool.left) = (0.0, 0, 0.0);
        }
        self.births.clear();
        self.steps.clear();
        self.stepped = 0;
        self.clear = true;
    }

    /// Emits `count` particles (the fraction carried over) of pool `pool`, spread along the way from `from` to `to`
    /// (the emitter's motion since its last emission), each launched with the shape's velocity plus `launch`.
    /// Particles below `floor` die.
    pub fn emit(&mut self, pool: usize, from: Vec3, to: Vec3, launch: Vec3, count: f32, floor: f32) {
        self.spawn(pool, launch, count, floor, |rng| from.lerp(to, rng.unit()));
    }

    /// Emits `count` particles of pool `pool` at `at`, each launched with `launch` plus `speed` in a random direction
    /// of the upper half (ours: the sparks).
    pub fn emit_scattered(&mut self, pool: usize, at: Vec3, launch: Vec3, speed: f32, count: f32, floor: f32) {
        let mut directions = Vec::new();
        for _ in 0..count.max(0.0) as usize {
            let (x, y) = self.rng.disc();
            let up = 0.2 + 0.8 * self.rng.unit();
            directions.push(Vec3::new(x, y, up).normalize() * speed * (0.5 + self.rng.unit()));
        }
        for d in directions {
            self.spawn(pool, launch + d, 1.0, floor, |_| at);
        }
    }

    /// Emits one particle of pool `pool` at `at` as [`Simulation::emit`] does, drawing from `rng` instead of the
    /// simulation's (ours: a thrower whose draws leave the others' as they were).
    pub fn emit_drawing(&mut self, pool: usize, at: Vec3, launch: Vec3, floor: f32, rng: &mut Rng) {
        if let Some(p) = self.pools.get_mut(pool) {
            p.spawn(rng, &mut self.births, launch, 1.0, floor, |_| at);
        }
    }

    fn spawn(&mut self, pool: usize, launch: Vec3, count: f32, floor: f32, place: impl FnMut(&mut Rng) -> Vec3) {
        if let Some(p) = self.pools.get_mut(pool) {
            p.spawn(&mut self.rng, &mut self.births, launch, count, floor, place);
        }
    }

    /// Queues `dt` seconds of every particle's motion, after the births queued since the last step.
    pub fn step(&mut self, dt: f32) {
        self.queue_step(0..self.pools.len(), dt);
    }

    /// Queues `dt` seconds of pool `pool`'s motion alone.
    pub fn step_pool(&mut self, pool: usize, dt: f32) {
        self.queue_step(pool..pool + 1, dt);
    }

    fn queue_step(&mut self, pools: std::ops::Range<usize>, dt: f32) {
        let Some(last) = pools.end.checked_sub(1).filter(|&last| last < self.pools.len()) else { return };
        let first_slot = self.pools[pools.start].first;
        let slot_count = self.pools[last].first + self.pools[last].def.max as u32 - first_slot;
        for pool in &mut self.pools[pools] {
            pool.left -= dt;
        }
        self.keep_last_births();
        let step = self.steps.len() as u32;
        for birth in &mut self.births[self.stepped..] {
            birth.step = step;
        }
        self.steps.push(Step { wind: self.wind.extend(dt).to_array(), first_slot, slot_count, pad: [0; 2] });
        self.stepped = self.births.len();
    }

    /// Of the births since the last step, only the last into each slot (a pool given more than its slots between two
    /// steps): the GPU writes them all at once, the CPU's order decides which stays.
    fn keep_last_births(&mut self) {
        let births = &self.births[self.stepped..];
        let mut seen = std::collections::HashSet::with_capacity(births.len());
        if births.iter().all(|b| seen.insert(b.slot)) {
            return;
        }
        seen.clear();
        let mut kept: Vec<Birth> = births.iter().rev().filter(|b| seen.insert(b.slot)).copied().collect();
        kept.reverse();
        self.births.truncate(self.stepped);
        self.births.extend(kept);
    }

    /// The work queued for the GPU, taken: the births and steps up to the last step (later births wait for the next),
    /// the pools' table with `layer` mapping a sprite id to its texture layer.
    pub fn take(&mut self, layer: impl Fn(u32) -> Option<u32>) -> Work {
        let later = self.births.split_off(self.stepped);
        let births = std::mem::replace(&mut self.births, later);
        self.stepped = 0;
        Work {
            clear: std::mem::take(&mut self.clear),
            births,
            steps: std::mem::take(&mut self.steps),
            pools: self.pools.iter().map(|p| p.gpu(self.air_friction, &layer)).collect(),
            capacity: self.capacity(),
            live: self.pools.iter().any(|p| p.left > 0.0),
        }
    }
}

/// One camera-facing quad as the GPU builds it (`particles_sim.wgsl`'s `Billboard`): its centre and half axes in
/// stage space (y up), the colour (straight alpha) and the sprite layer. Additive particles add their colour and keep
/// the frame's alpha.
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Billboard {
    pub centre: [f32; 3],
    pub layer: f32,
    pub axis_u: [f32; 3],
    /// 1 additive, -1 a wisp, -2 a holed wisp, -3 billowing dust (`fs_soft`).
    pub additive: f32,
    pub axis_v: [f32; 3],
    pub pad: f32,
    pub color: [f32; 4],
}

/// The camera a frame's billboards face: its eye and its right and up axes, stage space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facing {
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

/// Physics frame (z up) to stage space (y up): `(x, y, z)` to `(x, z, y)`.
pub fn to_stage(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, v.y)
}

/// Ours: the smallest sprite drawn, metres, and the smallest stone ([`Look::stone`]): the pebble classes are 1.5 to
/// 2.5 cm across, which would be specks at a few metres.
const MIN_SIZE: f32 = 0.07;
const MIN_STONE_SIZE: f32 = 0.035;
const MIN_SPARK_SIZE: f32 = 0.012;
/// Ours: a stone's colour is the pool's times this. The pebble sprites are mid grey and the colours go to
/// white, which under the stage light drew them twice as bright as the road; at this shade they read as dark wet
/// gravel against Tanner's road (the particle light is the stage's ambient and part of its diffuse, `gpu.rs`).
pub const STONE_SHADE: f32 = 0.4;
/// Ours: the light classes (smoke and dust, weight at most `SMOKE_WEIGHT`, not the water's) are drawn this much denser:
/// at the files' 0.14 to 0.3 alpha their clouds barely showed over the stage.
const SMOKE_WEIGHT: f32 = 0.05;
const SMOKE_DENSITY: f32 = 2.0;
/// Ours: the wet road's holed spray sprite; its billboards are marked -2 (`fs_soft` lifts them off the ground softly).
const WISP_SPRITE: u32 = super::wheel_spray::sprites::WISP;
/// Ours: the dry dust's billowing sprite; its billboards are marked -3 (`fs_soft` lights it as a plume).
const DUST_SPRITE: u32 = super::wheel_spray::sprites::DUST;
/// Ours: the thrown stones' sprite, and the most a stone may be across, in metres per metre from the eye (about four
/// pixels at 1080p), so one near the camera stays a speck.
const STONE_SPRITE: u32 = super::wheel_spray::sprites::STONE;
const STONE_SCREEN: f32 = 0.0027;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A pool of 50 spray particles thrown up, falling back under gravity.
    pub(crate) fn sim(seed: u32) -> Simulation {
        let mut sim = Simulation::empty(seed);
        sim.add_pool(EmitterDef {
            name: "EM".to_owned(),
            max: 50,
            emit_rate: 0.0,
            shape: Shape::Cone { speed: -5.0, diversion: 0.01 },
            force_variance: 0.0,
            look: Look {
                sprite: 0,
                colors: [[0.0, 0.0, 0.0, 1.0], [0.5, 0.5, 0.5, 1.0], [1.0, 1.0, 1.0, 1.0]],
                color_at: 0.5,
                sizes: [[0.1, 0.1], [0.2, 0.2], [0.4, 0.4]],
                size_at: 0.5,
                size_variance: 0.0,
                life: 1.0,
                weight: 0.41,
                trail: 0.0,
                additive: false,
                attenuation: [0.0, 0.0],
                offset_height: 0.5,
                stone: false,
                spark: false,
                wisp: false,
            },
            acceleration: Vec3::new(0.0, 0.0, -9.81),
            friction: 0.0,
            wind: 0.0,
            lands: false,
            water: false,
        });
        sim
    }

    #[test]
    fn looks_lerp_through_the_intermediate_key() {
        let sim = sim(1);
        let look = &sim.pools[0].def.look;
        assert_eq!(look.color(0.0), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(look.color(0.5), [0.5, 0.5, 0.5, 1.0]);
        assert_eq!(look.color(1.0), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(look.size(0.25), [0.15, 0.15]);
    }

    #[test]
    fn emission_carries_fractions_and_caps_the_pool() {
        let mut sim = sim(7);
        let pool = sim.find("EM").unwrap();
        sim.emit(pool, Vec3::ZERO, Vec3::X, Vec3::ZERO, 0.6, f32::MIN);
        assert_eq!(sim.spawned().len(), 0);
        sim.emit(pool, Vec3::ZERO, Vec3::X, Vec3::ZERO, 0.6, f32::MIN);
        assert_eq!(sim.spawned().len(), 1);
        sim.emit(pool, Vec3::ZERO, Vec3::X, Vec3::ZERO, 5000.0, f32::MIN);
        assert_eq!(sim.spawned().len(), 51);
        sim.step(0.01);
        let work = sim.take(|_| Some(0));
        assert_eq!(work.births.len(), 50, "the ring's slots once each, the last births kept");
        assert!(work.births.iter().all(|b| b.slot < 50 && b.step == 0));
    }

    #[test]
    fn the_work_waits_for_its_step_and_knows_when_all_are_dead() {
        let mut sim = sim(3);
        sim.emit(0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 20.0, 0.0);
        assert!(sim.spawned().iter().all(|p| p.velocity[2] > 0.0), "a negative speed throws up");
        let early = sim.take(|_| Some(0));
        assert!(early.births.is_empty() && early.steps.is_empty(), "births wait for their step");
        sim.step(0.5);
        let work = sim.take(|_| Some(0));
        assert_eq!((work.births.len(), work.steps.len(), work.capacity), (20, 1, 50));
        assert!(work.live);
        sim.step(0.8);
        assert!(!sim.take(|_| Some(0)).live, "past the longest life (1.2 s)");
        sim.emit(0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 2.0, 0.0);
        sim.step(0.1);
        sim.emit(0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 1.0, 0.0);
        sim.step(0.1);
        let steps: Vec<u32> = sim.take(|_| Some(0)).births.iter().map(|b| b.step).collect();
        assert_eq!(steps, [0, 0, 1], "each birth before its own step");
    }

    #[test]
    fn same_seed_same_births() {
        let run = |seed| {
            let mut sim = sim(seed);
            sim.emit(0, Vec3::ZERO, Vec3::ONE, Vec3::X, 10.0, f32::MIN);
            sim.spawned().to_vec()
        };
        assert_eq!(run(5), run(5));
        assert_ne!(run(5), run(6));
    }
}
