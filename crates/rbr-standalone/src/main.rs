//! The standalone program's first, headless form (milestone S0): the gameplay loop
//! (`rbr_gameplay::game::Game`) drives the Rust physics step (`rbr_physics::step::runner`), with no emulator and no
//! original code, from the boot's memory image, and the car and the wheels are compared with the recording after
//! every step.
//!
//! Usage: rbr-standalone --recording X --stage NAME --boot [--steps N] [--data DIR] [--events-out FILE] [--recorded-payload [--extra-payloads FILE] [--wall-clock FILE]] [--trace-out FILE] [WEATHER]
//!        rbr-standalone --live --stage NAME --boot [WEATHER] [--car N] [--data DIR]
//!        rbr-standalone --autopilot OUT --boot [--car N] [WEATHER] --stage NAME [--steps N] [--top-speed M/S] [--aim X,Y[,COAST]] [--data DIR]
//!
//! `--stage` names the recording's stage (`track-54_E`); its `.dls` markers and `.trk` driveline are read from
//! `DIR/Maps` (default `$RBR_DATA`). The car number is `--car`, else the recording's `.auto` second word, else 0.
//!
//! A community stage in a folder of its own (RallySimFans, `notes/formats.md` "RSF stages") is `--stage-dir FOLDER`, or
//! `--rsf-stage ID` with `--rsf-root DIR` (else `$RBR_RSF`), or `--stage` with the path of its files without the
//! extension (`.../101-Autiovaara II/track-101_O`, which fixes the variant). The weather picks the variant from the
//! stage's `TrackSettings<id>.ini` (`Season::of_rsf`, ours), and its surface is RSF's (`rsf::Surface`).
//!
//! `--boot` (required) starts from the image `boot/` builds from the data (`$RBR_PATCH` gives the 1.02 exe), at the
//! stage start: the race is a quick race of the
//! stage's map and the car, on the recording's `.auto` tyre (its fourth word), else the surface's.
//!
//! `--championship rookie|professional|champion [--championship-damage off|safe|reduced|realistic]` (with `--boot`)
//! runs the stage as a championship's (flow mode 3, `rbr_gameplay::race_options::ChampionshipOptions`): the season's
//! skill sets the outside-assistance penalty (10, 20, 35 s) and shuts the assistance gate at champion, and the
//! championship's damage level (default realistic, the game's) goes to the car instead of `--damage`'s. The boot
//! builds no season daemon: the gate reads the skill from the race (`exe_view::season_skill`, ours).
//! `--championship-false-starts N` gives the player's false starts so far in the rally: a jump start costs 10, 15, 30
//! or 600 s by it (`E80Daemon::IdxFloat`), and the result says whether the stage had one (`false_start`).
//! `--start-time H:MM` gives the start board's clock: a championship stage's is the season queue's head (the launcher's
//! `season_events::start_clock`, `FUN_005733c0`), a quick race's the time of day the launcher draws it at (ours);
//! without it the board takes the cloud letter's, as the game's quick race.
//! `--rally-next stage|service|end` says what follows the championship stage: `end` makes it the rally's last (a
//! finish in a car that can't drive opens page 0x13, not 0x18), `service` picks page 0x18's text (`live::RallyNext`).
//!
//! `--damage-in FILE` (with `--boot`) starts a championship stage with the damage the stage before left
//! (`rbr_gameplay::car_damage`); `--damage-out FILE` and `--result-out FILE` (with `--autopilot`, or `--live --boot`)
//! write the damage and the stage's result after the drive, or when the viewer closes the live run (`rally.rs`).
//!
//! `WEATHER` is `[--weather N] [--tyre N] [--wear W] [--season-row N]`: `StartGame`'s
//! weather (0 good, 1 random, 2 bad; default the `.auto`'s third word, else 0) and tyre (default as above); the wear
//! (`new`, `normal`, `worn`) the random weather draws (default `normal`) or the bad weather keeps from before the race
//! (default `new`, a fresh game's); and the random weather's season row (default the map's first). An explicit
//! `--wear` sets the boot's wear for any preset. The weather must load `--stage` (`rbr_gameplay::weather`).
//! `--rand-seed N` draws the random weather's row and wear as the game does, from the CRT's `rand()` after `srand(N)`
//! (`weather::random_draws`; the game seeds with `time(NULL)`); `--season-row` and `--wear` still override it.
//!
//! `OPTIONS` is `[--damage off|safe|reduced|realistic] [--auto-gears on|off] [--gear-guard on|off]
//! [--neutral-lock on|off] [--clutch-help on|off]`, the menu's race options (`rbr_gameplay::race_options`,
//! `notes/gameplay.md` "Race options"); the defaults are the game's and the reference drives' (safe, off, on, off, on). The
//! damage level also sets the outside-assistance penalty (10, 10, 20, 35 s). Without `--damage` and `--auto-gears` the
//! recording's `.auto` fifth and sixth words give them (the harness writes them to 0x1660850 and 0x1660814).
//!
//! `--live` is the viewer's stepping process (`live/`, `rbr_recording::realtime`): the game on this process's clock, a
//! frame per physics step with the viewer's newest input from stdin, a step record after each and an answer (frame,
//! HUD and the other records) per 7 ms of game time on stdout, from the stage start on. It takes no recording. Play
//! it with the viewer, from the repository root (the viewer's `--live` takes the rest of the line as the command):
//!
//! `RBR_DATA=<install> target/release/viewer track-54_E --car COROLLA --live target/release/rbr-standalone --live --boot --ngp-physics <physics.rbz> --stage track-54_E`
//!
//! `--pilot autopilot|RECORDING` (with `--live`) drives the live run itself, for unattended live runs that the viewer
//! draws as a player's: the autopilot below, once a frame, or the recording's control of each step it feeds (the
//! viewer's input is ignored; `autopilot::Pilot`). At the end of its input `--live` prints the clock's figures.
//!
//! `--frames-out FILE` logs the clock's frames, and `--live ... --frames FILE|-` runs frames from such a log (compared
//! frame by frame: steps and car) or from stdin instead of the clock, each answered on stdout: the lockstep of the
//! tools that step a drive themselves (`live::serve_frames`, `rbr_recording::realtime::Logged`; `--pilot` drives those
//! frames too, for the viewer's `--screenshot` of a drive).
//!
//! `--frames FILE --frames-out NEW_FILE` captures the state digests of a fixed-step run in the same log format.
//! `--replay-out FILE` appends the clock's frames, restarts marked, to a replay the viewer started, and `--replay FILE`
//! runs the replay's frames of its last start in place of the viewer's input, on the clock (`--replay-pace clock`, the
//! viewer's PAUSE, RESUME and RESTART as in a drive) or back to back (`free`, for a video), compared frame by frame.
//! `--replay-trace FILE` (with `--replay`) writes the car's state and each wheel's tyre after each frame
//! (`replay_trace.rs`, research tooling, read-only), and with `--tyre-probe FILE` the wheels' tyre frames. `--replay-tyre STEP:MODEL` changes the tyre model at STEP and runs the drive's inputs on uncompared (research). A replay writes no other files: neither the records (`--saves` is read for the profile's input filter) nor the rally's.
//!
//! `--telemetry-udp ADDR:PORT` (with `--live`, off by default) sends NGP's UDP telemetry packet after each driving
//! frame (`live/telemetry.rs`); a replay sends none, as NGP.
//! `--telemetry-out FILE` (with `--boot --recording X`, research tooling) writes that packet after each driving step
//! for `harness/telemetry_udp.py exact`, which compares it with the original's packets of the recorded drive.
//!
//! `--events-out FILE` (with `--boot --recording X`) runs the recording's controls through the live boot and writes the
//! PTC1 and PEV1 records of each step it answers (`events_out.rs`): the viewer's playback takes the lamps from them.
//!
//! `--recorded-payload` (headless) feeds each step the recorded payload as it is instead of the replay entry rounded
//! from it (an NGP live drive's is unquantized); `--trace-out FILE` writes our car and wheels after each step as FRM1
//! frames, with the force-feedback force, engine speed, gear, tyre slip, application state and the wheel's magnitude
//! (with `--ffb-settings`) in `FILE.ext` (`headless/trace.rs`);
//! `--extra-payloads FILE` (with `--recorded-payload`) emits more payloads before a step's own: records of `u32 pre`
//! and the 0x20-byte payload, for a step whose control input took more than one (an RSF session's CTL1).
//! `--wall-clock FILE` (with `--recorded-payload`) times NGP's starter by the recording's clock: records of `u32 pre` and
//! `u64 us` (an RSF session's STP1).
//!
//! `--autopilot OUT --boot` drives from the stage start (`live::Live::boot`, the race as `--live --boot` takes it)
//! with a driveline-following controller (`autopilot/`) for at most `--steps` steps (`--top-speed`: the controller's top speed, m/s) and
//! writes a playback to `OUT`, which holds the live steps only. `--aim` drives into a stage point
//! (`autopilot::Aim`).
//!
//! The headless run's loop runs from the recording's first frame: from the boot's step 0, each frame's physics substep
//! is a pure `StepForward` on the image's memory, with the control `Game` emits from the recorded payload. It runs
//! everything pure: the load settle's `StepForward(40)` frames, the camera's go and the countdown, then driving.
//! `Game` gives each application state change to the pure memory (`PhysicsStep::app_state`, `SetAppState`'s store),
//! so a control emitted while driving reaches the car. The compare is `rbr_physics::step::runner::Compare`'s. `Game`'s time
//! card and clock are compared with the bound `CTimeKeeper`'s in `Mem` at the boot and after every step. A call the
//! runner cannot run stops the run, with its step and address; there is no fallback.
//!
//! The physics step is the image's loaded `MaxTimeStep` (`runner::max_time_step`), and the camera's go comes at the
//! first frame after the settle frames (the frame headers' substeps).

use std::panic;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rbr_formats::car_pack;
use rbr_formats::data::Data;
use rbr_gameplay::control::QuantizedControl;
use rbr_gameplay::weather::{self, Season};
use rbr_recording::replay::{keep_fingerprint, kept_fingerprint, Replay};

use args::{Args, USAGE};
use physics::{payload, physical, run_guarded};
use stage::{stage_data, StageData};

/// Counts the allocations for `--boot`'s timing line.
#[global_allocator]
static ALLOCATOR: rbr_counters::Counting = rbr_counters::Counting;

mod args;
mod autopilot;
mod boot;
mod car_spec;
mod car_tests;
mod colliders;
mod events_out;
mod fingerprint;
mod handles;
mod headless;
mod live;
mod ngp_ffb;
mod physics;
mod profile;
mod race;
mod rally;
mod replay_trace;
mod saves;
mod stage;
mod tyre_probe;

fn main() -> ExitCode {
    let code = run();
    // An `exe-reads` build's words read first (`RBR_EXE_READS`, `scripts/gen-exe-data.py`).
    if let Err(e) = rbr_physics::mem::exe_reads::dump() {
        eprintln!("RBR_EXE_READS: {e}");
    }
    code
}

#[allow(clippy::redundant_locals)] // the shadow rebinds `args` mutably for `--car-tests`
fn run() -> ExitCode {
    let mut args = match args::args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(dir) = &args.engine_cache {
        rbr_engine::set_calibration_cache(dir);
    }
    let patch = std::env::var_os("RBR_PATCH").map(PathBuf::from);
    let data = Data::new(args.data.clone(), patch);
    if let (Some(rsf), true) = (&args.rsf, args.stage.is_empty()) {
        // A community stage by folder or id: its variant is the weather's letter, as the season row's for retail.
        match race::race_weather(&args, rsf.id) {
            Ok((_, weather)) => args.stage = rsf.stage(weather.letter_char()),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    }
    // A pad stage (`--stage pad-<name>`): prepared here, then run as the prepared stage with `--btb 41` and the
    // pad's surface; an explicit `--surface` still wins. The data dir (`Maps`) is known at this point.
    if let Some(material) = rbr_btb::pad::material(&args.stage) {
        match rbr_btb::pad::prepare(material, &data) {
            Ok(pad) => {
                eprintln!("rbr-standalone: pad {} is {}", args.stage, pad.stage);
                args.stage = pad.stage;
                if args.surface.is_none() {
                    args.surface = Some(pad.surface);
                }
                args.btb = Some(rbr_btb::stage::SKY_MAP);
            }
            Err(e) => {
                eprintln!("pad {}: {e}", args.stage);
                return ExitCode::FAILURE;
            }
        }
    }
    let mut args = args;
    let recording = args.recording.as_deref();
    // A pack car's record word is the slot the game holds it in (`car_pack::SLOT`).
    let car = match (&args.rsf_car, &args.pack_car.pack, &args.pack_car.spec) {
        (Some(_), _, _) | (_, _, Some(_)) | (None, Some(_), None) => car_pack::SLOT,
        (None, None, None) => args.car.or_else(|| recording.and_then(|r| race::recorded_word(r, 1))).unwrap_or(0),
    };
    let stage = match stage_data(&data, &args.stage, car) {
        Ok(stage) => StageData { btb: args.btb.is_some(), ..stage },
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // Stops and port failures are reported per run (headless) or per answer (live), not by the panic hook.
    panic::set_hook(Box::new(|_| {}));
    if args.car_tests {
        return car_tests::run(&mut args, &data, &stage);
    }
    let (data, race) = match race::race(&args, data, &stage, car) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if args.live {
        return live(&args, &data, &race, &stage);
    }
    if let Some(out) = &args.autopilot {
        if args.physics.is_physical() {
            return autopilot_physical(&args, out, &data, &race, &stage);
        }
        return autopilot(&args, out, &data, &race, &stage);
    }
    if let (Some(out), Some(recording)) = (&args.events_out, recording) {
        return events(&args, out, &data, &race, &stage, recording);
    }
    let Some(recording) = recording else {
        unreachable!("args() requires a recording unless --live or --autopilot --boot");
    };
    headless::run_all(&args, &data, &stage, &race, recording)
}

/// `--live`: serves the viewer's protocol from the boot (`live/`), then writes the rally's files.
fn live(args: &Args, data: &Data, race: &boot::Race, stage: &StageData) -> ExitCode {
    // The files the drive runs on: kept beside the replay it records, compared with those of the one it plays.
    let files = || fingerprint::of(data, &args.stage, race, args.pack_car.spec.as_deref(), !args.physics.is_physical());
    if let Some(replay) = &args.replay_out {
        if let Err(e) = files().and_then(|f| keep_fingerprint(replay, &f).map_err(|e| e.to_string())) {
            eprintln!("rbr-standalone: {}: {e}; the replay keeps no fingerprint", replay.display());
        }
    }
    let changed = args.replay.as_deref().and_then(kept_fingerprint).and_then(|drove| match files() {
        Ok(now) => fingerprint::changed(&drove, &now),
        Err(e) => {
            eprintln!("rbr-standalone: {e}; the replay's files are not compared");
            None
        }
    });
    if let Some(files) = changed {
        eprintln!("rbr-standalone: {files} have changed since the replay was driven");
    }
    let r = run_guarded("the live run", || {
        // Our physical car builds from a spec: a retail slot car's is its physics folder's in NGP's archive.
        let chosen = match args.physics.is_physical() {
            true => {
                let chosen = physical::race_car(race, args.pack_car.spec.as_deref())?;
                physical::drivable(race, &chosen)
                    .map_err(|why| format!("--physics physical --live: {} ({why})", args.stage))?;
                Some(chosen)
            }
            false => None,
        };
        let boot = if chosen.is_some() { live::Live::boot_physical } else { live::Live::boot };
        let mut live = boot(data, &args.stage, race, stage, args.marker_settings, true)?;
        if let Some(chosen) = chosen {
            // Our physical car on the stage alone, no NGP car; its force is its tyres' (decision 9).
            let mut car = physical::build(race, &chosen, args.physics.engine)?;
            let handle = live.world_handle();
            let fit = physical::use_body_hull(
                &mut car,
                data,
                race,
                handle.start_pose().expect("boot_physical holds the start"),
                handle,
            );
            let damage = physical::race_damage(data, race, &car, fit);
            let rest = physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity);
            live.set_physical_car(car, &chosen.spec, physical::aids(race), rest);
            if args.ffb_shafts {
                live.set_ffb_model(rbr_recording::realtime::FORCE_SHAFTS);
            }
            live.set_physical_damage(damage);
            eprintln!("rbr-standalone: our physical car ({}) on the stage, no NGP car", chosen.spec.name);
        } else {
            if args.ffb_tyres.is_some() {
                live.set_ffb_tyres(args.ffb_surface);
            }
        }
        live.set_steering(args.steering);
        if let Some(dir) = &args.saves {
            let saves = stage.saves(dir, args.physics, args.profile.as_deref())?;
            live.set_saves(if args.keeps_records() { saves } else { saves.dry() });
        }
        // The start board's clock: `--start-time` (a championship stage's from the season, a quick race's time of
        // day), else the time of day by the race's cloud letter (`weather::start_clock`).
        let cloud_letter = Some(race).and_then(|race| {
            let season = Season::load();
            Some(season.rows.get(race.weather.row?)?.cloud_letter)
        });
        if let Some(seconds) = args.start_time.or_else(|| cloud_letter.and_then(weather::start_clock)) {
            live.set_start_clock(seconds);
        }
        let pilot = match &args.pilot {
            Some(what) => Some(autopilot::Pilot::new(what, stage, &live)?),
            None => None,
        };
        if let Some(next) = args.rally_next {
            live.set_rally_next(next);
        }
        live.set_rally_files(rally::Files { damage: args.damage_out.clone(), result: args.result_out.clone() });
        // NGP sends no telemetry while a replay plays.
        if let (Some(to), None) = (args.telemetry_udp, &args.replay) {
            live.set_telemetry(live::Telemetry::open(to).map_err(|e| format!("--telemetry-udp {to}: {e}"))?);
        }
        if let (Some(to), None) = (args.simhub, &args.replay) {
            live.set_simhub(live::SimHub::open(to, &args.stage).map_err(|e| format!("--simhub {to}: {e}"))?);
        }
        let live = if let Some(path) = &args.replay {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let replay = Replay::read(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            let output = std::io::BufWriter::new(std::io::stdout());
            let probe = args.tyre_probe.as_deref().map(|p| tyre_probe::TyreProbe::create(p, args.tyre_probe_every));
            let mut trace = match args.replay_trace.as_deref() {
                Some(path) => Some(replay_trace::ReplayTrace::create(path, probe.transpose()?)?),
                None => None,
            };
            let (_, line) =
                live::serve_replay(live, &replay.frames, std::io::stdin(), output, args.replay_pace, trace.as_mut())
                    .map_err(|e| match changed {
                        Some(files) => format!("{e}; {files} have changed since the replay was driven"),
                        None => e,
                    })?;
            trace.map(replay_trace::ReplayTrace::finish).transpose()?;
            eprintln!("rbr-standalone: --replay: {line}");
            return Ok(());
        } else if let Some(path) = &args.frames {
            let input: Box<dyn std::io::Read> = match path.as_str() {
                "-" => Box::new(std::io::stdin()),
                path => {
                    Box::new(std::io::BufReader::new(std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?))
                }
            };
            // Recording a fixed-step run requires a fresh output. In particular,
            // it cannot truncate the input if the two names resolve to one file.
            let log = args
                .frames_out
                .as_ref()
                .map(|path| {
                    let file = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    Ok::<Box<dyn std::io::Write>, String>(Box::new(std::io::BufWriter::new(file)))
                })
                .transpose()?;
            let (live, line) = live::serve_frames(live, input, std::io::BufWriter::new(std::io::stdout()), pilot, log)?;
            eprintln!("rbr-standalone: --frames: {line}");
            live
        } else {
            let file = match (&args.frames_out, &args.replay_out) {
                (Some(path), _) => Some((path, std::fs::File::create(path))),
                (None, Some(path)) => Some((path, std::fs::OpenOptions::new().append(true).open(path))),
                (None, None) => None,
            };
            let log = match file {
                Some((path, file)) => {
                    Some(Box::new(std::io::BufWriter::new(file.map_err(|e| format!("{}: {e}", path.display()))?))
                        as Box<dyn std::io::Write>)
                }
                None => None,
            };
            let replay = args.replay_out.clone();
            live::serve_realtime(live, std::io::stdin(), std::io::stdout(), pilot, log, replay)?.0
        };
        // The stage's end when the viewer closes: the rally's files (ours).
        live.report()
    });
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rbr-standalone: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--events-out OUT`: the recording's controls through the live boot, with the particle and lamp records of each step
/// (`events_out.rs`).
fn events(args: &Args, out: &Path, data: &Data, race: &boot::Race, stage: &StageData, recording: &Path) -> ExitCode {
    let r = run_guarded("the events run", || {
        let live = live::Live::boot(data, &args.stage, race, stage, args.marker_settings, true)?;
        events_out::write(live, stage, recording, out)
    });
    match r {
        Ok(written) => {
            eprintln!("rbr-standalone: {} steps of events in {}", written.steps, out.display());
            if let Some(step) = written.diverged {
                eprintln!("rbr-standalone: the replay's car differs from the recording's from step {step}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rbr-standalone: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--autopilot OUT --physics physical`: our physical car on the booted stage (`autopilot/physical.rs`):
/// the stage boots as the NGP drive's, the car is built from the chosen car's spec core (the surface's
/// variant and default setup, the calibrated brush tyres — `brush-default` for a `--car-spec` car, which
/// has no pack wheels to calibrate from — and the profile's `curve` engine) and driven by the autopilot
/// through the contract to the stage's end or `--steps`. `OUT` (and `--trace-speed`, the same text) is the
/// trace, not a playback: no FRM1 frames exist for a car outside the image. NGP's car is never stepped.
fn autopilot_physical(args: &Args, out: &Path, data: &Data, race: &boot::Race, stage: &StageData) -> ExitCode {
    let r = run_guarded("the physical autopilot", || {
        let chosen = physical::race_car(race, args.pack_car.spec.as_deref())?;
        let live = live::Live::boot_physical(data, &args.stage, race, stage, args.marker_settings, false)?;
        let mut car = physical::build(race, &chosen, args.physics.engine)?;
        let handle = live.world_handle();
        let boot = handle.start_pose().expect("boot_physical holds the start");
        let fit = physical::use_body_hull(&mut car, data, race, boot, handle);
        let damage = physical::race_damage(data, race, &car, fit);
        let start = physical::start_pose(&car, boot, handle);
        let line = physical::drive_line(handle, &stage.track);
        let mut physical = physical::Physical::new(car, &chosen.spec, line, start, None)
            .with_damage(damage)
            .with_contacts(physical::scenery(handle), None);
        // The trace's ffb column: the force feedback's torque from the tyres before the curve.
        physical.set_ffb(physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity).sensitivity);
        physical.set_ffb_shafts(args.ffb_shafts);
        let drove = autopilot::physical::drive_physical(
            &live,
            physical,
            stage,
            args.steps as u32,
            args.top_speed,
            args.flat_out,
            args.plan,
            None,
        );
        std::fs::write(out, &drove.trace).map_err(|e| format!("{}: {e}", out.display()))?;
        if let Some(path) = &args.trace_speed {
            std::fs::write(path, &drove.trace).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if let (Some(path), Some(damage)) = (&args.damage_out, &drove.damage) {
            rally::write_damage(damage, path)?;
        }
        Ok(drove)
    });
    match r {
        Ok(d) => {
            println!(
                "{}: from step 0, {} steps driven, finish {}, ended by {}",
                out.display(),
                d.steps,
                if d.reached { "reached" } else { "not reached" },
                d.end
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rbr-standalone: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--autopilot OUT`: drives from the boot and writes the playback (`autopilot/`).
/// `--flat-out` holds full throttle without braking for pace measurement (the steering and the gear shifts stay the
/// controller's); `--brake-from` brakes fully from a speed to a standstill (`--brake-pedal` at a partial pedal,
/// `--brake-slip` threshold braking at a slip ratio, `--brake-abs` a per-wheel ABS at one, `--brake-hold` on the brake for a while after the stop, `--brake-declutch` with the clutch in, which needs `--clutch-help off`, `--brake-throttle` with a throttle held under the brake);
/// `--circle` drives a steady-state circle with the target speed ramping up; `--trace-speed FILE` writes each step's
/// time, speed, pedals, gear and position, the engine speed the gear gives with the clutch engaged (0 in neutral), the
/// wheels' rim speeds and last the steering's filtered force-feedback torque (`ffb`; `autopilot/drive.rs`).
fn autopilot(args: &Args, out: &Path, data: &Data, race: &boot::Race, stage: &StageData) -> ExitCode {
    let r = run_guarded("the autopilot", || {
        let mut live = live::Live::boot(data, &args.stage, race, stage, args.marker_settings, false)?;
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        // With `--saves` the drive runs on to the race's end, which submits the stage record and the personal best as
        // the live drive does.
        if let Some(dir) = &args.saves {
            let saves = stage.saves(dir, args.physics, args.profile.as_deref())?;
            live.set_saves(if args.keeps_records() { saves } else { saves.dry() });
        }
        autopilot::drive(
            live,
            &[],
            neutral,
            stage,
            args.steps as u32,
            args.top_speed,
            args.aim,
            &autopilot::Measure {
                flat_out: args.flat_out,
                drive_slip: args.drive_slip,
                clutch: !args.aids.clutch_help,
                brake_from: args.brake_from,
                brake_pedal: args.brake_pedal,
                brake_slip: args.brake_slip,
                brake_abs: args.brake_abs,
                brake_hold: args.brake_hold,
                brake_declutch: args.brake_declutch,
                brake_throttle: args.brake_throttle,
                circle: args.circle,
                circle_ramp: args.circle_ramp,
                circle_past: args.circle_past,
                trace_speed: args.trace_speed.clone(),
                trace_wheels: args.trace_wheels,
                trace_hubs: args.trace_hubs,
                trace_body: args.trace_body,
                steer_breakdown: args.steer_breakdown.clone(),
                tyre_probe: args.tyre_probe.clone(),
                tyre_probe_every: args.tyre_probe_every,
                tyre_image: args.tyre_image.clone(),
                tyre_image_step: args.tyre_image_step,
                manoeuvre: args.manoeuvre,
                stop_distance: None,
                plan: args.plan,
                zones: args.zones.clone(),
                race: args
                    .race
                    .map(|limits| {
                        Ok::<_, String>(autopilot::race::Race {
                            limits,
                            ground: autopilot::race::Ground::load(data, &args.stage)?,
                        })
                    })
                    .transpose()?,
            },
            out,
        )
    });
    match r {
        Ok(d) => {
            let finish = d.finish.map_or("not reached".into(), |s| format!("step {s}"));
            println!(
                "{}: from step {}, {} steps driven, finish {finish}, ended by {}",
                out.display(),
                d.start,
                d.steps,
                d.end
            );
            if let Some(o) = &d.out {
                println!("rally: {:?}, drivable {}", o.result.end, o.result.drivable);
                if let Err(e) = rally::write(o, args.damage_out.as_deref(), args.result_out.as_deref()) {
                    eprintln!("rbr-standalone: {e}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rbr-standalone: {e}");
            ExitCode::FAILURE
        }
    }
}
