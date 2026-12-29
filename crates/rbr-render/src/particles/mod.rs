//! Particles (`notes/renderer.md` "Particles"): our own emitters (dust, spray, exhaust, bush strikes, chimney smoke)
//! driven by the car's wheels, its exhaust and the stage, drawn as camera-facing sprites we generate.
//!
//! - [`sim`]: the pools and the births, deterministic per seed, and the work queued for the GPU.
//! - [`compute`]: the particles on the GPU: births, motion, billboards and their order.
//! - [`builtin`]: the pools' looks.
//! - [`wheel_spray`]: what the wheels throw, by surface, wetness, slip and speed.
//! - [`ground`]: the surface under a wheel for playback (`.col` and `.mat`).
//! - [`gpu`]: the billboard pass.
//!
//! The particles follow the drive's frames ([`Particles::follow`]), each a game frame of its payload periods (7 ms
//! each), so their state is a function of the frames seen: a screenshot at a step replays the [`WARM_UP`] frames before
//! it. In live mode the standalone's PTC1 record gives each step's tyre payloads (`rbr_recording::particles`); for a
//! recording its replay gives them ([`sidecar`]), else [`Particles::follow`] makes them from the recorded poses
//! ([`Particles::payloads_from_poses`], ours). The same payloads step our tyre marks ([`crate::tyre_marks`]), so a
//! drive, a live run and a jump all lay them alike.

pub mod builtin;
pub mod cabin;
pub mod car;
pub mod compute;
pub mod damping;
pub mod gpu;
pub mod ground;
pub mod sidecar;
pub mod sim;
pub mod track;
pub mod weather;
pub mod wheel_spray;

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use rbr_formats::data::Data;
use rbr_formats::{col, mat, stage_files};
use rbr_recording::clock::StepClock;
use rbr_recording::live::{Records, SCN1};
use rbr_recording::particles::{CarDamage, Event, Events, TyreParticles, TyrePayloads};

use crate::dirt::{self, Spray, Thrown};
use crate::live::Live;
use crate::playback::{Playback, Sample};
use crate::renderer::Renderer;
use crate::stage::{sky_map, Selection, Stage};
use crate::tyre_marks::TyreMarks;
use car::CarEffects;
use damping::Damping;
use ground::Ground;
use sim::{Facing, Simulation};
use track::TrackEmitters;
use weather::{TrackWeather, Wind};
use wheel_spray::WheelSpray;

/// The physics step of one frame, seconds.
const STEP: f32 = rbr_recording::STEP_SECONDS;
/// Ours: the game's frame time the per-frame sums are taken at (the tyre counts, the exhaust, the rain's trail). The
/// game adds its last rendered frame's time (`E83System` +0x94) once a signal or a frame, so its particle counts and
/// mark spacing follow its frame rate; ours are those of the game at 60 frames a second, one live answer (a 7 ms
/// frame, under 1.02 and NGP alike) being one of its physics steps.
pub const GAME_FRAME: f32 = 1.0 / 60.0;
/// Frames replayed before a jump in the drive (a screenshot, a seek): 4 s.
pub const WARM_UP: usize = (4.0 / STEP) as usize;
/// Ours: the recorded anchors' roll per metre of travel (`rbr-render/README.md` (git 9c28c0b8), Playback): 1.02's
/// recordings. A drive on another step (our physical car's, `--physics physical`) rolls its wheels in radians, one
/// per tyre radius of travel, the radius read as the anchor's height over the ground.
const ROLL_PER_METRE: f32 = 2.2;
/// Ours: the tyre's height over the ground when it touches, and the slack allowed, metres.
const RIDE: f32 = 0.31;
const CONTACT_SLACK: f32 = 0.12;
/// Ours: the mass flow made from a wheel's slip speed (m/s) in playback, by slip; the live payloads' mean mass for each
/// slip of the poses on the Tanner damage drive (gravel).
const SLIP_KEYS: [f32; 11] = [0.0, 0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 7.0, 10.0];
const SLIP_MASS: [f32; 11] = [0.0, 0.1, 0.16, 0.47, 1.7, 2.6, 4.3, 13.0, 22.0, 33.0, 68.0];

/// A wheel's slip speed, m/s, from the game's payload's mass flow: [`SLIP_MASS`] read backwards (its rubber is 0 to 1,
/// not a speed; on El Condor at most 0.001 while the mass reached 50 sliding).
pub(crate) fn slip_of_mass(mass: f32) -> f32 {
    table_lerp(&SLIP_MASS, &SLIP_KEYS, mass)
}

/// The piecewise-linear value of `vals` at `x` over `keys`, the last value past the last key.
pub(crate) fn table_lerp<const N: usize>(keys: &[f32; N], vals: &[f32; N], x: f32) -> f32 {
    for i in 1..N {
        if x <= keys[i] {
            let t = ((x - keys[i - 1]) / (keys[i] - keys[i - 1])).max(0.0);
            return (vals[i] - vals[i - 1]) * t + vals[i - 1];
        }
    }
    vals[N - 1]
}

/// Ours: half the contact patch's width, m, for the edges of a playback payload (the tyre marks' trail width).
const TYRE_HALF_WIDTH: f32 = 0.1;
/// Ours: the exhaust's particles per second at idle and at full throttle, where the frame has no `CSigExhaust`
/// (playback).
const EXHAUST_RATE: [f32; 2] = [6.0, 30.0];

/// Rain or snow and how much: the weather daemon's amount over 100 (`E25AppObj::M9b80`; light 0.5, heavy 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Precipitation {
    pub snow: bool,
    pub intensity: f32,
}

impl Precipitation {
    /// Light rain puts a quarter as much water in the air and on the glass as the
    /// usual squared rate. The wiper switch still reads the raw intensity.
    pub fn shower(self) -> f32 {
        if self.snow {
            self.intensity
        } else {
            let rate = self.intensity * self.intensity;
            if self.intensity <= crate::atmosphere::Rain::Light.intensity() {
                rate * 0.25
            } else {
                rate
            }
        }
    }

    /// The weather row's preset (weather ids 3, 4, 6 and 7: `lightrain`, `heavyrain`,
    /// `lightsnow`, `heavysnow`) gives rain or snow at amount 50 or 100. The wetness of the surfaces plays no part.
    pub fn of(section: Option<&str>) -> Option<Precipitation> {
        let (rain, snow) = crate::atmosphere::Rain::preset(section)?;
        Some(Precipitation { snow, intensity: rain.intensity() })
    }

    /// What falls: `chosen` (`Atmosphere::rain`: `--precipitation`, or our rule by the road's wetness,
    /// `Rain::of_weather`) where set, else the section's preset ([`Precipitation::of`]). `chosen` over the section's:
    /// its intensity, whatever the weather; snow where the section names it.
    pub fn resolve(chosen: Option<crate::atmosphere::Rain>, section: Option<&str>) -> Option<Precipitation> {
        let Some(rain) = chosen else { return Precipitation::of(section) };
        if rain == crate::atmosphere::Rain::None {
            return None;
        }
        let section = section.unwrap_or("").to_ascii_lowercase();
        let snow = section.contains("snow") && !section.contains("nosnow");
        Some(Precipitation { snow, intensity: rain.intensity() })
    }
}

/// One step's tyre payloads and particle events (`rbr_recording::particles`).
pub type Step = (Vec<TyreParticles>, Vec<Event>);

/// A wheel that fell on the ground (a recovery's car, ours): the playback frame, the wheel and the point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    pub frame: usize,
    pub wheel: usize,
    pub at: Vec3,
}

/// A fallen wheel throws its spray for this many frames, as with this mass flow (a spinning tyre's, [`SLIP_MASS`]).
const FALL_FRAMES: usize = 14;
const FALL_MASS: f32 = 60.0;

/// A stage's particles for a car.
pub struct Particles {
    pub sim: Simulation,
    ground: Option<Arc<Ground>>,
    precipitation: Option<Precipitation>,
    /// The wind of the stage's `track_w.ini`.
    wind: Wind,
    exhaust: Option<(usize, Vec3)>,
    /// The car's exhaust and engine points, model space.
    points: [Option<Vec3>; 2],
    car: CarEffects,
    damping: Damping,
    /// The game's own tyre payloads and events by step, for playback ([`sidecar`], [`Particles::set_recorded`]).
    recorded: HashMap<u32, Step>,
    /// Our tyre marks.
    pub tyre_marks: TyreMarks,
    /// The last frame followed, and the step it had.
    last: Option<(usize, u32)>,
    /// The tyre spray of every frame up to the last followed, for the car's dirt ([`crate::dirt`]).
    pub spray: Spray,
    /// Live tyre payloads and events, one step per frame, not followed yet.
    live: VecDeque<Step>,
    /// Whether the live process sends payloads (from its first PTC1 on).
    live_tyres: bool,
    /// The followed drive's step clock (the pose fallback's sample time and roll scale).
    clock: StepClock,
    eye: Vec3,
    /// The pools whose life the helicopter's `Activate` cut, and its dust to throw: frame, pool, point, velocity.
    rescue_pools: std::collections::HashSet<usize>,
    smoke: VecDeque<(usize, usize, Vec3, Vec3)>,
    /// The last wheels that fell ([`Particles::fall`]).
    falls: Vec<Fall>,
    /// The stage's track emitters (`.dls` table 4).
    track: TrackEmitters,
    /// The wheel spray's dust colour, which also tints the car's dirt ([`Drawn::load`] measures it).
    dust: [f32; 3],
    /// Our wheel spray ([`Particles::use_wheel_spray`]).
    wheel_spray: WheelSpray,
    /// Each wheel's water at the last frame ([`wheel_spray::water`]), for the sound.
    water: [wheel_spray::Water; 4],
    /// Each wheel's share in bushes at the last frame ([`crate::verge::brush`]), for the sound.
    brush: [f32; 4],
}

/// What [`Particles::load`] builds the particles for: the stage (`track-54_E`) and its `selection`, the
/// weather row, the car (its `Cars.ini` folder, for the exhaust), the rain chosen, and whether to read
/// the game's particle files (`retail`, the development A/B) instead of the built-in particles.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub retail: bool,
    pub stage: &'a str,
    pub selection: Selection,
    pub section: Option<&'a str>,
    pub car: Option<&'a str>,
    pub chosen: Option<crate::atmosphere::Rain>,
}

impl Particles {
    /// The particles of `stage` (`track-54_E`) for `selection`, the weather row `section` and the car
    /// `car` (its `Cars.ini` folder, for the exhaust), on the stage's collision ground `ground` when it is built
    /// ([`Stage::collision`](crate::stage::Stage::collision)). The wheel spray starts in a neutral dust and no
    /// puddles ([`Particles::use_wheel_spray`]).
    pub fn load(
        data: &Data,
        stage: &str,
        selection: Selection,
        section: Option<&str>,
        car: Option<&str>,
        chosen: Option<crate::atmosphere::Rain>,
        ground: Option<Arc<Ground>>,
    ) -> Particles {
        let mut sim = builtin::simulation();
        let maps = data.install().join("Maps");
        let ground = ground.or_else(|| load_ground(&maps, stage, selection).map(Arc::new));
        let precipitation = Precipitation::resolve(chosen, section);
        let weather = TrackWeather::load(sky_map(stage).unwrap_or(rbr_btb::stage::SKY_MAP));
        let points = ["Point_exhaust1", "Point_engine"].map(|name| car.and_then(|car| car_point(data, car, name)));
        let exhaust = sim.find("g_exhaust_emitter").zip(points[0]);
        let track = std::fs::read(stage_files::file_in(&maps, stage, "dls"))
            .ok()
            .and_then(|bytes| rbr_formats::dls::parse(&bytes).ok().map(|dls| TrackEmitters::new(&dls, &mut sim)))
            .unwrap_or_default();
        let car_effects = CarEffects::new(&mut sim);
        let damping = Damping::new(&sim);
        let wheel_spray = WheelSpray::new(&mut sim, wheel_spray::NEUTRAL_DUST, None, false);
        eprintln!(
            "particles: {} emitters ({} slots), {:?}, ground {}",
            sim.pools.len(),
            sim.capacity(),
            precipitation,
            if ground.is_some() { "loaded" } else { "missing" },
        );
        Particles {
            sim,
            ground,
            precipitation,
            wind: Wind::new(weather, 0x5eed_0013),
            exhaust,
            points,
            car: car_effects,
            damping,
            recorded: HashMap::new(),
            tyre_marks: TyreMarks::new(),
            last: None,
            spray: Spray::default(),
            live: VecDeque::new(),
            live_tyres: false,
            clock: StepClock::default(),
            eye: Vec3::ZERO,
            rescue_pools: Default::default(),
            smoke: VecDeque::new(),
            falls: Vec::new(),
            track,
            dust: wheel_spray::NEUTRAL_DUST,
            wheel_spray,
            water: Default::default(),
            brush: [0.0; 4],
        }
    }

    /// Each wheel's standing water and ground at the last frame ([`wheel_spray::water`]).
    pub fn wheel_water(&self) -> [wheel_spray::Water; 4] {
        self.water
    }

    /// Each wheel's share in bushes at the last frame ([`crate::verge::brush`]).
    pub fn wheel_brush(&self) -> [f32; 4] {
        self.brush
    }

    /// The wheel spray's dust colour ([`wheel_spray::dust`]).
    pub fn dust(&self) -> [f32; 3] {
        self.dust
    }

    /// The wheel spray's dry-dust emission since the last call, drained, for the volumetric fog's dust trail
    /// ([`WheelSpray::take_births`](wheel_spray::WheelSpray::take_births)).
    pub(crate) fn take_dust_births(&mut self) -> Vec<crate::volumetrics::dust::DustBirth> {
        self.wheel_spray.take_births()
    }

    /// The weather's rain or snow.
    pub fn precipitation(&self) -> Option<Precipitation> {
        self.precipitation
    }

    /// The game's own tyre payloads and events of the drive by step, for playback ([`sidecar::events`]).
    pub fn set_recorded(&mut self, recorded: HashMap<u32, Step>) {
        self.recorded = recorded;
        self.last = None;
    }

    /// Rebuilds the wheel spray in the measured dust ([`Particles::dust`]); `map` the water map whose puddles the
    /// renderer draws, `film` its wet tarmac. Nothing was emitted yet.
    pub fn use_wheel_spray(&mut self, map: Option<std::sync::Arc<rerbr_water::Field>>, film: bool) {
        self.wheel_spray = WheelSpray::new(&mut self.sim, self.dust, map, film);
    }

    /// Queues the live process's tyre payloads and events, one step per frame it sent
    /// ([`crate::live::Live::take_tyres`]).
    pub fn take_live(&mut self, steps: Vec<Step>) {
        for step in steps {
            self.live_tyres |= !step.0.is_empty();
            self.live.push_back(step);
        }
    }

    /// Follows the drive to its current frame: each frame since the last followed is one game frame of emission and
    /// motion, of its payload periods' time (a late live answer stands for several, as the game's frame takes all the
    /// wall time since the last). A jump back or far ahead starts over [`WARM_UP`] frames before the current one. `eye`
    /// is the camera, stage space (the chimneys smoke within reach of it).
    pub fn follow(&mut self, playback: &Playback, eye: Vec3) {
        let samples = playback.samples();
        let index = playback.index();
        self.clock = playback.step_clock();
        let eye = Vec3::new(eye.x, eye.z, eye.y);
        let first = match self.last {
            Some((last, step)) if last <= index && index - last <= WARM_UP && samples[last].step == step => last + 1,
            _ => {
                self.sim.clear();
                self.car.reset();
                self.wheel_spray.clear();
                self.tyre_marks.reset();
                self.track.warm(&mut self.sim, eye, STEP * 10.0);
                self.eye = eye;
                let first = index.saturating_sub(WARM_UP);
                self.spray_before(samples, first);
                first
            }
        };
        // Live payloads belong to the newest frames; older ones were for frames already followed or skipped.
        while self.live.len() > index + 1 - first {
            self.live.pop_front();
        }
        let frames = (index + 1 - first) as f32;
        for i in first..=index {
            // The camera moved once over the frames since the last draw: spread its motion over them.
            let eye_now = self.eye.lerp(eye, (i + 1 - first) as f32 / frames);
            let live = self.live.pop_front();
            // The physical car sends no tyre payloads (the poses make them) but its rims on the ground: take them from
            // a live step the payloads' rule drops.
            let rims = match &live {
                Some((_, events)) if !self.live_tyres => {
                    events.iter().filter(|e| matches!(e, Event::Rim(_))).copied().collect()
                }
                _ => Vec::new(),
            };
            let live = live.filter(|_| self.live_tyres);
            let step = live.or_else(|| self.recorded.get(&samples[i].step).cloned());
            let previous = i.checked_sub(1).map(|p| &samples[p]);
            self.throw_smoke(i);
            let dt = STEP * playback.periods(i) as f32;
            // A recovery's car is not where the physics' is, whose wheels and knocks throw nothing up then.
            let (step, model) = match playback.staged() {
                Some(car) => (Some((self.fallen(i), Vec::new())), playback.model_to_physics(&car)),
                None => (step, playback.model_to_physics(&samples[i].car)),
            };
            let spray = self.frame(&samples[i], previous, step, rims, model, eye_now, dt);
            self.spray.record(i, samples[i].step, spray);
        }
        self.eye = eye;
        self.last = Some((index, samples[index].step));
    }

    /// The spray of the frames before `first` that the warm-up skips: the recorded payloads, else the poses'.
    fn spray_before(&mut self, samples: &[Sample], first: usize) {
        for i in 0..first {
            if self.spray.knows(i, samples[i].step) {
                continue;
            }
            let payloads = match self.recorded.get(&samples[i].step) {
                Some((payloads, _)) => payloads.clone(),
                None => self.payloads_from_poses(&samples[i], i.checked_sub(1).map(|p| &samples[p])),
            };
            self.spray.record(i, samples[i].step, dirt::frame_spray(payloads.iter().map(|p| (p.surface(), p.mass))));
        }
    }

    /// One frame of `dt` seconds: the tyres, the car's events, the exhaust, then the motion. `step` is the
    /// game's own payloads and events (live, or recorded), else they come from the poses. Gives the payloads' summed
    /// mass and what they throw at the windscreen ([`dirt::frame_spray`], with the splats over the bonnet). A frame of several periods has each wheel's last payload (the standalone's), which emits for all of them.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        sample: &Sample,
        previous: Option<&Sample>,
        step: Option<Step>,
        rims: Vec<Event>,
        model: Mat4,
        eye: Vec3,
        dt: f32,
    ) -> (f32, Thrown) {
        let car_velocity = Vec3::from(sample.car.velocity);
        let pose = car::Pose {
            velocity: car_velocity,
            up: Vec3::from(sample.car.rotate([0.0, 0.0, 1.0])),
            side: Vec3::from(sample.car.rotate([1.0, 0.0, 0.0])),
            exhaust: self.points[0].map(|p| model.transform_point3(p)),
            engine: self.points[1].map(|p| model.transform_point3(p)),
        };
        let from_game = step.is_some();
        let (payloads, events) = match step {
            Some(step) => step,
            None => (self.payloads_from_poses(sample, previous), self.events_from_poses(sample, previous)),
        };
        for p in &payloads {
            self.car.tyre_water(p.splash);
        }
        self.brush = crate::verge::brush(&payloads);
        let exhausts = events.iter().filter(|e| matches!(e, Event::Exhaust { .. })).count();
        for event in events.into_iter().chain(rims) {
            if let Event::Rim(grind) = &event {
                self.car.rim(&mut self.sim, grind, dt);
            }
            self.event(event, &pose);
        }
        self.car.step(&mut self.sim, &pose, dt);
        self.tyre_marks.step(&payloads, from_game);
        let splats = self.wheel_spray.feed(&mut self.sim, &payloads, &pose, dt, from_game);
        self.water = self.wheel_spray.water();
        if let (Some((pool, point)), 0) = (self.exhaust, exhausts) {
            let at = model.transform_point3(point);
            let throttle = sample.control[0].clamp(0.0, 1.0);
            let rate = EXHAUST_RATE[0] + (EXHAUST_RATE[1] - EXHAUST_RATE[0]) * throttle;
            let back = model.transform_vector3(Vec3::new(0.0, 0.0, 1.0)).normalize_or_zero();
            self.sim.emit(pool, at, at, car_velocity * 0.8 + back, rate * dt, f32::MIN);
        }
        self.sim.wind = self.wind.step(dt);
        self.track.step(&mut self.sim, eye, dt);
        self.sim.step(dt);
        let (mass, thrown) = dirt::frame_spray(payloads.iter().map(|p| (p.surface(), p.mass)));
        (mass, Thrown { bow: splats, ..thrown })
    }

    /// The rescue helicopter's dust (`CRescueHelicopter::Burst`, [`crate::rescue::Helicopter::take_smoke`]):
    /// one particle of `emitter` at each point (physics axes) with its velocity, thrown when [`Particles::follow`]
    /// steps the playback frame given with it. `Activate` cut the emitter's particle life to a fifth
    /// ([`crate::rescue::dust::SMOKE_LIFE`]) and set its intermediate alpha by rally; here on its first throw.
    pub fn rescue_smoke(&mut self, smoke: crate::rescue::dust::Smoke, particles: Vec<crate::rescue::dust::Thrown>) {
        let Some(pool) = self.sim.find(smoke.emitter) else { return };
        if self.rescue_pools.insert(pool) {
            let look = &mut self.sim.pools[pool].def.look;
            look.life *= crate::rescue::dust::SMOKE_LIFE;
            look.colors[1][3] = smoke.mid_alpha;
        }
        self.smoke.extend(particles.into_iter().map(|(frame, at, velocity)| (frame, pool, at, velocity)));
    }

    /// Takes the `falls` of a recovery's car, whose dust [`Particles::follow`] throws.
    pub fn fall(&mut self, falls: Vec<Fall>) {
        if !falls.is_empty() {
            self.falls = falls;
        }
    }

    /// The payloads of the wheels that fell just before playback frame `frame`.
    fn fallen(&self, frame: usize) -> Vec<TyreParticles> {
        let now = self.falls.iter().filter(|fall| (fall.frame..fall.frame + FALL_FRAMES).contains(&frame));
        now.map(|fall| {
            let surface = self.ground.as_ref().and_then(|g| g.below((fall.at + Vec3::Z * 0.3).to_array()));
            let surface = surface.map_or(0, |hit| hit.surface);
            TyreParticles {
                wheel: fall.wheel as u32,
                edges: [-1.0, 1.0].map(|way| (fall.at + Vec3::X * TYRE_HALF_WIDTH * way).to_array()),
                mass: FALL_MASS,
                surfaces: [surface, surface],
                contact: true,
                ..TyreParticles::default()
            }
        })
        .collect()
    }

    /// The helicopter's dust of playback frame `frame` (the older is dropped).
    fn throw_smoke(&mut self, frame: usize) {
        while let Some(&(at_frame, pool, at, velocity)) = self.smoke.front() {
            if at_frame > frame {
                break;
            }
            self.smoke.pop_front();
            if at_frame == frame {
                self.sim.emit(pool, at, at, velocity, 1.0, f32::MIN);
            }
        }
    }

    /// One of the car's particle events.
    fn event(&mut self, event: Event, pose: &car::Pose) {
        match event {
            Event::CarDamage(CarDamage { kind, force, at, .. }) => {
                let at = Vec3::from(at);
                let floor = self.ground.as_ref().and_then(|g| g.below(at.to_array())).map_or(at.z - 0.5, |h| h.z);
                self.car.damage(&mut self.sim, kind, force, at, pose, floor);
            }
            Event::Damping { penetration, material, at, push } => {
                self.damping.event(&mut self.sim, penetration, material, Vec3::from(at), Vec3::from(push))
            }
            Event::EngineFire(level) => self.car.engine_fire(level),
            Event::EngineNoise { misfire, steam } => self.car.engine_noise(&mut self.sim, misfire, steam, pose),
            Event::Exhaust { flow, broken } => self.car.exhaust(&mut self.sim, flow, broken, pose),
            // The rim's sparks need the frame's time ([`Particles::frame`]).
            Event::Lights { .. } | Event::Rim(_) => {}
        }
    }

    /// The impacts guessed from the recorded speeds (ours, [`car::impact_from_speeds`]): playback has no damage
    /// events.
    fn events_from_poses(&self, sample: &Sample, previous: Option<&Sample>) -> Vec<Event> {
        let Some(previous) = previous else { return Vec::new() };
        let (before, after) = (Vec3::from(previous.car.velocity), Vec3::from(sample.car.velocity));
        car::impact_from_speeds(Vec3::from(sample.car.position), before, after)
            .map(|(force, at)| Event::CarDamage(CarDamage { code: 0, kind: 2, index: 0, force, at: at.to_array() }))
            .into_iter()
            .collect()
    }

    /// The wheels' tyre values made from the recorded poses (ours): the patch under the wheel's anchor, the surface
    /// there ([`Ground`]), the contact by the anchor's height over it, and a mass flow from the slip speed: the wheel's
    /// ground speed against its rolling speed (the recorded roll's rate) and its sideways speed. The slip also stands
    /// for the rubber the tyre marks take (ours: depth and dirt are 0, the poses hold neither). The drive's clock
    /// times the samples, and on 1.02's the roll runs [`ROLL_PER_METRE`].
    pub fn payloads_from_poses(&self, sample: &Sample, previous: Option<&Sample>) -> Vec<TyreParticles> {
        let clock = self.clock;
        let radians = clock.step != StepClock::default().step;
        let seconds = match previous {
            Some(p) if radians => sample.step.saturating_sub(p.step).max(1) as f32 * clock.step,
            _ => STEP,
        };
        let car = &sample.car;
        let car_velocity = Vec3::from(car.velocity);
        let forward = Vec3::from(car.forward());
        let side = Vec3::from(car.rotate([1.0, 0.0, 0.0]));
        (0..4)
            .map(|k| {
                let anchor = Vec3::from(car.to_world(sample.wheels[k].anchor));
                let hit = self.ground.as_ref().and_then(|g| g.below(anchor.to_array()));
                let (ground_z, surface) = hit.map_or((anchor.z - RIDE, 0), |h| (h.z, h.surface));
                let contact = anchor.z - ground_z < RIDE + CONTACT_SLACK;
                let rolling = previous.map_or(0.0, |p| {
                    let d = sample.wheels[k].roll - p.wheels[k].roll;
                    // The roll wraps at 20 pi.
                    let d = (d + 10.0 * std::f32::consts::PI).rem_euclid(20.0 * std::f32::consts::PI)
                        - 10.0 * std::f32::consts::PI;
                    match radians {
                        true => d / seconds * (anchor.z - ground_z).clamp(0.15, 0.5),
                        false => d / seconds / ROLL_PER_METRE,
                    }
                });
                let along = car_velocity.dot(forward);
                let slip = Vec3::new(along.abs() - rolling.abs(), car_velocity.dot(side), 0.0).length();
                let at = Vec3::new(anchor.x, anchor.y, ground_z);
                // The live payload's velocity is the patch's (within a few cm/s on tanner-damage): the anchor's.
                let velocity = previous
                    .map_or(car_velocity, |p| (anchor - Vec3::from(p.car.to_world(p.wheels[k].anchor))) / seconds);
                let across = Vec3::new(side.x, side.y, 0.0).normalize_or_zero() * TYRE_HALF_WIDTH;
                TyreParticles {
                    wheel: k as u32,
                    edges: [(at - across).to_array(), (at + across).to_array()],
                    velocity: velocity.to_array(),
                    rubber: if contact { slip } else { 0.0 },
                    mass: if contact { table_lerp(&SLIP_KEYS, &SLIP_MASS, slip) } else { 0.0 },
                    surfaces: [surface, surface],
                    contact,
                    ..TyreParticles::default()
                }
            })
            .collect()
    }
}

/// A stage's particles with their sprites, as the viewer draws them.
pub struct Drawn {
    pub particles: Particles,
    pub sprites: gpu::Sprites,
    /// The same surface lookup as the stage markings, including the dry fallback for missing weather entries.
    pub snow_ground: Option<Arc<Ground>>,
}

impl Drawn {
    /// The particles of `stage` for `car` (on its [`Stage::collision`] when built), in the stage's measured dust;
    /// `puddles` when the renderer draws them (and the wet film on a wet stage).
    pub fn load(data: &Data, stage: &Stage, car: Option<&str>, puddles: bool) -> Drawn {
        let section = stage.atmosphere.section.as_deref();
        let (chosen, ground) = (stage.atmosphere.rain, stage.collision.clone());
        let mut particles = Particles::load(data, &stage.name, stage.selection, section, car, chosen, ground);
        // The dust by the kind of surface, which a weather without its own `.mat` entry takes from the dry one.
        let maps = data.install().join("Maps");
        let ground = crate::stage::marking(particles.ground.as_ref(), &maps, &stage.name, stage.selection);
        if let Some(ground) = &ground {
            particles.dust = wheel_spray::dust::of_stage(stage, ground);
        }
        // Assume loose powder on snow stages unless rain has wetted it. The paths check the actual surface.
        let snow_ground = ground.filter(|_| {
            // Experimental comparison. Keep the tyres' clumps in both views.
            std::env::var_os("RERBR_SPINDRIFT").is_none_or(|v| v != "0")
                && (stage.snow_ground || crate::skylight::snowy(&stage.atmosphere))
                && particles.precipitation().is_none_or(|p| p.snow || p.intensity == 0.0)
        });
        let map = stage.water.clone().filter(|_| puddles);
        particles.use_wheel_spray(map, puddles && matches!(stage.selection.weather, crate::stage::Weather::Wet));
        let mut sprites = gpu::Sprites::default();
        for (id, rgba) in wheel_spray::sprites::all() {
            sprites.insert(id, rgba);
        }
        Drawn { particles, sprites, snow_ground }
    }

    /// Follows the drive to its current frame (with the live process's tyre payloads) and gives `renderer` the work
    /// queued for the GPU and the view `view_projection` the billboards face.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        playback: &Playback,
        live: Option<&mut Live>,
        view_projection: Mat4,
    ) {
        if let Some(live) = live {
            self.particles.take_live(live.take_tyres());
        }
        let started = std::time::Instant::now();
        let from = self.particles.last.map_or(0, |(last, _)| last);
        self.particles.follow(playback, crate::camera::eye(view_projection));
        renderer.set_clumps(&self.particles.wheel_spray.clumps);
        renderer.set_tyre_marks(&self.particles.tyre_marks.quads());
        let followed = started.elapsed();
        let work = self.particles.sim.take(|id| self.sprites.layer(id));
        let (births, steps) = (work.births.len(), work.steps.len());
        renderer.set_particles(&self.sprites, work, facing(view_projection));
        if std::env::var_os("RBR_PARTICLES_TIMING").is_some() {
            let frames = playback.index().abs_diff(from).min(WARM_UP);
            eprintln!(
                "particles: {frames} frames followed in {followed:?} ({births} births, {steps} steps queued in {:?})",
                started.elapsed() - followed
            );
        }
        renderer.set_car_dirt(self.particles.spray.car(playback.index(), self.particles.dust));
    }

    /// Faces the billboards to `view_projection` (each of a triple screen's views its own, after [`Drawn::draw`]
    /// followed the drive).
    pub fn view(&self, renderer: &mut Renderer, view_projection: Mat4) {
        renderer.set_particles(&self.sprites, sim::Work::default(), facing(view_projection));
    }
}

/// The camera a view-projection looks from: its eye, and its right and up axes from the matrix's first two rows, less
/// their share along the view's axis (the fourth row) that an off-axis view (a triple screen's side) adds.
pub fn facing(view_projection: Mat4) -> Facing {
    let forward = view_projection.row(3).truncate().normalize_or_zero();
    let row = |i: usize| {
        let row = view_projection.row(i).truncate();
        (row - forward * row.dot(forward)).normalize_or_zero()
    };
    Facing { eye: crate::camera::eye(view_projection), right: row(0), up: row(1) }
}

/// The stage's ground for playback: its `.col` and `.mat` for the selection's wear and weather.
pub(crate) fn load_ground(maps: &Path, stage: &str, selection: Selection) -> Option<Ground> {
    let col = col::parse(&std::fs::read(stage_files::file_in(maps, stage, "col")).ok()?).ok()?;
    let mat = mat::parse(&std::fs::read(stage_files::file_in(maps, stage, "mat")).ok()?).ok()?;
    Some(Ground::new(&col, &mat, selection.wear.as_str(), selection.weather.as_str()))
}

/// The game's lamps in a drive's recorded events ([`sidecar::events`]), by step: the light system's state the recording
/// itself lacks (the reverse switch, lamp damage).
pub fn recorded_lamps(recorded: &HashMap<u32, Step>) -> std::collections::BTreeMap<u32, crate::lights::Lamps> {
    let mut out = std::collections::BTreeMap::new();
    for (&step, (_, events)) in recorded {
        if let Some(lamps) = events.iter().rev().find_map(|e| match *e {
            Event::Lights { switches, master, lamps } => Some(crate::lights::Lamps { switches, master, lamps }),
            _ => None,
        }) {
            out.insert(step, lamps);
        }
    }
    out
}

/// The game's own tyre payloads and particle events of a drive, by step: a file of `u32 step, u32 length` then that
/// step's PTC1 and PEV1 records (`rbr-standalone --events-out`, [`sidecar`]).
fn load_events(path: &Path) -> Result<HashMap<u32, Step>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = HashMap::new();
    let mut at = 0;
    let word = |at: usize| rbr_formats::le::u32_at(&bytes, at);
    while let (Some(step), Some(length)) = (word(at), word(at + 4)) {
        let body = bytes.get(at + 8..at + 8 + length as usize).ok_or("a truncated step")?;
        let records =
            Records::read(&mut &[body, &SCN1].concat()[..]).map_err(|e| format!("{}: {e}", path.display()))?;
        let tyres = records.get::<TyrePayloads>()?.unwrap_or_default().tyres();
        out.insert(step, (tyres, records.get::<Events>()?.unwrap_or_default().known()));
        at += 8 + length as usize;
    }
    Ok(out)
}

/// A point of the car (`[<name>] Pos` of its `.ini`: `Point_exhaust1`, `Point_engine`), model space.
fn car_point(data: &Data, car: &str, name: &str) -> Option<Vec3> {
    let folder = data.install().join("Cars").join(car);
    std::fs::read_dir(&folder).ok()?.filter_map(Result::ok).find_map(|entry| {
        let path = entry.path();
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini")) {
            return None;
        }
        rbr_formats::cars::point(&String::from_utf8_lossy(&std::fs::read(&path).ok()?), name).map(Vec3::from)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Weather;

    #[test]
    fn drizzle_is_sparse_without_changing_snow_or_heavier_rain() {
        let shower = |intensity| Precipitation { snow: false, intensity }.shower();
        assert_eq!([0.0, 0.5, 0.75, 1.0].map(shower), [0.0, 0.0625, 0.5625, 1.0]);
        assert_eq!(Precipitation { snow: true, intensity: 0.5 }.shower(), 0.5);
    }

    #[test]
    fn precipitation_by_preset() {
        let heavy_rain = Some(Precipitation { snow: false, intensity: 1.0 });
        assert_eq!(Precipitation::of(Some("41O_M_heavyrain_heavycloud")), heavy_rain);
        assert_eq!(Precipitation::of(Some("54E_hazy_clear")), None);
        assert_eq!(
            Precipitation::of(Some("13O_E_lightsnow_heavycloud")),
            Some(Precipitation { snow: true, intensity: 0.5 })
        );
        assert_eq!(Precipitation::of(Some("61_lightrain")).map(|p| p.snow), Some(false));
        assert_eq!(Precipitation::of(Some("5O_N_norain_lightcloud")), None);
        assert_eq!(Precipitation::of(None), None);
    }

    /// The particles load with no install at all: an empty folder as the game data.
    #[test]
    fn particles_load_with_no_install() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("rerbr-particles-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Cars").join("TESTCAR")).unwrap();
        let mut ini = std::fs::File::create(dir.join("Cars").join("TESTCAR").join("testcar.ini")).unwrap();
        writeln!(ini, "[Point_exhaust1]\nPos = 0.0 0.5 1.0\n[Point_engine]\nPos = 0.0 0.0 0.5").unwrap();
        let data = Data::new(&dir, None);
        // Heavy rain on a tarmac stage with the car: exhaust.
        let rain = Particles::load(
            &data,
            "track-41_M",
            Selection::default(),
            Some("41O_M_heavyrain_heavycloud"),
            Some("TESTCAR"),
            None,
            None,
        );
        assert!(rain.exhaust.is_some(), "the car's Point_exhaust1");
        assert_eq!(rain.precipitation(), Some(Precipitation { snow: false, intensity: 1.0 }));
        // Snow without a car: no exhaust.
        let snow = Particles::load(
            &data,
            "track-41_M",
            Selection::default(),
            Some("13O_E_lightsnow_heavycloud"),
            None,
            None,
            None,
        );
        assert!(snow.exhaust.is_none(), "no car, no exhaust point");
        assert_eq!(snow.precipitation(), Some(Precipitation { snow: true, intensity: 0.5 }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn precipitation_by_the_road_s_wetness() {
        use crate::atmosphere::Rain;
        let wet = |section| Precipitation::resolve(Some(Rain::of_weather(Some(section), Weather::Wet)), Some(section));
        let rain = |intensity| Some(Precipitation { snow: false, intensity });
        assert_eq!(wet("41O_M_heavyrain_heavycloud"), rain(1.0));
        assert_eq!(wet("61_lightrain"), rain(0.5));
        assert_eq!(wet("54E_hazy_clear"), rain(0.75));
        assert_eq!(wet("13O_lightsnow").map(|p| p.snow), Some(true));
        assert_eq!(Rain::of_weather(Some("54E_heavyrain"), Weather::Damp), Rain::None);
        assert_eq!(Rain::of_weather(Some("54E_heavyrain"), Weather::Dry), Rain::None);
        // `--precipitation` over the section's preset; without it the preset's.
        assert_eq!(Precipitation::resolve(Some(Rain::None), Some("54E_heavyrain")), None);
        assert_eq!(Precipitation::resolve(None, Some("54E_heavyrain")), rain(1.0));
    }
}
