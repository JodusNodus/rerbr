//! Starting a live run: from the boot image ([`Live::boot`]),
//! the load settle, and restarting it.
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

use super::picture::{damper_frame, dash, race_hud, split_record, Picture};
use super::{Live, Pending};
use crate::boot;
use crate::physics::physical::Standing;
use crate::physics::{boot_playback, boot_world, load_substeps, why, Runner};
use crate::stage::StageData;
use rbr_formats::data::Data;
use rbr_gameplay::filter::Grid;
use rbr_gameplay::format::Format;
use rbr_gameplay::game::{FrameInput, Game, PhysicsStep};
use rbr_gameplay::ini::Ini;
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::stage::{Stage, State};
use rbr_gameplay::tick::SETTLE_SUBSTEPS;
use rbr_physics::step::runner::Playback;
use rbr_recording::clock::StepClock;
use rbr_recording::sound::TyreMax;
use rbr_recording::CONTROL_BYTES;
use std::panic::{self, AssertUnwindSafe};

/// unless the stage is the rally's last (the season's stage index 5), and its text names the service or the next stage
/// (`CFailedSeasonFinishedWithBadCarUI::vf0c`, 0x5b6900).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RallyNext {
    #[default]
    Stage,
    Service,
    End,
}

impl RallyNext {
    pub fn parse(name: &str) -> Option<RallyNext> {
        match name {
            "stage" => Some(RallyNext::Stage),
            "service" => Some(RallyNext::Service),
            "end" => Some(RallyNext::End),
            _ => None,
        }
    }
}

impl<'a> Live<'a> {
    /// The boot's stepping (`--live --boot`): `race` on `name` from the stage start. The load settle runs here, as the
    /// headless boot runs it before its first driving frame. With `camera_go` the camera's start orbit gives the go
    /// during the payloads; without it the go is given here too.
    pub fn boot(
        data: &Data,
        name: &str,
        race: &boot::Race,
        stage: &'a StageData,
        settings: MarkerSettings,
        camera_go: bool,
    ) -> Result<Self, String> {
        Self::boot_with(data, name, race, stage, settings, camera_go, false)
    }

    /// [`Live::boot`] for our physical car (`--physics physical`): the stage alone ([`boot_world`]), no NGP car. The
    /// load's settle runs the game's frames with a standing sample at the stage's start; our car comes with
    /// [`Live::set_physical_car`].
    pub fn boot_physical(
        data: &Data,
        name: &str,
        race: &boot::Race,
        stage: &'a StageData,
        settings: MarkerSettings,
        camera_go: bool,
    ) -> Result<Self, String> {
        Self::boot_with(data, name, race, stage, settings, camera_go, true)
    }

    fn boot_with(
        data: &Data,
        name: &str,
        race: &boot::Race,
        stage: &'a StageData,
        settings: MarkerSettings,
        camera_go: bool,
        physical: bool,
    ) -> Result<Self, String> {
        let (playback, image, handle) = if physical {
            let (handle, image) = boot_world(data, stage, name, race)?;
            let mut playback = Playback::from_image(image.mem.clone(), image.physics, image.slot);
            playback.runner.set_water(image.water.clone());
            playback.runner.set_world(rbr_physics::step::runner::World {
                entities: handle.entities.clone(),
                defs: rbr_physics::store::defs::Defs { world: handle.defs.clone(), ..Default::default() },
                start: handle.start.expect("boot_world holds the start"),
                drive_line: handle.drive_line,
            });
            (playback, image, Some(handle))
        } else {
            let (playback, image) = boot_playback(data, stage, name, race, false)?;
            (playback, image, None)
        };
        let built: Vec<String> = image.built.iter().map(|(what, n)| format!("{what} {n}")).collect();
        eprintln!("rbr-standalone: boot built {}", built.join(", "));
        let dt = rbr_physics::step::read::max_time_step(&playback.runner);
        let mut game = new_game(
            Stage::quick_race(stage.number, stage.car).load_ready_with(load_substeps(&playback.runner)),
            stage,
            dt,
            settings,
        );
        let free_roam = stage.btb && race.laps.is_none() && rbr_btb::stage::free_roam(name);
        let camera_go = camera_go && !free_roam;
        if free_roam {
            game = game.with_free_roam();
        }
        if camera_go {
            game = game.with_camera_go();
        }
        game.set_assist_settings(race.assist_settings());
        let mut school = race.school(&stage.replay, &stage.school_strings);
        let mut laps = race.circuit(stage)?;
        // Without the camera, the go's two frames as the headless boot runs them: the second takes a step's time. A
        // lesson's brief waits for the first payload's confirm (`Stage::school_start`) instead, so its start, and the
        // ride's end at once, run through the answers as on the viewer.
        let go = !camera_go && !game.assist_settings().school();
        let now = if go { f64::from(dt) } else { 0.0 };
        let rules = &mut (&mut school, &mut laps);
        let settled = if physical {
            let mut standing = Standing::at(image.start.0, &stage.track);
            settle(&mut standing, &mut game, rules, go, now)?
        } else {
            let mut physics = Runner {
                playback: &playback,
                track: &stage.track,
                own_step: true,
                word6: 0,
                substeps: SETTLE_SUBSTEPS[0],
                tyre_max: TyreMax::default(),
            };
            settle(&mut physics, &mut game, rules, go, now)?
        };
        let mut live = Self::with(
            playback,
            game,
            race.at_model_origin(),
            stage,
            StepClock { step: dt, settle: settled },
            settled,
            image.detach,
            handle,
        );
        live.wetness = race.weather.wetness;
        live.characters = crate::colliders::colliders(data, name, race.map, crate::colliders::SEED);
        live.now = now;
        live.boot_now = now;
        live.initial_school.clone_from(&school);
        live.school = school;
        live.initial_laps.clone_from(&laps);
        live.laps = laps;
        Ok(live)
    }

    /// The race's wetness (`Weather::wetness`, 0 dry), for the test pilot's grip.
    pub fn wetness(&self) -> u32 {
        self.wetness
    }

    /// The first frame's records, before anything drove: the countdown repeats them.
    fn first_picture(
        playback: &Playback,
        game: &Game,
        rooted: bool,
        stage: &StageData,
        detach: &[(u32, u32)],
    ) -> Picture {
        let splits = split_record(game, stage, None);
        // Before any frame ran no reset has: the memory words stand as the step left them.
        let dampers = damper_frame(&playback.runner, &[]);
        let mut last = Picture::of(
            &playback.runner,
            rooted,
            race_hud(game.race_clock(), 0.0),
            &splits,
            stage.interactive_handle_end,
            &[],
            detach,
            dampers,
        );
        let track = stage.track_values.clone();
        // The countdown's frames repeat this one: its dash is the car's as it stands (not an empty record, whose
        // zero battery and engine would light the warnings).
        last.dash = dash(
            &rbr_physics::step::read::dash_state(&playback.runner),
            &stage.track,
            &track,
            game.markers().keys(),
            (None, None),
            &[],
            0,
            None,
        )
        .to_bytes();
        last
    }

    #[allow(clippy::too_many_arguments)]
    fn with(
        playback: Playback,
        game: Game,
        rooted: bool,
        stage: &'a StageData,
        clock: StepClock,
        start: u32,
        detach: Vec<(u32, u32)>,
        world_handle: Option<rbr_world::WorldHandle>,
    ) -> Self {
        let mut playback = playback;
        playback.runner.keep_tyre_particles = true;
        playback.runner.take_tyre_particles();
        playback.runner.take_particle_events();
        playback.runner.take_engine_fires();
        playback.runner.take_speech();
        playback.runner.take_damper_signals();
        let initial = playback.runner.snapshot();
        let initial_game = game.clone();
        // A stage without NGP's car has no picture before our car's ([`Live::set_physical_car`]).
        let last = match playback.runner.world() {
            Some(_) => Picture::default(),
            None => Self::first_picture(&playback, &game, rooted, stage, &detach),
        };
        let track = stage.track_values.clone();
        Self {
            playback,
            world_handle,
            game,
            stage,
            now: 0.0,
            frame_seconds: f64::from(clock.step),
            clock,
            start,
            answered: 0,
            waited: 0,
            last,
            control: [0; CONTROL_BYTES],
            pending: Pending::default(),
            penalties: 0.0,
            wetness: 0,
            stopped: false,
            detach,
            track,
            rooted,
            characters: Vec::new(),
            time_of_day: None,
            initial_time_of_day: None,
            school: None,
            initial_school: None,
            laps: None,
            initial_laps: None,
            lap_events: Vec::new(),
            school_verdict: None,
            school_state: None,
            saves: None,
            rally_next: RallyNext::default(),
            telemetry: None,
            simhub: None,
            ffb_tyres: None,
            ffb_weight: 1.0,
            ffb_surface: None,
            physical: None,
            initial,
            initial_game,
            boot_now: 0.0,
        }
    }

    /// Restarts the stage in process, as a fresh boot would start it: the memory and the settled game back to the
    /// stage start, and the race counters cleared. The player's setup (saves directory, profile, start clock,
    /// rally choice) stays, but the saves are re-armed (the next finish writes again, against the record as it now
    /// stands) and the start clock is restored to the stage's start.
    pub fn restart(&mut self) {
        // A stage without NGP's car has no memory to restore: its world is never stepped.
        if self.playback.runner.world().is_none() {
            self.playback.runner.restore(&self.initial);
        }
        self.game = self.initial_game.clone();
        self.school.clone_from(&self.initial_school);
        self.laps.clone_from(&self.initial_laps);
        self.lap_events.clear();
        // The best lap so far, this session's included, is what the restart beats.
        if let (Some(saves), Some(laps)) = (self.saves.as_ref(), self.laps.as_mut()) {
            if let Some(best) = saves.best_lap() {
                laps.seed_best(best.lap, best.sectors.clone());
            }
        }
        if let Some(saves) = self.saves.as_mut() {
            saves.rearm();
        }
        self.time_of_day = self.initial_time_of_day;
        if let Some(simhub) = self.simhub.as_mut() {
            simhub.restart();
        }
        self.playback.runner.take_tyre_particles();
        self.playback.runner.take_tyre_terms();
        self.playback.runner.take_particle_events();
        self.playback.runner.take_engine_fires();
        self.playback.runner.take_speech();
        self.playback.runner.take_damper_signals();
        // The road texture's travelled distance and filter: back to the start, so a restart feels as its replay does.
        if let Some(texture) = self.ffb_surface.as_ref() {
            texture.reset();
        }
        self.now = self.boot_now;
        self.answered = 0;
        self.waited = 0;
        self.control = [0; CONTROL_BYTES];
        self.pending = Pending::default();
        self.penalties = 0.0;
        self.stopped = false;
        self.school_verdict = None;
        self.school_state = None;
        if self.playback.runner.world().is_none() {
            self.last = Self::first_picture(&self.playback, &self.game, self.rooted, self.stage, &self.detach);
        }
        if self.physical.is_some() {
            // Our car back at the start, settled again (its own state is not in the restored memory).
            let snapshot;
            let handle = match &self.world_handle {
                Some(handle) => handle,
                None => {
                    snapshot = self.playback.runner.world_handle();
                    &snapshot
                }
            };
            let mut world = rbr_world::StageWorld::new(handle);
            if let Some(car) = self.physical.as_mut() {
                car.place(Some((&mut world, self.clock.step)));
            }
            self.last = self.first_physical_picture();
        }
        if let Some(telemetry) = self.telemetry.as_mut() {
            telemetry.restart();
        }
    }
}

/// The load settle the boot runs: the game from `Load` to the countdown, then with `go` the go's frames as the
/// headless boot runs them (the second at `now`, a step's time). Returns the settled steps, the live start's step.
fn settle(
    physics: &mut impl PhysicsStep,
    game: &mut Game,
    school: &mut impl Format,
    go: bool,
    now: f64,
) -> Result<u32, String> {
    let mut settled = 0;
    panic::catch_unwind(AssertUnwindSafe(|| {
        while game.stage().state() == State::Load {
            settled += game.frame_with(0.0, FrameInput::default(), physics, school).substeps.len() as u32;
        }
        if go {
            let go = FrameInput { camera_go: true, ..FrameInput::default() };
            game.frame_with(0.0, go, physics, school);
            game.frame_with(now, FrameInput::default(), physics, school);
        }
    }))
    .map_err(|e| format!("the settle, step {settled}: {}", why(e.as_ref())))?;
    Ok(settled)
}

/// The game a live run steps: `stage` from `start`, with the built-in input filter (the game's without a
/// `PC_InputFilter.ini`, as RSF runs it; the wheel without its speed fade, [`Grid::without_wheel_fade`]); a profile's
/// grid replaces it ([`Live::set_saves`]).
fn new_game(start: Stage, stage: &StageData, dt: f32, settings: MarkerSettings) -> Game {
    let values = stage.track_values.clone();
    let grid = Grid::from_settings(&Ini::default()).without_wheel_fade();
    let game = Game::new(start, grid, &stage.markers, values, dt, 0.0, settings).with_finish_zone(stage.finish_zone);
    if stage.btb {
        game.with_forced_jump_start()
    } else {
        game
    }
}
