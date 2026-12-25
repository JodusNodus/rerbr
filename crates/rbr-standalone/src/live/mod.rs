//! Live mode (`rbr-standalone --live --boot --stage NAME`): the viewer's stepping
//! process, speaking `harness/live.py`'s protocol (`rbr-render`'s `live`). Per 32-byte control payload on stdin it
//! writes one FRM1 frame, a 32-byte HUD2 record (`rbr_recording::hud`: live.py's HUD1 and the race clock) and a DMG1
//! record (`rbr_recording::damage`: the damage zones and the last damage event) on stdout, then the tagged records
//! (`rbr_recording::live`): the step's tyre-particle payloads (PTC1, `rbr_recording::particles`), the detached parts
//! (DET1, `rbr_recording::detach`), the attached doors' hinge angles (DOR1, `rbr_recording::detach::DOR1`), the
//! sound inputs (SND1, `rbr_recording::sound`), the step's pace-note callouts (PCN1, `rbr_recording::pacenote`), the splits (SPL1, `rbr_recording::splits`), the HUD's dash values (DSH1,
//! `rbr_recording::dash`), the camera's mode and start orbit (CAM1, `rbr_recording::camera`), the race flow's events
//! (FLW1, `rbr_recording::flow`) and the steering force (FFB1, `rbr_recording::ffb`), the step clock (CLK1,
//! `rbr_recording::clock`), under NGP its sound words (NSD1, `rbr_recording::sound::NgpSound`, after FFB1), the gear
//! ratios and drive speed (GBX1, `rbr_recording::gearbox`), the shift points (SHF1, `rbr_recording::shift`), the tyres' hub offsets (HUB1, `rbr_recording::hub`) and temperatures (TYR1, `rbr_recording::tyre`), the pause
//! menu's (MNU1, `rbr_recording::menu`), what NGP's FMOD block takes from the car (FMB1,
//! `rbr_recording::sound::FmodBlock`), the damage handler's carried words for the HUD's car status (CDM1,
//! `rbr_recording::damage::CDM1`), the car's control the last step took (CTL1, `rbr_recording::live::CTL1`), and
//! last the SCN1 scenery poses: the frame's pre and post count from the image's step, and the car and wheels after
//! the payload's step.
//!
//! Each payload is one `Game::frame`: the gameplay loop emits the payload and the Rust physics runs
//! `StepForward(1)` on the image's memory for each of the frame's substeps, as the headless run does
//! (`crate::physics::Runner`). A payload is one step of wall time (one substep) unless [`Live::pace`] gives it a frame time: the
//! viewer's `--live` sends one per 7 ms (1.02's step), which under NGP's 1/720 s step is a frame of 5 or 6 substeps
//! (the frame clock carries the rest), so every clock the game ticks by the frame's time (the countdown, the camera's
//! orbit, the race clock, the finish timer) runs at real speed under both. Such a frame's records are the frame's: the
//! car after its last step, its events, and each wheel's last tyre payload. The game's clock and time card do not
//! feed the physics.
//!
//! `--live --boot --stage NAME --car N` starts from the boot's image instead (`boot::build`, the
//! stage start): before the first payload the game runs the load settle as the headless boot run does. With the
//! camera's go timer (`rbr_gameplay::camera_go`, `--live --boot`), the payloads are then the frames of the countdown
//! (state 10: the camera's start orbit, no physics step; answered with the car as it stands, pre equal to post and no
//! substeps) until the camera gives the go and the driving starts. Each payload stands for its frame time, as in the
//! drive, so the go comes after `pi / 1.2` s of frames (375 of 7 ms). In a championship (modes 3 to 5) the orbit gives
//! no go: the player's confirm, an input payload's `ACCEPT_MESSAGE` (a recorded payload confirms at once), arms the 2 s
//! countdown (`FrameInput::confirm`). Without the timer (the autopilot
//! and the recorded-boot checks) the go comes before the first payload, as the headless boot gives it at the
//! recording's step; a lesson's brief still waits for the first payload's confirm. Each payload of the drive is one frame of one step, from the settle's last step.
//!
//! A payload with the call-for-help flag (quantized 0x20, the viewer's call for help) gives the game that request
//! (`FrameInput::help_call`) instead of the flag, so the race clock's gate applies; the assist and its penalty are
//! logged to stderr.
//!
//! A retire's message box (`MSG_RETIRE_BYSTAND`, `MSG_RETIRE_OFFSTAGE`) pauses the game (state 2): the payloads are
//! answered without a step, FLW1 says the box is up, until an input payload with `ACCEPT_MESSAGE` accepts it and the
//! race ends. A recorded payload (the autopilot, the recorded checks) accepts it at once: ours, a recorded drive has no
//! player to read the box.
//!
//! The viewer's pause menu (`rbr_gameplay::pause_menu`) pauses by sending nothing. Each answer ends with a pause-menu
//! record (MNU1, `rbr_recording::menu`, before SCN1): the mode, whether the game is driving with no box up, whether the
//! call for help is offered and whether the race is over. An input payload with `RETIRE` (the menu's confirmed
//! retire) ends the race retired on its frame, with no step.
//!
//! The race flow runs as in the headless run: past the finish line the car is still driven until the finish timer
//! (20 s) or the end-of-stage marker ends the race. From then on (the application state 9, the end page) no payload is
//! stepped: each is answered with the last frame, whose split record (SPL1) says the race is over and how it ended.
//!
//! A call the runner cannot run stops the run. The stop goes to stderr once, and from then on every payload is
//! answered with the last good frame and HUD, so the car freezes and the viewer stays up. A payload that is not
//! quantized is a protocol error and ends the run.

#[cfg(test)]
use crate::boot;
use crate::physics::contacts::StageObjects;
use crate::physics::physical::{self, Physical, PhysicalStep};
use crate::physics::Runner;
use crate::rally;
use crate::saves::Saves;
use crate::stage::StageData;
#[cfg(test)]
#[cfg(test)]
use rbr_formats::data::Data;
use rbr_gameplay::control::{ngp_direct_gears, QuantizedControl, CALL_FOR_HELP};
use rbr_gameplay::filter::{Grid, Raw};
#[cfg(test)]
use rbr_gameplay::flow::EndPage;
use rbr_gameplay::flow::FlowEvents;
use rbr_gameplay::game::{FrameInput, Game};
use rbr_gameplay::ini::Ini;
use rbr_gameplay::markers::MarkerEvent;
#[cfg(test)]
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::race_clock::RaceClock;
use rbr_gameplay::stage::State;
use rbr_gameplay::steering::Steering;
#[cfg(test)]
use rbr_physics::step::runner;
use rbr_physics::step::runner::{Playback, CAR_BYTES};
use rbr_recording::camera::{Camera, MODE_CHASE, MODE_START_ORBIT};
use rbr_recording::clock::StepClock;
use rbr_recording::dash::DSH1;
use rbr_recording::flow::Flow;
use rbr_recording::input::{Input, Payload, ACCEPT_MESSAGE, RETIRE};
use rbr_recording::live as records;
#[cfg(test)]
use rbr_recording::menu::Menu;
use rbr_recording::pacenote::{self, PCN1};
use rbr_recording::particles;
#[cfg(test)]
use rbr_recording::school;
#[cfg(test)]
use rbr_recording::school::School;
use rbr_recording::sound::{TyreMax, SND1};
use rbr_recording::{CONTROL_BYTES, MAGIC};
use rbr_school::SchoolRun;
use rbr_session::{LapRules, TimingEvent};
use std::panic::{self, AssertUnwindSafe};

mod picture;
pub(crate) use picture::hud_gear;
mod car_data;
mod physical_telemetry;
mod realtime;
mod record;
mod simhub;
mod start;
pub(crate) mod telemetry;

pub use simhub::SimHub;
pub use start::RallyNext;
pub use telemetry::Telemetry;

pub use realtime::{serve_frames, serve_realtime, serve_replay, Pace};

use picture::{callouts, last_per_wheel, pace_callouts, race_hud, split_record, with_emits, Picture};

/// The boot's stepping: the gameplay loop and the Rust physics, one substep per payload.
pub struct Live<'a> {
    playback: Playback,
    /// The booted stage's world handle (`--physics physical`'s car-less boot), for our car's queries.
    world_handle: Option<rbr_world::WorldHandle>,
    game: Game,
    /// Whether the car's physics has its model's origin ([`boot::Race::at_model_origin`]), which HUB1 sends then.
    rooted: bool,
    stage: &'a StageData,
    /// The frame clock's timer reading, [`Self::frame_seconds`] on per payload.
    now: f64,
    /// The wall time one payload period stands for: one step unless [`Live::pace`] sets it. An input payload stands
    /// for `Input::frames` periods.
    frame_seconds: f64,
    /// The step clock record (CLK1): the physics step (the image's `MaxTimeStep`, or the retail constant when the
    /// image has none) and the load settle's steps.
    clock: StepClock,
    /// The image's step.
    start: u32,
    /// Steps answered so far.
    answered: u32,
    /// Countdown frames answered so far (no step).
    waited: u32,
    /// The last good frame, answered again once the run has stopped.
    last: Picture,
    /// The car's control the last step took (CTL1).
    control: [u8; CONTROL_BYTES],
    /// What the frames since the last picture emitted ([`Live::picture`]).
    pending: Pending,
    /// The outside-assistance penalties the race clock added so far.
    penalties: f32,
    /// The race's wetness (`Weather::wetness`, 0 dry).
    wetness: u32,
    stopped: bool,
    /// The handles of the detachable car parts (the boot's image).
    detach: Vec<(u32, u32)>,
    /// The `.trk` driveline values (the car's distance in the dash record).
    track: Vec<f32>,
    /// The points of the stage's script characters' collision boxes ([`crate::colliders`]), for the physical car.
    characters: Vec<[f32; 3]>,
    /// The rally school's lesson (`--school`), the mode's rules the game runs with, and as it was at the start
    /// ([`Live::restart`]).
    school: Option<SchoolRun>,
    initial_school: Option<SchoolRun>,
    /// A circuit session's lap rules (`--laps`), likewise.
    laps: Option<LapRules>,
    initial_laps: Option<LapRules>,
    /// The lap rules' events since [`Live::take_lap_events`].
    lap_events: Vec<TimingEvent>,
    /// The rally school's verdict at the drive's end (`race_end`), for the answers' SCH1 record; none before
    /// the end, and [`Live::restart`] clears it.
    school_verdict: Option<u32>,
    /// The last answer's school state, for the SCH1 record's stop flag (the flow's step emits a stop; only a
    /// state change is visible across the process boundary). [`Live::restart`] clears it.
    school_state: Option<u32>,
    /// The player's stage record and personal best (`--saves`).
    saves: Option<Saves>,
    /// The start clock's time of day, s after midnight (`set_start_clock`).
    time_of_day: Option<f64>,
    /// The start clock's time of day at the stage's start: [`Live::restart`] restores it.
    initial_time_of_day: Option<f64>,
    /// The memory at the stage start, after the load settle: an in-process restart writes it back.
    initial: rbr_physics::step::runner::RunSnapshot,
    /// The settled game at the stage start: an in-process restart plays it again.
    initial_game: Game,
    /// The frame clock at the stage start, before the first answer.
    boot_now: f64,
    /// What follows a championship stage (`set_rally_next`): its end page's choice and text.
    rally_next: RallyNext,
    /// The rally's files ([`Live::report`]).
    rally_files: rally::Files,
    /// NGP's UDP telemetry (`--telemetry-udp`): a packet after each driving frame.
    telemetry: Option<Telemetry>,
    /// SimHub's packet (`--simhub`).
    simhub: Option<SimHub>,
    /// `--ffb-tyres`: the wheel's force from the front tyres (`tyre_ffb`), each wheel's mechanical trail its own from
    /// the steering geometry, in place of NGP's.
    ffb_tyres: Option<crate::ngp_ffb::Levers>,
    /// The texture's weight the pause menu's FORCE turns on ([`Live::set_ffb_model`]): the command's, else 1.
    ffb_weight: f32,
    /// `--ffb-surface`: the road's texture added to the force from the tyres (`surface_ffb`).
    ffb_surface: Option<rbr_ffb::surface_ffb::Texture>,
    /// `--physics physical`: our physical car, stepped in place of NGP's ([`Live::set_physical_car`]); NGP's car
    /// stays parked in the booted world, its image read only for the stage and the static words.
    physical: Option<Physical>,
}

/// What follows a championship stage (`--rally-next`): the end page of a finish in a car that can't drive is 0x18
impl<'a> Live<'a> {
    /// Answers one payload with the frame and HUD record after its step, as `harness/live.py` writes them.
    pub fn answer(&mut self, payload: &[u8; CONTROL_BYTES]) -> Result<Vec<u8>, String> {
        self.answer_over(payload, 1)
    }

    /// [`Live::answer`], a recorded payload standing for `periods` payload periods (`--pilot autopilot` in a frame
    /// of a viewer behind real time, `Input::frames`); an input payload's own periods are its `frames`.
    pub fn answer_over(&mut self, payload: &[u8; CONTROL_BYTES], periods: u32) -> Result<Vec<u8>, String> {
        let (pre, substeps) = self.run(payload, periods, true)?;
        Ok(self.answer_bytes(payload, pre, substeps))
    }

    /// The frame of [`Live::answer_over`] without its answer, and with `picture` its records: the step it started
    /// at and the substeps it counts.
    fn run(&mut self, payload: &[u8; CONTROL_BYTES], periods: u32, picture: bool) -> Result<(u32, u32), String> {
        let pre = self.start + self.answered;
        let control = match Payload::read(payload).map_err(|e| format!("step {pre}: {e}"))? {
            Payload::Input(input) => Control::Input(input),
            Payload::Recorded(words) => Control::Recorded(
                QuantizedControl::from_payload(words)
                    .ok_or_else(|| format!("step {pre}: the recorded payload is not quantized"))?,
                words[6],
                periods.max(1),
            ),
        };
        let mut substeps = 1;
        // Once the race is over (state 9, its end page) the game steps the car no more: the answers repeat the last
        // frame, whose split record says the race is over.
        if !self.stopped && self.game.stage().state() != State::Ended {
            match if picture { self.step(control) } else { self.frame(control) } {
                Ok(stepped) => substeps = stepped,
                Err(stop) => {
                    eprintln!("rbr-standalone: {stop}; the car is frozen at its last good frame");
                    self.stopped = true;
                }
            }
        } else {
            // A repeated frame: its step's events (callouts, tyre payloads, the flow's) are not sent again.
            self.last.pace = pacenote::to_bytes(&[]);
            self.last.tyres = particles::record(&[]);
            self.last.flow = Flow::default().to_bytes();
        }
        self.answered += substeps;
        self.send_simhub(self.frame_seconds * f64::from(periods.max(1)), false);
        Ok((pre, substeps))
    }

    /// The answer of a frame that echoes `payload` and ran `substeps` from step `pre`: the frame and HUD record and
    /// the tagged records of the last picture.
    fn answer_bytes(&mut self, payload: &[u8; CONTROL_BYTES], pre: u32, substeps: u32) -> Vec<u8> {
        let camera = match self.game.start_camera().and_then(|c| c.angle()) {
            Some(angle) => Camera { mode: MODE_START_ORBIT, angle },
            None => Camera { mode: MODE_CHASE, angle: 0.0 },
        }
        .record();
        let clock = self.clock.record();
        let menu = self.menu().record();
        let school = self.school_record();
        let laps = self.laps_record();
        let mut out = Vec::new();
        for word in [MAGIC, pre, pre + substeps, substeps, CAR_BYTES as u32] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(payload);
        out.extend_from_slice(&self.last.body);
        out.extend_from_slice(&self.last.hud);
        out.extend_from_slice(&self.last.damage);
        out.extend_from_slice(&self.last.tyres);
        out.extend_from_slice(&self.last.events);
        out.extend_from_slice(&self.last.detached);
        out.extend_from_slice(&self.last.doors);
        records::write_record(&mut out, SND1, &self.last.sound);
        records::write_record(&mut out, PCN1, &self.last.pace);
        out.extend_from_slice(&self.last.splits);
        records::write_record(&mut out, DSH1, &self.last.dash);
        out.extend_from_slice(&camera);
        out.extend_from_slice(&clock);
        out.extend_from_slice(&self.last.flow);
        out.extend_from_slice(&self.last.steering);
        out.extend_from_slice(&self.last.ngp_sound);
        out.extend_from_slice(&self.last.gearbox);
        out.extend_from_slice(&self.last.hub);
        out.extend_from_slice(&menu);
        if let Some(school) = school {
            out.extend_from_slice(&school);
        }
        if let Some(laps) = laps {
            out.extend_from_slice(&laps);
        }
        out.extend_from_slice(&self.last.fmod_block);
        out.extend_from_slice(&self.last.carried);
        records::write_record(&mut out, records::CTL1, &self.control);
        out.extend_from_slice(&records::SCN1);
        out.extend_from_slice(&(self.last.scenery.len() as u32).to_le_bytes());
        for pose in &self.last.scenery {
            out.extend_from_slice(&pose.handle.to_le_bytes());
            for value in pose.position.into_iter().chain(pose.orientation) {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out
    }

    /// The last answer's PTC1 and PEV1 records (`events_out`), and whether the run has stopped.
    pub fn particle_records(&self) -> ([&[u8]; 2], bool) {
        ([&self.last.tyres, &self.last.events], self.stopped)
    }

    /// The gameplay loop.
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The rally school's lesson, on a lesson's drive.
    pub fn school(&self) -> Option<&SchoolRun> {
        self.school.as_ref()
    }

    /// The lap rules, on a circuit session's drive.
    pub fn laps(&self) -> Option<&LapRules> {
        self.laps.as_ref()
    }

    /// The circuit session's timing events since the last call (the laps' and sectors'), in order.
    pub fn take_lap_events(&mut self) -> Vec<TimingEvent> {
        std::mem::take(&mut self.lap_events)
    }

    /// Takes the lap rules' events after a frame: a completed lap that is the best is offered to the best laps.
    fn collect_lap_events(&mut self) {
        let Some(laps) = self.laps.as_mut() else { return };
        let events = laps.take_events();
        for event in &events {
            let TimingEvent::Lap { time, best: true, .. } = *event else { continue };
            let sectors = laps.timing().best_sector_times();
            if let Some(Err(e)) = self.saves.as_mut().map(|saves| saves.lap(time, sectors)) {
                eprintln!("the best lap was not saved: {e}");
            }
        }
        self.lap_events.extend(events);
    }

    /// Our physical car, when it steps in place of NGP's (`--physics physical`).
    pub(crate) fn physical(&self) -> Option<&Physical> {
        self.physical.as_ref()
    }

    /// The physics runner the live run steps: readers take it, not the image.
    pub fn runner(&self) -> &rbr_physics::step::runner::Runner {
        &self.playback.runner
    }

    /// The booted stage's world handle: a physical live's (from its car-less boot).
    pub fn world_handle(&self) -> &rbr_world::WorldHandle {
        self.world_handle.as_ref().expect("a physical live holds its world handle")
    }

    /// The handle a physical-car query reads: the booted world's where held, else a snapshot of the runner's
    /// held state (into `snapshot`, which the caller keeps alive for the query's span).
    fn handle<'w>(&'w self, snapshot: &'w mut Option<rbr_world::WorldHandle>) -> &'w rbr_world::WorldHandle {
        if let Some(handle) = &self.world_handle {
            return handle;
        }
        snapshot.insert(self.playback.runner.world_handle())
    }

    /// Keeps the steering torque adds for [`Live::take_steer_torques`] (`--steer-breakdown` on the autopilot).
    pub(crate) fn keep_steer_torques(&mut self) {
        self.playback.runner.keep_steer_torques = true;
    }

    /// The steering torque adds kept since the last call ([`rbr_physics::step::runner::Runner::take_steer_torques`]).
    pub(crate) fn take_steer_torques(&self) -> Vec<rbr_physics::wheel::layout::SteerTorque> {
        self.playback.runner.take_steer_torques()
    }

    /// The step clock (CLK1): the physics step and the load settle's steps.
    pub fn step_clock(&self) -> StepClock {
        self.clock
    }

    /// The step the next payload feeds.
    pub fn next_step(&self) -> u32 {
        self.start + self.answered
    }

    /// Makes each payload a game frame of `seconds` of wall time (the viewer's payload period), which the frame clock
    /// splits into whole steps of `dt`. Without it a payload is one step, as the autopilot and the recorded checks want.
    pub fn pace(&mut self, seconds: f64) {
        self.frame_seconds = seconds;
    }

    /// The player's stage record and personal best (`--saves`), compared in the split record and written at the end.
    /// A profile written at the race's end that had no file holds the built-in new-profile grid ([`Grid::loaded`],
    /// the wheel without its speed fade).
    /// The profile's input filter grid replaces the settings' as `E20ReadProfile` reads it
    /// ([`Grid::from_profile`]).
    pub fn set_saves(&mut self, mut saves: Saves) {
        match saves.filter() {
            Some(filter) => {
                if let Some(grid) = Grid::from_profile(&filter) {
                    self.game.set_filter_grid(grid);
                }
            }
            None => saves.set_new_filter(Grid::loaded(&Ini::default()).without_wheel_fade().to_profile()),
        }
        // A circuit session beats the profile's best lap on this circuit.
        if let (Some(best), Some(laps)) = (saves.best_lap(), self.laps.as_mut()) {
            laps.seed_best(best.lap, best.sectors.clone());
            self.initial_laps.clone_from(&self.laps);
        }
        self.saves = Some(saves);
    }

    /// The wheel's force from the front tyres from here on (`--ffb-tyres`), each wheel's mechanical trail its own from
    /// the steering geometry. With `surface`, the road's texture at that weight added (`--ffb-surface`). The pause
    /// menu turns it on with these.
    pub fn set_ffb_tyres(&mut self, surface: Option<f32>) {
        self.ffb_weight = surface.unwrap_or(self.ffb_weight);
        self.set_ffb(true, surface);
    }

    /// The wheel's force model from the next frame on, from the pause menu's FORCE (`rbr_recording::realtime::FORCE`'s bits): NGP's,
    /// or the front tyres' with the command's texture weight ([`Live::set_ffb_tyres`]).
    pub fn set_ffb_model(&mut self, bits: u32) {
        use rbr_recording::realtime::{FORCE_SURFACE, FORCE_TYRES};
        let on = |bit: u32| bits & bit != 0;
        if let Some(car) = self.physical.as_mut() {
            // Its force is always its tyres' (about their steering lines), whatever the menu's model; the texture follows the menu.
            let texture = on(FORCE_SURFACE).then_some(self.ffb_weight);
            car.set_texture(texture);
            let state = if texture.is_some() { "with" } else { "without" };
            eprintln!("rbr-standalone: the physical car's wheel force from the next frame: its tyres', {state} the road's texture");
            return;
        }
        let tyres = on(FORCE_TYRES);
        let surface = (tyres && on(FORCE_SURFACE)).then_some(self.ffb_weight);
        self.set_ffb(tyres, surface);
        let model = match (tyres, surface.is_some()) {
            (false, _) => "NGP's",
            (true, true) => "from the tyres, with the road's texture",
            (true, false) => "from the tyres, no texture",
        };
        eprintln!("rbr-standalone: the wheel's force from the next frame: {model}");
    }

    fn set_ffb(&mut self, tyres: bool, surface: Option<f32>) {
        self.ffb_tyres = tyres.then(crate::ngp_ffb::Levers::default);
        self.playback.runner.keep_steer_torques = tyres;
        self.ffb_surface = surface.map(rbr_ffb::surface_ffb::Texture::new);
    }

    /// Ours for a gamepad stick and the keys beside the filter's grid (`--stick-steering`, `--key-steering`), kept by
    /// a restart and by a profile's grid ([`Live::set_saves`]).
    pub fn set_steering(&mut self, steering: Steering) {
        self.game.set_steering(steering);
        self.initial_game.set_steering(steering);
    }

    /// The force the wheel gets for the car's state, in [-1, 1] before the player's settings and the racing gate:
    /// NGP's, or with `--ffb-tyres` the front tyres' (`tyre_ffb::force`), with `--ffb-surface` the road's texture
    /// added (`surface_ffb`: it folds the steps since the last call in, so a second call in a frame gives the same
    /// force; the tyres' keep their caster part the same way). NGP's reads the car's store over the held typed
    /// state, without lowering it (it runs after every frame).
    pub fn wheel_force(&self) -> f32 {
        if let Some(car) = &self.physical {
            return car.wheel_force();
        }
        let runner = &self.playback.runner;
        if let Some(levers) = &self.ffb_tyres {
            let adds = runner.take_steer_torques();
            let texture = self.ffb_surface.as_ref().map_or(0.0, |t| {
                crate::ngp_ffb::fold_texture(t, runner, &adds, self.clock.step);
                t.torque()
            });
            levers.fold(runner, &adds);
            let tyres = levers.torque(runner);
            return crate::ngp_ffb::force(runner, tyres + texture);
        }
        rbr_physics::step::read::ngp_wheel_force(runner)
    }

    /// The start clock's time of day at the stage's start, s after midnight (`rbr_gameplay::weather::start_clock`); each
    /// frame adds its time, and [`Live::restart`] restores the start's.
    pub fn set_start_clock(&mut self, seconds: f32) {
        self.time_of_day = Some(f64::from(seconds));
        self.initial_time_of_day = self.time_of_day;
    }

    /// `--physics physical`: `car` (built from `spec`) steps in place of NGP's car from here on, placed at the boot's
    /// start and settled there at the game's step; its wheel force is its front tyres' about their steering lines
    /// ([`rerbr_car_contract::SteerRead`]), through NGP's curve at the car's sensitivity (the boot's setup word, read once), with `surface`
    /// the road's texture at that weight added (`--ffb-surface`). The player's
    /// `aids` (the race's clutch help and automatic gears) work in front of the car.
    pub fn set_physical_car(
        &mut self,
        car: rerbr_car_physics::Car,
        spec: &rbr_car_spec::car::Car,
        surface: Option<f32>,
        aids: rerbr_car_physics::aids::Settings,
        rest: physical::Rest,
    ) {
        self.ffb_weight = surface.unwrap_or(self.ffb_weight);
        let mut snapshot = None;
        let handle = self.handle(&mut snapshot);
        let boot = handle.start_pose().unwrap_or_else(|| rbr_physics::step::read::car_pose(&self.playback.runner));
        let start = physical::start_pose(&car, boot, handle);
        let line = physical::drive_line(handle, &self.stage.track);
        let mut world = rbr_world::StageWorld::new(handle);
        let mut car = Physical::new(car, spec, line, start, None).with_aids(aids).with_contacts(
            StageObjects { characters: self.characters.clone(), ..physical::scenery(handle) },
            Some((&mut world, self.clock.step)),
        );
        car.set_ffb(rest.sensitivity);
        car.set_rest(rest);
        car.set_texture(surface);
        self.physical = Some(car);
        self.last = self.first_physical_picture();
    }

    /// `--physics physical`: the damage the body's impacts do to the physical car ([`physical::race_damage`]).
    pub fn set_physical_damage(&mut self, damage: physical::Damage) {
        if let Some(car) = self.physical.take() {
            let mut car = car.with_damage(damage);
            // Parts damaged at the start (a championship's carried damage) change the car's linkage and drive: it
            // stands on them, settled again as at the build.
            if car.damaged_parts() {
                let mut snapshot = None;
                let handle = self.handle(&mut snapshot);
                let mut world = rbr_world::StageWorld::new(handle);
                car.place(Some((&mut world, self.clock.step)));
            }
            self.physical = Some(car);
            self.last = self.first_physical_picture();
        }
    }

    /// The damage the car carries out of the stage ([`rally::stage_out`]): the physical car's, else NGP's handler's.
    pub fn carried_damage(&self) -> rbr_gameplay::car_damage::CarriedDamage {
        match self.physical.as_ref().and_then(Physical::damage) {
            Some(damage) => damage.carried(),
            None => rbr_physics::step::read::carried_damage(&self.playback.runner),
        }
    }

    /// Whether the car can still drive (`CCarDamageHandler::Test3B20`), by the physical car's damage where it has any.
    pub fn drivable(&self) -> bool {
        match self.physical.as_ref().and_then(Physical::damage) {
            Some(damage) => damage.drivable(),
            None => rally::drivable(&self.playback.runner),
        }
    }

    /// The stage's end as the rally takes it ([`rally::stage_out`] on this car).
    pub fn stage_out(&self, end: rbr_gameplay::flow::StageEnd, false_start: bool) -> rally::StageOut {
        let wear = self.physical.as_ref().map_or([0.0; 4], |car| car.tyres().map(|t| t.wear));
        rally::stage_out(self.carried_damage(), self.drivable(), wear, end, false_start)
    }

    /// The rally's files the stage writes as it goes ([`rally::Files`]).
    pub fn set_rally_files(&mut self, files: rally::Files) {
        self.rally_files = files;
    }

    /// Writes the rally's files as the stage stands: nothing before the go, the stage is still to drive then.
    pub fn report(&self) -> Result<(), String> {
        if matches!(self.game.stage().state(), State::Setup | State::Load | State::Countdown) {
            return Ok(());
        }
        let out = self.stage_out(self.game.end_now(), self.game.race_clock().jumped);
        rally::write(&out, self.rally_files.damage.as_deref(), self.rally_files.result.as_deref())
    }

    /// [`Live::report`] during the drive: written again when the viewer closes, so an error is only said.
    fn report_so_far(&self) {
        if let Err(e) = self.report() {
            eprintln!("rbr-standalone: {e}");
        }
    }

    /// The physical car's picture before anything drove (the countdown repeats it), as [`Live::first_picture`] is
    /// NGP's.
    fn first_physical_picture(&self) -> Picture {
        let splits = split_record(&self.game, self.stage, None);
        let mut last = self.physical_picture(race_hud(self.game.race_clock(), 0.0), &splits);
        last.dash = self.dash((None, None), &[]);
        last
    }

    /// The answer's records for the physical car, all from the car ([`Picture::physical`]).
    fn physical_picture(&self, race: rbr_recording::hud::RaceHud, splits: &rbr_recording::splits::Splits) -> Picture {
        Picture::physical(self.physical.as_ref().expect("the physical car"), self.rooted, race, splits)
    }

    /// What follows the championship stage (`--rally-next`).
    pub fn set_rally_next(&mut self, next: RallyNext) {
        self.rally_next = next;
    }

    /// Sends NGP's UDP telemetry packet after each driving frame (`--telemetry-udp`; not for a replay).
    pub fn set_telemetry(&mut self, telemetry: Telemetry) {
        self.telemetry = Some(telemetry);
    }

    /// Sends SimHub's packet (`--simhub`; not for a replay).
    pub fn set_simhub(&mut self, simhub: SimHub) {
        self.simhub = Some(simhub);
    }

    /// The car's values the HUD's records and SimHub's packet share, from the car that drives.
    fn car_data(&self) -> car_data::CarData {
        match &self.physical {
            Some(car) => car_data::CarData::physical(car),
            None => car_data::CarData::ngp(&self.playback.runner),
        }
    }

    /// NGP's telemetry packet after the stage's `steps`th driving step, from the car that drives.
    fn packet(&self, steps: u32) -> telemetry::Packet {
        let frame = telemetry::Frame {
            map: self.stage.number,
            car: self.stage.car,
            track: &self.track,
            control: &self.control,
        };
        match &self.physical {
            Some(car) => physical_telemetry::packet(car, &self.game, &frame, steps),
            None => {
                let state = rbr_physics::step::read::telemetry_state(&self.playback.runner);
                telemetry::packet(&state, &self.game, &frame, steps)
            }
        }
    }

    /// SimHub's packet when one is due after `seconds` of the drive, or now for a drive that is paused.
    fn send_simhub(&mut self, seconds: f64, paused: bool) {
        // A run that stopped has no car to read.
        if self.stopped {
            return;
        }
        let Some(mut simhub) = self.simhub.take() else { return };
        if simhub.due(seconds) || paused {
            let keys = self.game.markers().keys();
            let at = |tag| keys.iter().find(|k| k.tag == tag).map(|k| k.distance);
            let stage = simhub::Stage {
                name: simhub.stage.clone(),
                ends: at(rbr_formats::markers::TAG_START).zip(at(rbr_formats::markers::TAG_FINISH)),
                splits: self.game.result().splits.to_vec(),
            };
            let state = self.game.stage().state();
            let session = (state != State::Ended, paused || state == State::Menu, state == State::Driving && !paused);
            simhub.send(session, &self.car_data(), &self.packet(0), &stage);
        }
        self.simhub = Some(simhub);
    }

    /// Whether the player's records are kept (`--saves`).
    pub fn has_saves(&self) -> bool {
        self.saves.is_some()
    }

    /// Whether a step stopped the run (the answers repeat the last good frame since).
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// One frame: the payload's control through the gameplay loop, and the Rust physics on the image's memory.
    /// Returns the steps it ran: 0 for a frame of the countdown.
    fn step(&mut self, control: Control) -> Result<u32, String> {
        let substeps = self.frame(control)?;
        if substeps > 0 {
            self.picture();
        }
        Ok(substeps)
    }

    /// [`Live::step`] without the picture: the frame's events are kept for the next [`Live::picture`] (a real-time
    /// answer stands for the frames of its 7 ms).
    fn frame(&mut self, control: Control) -> Result<u32, String> {
        let (word6, periods) = match control {
            Control::Recorded(_, word6, periods) => (word6, periods),
            Control::Input(input) => (0, u32::from(input.frames.max(1))),
        };
        let seconds = self.frame_seconds * f64::from(periods);
        self.now += seconds;

        // The viewer's call for help goes through the game's gate, as the pause menu's does.
        let input = match control {
            Control::Recorded(control, ..) => FrameInput {
                replay_control: Some(QuantizedControl { flags: control.flags & !CALL_FOR_HELP, ..control }),
                replay_tail: Some(QuantizedControl { flags: 0, ..control }),
                help_call: control.flags & CALL_FOR_HELP != 0,
                acknowledge: true,
                confirm: true,
                ..FrameInput::default()
            },
            Control::Input(input) => FrameInput {
                raw: poll(
                    &input,
                    &self.physical.as_ref().map_or_else(
                        || rbr_physics::step::read::poll_state(&self.playback.runner),
                        Physical::poll_state,
                    ),
                ),
                help_call: input.flags & CALL_FOR_HELP != 0,
                acknowledge: input.flags & ACCEPT_MESSAGE != 0,
                confirm: input.flags & ACCEPT_MESSAGE != 0,
                retire: input.flags & RETIRE != 0,
                ..FrameInput::default()
            },
        };
        let runs = self.playback.runner.runs();
        let mut tyre_max = self.pending.tyre_max;
        let events = panic::catch_unwind(AssertUnwindSafe(|| {
            let rules = &mut (&mut self.school, &mut self.laps);
            match self.physical.as_mut() {
                // Our car: one car step per game step, against the booted stage.
                Some(car) => {
                    let start_pending = self.game.race_clock().start_pending(self.game.assist_settings());
                    let snapshot;
                    let handle = match &self.world_handle {
                        Some(handle) => handle,
                        None => {
                            snapshot = self.playback.runner.world_handle();
                            &snapshot
                        }
                    };
                    let mut world = rbr_world::StageWorld::new(handle);
                    let mut physics = PhysicalStep {
                        car,
                        world: &mut world,
                        handle,
                        track: &self.stage.track,
                        dt: self.clock.step,
                        start_pending,
                    };
                    self.game.frame_with(self.now, input, &mut physics, rules)
                }
                None => {
                    let mut physics = Runner {
                        playback: &self.playback,
                        track: &self.stage.track,
                        own_step: false,
                        word6,
                        substeps: 1,
                        tyre_max,
                    };
                    let events = self.game.frame_with(self.now, input, &mut physics, rules);
                    tyre_max = physics.tyre_max;
                    events
                }
            }
        }))
        .map_err(|e| self.stop_text(e.as_ref(), runs))?;
        self.pending.tyre_max = tyre_max;
        self.collect_lap_events();
        self.time_of_day = self.time_of_day.map(|t| t + seconds);
        if events.substeps.is_empty() && events.tick_state == State::Countdown {
            self.waited += 1;
            // The start board's clock runs during the start orbit.
            self.last.dash = self.dash((None, None), &[]);
            if events.stage.state() == State::Driving {
                eprintln!(
                    "step {}: the driving starts after {} countdown frames",
                    self.start + self.answered,
                    self.waited
                );
                self.report_so_far();
            }
            return Ok(0);
        }
        let step = self.start + self.answered;
        if events.substeps.is_empty() && (events.tick_state == State::Menu || events.flow.end.is_some()) {
            // A message box's pause: no step; the box's accept ends the race. The pause menu's retire ends it too,
            // with no step.
            if let Some(end) = events.flow.end {
                self.race_end(step, &end);
                self.last.splits = split_record(&self.game, self.stage, self.saves.as_ref()).to_bytes();
            }
            self.last.flow = self.flow_record(&events.flow);
            return Ok(0);
        }
        if events.substeps.is_empty() {
            return Err(format!("step {step}: Game ran no substeps"));
        }
        let substeps = events.substeps.len() as u32;
        // The driving steps: the load settle's have no control.
        let driving = events.substeps.iter().filter(|s| s.control.is_some()).count() as u32;
        if let Some(control) = events.substeps.iter().rev().find_map(|s| s.control) {
            for (bytes, word) in self.control.chunks_exact_mut(4).zip(control.words()) {
                bytes.copy_from_slice(&word.unwrap_or(0).to_le_bytes());
            }
        }
        for code in events.substeps.iter().filter_map(|s| s.outside_assistance) {
            eprintln!("step {step}: outside assistance, code {code}");
            if let Some(simhub) = self.simhub.as_mut() {
                simhub.jumped();
            }
        }
        if events.flow.finish_line {
            eprintln!("step {step}: the finish line, race time {} s", events.race_clock.time as f32);
            self.finish_line(step);
        }
        if events.flow.helicopter_called {
            eprintln!("step {step}: the rescue helicopter is called");
        }
        if let Some(message) = events.flow.message {
            eprintln!("step {step}: the message box {} is up, the game waits for its accept", message.key());
        }
        if let Some(end) = events.flow.end {
            self.race_end(step, &end);
        }
        if let Some(penalty) = events.clock_events.penalty {
            self.penalties += penalty;
            eprintln!("step {step}: penalty {penalty} s, race time {} s", events.race_clock.time as f32);
        }
        let pending = &mut self.pending;
        pending.substeps += substeps;
        pending.marker_events.extend(events.marker_events);
        pending.race_clock = Some(events.race_clock);
        let (flow, new) = (&mut pending.flow, events.flow);
        flow.end = flow.end.or(new.end);
        flow.finish_line |= new.finish_line;
        flow.rally_incident |= new.rally_incident;
        flow.helicopter_called |= new.helicopter_called;
        flow.message = flow.message.or(new.message);
        if let Some(mut telemetry) = self.telemetry.take_if(|_| driving > 0) {
            telemetry.send(driving, |steps| self.packet(steps));
            self.telemetry = Some(telemetry);
        }
        Ok(substeps)
    }

    /// The answer's records after the frames since the last picture that stepped: the car, its events and each
    /// wheel's last tyre payload.
    fn picture(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        let Some(race_clock) = pending.race_clock else { return };
        if self.physical.is_some() {
            // Our car: no tyre particles, damper payloads, engine fires or particle events (NGP's image never
            // steps, so its queues stay empty; `notes/physical-live-plan.md`).
            let splits = split_record(&self.game, self.stage, self.saves.as_ref());
            self.last = self.physical_picture(race_hud(race_clock, self.penalties), &splits);
            // The body's hits since the last picture, as PEV1's `CSigCarDamage` events (the NGP car's come from the
            // runner's particle state).
            let mut hits: Vec<_> = self
                .physical
                .as_mut()
                .map(Physical::take_impacts)
                .unwrap_or_default()
                .iter()
                .map(|hit| (particles::CAR_DAMAGE, hit.payload()))
                .collect();
            // The rims on the ground now (a flat tyre's), which throw sparks.
            hits.extend(self.physical.iter().flat_map(Physical::rim_grinds).map(|r| (particles::RIM, r.payload())));
            self.last.events = particles::events_record(&hits);
            // The damage rules' engine fires and speech codes (the co-driver's damage calls), as NGP's emits are.
            if let Some((fires, speech)) = self.physical.as_mut().map(Physical::take_damage_emits) {
                self.last.sound = picture::with_damage_emits(&self.last.sound, fires, speech);
            }
        } else {
            let mut tyres = self.playback.runner.take_tyre_particles();
            if pending.substeps > 1 {
                tyres = last_per_wheel(tyres);
            }
            let splits = split_record(&self.game, self.stage, self.saves.as_ref());
            // The wheel frame finish's damper reset, which the physics step does not run: emit each strut's payload
            // as a typed event and reset its words, so SND1 carries the frame's payloads as the original's signal
            // traffic does ([`rbr_physics::step::read::damper_payloads`], unheld pointers, lowered once after the reset).
            let dampers = rbr_physics::step::read::damper_payloads(&self.playback.runner);
            self.last = Picture::of(
                &self.playback.runner,
                self.rooted,
                race_hud(race_clock, self.penalties),
                &splits,
                self.stage.interactive_handle_end,
                &tyres,
                &self.detach,
                dampers,
            );
            let runner = &self.playback.runner;
            self.last.sound =
                with_emits(&self.last.sound, runner.take_engine_fires(), runner.take_speech(), pending.tyre_max);
            self.last.events =
                particles::events_record(&rbr_physics::step::read::particle_state(&self.playback.runner));
        }
        self.last.pace = pacenote::to_bytes(&callouts(&pending.marker_events, self.game.markers()));
        let signals = match self.physical.as_mut() {
            Some(car) => car.take_hud_signals(),
            None => self.playback.runner.take_hud_signals(),
        };
        let pace = pace_callouts(&pending.marker_events);
        self.last.flow = self.flow_record(&pending.flow);
        self.last.dash = self.dash(signals, &pace);
        if self.ffb_tyres.is_some() {
            if let Ok(steering) = rbr_recording::ffb::Steering::from_record(&self.last.steering) {
                self.last.steering = rbr_recording::ffb::Steering { force: self.wheel_force(), ..steering }.to_bytes();
            }
        }
    }
}

/// What the frames since the last picture emitted: their steps, callouts and flow events, the race clock after the
/// last and the tyre terms' fold.
#[derive(Default)]
struct Pending {
    substeps: u32,
    marker_events: Vec<MarkerEvent>,
    flow: FlowEvents,
    race_clock: Option<RaceClock>,
    tyre_max: TyreMax,
}

/// A payload's control: the viewer's device poll, or a recorded car control (its quantized bytes and word 6).
#[derive(Clone, Copy)]
enum Control {
    Input(Input),
    /// The control, the payload's word 6 and the payload periods it stands for.
    Recorded(QuantizedControl, u32, u32),
}

/// The poll (`USInputManagerImpl::Tic`, 0x4cbf50) of the viewer's input: the values as the devices give them and the
/// filter's cell per channel; the call for help goes to the game's gate instead (`FrameInput::help_call`). NGP's poll
/// (`0x1003c450`) writes a selected gear as the gear plus one, which its handler takes off again, and with the automatic
/// gearbox off (`state.vcu_enabled`) adds its direct gear rule ([`ngp_direct_gears`]) over the gear actions.
fn poll(input: &Input, state: &rbr_physics::step::read::PollState) -> Raw {
    let flags = u32::from(input.flags & !(CALL_FOR_HELP | ACCEPT_MESSAGE | RETIRE));
    let gear = input.gear.saturating_add(1);
    let (flags, gear) = if input.gears_bound == 0 || state.car_missing || state.vcu_enabled != 0 {
        (flags, gear)
    } else {
        let actions: [_; rbr_gameplay::control::GEAR_ACTIONS] = std::array::from_fn(|k| {
            let bit = 1 << k;
            (input.gears_bound & bit != 0).then_some(if input.gears_held & bit != 0 { 1.0 } else { 0.0 })
        });
        // The gear in use the last sensor data reported.
        ngp_direct_gears(flags, gear, &actions, state.gear_in_use)
    };
    Raw {
        flags,
        aux: u32::from(input.aux),
        byte2: 0,
        channels: [input.steering, input.throttle, input.brake, input.handbrake, input.clutch],
        gear,
        select: input.cells.map(u32::from),
    }
}

#[cfg(test)]
mod tests;
