//! The gameplay sound of Richard Burns Rally 1.02 (`notes/sound.md`), in two layers:
//!
//! - pure models that turn one physics step's inputs (`rbr_recording::sound`, the SND1 record) into voice commands
//!   ([`voice`]): the granular engine ([`engine`]: rpm slew, bank choice, crossfade, grains, the renderer), the gear
//!   and diff whine, the turbo and the blow-off valve ([`car`]), the tyre loops and off-road rattles ([`tyre`]), the
//!   impacts ([`impact`]), the tyres on grass and the vegetation against the body (ours, [`verge`]), the
//!   suspension's squeaks and knocks ([`suspension`]), the broken driveshaft's clunks ([`driveshaft`]), the exhaust
//!   pops, bangs and the engine fire ([`exhaust`]), the co-driver's countdown and damage calls ([`codriver`]) and
//!   a co-driver pack's pace notes ([`custom_codriver`]), the wind, birds, siren and rain around the car
//!   ([`world`]), and the
//!   rescue helicopter, bird hit and rally incident ([`scripted`]); [`Models`] runs them all on one step's [`Inputs`]
//!   and the camera's [`Scene`];
//! - the backend: the [`mixer`] plays the commands (engine stream, loops, one-shots, the in-car low-pass, the car
//!   voices' distance from the camera) into stereo frames, and [`device`] sends them to the audio output through
//!   cpal.
//!
//! Ours on top, in our set only: the extras ([`extras`], the sounds 1.02 has no voice for, one table) played by the
//! cues ([`cues`], pure rules per part of the drive), which read the step and the frame's [`Context`] ([`context`]:
//! what the host sees of the car and the stage, set once a frame with [`Player::set_context`]).
//!
//! The sound is NGP 7.4.778's (its NSD1 record, [`Inputs::ngp`]): the models take NGP's patches of the 1.02 sound code:
//! the engine voice's low rpm and the whine caps from NGP.dll ([`car`], [`exhaust`]), the tyres' second surface, road
//! list and skid threshold ([`tyre::wheel`]), the max distances NGP's fix of `E30DXSound` +0x74 gives (1.02's sets the
//! min: `world::DEFAULT_MAX_DISTANCE`), and the damper's and the fire's damage calls the right way round. NGP's FMOD
//! sound is modelled only for a car with a bank ([`fmod`]); our own cars' engine loops ([`loop_bank`]) play as one.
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
pub mod engine;
pub mod exhaust;
pub mod extras;
mod flat;
pub mod fmod;
pub mod impact;
pub mod loop_bank;
pub mod menu;
pub mod mixer;
pub mod places;
mod posted;
pub mod preview;
pub mod reflections;
pub mod scripted;
pub mod suspension;
pub mod tyre;
pub mod verge;
pub mod voice;
pub mod volumes;
pub mod world;

use std::sync::{Arc, Mutex};

use rbr_formats::data::Data;
pub use rbr_recording::sound::{Inputs, Sound};

use crate::audition::{Audition, Recent};
use crate::car::Car;
use crate::codriver::CoDriver;
pub use crate::context::Context;
use crate::cues::Cues;
use crate::custom_codriver::CustomCoDriver;
use crate::data::CarBank;
use crate::driveshaft::DriveShafts;
use crate::effects::Effects;
use crate::engine::{EngineNoise, Rng};
use crate::exhaust::Exhaust;
use crate::flat::Flats;
use crate::fmod::FmodCar;
use crate::impact::Impacts;
use crate::mixer::stage::Stage;
use crate::mixer::{Listening, Mixer};
use crate::places::{Placer, Points};
use crate::posted::Fed;
pub use crate::scripted::Events;
use crate::scripted::Scripted;
use crate::suspension::Suspension;
use crate::tyre::Tyres;
use crate::verge::Verges;
use crate::voice::Command;
pub use crate::volumes::{Lever, Volumes};
use crate::world::World;
pub use crate::world::{Scene, Sky, Sphere};

/// The H-shifter's grind gain: the sample at full volume.
const GRIND_GAIN: f32 = 1.0;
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
    /// The car's FMOD bank, playing instead of the 1.02 engine, turbo and transmission voices (`fmod`, ours).
    /// A car without its own bank gets the default engine bank here instead (`default_bank`).
    pub fmod: Option<FmodCar>,
    /// The extras' cues (ours, [`cues`]); `None` without their recordings (`CarBank::install_only`, the pure 1.02 bank), so
    /// nothing of them is commanded.
    pub cues: Option<Cues>,
    /// The car sounds as a rally car recorded (ours, [`cabin`]): always in the game, off for 1.02's own sound to compare it with.
    pub cabin: bool,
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
    /// The car's models on a stage with weather `sky` and table-6 spheres `spheres`.
    pub fn new(bank: &CarBank, sky: Sky, spheres: Vec<Sphere>) -> Models {
        let g = bank.gains;
        Models {
            car: Car::new(g),
            tyres: Tyres::new(g.tyre, g.offroad, bank.grus.len()),
            verges: Verges::default(),
            impacts: Impacts::new(g.ranged, bank.ranged.len()).with_crash(std::array::from_fn(|k| bank.crash[k].len())),
            suspension: Suspension::new(
                [g.squeak, g.suspension, g.ranged],
                [bank.squeaks.len(), bank.bottomings.len(), bank.ranged.len()],
            ),
            drive_shafts: DriveShafts::new(g.drive_shaft, bank.drive_shafts.len()),
            exhaust: Exhaust::new(
                [g.exhaust_pop, g.pop, g.bang, g.fire],
                [bank.exhaust_pops.len(), bank.pops.len(), bank.bangs.len()],
            ),
            codriver: CoDriver::default(),
            custom: None,
            world: World::new(bank.world_gains, sky, spheres),
            scripted: Scripted::new(bank.scripted_gains),
            effects: Effects::new(bank.effect_gains, bank.dog_rings.len()),
            fmod: None,
            cues: (!bank.extras.is_empty()).then(Cues::default),
            cabin: false,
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
        let sound = &inputs.sound;
        let inside = scene.inside;
        let rng = &mut self.rng;
        let ngp = &inputs.ngp;
        // The world first: its listener command places the car voices that follow.
        let mut out = self.world.step(scene, STEP, || rng.rand());
        self.placer.layout(scene, &sound.tyres);
        out.push(Command::Places(self.placer.step(scene, &inputs.impacts)));
        // A door stays off once it has come off (DET1 leaves out a sleeping part).
        self.car.doors_off = std::array::from_fn(|i| self.car.doors_off[i] || inputs.doors_off[i]);
        // A game frame in this step (at most one: a step is shorter than a frame).
        self.frame += STEP * tyre::FRAME_RATE;
        let frame = self.frame >= 1.0;
        if frame {
            self.frame -= 1.0;
        }
        self.car.gear_click = self.fmod.as_ref().and_then(FmodCar::gear_click);
        out.extend(self.car.step(sound, inside, ngp, frame));
        // The loop bank carries no turbo, so the retail turbo loop and blow-off valve keep playing (the one turbo
        // source; ours). The whine, the exhaust pops and the reflections keep playing too.
        out.push(Command::Roadside(scene.roadside));
        let car_distance = (0..3).map(|i| (scene.car[i] - scene.listener[i]).powi(2)).sum::<f32>().sqrt();
        out.extend(self.tyres.step(
            &sound.tyres,
            &inputs.splash,
            sound.speed,
            STEP,
            inside,
            (car_distance, scene.listener),
            || rng.rand(),
        ));
        let side = |at| world::pan(scene.listener, scene.right, at);
        out.extend(self.verges.step(sound.speed, STEP, side));
        out.extend(self.impacts.step(&inputs.impacts, sound.speed, self.tyres.slide(), side, || rng.rand()));
        let wheels = std::array::from_fn(|k| tyre::distance(&sound.tyres[k], scene.listener));
        let (suspension, mut calls) = self.suspension.step(sound, inside, wheels, STEP, || rng.rand());
        if frame {
            out.extend(self.drive_shafts.frame(sound, wheels, 1.0 / tyre::FRAME_RATE, || rng.rand()));
        }
        let min_rpm = ngp.min_rpm;
        let (exhaust, fire) = self.exhaust.step(sound, min_rpm, STEP, || rng.rand());
        out.extend(suspension.into_iter().chain(exhaust));
        let stopped = EngineNoise::from_payload(&sound.engine, min_rpm).stopped;
        let precipitation = self.world.sky.precipitation;
        out.extend(self.effects.step(sound, stopped, inside, precipitation, STEP, || rng.rand()));
        if let Some(cues) = &mut self.cues {
            let (impacts, context, sky) = (&inputs.impacts[..], &self.context, self.world.sky);
            out.extend(cues.step(&cues::Step { sound, impacts, flat: &inputs.flat, scene, context, sky, dt: STEP }));
        }
        calls.extend(fire);
        calls.iter_mut().for_each(|c| *c = ngp_call(*c));
        out.extend(self.codriver.step(sound, inputs.countdown));
        if let (Some(custom), Some(x)) = (&mut self.custom, inputs.driveline) {
            out.extend(custom.step(x, sound.speed, || rng.rand()));
        }
        out.extend(self.codriver.damage_calls(&calls));
        if frame {
            out.push(Command::Frame);
        }
        out.push(Command::SpeechGap(if inputs.race_time.is_some_and(|t| t <= 0.0) { SPEECH_GAP } else { 0.0 }));
        if let Some(fmod) = &mut self.fmod {
            fmod.model_pop = self.exhaust.model_pop;
            out.retain(|c| !fmod.replaces(c));
            out.iter_mut().for_each(|c| fmod.mute(c));
            out.push(Command::Gain { voice: voice::Loop::Engine, gain: 0.0 });
            out.push(Command::Reflections { gain: 0.0, doors_off: self.car.doors_off });
            // NGP sends the daemon its block in app states 1 and 8 only, not in the start orbit (app state 10), where the
            // HUD's countdown has not started: its engine is silent there. A rally car idles (ours).
            let sent = self.cabin || !inputs.countdown.is_some_and(|c| c >= rbr_gameplay::race_clock::COUNTDOWN);
            let idling = self.engine.as_ref().filter(|_| self.cabin && fmod.in_step);
            let heard = idling.map(|e| Inputs { sound: self.idle.step(sound, e.idle_rpm, STEP), ..inputs.clone() });
            out.extend(fmod.step(heard.as_ref().unwrap_or(inputs), scene, stopped, sent));
        }
        if self.cabin {
            if inside {
                out.iter_mut().for_each(cabin::mute);
            }
            // Our loops alone: another's bank has its own limiter.
            let engine = self.engine.as_ref().filter(|_| self.fmod.as_ref().is_some_and(|f| f.in_step));
            let mut step = cabin::Step::new(sound, ngp, self.car.synchro, engine);
            self.flats.step(&inputs.flat, &mut step.wheels, STEP);
            let mut cabin = Command::Cabin(step);
            self.fmod.iter().for_each(|f| f.mute(&mut cabin));
            out.push(cabin);
        }
        out
    }

    /// A new drive of the stage (a restart): the co-driver's countdown, damage calls and notes start over, the
    /// doors are back on, and the listener's jump to the start is no Doppler shift.
    pub fn restart(&mut self) {
        self.codriver.restart();
        if let Some(custom) = &mut self.custom {
            custom.reset();
        }
        self.car.doors_off = [false; 2];
        self.flats = Flats::default();
        self.listener = None;
        if let Some(cues) = &mut self.cues {
            cues.restart();
        }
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
}

impl Player {
    /// Car `car`'s (the `Cars.ini` index) sound under `sky`, with the co-driver's pace notes or not, at the player's
    /// `volumes`.
    pub fn start(data: &Data, car: u32, sky: Sky, codriver: bool, volumes: Volumes) -> Result<Player, String> {
        Player::make(data, car, sky, codriver, volumes, |bank| {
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
    pub fn offline(
        data: &Data,
        car: u32,
        rate: u32,
        sky: Sky,
        codriver: bool,
        volumes: Volumes,
    ) -> Result<Player, String> {
        Player::make(data, car, sky, codriver, volumes, |bank| {
            let (fed, posted) = Fed::new(Mixer::new(bank, rate, volumes));
            Ok((None, Arc::new(Mutex::new(fed)), posted))
        })
    }

    fn make(
        data: &Data,
        car: u32,
        sky: Sky,
        codriver: bool,
        volumes: Volumes,
        output: impl FnOnce(&CarBank) -> Opened,
    ) -> Result<Player, String> {
        let bank = CarBank::load(data, car)?;
        let (output, mixer, posted) = output(&bank)?;
        let mut models = Models::new(&bank, sky, Vec::new());
        models.codriver.muted = !codriver;
        models.cabin = true;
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
        };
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
    /// windscreen, the verge, the controls, the damage and the people. The default plays as 1.02 does.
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
            let held = self.mixer.lock().map(|mut fed| {
                fed.catch_up();
                fed.mixer.clone()
            });
            let Ok(held) = held else { return };
            let Models { custom, rng, .. } = &mut self.models;
            let call = custom.as_mut().map(|c| c.example(|| rng.rand())).unwrap_or_default();
            self.audition = Some(Audition::new(held, &self.recent, call));
            // What the drive was saying waits with it, and the grind is the hand's, not a step's.
            self.post(&[Command::StopSpeech, Command::Loop { voice: voice::Loop::Grind, gain: 0.0, pitch: 1.0 }]);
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

    /// Plays the car's FMOD bank (`fmod`) instead of its 1.02 engine, turbo and transmission voices. The loop
    /// waves are cloned and the mixing tree is built before taking the mixer lock; only the swap runs under it,
    /// and the old bank drops after it is released, so the audio callback never waits on the work.
    pub fn use_fmod(&mut self, mut car: FmodCar) {
        car.clear_engine();
        let rate = self.mixer.lock().map(|fed| fed.mixer.rate()).unwrap_or(44100);
        let prepared = Mixer::prepare_fmod(car.loop_waves(), car.waves.clone(), &car.buses, rate);
        self.swap(prepared, Mixer::swap_fmod);
        self.models.fmod = Some(car);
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

    /// Gives the H-shifter's grind its sample (`Loop::Grind`). The seamless loop is built before taking the mixer
    /// lock; only the swap runs under it.
    pub fn set_grind(&mut self, wave: data::Wave) {
        let prepared = Arc::new(crate::mixer::voices::seamless(&wave));
        drop(wave);
        self.swap(prepared, Mixer::swap_grind);
    }

    /// The H-shifter's grind at `pitch` (1 = the sample's rate), or silent.
    pub fn grind(&mut self, pitch: Option<f32>) {
        let (gain, pitch) = pitch.map_or((0.0, 1.0), |p| (GRIND_GAIN, p));
        self.post(&[Command::Loop { voice: voice::Loop::Grind, gain, pitch }]);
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

    #[test]
    fn the_damper_and_fire_calls_are_swapped_only() {
        assert_eq!([7, 6, 8].map(ngp_call), [6, 7, 8]);
    }

    /// The default engine bank plays the engine voice instead of the retail granular one (the retail turbo loop
    /// keeps playing: the one turbo source), like an FMOD-bank car.
    #[test]
    fn the_default_bank_replaces_the_retail_engine_voice() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let bank = CarBank::load(&data, 0).unwrap();
        let params = crate::default_bank::EngineParams {
            cylinders: 4,
            idle_rpm: 1000.0,
            max_rpm: 7500.0,
            turbo: true,
            kind: crate::default_bank::EngineType::I4Turbo,
        };
        let mut inputs = Inputs::default();
        inputs.sound.engine[0] = (3000.0f32 / 9.549_296).to_bits();
        inputs.sound.engine[1] = 1.0f32.to_bits();
        inputs.sound.engine[2] = 500.0f32.to_bits();
        inputs.sound.engine[3] = 2.0f32.to_bits();
        inputs.sound.engine[6] = 0.5f32.to_bits();
        let commands = |default: bool| {
            let mut models = Models::new(&bank, Sky::default(), Vec::new());
            if default {
                models.fmod = Some(crate::default_bank::car(&params).unwrap());
            }
            (0..12).flat_map(|_| models.step(&inputs, &Scene::default())).collect::<Vec<_>>()
        };
        let engine = |c: &[Command]| {
            c.iter().any(|c| matches!(c, Command::Engine(_)))
                && c.iter().any(|c| matches!(c, Command::Gain { voice: voice::Loop::Engine, gain } if *gain > 0.0))
        };
        let turbo = |c: &[Command]| {
            c.iter().any(|c| matches!(c, Command::Loop { voice: voice::Loop::Turbo, gain, .. } if *gain > 0.0))
        };
        let (without, with) = (commands(false), commands(true));
        assert!(engine(&without) && turbo(&without), "retail turbo plays without the bank");
        assert!(!engine(&with) && turbo(&with), "the retail turbo is the one turbo source");
        // Through the mixer: both audible and finite, the bank a different source.
        let render = |default: bool| {
            let mut mixer = Mixer::new(&bank, 44100, Volumes::default());
            let mut models = Models::new(&bank, Sky::default(), Vec::new());
            if default {
                let car = crate::default_bank::car(&params).unwrap();
                mixer.set_fmod(car.loop_waves(), car.waves.clone(), &car.buses);
                models.fmod = Some(car);
            }
            let mut out = vec![[0.0; 2]; 4410];
            for chunk in out.chunks_mut(308) {
                mixer.apply(&models.step(&inputs, &Scene::default()));
                mixer.render(chunk);
            }
            out
        };
        let (retail, heard) = (render(false), render(true));
        assert!(retail.iter().any(|s| s != &[0.0; 2]), "the retail engine is audible");
        assert_ne!(heard, retail, "the default bank replaces the retail source");
        assert!(heard.iter().all(|s| s.iter().all(|s| s.is_finite())));
        let peak = heard.iter().flatten().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.01, "{peak}");
        // And through the player's offline path (the viewer's offline renders).
        let mut player = Player::offline(&data, 0, 44100, Sky::default(), true, Volumes::default()).unwrap();
        player.use_fmod(crate::default_bank::car(&params).unwrap());
        let mut out = vec![[0.0; 2]; 924];
        for chunk in out.chunks_mut(308) {
            player.step(&inputs);
            player.render(chunk);
        }
        assert!(out.iter().all(|s| s.iter().all(|s| s.is_finite())));
        let peak = out.iter().flatten().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.01, "{peak}");
    }

    /// The engine idles while the camera goes round the car before the countdown, where NGP's falls silent after 0.2 s.
    #[test]
    fn a_rally_car_idles_before_its_countdown() {
        let params = crate::default_bank::EngineParams {
            cylinders: 4,
            idle_rpm: 1000.0,
            max_rpm: 7500.0,
            turbo: false,
            kind: crate::default_bank::EngineType::I4,
        };
        let mut inputs = Inputs { countdown: Some(rbr_gameplay::race_clock::COUNTDOWN), ..Inputs::default() };
        inputs.sound.engine[0] = (1000.0f32 / 9.549_296).to_bits();
        let bank = CarBank::without_audio_dat().unwrap();
        let idles = |cabin: bool| {
            let mut models = Models::new(&bank, Sky::default(), Vec::new());
            (models.fmod, models.cabin) = (Some(crate::default_bank::car(&params).unwrap()), cabin);
            let last = (0..100).map(|_| models.step(&inputs, &Scene::default())).last().unwrap();
            last.iter().any(|c| matches!(c, Command::FmodLoop { gain, .. } if *gain > 0.0))
        };
        assert!(idles(true) && !idles(false));
    }

    /// The verge adds its own voices and leaves the stones' timing, samples, gains and pitches as they were: it takes
    /// none of the shared random numbers.
    #[test]
    fn the_verge_keeps_the_stone_hits() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let bank = CarBank::load(&data, 0).unwrap();
        // Every wheel on surface 1 (gravel first) at 15 m/s, a force sum of 2 (a hit every 24 frames, 1.02's rate).
        let mut inputs = Inputs::default();
        inputs.sound.speed = 15.0;
        for block in &mut inputs.sound.tyres {
            (block[0x14], block[0x17], block[9], block[2]) = (1, 1, 15f32.to_bits(), 2f32.to_bits());
        }
        let mut touches = [None; verge::TOUCHES];
        touches[0] = Some(verge::Touch { id: 3, depth: 0.4, density: 1.0, branches: true, ..Default::default() });
        let verge = verge::Verge { touches, ..Default::default() };
        let run = |with: bool| {
            let mut models = Models::new(&bank, Sky::default(), Vec::new());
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
                    models.step(&inputs, &Scene::default())
                })
                .collect::<Vec<_>>()
        };
        let (without, with) = (run(false), run(true));
        let stones = |c: &[Command]| -> Vec<Command> {
            c.iter().filter(|c| matches!(c, Command::Hit { shot: voice::Shot::Grus(_), .. })).copied().collect()
        };
        assert!(!stones(&without).is_empty());
        assert_eq!(stones(&without), stones(&with));
        let grass = |c: &Command| matches!(c, Command::Loop { voice: voice::Loop::Grass, gain, .. } if *gain > 0.0);
        assert!(with.iter().any(grass) && !without.iter().any(grass));
    }

    /// The cues add their own commands and leave every other command as it was: the same drive with them off gives
    /// the same commands but the extras. The install's bank runs no cue.
    #[test]
    fn the_cues_add_the_extras_and_change_nothing_else() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let bank = CarBank::load_with(&data, 0, true).unwrap();
        let people = [context::Group { role: context::Role::Spectator, at: [30.0, 5.0, 0.0], count: 20 }];
        let run = |cues: bool| {
            let mut models = Models::new(&bank, Sky::from_weather(4, 3), Vec::new());
            assert!(models.cues.is_some());
            if !cues {
                models.cues = None;
            }
            let mut inputs = Inputs::default();
            (0..2000)
                .flat_map(|step| {
                    inputs.sound.speed = (step as f32 * 0.02).min(30.0);
                    for block in &mut inputs.sound.tyres {
                        (block[0x14], block[0x17], block[9], block[2]) =
                            (1, 1, inputs.sound.speed.to_bits(), 2f32.to_bits());
                    }
                    inputs.sound.strut_velocity = [0.2; 4];
                    inputs.flat[2].lost = if step > 1000 { 1.0 } else { 0.0 };
                    if step % 4 == 0 {
                        models.set_context(Context {
                            controls: context::Controls {
                                brake: 0.0,
                                handbrake: f32::from(u8::from(step % 800 > 400)),
                            },
                            body: 0.75,
                            people: people.as_slice().into(),
                            ..Context::default()
                        });
                    }
                    let x = step as f32 * 0.03;
                    let scene = Scene {
                        listener: [x, 0.0, 1.0],
                        car: [x, 0.0, 0.0],
                        inside: step % 600 < 300,
                        ..Scene::default()
                    };
                    models.step(&inputs, &scene)
                })
                .collect::<Vec<_>>()
        };
        let (with, without) = (run(true), run(false));
        let extra = |c: &Command| matches!(c, Command::Extra { .. });
        assert!(!without.iter().any(extra));
        assert_eq!(with.iter().filter(|c| !extra(c)).copied().collect::<Vec<_>>(), without);
        let played = |e: extras::Extra| {
            with.iter().any(|c| matches!(c, Command::Extra { extra, gain, .. } if *extra == e && *gain > 0.0))
        };
        use extras::Extra::*;
        for e in [Handbrake, Puncture, Spectators, OutsideRain] {
            assert!(played(e), "{e:?}");
        }
        if data.audio_dat().is_some() {
            let retail = CarBank::install_only(&data, 0).unwrap();
            assert!(Models::new(&retail, Sky::default(), Vec::new()).cues.is_none());
            let played = CarBank::load(&data, 0).unwrap();
            assert!(
                Models::new(&played, Sky::default(), Vec::new()).cues.is_some(),
                "the install's bank plays the perfect extras"
            );
        }
    }

    /// The player's posted commands play as the mixer applying them at once did: the same samples, block for block,
    /// with a grind and a few steps between blocks.
    #[test]
    fn posted_commands_play_as_applied() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let (rate, volumes) = (44100, Volumes::default());
        let bank = CarBank::load(&data, 0).unwrap();
        let mut player = Player::offline(&data, 0, rate, Sky::default(), true, volumes).unwrap();
        let mut models = Models::new(&bank, Sky::default(), Vec::new());
        models.cabin = true;
        let mut direct = Mixer::new(&bank, rate, volumes);
        direct.listen(Some(Listening::default()));
        let mut inputs = Inputs::default();
        let (mut posted, mut applied) = (vec![[0.0; 2]; 300], vec![[0.0; 2]; 300]);
        let mut heard = false;
        for step in 0..400 {
            inputs.sound.speed = step as f32 * 0.1;
            player.step(&inputs);
            direct.apply(&models.step(&inputs, &Scene::default()));
            if step % 50 == 0 {
                let pitch = (step % 100 == 0).then_some(1.0 + step as f32 * 0.001);
                player.grind(pitch);
                let (gain, pitch) = pitch.map_or((0.0, 1.0), |p| (GRIND_GAIN, p));
                direct.apply(&[Command::Loop { voice: voice::Loop::Grind, gain, pitch }]);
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
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA is not set");
            return;
        };
        let player = || Player::offline(&data, 0, 44100, Sky::default(), true, Volumes::default()).unwrap();
        let mut inputs = Inputs::default();
        inputs.sound.speed = 20.0;
        inputs.sound.drivetrain[0] = 400.0f32.to_bits();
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
