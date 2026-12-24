//! `--live` (ours, `rbr_recording::realtime`): the game on this process's clock, one frame per physics step
//! of wall time (1/720 s under NGP, 7 ms under 1.02), each with the newest input the viewer sent, as the original runs
//! a frame per step at a high frame rate. A frame that wakes late takes the steps it missed through the game's frame
//! clock (`Input::frames`), which cuts it to 0.1 s; the clock does not catch up past that. After every frame that
//! stepped a [`Step`] record gives the viewer the force and the car's control, and every 7 ms of game time an answer
//! gives it the frames' picture (`Live::answer_bytes`).
//!
//! A frame is [`Live::run`] of an input payload with the periods it stands for. `--frames-out` logs them, and
//! `--frames` ([`serve_frames`]) runs frames from a log or a tool instead of the clock, the same way.

use std::fs::OpenOptions;
use std::io::{BufWriter, ErrorKind, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rbr_gameplay::ffb::racing_gate;
use rbr_recording::input::{Input, Payload};
use rbr_recording::realtime::{
    Logged, Message, Step, FORCE, INPUT, LOGGED_BYTES, LOG_MAGIC, MESSAGE_BYTES, PAUSE, RESTART, RESUME,
};
use rbr_recording::replay::next_path;
use rbr_recording::{CONTROL_BYTES, STEP_SECONDS};

use super::simhub::PAUSED_EVERY;
use super::Live;
use crate::autopilot::Pilot;

/// Action flag 4: select the input's gear (`CDrive::M6840`); the gear goes with it.
const SELECT_GEAR: u8 = 4;

/// What the viewer sent so far.
#[derive(Default)]
struct Feed {
    /// The newest input and its number.
    input: Input,
    seq: u32,
    /// The action flags since a frame last took them, ORed (each is one press), and the gear the last select asked for.
    flags: u8,
    gear: u8,
    /// The first input came.
    first: bool,
    /// Between a RESUME and a PAUSE, and the RESUMEs so far.
    running: bool,
    resumes: u64,
    /// The viewer asked for a restart (`RESTART`'s number), taken by the clock loop.
    restart: Option<u32>,
    /// The force model the viewer asked for last (`FORCE`'s bits), taken by the clock loop.
    force: Option<u32>,
    /// The input ended (`Ok`) or broke.
    end: Option<Result<(), String>>,
}

type Shared = Arc<(Mutex<Feed>, Condvar)>;

/// The reader of `input`: its messages in a shared [`Feed`], read on a thread.
fn spawn_reader(input: impl Read + Send + 'static) -> Shared {
    let shared: Shared = Arc::default();
    let reader = Arc::clone(&shared);
    thread::spawn(move || read_feed(input, reader));
    shared
}

/// The feed once the reader's first message came: the first input, or the input's end.
fn wait_first(shared: &Shared) -> std::sync::MutexGuard<'_, Feed> {
    let guard = shared.0.lock().unwrap();
    shared.1.wait_while(guard, |f| !f.first && f.end.is_none()).unwrap()
}

/// Writes a record and flushes: every step record and answer goes out at once.
fn write(out: &mut dyn Write, bytes: &[u8]) -> std::io::Result<()> {
    out.write_all(bytes).and_then(|()| out.flush())
}

/// The frame's digest after it ran: the log and the `--frames` and `--replay` comparisons check it. NGP's car's are
/// the frame's car and wheel blocks; our physical car's the same blocks from its own pose, with its engine speed and
/// gear (NGP's car sits parked then, whose blocks never change).
pub(super) fn digest(live: &Live) -> u64 {
    match live.physical() {
        Some(car) => car.digest(),
        None => rbr_physics::step::read::frame_bytes_digest(&live.playback.runner),
    }
}

/// Reads the viewer's messages into `shared` until the input ends.
fn read_feed(mut input: impl Read, shared: Shared) {
    let mut bytes = [0; MESSAGE_BYTES];
    loop {
        let message = match input.read_exact(&mut bytes) {
            Ok(()) => Message::read(&bytes),
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => Err(String::new()),
            Err(e) => Err(e.to_string()),
        };
        let (lock, wake) = &*shared;
        let mut feed = lock.lock().unwrap();
        let input = message.and_then(|m| match (m.tag, Payload::read(&m.payload)) {
            (INPUT, Ok(Payload::Input(input))) => Ok(Some((m.seq, input))),
            (INPUT, _) => Err("a real-time input that is not an input payload".to_owned()),
            (PAUSE, _) => Ok(None).inspect(|_| feed.running = false),
            (RESUME, _) => Ok(None).inspect(|_| (feed.running, feed.resumes) = (true, feed.resumes + 1)),
            (RESTART, _) => Ok(None).inspect(|_| feed.restart = Some(m.seq)),
            (FORCE, _) => Ok(None).inspect(|_| feed.force = Some(m.seq)),
            _ => unreachable!("Message::read takes the five tags only"),
        });
        match input {
            Ok(Some((seq, input))) => {
                feed.flags |= input.flags;
                if input.flags & SELECT_GEAR != 0 {
                    feed.gear = input.gear;
                }
                (feed.input, feed.seq, feed.first) = (input, seq, true);
            }
            Ok(None) => {}
            Err(e) => feed.end = Some(if e.is_empty() { Ok(()) } else { Err(e) }),
        }
        let ended = feed.end.is_some();
        drop(feed);
        wake.notify_all();
        if ended {
            return;
        }
    }
}

/// Serves the real-time protocol: the first input is answered with the first frame, and from the first RESUME the
/// clock runs the frames until the input ends. `pilot` drives instead of the viewer's input; `log` gets every frame
/// ([`Logged`]), `replay` its file when it is a replay's ([`log_restart`]). Returns the drive and the frames that woke
/// more than a step's time late.
pub fn serve_realtime<'a>(
    mut live: Live<'a>,
    input: impl Read + Send + 'static,
    mut output: impl Write,
    mut pilot: Option<Pilot<'a>>,
    mut log: Option<Box<dyn Write>>,
    mut replay: Option<PathBuf>,
) -> Result<(Live<'a>, u64), String> {
    let shared = spawn_reader(input);
    let (lock, wake) = &*shared;
    let mut feed = wait_first(&shared);
    if let Some(end) = feed.end.take() {
        return end.map(|()| (live, 0));
    }
    let payload = feed.input.to_bytes();
    drop(feed);
    // The stage's start: the first input's frame, answered before the clock runs, and after a restart.
    let start = |live: &mut Live<'a>,
                 output: &mut dyn Write,
                 log: &mut Option<Box<dyn Write>>,
                 pilot: &mut Option<Pilot<'a>>,
                 mut payload: [u8; CONTROL_BYTES]|
     -> Result<(Vec<u8>, Answering), String> {
        if let Some(own) = pilot.as_mut().and_then(|p| p.payload(live, None)) {
            payload = own;
        }
        let answer = live.answer(&payload)?;
        still_stepping(live)?;
        let answering = Answering::new(live);
        logged(log, live, payload, 1, live.next_step() - live.start)?;
        write(output, &answer).map_err(|e| e.to_string())?;
        Ok((answer, answering))
    };
    if let Some(log) = log.as_mut() {
        log.write_all(&LOG_MAGIC).map_err(|e| e.to_string())?;
    }
    let (mut last, mut answering) = start(&mut live, &mut output, &mut log, &mut pilot, payload)?;
    let step = f64::from(live.clock.step);
    let period = Duration::from_secs_f64(step);
    let mut stats = Stats::default();
    loop {
        let feed = loop {
            let (feed, wait) =
                wake.wait_timeout_while(lock.lock().unwrap(), PAUSED_EVERY, |f| !f.running && f.end.is_none()).unwrap();
            if !wait.timed_out() {
                break feed;
            }
            drop(feed);
            live.send_simhub(0.0, true);
        };
        if feed.end.is_some() {
            break;
        }
        let resumes = feed.resumes;
        drop(feed);
        let (mut origin, mut ticks) = (Instant::now(), 0u64);
        loop {
            let due = origin + period.mul_f64((ticks + 1) as f64);
            thread::sleep(due.saturating_duration_since(Instant::now()));
            let woke = Instant::now();
            stats.late.push((woke - due).as_secs_f32() * 1000.0);
            let missed = (((woke - origin).as_secs_f64() / step) as u64).max(ticks + 1) - ticks;
            ticks += missed;
            let (input, seq) = {
                let mut feed = lock.lock().unwrap();
                if feed.end.is_some() || !feed.running || feed.resumes != resumes {
                    break;
                }
                let flags = std::mem::take(&mut feed.flags);
                (
                    Input {
                        flags,
                        gear: if flags & SELECT_GEAR != 0 { feed.gear } else { feed.input.gear },
                        ..feed.input
                    },
                    feed.seq,
                )
            };
            if let Some(bits) = lock.lock().unwrap().force.take() {
                live.set_ffb_model(bits);
            }
            let restart = lock.lock().unwrap().restart.take();
            if let Some(next) = restart {
                // The stage starts over in process, answered with its first frame like the first RESUME's.
                live.restart();
                if let Some(log) = log.as_mut() {
                    log_restart(log, &mut replay, next)?;
                }
                (origin, ticks) = (Instant::now(), 0);
                let payload = Input { frames: 0, ..input }.to_bytes();
                (last, answering) = start(&mut live, &mut output, &mut log, &mut pilot, payload)?;
                stats.answers += 1;
                continue;
            }
            let periods = missed.min(u64::from(u8::MAX)) as u32;
            let mut payload = Input { frames: if periods == 1 { 0 } else { periods as u8 }, ..input }.to_bytes();
            if let Some(own) = pilot.as_mut().and_then(|p| p.payload(&live, Some(&last))) {
                payload = own;
            }
            let (_, substeps) = live.run(&payload, periods, false)?;
            still_stepping(&live)?;
            logged(&mut log, &live, payload, periods, substeps)?;
            stats.frames += 1;
            stats.steps += u64::from(substeps);
            stats.long += u64::from(periods > 1);
            if substeps > 0 {
                write(&mut output, &step_record(&live, seq).to_bytes()).map_err(|e| e.to_string())?;
            }
            if let Some(answer) = answering.after(&mut live, periods, input) {
                last = answer;
                write(&mut output, &last).map_err(|e| e.to_string())?;
                stats.answers += 1;
            }
        }
    }
    eprintln!("rbr-standalone: {}", stats.summary(step));
    let end = lock.lock().unwrap().end.take();
    end.unwrap_or(Ok(())).map(|()| (live, stats.long))
}

/// A restart in the `log`: a frame of no periods, or, with the number of the `replay` that the viewer started for the
/// run after a finished one ([`next_path`]), the finished run's log ended and that replay's begun. One that does not
/// open leaves the finished run as it is and the new run without a replay.
fn log_restart(log: &mut Box<dyn Write>, replay: &mut Option<PathBuf>, next: u32) -> Result<(), String> {
    let path = replay.as_deref().filter(|_| next != 0).map(|replay| next_path(replay, next));
    let Some(path) = path else {
        return log.write_all(&Logged::RESTART.to_bytes()).map_err(|e| e.to_string());
    };
    log.flush().map_err(|e| e.to_string())?;
    match OpenOptions::new().append(true).open(&path) {
        Ok(file) => *log = Box::new(BufWriter::new(file)),
        Err(e) => {
            eprintln!("rbr-standalone: {}: {e}; this run keeps no replay", path.display());
            *log = Box::new(std::io::sink());
        }
    }
    *replay = Some(path);
    log.write_all(&LOG_MAGIC).map_err(|e| e.to_string())
}

/// An error once a step stopped the drive: its reason is in the log just before. The process ends with it, so the viewer
/// closes and the launcher shows the log, rather than a car that stands still for no reason the player can see.
fn still_stepping(live: &Live) -> Result<(), String> {
    match live.stopped() {
        true => Err("the drive stopped on a physics error".to_owned()),
        false => Ok(()),
    }
}

/// The fraction of a 7 ms answer period that counts as whole: the steps' f64 sum misses 7 ms by an ulp.
const ANSWER_SLACK: f64 = 1e-6;

/// The answers of a clocked run: one per 7 ms of game time, standing for the frames since the last.
struct Answering {
    /// Game time not answered yet, s.
    unanswered: f64,
    /// The step the next answer starts at.
    from: u32,
}

impl Answering {
    /// From the frame `live` answered last.
    fn new(live: &Live) -> Answering {
        Answering { unanswered: 0.0, from: live.next_step() }
    }

    /// After a frame of `periods` steps' time that took `input`: the answer, once the time makes up 7 ms (the input
    /// echoed with the answer's periods, more than one after a stall).
    fn after(&mut self, live: &mut Live, periods: u32, input: Input) -> Option<Vec<u8>> {
        self.unanswered += f64::from(periods) * f64::from(live.clock.step);
        let answers = (self.unanswered / f64::from(STEP_SECONDS) + ANSWER_SLACK) as u32;
        if answers == 0 {
            return None;
        }
        self.unanswered = (self.unanswered - f64::from(answers) * f64::from(STEP_SECONDS)).max(0.0);
        live.picture();
        let echo = Input { flags: 0, frames: if answers == 1 { 0 } else { answers.min(255) as u8 }, ..input };
        let answer = live.answer_bytes(&echo.to_bytes(), self.from, live.next_step() - self.from);
        self.from = live.next_step();
        Some(answer)
    }
}

/// The step record after a frame: the force the wheel gets (through the racing gate) and the car's control now, and
/// the input `seq` the frame took.
fn step_record(live: &Live, seq: u32) -> Step {
    let force = racing_gate(live.wheel_force(), live.game.stage().state());
    Step { step: live.next_step(), seq, force, control: live.control }
}

/// Logs a frame to `log`, with the digest of the car and wheels after it.
fn logged(
    log: &mut Option<Box<dyn Write>>,
    live: &Live,
    payload: [u8; CONTROL_BYTES],
    periods: u32,
    substeps: u32,
) -> Result<(), String> {
    let Some(log) = log.as_mut() else { return Ok(()) };
    let digest = digest(live);
    log.write_all(&Logged { payload, periods, substeps, digest }.to_bytes()).map_err(|e| e.to_string())
}

/// `--frames`: the frames of `input` (a [`LOG_MAGIC`] stream) instead of the clock, each run as the clock runs it
/// ([`Live::run`], with its picture) and answered on `output`; a frame from `--frames-out` is compared with the drive's
/// substeps and digest. Returns the run and the comparison's line; an error at the first frame that differs.
pub fn serve_frames<'a>(
    mut live: Live<'a>,
    mut input: impl Read,
    mut output: impl Write,
    mut pilot: Option<Pilot<'a>>,
    mut log: Option<Box<dyn Write>>,
) -> Result<(Live<'a>, String), String> {
    let mut last: Option<Vec<u8>> = None;
    let mut magic = [0; 4];
    match input.read_exact(&mut magic) {
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok((live, "no frames".to_owned())),
        r => r.map_err(|e| e.to_string())?,
    }
    if magic != LOG_MAGIC {
        return Err("--frames: not a frame stream (RTF1)".to_owned());
    }
    if let Some(log) = log.as_mut() {
        log.write_all(&LOG_MAGIC).map_err(|e| e.to_string())?;
    }
    let (mut frames, mut checked, mut steps) = (0, 0, 0);
    // The frame that starts the stage: the first, and the first after a restart.
    let mut first = true;
    let mut bytes = [0; LOGGED_BYTES];
    loop {
        match input.read_exact(&mut bytes) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
            r => r.map_err(|e| e.to_string())?,
        }
        let mut frame = Logged::from_bytes(&bytes);
        if frame.is_restart() {
            live.restart();
            if let Some(log) = log.as_mut() {
                log.write_all(&Logged::RESTART.to_bytes()).map_err(|e| e.to_string())?;
            }
            first = true;
            continue;
        }
        // `--pilot` replaces each frame's payload with its own (screenshots of a drive nobody plays).
        if let Some(own) = pilot.as_mut().and_then(|p| p.payload(&live, last.as_deref())) {
            frame.payload = own;
        }
        let (pre, substeps) = live.run(&frame.payload, frame.periods, true)?;
        // The first frame is the image's own call, whose steps count from the image's.
        let substeps = if std::mem::take(&mut first) { live.next_step() - live.start } else { substeps };
        if frame.checked() {
            let digest = digest(&live);
            if (substeps, digest) != (frame.substeps, frame.digest) {
                return Err(format!(
                    "frame {frames} (step {pre}): {substeps} substeps, digest {digest:#018x}; the drive's {} \
                     substeps, {:#018x}",
                    frame.substeps, frame.digest
                ));
            }
            checked += 1;
        }
        logged(&mut log, &live, frame.payload, frame.periods, substeps)?;
        let answer = live.answer_bytes(&frame.payload, pre, live.next_step() - pre);
        output.write_all(&answer).and_then(|()| output.flush()).map_err(|e| e.to_string())?;
        last = Some(answer);
        (frames, steps) = (frames + 1, steps + substeps);
    }
    if let Some(log) = log.as_mut() {
        log.flush().map_err(|e| e.to_string())?;
    }
    Ok((live, format!("{frames} frames ({steps} steps), {checked} compared, all equal")))
}

/// How `--replay` runs the drive's frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pace {
    /// On the clock, as the drive ran them: the viewer watches.
    #[default]
    Clock,
    /// Back to back, as fast as the answers are read (a video's offline render); the output ends with the frames.
    Free,
}

/// `--replay`: serves the real-time protocol with a replay's `frames` (`rbr_recording::replay`, the frames of its last
/// start) in place of the viewer's input, each run as the clock ran it and compared with the drive's substeps and
/// digest. The viewer's PAUSE and RESUME stop and go on, RESTART starts the replay over; at its end the clock waits
/// for a RESTART or the input's end, or under [`Pace::Free`] the run ends. Returns the run and the comparison's line;
/// an error at the first frame that differs. `trace` gets each frame that stepped (`--replay-trace`).
pub fn serve_replay<'a>(
    mut live: Live<'a>,
    frames: &[Logged],
    input: impl Read + Send + 'static,
    mut output: impl Write,
    pace: Pace,
    mut trace: Option<&mut crate::replay_trace::ReplayTrace>,
) -> Result<(Live<'a>, String), String> {
    let (first, rest) = frames.split_first().ok_or("the replay has no frames")?;
    let shared = spawn_reader(input);
    let (lock, wake) = &*shared;
    let compare = |live: &Live, at: usize, frame: &Logged, substeps: u32| {
        let digest = digest(live);
        if !frame.checked() || (substeps, digest) == (frame.substeps, frame.digest) {
            return Ok(());
        }
        Err(format!(
            "the replay differs at frame {at}: {substeps} substeps, digest {digest:#018x}; the drive's {} substeps, \
             {:#018x} (another build, install, car, setup or profile than the drive's)",
            frame.substeps, frame.digest
        ))
    };
    // The stage's start: the first frame, answered before the clock runs.
    let start = |live: &mut Live<'a>, output: &mut dyn Write| -> Result<Answering, String> {
        let answer = live.answer(&first.payload)?;
        compare(live, 0, first, live.next_step() - live.start)?;
        write(output, &answer).map_err(|e| e.to_string())?;
        Ok(Answering::new(live))
    };
    let feed = wait_first(&shared);
    if feed.end.is_some() {
        drop(feed);
        return Ok((live, "not watched".to_owned()));
    }
    drop(feed);
    let mut answering = start(&mut live, &mut output)?;
    let period = Duration::from_secs_f64(f64::from(live.clock.step));
    let (mut next, mut steps) = (0, 0u64);
    'run: loop {
        let feed = wake.wait_while(lock.lock().unwrap(), |f| !f.running && f.end.is_none()).unwrap();
        if feed.end.is_some() {
            break;
        }
        let resumes = feed.resumes;
        drop(feed);
        let (mut origin, mut ticks) = (Instant::now(), 0u64);
        loop {
            if let Some(bits) = lock.lock().unwrap().force.take() {
                live.set_ffb_model(bits);
            }
            if lock.lock().unwrap().restart.take().is_some() {
                live.restart();
                answering = start(&mut live, &mut output)?;
                (next, steps, origin, ticks) = (0, 0, Instant::now(), 0);
            }
            let Some(frame) = rest.get(next) else {
                if pace == Pace::Free {
                    break 'run;
                }
                // The end: the last answer stays until a restart, a pause or the input's end.
                let feed = wake
                    .wait_while(lock.lock().unwrap(), |f| {
                        f.end.is_none() && f.running && f.restart.is_none() && f.resumes == resumes
                    })
                    .unwrap();
                if feed.end.is_some() || !feed.running || feed.resumes != resumes {
                    continue 'run;
                }
                drop(feed);
                (origin, ticks) = (Instant::now(), 0);
                continue;
            };
            ticks += u64::from(frame.periods);
            if pace == Pace::Clock {
                thread::sleep((origin + period.mul_f64(ticks as f64)).saturating_duration_since(Instant::now()));
            }
            {
                let mut feed = lock.lock().unwrap();
                if feed.end.is_some() || !feed.running || feed.resumes != resumes {
                    continue 'run;
                }
                if feed.restart.take().is_some() {
                    drop(feed);
                    live.restart();
                    answering = start(&mut live, &mut output)?;
                    (next, steps, origin, ticks) = (0, 0, Instant::now(), 0);
                    continue;
                }
            }
            let (_, substeps) = live.run(&frame.payload, frame.periods, false)?;
            compare(&live, next + 1, frame, substeps)?;
            (next, steps) = (next + 1, steps + u64::from(substeps));
            if substeps > 0 {
                write(&mut output, &step_record(&live, 0).to_bytes()).map_err(|e| e.to_string())?;
                if let Some(trace) = trace.as_deref_mut() {
                    trace.frame(&live, substeps, &live.control)?;
                }
            }
            let input = match Payload::read(&frame.payload) {
                Ok(Payload::Input(input)) => input,
                _ => Input::default(),
            };
            if let Some(answer) = answering.after(&mut live, frame.periods, input) {
                write(&mut output, &answer).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok((live, format!("{} of {} frames ({steps} steps) run, all equal", next + 1, frames.len())))
}

/// The clock's figures, printed at the end.
#[derive(Default)]
struct Stats {
    frames: u64,
    steps: u64,
    /// Frames that stood for more than one step's time (a late wake).
    long: u64,
    answers: u64,
    /// Each wake's lateness, ms.
    late: Vec<f32>,
}

impl Stats {
    fn summary(&mut self, step: f64) -> String {
        self.late.sort_by(f32::total_cmp);
        let at = |q: f64| self.late.get(((self.late.len().max(1) - 1) as f64 * q) as usize).copied().unwrap_or(0.0);
        format!(
            "real time: {} frames of {:.3} ms, {} steps, {} frames of more than one step's time, {} answers; wake \
             late p50 {:.3} ms, p99 {:.3}, max {:.3}",
            self.frames,
            step * 1000.0,
            self.steps,
            self.long,
            self.answers,
            at(0.5),
            at(0.99),
            at(1.0)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A RESTART message flags the restart without touching the clock or the input: the clock loop takes it.
    #[test]
    fn restart_message_flags_the_restart() {
        let input = Input::default().to_bytes();
        let mut bytes = Vec::new();
        for tag in [INPUT, PAUSE, RESUME, RESTART] {
            bytes.extend_from_slice(&Message { tag, seq: 7, payload: input }.to_bytes());
        }
        let shared: Shared = Arc::default();
        read_feed(Cursor::new(bytes), Arc::clone(&shared));
        let feed = shared.0.lock().unwrap();
        assert!(feed.first);
        assert!(feed.running);
        assert_eq!(feed.resumes, 1);
        assert_eq!(feed.restart, Some(7));
    }

    #[test]
    fn a_restart_after_a_finish_goes_on_in_the_next_replay() {
        use rbr_recording::replay::{header, start_next, Replay};
        let dir = std::env::temp_dir().join(format!("rbr-realtime-next-replay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("1-track_54_E.rrp");
        std::fs::write(&first, header(&[])).unwrap();
        let open = |path: &PathBuf| Box::new(BufWriter::new(OpenOptions::new().append(true).open(path).unwrap()));
        let frame = |n| Logged { payload: [n; CONTROL_BYTES], periods: 1, substeps: 1, digest: 9 };
        let (mut log, mut replay): (Box<dyn Write>, _) = (open(&first), Some(first.clone()));
        log.write_all(&LOG_MAGIC).unwrap();
        log.write_all(&frame(1).to_bytes()).unwrap();
        // A restart before the finish starts the same replay over.
        log_restart(&mut log, &mut replay, 0).unwrap();
        log.write_all(&frame(2).to_bytes()).unwrap();
        let next = start_next(&first, 5).unwrap();
        log_restart(&mut log, &mut replay, 5).unwrap();
        log.write_all(&frame(3).to_bytes()).unwrap();
        // The third run's replay was never started: the second's stays as it ended.
        log_restart(&mut log, &mut replay, 9).unwrap();
        log.write_all(&frame(4).to_bytes()).unwrap();
        drop(log);
        let frames = |path: &PathBuf| Replay::read(&std::fs::read(path).unwrap()).unwrap().frames;
        assert_eq!((frames(&first), frames(&next)), (vec![frame(2)], vec![frame(3)]));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
