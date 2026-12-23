//! The command line (the crate's documentation describes the flags) and `--help`'s text.

use std::path::PathBuf;

use rbr_formats::{car_pack, rsf, stage_files};
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::race_options::{ChampionshipOptions, DamageLevel, DriverAids, Skill};
use rbr_gameplay::steering::{Rates, Steering, Stick};
use rbr_school::Lesson;
use rbr_session::EndRule;

use crate::profile::Profile;
use crate::{autopilot, live};

/// The command line. `--live` takes no value; the other flags take one.
#[derive(Default)]
pub struct Args {
    pub recording: Option<PathBuf>,
    pub live: bool,
    pub autopilot: Option<PathBuf>,
    /// `--pilot autopilot|RECORDING` (with `--live`): what drives instead of the viewer's payloads
    /// (`autopilot::Pilot`).
    pub pilot: Option<String>,
    /// `--frames-out FILE` (with `--live`): the clock's frames logged (`live::serve_realtime`); `--frames FILE|-`:
    /// frames from a log or stdin instead of the clock, each answered and a log's compared (`live::serve_frames`).
    pub frames_out: Option<PathBuf>,
    pub frames: Option<String>,
    /// `--replay-out FILE` (with `--live`): the clock's frames appended to a replay the viewer started
    /// (`rbr_recording::replay`); `--replay FILE`: a replay's frames instead of the clock, on the clock or back to back
    /// (`--replay-pace clock|free`, `live::serve_replay`), writing no files.
    pub replay_out: Option<PathBuf>,
    pub replay: Option<PathBuf>,
    pub replay_pace: live::Pace,
    /// `--replay-trace FILE` (with `--replay`): the car and tyres after each frame (`replay_trace`).
    pub replay_trace: Option<PathBuf>,
    /// `--replay-tyre STEP:MODEL` (with `--replay`, research): from the run's step STEP the tyre model is MODEL
    /// (`rbr_tyre::model`'s names: `ngp` NGP's sliding model, `brush` a fresh brush) and the frames are no longer
    /// compared, so the drive's own inputs run on into a tyre change from the drive's exact state (`live::serve_replay`).
    pub replay_tyre: Option<(u32, String)>,
    pub top_speed: Option<f32>,
    pub aim: Option<autopilot::Aim>,
    /// `--flat-out` (with `--autopilot`): hold full throttle without braking for pace measurement (the steering
    /// and the gear shifts stay the controller's; `Driver::flat_out`).
    pub flat_out: bool,
    /// `--drive-slip K` (with `--flat-out`): the start holds the most-slipping wheel's drive slip ratio near K (raw
    /// rim speeds, which read about 5 % under the ground speed on a free wheel). With `--clutch-help off` the clutch
    /// does it off the line with the engine at its power peak, then the throttle (`autopilot::start`); with clutch
    /// help on, the throttle alone, and only above the torque peak.
    pub drive_slip: Option<f32>,
    /// `--brake-from M/S` (with `--autopilot`): full foot brake once the speed reaches this, to a standstill
    /// (`Driver::brake_at`, a pace-measurement brake test; combine with `--flat-out`).
    pub brake_from: Option<f32>,
    /// `--brake-pedal P` (with `--brake-from`): the brake test holds this pedal (0-1, over 0) instead of full.
    pub brake_pedal: Option<f32>,
    /// `--brake-slip K` (with `--brake-from`, no `--brake-pedal`): threshold braking, the pedal modulated so the
    /// most-slipping wheel's slip ratio holds near K (0-1, over 0; `autopilot::Brake::Slip`).
    pub brake_slip: Option<f32>,
    /// `--brake-abs K` (with `--brake-from`, no `--brake-pedal` or `--brake-slip`): a per-wheel ABS, the full pedal
    /// with each wheel's pressure modulated so its slip ratio holds near K (0-1, over 0; `autopilot::Brake::Abs`).
    pub brake_abs: Option<f32>,
    /// `--brake-hold S` (with `--brake-from`): the brake stays on S seconds after the stop before the run ends.
    pub brake_hold: Option<f32>,
    /// `--brake-declutch` (with `--brake-from` and `--clutch-help off`): the brake test holds the clutch pedal in and
    /// shifts no gear, so the engine does not drive the braked wheels. NGP's clutch help sets the clutch from the
    /// engine speed in place of the pedal (`rbr_physics::vcu::clutch`), so the pedal needs it off.
    pub brake_declutch: bool,
    /// `--brake-throttle T` (with `--brake-from`, no `--brake-declutch`): the brake test holds this throttle (0-1, over
    /// 0) under its pedal, a left-foot braker's overlap (past the setup's threshold on both pedals the differentials
    /// take their left-foot maps, `rbr_physics::vcu::locks`).
    pub brake_throttle: Option<f32>,
    /// `--circle X,Y,R` (with `--autopilot`): drive the steady-state circle of centre X,Y and radius R (m),
    /// counter-clockwise, the target speed ramping up until the car lets go (`Driver::circle`).
    pub circle: Option<autopilot::Circle>,
    /// `--circle-ramp RATE` (with `--circle`): the circle target's rise in m/s per s (`CIRCLE_RAMP` unless given,
    /// for repeat runs at a gentler or steeper ramp).
    pub circle_ramp: Option<f32>,
    /// `--circle-past T` (with `--circle`, limit tests): past the circle's limit, hold throttle T (0-1) with no brake
    /// or gear change while the pursuit steers on (`autopilot::Driver::with_circle_past`).
    pub circle_past: Option<f32>,
    /// `--plan LAT,BRAKE` (with `--autopilot`, limit runs): the speed plan's dry lateral and braking acceleration in
    /// m/s² in place of the controller's own (`autopilot::Plan`).
    pub plan: Option<autopilot::Plan>,
    /// `--speed-zone FROM,TO,SPEED` (with `--autopilot`, limit tests; may repeat): a driveline window whose speed plan
    /// is SPEED (m/s) in place of its curve limits (`autopilot::SpeedZone`).
    pub zones: Vec<autopilot::SpeedZone>,
    /// `--race LAT,BRAKE,SLIP` (with `--autopilot`, test tooling): race driving on a line across the road's width at the
    /// car's measured lateral and braking acceleration (m/s²) and best braking slip (`autopilot::race`), the top 60 m/s
    /// unless `--top-speed`.
    pub race: Option<autopilot::race::Limits>,
    /// `--trace-speed FILE` (with `--autopilot`): each step's time, speed, pedals, gear, position and wheel speeds.
    pub trace_speed: Option<PathBuf>,
    /// `--trace-wheels` (with `--trace-speed`): each line adds the front wheels' tyre columns, as `--replay-trace`'s
    /// (research tooling, read-only).
    pub trace_wheels: bool,
    /// `--trace-hubs`: the trace adds each wheel's hub point, axle and strut travel in the car's frame.
    pub trace_hubs: bool,
    /// `--trace-body` (with `--trace-speed`): each line adds the body's roll and pitch (rad) and the four struts' travel
    /// (m) (research tooling, read-only).
    pub trace_body: bool,
    /// `--tyre-probe FILE` (with `--autopilot` or `--replay-trace`): read-only dumps of each wheel's tyre frame
    /// (research tooling).
    pub tyre_probe: Option<PathBuf>,
    /// `--tyre-probe-every N` (with `--tyre-probe`): a dump every N steps (`tyre_probe::EVERY` unless given).
    pub tyre_probe_every: Option<u32>,
    /// `--tyre-image FILE` (with `--autopilot`): a memory image of the wheels' tyre footprints at
    /// `--tyre-image-step N` (the final step unless given) for the transient lab (research tooling).
    pub tyre_image: Option<PathBuf>,
    pub tyre_image_step: Option<u32>,
    pub boot: bool,
    /// `--boot-digest FILE`: write the finished boot's typed-state sections (one `section hash` line each,
    /// `rbr_physics::store::digest`) and the typed hash of each of the first 120 steps (`step N hash`),
    /// then stop (for `scripts/same-boot.sh`).
    pub boot_digest: Option<PathBuf>,
    /// The stage's name or path (`stage_files`); for a community stage chosen by folder or id, filled in `main` once
    /// the weather picks its variant.
    pub stage: String,
    /// The community stage of `--stage-dir`, `--rsf-stage` or a `--stage` path in a stage folder.
    pub rsf: Option<rsf::Stage>,
    pub data: PathBuf,
    pub car: Option<u32>,
    pub steps: usize,
    pub marker_settings: MarkerSettings,
    pub weather: Option<u32>,
    pub tyre: Option<u32>,
    pub wear: Option<u32>,
    /// `--wetness dry|damp|wet`: the road's wetness over the weather row's (ours: the game takes the row's).
    pub wetness: Option<u32>,
    /// `--surface gravel|tarmac|snow`: the map's surface (`E14_4a1330`'s) overridden, as a stage that plays under another
    /// map's files (a BTB stage's `track.ini` `physics=`).
    pub surface: Option<&'static str>,
    /// `--btb MAP`: the stage is a BTB stage, a folder stage of its own number that plays the weather rows of retail
    /// map `MAP` (`Season::of_btb`) and starts with the jump start armed whatever its number.
    pub btb: Option<u32>,
    pub season_row: Option<usize>,
    pub rand_seed: Option<u32>,
    pub damage: Option<DamageLevel>,
    /// `--championship`: a championship stage (flow mode 3) on these options.
    pub championship: Option<ChampionshipOptions>,
    /// `--championship-false-starts`: the player's false starts so far in the rally.
    pub false_starts: u8,
    /// `--school N`: rally school lesson N (flow mode 7) on its map, with car 5 unless `--car`, `--rsf-car` or `--car-pack` gives
    /// another (`boot::Race::in_school`).
    pub lesson: Option<Lesson>,
    /// `--laps N|open`: the stage is a circuit session (`notes/session.md`) of N laps, or free practice; the stage's
    /// drive line must be marked closed.
    pub laps: Option<EndRule>,
    /// `--start-time`: the start board's clock (a championship stage's, or a quick race's time of day), s after midnight.
    pub start_time: Option<f32>,
    /// `--rally-next`: what follows the championship stage.
    pub rally_next: Option<live::RallyNext>,
    pub auto_gears: Option<bool>,
    pub aids: DriverAids,
    pub setup: Option<PathBuf>,
    /// NGP's `physics.rbz` (`boot::Race::ngp_physics`).
    pub ngp_physics: Option<PathBuf>,
    /// `--rsf-car`: an RSF car (an id or pack name in `RBR_RSF`) under `--ngp-physics`, instead of a retail `--car`.
    pub rsf_car: Option<String>,
    /// A pack car under `--ngp-physics`, instead of a retail `--car` ([`car_pack::Flags`]). The launcher resolves
    /// every pack car to these; `--rsf-car` stays as the developer entry for an RSF install. A spec car
    /// (`--car-spec FILE --car-model PATH`, its flags' `spec`/`model`/`bank`/`key`) is a car source of its own
    /// here too: the init's files are built from it in memory (`car_spec`), nothing is written.
    pub pack_car: car_pack::Flags,
    /// `--ffb-sensitivity G,T,S`: NGP's force-feedback sensitivity percentages (`boot::Race::ffb_sensitivity`).
    pub ffb_sensitivity: Option<[i32; 3]>,
    /// `--ffb-tyres MM` (with `--live`, a trial): the wheel's force from the front tyres in place of NGP's steering
    /// torque (`tyre_ffb.rs`), each front wheel's mechanical trail its own from NGP's steering geometry at each step
    /// (`tyre_ffb::Levers`); `MM` mm is read and ignored by our physical car (its force is about its own steering lines); held in m.
    pub ffb_tyres: Option<f32>,
    /// `--ffb-surface W` (with `--ffb-tyres`, a trial): the road's texture from NGP's torque plus a synthetic
    /// profile below the mesh's resolution (ISO 8608 roughness by surface) added to the force from the tyres at
    /// weight `W`, 0 to 3 (`surface_ffb.rs`).
    pub ffb_surface: Option<f32>,
    /// `--stick-steering` (v3, v2 or legacy) and `--key-steering RISE,FALL` (with
    /// `--live`): ours for a gamepad stick and the keys beside the filter's grid (`rbr_gameplay::steering`); a replay's
    /// header keeps them.
    pub steering: Steering,
    /// `--head-gasket-durability N`: NGP's `headGasketDurability` (`boot::Race::head_gasket_durability`).
    pub head_gasket_durability: Option<i32>,
    /// `--manoeuvre KIND,KMH,AMP[,EXTRA]` (with `--autopilot --boot` on a pad stage): a handling manoeuvre, open loop
    /// or `catch` with its driver (`autopilot::Manoeuvre`).
    pub manoeuvre: Option<autopilot::Manoeuvre>,
    /// `--car-tests` (with `--boot` on a pad stage, `pad-tarmac` by default): the closeness tests
    /// (`car_tests`): every installed NGP car through `NgpCar` and the physical car built from its
    /// spec, on the same pad manoeuvres, with the report under `--out`.
    pub car_tests: bool,
    /// `--out DIR`: the car-tests report's folder (default `/tmp/rerbr-car-tests`).
    pub car_tests_out: Option<PathBuf>,
    /// `--ct-cars NAME,...`: only packs whose folder name contains one of these.
    pub ct_cars: Option<String>,
    /// `--ct-spec FILE`: the physical car is built from this spec file (our own car) instead of each pack's own
    /// spec; NGP still runs the selected packs (use with `--ct-cars`).
    pub ct_spec: Option<PathBuf>,
    /// `--ct-tests NAME,...`: only these tests (`rest,accel,top,brake,coast,circle,roll,step,lift,brake-turn`,
    /// plus `stage`: closed-loop autopilot stage runs, RSF 504, 345 and 615 first 5 km, on [`STAGE_CARS`] unless
    /// `--ct-cars` names others — in `--car-tests` only when named, never in the default all-tests run).
    pub ct_tests: Option<String>,
    /// `--ct-world stage|flat`: the physical car's world (the stage through `StageWorld`, or the
    /// pad's flat plane with its own surface; default by the measured `StageWorld` cost).
    pub ct_world: Option<String>,
    /// `--ct-noise N`: perturbed NGP runs per test for the noise floor (default 8; 0 none).
    pub ct_noise: Option<u32>,
    /// `--ct-pairing paired|experimental|all|both|plain|brush`: which comparisons to run (default `paired`: experimental and bare NGP with the same physical car. `experimental`: NGP on the
    /// experimental profile against our car on its engine and brush; `both` is plain+brush, `all` all three; `plain` our car on
    /// our brush against bare NGP, `brush` the attribution pairing, our car on the calibrated brush
    /// against NGP on the same brush through the `ngp-brush` profile).
    pub ct_pairing: Option<String>,
    /// `--ct-tyre catalogue|brush-default|brush-ngp`: our car's tyre in the plain pairing (default
    /// `brush-ngp`, as `pace.rs` chooses; the brush pairing's ours is always `brush-ngp`, the same
    /// brush the profile fits).
    pub ct_tyre: Option<String>,
    /// `--ct-engine curve|realistic`: our car's engine model (default `realistic` in paired and experimental).
    pub ct_engine: Option<String>,
    /// `--ct-step SECONDS`: the physical car's step in the pad tests (default its own 0.007 s; the live
    /// game's is 1/720 s).
    pub ct_step: Option<f32>,
    /// The rally flow's files (`rally.rs`): the damage carried in and out, and the stage's result.
    pub damage_in: Option<PathBuf>,
    pub damage_out: Option<PathBuf>,
    pub result_out: Option<PathBuf>,
    /// The save files' directory and the profile in it (`saves.rs`): the stage record and the personal best.
    pub saves: Option<PathBuf>,
    pub profile: Option<String>,
    /// `--events-out`: the recording's particle and lamp records through the live boot (`events_out.rs`).
    pub events_out: Option<PathBuf>,
    /// `--recorded-payload` and `--trace-out` (headless runs, `headless/trace.rs`).
    pub recorded_payload: bool,
    pub extra_payloads: Option<PathBuf>,
    /// `--wall-clock FILE` (with `--recorded-payload`): the recording's wall clock per step for NGP's starter.
    pub wall_clock: Option<PathBuf>,
    pub trace_out: Option<PathBuf>,
    /// `--trace-ext-out FILE` (headless): write only the `.ext` sidecar, skipping the large FRM1 trace.
    pub trace_ext_out: Option<PathBuf>,
    /// `--stop-on-diff` (headless): stop at the first step whose unmasked car/wheel words differ from the recording.
    pub stop_on_diff: bool,
    /// `--telemetry-out FILE` (with `--recording`, research tooling): our UDP telemetry packet after each driving
    /// step, as `harness/telemetry_udp.py` captures the original's (`live/telemetry.rs`).
    pub telemetry_out: Option<PathBuf>,
    /// `--steer-breakdown FILE` (with `--recording` or `--autopilot`, research tooling): what NGP's steering torque is
    /// made of, a CSV row per step (`headless/steer.rs`; the autopilot's rows have no controls).
    pub steer_breakdown: Option<PathBuf>,
    /// `--ffb-settings ENABLED,STRENGTH,INVERSE,DEAD_ZONE,THRESHOLD` (with `--trace-out`): the player's settings the
    /// trace's magnitude takes (`rbr_gameplay::ffb::Settings`; default on, 1, normal, no dead zone).
    pub ffb_settings: rbr_gameplay::ffb::Settings,
    /// `--physics ngp|experimental|experimental-engine|ngp-brush|ngp-path|experimental-path-full|ngp-path-full`: the physics profile (`profile`); `ngp`, the
    /// default, steps NGP 7's as it is, `experimental` ReRBR experimental physics (built on NGP 7: its engine, its
    /// brush tyre and the hub's own force path), `experimental-engine` it without the tyre, `ngp-brush` NGP 7's with
    /// the brush tyre alone, `ngp-path` with the force path alone, the `-full` two with the full path
    /// (`experimental-brush` and `experimental-path`, parts before they joined it, are `experimental`).
    pub physics: Profile,
    /// `--car-group NAME` and `--car-year N`: the car's group and year for the engine model (`rbr_engine::Car`), over
    /// the RSF install's.
    pub car_group: Option<String>,
    pub car_year: Option<u32>,
    /// `--telemetry-udp ADDR:PORT` (with `--live`): NGP's UDP telemetry packet to this address (`live::Telemetry`); the physical car fills it from its own state (`live/physical_telemetry.rs`).
    pub telemetry_udp: Option<std::net::SocketAddr>,
    /// `--engine-cache DIR`: where the realistic engine keeps its calibrations between runs (`rbr_engine::set_calibration_cache`).
    pub engine_cache: Option<PathBuf>,
}

impl Args {
    /// Whether the run writes its records (`--saves`: the stage record, the personal best, a lesson's verdict): not a
    /// replay (`--replay`), whose finish is only compared. ReRBR experimental physics writes its own, apart from NGP's
    /// (`saves.rs`).
    pub fn keeps_records(&self) -> bool {
        self.replay.is_none()
    }
}

/// `value` for `flag` as a number: the flag names a bad value.
fn parsed<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, String> {
    value.parse().map_err(|_| format!("{flag} {value}"))
}

/// A pedal or slip ratio: over 0, at most 1.
fn fraction(flag: &str, value: &str) -> Result<f32, String> {
    let x: f32 = parsed(flag, value)?;
    if x > 0.0 && x <= 1.0 {
        Ok(x)
    } else {
        Err(format!("{flag} {value}: over 0, at most 1"))
    }
}

/// An aid's `on` or `off`.
fn on_off(flag: &str, value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{flag} {value}: on or off")),
    }
}

/// `--help`'s text.
pub const USAGE: &str = "usage: rbr-standalone --recording X --stage NAME --boot [--boot-digest FILE (the finished boot's typed sections and the first 120 steps' typed hashes, for scripts/same-boot.sh)] [--steps N] [--data DIR] [--events-out FILE] [--recorded-payload [--extra-payloads FILE] [--wall-clock FILE]] [--trace-out FILE [--ffb-settings E,S,I,DZ,T]] [--telemetry-out FILE (our UDP telemetry packet after each driving step, for harness/telemetry_udp.py)] [--steer-breakdown FILE (what the steering torque is made of, a CSV row per step)] [WEATHER]
       rbr-standalone --live --stage NAME --boot [WEATHER] [--car N] [--data DIR] [--callout-distance F] [--marker-threshold F]
       WEATHER: [--weather 0|1|2] [--tyre N] [--wear new|normal|worn] [--wetness dry|damp|wet] [--surface gravel|tarmac|snow] [--btb MAP] [--season-row N] [--rand-seed N] [--setup FILE (an NGP setup .lsp, or a car spec setup .json)]
       NGP (required with --boot unless --physics physical): --ngp-physics FILE [--rsf-car ID|PACK | --car-pack DIR|--car-spec FILE.json --car-model PATH [--car-bank PATH] [--car-key KEY]] [--ffb-sensitivity G,T,S] [--head-gasket-durability N]
       --physics ngp|experimental|experimental-engine|ngp-brush|ngp-path|experimental-path-full|ngp-path-full|physical: NGP 7's physics (the default), ReRBR experimental physics built on NGP 7 (its engine model in place of NGP's torque formula, its aero and its four-wheel-drive drivetrain loss, its brush tyre in place of NGP's sliding model, and the strut's force along the hub's own path), it without the tyre, NGP 7's with the brush tyre alone or the force path alone (ngp-path), either with the full path (-full), or `physical` (dev: our physical car built from the chosen pack car's spec core, on the booted stage's world: headless --autopilot, where OUT is the trace text, not a playback, or --live on any stage with the force from its tyres about their steering lines, --ffb-tyres MM only switching the texture's option on (MM is read and ignored)), on live, replayed, autopilot and headless runs (no effect without NGP) [--car-group NAME] [--car-year N] (the car's, over the RSF install's) [--engine-cache DIR (the realistic engine's calibrations kept there, one file of about 3 KB per car and setup, so a car's later starts skip its up to 2 s calibration; none by default)] [--tyre-tuning KEY=VALUE,... (experimental: slide-grip 0.70-0.95, tarmac, gravel, snow, ice 0.70-1.30, stiffness 0.70-1.30, response 0.5-2.0)] [--aero ngp|wings|downforce|yaw or sums joined by + (with an experimental profile, whose own is wings+downforce; ngp: the car file's downforce and drag; wings: the drag of the downforce devices on top of the file's; downforce: half the file's downforce; yaw: the front downforce and the drag with the car's sideslip)]; experimental and physical keep their own records per version, apart from NGP's (--saves; a replay only compares)
       OPTIONS (with --boot): [--damage off|safe|reduced|realistic] [--auto-gears on|off] [--gear-guard on|off] [--neutral-lock on|off] [--clutch-help on|off] [--championship rookie|professional|champion [--championship-damage off|safe|reduced|realistic] [--championship-false-starts N]]
       a circuit session (with --boot, a stage whose drive line is closed): --laps N|open
       a rally school lesson (with --boot): --school 0-16 (its map's stage unless --stage names it; the lesson's tyre; car 5 with the lesson's setup, or --car/--rsf-car/--car-pack with its own)
       rbr-standalone --autopilot OUT --boot [--car N] [WEATHER] --stage NAME [--steps N] [--top-speed M/S] [--aim X,Y[,COAST]] [--flat-out [--drive-slip K (the start holds wheel slip K; with --clutch-help off by the clutch off the line)]] [--brake-from M/S [--brake-pedal P | --brake-slip K | --brake-abs K] [--brake-hold S] [--brake-declutch (with --clutch-help off)] [--brake-throttle T]] [--circle X,Y,R [--circle-ramp RATE] [--circle-past T]] [--plan LAT,BRAKE (the speed plan's m/s²)] [--speed-zone FROM,TO,SPEED (m of driveline held at SPEED m/s whatever its curves; may repeat)] [--race LAT,BRAKE,SLIP (race driving at the car's m/s² and braking slip)] [--manoeuvre KIND,KMH,AMP[,EXTRA] (on a pad stage, a handling manoeuvre: open loop, or catch, a slide a driver with reaction time EXTRA s recovers)] [--trace-speed FILE [--trace-wheels]] [--steer-breakdown FILE] [--tyre-probe FILE [--tyre-probe-every N]] [--tyre-image FILE [--tyre-image-step N]] [--data DIR]
       --stage pad-tarmac|pad-gravel|pad-snow|pad-ID (a generated flat pad of one material) behaves as --stage <prepared> --btb 41 --surface <the pad's>; an explicit --surface still wins
       --stage NAME can be --stage-dir FOLDER or --rsf-stage ID [--rsf-root DIR] (a RallySimFans stage)
       with --live: [--frames-out FILE | --frames FILE|- | --replay-out FILE | --replay FILE [--replay-pace clock|free] [--replay-trace FILE] [--replay-tyre STEP:MODEL]] [--pilot autopilot|RECORDING] [--saves DIR] [--profile NAME] [--start-time H:MM] [--telemetry-udp ADDR:PORT (NGP's UDP telemetry packet, from our own car's state with --physics physical; none during --replay)] [--ffb-tyres MM (a trial: the wheel's force from the front tyres' aligning moment and lateral force with each front wheel's mechanical trail from NGP's steering geometry at each step, as AC EVO's; MM mm, 0 to 100, is ignored by the physical car, whose tyres' force is about its own steering lines; tyre_ffb.rs)] [--ffb-surface W (with --ffb-tyres, a trial: the road's texture, the front wheels' braking, drive and vertical forces about the steering axis (NGP's, or our physical car's) plus a synthetic sub-mesh profile, at 5-30 Hz, at weight W, 0 to 3; surface_ffb.rs)] [--stick-steering v3,RISE,FALL,CURVE,FADE,FADE_SPEED_MPS,SLIP_ANGLE (also v2 or legacy: RISE,FALL,CURVE[,FADE,FADE_SPEED_MPS,SLIP_ANGLE])] [--key-steering RISE,FALL (ours for a gamepad stick and the keys; rbr_gameplay::steering)]
       a championship stage (with --boot): [--rally-next stage|service|end] [--damage-in FILE] [--damage-out FILE] [--result-out FILE]
       --car-tests (with --boot on a pad stage, pad-tarmac by default): the closeness tests over every installed NGP car (RBR_CAR_PACKS, else RBR_RSF/rsfdata/cars), NGP through the contract and the physical car from its spec, writing car-tests.csv, brake-lock.csv, brake-turn.csv for pedal trials and a markdown summary to --out DIR (default /tmp/rerbr-car-tests) [--ct-cars NAME,...] [--ct-spec FILE (our car's spec file in place of each pack's own)] [--ct-tests rest,accel,top,brake,coast,circle,roll,step,lift,brake-turn,stage (stage: RSF 504/345/615 first 5 km under the autopilot, --top-speed M/S limits both drivers, the slice-4 cars unless --ct-cars)] [--ct-world stage|flat] [--ct-noise N (perturbed NGP runs per test, default 8)] [--ct-pairing paired|experimental|all|both|plain|brush (default paired = experimental and bare NGP with one physical build, plain = bare NGP, brush the attribution pairing on the same brush, both = plain+brush)] [--ct-tyre catalogue|brush-default|brush-ngp (our tyre in the plain and experimental pairings, default brush-ngp)] [--ct-engine curve|realistic (our car's engine, default realistic for paired and experimental, else curve)] [--ct-step SECONDS (our car's step in the pad tests, default 0.007)]
       -V, --version prints the version
       -h, --help prints this text";

pub fn args() -> Result<Args, String> {
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    parse(std::env::args().skip(1), env("RBR_DATA"), env("RBR_RSF"))
}

/// `args()` of `argv`: the command line as `Args`, with the environment's `RBR_DATA` and `RBR_RSF`.
pub(crate) fn parse(
    mut it: impl Iterator<Item = String>,
    mut data: Option<PathBuf>,
    mut rsf_root: Option<PathBuf>,
) -> Result<Args, String> {
    // The command line so far; the stage, the data and the championship options are computed below.
    let mut args = Args { steps: 30, ..Args::default() };
    let mut stage: Option<String> = None;
    let (mut stage_dir, mut rsf_stage): (Option<PathBuf>, Option<u32>) = (None, None);
    let (mut skill, mut championship_damage): (Option<Skill>, Option<DamageLevel>) = (None, None);
    let mut false_starts: Option<u8> = None;
    let mut ffb_settings: Option<rbr_gameplay::ffb::Settings> = None;
    let mut tyre_tuning = rbr_tyre::Tuning::MODEL;
    let mut aero = None;
    while let Some(flag) = it.next() {
        if flag == "--help" || flag == "-h" {
            println!("{USAGE}");
            std::process::exit(0);
        }
        if flag == "--version" || flag == "-V" {
            println!("rbr-standalone {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        if flag == "--live"
            || flag == "--boot"
            || flag == "--car-tests"
            || flag == "--flat-out"
            || flag == "--trace-wheels"
            || flag == "--trace-hubs"
            || flag == "--trace-body"
        {
            args.live |= flag == "--live";
            args.boot |= flag == "--boot";
            args.car_tests |= flag == "--car-tests";
            args.flat_out |= flag == "--flat-out";
            args.trace_wheels |= flag == "--trace-wheels";
            args.trace_hubs |= flag == "--trace-hubs";
            args.trace_body |= flag == "--trace-body";
            continue;
        }
        if flag == "--brake-declutch" {
            args.brake_declutch = true;
            continue;
        }
        if flag == "--recorded-payload" {
            args.recorded_payload = true;
            continue;
        }
        if flag == "--stop-on-diff" {
            args.stop_on_diff = true;
            continue;
        }
        let value = it.next().ok_or(format!("{flag}: no value"))?;
        if args.pack_car.take(&flag, &value) {
            continue;
        }
        match flag.as_str() {
            "--recording" => args.recording = Some(PathBuf::from(value)),
            "--autopilot" => args.autopilot = Some(PathBuf::from(value)),
            "--pilot" => args.pilot = Some(value),
            "--frames-out" => args.frames_out = Some(PathBuf::from(value)),
            "--frames" => args.frames = Some(value),
            "--replay-out" => args.replay_out = Some(PathBuf::from(value)),
            "--replay" => args.replay = Some(PathBuf::from(value)),
            "--replay-trace" => args.replay_trace = Some(PathBuf::from(value)),
            "--replay-tyre" => {
                let (step, model) = value.split_once(':').ok_or("--replay-tyre takes STEP:MODEL")?;
                args.replay_tyre = Some((parsed("--replay-tyre", step)?, model.to_owned()));
            }
            "--replay-pace" => {
                args.replay_pace = match value.as_str() {
                    "clock" => live::Pace::Clock,
                    "free" => live::Pace::Free,
                    _ => return Err(format!("--replay-pace {value}: clock or free")),
                }
            }
            "--top-speed" => args.top_speed = Some(parsed("--top-speed", &value)?),
            "--brake-from" => args.brake_from = Some(parsed("--brake-from", &value)?),
            "--brake-pedal" => args.brake_pedal = Some(fraction("--brake-pedal", &value)?),
            "--brake-slip" => args.brake_slip = Some(fraction("--brake-slip", &value)?),
            "--brake-throttle" => args.brake_throttle = Some(fraction("--brake-throttle", &value)?),
            "--drive-slip" => {
                args.drive_slip = Some(parsed("--drive-slip", &value).and_then(|k: f32| {
                    (0.01..=1.0).contains(&k).then_some(k).ok_or(format!("--drive-slip {value}: K in 0.01-1.0"))
                })?)
            }
            "--brake-abs" => args.brake_abs = Some(fraction("--brake-abs", &value)?),
            "--brake-hold" => {
                args.brake_hold = Some(parsed("--brake-hold", &value).and_then(|s: f32| {
                    (s.is_finite() && s >= 0.0).then_some(s).ok_or(format!("--brake-hold {value}: seconds, 0 or more"))
                })?)
            }
            "--circle" => args.circle = Some(value.parse()?),
            "--circle-ramp" => args.circle_ramp = Some(parsed("--circle-ramp", &value)?),
            "--circle-past" => {
                args.circle_past = Some(parsed("--circle-past", &value).and_then(|t: f32| {
                    (0.0..=1.0).contains(&t).then_some(t).ok_or(format!("--circle-past {value}: a throttle, 0-1"))
                })?)
            }
            "--plan" => args.plan = Some(value.parse()?),
            "--speed-zone" => args.zones.push(value.parse()?),
            "--race" => args.race = Some(value.parse()?),
            "--trace-speed" => args.trace_speed = Some(PathBuf::from(value)),
            "--tyre-probe" => args.tyre_probe = Some(PathBuf::from(value)),
            "--tyre-probe-every" => args.tyre_probe_every = Some(parsed("--tyre-probe-every", &value)?),
            "--tyre-image" => args.tyre_image = Some(PathBuf::from(value)),
            "--tyre-image-step" => args.tyre_image_step = Some(parsed("--tyre-image-step", &value)?),
            "--aim" => args.aim = Some(value.parse()?),
            "--stage" => stage = Some(value),
            "--stage-dir" => stage_dir = Some(PathBuf::from(value)),
            "--rsf-stage" => rsf_stage = Some(parsed("--rsf-stage", &value)?),
            "--rsf-root" => rsf_root = Some(PathBuf::from(value)),
            "--data" => data = Some(PathBuf::from(value)),
            "--car" => args.car = Some(parsed("--car", &value)?),
            "--steps" => args.steps = parsed("--steps", &value)?,
            "--weather" => args.weather = Some(parsed("--weather", &value)?),
            "--tyre" => args.tyre = Some(parsed("--tyre", &value)?),
            "--wear" => {
                args.wear = Some(
                    ["new", "normal", "worn"]
                        .iter()
                        .position(|w| *w == value)
                        .ok_or(format!("--wear {value}: new, normal or worn"))? as u32,
                )
            }
            "--wetness" => {
                args.wetness = Some(
                    ["dry", "damp", "wet"]
                        .iter()
                        .position(|w| *w == value)
                        .ok_or(format!("--wetness {value}: dry, damp or wet"))? as u32,
                )
            }
            "--surface" => {
                args.surface = Some(
                    ["gravel", "tarmac", "snow"]
                        .into_iter()
                        .find(|s| *s == value)
                        .ok_or(format!("--surface {value}: gravel, tarmac or snow"))?,
                )
            }
            "--btb" => args.btb = Some(parsed(&flag, &value)?),
            "--setup" => args.setup = Some(PathBuf::from(value)),
            "--ngp-physics" => args.ngp_physics = Some(PathBuf::from(value)),
            "--rsf-car" => args.rsf_car = Some(value),
            "--car-group" => args.car_group = Some(value),
            "--car-year" => args.car_year = Some(parsed("--car-year", &value)?),
            "--engine-cache" => args.engine_cache = Some(PathBuf::from(value)),
            "--physics" => {
                let names = Profile::ALL.map(|p| p.name).join(", ");
                args.physics = Profile::named(&value).ok_or(format!("--physics {value}: one of {names}"))?
            }
            "--ffb-tyres" => {
                let mm = value.parse::<f32>().ok().filter(|mm| (0.0..=100.0).contains(mm));
                args.ffb_tyres = Some(mm.ok_or(format!("--ffb-tyres {value}: a trail in mm, 0 to 100"))? / 1000.0)
            }
            "--ffb-surface" => {
                let w = value.parse::<f32>().ok().filter(|w| (0.0..=3.0).contains(w));
                args.ffb_surface = Some(w.ok_or(format!("--ffb-surface {value}: a weight, 0 to 3"))?)
            }
            "--ffb-sensitivity" => {
                args.ffb_sensitivity =
                    Some(percentages(&value).ok_or(format!("--ffb-sensitivity {value}: three percentages, G,T,S"))?)
            }
            "--stick-steering" => {
                let stick = Stick::parse(&value);
                args.steering.stick = Some(stick.ok_or(format!(
                    "--stick-steering {value}: expected v3,RISE,FALL,CURVE,FADE,FADE_SPEED_MPS,SLIP_ANGLE"
                ))?)
            }
            "--key-steering" => {
                args.steering.keys = Some(Rates::parse(&value).ok_or(format!("--key-steering {value}: RISE,FALL"))?)
            }
            "--head-gasket-durability" => {
                args.head_gasket_durability =
                    Some(value.parse().map_err(|_| format!("--head-gasket-durability {value}: an integer"))?)
            }
            "--manoeuvre" => args.manoeuvre = Some(value.parse()?),
            "--out" | "--car-tests-out" => args.car_tests_out = Some(PathBuf::from(value)),
            "--ct-cars" => args.ct_cars = Some(value),
            "--ct-tests" => args.ct_tests = Some(value),
            "--ct-spec" => args.ct_spec = Some(PathBuf::from(value)),
            "--ct-world" => {
                if value != "stage" && value != "flat" {
                    return Err(format!("--ct-world {value}: stage or flat"));
                }
                args.ct_world = Some(value);
            }
            "--ct-noise" => args.ct_noise = Some(parsed("--ct-noise", &value)?),
            "--ct-pairing" => {
                if !["paired", "experimental", "all", "both", "plain", "brush"].contains(&value.as_str()) {
                    return Err(format!("--ct-pairing {value}: paired, experimental, all, both, plain or brush"));
                }
                args.ct_pairing = Some(value);
            }
            "--ct-tyre" => {
                if !["catalogue", "brush-default", "brush-ngp"].contains(&value.as_str()) {
                    return Err(format!("--ct-tyre {value}: catalogue, brush-default or brush-ngp"));
                }
                args.ct_tyre = Some(value);
            }
            "--ct-engine" => {
                if !["curve", "realistic"].contains(&value.as_str()) {
                    return Err(format!("--ct-engine {value}: curve or realistic"));
                }
                args.ct_engine = Some(value);
            }
            "--ct-step" => {
                let dt: f32 = parsed("--ct-step", &value)?;
                if !(dt > 0.0 && dt <= 0.01) {
                    return Err(format!("--ct-step {value}: a step over 0 and at most 0.01 s"));
                }
                args.ct_step = Some(dt);
            }
            "--damage-in" => args.damage_in = Some(PathBuf::from(value)),
            "--damage-out" => args.damage_out = Some(PathBuf::from(value)),
            "--result-out" => args.result_out = Some(PathBuf::from(value)),
            "--saves" => args.saves = Some(PathBuf::from(value)),
            "--profile" => args.profile = Some(value.to_owned()),
            "--events-out" => args.events_out = Some(PathBuf::from(value)),
            "--boot-digest" => args.boot_digest = Some(PathBuf::from(value)),
            "--trace-out" => args.trace_out = Some(PathBuf::from(value)),
            "--trace-ext-out" => args.trace_ext_out = Some(PathBuf::from(value)),
            "--telemetry-out" => args.telemetry_out = Some(PathBuf::from(value)),
            "--steer-breakdown" => args.steer_breakdown = Some(PathBuf::from(value)),
            "--aero" => {
                aero =
                    Some(*rbr_physics::step::car_body::AERO_NAMES.iter().find(|n| **n == value).ok_or(format!(
                        "--aero {value}: one of {}",
                        rbr_physics::step::car_body::AERO_NAMES.join(", ")
                    ))?)
            }
            "--tyre-tuning" => {
                tyre_tuning = rbr_tyre::Tuning::parse(&value).map_err(|e| format!("--tyre-tuning: {e}"))?
            }
            "--ffb-settings" => {
                ffb_settings = Some(ffb_settings_of(&value).ok_or(format!(
                    "--ffb-settings {value}: ENABLED,STRENGTH,INVERSE,DEAD_ZONE,THRESHOLD (0 or 1, then numbers)"
                ))?)
            }
            "--extra-payloads" => args.extra_payloads = Some(PathBuf::from(value)),
            "--wall-clock" => args.wall_clock = Some(PathBuf::from(value)),
            "--season-row" => args.season_row = Some(parsed("--season-row", &value)?),
            "--rand-seed" => args.rand_seed = Some(parsed("--rand-seed", &value)?),
            "--damage" => {
                args.damage = Some(
                    DamageLevel::from_name(&value)
                        .ok_or(format!("--damage {value}: off, safe, reduced or realistic"))?,
                )
            }
            "--championship" => {
                skill = Some(
                    Skill::from_name(&value)
                        .ok_or(format!("--championship {value}: rookie, professional or champion"))?,
                )
            }
            "--championship-damage" => {
                championship_damage = Some(
                    DamageLevel::from_name(&value)
                        .ok_or(format!("--championship-damage {value}: off, safe, reduced or realistic"))?,
                )
            }
            "--championship-false-starts" => {
                false_starts =
                    Some(value.parse::<u8>().map_err(|e| format!("--championship-false-starts {value}: {e}"))?)
            }
            "--school" => {
                args.lesson = Some(
                    value.parse().ok().and_then(Lesson::new).ok_or(format!("--school {value}: a lesson, 0 to 16"))?,
                )
            }
            "--laps" => {
                args.laps = Some(match value.as_str() {
                    "open" => EndRule::Open,
                    n => EndRule::Laps(
                        n.parse().ok().filter(|&n| n > 0).ok_or(format!("--laps {n}: N laps (1 or more) or open"))?,
                    ),
                })
            }
            "--start-time" => args.start_time = Some(clock_time(&value).ok_or(format!("--start-time {value}: H:MM"))?),
            "--telemetry-udp" => {
                use std::net::ToSocketAddrs;
                let to = value.to_socket_addrs().ok().and_then(|mut a| a.next());
                args.telemetry_udp = Some(to.ok_or(format!("--telemetry-udp {value}: ADDR:PORT"))?)
            }
            "--rally-next" => {
                args.rally_next =
                    Some(live::RallyNext::parse(&value).ok_or(format!("--rally-next {value}: stage, service or end"))?)
            }
            "--auto-gears" => args.auto_gears = Some(on_off(&flag, &value)?),
            "--gear-guard" => args.aids.gear_guard = on_off(&flag, &value)?,
            "--neutral-lock" => args.aids.neutral_lock = on_off(&flag, &value)?,
            "--clutch-help" => args.aids.clutch_help = on_off(&flag, &value)?,
            "--callout-distance" => args.marker_settings.callout_distance = parsed("--callout-distance", &value)?,
            "--marker-threshold" => args.marker_settings.marker_threshold = parsed("--marker-threshold", &value)?,
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    if !args.boot {
        return Err("--boot is required: ReRBR runs from the boot only".into());
    }
    match (args.live, args.recording.is_some()) {
        (true, true) => return Err("--live takes no --recording".into()),
        (false, false) if args.autopilot.is_none() && !args.car_tests && args.boot_digest.is_none() => {
            return Err("--recording is required".into())
        }
        _ => {}
    }
    if args.car_tests && (args.live || args.autopilot.is_some() || args.recording.is_some()) {
        return Err("--car-tests takes no --live, --autopilot or --recording".into());
    }
    if args.boot_digest.is_some()
        && (args.live || args.autopilot.is_some() || args.recording.is_some() || args.car_tests)
    {
        return Err("--boot-digest takes no --live, --autopilot, --recording or --car-tests".into());
    }
    if !args.car_tests
        && (args.car_tests_out.is_some() || args.ct_cars.is_some() || args.ct_tests.is_some() || args.ct_step.is_some())
    {
        return Err("--out and --ct-* need --car-tests".into());
    }
    if args.rsf_car.is_some() && args.car.is_some() {
        return Err("--rsf-car replaces --car".into());
    }
    if args.pack_car.pack.is_some() && args.car.is_some() {
        return Err("--car-pack replaces --car".into());
    }
    if args.pack_car.spec.is_some() && args.car.is_some() {
        return Err("--car-spec replaces --car".into());
    }
    // A spec is a car source of its own: `--car-spec` takes `--car-model` (its model), never `--rsf-car` or
    // `--car-pack` (`car_pack::Flags::check` carries these errors, the pack car's with them).
    args.pack_car.check(args.rsf_car.is_some())?;
    if args.autopilot.is_some() && args.live {
        return Err("--autopilot takes no --live".into());
    }
    if args.ngp_physics.is_none() && !args.physics.is_physical() {
        return Err("--boot needs --ngp-physics FILE (NGP's physics.rbz) unless --physics physical".into());
    }
    if (args.damage_out.is_some() || args.result_out.is_some()) && args.autopilot.is_none() && !args.live {
        return Err("--damage-out and --result-out need --autopilot or --live".into());
    }
    if (championship_damage.is_some() || false_starts.is_some() || args.rally_next.is_some()) && skill.is_none() {
        return Err("--championship-damage, --championship-false-starts and --rally-next need --championship".into());
    }
    if args.laps.is_some() && (args.lesson.is_some() || skill.is_some()) {
        return Err("--laps takes no --school or --championship (a circuit session is a mode of its own)".into());
    }
    if let Some(lesson) = args.lesson {
        for (flag, present) in [
            ("--championship", skill.is_some()),
            ("--setup", args.setup.is_some()),
            ("--tyre", args.tyre.is_some()),
            ("--surface", args.surface.is_some()),
            ("--stage-dir", stage_dir.is_some()),
            ("--rsf-stage", rsf_stage.is_some()),
        ] {
            if present {
                return Err(format!("--school takes no {flag} (the lesson sets it)"));
            }
        }
        // The lesson's own car unless another is given (ours: the original drives car 5 only).
        if args.rsf_car.is_none() && args.pack_car.pack.is_none() && args.pack_car.spec.is_none() {
            args.car = Some(args.car.unwrap_or(rbr_school::lesson::CAR));
        }
        let map = lesson.map();
        match &stage {
            Some(name) if stage_files::parts(name).is_none_or(|(number, _)| number != map) => {
                return Err(format!("--school {}: lesson's stage is map {map}, not {name}", lesson.index()));
            }
            Some(_) => {}
            None => stage = Some(format!("track-{map}_M")),
        }
    }
    let championship = skill.map(|skill| ChampionshipOptions {
        skill,
        damage: championship_damage.unwrap_or(ChampionshipOptions::default().damage),
    });
    if args.events_out.is_some() && (args.live || args.recording.is_none() || args.autopilot.is_some()) {
        return Err("--events-out needs --recording, and no --live or --autopilot".into());
    }
    if (args.recorded_payload || args.trace_out.is_some() || args.trace_ext_out.is_some() || args.stop_on_diff)
        && (args.live || args.recording.is_none() || args.autopilot.is_some())
    {
        return Err("--recorded-payload and --trace-out need --recording, and no --live or --autopilot".into());
    }
    if args.trace_out.is_some() && args.trace_ext_out.is_some() {
        return Err("--trace-out and --trace-ext-out cannot both be given".into());
    }
    if args.telemetry_out.is_some() && (args.live || args.recording.is_none() || args.autopilot.is_some()) {
        return Err("--telemetry-out needs --recording, and no --live or --autopilot".into());
    }
    if args.steer_breakdown.is_some() && (args.live || (args.recording.is_none() && args.autopilot.is_none())) {
        return Err("--steer-breakdown needs --recording or --autopilot, and no --live".into());
    }
    if ffb_settings.is_some() && args.trace_out.is_none() && args.trace_ext_out.is_none() {
        return Err("--ffb-settings needs --trace-out".into());
    }
    if (args.extra_payloads.is_some() || args.wall_clock.is_some()) && !args.recorded_payload {
        return Err("--extra-payloads and --wall-clock need --recorded-payload".into());
    }
    if !tyre_tuning.is_default() && args.physics.tyre != "brush" {
        return Err("--tyre-tuning needs --physics experimental (it tunes the brush tyre)".into());
    }
    args.physics.tyre_tuning = tyre_tuning;
    if let Some(aero) = aero {
        if aero != "ngp" && args.physics.is_ngp() {
            return Err("--aero needs --physics experimental (NGP 7's physics stays NGP's)".into());
        }
        args.physics.aero = aero;
    }
    if args.physics.is_physical() {
        // Our physical car (slices 4 and 5): headless autopilot stage runs, and the live drive
        // (`notes/physical-live-plan.md`). Its times, records, ghosts and replays are kept under its own physics id
        // (`physical@version`). What needs NGP's car or a part ours lacks is refused: harness recordings, school and laps
        // off the live drive, a championship the same, the measurement modes (they drive NGP's car), tyre tuning and the trial
        // force models (their inputs are NGP's).
        if args.autopilot.is_none() && !args.live {
            return Err("--physics physical needs --autopilot or --live".into());
        }
        for (flag, present) in [
            ("--recording", args.recording.is_some()),
            ("--frames-out", args.frames_out.is_some()),
            // The headless drive writes no records; the live one does.
            ("--saves", args.saves.is_some() && !args.live),
            // A lesson and a circuit session run on the live drive (the headless autopilot's trace has no rally flow).
            ("--school", args.lesson.is_some() && !args.live),
            ("--laps", args.laps.is_some() && !args.live),
            // A championship stage runs on the live drive: its result and damage go out and the carried damage comes in
            // (`--result-out`, `--damage-out`, `--damage-in`); the headless trace has no rally flow.
            ("--championship", skill.is_some() && !args.live),
            ("--circle", args.circle.is_some()),
            ("--brake-from", args.brake_from.is_some()),
            ("--manoeuvre", args.manoeuvre.is_some()),
            ("--race", args.race.is_some()),
            ("--plan", args.plan.is_some() && args.autopilot.is_none()),
            ("--aim", args.aim.is_some()),
            // The physical car's damage goes out (`--damage-out`), and the live stage's result with it; the headless
            // drive has no rally flow to give one.
            ("--result-out", args.result_out.is_some() && !args.live),
            ("--events-out", args.events_out.is_some()),
            ("--tyre-tuning", !tyre_tuning.is_default()),
            ("--aero", matches!(aero, Some(a) if a != "ngp")),
        ] {
            if present {
                return Err(format!("--physics physical takes no {flag} (not for our physical car yet)"));
            }
        }
    }
    if args.pilot.is_some() && !args.live {
        return Err("--pilot needs --live".into());
    }
    if args.telemetry_udp.is_some() && !args.live {
        return Err("--telemetry-udp needs --live".into());
    }
    if args.ffb_tyres.is_some() && !args.live {
        return Err("--ffb-tyres needs --live".into());
    }
    // The physical car's force is always its tyres': its texture stands alone.
    if args.ffb_surface.is_some() && args.ffb_tyres.is_none() && !args.physics.is_physical() {
        return Err("--ffb-surface needs --ffb-tyres".into());
    }
    if args.steering != Steering::default() && !args.live {
        return Err("--stick-steering and --key-steering need --live".into());
    }
    if (args.frames_out.is_some() || args.frames.is_some()) && !args.live {
        return Err("--frames-out and --frames need --live".into());
    }
    if args.frames.is_some() && args.frames_out.is_some() {
        return Err("--frames takes no --frames-out (the frames are given)".into());
    }
    if (args.replay_out.is_some() || args.replay.is_some()) && !args.live {
        return Err("--replay-out and --replay need --live".into());
    }
    let logs = [args.frames_out.is_some(), args.frames.is_some(), args.replay_out.is_some(), args.replay.is_some()];
    if logs.into_iter().filter(|&on| on).count() > 1 {
        return Err("one of --frames-out, --frames, --replay-out and --replay".into());
    }
    if (args.replay_trace.is_some() || args.replay_tyre.is_some()) && args.replay.is_none() {
        return Err("--replay-trace and --replay-tyre need --replay".into());
    }
    if args.replay.is_some() && args.pilot.is_some() {
        return Err("--replay takes no --pilot (the replay drives)".into());
    }
    if args.aim.is_some() && args.autopilot.is_none() {
        return Err("--aim needs --autopilot".into());
    }
    if (args.flat_out || args.trace_speed.is_some() || args.tyre_image.is_some()) && args.autopilot.is_none() {
        return Err("--flat-out, --trace-speed and --tyre-image need --autopilot".into());
    }
    if (args.trace_wheels || args.trace_hubs || args.trace_body) && args.trace_speed.is_none() {
        return Err("--trace-wheels, --trace-hubs and --trace-body need --trace-speed".into());
    }
    if args.tyre_probe.is_some() && args.autopilot.is_none() && args.replay_trace.is_none() {
        return Err("--tyre-probe needs --autopilot or --replay-trace".into());
    }
    if args.tyre_probe_every.is_some_and(|n| n == 0) || (args.tyre_probe_every.is_some() && args.tyre_probe.is_none()) {
        return Err("--tyre-probe-every needs --tyre-probe and a count over 0".into());
    }
    if args.tyre_image_step.is_some() && args.tyre_image.is_none() {
        return Err("--tyre-image-step needs --tyre-image".into());
    }
    let pad_stage = |name: &Option<String>| name.as_deref().is_some_and(|s| rbr_btb::pad::material(s).is_some());
    if args.manoeuvre.is_some() && !pad_stage(&stage) {
        return Err("--manoeuvre needs a pad stage (--stage pad-tarmac, pad-gravel, pad-snow or pad-ID)".into());
    }
    if args.manoeuvre.is_some()
        && (args.autopilot.is_none() || args.circle.is_some() || args.brake_from.is_some() || args.flat_out)
    {
        return Err("--manoeuvre needs --autopilot, and takes no --circle, --brake-from or --flat-out".into());
    }
    if args.circle.is_some() && args.autopilot.is_none() {
        return Err("--circle needs --autopilot".into());
    }
    if args.circle_ramp.is_some() && args.circle.is_none() {
        return Err("--circle-ramp needs --circle".into());
    }
    if args.circle_past.is_some() && args.circle.is_none() {
        return Err("--circle-past needs --circle".into());
    }
    if args.brake_from.is_some() && args.autopilot.is_none() {
        return Err("--brake-from needs --autopilot".into());
    }
    if (args.brake_pedal.is_some()
        || args.brake_slip.is_some()
        || args.brake_abs.is_some()
        || args.brake_hold.is_some()
        || args.brake_declutch)
        && args.brake_from.is_none()
    {
        return Err(
            "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from".into()
        );
    }
    if args.brake_throttle.is_some() && (args.brake_from.is_none() || args.brake_declutch) {
        return Err("--brake-throttle needs --brake-from, and takes no --brake-declutch".into());
    }
    if args.brake_declutch && args.aids.clutch_help {
        return Err(
            "--brake-declutch needs --clutch-help off (clutch help sets the clutch in place of the pedal)".into()
        );
    }
    if args.brake_pedal.is_some() && args.brake_slip.is_some() {
        return Err("--brake-slip takes no --brake-pedal (it moves the pedal itself)".into());
    }
    if args.brake_abs.is_some() && (args.brake_pedal.is_some() || args.brake_slip.is_some()) {
        return Err("--brake-abs takes no --brake-pedal or --brake-slip (it holds the full pedal)".into());
    }
    if args.drive_slip.is_some() && !args.flat_out {
        return Err("--drive-slip needs --flat-out".into());
    }
    if (args.flat_out || args.circle.is_some() || args.brake_from.is_some()) && args.lesson.is_some() {
        return Err("--flat-out, --circle and --brake-from take no --school (a lesson brakes and stops)".into());
    }
    if args.circle.is_some() && args.aim.is_some() {
        return Err("--circle takes no --aim (it steers the circle itself)".into());
    }
    if args.plan.is_some() && args.autopilot.is_none() {
        return Err("--plan needs --autopilot".into());
    }
    if args.plan.is_some() && (args.flat_out || args.circle.is_some()) {
        return Err("--plan takes no --flat-out or --circle (they plan no speed)".into());
    }
    if !args.zones.is_empty() && (args.autopilot.is_none() || args.flat_out || args.circle.is_some()) {
        return Err("--speed-zone needs --autopilot, and takes no --flat-out or --circle".into());
    }
    if args.race.is_some()
        && (args.autopilot.is_none()
            || args.plan.is_some()
            || args.flat_out
            || args.circle.is_some()
            || args.brake_from.is_some()
            || args.aim.is_some()
            || args.lesson.is_some())
    {
        return Err(
            "--race needs --autopilot, and takes no --plan, --flat-out, --circle, --brake-from, --aim or --school"
                .into(),
        );
    }
    if args.car_tests && stage.is_none() && stage_dir.is_none() && rsf_stage.is_none() {
        stage = Some("pad-tarmac".to_owned());
    }
    let rsf = match (&stage, stage_dir, rsf_stage) {
        (None, Some(dir), None) => Some(rsf::open(&dir)?),
        (None, None, Some(id)) => Some(rsf::find(&rsf_root.ok_or("--rsf-stage needs --rsf-root or RBR_RSF")?, id)?),
        (Some(name), None, None) => match rsf::folder_id(name) {
            Some(_) => Some(rsf::open(stage_files::folder(name).expect("a folder stage"))?),
            None => None,
        },
        (None, None, None) => return Err("--stage, --stage-dir or --rsf-stage is required".into()),
        _ => return Err("give one of --stage, --stage-dir and --rsf-stage".into()),
    };
    if let Some(problem) = rsf.as_ref().and_then(|s| s.problem.as_ref()) {
        return Err(format!("RSF stage {}: {problem}", rsf.as_ref().map_or(0, |s| s.id)));
    }
    Ok(Args {
        stage: stage.unwrap_or_default(),
        rsf,
        data: data.ok_or("--data or RBR_DATA is required")?,
        championship,
        false_starts: false_starts.unwrap_or(0),
        ffb_settings: ffb_settings.unwrap_or_default(),
        ..args
    })
}

/// `--ffb-settings`' five values.
fn ffb_settings_of(value: &str) -> Option<rbr_gameplay::ffb::Settings> {
    let v: Vec<f32> = value.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let flag = |x: f32| (x == 0.0 || x == 1.0).then_some(x == 1.0);
    match v[..] {
        [enabled, strength, inverse, dead_zone, dead_zone_threshold] => Some(rbr_gameplay::ffb::Settings {
            enabled: flag(enabled)?,
            strength,
            inverse: flag(inverse)?,
            dead_zone,
            dead_zone_threshold,
        }),
        _ => None,
    }
}

/// `G,T,S` as three whole percentages.
fn percentages(value: &str) -> Option<[i32; 3]> {
    let values: Vec<i32> = value.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    values.try_into().ok()
}

/// `H:MM` as s after midnight.
fn clock_time(value: &str) -> Option<f32> {
    let (hour, minute) = value.split_once(':')?;
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some((hour * 3600 + minute * 60) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_time_reads_hours_and_minutes() {
        assert_eq!(clock_time("9:36"), Some(34560.0));
        assert_eq!([clock_time("24:00"), clock_time("9:60"), clock_time("936")], [None; 3]);
    }

    /// `parse` of `argv` with `RBR_DATA` at `data` and `RBR_RSF` at `rsf`.
    fn run(argv: &[&str], data: Option<&str>, rsf: Option<&str>) -> Result<Args, String> {
        parse(argv.iter().map(|s| s.to_string()), data.map(PathBuf::from), rsf.map(PathBuf::from))
    }

    /// `run` of a whitespace-separated command line (no value holds a space).
    fn run_str(argv: &str, data: Option<&str>) -> Result<Args, String> {
        run(&argv.split_whitespace().collect::<Vec<_>>(), data, None)
    }

    /// The modes' bases: the recording's, the boot's and the live run's.
    const REC: &str = "--boot --recording R --stage track-54_E --data D --ngp-physics N";
    /// The boot reading the recording (the events run).
    const BOOT_REC: &str = "--boot --recording R --stage track-54_E --data D --ngp-physics N";
    const BOOT: &str = "--boot --stage track-54_E --data D --ngp-physics N --autopilot OUT";
    const LIVE: &str = "--live --boot --stage track-54_E --data D --ngp-physics N";

    fn recording(a: &Args) {
        assert_eq!(a.recording, Some(PathBuf::from("R")));
        assert_eq!(a.stage, "track-54_E");
        assert_eq!(a.data, PathBuf::from("D"));
        assert!(!a.live && a.boot && !a.recorded_payload);
        assert_eq!(a.steps, 30);
        assert_eq!(a.replay_pace, live::Pace::Clock);
        assert_eq!(a.false_starts, 0);
        assert_eq!(a.damage, None);
        assert_eq!(a.championship, None);
    }

    fn boot(a: &Args) {
        assert!(a.boot && !a.live);
        assert_eq!(a.stage, "track-54_E");
        assert_eq!(a.ngp_physics, Some(PathBuf::from("N")));
        assert_eq!(a.car, None);
        assert_eq!(a.data, PathBuf::from("D"));
    }

    fn live(a: &Args) {
        assert!(a.live && a.boot);
    }

    /// A good command line and its checks on the `Args`.
    type Good = (String, fn(&Args));

    /// Every flag's good values, off the mode's base.
    #[test]
    fn good_flags_parse_as_before() {
        let good: Vec<Good> = vec![
            (REC.into(), recording),
            (BOOT.into(), boot),
            (LIVE.into(), live),
            (format!("{REC} --autopilot OUT"), |a| assert_eq!(a.autopilot, Some(PathBuf::from("OUT")))),
            (format!("{LIVE} --pilot autopilot"), |a| assert_eq!(a.pilot.as_deref(), Some("autopilot"))),
            (LIVE.into(), |a| assert_eq!(a.physics, Profile::NGP)),
            (format!("{LIVE} --physics experimental"), |a| assert_eq!(a.physics, Profile::EXPERIMENTAL)),
            (format!("{BOOT} --physics ngp"), |a| assert_eq!(a.physics, Profile::NGP)),
            (format!("{LIVE} --physics physical --ffb-tyres 30 --pilot autopilot"), |a| {
                assert!(a.physics.is_physical() && a.ffb_tyres == Some(0.03))
            }),
            // The physical car's texture stands alone; NGP's needs the tyres' force (the error below).
            (format!("{LIVE} --physics physical --ffb-surface 1"), |a| {
                assert!(a.physics.is_physical() && a.ffb_tyres.is_none() && a.ffb_surface == Some(1.0))
            }),
            (format!("{REC} --physics experimental"), |a| assert_eq!(a.physics, Profile::EXPERIMENTAL)),
            (format!("{LIVE} --tyre-tuning slide-grip=0.8,ice=1.2 --physics experimental"), |a| {
                let t = rbr_tyre::Tuning { slide_grip: Some(0.8), ice: 1.2, ..rbr_tyre::Tuning::MODEL };
                assert_eq!(a.physics, Profile { tyre_tuning: t, ..Profile::EXPERIMENTAL })
            }),
            (format!("{LIVE} --physics experimental --aero yaw"), |a| {
                assert_eq!(a.physics, Profile { aero: "yaw", ..Profile::EXPERIMENTAL })
            }),
            (format!("{LIVE} --physics experimental --aero wings+yaw"), |a| {
                assert_eq!(a.physics, Profile { aero: "wings+yaw", ..Profile::EXPERIMENTAL })
            }),
            (format!("{LIVE} --physics experimental --aero wings+downforce"), |a| {
                assert_eq!(a.physics, Profile { aero: "wings+downforce", ..Profile::EXPERIMENTAL })
            }),
            (format!("{LIVE} --aero ngp"), |a| assert_eq!(a.physics, Profile::NGP)),
            (LIVE.into(), |a| assert!(a.keeps_records())),
            (format!("{BOOT} --physics physical"), |a| assert!(a.physics.is_physical())),
            (format!("{LIVE} --physics ngp"), |a| assert!(a.keeps_records())),
            (format!("{LIVE} --physics experimental"), |a| assert!(a.keeps_records())),
            (format!("{LIVE} --replay F"), |a| assert!(!a.keeps_records())),
            // The physical car keeps its records, replays and saves as every physics.
            (format!("{LIVE} --physics physical --saves SV --profile P --replay-out R"), |a| {
                assert!(a.physics.is_physical() && a.keeps_records() && a.saves.is_some() && a.replay_out.is_some())
            }),
            (format!("{LIVE} --physics physical --damage-in IN --damage-out OUT --result-out RES"), |a| {
                assert!(a.physics.is_physical() && a.damage_in.is_some() && a.damage_out.is_some() && a.result_out.is_some())
            }),
            (format!("{BOOT} --physics physical --damage-out DMG"), |a| {
                assert!(a.physics.is_physical() && a.damage_out.is_some())
            }),
            // A circuit session and a school lesson run on the physical car's live drive.
            (format!("{LIVE} --physics physical --rsf-car P --laps 3"), |a| {
                assert!(a.physics.is_physical() && a.laps.is_some())
            }),
            ("--live --boot --school 2 --rsf-car P --physics physical --data D --ngp-physics N".into(), |a| {
                assert!(a.physics.is_physical() && a.lesson.is_some())
            }),
            // Our physical car boots the stage alone: no NGP archive.
            ("--live --boot --stage track-54_E --data D --rsf-car P --physics physical".into(), |a| {
                assert!(a.physics.is_physical() && a.ngp_physics.is_none())
            }),
            (format!("{LIVE} --physics physical --replay F"), |a| {
                assert!(a.physics.is_physical() && !a.keeps_records() && a.replay.is_some())
            }),
            (format!("{LIVE} --physics experimental --engine-cache /c/engine"), |a| {
                assert_eq!(a.engine_cache, Some(PathBuf::from("/c/engine")))
            }),
            (format!("{LIVE} --car-group Rally_2 --car-year 2019"), |a| {
                assert_eq!((a.car_group.as_deref(), a.car_year), (Some("Rally_2"), Some(2019)))
            }),
            (format!("{REC} --top-speed 12.5"), |a| assert_eq!(a.top_speed, Some(12.5))),
            (format!("{REC} --autopilot OUT --aim 1,2"), |a| {
                assert_eq!(a.aim, Some(autopilot::Aim { at: [1.0, 2.0], coast: 0 }))
            }),
            (format!("{REC} --autopilot OUT --aim 1,2,7"), |a| {
                assert_eq!(a.aim, Some(autopilot::Aim { at: [1.0, 2.0], coast: 7 }))
            }),
            (format!("{BOOT} --flat-out --trace-speed T"), |a| {
                assert!(a.flat_out);
                assert_eq!(a.trace_speed, Some(PathBuf::from("T")));
            }),
            (format!("{BOOT} --tyre-probe P"), |a| {
                assert_eq!(a.tyre_probe, Some(PathBuf::from("P")));
                assert_eq!(a.tyre_probe_every, None);
            }),
            (format!("{BOOT} --tyre-probe P --tyre-probe-every 10"), |a| assert_eq!(a.tyre_probe_every, Some(10))),
            (format!("{BOOT} --tyre-image IMG --tyre-image-step 4000"), |a| {
                assert_eq!(a.tyre_image, Some(PathBuf::from("IMG")));
                assert_eq!(a.tyre_image_step, Some(4000));
            }),
            (format!("{BOOT} --flat-out --brake-from 27.78"), |a| {
                assert_eq!(a.brake_from, Some(27.78));
                assert_eq!((a.brake_pedal, a.brake_slip, a.brake_hold), (None, None, None));
            }),
            (format!("{BOOT} --flat-out --drive-slip 0.1"), |a| {
                assert!(a.flat_out);
                assert_eq!(a.drive_slip, Some(0.1));
            }),
            (format!("{BOOT} --brake-from 27.78 --brake-pedal 0.5 --brake-hold 2"), |a| {
                assert_eq!((a.brake_pedal, a.brake_slip, a.brake_hold), (Some(0.5), None, Some(2.0)));
            }),
            (format!("{BOOT} --brake-from 27.78 --brake-slip 0.15"), |a| {
                assert_eq!((a.brake_pedal, a.brake_slip, a.brake_declutch), (None, Some(0.15), false));
            }),
            (format!("{BOOT} --brake-from 27.78 --brake-abs 0.15"), |a| {
                assert_eq!((a.brake_pedal, a.brake_slip, a.brake_abs), (None, None, Some(0.15)));
            }),
            (format!("{BOOT} --brake-from 27.78 --brake-declutch --clutch-help off"), |a| assert!(a.brake_declutch)),
            (format!("{BOOT} --brake-from 27.78 --brake-pedal 0.5 --brake-throttle 0.4"), |a| {
                assert_eq!((a.brake_pedal, a.brake_throttle), (Some(0.5), Some(0.4)));
            }),
            (format!("{BOOT} --circle -260,120,40 --top-speed 60"), |a| {
                assert_eq!(
                    a.circle,
                    Some(autopilot::Circle { center: [-260.0, 120.0], radius: 40.0 })
                );
            }),
            (format!("{BOOT} --circle -260,120,40 --circle-ramp 0.4"), |a| {
                assert_eq!(a.circle_ramp, Some(0.4));
            }),
            (format!("{BOOT} --circle -260,120,40 --circle-past 0"), |a| assert_eq!(a.circle_past, Some(0.0))),
            (format!("{BOOT} --stage pad-tarmac --manoeuvre brake-in-turn,80,0.2,0.4"), |a| {
                assert_eq!(a.stage.as_str(), "pad-tarmac");
                let m = a.manoeuvre.expect("a manoeuvre");
                assert_eq!((m.kind, m.speed, m.amp, m.extra), (autopilot::pad::Kind::BrakeInTurn, 80.0 / 3.6, 0.2, 0.4));
            }),
            (format!("{BOOT} --stage pad-49 --manoeuvre catch,110,0.75"), |a| {
                let m = a.manoeuvre.expect("a manoeuvre");
                assert_eq!((m.kind, m.amp, m.extra), (autopilot::pad::Kind::Catch, 0.75, 0.2));
            }),
            (format!("{BOOT} --plan 8.5,6"), |a| {
                assert_eq!(a.plan, Some(autopilot::Plan { lateral: 8.5, braking: 6.0 }));
            }),
            (BOOT.into(), |a| assert_eq!(a.plan, None)),
            (format!("{BOOT} --speed-zone 100,180,25 --speed-zone 400,460.5,31"), |a| {
                let zone = |from, to, speed| autopilot::SpeedZone { from, to, speed };
                assert_eq!(a.zones, [zone(100.0, 180.0, 25.0), zone(400.0, 460.5, 31.0)]);
            }),
            (format!("{BOOT} --race 5,4,0.3 --speed-zone 100,180,25"), |a| {
                assert!(a.race.is_some());
                assert_eq!(a.zones.len(), 1);
            }),
            (format!("{BOOT} --race 11.3,11.5,0.3"), |a| {
                assert_eq!(a.race, Some(autopilot::race::Limits { lateral: 11.3, braking: 11.5, slip: 0.3 }));
            }),
            (BOOT.into(), |a| assert_eq!(a.race, None)),
            (format!("{LIVE} --replay F --replay-pace free --replay-trace T"), |a| {
                assert_eq!(a.replay_pace, live::Pace::Free);
                assert_eq!(a.replay_trace, Some(PathBuf::from("T")))
            }),
            (format!("{LIVE} --replay F --replay-trace T --tyre-probe P --tyre-probe-every 72"), |a| {
                assert_eq!((a.tyre_probe.as_deref(), a.tyre_probe_every), (Some(std::path::Path::new("P")), Some(72)))
            }),
            (format!("{LIVE} --replay F --replay-tyre 300000:ngp"), |a| {
                assert_eq!(a.replay_tyre, Some((300000, "ngp".to_owned())))
            }),
            (format!("{BOOT} --car 5"), |a| assert_eq!(a.car, Some(5))),
            (format!("{REC} --steps 0"), |a| assert_eq!(a.steps, 0)),
            (
                format!(
                    "{BOOT} --weather 2 --tyre 7 --wear worn --wetness wet --season-row 3 --rand-seed 9 --setup SET"
                ),
                |a| {
                    assert_eq!(a.weather, Some(2));
                    assert_eq!(a.tyre, Some(7));
                    assert_eq!(a.wear, Some(2));
                    assert_eq!(a.wetness, Some(2));
                    assert_eq!(a.season_row, Some(3));
                    assert_eq!(a.rand_seed, Some(9));
                    assert_eq!(a.setup, Some(PathBuf::from("SET")));
                },
            ),
            (format!("{BOOT} --surface snow"), |a| assert_eq!(a.surface, Some("snow"))),
            (format!("{BOOT} --btb 41"), |a| assert_eq!(a.btb, Some(41))),
            (
                format!("{} --boot-digest DIGEST", "--boot --stage track-54_E --data D --ngp-physics N"),
                |a| assert_eq!(a.boot_digest, Some(PathBuf::from("DIGEST"))),
            ),
            (format!("{BOOT} --damage realistic"), |a| assert_eq!(a.damage, Some(DamageLevel::Realistic))),
            (format!("{BOOT} --championship champion"), |a| {
                assert!(matches!(
                    a.championship,
                    Some(c) if c.skill == Skill::Champion && c.damage == DamageLevel::Realistic
                ))
            }),
            (
                format!(
                    "{BOOT} --championship rookie --championship-damage safe --championship-false-starts 2 --rally-next service"
                ),
                |a| {
                    assert!(matches!(
                        a.championship,
                        Some(c) if c.skill == Skill::Rookie && c.damage == DamageLevel::Safe
                    ));
                    assert_eq!(a.false_starts, 2);
                    assert_eq!(a.rally_next, Some(live::RallyNext::Service));
                },
            ),
            (
                format!("{BOOT} --auto-gears on --gear-guard off --neutral-lock on --clutch-help off"),
                |a| {
                    assert_eq!(a.auto_gears, Some(true));
                    assert!(!a.aids.gear_guard && a.aids.neutral_lock && !a.aids.clutch_help);
                },
            ),
            (format!("{LIVE} --callout-distance 150 --marker-threshold 0.5"), |a| {
                assert_eq!(a.marker_settings.callout_distance, 150.0);
                assert_eq!(a.marker_settings.marker_threshold, 0.5);
            }),
            (format!("{BOOT} --damage-in IN --damage-out OUT2 --result-out RES"), |a| {
                assert_eq!(a.damage_in, Some(PathBuf::from("IN")));
                assert_eq!(a.damage_out, Some(PathBuf::from("OUT2")));
                assert_eq!(a.result_out, Some(PathBuf::from("RES")));
            }),
            (
                format!(
                    "{REC} --recorded-payload --extra-payloads EP --wall-clock WC --trace-out T --ffb-settings 1,0.5,0,0.1,0.2"
                ),
                |a| {
                    assert!(a.recorded_payload);
                    assert_eq!(a.extra_payloads, Some(PathBuf::from("EP")));
                    assert_eq!(a.wall_clock, Some(PathBuf::from("WC")));
                    assert_eq!(a.trace_out, Some(PathBuf::from("T")));
                    assert!(a.ffb_settings.enabled && !a.ffb_settings.inverse);
                    assert_eq!(a.ffb_settings.strength, 0.5);
                },
            ),
            (
                format!("{REC} --recorded-payload --trace-ext-out T.ext --stop-on-diff --ffb-settings 1,0.5,0,0.1,0.2"),
                |a| {
                    assert!(a.recorded_payload);
                    assert!(a.stop_on_diff);
                    assert_eq!(a.trace_ext_out, Some(PathBuf::from("T.ext")));
                    assert!(a.trace_out.is_none());
                    assert_eq!(a.ffb_settings.strength, 0.5);
                },
            ),
            (format!("{BOOT_REC} --events-out E"), |a| assert_eq!(a.events_out, Some(PathBuf::from("E")))),
            (format!("{LIVE} --frames F"), |a| assert_eq!(a.frames.as_deref(), Some("F"))),
            (format!("{LIVE} --telemetry-udp 127.0.0.1:6776"), |a| {
                assert_eq!(a.telemetry_udp, Some(([127, 0, 0, 1], 6776).into()))
            }),
            (format!("{LIVE} --physics physical --telemetry-udp 127.0.0.1:20777"), |a| {
                assert!(a.physics.is_physical());
                assert_eq!(a.telemetry_udp, Some(([127, 0, 0, 1], 20777).into()))
            }),
            // A championship stage on the physical car: the live drive's, with the rally's files.
            (
                format!(
                    "{LIVE} --physics physical --championship rookie --rally-next service --damage-in D --damage-out O \
                     --result-out R"
                ),
                |a| {
                    assert!(a.physics.is_physical());
                    assert!(a.championship.is_some());
                    assert_eq!(a.damage_in, Some(PathBuf::from("D")));
                    assert_eq!(a.damage_out, Some(PathBuf::from("O")));
                    assert_eq!(a.result_out, Some(PathBuf::from("R")));
                },
            ),
            (format!("{LIVE} --stick-steering 3,5,100 --key-steering 2.5,5"), |a| {
                let stick = Stick::parse("3,5,100").unwrap();
                assert_eq!(stick.fade, 0.0);
                assert_eq!(a.steering, Steering { stick: Some(stick), keys: Some(Rates { rise: 2.5, fall: 5.0 }) });
            }),
            (format!("{LIVE} --stick-steering v2,3,5,100,50,50,40"), |a| {
                assert_eq!(a.steering.stick.unwrap().model, rbr_gameplay::steering::StickModel::Progressive);
            }),
            (format!("{LIVE} --stick-steering v3,20,20,100,75,50,40"), |a| {
                assert_eq!(a.steering.stick, Some(Stick::default()));
            }),
            (format!("{LIVE} --stick-steering 20,20,80,55,70,25"), |a| {
                let stick = Stick {
                    model: rbr_gameplay::steering::StickModel::Legacy,
                    rates: Rates { rise: 20.0, fall: 20.0 },
                    curve: 0.8,
                    fade: 0.55,
                    fade_speed: 70.0,
                    slip_angle: 25.0,
                };
                assert_eq!(a.steering, Steering { stick: Some(stick), keys: None });
            }),
            (format!("{LIVE} --frames-out F --start-time 9:36"), |a| {
                assert_eq!(a.frames_out, Some(PathBuf::from("F")));
                assert_eq!(a.start_time, Some(34560.0));
            }),
            (
                format!(
                    "{BOOT} --rsf-car PACK --ffb-sensitivity 90,80,70 --head-gasket-durability 3 --saves SV --profile P"
                ),
                |a| {
                    assert_eq!(a.rsf_car.as_deref(), Some("PACK"));
                    assert_eq!(a.ffb_sensitivity, Some([90, 80, 70]));
                    assert_eq!(a.head_gasket_durability, Some(3));
                    assert_eq!(a.saves, Some(PathBuf::from("SV")));
                    assert_eq!(a.profile.as_deref(), Some("P"));
                },
            ),
        ];
        for (argv, check) in &good {
            match run_str(argv, None) {
                Ok(args) => check(&args),
                Err(e) => panic!("{argv}: error {e}, want Args"),
            }
        }
        // `--data` from the environment.
        match run_str("--boot --recording R --stage track-54_E --ngp-physics N", Some("ENV")) {
            Ok(args) => assert_eq!(args.data, PathBuf::from("ENV")),
            Err(e) => panic!("RBR_DATA fallback: error {e}"),
        }
    }

    /// Every flag's bad values and broken combinations: the command line and its exact error.
    #[test]
    fn bad_flags_fail_as_before() {
        let bad: Vec<(String, &str)> = vec![
            ("--car".into(), "--car: no value"),
            ("--warp x".into(), "unknown argument --warp"),
            ("--boot --recording R --rsf-stage x --ngp-physics N --data D".into(), "--rsf-stage x"),
            (
                "--boot --recording R --rsf-stage 101 --ngp-physics N --data D".into(),
                "--rsf-stage needs --rsf-root or RBR_RSF",
            ),
            (format!("{REC} --top-speed fast"), "--top-speed fast"),
            (format!("{REC} --steps x"), "--steps x"),
            (format!("{REC} --car x"), "--car x"),
            (format!("{BOOT} --weather x"), "--weather x"),
            (format!("{BOOT} --tyre x"), "--tyre x"),
            (format!("{BOOT} --season-row x"), "--season-row x"),
            (format!("{BOOT} --rand-seed x"), "--rand-seed x"),
            (format!("{REC} --autopilot OUT --aim 1"), "--aim 1: want X,Y[,COAST]"),
            (format!("{REC} --autopilot OUT --aim 1,2,x"), "--aim 1,2,x"),
            (format!("{LIVE} --callout-distance x"), "--callout-distance x"),
            (format!("{LIVE} --marker-threshold x"), "--marker-threshold x"),
            (format!("{LIVE} --replay F --replay-pace fast"), "--replay-pace fast: clock or free"),
            (format!("{LIVE} --ffb-surface 1"), "--ffb-surface needs --ffb-tyres"),
            (format!("{LIVE} --ffb-tyres 25 --ffb-surface 4"), "--ffb-surface 4: a weight, 0 to 3"),
            (
                format!("{LIVE} --physics fast"),
                "--physics fast: one of ngp, experimental, experimental-engine, ngp-brush, ngp-path, experimental-path-full, ngp-path-full, physical",
            ),
            (
                format!("{LIVE} --physics experimental-engine --tyre-tuning tarmac=1.1"),
                "--tyre-tuning needs --physics experimental (it tunes the brush tyre)",
            ),
            (format!("{LIVE} --aero yaw"), "--aero needs --physics experimental (NGP 7's physics stays NGP's)"),
            (
                format!("{BOOT_REC} --autopilot OUT --physics physical"),
                "--physics physical takes no --recording (not for our physical car yet)",
            ),
            (
                format!("{BOOT} --physics physical --saves SV"),
                "--physics physical takes no --saves (not for our physical car yet)",
            ),
            (
                format!("{BOOT} --physics physical --result-out RES"),
                "--physics physical takes no --result-out (not for our physical car yet)",
            ),
            // The headless trace has no session, lesson or championship stage.
            (
                format!("{BOOT} --physics physical --laps 2"),
                "--physics physical takes no --laps (not for our physical car yet)",
            ),
            (
                "--boot --autopilot OUT --school 2 --rsf-car P --physics physical --data D --ngp-physics N".into(),
                "--physics physical takes no --school (not for our physical car yet)",
            ),
            (
                format!("{BOOT} --physics physical --championship rookie"),
                "--physics physical takes no --championship (not for our physical car yet)",
            ),
            (
                format!("{BOOT} --physics physical --circle 0,0,40"),
                "--physics physical takes no --circle (not for our physical car yet)",
            ),
            (
                format!("{LIVE} --physics experimental --aero wing"),
                "--aero wing: one of ngp, yaw, wings, wings+yaw, downforce, downforce+yaw, wings+downforce, \
                 wings+downforce+yaw",
            ),
            (
                format!("{LIVE} --physics experimental --tyre-tuning tarmac=2"),
                "--tyre-tuning: tyre tuning tarmac=2: from 0.7 to 1.3",
            ),
            (format!("{LIVE} --car-year new"), "--car-year new"),
            (format!("{BOOT} --wear muddy"), "--wear muddy: new, normal or worn"),
            (format!("{BOOT} --wetness humid"), "--wetness humid: dry, damp or wet"),
            (format!("{BOOT} --surface ice"), "--surface ice: gravel, tarmac or snow"),
            (format!("{BOOT} --damage flat"), "--damage flat: off, safe, reduced or realistic"),
            (format!("{BOOT} --championship easy"), "--championship easy: rookie, professional or champion"),
            (
                format!("{BOOT} --championship rookie --championship-damage flat"),
                "--championship-damage flat: off, safe, reduced or realistic",
            ),
            (
                format!("{BOOT} --championship-false-starts x"),
                "--championship-false-starts x: invalid digit found in string",
            ),
            (format!("{BOOT} --championship rookie --rally-next soon"), "--rally-next soon: stage, service or end"),
            (format!("{BOOT} --auto-gears maybe"), "--auto-gears maybe: on or off"),
            (format!("{BOOT} --ffb-sensitivity 90,80"), "--ffb-sensitivity 90,80: three percentages, G,T,S"),
            (format!("{BOOT} --head-gasket-durability x"), "--head-gasket-durability x: an integer"),
            (
                format!("{REC} --recorded-payload --trace-out T --ffb-settings 1,2"),
                "--ffb-settings 1,2: ENABLED,STRENGTH,INVERSE,DEAD_ZONE,THRESHOLD (0 or 1, then numbers)",
            ),
            (
                format!("{REC} --recorded-payload --trace-out T --ffb-settings 2,1,0,0,0"),
                "--ffb-settings 2,1,0,0,0: ENABLED,STRENGTH,INVERSE,DEAD_ZONE,THRESHOLD (0 or 1, then numbers)",
            ),
            (format!("{LIVE} --start-time 9"), "--start-time 9: H:MM"),
            (format!("{LIVE} --telemetry-udp 127.0.0.1"), "--telemetry-udp 127.0.0.1: ADDR:PORT"),
            (format!("{BOOT} --telemetry-udp 127.0.0.1:6776"), "--telemetry-udp needs --live"),
            (format!("{LIVE} --recording R"), "--live takes no --recording"),
            ("--boot --stage track-54_E --data D --ngp-physics N".into(), "--recording is required"),
            (
                "--stage track-54_E --data D --ngp-physics N --recording R".into(),
                "--boot is required: ReRBR runs from the boot only",
            ),
            ("--boot --recording R --stage track-54_E --ngp-physics N".into(), "--data or RBR_DATA is required"),
            (format!("{LIVE} --autopilot OUT"), "--autopilot takes no --live"),
            (
                "--boot --stage track-54_E --data D --autopilot OUT".into(),
                "--boot needs --ngp-physics FILE (NGP's physics.rbz) unless --physics physical",
            ),
            (format!("{BOOT} --car 5 --rsf-car PACK"), "--rsf-car replaces --car"),
            (format!("{REC} --damage-out OUT"), "--damage-out and --result-out need --autopilot or --live"),
            (
                format!("{BOOT} --rally-next end"),
                "--championship-damage, --championship-false-starts and --rally-next need --championship",
            ),
            (
                format!("{LIVE} --recorded-payload"),
                "--recorded-payload and --trace-out need --recording, and no --live or --autopilot",
            ),
            (
                format!("{LIVE} --steer-breakdown S.csv"),
                "--steer-breakdown needs --recording or --autopilot, and no --live",
            ),
            (format!("{REC} --trace-out T --trace-ext-out E"), "--trace-out and --trace-ext-out cannot both be given"),
            (format!("{REC} --recorded-payload --ffb-settings 1,1,0,0,0"), "--ffb-settings needs --trace-out"),
            (format!("{REC} --extra-payloads EP"), "--extra-payloads and --wall-clock need --recorded-payload"),
            (format!("{REC} --pilot autopilot"), "--pilot needs --live"),
            (format!("{REC} --frames-out F"), "--frames-out and --frames need --live"),
            (format!("{REC} --key-steering 1,1"), "--stick-steering and --key-steering need --live"),
            (
                format!("{LIVE} --stick-steering 1,1"),
                "--stick-steering 1,1: expected v3,RISE,FALL,CURVE,FADE,FADE_SPEED_MPS,SLIP_ANGLE",
            ),
            (format!("{LIVE} --frames F --frames-out G"), "--frames takes no --frames-out (the frames are given)"),
            (format!("{REC} --replay-out F"), "--replay-out and --replay need --live"),
            (format!("{LIVE} --frames F --replay G"), "one of --frames-out, --frames, --replay-out and --replay"),
            (format!("{LIVE} --replay F --pilot autopilot"), "--replay takes no --pilot (the replay drives)"),
            (format!("{LIVE} --replay-trace T"), "--replay-trace and --replay-tyre need --replay"),
            (format!("{REC} --aim 1,2"), "--aim needs --autopilot"),
            (format!("{REC} --flat-out"), "--flat-out, --trace-speed and --tyre-image need --autopilot"),
            (format!("{BOOT} --drive-slip fast"), "--drive-slip fast"),
            (format!("{BOOT} --drive-slip 2"), "--drive-slip 2: K in 0.01-1.0"),
            (format!("{BOOT} --drive-slip 0.005"), "--drive-slip 0.005: K in 0.01-1.0"),
            (format!("{BOOT} --brake-from 27.78 --drive-slip 0.1"), "--drive-slip needs --flat-out"),
            (format!("{REC} --trace-speed T"), "--flat-out, --trace-speed and --tyre-image need --autopilot"),
            (format!("{REC} --tyre-probe P"), "--tyre-probe needs --autopilot or --replay-trace"),
            (format!("{LIVE} --replay F --tyre-probe P"), "--tyre-probe needs --autopilot or --replay-trace"),
            (format!("{REC} --tyre-image IMG"), "--flat-out, --trace-speed and --tyre-image need --autopilot"),
            (format!("{BOOT} --tyre-image-step 9"), "--tyre-image-step needs --tyre-image"),
            (format!("{REC} --circle 0,0,40"), "--circle needs --autopilot"),
            (format!("{REC} --circle-ramp 0.4"), "--circle-ramp needs --circle"),
            (
                format!("{BOOT} --manoeuvre brake-in-turn,80,0.2,0.4"),
                "--manoeuvre needs a pad stage (--stage pad-tarmac, pad-gravel, pad-snow or pad-ID)",
            ),
            (
                format!("{BOOT} --stage pad-tarmac --manoeuvre brake-in-turn,80,0.2"),
                "--manoeuvre brake-in-turn,80,0.2: brake-in-turn wants a pedal, 0-1, as EXTRA",
            ),
            (
                format!("{BOOT} --stage pad-tarmac --manoeuvre catch,80,0.5,2"),
                "--manoeuvre catch,80,0.5,2: catch wants a reaction time, 0-1 s, as EXTRA",
            ),
            (format!("{REC} --circle-past 1"), "--circle-past needs --circle"),
            (format!("{REC} --plan 8,6"), "--plan needs --autopilot"),
            (format!("{BOOT} --plan 8"), "--plan 8: want LAT,BRAKE in m/s², both over 0"),
            (format!("{BOOT} --plan 8,0"), "--plan 8,0: want LAT,BRAKE in m/s², both over 0"),
            (format!("{BOOT} --plan 8,6 --flat-out"), "--plan takes no --flat-out or --circle (they plan no speed)"),
            (
                format!("{BOOT} --speed-zone 180,100,25"),
                "--speed-zone 180,100,25: want FROM,TO,SPEED: m of driveline, FROM under TO, and m/s over 0",
            ),
            (
                format!("{BOOT} --speed-zone 100,180,25 --flat-out"),
                "--speed-zone needs --autopilot, and takes no --flat-out or --circle",
            ),
            (
                format!("{BOOT} --plan 8,6 --circle 0,0,40"),
                "--plan takes no --flat-out or --circle (they plan no speed)",
            ),
            (format!("{BOOT} --race 11,11"), "--race 11,11: want LAT,BRAKE,SLIP: m/s² over 0 and a slip ratio in 0-1"),
            (
                format!("{BOOT} --race 11,11,1"),
                "--race 11,11,1: want LAT,BRAKE,SLIP: m/s² over 0 and a slip ratio in 0-1",
            ),
            (
                format!("{REC} --race 11,11,0.3"),
                "--race needs --autopilot, and takes no --plan, --flat-out, --circle, --brake-from, --aim or --school",
            ),
            (
                format!("{BOOT} --race 11,11,0.3 --plan 8,6"),
                "--race needs --autopilot, and takes no --plan, --flat-out, --circle, --brake-from, --aim or --school",
            ),
            (
                format!("{BOOT} --race 11,11,0.3 --circle 0,0,40"),
                "--race needs --autopilot, and takes no --plan, --flat-out, --circle, --brake-from, --aim or --school",
            ),
            (format!("{REC} --brake-from 27.78"), "--brake-from needs --autopilot"),
            (
                format!("{BOOT} --brake-pedal 0.5"),
                "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from",
            ),
            (
                format!("{BOOT} --brake-slip 0.1"),
                "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from",
            ),
            (
                format!("{BOOT} --brake-hold 2"),
                "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from",
            ),
            (
                format!("{BOOT} --brake-from 20 --brake-declutch"),
                "--brake-declutch needs --clutch-help off (clutch help sets the clutch in place of the pedal)",
            ),
            (
                format!("{BOOT} --brake-throttle 0.4"),
                "--brake-throttle needs --brake-from, and takes no --brake-declutch",
            ),
            (
                format!("{BOOT} --brake-declutch"),
                "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from",
            ),
            (
                format!("{BOOT} --brake-from 20 --brake-pedal 0.5 --brake-slip 0.1"),
                "--brake-slip takes no --brake-pedal (it moves the pedal itself)",
            ),
            (
                format!("{BOOT} --brake-abs 0.15"),
                "--brake-pedal, --brake-slip, --brake-abs, --brake-hold and --brake-declutch need --brake-from",
            ),
            (
                format!("{BOOT} --brake-from 20 --brake-slip 0.1 --brake-abs 0.15"),
                "--brake-abs takes no --brake-pedal or --brake-slip (it holds the full pedal)",
            ),
            (format!("{BOOT} --brake-from 20 --brake-abs 1.5"), "--brake-abs 1.5: over 0, at most 1"),
            (format!("{BOOT} --brake-from 20 --brake-pedal 0"), "--brake-pedal 0: over 0, at most 1"),
            (format!("{BOOT} --brake-from 20 --brake-pedal 1.5"), "--brake-pedal 1.5: over 0, at most 1"),
            (format!("{BOOT} --brake-from 20 --brake-slip -0.1"), "--brake-slip -0.1: over 0, at most 1"),
            (format!("{BOOT} --brake-from 20 --brake-slip x"), "--brake-slip x"),
            (format!("{BOOT} --brake-from 20 --brake-hold -1"), "--brake-hold -1: seconds, 0 or more"),
            (format!("{REC} --autopilot OUT --circle 0,0"), "--circle 0,0: want X,Y,R with R > 0"),
            (format!("{REC} --autopilot OUT --circle 0,0,-5"), "--circle 0,0,-5: want X,Y,R with R > 0"),
            (
                format!("{REC} --autopilot OUT --circle 0,0,40 --aim 1,2"),
                "--circle takes no --aim (it steers the circle itself)",
            ),
            ("--boot --recording R --data D --ngp-physics N".into(), "--stage, --stage-dir or --rsf-stage is required"),
            (format!("{REC} --stage-dir DIR"), "give one of --stage, --stage-dir and --rsf-stage"),
        ];
        for (argv, want) in &bad {
            match run_str(argv, None) {
                Err(e) => assert_eq!(&e, want, "{argv}"),
                Ok(_) => panic!("{argv}: parsed, want error {want}"),
            }
        }
    }

    /// `--school`: the lesson's stage and car 5 filled in unless another car is given, its own flags refused.
    #[test]
    fn school_sets_the_lessons_stage_and_car() {
        let school = "--boot --data D --ngp-physics N --autopilot OUT --school";
        let a = run_str(&format!("{school} 2"), None).unwrap();
        assert_eq!((a.lesson.map(Lesson::index), a.stage.as_str(), a.car), (Some(2), "track-83_M", Some(5)));
        assert_eq!(run_str(&format!("{school} 2 --stage track-83_M --car 5"), None).unwrap().stage, "track-83_M");
        assert_eq!(run_str(&format!("{school} 2 --car 6"), None).unwrap().car, Some(6));
        let rsf = run_str(&format!("{school} 2 --rsf-car PACK"), None).unwrap();
        assert_eq!((rsf.car, rsf.rsf_car.as_deref()), (None, Some("PACK")));
        let pack = run_str(&format!("{school} 2 --car-pack P --car-model /R/Cars/evo/evo.sgc"), None).unwrap();
        assert_eq!((pack.car, pack.pack_car.pack), (None, Some(PathBuf::from("P"))));
        for (argv, want) in [
            (format!("{school} 17"), "--school 17: a lesson, 0 to 16"),
            (format!("{school} 2 --stage track-54_E"), "--school 2: lesson's stage is map 83, not track-54_E"),
            (format!("{school} 2 --tyre 4"), "--school takes no --tyre (the lesson sets it)"),
            (format!("{school} 2 --championship rookie"), "--school takes no --championship (the lesson sets it)"),
            (
                format!("{school} 2 --flat-out"),
                "--flat-out, --circle and --brake-from take no --school (a lesson brakes and stops)",
            ),
        ] {
            assert_eq!(run_str(&argv, None).err().as_deref(), Some(want), "{argv}");
        }
    }

    /// The pack-car flags forward to `car_pack::Flags` (`car_pack` tests their combinations); `--rsf-car`
    /// beside them fails there.
    #[test]
    fn pack_car_flags_forward_and_check() {
        let args = run_str(
            &format!("{BOOT} --car-pack P --car-model /R/Cars/evo/evo.sgc --car-bank B --car-key rsf-24"),
            None,
        )
        .unwrap();
        assert_eq!(
            args.pack_car,
            car_pack::Flags {
                pack: Some(PathBuf::from("P")),
                spec: None,
                model: Some(PathBuf::from("/R/Cars/evo/evo.sgc")),
                bank: Some(PathBuf::from("B")),
                volumes: None,
                key: Some("rsf-24".into()),
                skin: None,
            }
        );
        match run_str(&format!("{BOOT} --car-pack P --car-model /R/Cars/evo/evo.sgc --rsf-car X"), None) {
            Err(e) => assert_eq!(e, "give one of --rsf-car and --car-pack"),
            Ok(_) => panic!("a pack car beside --rsf-car parses"),
        }
        match run_str(&format!("{BOOT} --car-model /R/Cars/evo/evo.sgc"), None) {
            Err(e) => assert_eq!(e, "--car-model, --car-bank and --car-key need --car-pack"),
            Ok(_) => panic!("a model without --car-pack parses"),
        }
        // `--car-spec --car-model`: a spec car, carried by the pack-car flags with no pack.
        let args = run_str(&format!("{BOOT} --car-spec /tmp/car.json --car-model /R/Cars/evo/evo.sgc"), None).unwrap();
        assert_eq!(args.pack_car.spec, Some(PathBuf::from("/tmp/car.json")));
        assert_eq!(args.pack_car.pack, None);
        assert_eq!(args.pack_car.model, Some(PathBuf::from("/R/Cars/evo/evo.sgc")));
        for (argv, want) in [
            (format!("{BOOT} --car-spec /tmp/car.json"), "--car-spec needs --car-model"),
            (
                format!("{BOOT} --car-spec /tmp/car.json --car-pack P --car-model /R/Cars/evo/evo.sgc"),
                "give one of --car-spec and --car-pack",
            ),
            (
                format!("{BOOT} --rsf-car X --car-spec /tmp/car.json"),
                "--rsf-car takes no --car-spec (give the spec with --car-model instead)",
            ),
        ] {
            assert_eq!(run_str(&argv, None).err().as_deref(), Some(want), "{argv}");
        }
    }

    /// A stage folder on disk: `--stage-dir` reads it, and an empty one and a missing one fail as before.
    #[test]
    fn stage_dir_reads_a_folder() {
        let dir = std::env::temp_dir().join("rerbr-args-test-stage");
        let empty = std::env::temp_dir().join("rerbr-args-test-empty");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(dir.join("Tracks101.ini"), "[Map101]\nTrackName=track-101\n").unwrap();
        for ext in ["lbs", "col", "trk", "dls", "mat", "ini"] {
            std::fs::write(dir.join(format!("track-101_O.{ext}")), [0u8; 4]).unwrap();
        }
        let dir = dir.to_string_lossy().into_owned();
        let boot = ["--boot", "--stage-dir", &dir, "--data", "D", "--ngp-physics", "N", "--autopilot", "OUT"];
        let args: Vec<&str> = boot.iter().map(|s| s.as_ref()).collect();
        let parsed = run(&args, None, None).expect("a stage folder with --boot parses");
        assert!(parsed.rsf.is_some() && parsed.stage.is_empty());
        let empty = empty.to_string_lossy().into_owned();
        let missing_ini = ["--boot", "--recording", "R", "--ngp-physics", "N", "--stage-dir", &empty, "--data", "D"];
        let args: Vec<&str> = missing_ini.iter().map(|s| s.as_ref()).collect();
        match run(&args, None, None) {
            Err(e) => assert_eq!(e, format!("{empty}: no Tracks<id>.ini")),
            Ok(_) => panic!("an empty folder parses"),
        }
        std::fs::remove_dir_all(dir).ok();
    }
}
