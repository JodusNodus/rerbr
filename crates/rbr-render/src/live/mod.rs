//! Live mode (`viewer --live <command>`): the car driven by the player's devices, its physics stepped by another
//! process, `rbr-standalone --live` (`rbr_recording::realtime`). The process runs the game on its own clock, a frame
//! per physics step, each with the newest input the viewer sent ([`Sender`], from any thread, when the input changes);
//! after every frame that stepped a step record gives the force and the car's control ([`Live::on_step`],
//! [`Live::newest_step`]) without waiting for a drawn frame, and every 7 ms of game time an answer (a recording frame,
//! FRM1, and its records) gives the picture, which the viewer draws through [`crate::playback`]. The pump only takes
//! the answers. The clock starts at the second pump, so the viewer's load after the first answer and its first frame
//! are not played, and stops while paused.
//!
//! The input is the device input at full precision (`rbr_recording::input`): throttle, brake, handbrake, clutch and
//! steering as the devices give them (steering positive to the right), the action flags, the filter's cell per channel
//! (a key steers through the digital button's cell, an axis through the axis cell) and the gear. The stepping process
//! puts it through the game's own input layer: the filter (`PC_InputFilter.ini`'s rise and fall rates and speed fade),
//! then under 1.02 the quantizer's 1/255 steps, under NGP the unquantized values, as the original's do.
//!
//! An answer stands for its 7 ms periods (the echoed payload's `Input::frames`; more than one after a stall), which the
//! presentation models step a period at a time; the step clock record (CLK1, [`Live::clock`]) gives what a step is, for
//! the drive time ([`crate::playback::Drive::parse_with`]).
//!
//! [`Live::lockstep`] runs the command with `--frames -` instead: no clock, each [`Live::step_payload`] is one frame,
//! answered before the next, for the tools that step a drive themselves (the captures, `--at`).

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use crate::playback::Drive;
pub use crate::stage::InteractivePose;
use rbr_recording::camera::Camera;
use rbr_recording::clock::StepClock;
pub use rbr_recording::damage::Damage;
use rbr_recording::detach::{DoorAngle, PartPose};
pub use rbr_recording::gearbox::{Gearbox, GBX1};
pub use rbr_recording::hud::RaceHud;
use rbr_recording::input::{Input, CELL_AXIS, CELL_BUTTON};
pub use rbr_recording::menu::Menu;
use rbr_recording::particles::{CarDamage, Event as ParticleEvent, TyreParticles};
pub use rbr_recording::realtime::Step;
use rbr_recording::realtime::{Logged, Message, FORCE, INPUT, LOG_MAGIC, PAUSE, RESTART, RESUME};
use rbr_recording::shift::ShiftPoints;
pub use rbr_recording::sound::{Inputs, Sound};
use rbr_recording::splits::Splits;
use rbr_recording::WHEELS;
use rbr_sound::custom_codriver::CustomCoDriver;

use crate::hud::model::{CustomKey, HudModel};
use rbr_recording::{CONTROL_BYTES, HEADER_BYTES};

mod read;
mod stats;

use read::{frame_periods, read_answer, Answer, LiveFrame};
pub use stats::LiveStats;

/// Steps of tyre-particle payloads kept for a viewer that does not take them.
const KEPT_STEPS: usize = 200;
/// How long a closed live process may take to end on its own (it writes the rally's files at the end of its input)
/// before it is killed.
const EXIT_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// Flag bits of the payload's word 5.
pub const GEAR_UP: u32 = 1;
pub const GEAR_DOWN: u32 = 2;
/// Selects `Controls::gear` (`CDrive::M6840`, 0x506840).
pub const SELECT_GEAR: u32 = 4;
/// The call for help: flag 0x20 of the input's action bits (the quantized byte 0's, which the car's payload carries
/// as 0x10).
pub const CALL_FOR_HELP: u32 = rbr_gameplay::control::CALL_FOR_HELP as u32;
/// Accepts the race's message box (`rbr_recording::input::ACCEPT_MESSAGE`).
pub const ACCEPT_MESSAGE: u32 = rbr_recording::input::ACCEPT_MESSAGE as u32;
/// The pause menu's confirmed retire (`rbr_recording::input::RETIRE`).
pub const RETIRE: u32 = rbr_recording::input::RETIRE as u32;

/// One step's controls.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Controls {
    pub brake: f32,
    pub throttle: f32,
    pub handbrake: f32,
    pub clutch: f32,
    /// -1 (left) to 1 (right).
    pub steering: f32,
    pub flags: u32,
    /// The gear [`SELECT_GEAR`] selects: 0 reverse, 1 neutral, 2 first.
    pub gear: u8,
    /// The steering is the keys' (the game filters it through its digital button cell), not an axis.
    pub keys_steer: bool,
    /// The ignition is held ([`crate::bindings::Action::Ignition`]): the payload's aux bit.
    pub ignition: bool,
    /// The direct gear actions held and bound, bit `k` for reverse, neutral, first to sixth
    /// (`rbr_recording::input::Input::gears_held`).
    pub gears_held: u8,
    pub gears_bound: u8,
    /// The filter cell per channel when the poll chose them ([`crate::devices::Input`]); else the steering's by
    /// `keys_steer` and the axis cell for the rest.
    pub cells: Option<[u8; 5]>,
}

impl Controls {
    /// The 32-byte input payload (`rbr_recording::input`).
    pub fn payload(&self) -> [u8; CONTROL_BYTES] {
        let steering = if self.keys_steer { CELL_BUTTON } else { CELL_AXIS };
        Input {
            throttle: self.throttle,
            brake: self.brake,
            handbrake: self.handbrake,
            clutch: self.clutch,
            steering: self.steering,
            flags: self.flags as u8,
            cells: self.cells.unwrap_or([steering, CELL_AXIS, CELL_AXIS, CELL_AXIS, CELL_AXIS]),
            aux: self.ignition,
            gear: self.gear,
            frames: 0,
            gears_held: self.gears_held,
            gears_bound: self.gears_bound,
        }
        .to_bytes()
    }
}

/// What the live process reports after each frame (its HUD record, `rbr_recording::hud`): the gear, the engine speed
/// and the car speed, and from `rbr-standalone` the race clock (HUD2) and the steering force (FFB1,
/// `rbr_recording::ffb`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hud {
    /// The drive's gear index: 0 reverse, 1 neutral, 2 first gear, and so on.
    pub gear: i32,
    /// rad/s.
    pub engine_speed: f32,
    /// m/s.
    pub speed: f32,
    /// The force the game sends the wheel, [-1, 1] before the player's settings (`rbr_gameplay::ffb`).
    pub force: Option<f32>,
    /// The surface NGP's car took its force-feedback sensitivity by (FFB1): 0 gravel, 1 tarmac, 2 snow.
    pub ffb_surface: Option<u32>,
    pub race: Option<RaceHud>,
    /// The camera's mode and start orbit (`rbr-standalone`'s CAM1).
    pub camera: Option<Camera>,
    /// The gear ratios and the drive speed (`rbr-standalone`'s GBX1), for the H-shifter's rev-matching.
    pub gearbox: Option<Gearbox>,
    /// The car's shift points (SHF1) and its battery's voltage (DSH1), for the working dials.
    pub shift: Option<ShiftPoints>,
    pub volts: Option<f32>,
    /// The car's damage by group (`rbr-standalone`'s CDM1), for the HUD's car status.
    pub car: Option<crate::hud::model::CarStatus>,
    /// The tyres' temperatures (`rbr-standalone`'s TYR1), for the HUD's.
    pub tyres: Option<[rbr_recording::tyre::Tyre; WHEELS]>,
}

impl Hud {
    /// The gear as the dashboard shows it: R, N, 1, 2, ...
    pub fn gear_label(&self) -> String {
        match self.gear {
            0 => "R".to_owned(),
            1 => "N".to_owned(),
            g => (g - 1).to_string(),
        }
    }

    pub fn rpm(&self) -> f32 {
        self.engine_speed * RAD_PER_SECOND_TO_RPM
    }

    pub fn kmh(&self) -> f32 {
        self.speed * 3.6
    }
}

/// rad/s to rpm (the VCU multiplies by 9.5492964).
const RAD_PER_SECOND_TO_RPM: f32 = 60.0 / std::f32::consts::TAU;

/// The stepping process and the frames it sent back.
pub struct Live {
    child: Child,
    /// `None` once closed ([`Drop`]); shared with the [`Sender`]s.
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// The process runs `--frames -` ([`Live::lockstep`]).
    lockstep: bool,
    /// Its step records, as the reader thread has them.
    steps: Arc<Mutex<Steps>>,
    /// Each answer with when the reader thread had it whole.
    frames: Receiver<(Instant, Result<LiveFrame, String>)>,
    /// Pumps made ([`Live::pump`]).
    pumps: u64,
    /// The step the first frame started at: a restart's answer is the frame at it again.
    first_step: Option<u32>,
    /// The drawn frames' and answers' figures, printed when the process closes.
    pub stats: LiveStats,
    /// The HUD record of the last frame that came back.
    pub hud: Hud,
    /// The damage record of the last frame that came back. Only the last of several frames in one
    /// [`Live::pump`] is kept, so an impact followed by another within one pump loses its event.
    pub damage: Damage,
    /// The detached car parts of the last frame that came back (`DET1`): the parts whose bodies are awake.
    pub detached: Vec<PartPose>,
    /// The attached doors' hinge angles of the last frame that came back (`DOR1`).
    pub doors: Vec<DoorAngle>,
    /// The split record of the last frame that came back, if the process sent one.
    pub splits: Option<Splits>,
    /// The HUD's state, fed with each frame that comes back (`rbr_render::hud::model`).
    pub hud_model: HudModel,
    /// Latest pose by handle. Handles absent from the awake list keep their last pose after sleeping.
    pub interactive_poses: HashMap<u32, InteractivePose>,
    /// The tyre-particle payloads of each step received since the viewer last took them ([`Live::take_tyres`]).
    tyres: Vec<Vec<TyreParticles>>,
    /// The particle events of the same steps ([`Live::take_tyres`]).
    events: Vec<Vec<ParticleEvent>>,
    /// The sound records of the frames that came back, in step order, until [`Live::take_sounds`].
    sounds: Vec<Inputs>,
    /// The `CSigCarDamage` emits of the frames that came back, in step order, until [`Live::take_impacts`].
    impacts: Vec<CarDamage>,
    /// Whether the school flow moved since the school speech was taken, and the ids `Trigger` queued since
    /// ([`Live::take_school_speech`]).
    school_stop: bool,
    school_speech: Vec<u32>,
    /// The race flow called the rescue helicopter, until [`Live::take_rescue_call`].
    rescue_called: bool,
    /// What a step of the frames' counters is (CLK1; 1.02's from a process that sends none). Parse the frames with it
    /// (`Drive::parse_with`).
    pub clock: StepClock,
    /// Each tyre's `HubOffset` (HUB1; 0 from a process that sends none), which places the wheels (`Live::parse`).
    hub_offsets: [f32; WHEELS],
    /// The car's lamps of the last frame that came back (PEV1's lights event), if the process sends them.
    pub lamps: Option<crate::lights::Lamps>,
    /// Where the race stands for the pause menu (MNU1 of the last frame that came back; the quick rally's page
    /// without the call for help and the retire from a process that sends none).
    pub menu: Menu,
    /// The custom co-driver driving the HUD's notes (`rbr_sound::custom_codriver`): its firing runs without an
    /// audio device, so the screen follows a custom voice even when the sound is off.
    custom: Option<CustomCoDriver>,
}

impl Live {
    /// Starts `command` (program and arguments).
    pub fn spawn(command: &[String]) -> Result<Live, String> {
        Live::start(command, false)
    }

    /// Starts `command` with `--frames -`: each [`Live::step_payload`] is one frame, answered before the next.
    pub fn lockstep(command: &[String]) -> Result<Live, String> {
        let command: Vec<String> = command.iter().cloned().chain(["--frames".to_owned(), "-".to_owned()]).collect();
        let live = Live::start(&command, true)?;
        live.write(&LOG_MAGIC)?;
        Ok(live)
    }

    fn start(command: &[String], lockstep: bool) -> Result<Live, String> {
        let (program, args) = command.split_first().ok_or("--live needs a command")?;
        let mut child = crate::console::no_window(&mut Command::new(program))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let (send, frames) = mpsc::channel();
        let steps = Arc::new(Mutex::new(Steps::default()));
        let reader_steps = Arc::clone(&steps);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let frame = match read_answer(&mut reader) {
                    Ok(Some(Answer::Step(step))) => {
                        reader_steps.lock().unwrap().take(step);
                        continue;
                    }
                    Ok(Some(Answer::Frame(frame))) => Ok(*frame),
                    Ok(None) => Err("the live process ended".to_owned()),
                    Err(e) => Err(e),
                };
                let last = frame.is_err();
                if send.send((Instant::now(), frame)).is_err() || last {
                    break;
                }
            }
        });
        Ok(Live {
            child,
            stdin: Arc::new(Mutex::new(Some(stdin))),
            lockstep,
            steps,
            frames,
            pumps: 0,
            first_step: None,
            stats: LiveStats::default(),
            hud: Hud::default(),
            damage: Damage::default(),
            detached: Vec::new(),
            doors: Vec::new(),
            splits: None,
            hud_model: HudModel::default(),
            custom: None,
            school_stop: false,
            school_speech: Vec::new(),
            interactive_poses: HashMap::new(),
            tyres: Vec::new(),
            events: Vec::new(),
            sounds: Vec::new(),
            impacts: Vec::new(),
            rescue_called: false,
            clock: StepClock::default(),
            hub_offsets: [0.0; WHEELS],
            lamps: None,
            menu: Menu::default(),
        })
    }

    /// The answers that came back: the clock starts at the second pump (the viewer's load after the first answer
    /// and its first drawn frame are not the drive's time).
    pub fn pump(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let out = self.received_frames()?;
        self.pumps += 1;
        if self.pumps == 2 && !self.lockstep {
            self.sender().message(RESUME, 0, &Controls::default())?;
        }
        if self.pumps >= 2 {
            self.stats.pump(Instant::now());
        }
        Ok(out)
    }

    /// Writes `bytes` to the process.
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let mut stdin = self.stdin.lock().unwrap();
        let stdin = stdin.as_mut().ok_or("the live process is closed")?;
        stdin.write_all(bytes).and_then(|()| stdin.flush()).map_err(|e| format!("the live process: {e}"))
    }

    /// The frames that came back and were not taken yet.
    fn received_frames(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let mut out = Vec::new();
        while let Ok((_, frame)) = self.frames.try_recv() {
            out.push(self.keep(frame?));
        }
        Ok(out)
    }

    /// The drive of `frame`'s steps, with this process's step clock and the tyres' hub offsets.
    pub fn parse(&self, frame: &[u8]) -> Result<Drive, String> {
        Drive::parse_with(frame, self.clock).map(|drive| drive.with_hub_offsets(self.hub_offsets))
    }

    /// Waits for the frame of the first step (the image's own call; its controls are not used).
    pub fn first_frame(&mut self) -> Result<Vec<u8>, String> {
        let frame = if self.lockstep {
            self.step_payload(&Controls::default().payload())?
        } else {
            self.sender().input(0, &Controls::default())?;
            self.next_frame()?
        };
        self.first_step = Some(frame_step(&frame));
        Ok(frame)
    }

    /// Runs one frame of `payload` (an input or a recorded control payload) in a [`Live::lockstep`] process and
    /// waits for its answer.
    pub fn step_payload(&mut self, payload: &[u8; CONTROL_BYTES]) -> Result<Vec<u8>, String> {
        self.step_payload_periods(payload, 1)
    }

    /// [`Live::step_payload`] for a frame of `periods` payload periods (7 ms each): what a late real-time frame stands
    /// for, so that particles and tyre marks age as in a window at that frame rate.
    pub fn step_payload_periods(&mut self, payload: &[u8; CONTROL_BYTES], periods: u32) -> Result<Vec<u8>, String> {
        if !self.lockstep {
            return Err("step_payload needs a lockstep live process".to_owned());
        }
        self.write(&Logged::unchecked(*payload, periods).to_bytes())?;
        self.next_frame()
    }

    fn next_frame(&mut self) -> Result<Vec<u8>, String> {
        let (_, frame) = self.frames.recv().map_err(|_| "the live process ended".to_owned())?;
        Ok(self.keep(frame?))
    }

    /// The next answer's frame and its game time (its periods' 7 ms each), waited for; `None` when the live
    /// process ended (a replay's `--replay-pace free` run ends with its frames). An answer that is not a frame
    /// ends the wait too: the process prints why on its own stderr.
    pub fn next_answer(&mut self) -> Option<(Vec<u8>, u32)> {
        let (_, frame) = self.frames.recv().ok()?;
        let frame = frame.ok()?;
        let periods = frame_periods(&frame.frame);
        Some((self.keep(frame), periods))
    }

    /// Waits for the process to end on its own (a replay's free run ends with its frames): an error when it failed
    /// (it says why on its stderr).
    pub fn wait(&mut self) -> Result<(), String> {
        let status = self.child.wait().map_err(|e| e.to_string())?;
        status.success().then_some(()).ok_or_else(|| format!("the live process failed ({status})"))
    }

    /// The tyre-particle payloads and particle events of the steps received since the last call, one list each per
    /// step in order (empty lists from a process that sends no PTC1 or PEV1 record).
    pub fn take_tyres(&mut self) -> Vec<(Vec<TyreParticles>, Vec<ParticleEvent>)> {
        std::mem::take(&mut self.tyres).into_iter().zip(std::mem::take(&mut self.events)).collect()
    }

    /// Whether the race flow called the rescue helicopter since the last call (FLW1).
    pub fn take_rescue_call(&mut self) -> bool {
        std::mem::take(&mut self.rescue_called)
    }

    /// The sound records since the last call, in step order.
    pub fn take_sounds(&mut self) -> Vec<Inputs> {
        std::mem::take(&mut self.sounds)
    }

    /// The `CSigCarDamage` emits since the last call, in step order (the window cracks).
    pub fn take_impacts(&mut self) -> Vec<CarDamage> {
        std::mem::take(&mut self.impacts)
    }

    /// Whether the school flow moved since the last call (brief -> driving -> ended, or a restart) and the ids
    /// `Trigger` queued since, in order.
    pub fn take_school_speech(&mut self) -> (bool, Vec<u32>) {
        (std::mem::take(&mut self.school_stop), std::mem::take(&mut self.school_speech))
    }

    /// Takes in one answer: keeps its records (the tyre payloads of at most [`KEPT_STEPS`] steps, the oldest go)
    /// and returns its frame.
    fn keep(&mut self, answer: LiveFrame) -> Vec<u8> {
        if self.tyres.len() >= KEPT_STEPS {
            self.tyres.remove(0);
            self.events.remove(0);
        }
        if let Some(lamps) = answer.events.iter().rev().find_map(|event| match *event {
            ParticleEvent::Lights { switches, master, lamps } => Some(crate::lights::Lamps { switches, master, lamps }),
            _ => None,
        }) {
            self.lamps = Some(lamps);
        }
        let periods = frame_periods(&answer.frame);
        let mut frame = answer.frame;
        // The frame echoes the input payload; its five control floats become the car's control (CTL1), which the
        // recordings' FRM1 holds and the crew's wheel and hands follow (`CSigCarControl`): the filter's and, under
        // 1.02, the quantizer's values. The payload's flags, periods and magic stay.
        if let Some(control) = answer.control {
            frame[HEADER_BYTES..HEADER_BYTES + 20].copy_from_slice(&control[..20]);
        }
        self.impacts.extend(answer.events.iter().filter_map(|event| match *event {
            ParticleEvent::CarDamage(hit) => Some(hit),
            _ => None,
        }));
        self.tyres.push(answer.tyres);
        self.events.push(answer.events);
        // The sound models step a period at a time (ours: a longer frame's last records, again for each period, its
        // events with the first).
        if let Some(sound) = &answer.sound {
            let again = sound.again();
            self.sounds.push(sound.clone());
            self.sounds.extend((1..periods).map(|_| again.clone()));
        }
        self.hud = answer.hud;
        self.damage = answer.damage;
        self.detached = answer.detached;
        self.doors = answer.doors;
        self.splits = answer.splits;
        self.rescue_called |= answer.flow.is_some_and(|f| f.helicopter_called);
        if let Some(clock) = answer.clock {
            self.clock = clock;
        }
        if let Some(hub) = answer.hub {
            self.hub_offsets = hub;
        }
        if let Some(menu) = answer.menu {
            self.menu = menu;
        }
        // The custom co-driver's fired calls drive the HUD's notes instead of the stage's callouts, stepped with
        // the answer's distance and speed: the screen follows the voice without an audio device.
        let pace = if self.custom.is_some() { &[][..] } else { &answer.pace[..] };
        if let (Some(driver), Some(x), Some(speed)) = (
            self.custom.as_mut(),
            answer.dash.as_ref().and_then(|d| d.distance),
            answer.sound.as_ref().map(|s| s.sound.speed),
        ) {
            for call in driver.step_hud(x, speed) {
                let notes = driver.notes();
                let note = notes[call.note];
                if let Some(symbol) = crate::hud::pace::custom_symbol_in(notes, call.note) {
                    let linked = call.link || crate::hud::pace::link_follows(notes, call.note);
                    self.hud_model.callout(crate::hud::model::Note {
                        symbol,
                        flags: note.flags,
                        called: call.called,
                        at: Some(note.distance),
                        linked,
                    });
                }
            }
        }
        self.hud_model.answer_over(
            periods as f32 * rbr_recording::STEP_SECONDS,
            pace,
            answer.dash.as_ref(),
            Some(&answer.damage.zones),
            answer.hud.race.is_some_and(|r| r.jump_start),
            answer.flow.as_ref(),
        );
        // The rally-school lesson's screens (SCH1), on a school drive: none clears them; the frame's speech
        // accumulates for the school voice until the viewer takes it.
        self.hud_model.set_school(periods as f32 * rbr_recording::STEP_SECONDS, answer.school.as_ref());
        self.hud_model.set_laps(answer.laps.as_ref());
        if let Some(school) = &answer.school {
            self.school_stop |= school.stop;
            self.school_speech.extend(school.speech.iter().copied());
        } else {
            self.school_stop = false;
            self.school_speech.clear();
        }
        self.interactive_poses.extend(answer.poses.into_iter().map(|pose| (pose.handle, pose)));
        self.stats.answer(u32::from_le_bytes(frame[12..16].try_into().expect("a frame header")));
        frame
    }

    /// Follows the custom co-driver's fired calls on the HUD instead of the stage's notes: its visible notes
    /// (`keys`, with their driveline points for the 3D notes) drive the pace stack, and each answer's fired calls
    /// its note. The driver's firing runs without an audio device.
    pub fn set_custom(&mut self, driver: CustomCoDriver, keys: Vec<CustomKey>) {
        self.hud_model.set_custom(keys);
        self.custom = Some(driver);
    }

    /// The HUD's state: the model's, with the car's damage (CDM1), rev limit and upshift point for the gear (SHF1) and tyres (TYR1).
    pub fn hud_view(&self) -> crate::hud::model::HudView {
        let shift = self.hud.shift;
        crate::hud::model::HudView {
            car: self.hud.car,
            tyres: self.hud.tyres,
            rev_limit: shift.map(|s| s.limit).filter(|r| *r > 0.0),
            upshift: shift.and_then(|s| s.up.get(self.hud.gear as usize).copied()).filter(|u| *u > 0.0),
            ..self.hud_model.view()
        }
    }

    /// Pauses the drive (the pause menu): the process's clock stops, so its game, clocks and car stand still.
    pub fn pause(&mut self) {
        self.stats.pause(Instant::now());
        if self.lockstep {
            return;
        }
        if let Err(e) = self.sender().message(PAUSE, 0, &Controls::default()) {
            eprintln!("viewer: {e}");
        }
    }

    /// Goes on after [`Live::pause`], from where the clock stopped, with no catch-up.
    pub fn resume(&mut self) {
        self.stats.resume(Instant::now());
        if self.lockstep {
            return;
        }
        if let Err(e) = self.sender().message(RESUME, 0, &Controls::default()) {
            eprintln!("viewer: {e}");
        }
    }

    /// The wheel's force model from the next frame on (FORCE, `rbr_recording::realtime`'s bits; the pause menu).
    pub fn set_force(&self, bits: u32) {
        if self.lockstep {
            return;
        }
        if let Err(e) = self.sender().message(FORCE, bits, &Controls::default()) {
            eprintln!("viewer: {e}");
        }
    }

    /// The process's input, for any thread.
    pub fn sender(&self) -> Sender {
        Sender(Arc::clone(&self.stdin))
    }

    /// Calls `f` on the reader thread with each step record as it comes (the wheel's force).
    pub fn on_step(&self, f: impl FnMut(&Step) + Send + 'static) {
        self.steps.lock().unwrap().on_step = Some(Box::new(f));
    }

    /// The newest step record.
    pub fn newest_step(&self) -> Option<Step> {
        self.steps.lock().unwrap().newest
    }

    /// Keeps every step record with when it came, for [`Live::take_steps`] (`RBR_LATENCY`).
    pub fn keep_steps(&self) {
        self.steps.lock().unwrap().kept.get_or_insert_with(Vec::new);
    }

    /// The step records kept since the last call.
    pub fn take_steps(&self) -> Vec<(Instant, Step)> {
        self.steps.lock().unwrap().kept.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Starts the stage over in the running process (RESTART) and returns its first frame again. The answers and
    /// records of the old run still on their way are dropped, and the HUD starts over.
    pub fn restart(&mut self) -> Result<Vec<u8>, String> {
        let first = self.first_step.filter(|_| !self.lockstep).ok_or("a restart needs a real-time process")?;
        self.sender().message(RESTART, 0, &Controls::default())?;
        let until = Instant::now() + RESTART_WAIT;
        let answer = loop {
            let left = until.saturating_duration_since(Instant::now());
            let (_, answer) = self.frames.recv_timeout(left).map_err(|e| format!("the live process: {e}"))?;
            let answer = answer?;
            if frame_step(&answer.frame) == first {
                break answer;
            }
        };
        self.tyres.clear();
        self.events.clear();
        self.sounds.clear();
        self.impacts.clear();
        self.rescue_called = false;
        self.interactive_poses.clear();
        self.hud_model = self.hud_model.fresh();
        if let Some(driver) = &mut self.custom {
            driver.reset();
        }
        if let Some(kept) = self.steps.lock().unwrap().kept.as_mut() {
            kept.clear();
        }
        Ok(self.keep(answer))
    }
}

/// The step a frame started at (its header's second word).
fn frame_step(frame: &[u8]) -> u32 {
    u32::from_le_bytes(frame[4..8].try_into().expect("a frame header"))
}

/// How long a restart waits for its answer: the clock loop takes the message within a period.
const RESTART_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// A real-time process's step records: the newest, the callback for each and those kept.
#[derive(Default)]
struct Steps {
    newest: Option<Step>,
    on_step: Option<OnStep>,
    kept: Option<Vec<(Instant, Step)>>,
}

impl Steps {
    fn take(&mut self, step: Step) {
        if let Some(f) = &mut self.on_step {
            f(&step);
        }
        if let Some(kept) = self.kept.as_mut().filter(|k| k.len() < MOST_KEPT_STEPS) {
            kept.push((Instant::now(), step));
        }
        self.newest = Some(step);
    }
}

/// What [`Live::on_step`] calls.
type OnStep = Box<dyn FnMut(&Step) + Send>;

/// Step records kept between two [`Live::take_steps`], at most.
const MOST_KEPT_STEPS: usize = 1 << 20;

/// Writes the process's messages (`rbr_recording::realtime`); clones share the process's input.
#[derive(Clone)]
pub struct Sender(Arc<Mutex<Option<ChildStdin>>>);

impl Sender {
    /// The newest input, numbered `seq`.
    pub fn input(&self, seq: u32, controls: &Controls) -> Result<(), String> {
        self.message(INPUT, seq, controls)
    }

    fn message(&self, tag: [u8; 4], seq: u32, controls: &Controls) -> Result<(), String> {
        let mut stdin = self.0.lock().unwrap();
        let stdin = stdin.as_mut().ok_or("the live process is closed")?;
        let message = Message { tag, seq, payload: controls.payload() };
        stdin.write_all(&message.to_bytes()).and_then(|()| stdin.flush()).map_err(|e| format!("the live process: {e}"))
    }
}

/// Closes the process's input, which ends it (`rbr-standalone` writes the rally's files then), and kills it only if
/// it has not ended after [`EXIT_WAIT`].
impl Drop for Live {
    fn drop(&mut self) {
        self.stdin.lock().unwrap().take();
        // The reader thread may outlive the process's end by a read; the callback (the wheel) goes now.
        self.steps.lock().unwrap().on_step = None;
        let closed = Instant::now();
        while matches!(self.child.try_wait(), Ok(None)) {
            if closed.elapsed() > EXIT_WAIT {
                eprintln!("viewer: the live process did not end; killed");
                let _ = self.child.kill();
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = self.child.wait();
        if let Some(line) = self.stats.summary(self.clock.step) {
            eprintln!("viewer: {line}");
        }
    }
}

#[cfg(test)]
mod tests;
