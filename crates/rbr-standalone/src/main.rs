//! The standalone program: the gameplay loop (`rbr_gameplay::game::Game`) drives the Rust physics step
//! (`rbr_physics::step::runner`), with no emulator and no original code, from the memory image `boot/` builds from the
//! game's data, at the start of a stage. `--help` describes the flags ([`args::USAGE`]). It runs one of:
//!
//! - a recorded drive, headless (`--recording`, `headless/`), or its events alone (`--events-out`, `events_out.rs`);
//! - the viewer's stepping process (`--live`, `live/`, `rbr_recording::realtime`);
//! - the autopilot's drive (`--autopilot`, `autopilot/`);
//! - the closeness tests (`--car-tests`, `car_tests`).
//!
//! The viewer plays a live run (its own `--live` takes the rest of the line as the command), from the repository root:
//!
//! `RBR_DATA=<install> target/release/viewer track-54_E --car COROLLA --live target/release/rbr-standalone --live --boot --ngp-physics <physics.rbz> --stage track-54_E`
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
#[cfg(test)]
mod test_boots;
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
            let (car, damage) = physical::fitted(data, race, &chosen, args.physics.engine, live.world_handle())?;
            live.set_physical_car(car, &chosen.spec, race);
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
            let probe = args
                .measure
                .tyre_probe
                .as_deref()
                .map(|p| tyre_probe::TyreProbe::create(p, args.measure.tyre_probe_every));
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

/// `--autopilot OUT --physics physical`: our physical car on the stage booted alone, built as a live drive's
/// ([`physical::fitted`]: the catalogue tyres, the profile's engine) and driven by the autopilot to the stage's end or
/// `--steps` (`autopilot/physical.rs`). `OUT` (and `--trace-speed`, the same text) is the trace, not a playback: no FRM1
/// frames exist for a car outside the image.
fn autopilot_physical(args: &Args, out: &Path, data: &Data, race: &boot::Race, stage: &StageData) -> ExitCode {
    let r = run_guarded("the physical autopilot", || {
        let chosen = physical::race_car(race, args.pack_car.spec.as_deref())?;
        let live = live::Live::boot_physical(data, &args.stage, race, stage, args.marker_settings, false)?;
        let handle = live.world_handle();
        let (car, damage) = physical::fitted(data, race, &chosen, args.physics.engine, handle)?;
        let mut physical = physical::Physical::at_start(car, &chosen.spec, handle, &stage.track)
            .with_damage(damage)
            .with_contacts(physical::scenery(handle), None);
        // The trace's ffb column: the force feedback's torque from the tyres before the curve.
        physical.set_ffb(physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity).sensitivity);
        let drove = autopilot::physical::drive_physical(
            &live,
            physical,
            stage,
            args.steps as u32,
            args.top_speed,
            args.measure.flat_out,
            args.measure.plan,
            None,
        );
        std::fs::write(out, &drove.trace).map_err(|e| format!("{}: {e}", out.display()))?;
        if let Some(path) = &args.measure.trace_speed {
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
        let line = args.race.map(|limits| {
            autopilot::race::Ground::load(data, &args.stage).map(|ground| autopilot::race::Race { limits, ground })
        });
        let measure = autopilot::Measure { race: line.transpose()?, ..args.measure.clone() };
        autopilot::drive(live, &[], neutral, stage, args.steps as u32, args.top_speed, args.aim, &measure, out)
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
