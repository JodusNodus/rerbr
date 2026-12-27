//! The viewer: a stage, a car on it or alone, and a recorded or a live drive, in a window or a screenshot.
//!
//! ```text
//! RBR_DATA=<install> viewer [STAGE] [--car <name>] [--screenshot <png>] [--weather W] [--wear W]
//! RBR_DATA=<install> viewer --car <name> [--screenshot <png>]
//! RBR_DATA=<install> viewer <stage> --car <name> --drive <recording> [--at <step>] [--screenshot <png>]
//! RBR_DATA=<install> viewer <stage> --car <name> [--bindings <ini>] [--no-sound] [--volume V] [--rain R] [--no-codriver] [--codriver-mod DIR] [--no-hud] [--mph] [--fps] --live <command> [<argument>...]
//! ```
//!
//! `--textures <dir>` replaces the stage and car textures a pack built by `texture-pack` holds (local upscaled
//! textures; not the game's).
//!
//! `--time S` (with `--screenshot`) draws the frame's moving parts (the water, the rain, the clouds) at S seconds.
//!
//! `--sequence N` (with `--screenshot` and a drive) writes N frames, `<stem>-000.png` on, each one drive frame after the
//! last (`--sequence-step N` frames on, 12 for 60 a second under NGP), with one renderer, so that the exposure and the
//! glass carry over (flicker and motion checks).
//!
//! `--frames N` (with `--screenshot`) draws the view N more times first and prints the mean time per frame, the
//! read-back included (for comparing `--enhance` costs, not an absolute figure; also lets the exposure settle), then
//! N more submitted back to back with nothing read back, as a window draws them (the GPU's frame time when it is the
//! limit), with the CPU's share: recording and encoding them, which includes waits for the GPU; then N more each
//! drawn with the GPU idle, timing the CPU's share alone and counting its instructions and cycles (macOS) and
//! allocations per frame (`rbr_counters`).
//! `--profile` then draws N more frames, waiting on the GPU between their stages, and prints each stage's median time.
//!
//! `--perf-log DIR` writes a performance log of the session there (`rbr_render::perf_log`): a `perf-<time>.log` of
//! frame times, CPU spans and GPU passes a second, and the last 600 frames as `perf-<time>.trace.json` (ui.perfetto.dev).
//! With `--screenshot` and `--frames` it logs the frames drawn only.
//!
//! The renderer always draws our lighting (our sky, haze, volumetric clouds and fog, sun shadows, ambient occlusion,
//! reflection probes and the cabin's light). `--enhance LIST` turns on its options (`renderer::Enhance`): a
//! comma-separated list of `wet` (the wet roads' film and puddles), `windscreen` (the windscreen as glass), `relief` (the near roads'
//! relief), `grass` or `grass-light` and `blur` (motion blur), or `all` (`relief`, `wet` and `windscreen`); removed names (`lighting`, `cabin`,
//! `anisotropy`, `decals`, `water`, `contact`, `marks`, `particles`, `volumetrics`: always drawn) are accepted and
//! ignored.
//! Night is a time of day: `--clock HH:MM` after dusk (the stage lit by the moon and the car's lamps).
//! `--anti-aliasing taa|off` is the frame's anti-aliasing: one sample a pixel jittered and gathered over the frames (the
//! default; `RBR_TAA_DEBUG=motion`, `mask` or `depth` shows its motion, glass mask or uncovered share), or one sample a pixel, the cut-outs
//! alpha-tested as in 1.02.
//! `--reflections high|medium|low|off` the screen-space reflections' rays a pixel and steps a ray (4 and 64, 2 and 48,
//! 1 and 32), or none.
//! `--render-scale S` (0.25 to 1) draws the frame at S of the window's width and height, which the temporal
//! anti-aliasing upscales (without it the post pass stretches it): cheaper, softer frames.
//!
//! `STAGE` defaults to `track-10_O`. A community stage is its folder (RallySimFans `Maps/<id>-<name>`, loaded at its
//! default variant) or the path of its files without the extension (`notes/formats.md` "RSF stages"). `RBR_PATCH` (optional) is the 1.02 patch's `files/Main_group`: its files
//! replace the install's per file (the car shaders), so the car's shaders are the 1.02 ones. `RBR_DATA` is the extracted 1.0 install (its `Maps` folder holds
//! the stage files). The window starts at the car start location. Keys: W/S forward and back, A/D
//! strafe, Space up, C down, Shift fast. Hold the left mouse button and move the mouse to look.
//! `--screenshot` renders the start view to a PNG and exits without a window. `--video FILE` renders a replay
//! (`--live` with `--replay`) offline to a video file at `--video-fps` frames a second (default 60), with the
//! game's sound from the same records the live drive plays. `--camera ex,ey,ez,fx,fy,fz` replaces the
//! start view with an eye and a forward direction (stage coordinates; for comparing with a capture's view matrix), and
//! `--size WxH` sets the screenshot size (default 1280x720) and the window's size in pixels (default 1280x720 points).
//! `--fov DEG` is the horizontal field of view of the free-fly, orbit, cockpit, bonnet and bumper cameras, 30 to 120
//! degrees (default 50); `--chase-fov DEG` sets the chase view's (same range, default 65). The vertical one follows from the window's aspect.
//!
//! `--car <name>` (the car's `Cars.ini` folder, for example `XSARA`) puts the car at the stage start.
//! `--rsf-car <id|pack>` puts an RSF car (an id or pack name of the install `RBR_RSF`) into slot 5 as RSF does, and
//! makes its model folder the `--car`; `--car-pack DIR|--car-spec FILE --car-model PATH [--car-bank PATH] [--car-volumes ...] [--car-key KEY]` (and `--car-skin DIR|none` for any car)
//! puts a pack car the launcher resolved (`--car-model` its model's `.sgc` path); give it before `--live`. A live
//! drive then plays the car's own FMOD bank (`AudioFMOD/<audio>.bank`, `rbr_sound::fmod`) when it has one.
//! Without a stage the car is shown alone under an orbit camera: drag with the left button to turn
//! around it, W/S to zoom.
//! `--tyre N` (0 to 6: tarmac dry, damp, wet, gravel dry, damp, wet, snow) is the tyre the car is drawn on: its wheel
//! set of that class and rubber made for the kind (ours, `rbr_render::car::tyre`); without it the `--live` command's
//! `--tyre`, else its `--school` lesson's, else 0. `--tyres model` keeps the model's own rubber.
//!
//! `--drive <recording>` (with `--car` and a stage) plays a recorded drive back: the body and the tyres follow the
//! recorded poses and a chase camera follows the car. Keys: P pauses, Left and Right step a frame, Up and Down halve
//! and double the speed, R restarts. `--at <step>` starts at the first frame whose step counter reaches it. With
//! `--drive` and `--live`, drag with the left button to look around the car, the mouse wheel zooms, V resets the view.
//!
//! With `--drive` and `--live`, C (`[controls] camera`) cycles the camera views (`rbr_render::views`): cockpit, bonnet, bumper and chase,
//! and `--view NAME` starts in one (also for `--screenshot`). Holding the look-back key (B by default, `[controls]
//! look back`; `--look-back` for a screenshot) turns the view to look behind the car, in every view. The chase and the bonnet view
//! probe the stage's collision mesh (`rbr_render::stage_probe`). While the rescue helicopter runs its camera replaces
//! the view and C does nothing. C is the free-fly camera's down key only without a drive, where there are no views.
//! The bindings (`--bindings`) may move both keys or add a wheel button to them.
//! `--cameras <ini>` keeps the player's camera choices in the file's `[camera]` section (`rbr_render::camera_prefs`;
//! the launcher passes its `launcher-settings.ini`): the view C last chose (the start view unless `--view` is given)
//! and each car's nudges, which the pause menu's Camera page sets (`rbr_render::hud::camera_page`); its field of view
//! goes to the file's `[launcher] fov` or `chase_fov` (the launcher's `--fov` and `--chase-fov`). A HUD (`rbr_render::hud`) shows the
//! race clock (live) or the drive time (playback), speed, gear, engine speed and the controls fed to the step.
//!
//! `--live <command>` (with `--car` and a stage; the rest of the line is the command) drives the car by keyboard
//! and gamepad, with the physics stepped by the command (`rbr-standalone --live`, see `rbr_render::live`). Default keys:
//! Up throttle, Down brake, Left and Right steer, Space handbrake, A gear up, Z gear down, R starts over from the
//! first step; no clutch key, no direct gear (an H-shifter's reverse, neutral and gears 1 to 6) and no gamepad inputs. `--bindings <ini>` (before `--live`) reads other keys and gamepad
//! inputs from the file's `[controls]` section (`rbr_input::bindings`; the launcher passes its
//! `launcher-settings.ini`), and the wheel's force feedback from its `[ffb]` section (`rbr_input::ffb`; on unless
//! `enabled = 0`, through the first SDL haptic device with a constant force). With `shifting = realistic` in
//! the `[controls]` section the car is shifted as its gearbox is (`rbr_input::shifter`): `--car-gearbox
//! synchro|dog|sequential` (synchro without it), an H-pattern by the direct gears, with the clutch or matched revs, a
//! sequential one by the gear up and down actions, and `--grind-sound WAV` is the grind it plays (RBRControls' `Shifter_Error.wav`; silent without).
//! With `--screenshot`, the first frame (the image's step) is drawn, or with `--at N` the frame N payloads later (no keys
//! pressed). From the stage start (`rbr-standalone --live --boot`), the game's start orbit replaces the view until the
//! go (`rbr_render::views::start_orbit`). The live drive plays the car's sound
//! (`rbr_sound`, from the live process's SND1 records; `rbr-standalone` writes them) on the default audio output, with
//! the in-car sound in the bonnet and cockpit views and the car's voices placed from the camera; `--no-sound` turns
//! it off, `--no-roadside` keeps the engine's reflections at 1.02's fixed delays instead of the roadside's
//! (`rbr_render::roadside`), `--volume V` (0 to 4, default 1) scales it, `--volumes E,C,F,T` (each 0 to 2, default 1) the engine,
//! co-driver, effects and tyre groups (`rbr_sound::mixer::Volumes`), `--spatial speakers|headphones` (experimental, off without)
//! plays the car's sounds each from its place on it (`rbr_sound::mixer::Listening`), `--cabin-sound on` (experimental, off
//! without) plays the car as a rally cabin sounds (`rbr_sound::cabin`), `--intercom on` (off without) gives the co-driver the
//! helmets' intercom, `--rain none|light|heavy` sets the rain (the season row's
//! weather; the launcher passes it) and `--no-codriver` turns the pace notes off. `--codriver-mod DIR` (a Pacenote
//! plugin folder, with `--codriver-voice`, `--codriver-style`, `--codriver-ranges` and `--pacenotes FILE`) calls them
//! with that co-driver, else the built-in pack does (`rbr_sound::custom_codriver`), and the HUD shows its fired calls
//! instead of the stage's notes. `--no-hud` hides the HUD, and
//! `--mph` shows the speed in mph instead of km/h, and `--fps` shows the rendered frames per second
//! in the top-right corner. `--pace-stack N` (0 to 8, default 0; the game's PN_STACK slider stops at 4) shows the next N pace
//! notes in a column at the right edge (the game's 3D pace notes, AID_MARKER, are not drawn). `--hud-hide LIST` hides HUD parts by name (`rbr_render::hud::Part`), `--hud-show LIST` shows the telemetry ones, off otherwise (`tyres`, `trace`). `--hud-layout PART:X,Y;...` moves parts from their places and `--hud-scale PERCENT` sizes them (`rbr_render::hud::layout`); the pause menu's HUD page sets all four while driving and writes them to the bindings file's `[launcher]` keys. `--at-drive <recording>` (with `--live`, `--screenshot` and `--at`) feeds the
//! recording's controls instead of no keys: each `--at` payload is the control of the step it feeds, as the live boot
//! with the recorded controls equals the recording (`rbr-standalone`'s `a_paced_live_boot_with_the_recorded_controls`).
//! In live mode Escape (or the pause binding, `[controls] pause`, the gamepad's Start by default) opens the pause menu
//! (`rbr_render::hud::pause`, `rbr_gameplay::pause_menu`): the game's items for the mode (Resume, Call for help when
//! the game offers it, Restart outside a championship, Retire, Exit To Main Menu outside a championship; Continue
//! after a championship stage's end) and its confirm boxes, chosen with the arrows and Enter or the d-pad and South,
//! Escape or East going back; and ours after Resume, Camera: a panel at the bottom over the paused view, whose rows
//! (Up and Down) the arrows, A and D or the d-pad's Left and Right change, a held key or button repeating, each
//! change shown and written to `--cameras` at once. While it is open the drive is paused: the stepping process's clock stops (its game,
//! race clock and car stand still), the sound stops where it is and the wheel's force is 0; the drive goes on from
//! there with no catch-up. Exit closes the window (the game's exit leaves no
//! result); Retire ends the race retired. `--pause-menu MOVES` (with `--screenshot` and `--live`) draws the menu,
//! opened and moved through `MOVES` (`u`, `d`, `l`, `r`, `e`, `b`; `-` none). Escape closes the window outside live mode.
//! Once the live stage ends, result actions appear even with the HUD hidden: Restart stage and Quit to menu in a
//! quick rally, Continue in a championship. The end page steps the car no more, so the sound stops where it is and the
//! wheel's force is 0 as in the pause menu. Click one, or choose with arrows/d-pad and Enter/South. Escape/East
//! returns to the launcher. Restart also resets `--quit-after end+S` to wait for the next result.
//! `--quit-after S` closes the window after S seconds as the menu's exit does (unattended runs, with
//! `rbr-standalone --pilot`;
//! `go+S`: S seconds after the race's first go; `end+S`: S seconds after the race is over, its result shown), and the
//! live process's end prints the drawn frames, the answers and the steps against the wall time. With `--perf-log` the
//! log's summary counts from the live race's first go (`rbr_render::perf_log::mark`).
//!
//! A drive (`--drive`, `--live`) throws the stage's particles (`rbr_render::particles`): tyre spray and dust by surface,
//! the exhaust, and rain or snow in the wet and damp weathers of the rain and snow presets. A screenshot replays the
//! frames before it so that they are in the air. `--no-particles` leaves them out. The stage's tape and net fences
//! (`rbr_render::fences`) are drawn at rest, and a drive pushes, tears and drops them as the car goes through;
//! `--no-fences` leaves them out. A community car with RBRHUD gauges in the RSF install (`rbr_render::dials`) has working
//! dials in the cockpit: its needles, lights and displays follow the drive, and its backlit faces glow by night;
//! `--no-dials` leaves its painted dials. The gauge mode key (End by default, `[controls] gauge mode`) turns the pages
//! of its digital dash, and `--gauge-mode N` starts on page N. `--hide-wheel` leaves the steering wheel out of the
//! cockpit (the interior parts the crew's steering turns, by the car's `i_steeringwheel`).
//! `--light-pod auto|on|off` (default auto) is when the car wears its lamp pod and extra lamps: on a stage the lamps light
//! (sun below 6 degrees), always or never. By day the headlight key lights them as at night.
//!
//! The tyre spray dirties the car's paint (`rbr_render::dirt`) and spatters mud on the windscreen; the wipers, inside
//! and out, follow `--wipers off|intermittent|continuous|auto` (default auto: by the weather and the mud) and the wiper
//! key (I by default, `[controls] wipers`), which steps the switch. The headlight key (L, `[controls] headlights`)
//! steps the headlights from main beam to dipped to off (with the tail lights and the light pods) and back; the game
//! has them always on. A drive starts on main beam on a stage the lamps light (sun below 6 degrees), else off.
//!
//! `--damage ZONES` dents the car as the damage handler's zone values do (`rbr_render::damage`): `zone:value` pairs,
//! for example `--damage "1:1.0 3:0.43 8:0.53"`, the zones not named being 0 (`harness`-side dump: the handler's 64
//! floats at `*(car+0x9f4)+0x3808`). `--crack EVENTS` cracks the windows as `CSigCarDamage` events do: `code:index`
//! pairs, the record's event code and functor index, for example `--crack "3:0 4:4"` (front window, then the rear).
//! With `--live`, the live process's damage record after each frame (`rbr_recording::damage`) does both; a recorded
//! drive carries no damage.
//!
//! `--ghost FILE` (with `--drive` or `--live`) races a ghost car (`rbr_render::ghost`): a `.gho` (the game's
//! `Ghosts\rb_<map>.gho` in `Root/ghosts.rbz`, or one this viewer wrote) or a `.ghc` (the game's `GhostCars` save),
//! played at the drive's race time. `--save-ghost FILE` records the drive's ghost into a `.gho` (or `.ghc` by the
//! extension): a recorded drive's at the start, a live one's when the window closes. `--best-ghost FILE` (with
//! `--live`) races the best ghost kept in FILE (`./GhostCars/<name>_<map:02>.ghc`) when it is the stage's, and
//! replaces it when the drive finishes faster; `--ghost-weather` gives the weather words a written `.ghc` keeps.
//!
//! The window opens first and shows a loading screen (`loading`): the stage's picture, `--title TEXT` (else the
//! stage's file name) and the load's progress.
//!
//! Missing textures and dropped triangles are reported on stderr when the stage loads.

// No console window on Windows: stderr goes to the log file (`rbr_render::console`).
#![windows_subsystem = "windows"]

mod args;
mod draw;
mod edit;
mod latency;
mod line;
mod loading;
mod pacer;
mod perf;
mod replay;
mod scene;
mod screenshot;
mod serve;
mod shown;
mod triple;
mod video;
mod window;

use rbr_formats::data::Data;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Counts the allocations for `--frames`' per-frame line.
#[global_allocator]
static ALLOCATOR: rbr_counters::Counting = rbr_counters::Counting;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("viewer: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    rbr_btb::phases::mark("process start");
    let given: Vec<String> = std::env::args().skip(1).collect();
    // Watching a replay: its header's viewer arguments, the current command line's extras over them, then
    // `--live` with the header's stepping command serving the replay.
    let given = match given.iter().take_while(|a| *a != "--live").position(|a| a == "--replay") {
        Some(at) => {
            let path = given.get(at + 1).ok_or("--replay needs a file")?.clone();
            let file = std::fs::File::open(&path).map_err(|e| format!("{path}: {e}"))?;
            let saved =
                rbr_recording::replay::read_args(std::io::BufReader::new(file)).map_err(|e| format!("{path}: {e}"))?;
            replay::expand(&saved, &given, &path)
        }
        None => given,
    };
    let mut args = args::parse_args(given.into_iter())?;
    if args.live.as_ref().is_some_and(|command| !command.iter().any(|arg| arg == "--laps"))
        && args.stage.as_deref().is_some_and(rbr_btb::stage::free_roam)
    {
        use rbr_render::hud::Part;
        args.codriver = false;
        args.codriver_mod = None;
        args.hud.stack = 0;
        for part in [Part::Clock, Part::Progress, Part::Pace, Part::Splits] {
            args.hud.parts.0[part as usize] = false;
        }
    }
    // No overlay on what goes to no screen: with `MANGOHUD=1` set for every program, about one in 60 shots ended in
    // `free(): invalid size`, the layer's own thread still running in its library's exit handlers.
    if args.screenshot.is_some() || args.video.is_some() || args.headless {
        std::env::set_var("DISABLE_MANGOHUD", "1");
    }
    if let Some(dir) = &args.cache {
        rbr_render::foliage::use_cache(dir.clone());
    }
    // Recording a replay: the header first (the stepping process appends its frames), then its command serves
    // them. A replay watched is not recorded again.
    if args.replay.is_some() && args.save_replay.is_some() {
        eprintln!("viewer: --save-replay takes no --replay (a replay is not recorded again)");
    }
    if let (Some(path), Some(command)) =
        (args.replay.is_none().then(|| args.save_replay.clone()).flatten(), args.live.as_mut())
    {
        match replay::record(&path, &std::env::args().skip(1).collect::<Vec<_>>()) {
            Ok(()) => command.extend(["--replay-out".to_owned(), path.display().to_string()]),
            Err(e) => {
                eprintln!("viewer: {}: {e}; driving without a replay", path.display());
                args.save_replay = None;
            }
        }
    }
    let mut data = Data::from_env().ok_or("RBR_DATA is not set")?;
    // A pad stage (a positional `pad-<name>`, `rbr_btb::pad`) is prepared here and drawn as the BTB stage it is; the
    // physics program prepares the same name itself (`--stage pad-<name>` in the live command).
    if let Some(material) = args.stage.as_deref().and_then(rbr_btb::pad::material) {
        let pad = rbr_btb::pad::prepare(material, &data).map_err(|e| format!("pad: {e}"))?;
        args.stage = Some(pad.stage);
    }
    let mut fmod_bank = None;
    if let Some(key) = &args.rsf_car {
        let root = std::env::var_os("RBR_RSF").map(PathBuf::from);
        let selected = rbr_formats::rsf::select(data, key, root.as_deref())?;
        eprintln!("viewer: {}", selected.describe());
        args.car.get_or_insert_with(|| selected.folder().to_owned());
        fmod_bank = selected.audio_bank;
        args.car_year = selected.car.year;
        args.pack_car.key.get_or_insert_with(|| format!("rsf-{}", selected.car.id));
        args.pack_car.model = Some(rbr_formats::car_pack::file_under(&selected.root, &selected.model.entry.file_name));
        data = selected.data;
    } else if args.pack_car.pack.is_some() {
        let resolved = args.pack_car.resolve(data)?;
        let key = args.pack_car.key.as_deref().unwrap_or("pack car");
        eprintln!("viewer: {}", resolved.describe(key, None));
        args.car.get_or_insert_with(|| resolved.folder().to_owned());
        fmod_bank = resolved.bank;
        data = resolved.data;
    } else if args.pack_car.spec.is_some() {
        // A spec car: no pack to open; its model loads as a pack car's would (`with_model`) and the stepping
        // process builds its init from the spec. Its bank, when given, is its sound.
        let (with, model) = args.pack_car.spec_model(data)?;
        let spec = args.pack_car.spec.as_deref().map(|p| p.display().to_string()).unwrap_or_default();
        eprintln!("viewer: spec car {spec} (model {})", model.entry.file_name);
        args.car.get_or_insert_with(|| model.folder().to_owned());
        fmod_bank = args.pack_car.bank.clone();
        data = with;
        // Its lamps, where the description states them; the stepping process reports a spec it cannot read.
        let lights = args.pack_car.spec.as_deref().and_then(|p| rbr_car_spec::car::Car::read(p).ok()?.lights);
        args.car_lights = lights.as_ref().map(rbr_render::lights::CarLights::of).unwrap_or_default();
    } else if let (Some(rbr_formats::car_pack::Skin::Dir(dir)), Some(car)) = (&args.pack_car.skin, &args.car) {
        // A retail car's skin (a pack car's went in with `resolve`).
        data = data.with_skin(car, dir.clone());
    }
    // A pack car without an FMOD bank plays the generated default bank from its own data, install or not
    // (`--default-bank` forces it on a bank car too, for A/B renders).
    let mut default_fmod = None;
    if fmod_bank.is_none() || args.default_bank {
        // A pack car's params come from its pack, a spec car's from its core.
        let params = match (&args.pack_car.pack, &args.pack_car.model, &args.pack_car.spec) {
            (Some(pack), Some(model), _) => {
                Some((model, rbr_sound::default_bank::EngineParams::for_pack_model(pack, model)))
            }
            (None, Some(model), Some(spec)) => {
                Some((model, rbr_sound::default_bank::EngineParams::for_spec_file(spec)))
            }
            _ => None,
        };
        if let Some((model, params)) = params {
            match params {
                Ok(params) => match rbr_sound::default_bank::car(&params) {
                    Ok(car) => {
                        eprintln!("viewer: sound: default engine bank ({} {params:?})", model.display());
                        default_fmod = Some(car);
                    }
                    Err(e) => eprintln!("viewer: sound: no default engine bank: {e}"),
                },
                Err(e) => eprintln!("viewer: sound: no default engine bank: {e}"),
            }
        }
    }
    // The default bank plays instead of the car's own FMOD bank when forced.
    let fmod_bank = if default_fmod.is_some() { None } else { fmod_bank };
    args.ffb.rotation = args.ffb.rotation_for(args.car_lock);
    if let Some(dir) = &args.perf_log {
        if let Err(e) = rbr_render::perf_log::start(dir) {
            eprintln!("viewer: performance log in {}: {e}", dir.display());
        }
    }
    if args.headless {
        return serve::run_headless(args, data);
    }
    let edit = edit::Editor::open(&args, &data)?;
    let result = match (&args.video, &args.screenshot) {
        (Some(path), _) => {
            let mut scene = scene::load(&args, &data, &mut |_| {})?;
            video::render(&mut scene, &args, &data, fmod_bank.as_deref(), default_fmod, path).map_err(|e| e.to_string())
        }
        (None, Some(path)) => {
            let mut scene = scene::load(&args, &data, &mut |_| {})?;
            screenshot::screenshot(&mut scene, &args, path).map_err(|e| e.to_string())
        }
        (None, None) => window::run_window(args, data, fmod_bank, default_fmod, edit),
    };
    rbr_render::perf_log::finish();
    result
}

/// The live drive's sound (`--no-sound` turns it off): the car's FMOD bank when the community car has one, and the
/// `--grind-sound`; the rain or snow the scene's (`Scene::precipitation`). With `offline`'s sample rate no device
/// plays it (`--video`).
fn start_sound(
    args: &args::Args,
    data: &Data,
    fmod_bank: Option<&Path>,
    default_bank: Option<rbr_sound::fmod::FmodCar>,
    precipitation: Option<rbr_render::particles::Precipitation>,
    offline: Option<u32>,
) -> Option<rbr_render::sound::Player> {
    match (&args.live, &args.car) {
        (Some(_), Some(car)) if args.sound => {
            // The weather daemon's amounts (50 light, 100 heavy); snow plays no rain.
            let amount = precipitation.map_or(0.0, |p| p.intensity * 100.0);
            let rain = if precipitation.is_some_and(|p| p.snow) { 0.0 } else { amount };
            let sky = rbr_render::sound::Sky { rain, precipitation: amount, ..Default::default() };
            let mut player =
                rbr_render::sound::start(data, car, args.volume, sky, args.codriver, args.volumes, offline);
            if let Some(player) = &mut player {
                player.listen(args.spatial);
                player.set_cabin(args.cabin_sound);
                player.set_intercom(args.intercom);
            }
            if let (Some(player), Some(choice), Some(stage), Some(live)) =
                (&mut player, &args.codriver_mod, &args.stage, &args.live)
            {
                // The distance the standalone's markers call at (the launcher's setting).
                rbr_render::sound::use_codriver(player, data, stage, choice, args::callout_time(live));
            }
            if let (Some(player), Some(spec)) = (&mut player, &args.pack_car.spec) {
                player.set_synchro(rbr_sound::car::synchro(spec));
                player.set_engine(rbr_sound::default_bank::EngineParams::for_spec_file(spec).ok());
            }
            let volumes = args.pack_car.volumes.unwrap_or_default();
            if let (Some(player), Some(mut car)) = (&mut player, default_bank) {
                car.set_volumes(volumes);
                player.use_fmod(car);
            } else if let (Some(player), Some(path)) = (&mut player, fmod_bank) {
                rbr_render::sound::use_fmod(player, path, volumes);
            }
            if let (Some(player), Some(path)) = (&mut player, &args.grind_sound) {
                match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| rbr_render::sound::Wave::decode(&b)) {
                    Ok(wave) => player.set_grind(wave),
                    Err(e) => eprintln!("viewer: {}: {e}", path.display()),
                }
            }
            player
        }
        _ => None,
    }
}
