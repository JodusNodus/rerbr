//! ReRBR gameplay sound (`notes/sound.md`) in two layers.
//!
//! - pure models that turn one physics step's inputs (`rbr_recording::sound`, the car among them) into voice commands
//!   ([`voice`]): the engine's bank ([`fmod`]: the car's own or a default one, [`default_bank`]), the gear and diff
//!   whine, the turbo and the blow-off valve ([`car`]), the tyres' squeal, water, stones and off-road rattles ([`tyre`]), the
//!   impacts ([`impact`]), the tyres on grass and the vegetation against the body (ours, [`verge`]), the
//!   suspension's squeaks and knocks ([`suspension`]), the broken driveshaft's clunks ([`driveshaft`]), the exhaust
//!   pops, bangs and the engine fire ([`exhaust`]), the co-driver's countdown and damage calls ([`codriver`]) and
//!   a co-driver pack's pace notes ([`custom_codriver`]), the wind, birds, siren and rain around the car
//!   ([`world`]), the rescue helicopter, bird hit and rally incident ([`scripted`]), and the car as a rally car
//!   sounds from its seat ([`cabin`]); [`Models`] runs them all on one step's [`Inputs`] and the camera's [`Scene`];
//! - the backend: the [`mixer`] plays the commands (the engine's bank, loops, one-shots, the in-car low-pass, the car
//!   voices' distance from the camera) into stereo frames, and [`device`] sends them to the audio output through
//!   cpal.
//!
//! Every sample is our own ([`data::CarBank`]), but for the rally school's speech, a car's FMOD bank and a co-driver
//! pack, which the player installs. The extras ([`extras`], the sounds 1.02 has no voice for, one table) are played by
//! the cues ([`cues`], pure rules per part of the drive), which read the step and the frame's [`Context`]
//! ([`context`]: what the host sees of the car and the stage, set once a frame with [`Player::set_context`]).
//!
//! When a sound plays began as NGP 7.4.778's: the models take NGP's patches of the 1.02 sound code: the whine caps from
//! NGP.dll ([`car`], [`exhaust`]), the tyres' second surface, road list and skid threshold ([`tyre::wheel`]), the max
//! distances NGP's fix of `E30DXSound` +0x74 gives (1.02's sets the min: `world::DEFAULT_MAX_DISTANCE`), and the
//! damper's and the fire's damage calls the right way round.
//!
//! [`Player`] puts them together for a live drive; the `rbr-sound` binary renders a recorded drive to a WAV. The
//! menus' music and service park ambience are [`menu`], with their own mixer and player.

mod audition;
pub mod cabin;
pub mod car;
pub mod codriver;
pub mod context;
pub mod cues;
pub mod custom_codriver;
pub mod data;
pub mod default_bank;
pub mod device;
pub mod driveshaft;
pub mod effects;
pub mod exhaust;
pub mod extras;
mod flat;
pub mod fmod;
mod grind;
pub mod impact;
pub mod loop_bank;
mod mechanical;
pub mod menu;
pub mod mixer;
pub mod places;
mod posted;
pub mod preview;
pub mod reflections;
mod rng;
pub mod scripted;
pub mod suspension;
pub mod tyre;
pub mod verge;
pub mod voice;
pub mod volumes;
pub mod world;

use std::sync::{Arc, Mutex};

use rbr_formats::data::Data;
pub use rbr_recording::car::CarState;
pub use rbr_recording::sound::Inputs;

use crate::audition::{Audition, Recent};
use crate::car::Car;
use crate::codriver::CoDriver;
pub use crate::context::Context;
use crate::cues::Cues;
use crate::custom_codriver::CustomCoDriver;
use crate::data::CarBank;
use crate::driveshaft::DriveShafts;
use crate::effects::Effects;
use crate::exhaust::Exhaust;
use crate::flat::Flats;
use crate::fmod::FmodCar;
pub use crate::grind::Grind;
use crate::impact::Impacts;
use crate::mixer::stage::Stage;
use crate::mixer::{Listening, Mixer};
use crate::places::{Placer, Points};
use crate::posted::Fed;
use crate::rng::Rng;
pub use crate::scripted::Events;
use crate::scripted::Scripted;
use crate::suspension::Suspension;
use crate::tyre::Tyres;
use crate::verge::Verges;
use crate::voice::Command;
pub use crate::volumes::{Lever, Volumes};
use crate::world::World;
pub use crate::world::{Scene, Sky, Sphere};

/// The physics step, seconds.
const STEP: f32 = rbr_recording::STEP_SECONDS;
/// The pause after each word while the race clock is not running (`E31Speech::Vf08` 0x4d2e30: 0x7354e8 when the
/// HUD's +0x140 is at most 0), seconds.
const SPEECH_GAP: f32 = 0.371_519_27;

/// NGP's code for a damage call of the damper or the fire handler: its patches of the two pushes (0x4ae2eb in the
/// damper handler, 0x4ae3c0 in the fire handler; read in the `ngp-c6-bis` snapshots) swap 1.02's 7 and 6, so the
/// broken damper says `sus_broke` and the fire `weve_got_fire`.
fn ngp_call(code: u32) -> u32 {
    match code {
        suspension::BROKEN_CALL => exhaust::FIRE_CALL,
        exhaust::FIRE_CALL => suspension::BROKEN_CALL,
        other => other,
    }
}

/// Every model of the gameplay sound, stepped together.
pub struct Models {
    pub car: Car,
    pub tyres: Tyres,
    /// The tyres on grass and the vegetation against the body (ours, [`verge`]).
    pub verges: Verges,
    pub impacts: Impacts,
    pub suspension: Suspension,
    pub drive_shafts: DriveShafts,
    pub exhaust: Exhaust,
    pub codriver: CoDriver,
    /// The co-driver pack calling the notes (the countdown and damage calls are `codriver`'s); none: no notes said.
    pub custom: Option<CustomCoDriver>,
    pub world: World,
    pub scripted: Scripted,
    pub effects: Effects,
    /// The engine: the car's FMOD bank, or the default one for its engine ([`default_bank`]).
    pub fmod: FmodCar,
    /// The extras' cues (ours, [`cues`]).
    cues: Cues,
    idle: cabin::idle::Idle,
    flats: Flats,
    /// The car's engine by its spec, whose limiter the rally cabin's sound has; `None` without one.
    pub engine: Option<default_bank::EngineParams>,
    /// The frame's context ([`Models::set_context`]).
    context: Context,
    /// The random numbers the models pick with (ours; the original uses the CRT `rand()`).
    rng: Rng,
    /// The part of a game frame ([`tyre::FRAME_RATE`]) not yet run.
    frame: f32,
    /// Where on the car its sounds come from.
    placer: Placer,
    /// The camera's position at the last step, and its velocity from it (for the Doppler shift).
    listener: Option<[f32; 3]>,
    listener_velocity: [f32; 3],
}

impl Models {
    /// The models of a car with the engine `fmod` on a stage with weather `sky` and table-6 spheres `spheres`.
    pub fn new(bank: &CarBank, fmod: FmodCar, sky: Sky, spheres: Vec<Sphere>) -> Models {
        Models {
            car: Car::default(),
            tyres: Tyres::new(bank.grus.len()),
            verges: Verges::default(),
            impacts: Impacts::new(std::array::from_fn(|k| bank.crash[k].len())),
            suspension: Suspension::new([bank.squeaks.len(), bank.bottomings.len(), bank.ranged.len()]),
            drive_shafts: DriveShafts::new(bank.drive_shafts.len()),
            exhaust: Exhaust::new([bank.exhaust_pops.len(), bank.pops.len(), bank.bangs.len()]),
            codriver: CoDriver::default(),
            custom: None,
            world: World::new(sky, spheres),
            scripted: Scripted::default(),
            effects: Effects::new(bank.dog_rings.len()),
            fmod,
            cues: Cues::default(),
            flats: Flats::default(),
            idle: cabin::idle::Idle::default(),
            engine: None,
            context: Context::default(),
            rng: Rng::new(0x51d2),
            frame: 0.0,
            placer: Placer::default(),
            listener: None,
            listener_velocity: [0.0; 3],
        }
    }

    /// The car and the stage as the host sees them at a frame ([`Context`]): the water, the glass and the verge
    /// go to their models, as a new frame's; the cues read the rest.
    pub fn set_context(&mut self, mut context: Context) {
        self.tyres.set_water(context.water);
        self.effects.set_glass(context.glass.take());
        self.verges.set(context.verge);
        self.world.birdless = context.birdless;
        self.context = context;
    }

    /// Where the car's model has its engine and exhaust ([`places`]).
    pub fn set_points(&mut self, points: Points) {
        self.placer = Placer::new(points);
    }

    /// The commands for one step's inputs, with the camera and the car at `scene`.
    pub fn step(&mut self, inputs: &Inputs, scene: &Scene) -> Vec<Command> {
        self.listener_velocity = world::listener_velocity(self.listener.replace(scene.listener), scene.listener, STEP);
        let scene = &Scene { listener_velocity: self.listener_velocity, ..*scene };
        let car = &inputs.car;
        let inside = scene.inside;
        let rng = &mut self.rng;
        // The world first: its listener command places the car voices that follow.
        let mut out = self.world.step(scene, STEP, || rng.rand());
        self.placer.layout(scene, &car.wheels);
        out.push(Command::Places(self.placer.step(scene, &inputs.impacts)));
        // A game frame in this step (at most one: a step is shorter than a frame).
        self.frame += STEP * tyre::FRAME_RATE;
        let frame = self.frame >= 1.0;
        if frame {
            self.frame -= 1.0;
        }
        self.car.gear_click = self.fmod.gear_click();
        out.extend(self.car.step(car, inside, frame));
        out.push(Command::Roadside(scene.roadside));
        let car_distance = (0..3).map(|i| (scene.car[i] - scene.listener[i]).powi(2)).sum::<f32>().sqrt();
        out.extend(self.tyres.step(
            &car.wheels,
            &inputs.splash,
            car.speed,
            STEP,
            (car_distance, scene.listener),
            || rng.rand(),
        ));
        let side = |at| world::pan(scene.listener, scene.right, at);
        out.extend(self.verges.step(car.speed, STEP, side));
        out.extend(self.impacts.step(&inputs.impacts, car.speed, self.tyres.slide(), side, || rng.rand()));
        let wheels = car.wheels.map(|wheel| cues::distance(wheel.at, scene.listener));
        let (suspension, mut calls) = self.suspension.step(car, inside, wheels, STEP, || rng.rand());
        if frame {
            out.extend(self.drive_shafts.frame(car, wheels, 1.0 / tyre::FRAME_RATE, || rng.rand()));
        }
        let (exhaust, fire) = self.exhaust.step(car, inputs.signals.fires, STEP, || rng.rand());
        out.extend(suspension.into_iter().chain(exhaust));
        let stopped = car::engine_stopped(&car.engine);
        let precipitation = self.world.sky.precipitation;
        out.extend(self.effects.step(car, stopped, inside, precipitation, STEP, || rng.rand()));
        let (impacts, context, sky) = (&inputs.impacts[..], &self.context, self.world.sky);
        out.extend(self.cues.step(&cues::Step { car, impacts, scene, context, sky, dt: STEP }));
        calls.extend(fire);
        calls.iter_mut().for_each(|c| *c = ngp_call(*c));
        out.extend(self.codriver.step(car, inputs.signals.speech, inputs.countdown));
        if let (Some(custom), Some(x)) = (&mut self.custom, inputs.driveline) {
            out.extend(custom.step(x, car.speed, || rng.rand()));
        }
        out.extend(self.codriver.damage_calls(&calls));
        if frame {
            out.push(Command::Frame);
        }
        out.push(Command::SpeechGap(if inputs.race_time.is_some_and(|t| t <= 0.0) { SPEECH_GAP } else { 0.0 }));
        let fmod = &mut self.fmod;
        fmod.model_pop = self.exhaust.model_pop;
        out.retain(|c| !fmod.replaces(c));
        out.iter_mut().for_each(|c| fmod.mute(c));
        // Our loops alone idle and hold their limiter by the car's spec: another's bank has its own.
        let engine = self.engine.as_ref().filter(|_| fmod.in_step);
        let heard = engine.map(|e| Inputs { car: self.idle.step(car, e.idle_rpm, STEP), ..inputs.clone() });
        out.extend(fmod.step(heard.as_ref().unwrap_or(inputs), scene, stopped));
        let mut step = cabin::Step::new(car, self.car.synchro, engine);
        self.flats.step(&car.wheels, &mut step.wheels, STEP);
        if inside {
            out.retain(|c| !cabin::replaces(c));
            out.iter_mut().for_each(cabin::mute);
        }
        let mut cabin = Command::Cabin(step);
        fmod.mute(&mut cabin);
        out.push(cabin);
        out
    }

    /// A new drive of the stage (a restart): the co-driver's countdown, damage calls and notes start over, and the
    /// listener's jump to the start is no Doppler shift.
    pub fn restart(&mut self) {
        self.codriver.restart();
        if let Some(custom) = &mut self.custom {
            custom.reset();
        }
        self.flats = Flats::default();
        self.listener = None;
        self.cues.restart();
    }

    /// The commands for the scripted events of a step (the helicopter, bird strikes, the rescue call).
    pub fn events(&mut self, events: &Events, scene: &Scene) -> Vec<Command> {
        self.scripted.step(&Scene { listener_velocity: self.listener_velocity, ..*scene }, events)
    }
}

/// What [`Player::make`] opens the mixer with: the device's output (none offline), the fed mixer and its queue.
type Opened = Result<(Option<device::Output>, Arc<Mutex<Fed>>, Arc<Mutex<Vec<Command>>>), String>;

/// One car's sound, playing on the audio device, or rendered by the caller ([`Player::offline`]).
pub struct Player {
    models: Models,
    mixer: Arc<Mutex<Fed>>,
    /// The commands for the mixer, taken before its next block ([`posted`]).
    posted: Arc<Mutex<Vec<Command>>>,
    scene: Scene,
    /// `None` offline.
    output: Option<device::Output>,
    /// The rally school's bank is swapped into the mixer ([`Player::load_school`]).
    school_loaded: bool,
    volumes: Volumes,
    listening: Listening,
    /// Paused by its owner; the device plays all the same while the audition does.
    paused: bool,
    recent: Recent,
    audition: Option<Audition>,
    /// What the H-shifter is held against ([`grind`]).
    shift: grind::Shift,
}

impl Player {
    /// Play the selected engine with the embedded driving sounds and the player's mix.
    pub fn start(engine: FmodCar, sky: Sky, codriver: bool, volumes: Volumes) -> Result<Player, String> {
        Player::make(engine, sky, codriver, volumes, |bank| {
            let mut posted = None;
            let (output, mixer) = device::Output::start(|rate| {
                let (fed, queue) = Fed::new(Mixer::new(bank, rate, volumes));
                posted = Some(queue);
                fed
            })?;
            Ok((Some(output), mixer, posted.expect("the device's mixer")))
        })
    }

    /// [`Player::start`] without a device: the caller takes its samples at `rate` ([`Player::render`]).
    pub fn offline(engine: FmodCar, rate: u32, sky: Sky, codriver: bool, volumes: Volumes) -> Result<Player, String> {
        Player::make(engine, sky, codriver, volumes, |bank| {
            let (fed, posted) = Fed::new(Mixer::new(bank, rate, volumes));
            Ok((None, Arc::new(Mutex::new(fed)), posted))
        })
    }

    fn make(
        mut engine: FmodCar,
        sky: Sky,
        codriver: bool,
        volumes: Volumes,
        output: impl FnOnce(&CarBank) -> Opened,
    ) -> Result<Player, String> {
        let bank = CarBank::embedded()?;
        let (output, mixer, posted) = output(&bank)?;
        engine.clear_engine();
        let rate = mixer.lock().map(|fed| fed.mixer.rate()).unwrap_or(44100);
        let prepared = Mixer::prepare_fmod(engine.loop_waves(), engine.waves.clone(), &engine.buses, rate);
        let mut models = Models::new(&bank, engine, sky, Vec::new());
        models.codriver.muted = !codriver;
        let mut player = Player {
            models,
            mixer,
            posted,
            scene: Scene::default(),
            output,
            school_loaded: false,
            volumes,
            listening: Listening::default(),
            paused: false,
            recent: Recent::default(),
            audition: None,
            shift: grind::Shift::default(),
        };
        player.swap(prepared, Mixer::swap_fmod);
        player.listen(Listening::default());
        Ok(player)
    }

    /// Posts `commands` for the mixer's next block (`posted`).
    fn post(&self, commands: &[Command]) {
        let mut posted = posted::lock(&self.posted);
        posted.extend_from_slice(commands);
        if posted.len() > posted::MOST {
            drop(posted);
            if let Ok(mut fed) = self.mixer.lock() {
                fed.catch_up();
            }
        }
    }

    /// Fills `out` with the next samples (an offline player's; a device's own are taken from it).
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        if let Ok(mut fed) = self.mixer.lock() {
            device::Render::render(&mut *fed, out);
        }
    }

    /// The car and the stage as the host sees them at a frame (ours, [`Context`]): the water under the wheels, the
    /// windscreen, the verge, the controls, the damage and the people.
    pub fn set_context(&mut self, context: Context) {
        self.models.set_context(context);
    }

    /// One physics step's inputs.
    pub fn step(&mut self, inputs: &Inputs) {
        let commands = self.models.step(inputs, &self.scene);
        self.post(&commands);
        self.recent.push(commands);
    }

    /// Applies `commands` to the mixer (the rally school's speech, which comes from the live record rather than
    /// a step's inputs; the co-driver switch does not mute it, as the original's handler does not test it).
    pub fn apply(&mut self, commands: &[Command]) {
        self.post(commands);
    }

    /// Swaps the rally school's English samples (`Audio\RS\ENG\<id>.ogg`) into the mixer, once; later calls
    /// with the same data are free. The samples are copied before taking the mixer lock; only the swap runs
    /// under it.
    pub fn load_school(&mut self, data: &Data) -> Result<(), String> {
        if self.school_loaded {
            return Ok(());
        }
        let path = data.audio_dat().ok_or("no Root/audio.dat")?;
        let dat = rbr_formats::audio::AudioDat::open(&path)?;
        let bank = crate::data::SchoolBank::load_eng(&dat)?;
        let prepared: std::collections::HashMap<u32, std::sync::Arc<crate::data::Wave>> =
            bank.words.into_iter().map(|(id, wave)| (id, std::sync::Arc::new(wave))).collect();
        self.swap(prepared, Mixer::swap_school);
        self.school_loaded = true;
        Ok(())
    }

    /// A new drive of the stage (a restart, [`Models::restart`]).
    pub fn restart(&mut self) {
        self.models.restart();
        self.recent.clear();
    }

    /// The player's volumes.
    pub fn volumes(&self) -> Volumes {
        self.volumes
    }

    /// Plays at `volumes` from now on.
    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.volumes = volumes;
        self.post(&[Command::Volumes(volumes)]);
    }

    /// The last seconds of the drive over and over ([`audition`]) while it stands paused, `seconds` of them more;
    /// `None` ends it, and the drive's sound is as it was left, at the volumes set since. Called every frame.
    pub fn audition(&mut self, seconds: Option<f32>) {
        let Some(seconds) = seconds else {
            if let Some(Audition { mut held, .. }) = self.audition.take() {
                held.apply(&[Command::Volumes(self.volumes)]);
                self.swap(held, std::mem::replace);
                self.show_paused();
            }
            return;
        };
        if self.audition.is_none() {
            let Ok(held) = self.mixer.lock().map(|mut fed| {
                fed.catch_up();
                fed.mixer.clone()
            }) else {
                return;
            };
            let Models { custom, rng, .. } = &mut self.models;
            let call = custom.as_mut().map(|c| c.example(|| rng.rand())).unwrap_or_default();
            self.audition = Some(Audition::new(held, &self.recent, call));
            self.post(&[Command::StopSpeech]);
            // What the drive was saying waits with it, and the grind is the hand's, not a step's.
            self.grind(None);
            self.show_paused();
        }
        if let Some(stage) = self.audition.as_mut().and_then(|a| a.turned(seconds)) {
            self.swap(stage, Mixer::swap_stage);
        }
        let Some(audition) = &mut self.audition else { return };
        let mut commands = audition.play(seconds);
        let mut volumes = self.volumes;
        if audition.fading() {
            volumes[Lever::Overall] = 0.0;
        }
        commands.push(Command::Volumes(volumes));
        self.post(&commands);
    }

    /// The scripted events since the last call (`rbr_render::characters`).
    pub fn events(&mut self, events: &Events) {
        let commands = self.models.events(events, &self.scene);
        self.post(&commands);
        // Paused, the frames go on giving them.
        if !self.paused {
            self.recent.add(&commands);
        }
    }

    /// Swaps `prepared` into the mixer with `swap`, dropping what it replaces after the lock is released, so
    /// the audio callback never waits on the work.
    fn swap<T, U>(&self, prepared: T, swap: impl FnOnce(&mut Mixer, T) -> U) {
        // The commands posted before it apply first, as they would have.
        let swapped = self.mixer.lock().map(|mut fed| {
            fed.catch_up();
            swap(&mut fed.mixer, prepared)
        });
        let old = swapped.ok();
        drop(old);
    }

    /// What the player listens on.
    pub fn listening(&self) -> Listening {
        self.listening
    }

    /// Plays the car's sounds at their places on it for `listening` from now on. The head's filters are read before
    /// taking the mixer lock; only the swap runs under it.
    pub fn listen(&mut self, listening: Listening) {
        self.listening = listening;
        let rate = self.mixer.lock().map(|fed| fed.mixer.rate()).unwrap_or(44100);
        let stage = Stage::new(listening, rate);
        match &mut self.audition {
            Some(audition) => audition.turn(stage),
            None => self.swap(stage, Mixer::swap_stage),
        }
    }

    /// The co-driver speaks over the helmets' intercom ([`Mixer::set_intercom`]).
    pub fn set_intercom(&mut self, on: bool) {
        self.swap(on, Mixer::set_intercom);
    }

    /// The car's engine by its spec, for its limiter ([`cabin`]).
    pub fn set_engine(&mut self, engine: Option<default_bank::EngineParams>) {
        self.models.engine = engine;
    }

    /// Where the car's model has its engine and exhaust ([`places`]).
    pub fn set_points(&mut self, points: Points) {
        self.models.set_points(points);
    }

    /// The car's gearbox has synchromesh ([`car::synchro`]): its whine is quiet.
    pub fn set_synchro(&mut self, synchro: bool) {
        self.models.car.synchro = synchro;
    }

    /// Calls the notes with a co-driver pack, muted as the co-driver switch is. The
    /// samples are copied before taking the mixer lock; only the swap runs under it.
    pub fn use_codriver(&mut self, mut custom: CustomCoDriver) {
        let prepared: Vec<Arc<data::Wave>> = custom.samples().iter().cloned().map(Arc::new).collect();
        self.swap(prepared, Mixer::swap_voice);
        custom.muted = self.models.codriver.muted;
        self.models.custom = Some(custom);
    }

    /// The H-shifter's missed shift, or None when the lever comes off the gear.
    pub fn grind(&mut self, contact: Option<Grind>) {
        let commands = self.shift.step(contact);
        self.post(&commands);
    }

    /// Pauses or resumes the sound (the viewer's pause menu): the device fades out and stops asking the mixer, so every voice and
    /// the co-driver go on from where they stopped.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.show_paused();
    }

    fn show_paused(&self) {
        if let Some(output) = &self.output {
            output.set_paused(self.paused && self.audition.is_none());
        }
    }

    /// Where the camera and the car are, and whether the camera is in the car (the in-car low-pass and the
    /// transmission voices).
    pub fn set_scene(&mut self, scene: Scene) {
        self.scene = scene;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_recording::car::{Contact, Engine, Wheel};

    /// Four wheels on gravel (surface 1) at `speed`, throwing 2 l/s of it.
    fn on_gravel(speed: f32) -> [Wheel; 4] {
        let contact = Some(Contact { surfaces: [1, 0], speed, soil: 2.0, ..Contact::default() });
        [Wheel { contact, strut_velocity: 0.2, ..Wheel::default() }; 4]
    }

    /// The models of a car with the default engine under `sky`.
    fn models(sky: Sky) -> Models {
        let engine = default_bank::for_car(&Default::default(), 0).unwrap();
        Models::new(&CarBank::embedded().unwrap(), engine, sky, Vec::new())
    }

    fn stones(commands: &[Command]) -> Vec<Command> {
        commands.iter().filter(|c| matches!(c, Command::Hit { shot: voice::Shot::Grus(_), .. })).copied().collect()
    }

    /// The cabin makes the stones in the car: sampled ones, silent, crowded squeaks out of the mixer's sound limit.
    #[test]
    fn in_the_car_no_silent_stone_is_sent() {
        let mut inputs = Inputs::default();
        inputs.car.wheels = on_gravel(15.0);
        let sent = |inside| {
            let mut models = models(Sky::default());
            let scene = Scene { inside, ..Scene::default() };
            stones(&(0..600).flat_map(|_| models.step(&inputs, &scene)).collect::<Vec<_>>()).len()
        };
        assert!(sent(false) > 0);
        assert_eq!(sent(true), 0);
    }

    #[test]
    fn the_damper_and_fire_calls_are_swapped_only() {
        assert_eq!([7, 6, 8].map(ngp_call), [6, 7, 8]);
    }

    #[test]
    fn a_missing_car_bank_still_plays_the_engine_without_an_install() {
        let flags = rbr_formats::car_pack::Flags { bank: Some("missing.bank".into()), ..Default::default() };
        let engine = default_bank::for_car(&flags, 5).unwrap();
        let mut player = Player::offline(engine, 44100, Sky::default(), true, Volumes::default()).unwrap();
        let mut inputs = Inputs::default();
        inputs.car.engine = Engine { speed: 3000.0 / 9.549_296, throttle: 1.0, ..Engine::default() };
        // Isolate the bank so wind or a bird cannot pass for a working engine.
        player.mixer.lock().unwrap().mixer.solo = mixer::LAYERS.iter().position(|&layer| layer == "fmod");
        let mut out = vec![[0.0; 2]; 4410];
        for chunk in out.chunks_mut(308) {
            player.step(&inputs);
            player.render(chunk);
        }
        assert!(out.iter().flatten().all(|s| s.is_finite()));
        assert!(out.iter().flatten().any(|s| s.abs() > 0.01), "silent engine");
    }

    /// The grind does not hang once the lever lets go: the last strikes are over within half a second.
    #[test]
    fn the_built_in_grind_ends_on_release_and_obeys_the_gears_volume() {
        let engine = default_bank::for_car(&Default::default(), 0).unwrap();
        let mut player = Player::offline(engine, 44100, Sky::default(), true, Volumes::default()).unwrap();
        let mut out = vec![[0.0; 2]; 44100];
        let mut peak = |player: &mut Player, contact| {
            player.grind(contact);
            player.render(&mut out);
            out[22050..].iter().flatten().map(|s| s.abs()).fold(0.0f32, f32::max)
        };
        let boxes = [Grind::Dog(1.0), Grind::Synchro(1.5)];
        for contact in boxes {
            assert!(peak(&mut player, Some(contact)) > 0.01);
            assert!(peak(&mut player, None) < 1e-5);
        }
        let mut volumes = Volumes::default();
        volumes[volumes::Lever::Gears] = 0.0;
        player.set_volumes(volumes);
        for contact in boxes {
            assert!(peak(&mut player, Some(contact)) < 1e-5);
        }
    }

    /// The loops carry no turbo of their own: the turbo's voice stays beside them, the one turbo source.
    #[test]
    fn the_turbo_plays_beside_the_default_engine() {
        let bank = CarBank::embedded().unwrap();
        let engine = default_bank::of_kind(default_bank::EngineType::I4Turbo).unwrap();
        let mut inputs = Inputs::default();
        inputs.car.engine =
            Engine { speed: 3000.0 / 9.549_296, throttle: 1.0, turbo_speed: 500.0, boost: 2.0, ..Engine::default() };
        let mut models = Models::new(&bank, engine, Sky::default(), Vec::new());
        let commands: Vec<_> = (0..12).flat_map(|_| models.step(&inputs, &Scene::default())).collect();
        let turbo = |c: &Command| matches!(c, Command::Loop { voice: voice::Loop::Turbo, gain, .. } if *gain > 0.0);
        assert!(commands.iter().any(turbo));
    }

    /// The engine idles while the camera goes round the car before the countdown.
    #[test]
    fn a_rally_car_idles_before_its_countdown() {
        let mut inputs = Inputs { countdown: Some(rbr_gameplay::race_clock::COUNTDOWN), ..Inputs::default() };
        inputs.car.engine.speed = 1000.0 / 9.549_296;
        let mut models = models(Sky::default());
        let last = (0..100).map(|_| models.step(&inputs, &Scene::default())).last().unwrap();
        assert!(last.iter().any(|c| matches!(c, Command::FmodLoop { gain, .. } if *gain > 0.0)));
    }

    /// The verge adds its own voices and leaves the stones' timing, samples, gains and pitches as they were: it takes
    /// none of the shared random numbers.
    #[test]
    fn the_verge_keeps_the_stone_hits() {
        // Every wheel on surface 1 (gravel first) at 15 m/s, throwing 2 l/s (a hit every 24 frames, 1.02's rate).
        let mut inputs = Inputs::default();
        inputs.car.speed = 15.0;
        inputs.car.wheels = on_gravel(15.0);
        let mut touches = [None; verge::TOUCHES];
        touches[0] = Some(verge::Touch { id: 3, depth: 0.4, density: 1.0, branches: true, ..Default::default() });
        let verge = verge::Verge { touches, ..Default::default() };
        let run = |with: bool| {
            let mut models = models(Sky::default());
            (0..600)
                .flat_map(|step| {
                    // A new frame every other step, off and on the tree.
                    if with && step % 2 == 0 {
                        let mut v = verge;
                        if step % 100 >= 50 {
                            v.touches = [None; verge::TOUCHES];
                        }
                        models.verges.set(Some(v));
                    }
                    models.step(&inputs, &Scene { inside: false, ..Scene::default() })
                })
                .collect::<Vec<_>>()
        };
        let (without, with) = (run(false), run(true));
        assert!(!stones(&without).is_empty());
        assert_eq!(stones(&without), stones(&with));
        let grass = |c: &Command| matches!(c, Command::Loop { voice: voice::Loop::Grass, gain, .. } if *gain > 0.0);
        assert!(with.iter().any(grass) && !without.iter().any(grass));
    }

    /// Each part of the drive reaches its cue: the handbrake, a flat tyre, the people beside the road and the rain.
    #[test]
    fn the_cues_play_the_extras() {
        let people = [context::Group { role: context::Role::Spectator, at: [30.0, 5.0, 0.0], count: 20 }];
        let mut models = models(Sky::from_weather(4, 3));
        let mut inputs = Inputs::default();
        let mut commands = Vec::new();
        for step in 0..2000 {
            inputs.car.speed = (step as f32 * 0.02).min(30.0);
            inputs.car.handbrake = f32::from(u8::from(step % 800 > 400));
            inputs.car.wheels = on_gravel(inputs.car.speed);
            inputs.car.wheels[2].air_lost = if step > 1000 { 1.0 } else { 0.0 };
            if step % 4 == 0 {
                models.set_context(Context { people: people.as_slice().into(), ..Context::default() });
            }
            let x = step as f32 * 0.03;
            let scene =
                Scene { listener: [x, 0.0, 1.0], car: [x, 0.0, 0.0], inside: step % 600 < 300, ..Scene::default() };
            commands.extend(models.step(&inputs, &scene));
        }
        let played = |e: extras::Extra| {
            commands.iter().any(|c| matches!(c, Command::Extra { extra, gain, .. } if *extra == e && *gain > 0.0))
        };
        use extras::Extra::*;
        for e in [Handbrake, Puncture, Spectators, OutsideRain] {
            assert!(played(e), "{e:?}");
        }
    }

    /// The player's posted commands play as the mixer applying them at once did: the same samples, block for block,
    /// with a grind and a few steps between blocks.
    #[test]
    fn posted_commands_play_as_applied() {
        let (rate, volumes) = (44100, Volumes::default());
        let bank = CarBank::embedded().unwrap();
        let engine = || default_bank::for_car(&Default::default(), 0).unwrap();
        let mut player = Player::offline(engine(), rate, Sky::default(), true, volumes).unwrap();
        let mut direct = Mixer::new(&bank, rate, volumes);
        let mut car = engine();
        car.clear_engine();
        direct.set_fmod(car.loop_waves(), car.waves.clone(), &car.buses);
        let mut models = Models::new(&bank, car, Sky::default(), Vec::new());
        direct.listen(Some(Listening::default()));
        let mut inputs = Inputs::default();
        let (mut posted, mut applied) = (vec![[0.0; 2]; 300], vec![[0.0; 2]; 300]);
        let (mut heard, mut shift) = (false, grind::Shift::default());
        for step in 0..400 {
            inputs.car.speed = step as f32 * 0.1;
            player.step(&inputs);
            direct.apply(&models.step(&inputs, &Scene::default()));
            if step % 50 == 0 {
                let contact = match step % 200 {
                    0 => Some(Grind::Dog(1.0)),
                    100 => Some(Grind::Synchro(1.5)),
                    _ => None,
                };
                player.grind(contact);
                direct.apply(&shift.step(contact));
            }
            if step % 3 == 0 {
                player.render(&mut posted);
                direct.render(&mut applied);
                assert!(posted == applied, "step {step}");
                heard |= applied.iter().any(|s| s[0] != 0.0);
            }
        }
        assert!(heard);
    }

    /// Setting the volumes over the last seconds leaves the drive's sound where it was: it goes on as one that only
    /// stood paused, whatever the audition played, on what the player listens on now.
    #[test]
    fn the_drive_goes_on_after_an_audition_as_after_a_pause() {
        let player = || {
            Player::offline(
                default_bank::for_car(&Default::default(), 0).unwrap(),
                44100,
                Sky::default(),
                true,
                Volumes::default(),
            )
            .unwrap()
        };
        let mut inputs = Inputs::default();
        inputs.car.speed = 20.0;
        inputs.car.driveline.gearbox.speed = 400.0;
        let mut block = vec![[0.0; 2]; 309];
        let mut drive = |player: &mut Player, steps: usize| -> Vec<[f32; 2]> {
            (0..steps)
                .flat_map(|_| {
                    player.set_scene(Scene { inside: true, ..Scene::default() });
                    player.step(&inputs);
                    player.render(&mut block);
                    block.clone()
                })
                .collect()
        };
        let (mut paused, mut auditioned) = (player(), player());
        assert!(drive(&mut paused, 300) == drive(&mut auditioned, 300));
        let mut listen = |volumes: Volumes| -> f32 {
            auditioned.set_volumes(volumes);
            let mut out = vec![[0.0; 2]; 735];
            let mut power = 0.0;
            for _ in 0..90 {
                auditioned.audition(Some(1.0 / 60.0));
                auditioned.render(&mut out);
                power += out.iter().map(|s| s[0] * s[0]).sum::<f32>();
            }
            power
        };
        let (loud, silent) = (listen(Volumes::default()), listen(Volumes::parse("0,1,1,1,1,1,1").unwrap()));
        assert!(loud > 1e-3 && silent < 0.01 * loud, "{loud} {silent}");
        auditioned.set_volumes(Volumes::default());
        auditioned.listen(Listening::Headphones);
        auditioned.listen(Listening::Speakers);
        auditioned.audition(None);
        assert!(drive(&mut paused, 300) == drive(&mut auditioned, 300));
        auditioned.audition(Some(1.0 / 60.0));
        auditioned.listen(Listening::Headphones);
        auditioned.audition(None);
        paused.listen(Listening::Headphones);
        assert!(drive(&mut paused, 300) == drive(&mut auditioned, 300));
    }
}
