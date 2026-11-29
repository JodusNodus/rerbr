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
use crate::physics::{boot_playback, load_substeps, why, Runner};
use crate::stage::StageData;
use rbr_formats::data::Data;
use rbr_gameplay::filter::Grid;
use rbr_gameplay::format::Format;
use rbr_gameplay::game::{FrameInput, Game};
use rbr_gameplay::ini::Ini;
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::stage::{Stage, State};
use rbr_gameplay::tick::SETTLE_SUBSTEPS;
use rbr_recording::clock::StepClock;
use rbr_recording::input::Input;
use rbr_recording::sound::TyreMax;
use rbr_recording::CONTROL_BYTES;
use rbr_step::runner::Playback;
use rbr_step::timekeeper::layout as keeper_layout;
use std::panic::{self, AssertUnwindSafe};

/// `--skip-start`'s countdown frames: the steps each stands for (the go lands on a frame's end, so this is also how
/// late it may come), and how many may run before the go (the 7 s countdown is 360 such frames under NGP's 1/720 s
/// step).
const SKIP_START_PERIODS: u8 = 14;
const SKIP_START_MAX_FRAMES: u32 = 2000;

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
        let (playback, image) = boot_playback(data, stage, name, race, false)?;
        let built: Vec<String> = image.built.iter().map(|(what, n)| format!("{what} {n}")).collect();
        eprintln!("rbr-standalone: boot built {}", built.join(", "));
        let dt = keeper_layout::max_time_step(playback.runner.image());
        let mut game = new_game(
            Stage::quick_race(stage.number, stage.car).load_ready_with(load_substeps(playback.runner.image())),
            stage,
            dt,
            settings,
        );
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
        let settled = settle(&playback, &mut game, &mut (&mut school, &mut laps), stage, go, now)?;
        let mut live =
            Self::with(playback, game, stage, StepClock { step: dt, settle: settled }, settled, image.detach);
        live.wetness = race.weather.wetness;
        live.now = now;
        live.boot_now = now;
        live.initial_school.clone_from(&school);
        live.school = school;
        live.initial_laps.clone_from(&laps);
        live.laps = laps;
        Ok(live)
    }

    /// `--skip-start` (after a [`Live::boot`] without the camera's go timer, once the run is set up): runs the race
    /// clock's countdown here, with neutral input payloads of [`SKIP_START_PERIODS`] steps (the car stands at the line
    /// and NGP's starter starts the engine, which takes up to 2.5 s), and makes its go the stage start that each
    /// restart writes back. The first payload then drives with the clock running, at this start and after each restart,
    /// from the car as a player's countdown with no input leaves it. Ours: the start is no longer the game's (the
    /// restart's snapshot carries the memory, not the experimental engine and tyre models' own state, so it takes NGP
    /// 7's physics only; `args.rs` checks).
    pub fn skip_start(&mut self) -> Result<(), String> {
        let neutral = Input { frames: SKIP_START_PERIODS, ..Input::default() }.to_bytes();
        let mut frames = 0;
        while self.game.race_clock().start_pending(self.game.assist_settings()) {
            if self.stopped {
                return Err(format!("--skip-start: the run stopped in countdown frame {frames}"));
            }
            if frames == SKIP_START_MAX_FRAMES {
                return Err(format!("--skip-start: no go after {frames} countdown frames"));
            }
            self.run(&neutral, 1, false)?;
            frames += 1;
        }
        eprintln!("rbr-standalone: --skip-start: the go after {frames} frames ({} steps)", self.answered);
        // The go as the stage start: the memory, the game and the mode's rules, the frame clock and the step count.
        self.initial = self.playback.runner.snapshot();
        self.initial_game = self.game.clone();
        self.initial_school.clone_from(&self.school);
        self.initial_laps.clone_from(&self.laps);
        self.initial_time_of_day = self.time_of_day;
        self.boot_now = self.now;
        self.start = self.next_step();
        // The restart clears what the countdown's frames left behind (the pending events, the counters, the picture).
        self.restart();
        Ok(())
    }

    /// The race's wetness (`Weather::wetness`, 0 dry), for the test pilot's grip.
    pub fn wetness(&self) -> u32 {
        self.wetness
    }

    /// The first frame's records, before anything drove: the countdown repeats them.
    fn first_picture(playback: &Playback, game: &Game, stage: &StageData, detach: &[(u32, u32)]) -> Picture {
        let splits = split_record(game, stage, None);
        // Before any frame ran no reset has: the memory words stand as the step left them.
        let dampers = damper_frame(playback.runner.image(), &[]);
        let mut last = Picture::of(
            playback.runner.image(),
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
        last.dash =
            dash(playback.runner.image(), &stage.track, &track, game.markers().keys(), (None, None), &[], 0, None)
                .to_bytes();
        last
    }

    fn with(
        playback: Playback,
        game: Game,
        stage: &'a StageData,
        clock: StepClock,
        start: u32,
        detach: Vec<(u32, u32)>,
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
        let last = Self::first_picture(&playback, &game, stage, &detach);
        let track = stage.track_values.clone();
        Self {
            playback,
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
            ffb_tyres: None,
            ffb_choices: (crate::tyre_ffb::SUGGESTED_TRAIL, 1.0),
            ffb_levers: None,
            ffb_surface: None,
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
        self.playback.runner.restore(&self.initial);
        self.game = self.initial_game.clone();
        // The models' state is their own, not in the memory: back to the stage start's, the car's calibration kept.
        rbr_step::ngp::restart_engine_model();
        rbr_step::ngp::restart_tyre_model();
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
        self.playback.runner.take_tyre_particles();
        self.playback.runner.take_tyre_terms();
        self.playback.runner.take_particle_events();
        self.playback.runner.take_engine_fires();
        self.playback.runner.take_speech();
        self.playback.runner.take_damper_signals();
        self.now = self.boot_now;
        self.answered = 0;
        self.waited = 0;
        self.control = [0; CONTROL_BYTES];
        self.pending = Pending::default();
        self.penalties = 0.0;
        self.stopped = false;
        self.school_verdict = None;
        self.school_state = None;
        self.last = Self::first_picture(&self.playback, &self.game, self.stage, &self.detach);
        if let Some(telemetry) = self.telemetry.as_mut() {
            telemetry.restart();
        }
    }
}

/// The game's `PC_InputFilter.ini` (empty without one: an RSF install renames it, so the built-in values apply).
pub(super) fn install_filter_ini() -> Ini {
    let text = Data::from_env()
        .and_then(|data| ["PC_InputFilter.ini", "Root/PC_InputFilter.ini"].into_iter().find_map(|f| data.resolve(f)))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    Ini::parse(&text)
}

/// The load settle the boot runs: the game from `Load` to the countdown, then with `go` the go's frames as the
/// headless boot runs them (the second at `now`, a step's time). Returns the settled steps, the live start's step.
fn settle(
    playback: &Playback,
    game: &mut Game,
    school: &mut impl Format,
    stage: &StageData,
    go: bool,
    now: f64,
) -> Result<u32, String> {
    let mut physics = Runner {
        playback,
        track: &stage.track,
        own_step: true,
        word6: 0,
        substeps: SETTLE_SUBSTEPS[0],
        tyre_max: TyreMax::default(),
    };
    let mut settled = 0;
    panic::catch_unwind(AssertUnwindSafe(|| {
        while game.stage().state() == State::Load {
            settled += game.frame_with(0.0, FrameInput::default(), &mut physics, school).substeps.len() as u32;
        }
        if go {
            let go = FrameInput { camera_go: true, ..FrameInput::default() };
            game.frame_with(0.0, go, &mut physics, school);
            game.frame_with(now, FrameInput::default(), &mut physics, school);
        }
    }))
    .map_err(|e| format!("the settle, step {settled}: {}", why(e.as_ref())))?;
    Ok(settled)
}

/// The game a live run steps: `stage` from `start`, with the input filter of the game's `PC_InputFilter.ini` (the
/// wheel without its speed fade, [`Grid::without_wheel_fade`]); a profile's grid replaces it
/// ([`Live::set_saves`]).
fn new_game(start: Stage, stage: &StageData, dt: f32, settings: MarkerSettings) -> Game {
    let values = stage.track_values.clone();
    let grid = Grid::from_settings(&install_filter_ini()).without_wheel_fade();
    let game = Game::new(start, grid, &stage.markers, values, dt, 0.0, settings).with_finish_zone(stage.finish_zone);
    if stage.btb {
        game.with_forced_jump_start()
    } else {
        game
    }
}
