//! The composed gameplay frame: `CPC_Application::Vf0c` (0x44a3d0),
//! `CApplication::M004801d0`/`Tic` (0x4801d0/0x4804f0),
//! `TicPhysicsRecording` (0x47f420), and the post-tick animation update
//! (`M004825b0`, 0x4825b0).
//!
//! The host owns device polling and the physics implementation. This value
//! owns the order between the already-ported pieces. `PhysicsStep::step`
//! returns the car sample observed by `CCar::Vf6cx` (0x4ea300); the timekeeper
//! records it before this module advances the elapsed-time clock, matching
//! `CTimeKeeper::Record` (0x4a0540) inside `StepForward` (0x5273a0).

use rbr_formats::markers::StageMarkers;

use crate::camera_go::StartCamera;
use crate::control::{ngp, CarControl, QuantizedControl, CALL_FOR_HELP};
use crate::driveline;
use crate::fall::{self, FallRescue};
use crate::filter::{self, Filter, Filtered, Grid, Raw};
use crate::flow::{FinishZone, FlowEvents, FlowFrame, FlowMode, RaceFlow, StageEnd};
use crate::format::{Format, FormatEnd, StepView};
use crate::markers::{MarkerEvent, MarkerSettings, MarkerTicker, TickInput};
use crate::race_clock::{AssistSettings, ClockEvents, RaceClock};
use crate::result::{self, StageResult};
use crate::stage::{Stage, State};
use crate::stuck::{self, Stuck};
use crate::tick::{self, FrameClock};
use crate::timing::{self, Checkpoint, TimeCard, TimeKeeper, CLOCK_START};

/// Samples the game receives from the input and race hosts for one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameInput {
    /// One device poll (`USInputManagerImpl::Tic`, 0x4cbf50), delivered to
    /// `E16Filter::NotifyB` (0x48ab40) before `CApplication::Tic`.
    pub raw: Raw,
    /// State 5's race-host ready reply (`M004825b0`, 0x4825b0).
    pub race_host_ready: bool,
    /// The camera's `M0047ca40` event (0x47ca40), which arms state 10, from the host. A game with the camera's go
    /// timer ([`Game::with_camera_go`]) gives it itself.
    pub camera_go: bool,
    /// A replay entry fired instead of the filtered control. FRM1 stores this
    /// emitted payload, not the raw device input. One entry is used for each
    /// driving substep in this frame; a replay cursor for multi-step frames is
    /// host-owned and not modeled here.
    pub replay_control: Option<QuantizedControl>,
    /// The entry of the frame's later driving substeps, when the host gives one (`None`: [`Self::replay_control`]
    /// for each). A live frame of several steps (NGP's 1/720 s) gives the payload's one-shot flags, such as a gear
    /// change, to its first step only, as a recorded press is one step's.
    pub replay_tail: Option<QuantizedControl>,
    /// The player's call for help, the pause menu's HELPCALL (`E61_M0056e6d0`, 0x56e6d0). Its
    /// `CSigRespawnRequest(1)` reaches `E16Quant::NotifyRespawn` (0x48d080), which sets flag 0x20 in the replay's
    /// sticky flags; the next driving substep's control carries it once (payload flag 0x10, `CCar::UpdateSeed`'s
    /// motion probe and assist). Ignored when the menu would not offer it ([`Game::help_offered`]).
    pub help_call: bool,
    /// The player accepts the race's message box (`M0058a170`'s accept button): its callback ends the race
    /// ([`RaceFlow::acknowledge`]). Ignored unless a box is up.
    pub acknowledge: bool,
    /// The player's `CSigMenuActivate` (the menu's confirm): in the countdown of a championship it arms the countdown
    /// (`CApplication::M0047f9c0` case 10, [`Stage::confirm`]), where the camera gives no go. Ignored otherwise: while
    /// driving it opens the pause menu, which the host runs.
    pub confirm: bool,
    /// The player confirmed the pause menu's retire (`pause_menu::Item::Retire`): the race ends retired
    /// ([`RaceFlow::retire_from_menu`]) before the frame steps the car. Taken in the driving state only, the one the
    /// game opens its pause page in.
    pub retire: bool,
}

/// Values the car and marker host expose during a physics substep.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepSample {
    /// `CCar` +0x17c, the parameter consumed by `E12_SampleX` (0x475ea0).
    pub driveline_parameter: f32,
    /// `CCar` +0x15f8, the scalar `E16Filter::NotifyA` reads from `p[0]`. `CCar::Vf6cx` writes `-MB560[1]` here.
    pub notify_a_speed: f32,
    /// `MB560` of the car's vector at +0x220, `NotifyA`'s `p[4..8]`, which `CCar::Vf28x` emits with the speed. `None`
    /// when the host cannot walk it (a recorded car block): the speed fade input is then `|notify_a_speed|`, a
    /// placeholder.
    pub notify_a_vector: Option<[f32; 4]>,
    /// Body +X speed (m/s) for stick slip release on hosts without a NotifyA vector. Keeping
    /// it separate leaves the grid's speed input for keyboard and wheel steering unchanged.
    pub stick_lateral_speed: Option<f32>,
    /// Host inputs read by `E12_AnimSet::Load3b0` (0x4783b0). `x` is replaced
    /// with the typed driveline sample; the remaining words are supplied by
    /// the stage/animation host.
    pub marker: TickInput,
    /// The code of the `CSigOutsideAssistance` the step emitted (`CCar::Assist8DF0`, 0x4e8df0), which the HUD's
    /// receiver (0x573900) gives the race clock.
    pub outside_assistance: Option<u32>,
    /// The car's speed (m/s), which the HUD's `CSigCamera` receiver (`M579590`) tests for a jump start.
    pub speed: f32,
    /// The code of the `CSigRetireCar` the step emitted (`CCar::Update9AF0`, `E34_RetireA`), which the race flow's
    /// receiver (`E60Flow::M5662c0`, 0x5662c0) takes.
    pub retire: Option<u32>,
    /// The car's position (`CCar` +0x140), which `CCar::Vf28x` sends in `CSigCarGeneralState` with the velocity whose
    /// length is [`Self::speed`] ([`FinishZone`]).
    pub position: [f32; 3],
    /// The car's velocity (`CCar` +0x1c0), the vector `CSigCarGeneralState` sends at +0x30, whose length the rally
    /// school's `SchoolIncident` (0x498e10) takes.
    pub velocity: [f32; 3],
    /// Whether the step's `CSigCarBrakeWallPenetration` emits came from inside an emitting wall (flag bit 2 without
    /// bit 1) and from a crossing of one (both bits), what the rally school's `Checkpoint` (0x4991c0) reads.
    pub wall_inside: bool,
    pub wall_crossed: bool,
    /// Ours: the car's wall contact time, s, for a physics that does not run the stuck check itself ([`crate::stuck`]);
    /// `None` where it does (NGP's step).
    pub wall_contact: Option<f32>,
    /// Ours: the car reached a script character's collision box in this step (`CSolid`'s call of `E34_RetireA`,
    /// 0x4e8fa0), for a physics whose world holds the boxes itself ([`Game::character_box`]); NGP's step retires
    /// inside its own.
    pub character_hit: bool,
}

/// The code of the `CSigRetireCar` a script character's box emits (`E34_RetireA`).
const CHARACTER_RETIRE: u32 = 3;

/// One `StepForward(1)` in driving, or one part of a load-time
/// `StepForward(40)` settle call. The host calls `inside_step` at the car's
/// `Vf6cx` sampling point, before the step advances its elapsed clock.
pub trait PhysicsStep {
    fn step(&mut self, control: Option<CarControl>, index: u32, inside_step: &mut dyn FnMut(StepSample));

    /// `CApplication::SetAppState` (0x47f370) stores the new state in
    /// `CApplication` +0x728, which is also the count word every
    /// `CMultiSignal1` selects its connection slot by: the control emit
    /// reaches the car's connection only in state 1. `Game` calls this at each
    /// state change, before the next substep; a host whose physics reads the
    /// word from its own memory writes it there.
    fn app_state(&mut self, _state: State) {}

    /// The drive's gear as NGP's live handler reads it to drop a selection of the gear the drive is in (the drive
    /// state's +0x570, [`crate::control::ngp`]); `None` when the host does not know it.
    fn drive_gear(&self) -> Option<u32> {
        None
    }

    /// `CDriveLine::Sample` (0x50b180) on the physics' drive line at `distance`: the point the rally school's lessons
    /// 0 and 10 measure the car's deviation from; `None` when the host does not have it.
    fn drive_line_point(&self, _distance: f32) -> Option<[f32; 3]> {
        None
    }

    /// Ours: the outside-assistance worker (`CCar::Assist8DF0`, 0x4e8df0) on the car with the call for help's words,
    /// without its motion probe, between steps ([`crate::fall`]). Its `CSigOutsideAssistance` comes with the next
    /// step's sample. A host without it does nothing.
    fn assist(&mut self) {}

    /// Ours: `E34_RetireA`'s outside assistance with the assistance gate shut, `Assist8DF0(0, 30.0, 4.0)`: no
    /// `CSigOutsideAssistance` comes of it. A host without one does nothing.
    fn assist_held(&mut self) {}

    /// Ours: the wall contact time cleared, as the stuck check's assistance does ([`crate::stuck`]). A host without
    /// one does nothing.
    fn clear_wall_contact(&mut self) {}
}

/// What one substep emitted or recorded.
#[derive(Debug, Clone, Copy)]
pub struct SubstepEvent {
    /// State and counters as observed inside the step call. For the load
    /// settle this remains state 0xd until `StepForward(40)` returns.
    pub stage: Stage,
    /// The control delivered to the physics host after a possible replay fire
    /// (`None` for the load settle, which runs outside `TicPhysicsRecording`).
    pub control: Option<CarControl>,
    /// The driveline distance at the timekeeper call site, if the sample was
    /// within the stage's driveline table.
    pub distance: Option<f32>,
    /// The elapsed time the timekeeper saw in the step (the clock's double, before the step advanced it), s.
    pub elapsed: f64,
    /// The checkpoint the timekeeper passed in the step (`CSigCheckPointTime`): the start, a split or the finish.
    pub checkpoint: Option<Checkpoint>,
    /// The code of the `CSigOutsideAssistance` the step emitted.
    pub outside_assistance: Option<u32>,
    /// The code of the `CSigRetireCar` the step emitted.
    pub retire: Option<u32>,
}

/// The parts of one outer frame that can be compared with FRM1 and peek data.
#[derive(Debug, Clone)]
pub struct FrameEvents {
    /// The stage case selected by `CApplication::Tic` (0x4804f0).
    pub tick_state: State,
    /// Physics substeps run this frame: settle calls first, then the driving ticks.
    pub substeps: Vec<SubstepEvent>,
    pub marker_events: Vec<MarkerEvent>,
    pub stage: Stage,
    /// The HUD's race clock after this frame's tick, and what the tick emitted.
    pub race_clock: RaceClock,
    pub clock_events: ClockEvents,
    /// The race flow's frame: the finish line, the retire's effects and the stage's end.
    pub flow: FlowEvents,
}

/// The composed state for a single quick-race stage.
#[derive(Debug, Clone)]
pub struct Game {
    clock: FrameClock,
    stage: Stage,
    filter: Filter,
    timekeeper: TimeKeeper,
    markers: MarkerTicker,
    marker_settings: MarkerSettings,
    driveline_values: Vec<f32>,
    max_time_step: f32,
    elapsed: f64,
    filter_speed: f32,
    filter_motion: Option<(f32, [f32; 4])>,
    last_sample: Option<StepSample>,
    race_clock: RaceClock,
    /// The penalties the race clock took so far: the outside-assistance ones and the jump start, s.
    penalties: f32,
    assist_settings: AssistSettings,
    flow: RaceFlow,
    /// The quantized flag a call for help left for the next driving substep.
    pending_flags: u8,
    /// The camera's start orbit, when the game gives the go itself ([`Game::with_camera_go`]).
    start_camera: Option<StartCamera>,
    /// The stage's finish zone.
    finish_zone: FinishZone,
    free_roam: bool,
    /// Ours: the fall off the world's latch ([`crate::fall`]).
    fall_rescue: FallRescue,
    /// Ours: the steps the stuck check ran on ([`crate::stuck`]), for the timekeeper's sample.
    stuck_steps: u32,
}

impl Game {
    /// Builds a stage from its DLS marker list and TRK driveline values.
    /// `stage` is normally `Stage::quick_race(track, car).load_ready()` once
    /// the state-5 host reply has arrived. `now` seeds `Vf0c`'s wall timer;
    /// `max_time_step` is the loaded physics definition's +0x1608c value.
    pub fn new(
        stage: Stage,
        grid: Grid,
        markers: &StageMarkers,
        driveline_values: Vec<f32>,
        max_time_step: f32,
        now: f64,
        marker_settings: MarkerSettings,
    ) -> Self {
        Self {
            clock: FrameClock::start(now),
            stage,
            filter: Filter::new(grid),
            timekeeper: TimeKeeper::load(markers),
            markers: MarkerTicker::load(markers),
            marker_settings,
            driveline_values,
            max_time_step: tick::step_interval(max_time_step),
            elapsed: CLOCK_START,
            filter_speed: 0.0,
            filter_motion: None,
            last_sample: None,
            race_clock: RaceClock::default(),
            penalties: 0.0,
            assist_settings: AssistSettings::QUICK_RACE,
            flow: RaceFlow::new(AssistSettings::QUICK_RACE),
            pending_flags: 0,
            start_camera: None,
            finish_zone: FinishZone::load(None),
            free_roam: false,
            fall_rescue: FallRescue::default(),
            stuck_steps: 0,
        }
    }

    /// The stage's finish zone ([`FinishZone::load`] of its `.dls`; the original's default zone unless set).
    pub fn with_finish_zone(self, finish_zone: FinishZone) -> Self {
        Self { finish_zone, ..self }
    }

    /// Untimed driving. Keep elapsed time for recovery and physics, past the countdown and GO display.
    pub fn with_free_roam(mut self) -> Self {
        self.free_roam = true;
        self.race_clock = RaceClock { countdown: -2.0, running: true, start_fired: true, ..RaceClock::default() };
        self.markers = MarkerTicker::from_keys(Vec::new());
        self
    }

    pub fn free_roam(&self) -> bool {
        self.free_roam
    }

    /// The go from the camera's start orbit (`crate::camera_go`) instead of the host's [`FrameInput::camera_go`]: the
    /// orbit starts with the countdown (state 10) and gives the go after `pi / 1.2` s of frame time.
    pub fn with_camera_go(self) -> Self {
        let start_camera =
            Some(if self.stage.state() == State::Countdown { StartCamera::start() } else { StartCamera::Done });
        Self { start_camera, ..self }
    }

    /// The input filter's grid, before the race starts: a profile's ([`Grid::from_profile`], `E20ReadProfile`).
    pub fn set_filter_grid(&mut self, grid: Grid) {
        self.filter = Filter::new(grid).with_steering(self.filter.steering());
    }

    /// Ours beside the grid for the steering channel (`crate::steering`), before the race starts.
    pub fn set_steering(&mut self, steering: crate::steering::Steering) {
        self.filter = self.filter.clone().with_steering(steering);
    }

    /// The camera's start orbit, with [`Game::with_camera_go`].
    pub fn start_camera(&self) -> Option<StartCamera> {
        self.start_camera
    }

    /// The game flow's settings the penalties are taken from ([`AssistSettings::QUICK_RACE`] unless set).
    pub fn set_assist_settings(&mut self, settings: AssistSettings) {
        self.assist_settings = settings;
        self.flow.set_settings(settings);
    }

    /// The settings [`Game::set_assist_settings`] gave.
    pub fn assist_settings(&self) -> AssistSettings {
        self.assist_settings
    }

    /// The race flow: the finish, the retire and the stage's end.
    pub fn flow(&self) -> &RaceFlow {
        &self.flow
    }

    pub fn race_clock(&self) -> RaceClock {
        self.race_clock
    }

    /// The penalties the race clock took so far, s (the outside-assistance ones and the jump start).
    pub fn penalties(&self) -> f32 {
        self.penalties
    }

    /// The stage result as it stands: the outcome, the race time at the finish, the penalties and the splits.
    pub fn result(&self) -> StageResult {
        match self.flow.end() {
            Some(end) => result::ended(&end, &self.timekeeper.card, self.flow.splits(), self.penalties),
            None => result::stage_result(&self.timekeeper.card, self.flow.splits(), self.race_clock, self.penalties),
        }
    }

    /// The pause menu offers the call for help (`0x56a620`): the race clock's gate ([`RaceClock::help_offered`]) and
    /// the rescue helicopter idle.
    pub fn help_offered(&self) -> bool {
        self.race_clock.help_offered() && !self.flow.helicopter_active()
    }

    /// The stage's end if the race is left now ([`RaceFlow::end_now`]): the flow's end once it came.
    pub fn end_now(&self) -> StageEnd {
        self.flow.end_now(&self.race_clock)
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn time_card(&self) -> TimeCard {
        self.timekeeper.card
    }

    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    pub fn markers(&self) -> &MarkerTicker {
        &self.markers
    }

    /// Runs one outer frame in the original's order:
    ///
    /// 1. `Vf0c` splits wall time and calls `M004801d0` (0x4801d0) for load
    ///    settle before input polling.
    /// 2. `TicFwd`/`NotifyB` poll and store raw input (0x4cc550/0x48ab40).
    /// 3. `Tic` selects countdown or driving; each driving substep runs
    ///    filter -> NGP payload, replay fire, then `StepForward(1)`
    ///    (0x48c500/0x47f420/0x5273a0).
    /// 4. On the returned in-step car sample, `Record` runs before the clock
    ///    advance (0x4ea300/0x4a0540), then `StepForward` advances time
    ///    (0x5273a0).
    /// 5. `M004825b0` runs the animation ticker after `Tic` (0x4825b0), so
    ///    the marker keys tick after the physics substeps.
    pub fn frame(&mut self, now: f64, input: FrameInput, physics: &mut impl PhysicsStep) -> FrameEvents {
        self.frame_with(now, input, physics, &mut ())
    }

    /// [`Self::frame`] with a format's rules listening ([`crate::format`]).
    pub fn frame_with(
        &mut self,
        now: f64,
        input: FrameInput,
        physics: &mut impl PhysicsStep,
        rules: &mut impl Format,
    ) -> FrameEvents {
        let frame = self.clock.frame(now, self.max_time_step);
        self.clock = frame.clock;
        let mut substeps = Vec::new();

        let state_at_frame_start = self.stage.state();
        self.settle_load(state_at_frame_start, input.race_host_ready, physics, rules, &mut substeps);

        // Input poll (`TicFwd`) precedes the application tick, including
        // frames where the app is loading or counting down.
        self.filter.notify(&input.raw);
        let mode = FlowMode(self.assist_settings.mode);
        // The school's confirm comes with the input poll (`CSigMenuActivate`), so `Tic` drives in the same frame.
        if mode.school() && input.confirm && self.stage.state() == State::Countdown {
            self.set_stage(self.stage.school_start(), physics);
            self.drive_started(rules);
        }
        let tick_state = self.stage.state();
        self.tick_countdown(tick_state, frame.facc, input.confirm, mode, physics, rules);

        // The pause of a message box (state 2): the box takes the input; its accept ends the race.
        let mut acknowledged = None;
        if tick_state == State::Menu && input.acknowledge {
            acknowledged = self.flow.acknowledge(&self.race_clock);
            if acknowledged.is_some() {
                self.set_race_over(physics);
            }
        }

        // The pause menu's retire: the game is in state 2 behind the menu, and the confirm's `CSigEndRace` moves it to
        // the end page (9), so the frame steps nothing.
        if tick_state == State::Driving && input.retire {
            acknowledged = self.flow.retire_from_menu(&self.race_clock);
            if acknowledged.is_some() {
                self.set_race_over(physics);
            }
        }

        // `Tic`'s driving case: each substep runs its filter, payload and `StepForward(1)`.
        self.drive_substeps(tick_state, frame.nsteps, &input, physics, rules, &mut substeps);

        let zone_end = self.check_finish_zone(physics);

        // `Load3b0` ticks the marker keys after the physics substeps (`M004825b0`).
        let marker_events = self.tick_markers();
        let format_end = self.tick_format(frame.facc, physics, rules);

        // The HUD's race clock and the race flow: the jump start reaches the clock before its tick.
        let (clock_events, flow_events) = self.tick_race_clock(
            frame.facc,
            acknowledged.or(zone_end).or(format_end),
            &marker_events,
            &substeps,
            physics,
        );
        let penalty = clock_events.penalty.unwrap_or(0.0) + clock_events.jump_start.unwrap_or(0.0);
        if penalty > 0.0 {
            rules.penalty(penalty);
        }
        // `E16CamHolder::Tic` is part of the post-tick M004825b0 path; its
        // M0047ca40 event arms the countdown for the next outer frame.
        // With the go timer, `M004825b0`'s state 10 runs the camera (`M8840`) with the frame's `facc`.
        let mut camera_go = input.camera_go;
        if let Some(camera) = self.start_camera.filter(|_| self.stage.state() == State::Countdown) {
            let (camera, go) = camera.tick(frame.facc, mode.camera_go());
            self.start_camera = Some(camera);
            camera_go |= go;
        }
        if camera_go {
            self.set_stage(self.stage.go(), physics);
        }

        FrameEvents {
            tick_state,
            substeps,
            marker_events,
            stage: self.stage,
            race_clock: self.race_clock,
            clock_events,
            flow: flow_events,
        }
    }

    /// `M004801d0` (0x4801d0) before input polling: state 5's race-host reply starts the load, and state 0xd
    /// calls `StepForward(40)`, independent of `Vf0c`'s requested `nsteps`, then spends those steps on +0x72c.
    fn settle_load(
        &mut self,
        state_at_frame_start: State,
        race_host_ready: bool,
        physics: &mut impl PhysicsStep,
        rules: &mut impl Format,
        substeps: &mut Vec<SubstepEvent>,
    ) {
        if state_at_frame_start == State::Setup && race_host_ready {
            self.set_stage(self.stage.load_ready(), physics);
        }
        if state_at_frame_start == State::Load {
            for index in 0..tick::SETTLE_SUBSTEPS[0] {
                substeps.push(self.physics_substep(physics, None, index, rules));
            }
            self.set_stage(self.stage.load_tick(tick::SETTLE_SUBSTEPS[0]), physics);
            // The countdown's state 10 sets the camera's mode 10, which starts the orbit (`M487680(10,1)`).
            if self.stage.state() == State::Countdown && self.start_camera.is_some() {
                self.start_camera = Some(StartCamera::start());
            }
        }
    }

    /// `Tic`'s countdown case: the player's confirm arms it in the modes that take it
    /// (`CApplication::M0047f9c0` case 10), then the armed countdown takes the frame's `facc`; reaching driving sets
    /// the player's camera (`M00566390`).
    fn tick_countdown(
        &mut self,
        tick_state: State,
        facc: f32,
        confirm: bool,
        mode: FlowMode,
        physics: &mut impl PhysicsStep,
        rules: &mut impl Format,
    ) {
        if tick_state == State::Countdown && confirm && mode.confirm_arms() {
            self.set_stage(self.stage.confirm(), physics);
        }
        if tick_state == State::Countdown {
            self.set_stage(self.stage.countdown_tick(facc), physics);
            if self.stage.state() == State::Driving {
                self.drive_started(rules);
            }
        }
    }

    /// The driving starts: `Tic` sets the player's camera (`M00566390`), ending the start orbit; the format's rules
    /// start.
    fn drive_started(&mut self, rules: &mut impl Format) {
        if self.start_camera.is_some() {
            self.start_camera = Some(StartCamera::Done);
        }
        rules.start();
    }

    /// `Tic`'s driving case: each substep runs filter -> NGP payload, replay fire, then `StepForward(1)`
    /// (0x48c500/0x47f420/0x5273a0).
    fn drive_substeps(
        &mut self,
        tick_state: State,
        nsteps: u32,
        input: &FrameInput,
        physics: &mut impl PhysicsStep,
        rules: &mut impl Format,
        substeps: &mut Vec<SubstepEvent>,
    ) {
        if tick_state == State::Driving && self.stage.state() == State::Driving {
            if input.help_call && self.help_offered() {
                self.pending_flags |= CALL_FOR_HELP;
            }
            for index in 0..nsteps {
                self.filter.set_speed(self.filter_speed);
                self.filter.set_motion(self.filter_motion);
                let filtered = self.filter.tic(self.max_time_step);
                // `CReplayManager::ClsTick` (0x4996c0) ORs the sticky flags into the entry; `E19ClsScan` clears
                // them once it is stored.
                let replay = if index == 0 { input.replay_control } else { input.replay_tail.or(input.replay_control) };
                let pending = std::mem::take(&mut self.pending_flags);
                let control = match replay {
                    None => {
                        let fired = Filtered { flags: filtered.flags | u32::from(pending), ..filtered };
                        ngp(&fired, physics.drive_gear())
                    }
                    Some(mut entry) => {
                        entry.flags |= pending;
                        entry.car_control()
                    }
                };
                rules.before_step(&control);
                substeps.push(self.physics_substep(physics, Some(control), index, rules));
            }
        }
    }

    /// `CCar::Vf28x`'s `CSigCarGeneralState` reaches the finish zone (`E12_Rep::CbB50`) before the driveline
    /// parameter reaches the marker ticker. Its `CSigEndRace` takes the race clock before this frame's HUD tick.
    fn check_finish_zone(&mut self, physics: &mut impl PhysicsStep) -> Option<StageEnd> {
        if self.free_roam {
            return None;
        }
        let sample = self.last_sample;
        let entered =
            self.stage.state() == State::Driving && sample.is_some_and(|s| self.finish_zone.check(s.position, s.speed));
        if entered {
            let end = self.flow.finish_zone(&self.race_clock);
            if end.is_some() {
                self.set_race_over(physics);
            }
            end
        } else {
            None
        }
    }

    /// The marker ticker `Load3b0` runs once a frame from the car's frame update: `CCar::Vf28x` emits the driveline
    /// parameter (0x4ea1f7, the float signal at manager +0x51a8), whose overflow receiver 0x478930 ticks the set
    /// when the frame counter (`CApplication` +0x18, counted by `M004801d0`) moved. It runs in the start scene
    /// (state 10) as well as in the race: the original's tanner playback takes no jump start for its car parked
    /// past the start line, so the start scene fires the key, where `Load3b0` warns and skips the jump start.
    fn tick_markers(&mut self) -> Vec<MarkerEvent> {
        let mut marker_events = Vec::new();
        let marker_state = self.stage.state();
        if matches!(marker_state, State::Driving | State::Countdown) {
            if let Some(sample) = self.last_sample {
                let distance = driveline::sample_x(&self.driveline_values, sample.driveline_parameter);
                let mut marker_input = sample.marker;
                marker_input.x = distance.unwrap_or(sample.driveline_parameter);
                marker_input.seek_d = 0.0;
                marker_input.lookahead_scale = self.marker_settings.callout_distance;
                marker_input.pace_speed_threshold = self.marker_settings.marker_threshold;
                marker_input.start_line.game_host_result = self.assist_settings.school() as i32;
                marker_input.start_line.menu_host_result = self.race_clock.counting_down() as i32;
                marker_input.start_line.application_state = marker_state.value();
                marker_input.finish_to_menu = FlowMode(self.assist_settings.mode).finish_to_menu();
                let ticker = std::mem::replace(&mut self.markers, MarkerTicker::from_keys(Vec::new()));
                let (next, events) = ticker.tick(marker_input);
                self.markers = next;
                marker_events = events;
            }
        }
        marker_events
    }

    /// The format's frame in a driving frame of `dt`, after the marker keys, with the HUD's race time; its end
    /// (`CSigEndRace`) ends the race.
    fn tick_format(&mut self, dt: f32, physics: &mut impl PhysicsStep, rules: &mut impl Format) -> Option<StageEnd> {
        if self.stage.state() != State::Driving {
            return None;
        }
        let ended = rules.frame(dt, self.race_clock.time as f32)?;
        let time = match ended {
            FormatEnd::FinishedIn(time) => Some(time + self.penalties),
            FormatEnd::Finished | FormatEnd::Retired => None,
        };
        let end = self.flow.format_end(&self.race_clock, ended == FormatEnd::Retired, time);
        if end.is_some() {
            self.set_race_over(physics);
        }
        end
    }

    /// The HUD's race clock. The start line's jump start reaches it before the frame's tick: the peeks show the
    /// clock with the countdown's rest before the countdown takes the frame's `dt` (`tests/race_clock_peek.rs`).
    /// The tick is `0x579df0` (whose first call is `M576710`) and `M573d90`, with the frame's `facc`; the camera's
    /// `CSigCamera` (`M579590`) comes after it.
    fn tick_race_clock(
        &mut self,
        facc: f32,
        end: Option<StageEnd>,
        marker_events: &[MarkerEvent],
        substeps: &[SubstepEvent],
        physics: &mut impl PhysicsStep,
    ) -> (ClockEvents, FlowEvents) {
        let mut clock_events = ClockEvents::default();
        let mut flow_events = FlowEvents { end, ..FlowEvents::default() };
        if self.stage.state() == State::Driving {
            let clock_at_markers = self.race_clock.time as f32;
            let settings = self.assist_settings;
            for event in marker_events {
                match event {
                    MarkerEvent::StartLine(effects) => {
                        if effects.jump_start {
                            clock_events.jump_start = clock_events.jump_start.or(self.take_jump_start(settings));
                        }
                        if effects.clear_menu_flag {
                            self.race_clock.running = true;
                        }
                    }
                    MarkerEvent::FinishMenu => self.race_clock.running = false,
                    _ => {}
                }
            }
            let (clock, events) = self.race_clock.tick(facc, settings);
            self.race_clock = clock;
            clock_events = ClockEvents { jump_start: clock_events.jump_start, ..events };
            let speed = self.last_sample.map_or(0.0, |sample| sample.speed);
            if self.race_clock.moving_start(settings, speed) {
                clock_events.jump_start = clock_events.jump_start.or(self.take_jump_start(settings));
            }
            self.penalties += clock_events.penalty.unwrap_or(0.0) + clock_events.jump_start.unwrap_or(0.0);
            let retires: Vec<u32> = substeps.iter().filter_map(|s| s.retire).collect();
            flow_events = self.flow.frame(FlowFrame {
                dt: facc,
                state: self.stage.state(),
                clock_at_markers,
                clock: self.race_clock,
                markers: marker_events,
                retires: &retires,
                excluded: settings.excluded(clock_events.jump_start.is_some()),
            });
            if flow_events.end.is_some() {
                self.set_race_over(physics);
            } else if flow_events.message.is_some() {
                self.set_stage(self.stage.pause(), physics);
            }
        }
        (clock_events, flow_events)
    }

    /// Takes the jump start's penalty into the race clock, from the start line's `CSigCarGeneralState` as from the
    /// camera's `CSigCamera` after the tick: the penalty the clock took, if any.
    fn take_jump_start(&mut self, settings: AssistSettings) -> Option<f32> {
        let (clock, penalty) = self.race_clock.jump_start(settings);
        self.race_clock = clock;
        penalty
    }

    /// Moves the stage to its end page once the flow ended: `CSigEndRace`'s receiver (`CApplication::M00480810`)
    /// moves to state 9 in the same call, so the emitting frame is the last one the car is stepped in.
    fn set_race_over(&mut self, physics: &mut impl PhysicsStep) {
        self.set_stage(self.stage.race_over(), physics);
    }

    /// Moves the stage to `next`. A state change is `SetAppState`'s store, which the physics host is given; its
    /// `CSigAppState` emit reaches only the car sound (out of scope).
    fn set_stage(&mut self, next: Stage, physics: &mut impl PhysicsStep) {
        if next.state() != self.stage.state() {
            physics.app_state(next.state());
        }
        self.stage = next;
    }

    fn record_step(&mut self, sample: StepSample, control: Option<CarControl>) -> SubstepEvent {
        self.last_sample = Some(sample);
        if let Some(code) = sample.outside_assistance {
            self.race_clock = self.race_clock.outside_assistance(code);
        }
        let forward = if sample.notify_a_speed < 0.0 { 0.0 } else { sample.notify_a_speed };
        self.filter_speed = match sample.notify_a_vector {
            // `Vf28x` clamps the speed at 0 before the emit.
            Some(vector) => filter::notify_a(forward, vector),
            None => sample.notify_a_speed.abs(),
        };
        let motion = sample
            .notify_a_vector
            .or_else(|| sample.stick_lateral_speed.map(|side| [side, -sample.notify_a_speed, 0.0, 0.0]));
        self.filter_motion = motion.map(|vector| (forward, vector));
        let distance = driveline::sample_x(&self.driveline_values, sample.driveline_parameter);
        let mut checkpoint = None;
        let elapsed = self.elapsed;
        // An empty marker list still gives the timekeeper a finish at zero. Skip recording entirely.
        if let Some(x) = distance.filter(|_| !self.free_roam) {
            // `Record` is inside Vf6cx and observes the current elapsed time;
            // StepForward advances the clock only after this call returns.
            let (keeper, passed) = self.timekeeper.record(x, self.elapsed, self.max_time_step);
            self.timekeeper = keeper;
            checkpoint = passed;
        }
        let pc53 = self.stage.state() != State::Load;
        self.elapsed = timing::advance_time(self.elapsed, self.max_time_step, pc53);
        SubstepEvent {
            stage: self.stage,
            control,
            distance,
            elapsed,
            checkpoint,
            outside_assistance: sample.outside_assistance,
            retire: sample.retire,
        }
    }

    fn physics_substep(
        &mut self,
        physics: &mut impl PhysicsStep,
        control: Option<CarControl>,
        index: u32,
        rules: &mut impl Format,
    ) -> SubstepEvent {
        let mut event = None;
        physics.step(control, index, &mut |sample| {
            assert!(event.is_none(), "PhysicsStep called its in-step callback more than once");
            event = Some(self.record_step(sample, control));
        });
        let mut event = event.expect("PhysicsStep must call its in-step callback once");
        self.rescue_fall(physics, &event);
        self.wall_stuck(physics, &mut event);
        self.character_box(physics, &mut event);
        if let Some(sample) = self.last_sample {
            rules.after_step(&StepView {
                sample,
                distance: event.distance,
                elapsed: event.elapsed,
                drive_line: rules.drive_line_at().and_then(|d| physics.drive_line_point(d)),
                app_state: event.stage.state().value(),
                racing: self.race_clock.running,
            });
        }
        event
    }

    /// Ours: a car held against a brake wall retires or is assisted ([`crate::stuck`]), on the sample's wall contact time.
    fn wall_stuck(&mut self, physics: &mut impl PhysicsStep, event: &mut SubstepEvent) {
        let Some(contact) = self.last_sample.and_then(|sample| sample.wall_contact) else { return };
        self.stuck_steps = self.stuck_steps.wrapping_add(1);
        let gate_open = crate::flow::assistance_gate(self.assist_settings);
        let (keeper, stuck) =
            stuck::wall_stuck(self.timekeeper, self.stuck_steps, self.max_time_step, event.elapsed, contact, gate_open);
        self.timekeeper = keeper;
        match stuck {
            Some(Stuck::Retire(code)) => event.retire = Some(code),
            Some(Stuck::Assist) => {
                physics.assist();
                physics.clear_wall_contact();
            }
            None => {}
        }
    }

    /// A car that reached a script character's box (`E34_RetireA`, 0x4e8fa0): `CSigRetireCar` 3 (the race flow's rally
    /// incident), then `Assist8DF0(1, 0.5, 4.0)` while the assistance gate is open, else `(0, 30.0, 4.0)`.
    fn character_box(&mut self, physics: &mut impl PhysicsStep, event: &mut SubstepEvent) {
        if !self.last_sample.is_some_and(|sample| sample.character_hit) {
            return;
        }
        event.retire = event.retire.or(Some(CHARACTER_RETIRE));
        match crate::flow::assistance_gate(self.assist_settings) {
            true => physics.assist(),
            false => physics.assist_held(),
        }
    }

    /// Ours: a driven car that fell off the world gets the assist once for the fall ([`crate::fall`]).
    fn rescue_fall(&mut self, physics: &mut impl PhysicsStep, event: &SubstepEvent) {
        let (Some(sample), Some(distance)) = (self.last_sample, event.distance) else { return };
        let fallen = event.stage.state() == State::Driving
            && physics
                .drive_line_point(distance)
                .is_some_and(|road| fall::fallen(sample.position, sample.velocity, road));
        let (rescue, due) = self.fall_rescue.step(fallen);
        self.fall_rescue = rescue;
        if due {
            physics.assist();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Physics that only answers the in-step callback.
    struct Still;

    impl PhysicsStep for Still {
        fn step(&mut self, _control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
            inside_step(StepSample::default());
        }
    }

    /// With the camera's go timer, the countdown (state 10) waits for the orbit: the go on the 375th frame of 7 ms
    /// (the first is the last settle frame, at no frame time here), the driving from the frame after it.
    #[test]
    fn the_camera_gives_the_go_after_its_orbit() {
        let dt = 0.007f32;
        let stage = Stage::quick_race(54, 6).load_ready();
        let markers = StageMarkers { keys: Vec::new() };
        let mut game = Game::new(
            stage,
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &markers,
            Vec::new(),
            dt,
            0.0,
            MarkerSettings::default(),
        )
        .with_camera_go();
        while game.stage().state() == State::Load {
            game.frame(0.0, FrameInput::default(), &mut Still);
        }
        assert_eq!(game.start_camera(), Some(StartCamera::start()));
        let mut now = 0.0f64;
        let mut frames = 0;
        while game.stage().state() == State::Countdown {
            now += f64::from(dt);
            frames += 1;
            let events = game.frame(now, FrameInput::default(), &mut Still);
            assert!(events.substeps.is_empty());
        }
        assert_eq!(frames, 376, "375 frames of orbit, then Tic's countdown below 0");
        assert_eq!(game.start_camera(), Some(StartCamera::Done));
        now += f64::from(dt);
        assert_eq!(game.frame(now, FrameInput::default(), &mut Still).substeps.len(), 1);
    }

    /// Physics whose first step emits a retire code.
    struct Retires(Option<u32>);

    impl PhysicsStep for Retires {
        fn step(&mut self, _control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
            inside_step(StepSample { retire: self.0.take(), ..StepSample::default() });
        }
    }

    /// A retire code 4 posts `MSG_RETIRE_OFFSTAGE` a second later: the game pauses (state 2, no steps, the race clock
    /// held) until the player accepts the box, which ends the race retired on the next frame.
    #[test]
    fn the_off_stage_box_pauses_the_game_until_it_is_accepted() {
        let dt = 0.007f32;
        let mut game = Game::new(
            Stage::driving(54, 6),
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &StageMarkers { keys: Vec::new() },
            Vec::new(),
            dt,
            0.0,
            MarkerSettings::default(),
        );
        let mut physics = Retires(Some(4));
        let mut now = 0.0f64;
        let mut frame = |game: &mut Game, accept: bool| {
            now += f64::from(dt);
            game.frame(now, FrameInput { acknowledge: accept, ..FrameInput::default() }, &mut physics)
        };
        let posted = (1..1000).find(|_| frame(&mut game, true).flow.message.is_some());
        assert_eq!(posted, Some(143));
        assert_eq!(game.stage().state(), State::Menu);
        let clock = game.race_clock();
        for _ in 0..500 {
            let events = frame(&mut game, false);
            assert!(events.substeps.is_empty() && events.flow == FlowEvents::default());
        }
        assert_eq!(game.race_clock(), clock);
        let end = frame(&mut game, true).flow.end.expect("the accept ends the race");
        assert_eq!((end.cause, end.finished()), (crate::flow::EndCause::Offstage, false));
        assert_eq!(game.stage().state(), State::Ended);
    }

    /// The pause menu's retire ends the race retired with the race clock as it stands, on a frame that steps nothing;
    /// a second one does nothing.
    #[test]
    fn the_menu_s_retire_ends_the_race_without_a_step() {
        let dt = 0.007f32;
        let mut game = Game::new(
            Stage::driving(54, 6),
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &StageMarkers { keys: Vec::new() },
            Vec::new(),
            dt,
            0.0,
            MarkerSettings::default(),
        );
        let mut now = 0.0f64;
        for _ in 0..300 {
            now += f64::from(dt);
            assert_eq!(game.frame(now, FrameInput::default(), &mut Still).substeps.len(), 1);
        }
        let clock = game.race_clock();
        now += f64::from(dt);
        let events = game.frame(now, FrameInput { retire: true, ..FrameInput::default() }, &mut Still);
        assert!(events.substeps.is_empty());
        let end = events.flow.end.expect("the retire ends the race");
        assert_eq!(
            (end.cause, end.finished(), end.end_race.time),
            (crate::flow::EndCause::Retired, false, clock.time as f32)
        );
        assert_eq!(game.stage().state(), State::Ended);
        now += f64::from(dt);
        assert_eq!(game.frame(now, FrameInput { retire: true, ..FrameInput::default() }, &mut Still).flow.end, None);
    }

    /// A car in free fall from the road at 0 m, put back on it by its first assist half a second later.
    #[derive(Default)]
    struct Falls {
        step: u32,
        assists: Vec<u32>,
    }

    impl PhysicsStep for Falls {
        fn step(&mut self, _control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
            self.step += 1;
            let t = match self.assists.first() {
                Some(&at) if self.step > at + 70 => 0.0,
                _ => self.step as f32 * 0.007,
            };
            let (z, vz) = (-4.905 * t * t, -9.81 * t);
            inside_step(StepSample { position: [0.0, 0.0, z], velocity: [0.0, 0.0, vz], ..StepSample::default() });
        }

        fn drive_line_point(&self, _distance: f32) -> Option<[f32; 3]> {
            Some([0.0; 3])
        }

        fn assist(&mut self) {
            self.assists.push(self.step);
        }
    }

    /// Ours: the fall is rescued once, past 50 m down (3.19 s of free fall), and not again while the respawn is due.
    #[test]
    fn a_car_falling_off_the_world_is_assisted_once() {
        let dt = 0.007f32;
        let mut game = Game::new(
            Stage::driving(54, 6),
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &StageMarkers { keys: Vec::new() },
            vec![0.0, 1000.0],
            dt,
            0.0,
            MarkerSettings::default(),
        );
        let mut physics = Falls::default();
        let mut now = 0.0f64;
        for _ in 0..1000 {
            now += f64::from(dt);
            game.frame(now, FrameInput::default(), &mut physics);
        }
        assert_eq!(physics.assists, [457]);
    }

    /// A frame of several steps (NGP's 1/720 s in a 7 ms frame) fires the replay entry on its first step and the
    /// tail entry on the others.
    #[test]
    fn a_frame_of_several_steps_fires_the_tail_after_the_first() {
        let dt = 1.0f32 / 720.0;
        let mut game = Game::new(
            Stage::driving(11, 5),
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &StageMarkers { keys: Vec::new() },
            Vec::new(),
            dt,
            0.0,
            MarkerSettings::default(),
        );
        let first = QuantizedControl { flags: 1, throttle: 200, ..QuantizedControl::default() };
        let input = FrameInput {
            replay_control: Some(first),
            replay_tail: Some(QuantizedControl { flags: 0, ..first }),
            ..FrameInput::default()
        };
        let events = game.frame(0.007, input, &mut Still);
        let flags: Vec<u32> = events.substeps.iter().map(|s| s.control.unwrap().flags).collect();
        let (once, none) = (first.car_control().flags, QuantizedControl { flags: 0, ..first }.car_control().flags);
        assert_ne!(once, none);
        assert_eq!(flags, [once, none, none, none, none]);
    }

    /// One 1.02 step of wall time, as the frame clock widens it.
    const DT: f64 = 0.007f32 as f64;

    fn new_game(stage: Stage) -> Game {
        Game::new(
            stage,
            Grid::from_settings(&crate::ini::Ini::parse("")),
            &StageMarkers { keys: Vec::new() },
            Vec::new(),
            0.007,
            0.0,
            MarkerSettings::default(),
        )
    }

    /// In a championship (`M8840` gives no go in mode 3) the countdown waits for the player's confirm (`M0047f9c0`
    /// case 10), which arms 2.0 s; the driving starts 286 frames of 7 ms later and ends the orbit.
    #[test]
    fn m0047f9c0_a_championship_start_waits_for_the_confirm() {
        let mut game = new_game(Stage::quick_race(54, 6).load_ready()).with_camera_go();
        game.set_assist_settings(AssistSettings { mode: 3, ..AssistSettings::QUICK_RACE });
        while game.stage().state() == State::Load {
            game.frame(0.0, FrameInput::default(), &mut Still);
        }
        let mut now = 0.0f64;
        let mut frame = |game: &mut Game, input: FrameInput| {
            now += DT;
            game.frame(now, input, &mut Still)
        };
        for _ in 0..2000 {
            assert!(frame(&mut game, FrameInput::default()).substeps.is_empty());
        }
        assert_eq!(game.stage().state(), State::Countdown);
        assert!(game.start_camera().and_then(StartCamera::angle).is_some());
        let mut frames = 1;
        frame(&mut game, FrameInput { confirm: true, ..FrameInput::default() });
        while game.stage().state() == State::Countdown {
            frame(&mut game, FrameInput { confirm: true, ..FrameInput::default() });
            frames += 1;
        }
        assert_eq!(frames, 286);
        assert_eq!(game.start_camera(), Some(StartCamera::Done));
        assert_eq!(frame(&mut game, FrameInput::default()).substeps.len(), 1);
    }

    /// A format's hooks, counted.
    #[derive(Default)]
    struct Counted {
        starts: u32,
        before: u32,
        after: u32,
        end_after: Option<u32>,
    }

    impl Format for Counted {
        fn start(&mut self) {
            self.starts += 1;
        }
        fn before_step(&mut self, _control: &CarControl) {
            self.before += 1;
        }
        fn after_step(&mut self, _step: &StepView) {
            self.after += 1;
        }
        fn frame(&mut self, _dt: f32, _race_time: f32) -> Option<FormatEnd> {
            self.end_after.is_some_and(|n| self.before >= n).then_some(FormatEnd::Finished)
        }
    }

    /// In the rally school the brief's confirm starts the drive at once (`Stage::school_start`), ending the orbit
    /// as the countdown's end does, so the viewer drives the player's view; the format's rules hear the start, each
    /// substep and the end they ask for.
    #[test]
    fn the_school_s_confirm_starts_the_drive_and_the_rules_end_it() {
        let mut game = new_game(Stage::quick_race(54, 6).load_ready()).with_camera_go();
        game.set_assist_settings(AssistSettings { mode: 7, ..AssistSettings::QUICK_RACE });
        let mut rules = Counted { end_after: Some(3), ..Counted::default() };
        while game.stage().state() == State::Load {
            game.frame_with(0.0, FrameInput::default(), &mut Still, &mut rules);
        }
        assert_eq!(game.stage().state(), State::Countdown);
        assert!(game.start_camera().and_then(StartCamera::angle).is_some());
        let settle = rules.after;
        assert!(settle > 0 && rules.before == 0, "the load settle's steps reach the listeners, without control");
        let confirm = FrameInput { confirm: true, ..FrameInput::default() };
        let events = game.frame_with(DT, confirm, &mut Still, &mut rules);
        assert_eq!(game.stage().state(), State::Driving);
        assert_eq!(game.start_camera(), Some(StartCamera::Done));
        assert!(!events.substeps.is_empty(), "Tic drives in the confirm's frame");
        assert_eq!(rules.starts, 1);
        assert_eq!(rules.before as usize, events.substeps.len());
        assert_eq!(rules.after - settle, rules.before);
        let mut now = DT;
        while game.stage().state() == State::Driving {
            now += DT;
            game.frame_with(now, FrameInput::default(), &mut Still, &mut rules);
        }
        assert_eq!(game.flow().end().map(|end| end.cause), Some(crate::flow::EndCause::Format));
    }

    /// The quick race takes no confirm: its go is the camera's.
    #[test]
    fn a_quick_race_ignores_the_confirm() {
        let mut game = new_game(Stage::quick_race(54, 6).load_ready().load_tick(150));
        game.frame(DT, FrameInput { confirm: true, ..FrameInput::default() }, &mut Still);
        assert!(!game.stage().armed());
    }

    #[test]
    fn free_roam_skips_the_countdown_and_ignores_the_finish_zone() {
        let zone = FinishZone::load(Some([10.0f32, 0.0, 0.0, 5.0].map(f32::to_bits)));
        let mut game = new_game(Stage::driving(54, 6)).with_finish_zone(zone).with_free_roam();
        game.driveline_values = vec![1.0, 2.0];
        let mut parked = Parked([10.0, 3.0, 4.0]);
        for i in 1..16 {
            let frame = game.frame(DT * f64::from(i), FrameInput::default(), &mut parked);
            assert!(frame.substeps.iter().all(|step| step.checkpoint.is_none()));
        }
        assert!(game.time_card().finish_time.is_none());
        let events = game.frame(16.0 * DT, FrameInput::default(), &mut parked);
        assert_eq!(events.substeps.len(), 1);
        assert!(events.race_clock.running && !events.race_clock.counting_down());
        assert_eq!(events.clock_events, ClockEvents::default());
        assert_eq!(events.flow.end, None);
        assert_eq!(game.stage().state(), State::Driving);
    }

    /// Physics whose car stands at `position`.
    struct Parked([f32; 3]);

    impl PhysicsStep for Parked {
        fn step(&mut self, _control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
            inside_step(StepSample { position: self.0, ..StepSample::default() });
        }
    }

    /// `CbB50` after the frame's steps: a car standing in the zone ends the race finished on that frame, with the race
    /// clock before the frame's tick; one outside it drives on.
    #[test]
    fn cbb50_a_car_standing_in_the_finish_zone_ends_the_race() {
        let zone = FinishZone::load(Some([10.0f32, 0.0, 0.0, 5.0].map(f32::to_bits)));
        let mut outside = new_game(Stage::driving(54, 6)).with_finish_zone(zone);
        let mut now = 0.0f64;
        for _ in 0..100 {
            now += DT;
            assert_eq!(outside.frame(now, FrameInput::default(), &mut Parked([0.0; 3])).flow.end, None);
        }
        let mut inside = new_game(Stage::driving(54, 6)).with_finish_zone(zone);
        let events = inside.frame(DT, FrameInput::default(), &mut Parked([10.0, 3.0, 4.0]));
        assert_eq!(events.substeps.len(), 1);
        let end = events.flow.end.expect("the zone ends the race");
        assert_eq!((end.cause, end.finished()), (crate::flow::EndCause::FinishZone, true));
        assert_eq!(inside.stage().state(), State::Ended);
    }
}
