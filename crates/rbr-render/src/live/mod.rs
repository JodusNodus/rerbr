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
use rbr_gameplay::car_damage::{CarriedDamage, Rules};
use rbr_input::controls::Controls;
use rbr_recording::camera::Camera;
use rbr_recording::clock::StepClock;
use rbr_recording::damage::Carried;
pub use rbr_recording::damage::Damage;
use rbr_recording::dash::Dash;
use rbr_recording::detach::{DoorAngle, PartPose};
use rbr_recording::ffb::Steering;
use rbr_recording::flow::Flow;
pub use rbr_recording::gearbox::Gearbox;
use rbr_recording::hub::Hub;
pub use rbr_recording::hud::RaceHud;
use rbr_recording::laps::Laps;
use rbr_recording::live::{Answer, Control, Sent};
pub use rbr_recording::menu::Menu;
use rbr_recording::pacenote::Callout;
use rbr_recording::particles::{CarDamage, Event as ParticleEvent, Events, TyreParticles, TyrePayloads};
use rbr_recording::pose::InteractivePose;
pub use rbr_recording::realtime::Step;
use rbr_recording::realtime::{Logged, Message, FORCE, INPUT, LOG_MAGIC, PAUSE, RESTART, RESUME};
use rbr_recording::school::School;
use rbr_recording::shift::ShiftPoints;
pub use rbr_recording::sound::{Inputs, Sound};
use rbr_recording::splits::Splits;
use rbr_sound::custom_codriver::CustomCoDriver;

use crate::hud::model::{CarStatus, CustomKey, HudModel};
use rbr_recording::{Frames, CONTROL_BYTES, HEADER_BYTES, STEP_SECONDS, WHEELS};

mod stats;

pub use stats::LiveStats;

/// Steps of tyre-particle payloads kept for a viewer that does not take them.
const KEPT_STEPS: usize = 200;
/// How long a closed live process may take to end on its own (it writes the rally's files at the end of its input)
/// before it is killed.
const EXIT_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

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
    /// The car's shift points (SHF1), its battery's voltage and its oil (DSH1), for the working dials.
    pub shift: Option<ShiftPoints>,
    pub volts: Option<f32>,
    pub oil: Option<rbr_recording::dash::Oil>,
    /// The car's damage by group (`rbr-standalone`'s CDM1), for the HUD's car status.
    pub car: Option<crate::hud::model::CarStatus>,
    /// The tyres' temperatures (`rbr-standalone`'s TYR1), for the HUD's.
    pub tyres: Option<[rbr_recording::tyre::Tyre; WHEELS]>,
}

impl Hud {
    fn of(answer: &Answer) -> Result<Hud, String> {
        let records = &answer.records;
        let dash = records.get::<Dash>()?;
        let steering = records.get::<Steering>()?;
        let damage = match records.get::<Carried>()? {
            Some(carried) => Some(CarriedDamage::from_bytes(&carried.0).ok_or("a bad CDM1 record")?),
            None => None,
        };
        Ok(Hud {
            gear: answer.hud.gear as i32,
            engine_speed: answer.hud.engine_speed,
            speed: answer.hud.speed,
            force: steering.map(|s| s.force),
            ffb_surface: steering.and_then(|s| s.surface),
            race: answer.hud.race,
            camera: records.get()?,
            gearbox: records.get()?,
            shift: records.get()?,
            volts: dash.as_ref().map(|d| d.battery),
            oil: dash.and_then(|d| d.oil),
            car: damage.map(|damage| CarStatus::of(&damage, Rules::Ngp)),
            tyres: records.get()?,
        })
    }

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
    frames: Receiver<(Instant, Result<Answer, String>)>,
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
    /// The co-driver's calls ([`Live::take_calls`]).
    calls: Vec<(u32, f32)>,
    /// Whether the school flow moved since the school speech was taken, and the ids `Trigger` queued since
    /// ([`Live::take_school_speech`]).
    school_stop: bool,
    school_speech: Vec<u32>,
    /// The race flow called the rescue helicopter, until [`Live::take_rescue_call`].
    rescue_called: bool,
    /// What a step of the frames' counters is (CLK1; 1.02's from a process that sends none). Parse the frames with it
    /// (`Drive::parse_with`).
    pub clock: StepClock,
    /// The tyres' hub offsets and the model's root (HUB1), if the process sends them ([`Drive::with_hub`]).
    hub: Option<Hub>,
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
                let answer = match Sent::read(&mut reader) {
                    Ok(Some(Sent::Step(step))) => {
                        reader_steps.lock().unwrap().take(step);
                        continue;
                    }
                    Ok(Some(Sent::Answer(answer))) => Ok(*answer),
                    Ok(None) => Err("the live process ended".to_owned()),
                    Err(e) => Err(e),
                };
                let last = answer.is_err();
                if send.send((Instant::now(), answer)).is_err() || last {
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
            calls: Vec::new(),
            rescue_called: false,
            clock: StepClock::default(),
            hub: None,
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
        while let Ok((_, answer)) = self.frames.try_recv() {
            out.push(self.keep(answer?)?);
        }
        Ok(out)
    }

    /// The drive of `frame`'s steps, with this process's step clock and hub record.
    pub fn parse(&self, frame: &[u8]) -> Result<Drive, String> {
        let drive = Drive::parse_with(frame, self.clock)?;
        Ok(match self.hub {
            Some(hub) => drive.with_hub(hub),
            None => drive,
        })
    }

    /// Waits for the frame of the first step (the image's own call; its controls are not used).
    pub fn first_frame(&mut self) -> Result<Vec<u8>, String> {
        let frame = if self.lockstep {
            self.step_payload(&Controls::default().payload())?
        } else {
            self.sender().input(0, &Controls::default())?;
            self.next_frame()?
        };
        self.first_step = Frames::new(&frame).next().and_then(Result::ok).map(|frame| frame.pre);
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
        let (_, answer) = self.frames.recv().map_err(|_| "the live process ended".to_owned())?;
        self.keep(answer?)
    }

    /// The next answer's frame and its game time (its periods' 7 ms each), waited for; `None` when the live
    /// process ended (a replay's `--replay-pace free` run ends with its frames). An answer that is not a frame
    /// ends the wait too: the process prints why on its own stderr.
    pub fn next_answer(&mut self) -> Option<(Vec<u8>, u32)> {
        let answer = self.frames.recv().ok()?.1.ok()?;
        let periods = answer.periods();
        Some((self.keep(answer).ok()?, periods))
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

    /// The calls the co-driver fired since the last call: the step each came with and about how long it takes to say, s
    /// (the voice may be off or on another thread: his mouth does not wait for it).
    pub fn take_calls(&mut self) -> Vec<(u32, f32)> {
        std::mem::take(&mut self.calls)
    }

    /// Whether the school flow moved since the last call (brief -> driving -> ended, or a restart) and the ids
    /// `Trigger` queued since, in order.
    pub fn take_school_speech(&mut self) -> (bool, Vec<u32>) {
        (std::mem::take(&mut self.school_stop), std::mem::take(&mut self.school_speech))
    }

    /// Takes in one answer: keeps its records (the tyre payloads of at most [`KEPT_STEPS`] steps, the oldest go)
    /// and returns its frame.
    fn keep(&mut self, answer: Answer) -> Result<Vec<u8>, String> {
        let records = &answer.records;
        let (periods, step) = (answer.periods(), answer.frame().pre);
        let time = periods as f32 * STEP_SECONDS;
        let events = records.get::<Events>()?.unwrap_or_default().known();
        if self.tyres.len() >= KEPT_STEPS {
            self.tyres.remove(0);
            self.events.remove(0);
        }
        if let Some(lamps) = events.iter().rev().find_map(|event| match *event {
            ParticleEvent::Lights { switches, master, lamps } => Some(crate::lights::Lamps { switches, master, lamps }),
            _ => None,
        }) {
            self.lamps = Some(lamps);
        }
        self.impacts.extend(events.iter().filter_map(|event| match *event {
            ParticleEvent::CarDamage(hit) => Some(hit),
            _ => None,
        }));
        self.tyres.push(records.get::<TyrePayloads>()?.unwrap_or_default().tyres());
        self.events.push(events);
        // The sound models step a period at a time (ours: a longer frame's last records, again for each period, its
        // events with the first).
        let sound = Inputs::of(records, &answer.hud);
        if let Some(sound) = &sound {
            let again = sound.again();
            self.sounds.push(sound.clone());
            self.sounds.extend((1..periods).map(|_| again.clone()));
        }
        let dash = records.get::<Dash>()?;
        self.hud = Hud::of(&answer)?;
        self.damage = answer.damage;
        self.detached = records.get()?.unwrap_or_default();
        self.doors = records.get()?.unwrap_or_default();
        self.splits = records.get()?;
        let flow = records.get::<Flow>()?;
        self.rescue_called |= flow.is_some_and(|f| f.helicopter_called);
        self.clock = records.get()?.unwrap_or(self.clock);
        self.hub = records.get()?.or(self.hub);
        self.menu = records.get()?.unwrap_or(self.menu);
        // The custom co-driver's fired calls drive the HUD's notes instead of the stage's callouts, stepped with
        // the answer's distance and speed: the screen follows the voice without an audio device.
        let mut pace = records.get::<Vec<Callout>>()?.unwrap_or_default();
        if self.custom.is_some() {
            pace.clear();
        }
        if let (Some(driver), Some(x), Some(speed)) =
            (self.custom.as_mut(), dash.as_ref().and_then(|d| d.distance), sound.as_ref().map(|s| s.sound.speed))
        {
            for call in driver.step_hud(x, speed) {
                let seconds = 0.7 + if call.called > 0.0 { 0.5 } else { 0.0 } + if call.link { 0.25 } else { 0.0 };
                self.calls.push((step, seconds));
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
            time,
            &pace,
            dash.as_ref(),
            Some(&answer.damage.zones),
            answer.hud.race.is_some_and(|r| r.jump_start),
            flow.as_ref(),
        );
        // The rally-school lesson's screens (SCH1), on a school drive: none clears them; the frame's speech
        // accumulates for the school voice until the viewer takes it.
        let school = records.get::<School>()?;
        self.hud_model.set_school(time, school.as_ref());
        self.hud_model.set_laps(records.get::<Laps>()?.as_ref());
        if let Some(school) = &school {
            self.school_stop |= school.stop;
            self.school_speech.extend(school.speech.iter().copied());
        } else {
            self.school_stop = false;
            self.school_speech.clear();
        }
        self.interactive_poses.extend(answer.poses.iter().map(|pose| (pose.handle, *pose)));
        self.stats.answer(answer.frame().substeps);
        // The frame echoes the input payload; its five control floats become the car's control (CTL1), which the
        // recordings' FRM1 holds and the crew's wheel and hands follow (`CSigCarControl`): the filter's and, under
        // 1.02, the quantizer's values. The payload's flags, periods and magic stay.
        let control = records.get::<Control>()?;
        let mut frame = answer.frame;
        if let Some(Control(control)) = control {
            frame[HEADER_BYTES..HEADER_BYTES + 20].copy_from_slice(&control[..20]);
        }
        Ok(frame)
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
    /// records of the old run still on their way are dropped, and the HUD starts over. `next` is the start of the
    /// replay the new run goes into, 0 for the same one (`rbr_recording::replay::start_next`).
    pub fn restart(&mut self, next: u32) -> Result<Vec<u8>, String> {
        let first = self.first_step.filter(|_| !self.lockstep).ok_or("a restart needs a real-time process")?;
        self.sender().message(RESTART, next, &Controls::default())?;
        let until = Instant::now() + RESTART_WAIT;
        let answer = loop {
            let left = until.saturating_duration_since(Instant::now());
            let (_, answer) = self.frames.recv_timeout(left).map_err(|e| format!("the live process: {e}"))?;
            let answer = answer?;
            if answer.frame().pre == first {
                break answer;
            }
        };
        self.tyres.clear();
        self.events.clear();
        self.sounds.clear();
        self.impacts.clear();
        self.calls.clear();
        self.rescue_called = false;
        self.interactive_poses.clear();
        self.hud_model = self.hud_model.fresh();
        if let Some(driver) = &mut self.custom {
            driver.reset();
        }
        if let Some(kept) = self.steps.lock().unwrap().kept.as_mut() {
            kept.clear();
        }
        self.keep(answer)
    }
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
