//! The launcher (ReRBR's): one window to pick a car, map, environment, resolution and field of view, and Start.
//! It derives the stage variant and render wetness from the 1.02 season table, then runs the viewer with
//! `rbr-standalone --live --boot`. The viewer and `rbr-standalone` run as child processes.
//!
//! ```text
//! rerbr [--data DIR] [--viewer PATH] [--standalone PATH] [--list] [--command]
//!     [--screenshot DIR [--screenshot-damage FILE]]
//! ```
//!
//! The game comes from the sources the Settings page lists (`sources`, `sources.ini` in the player's folder): RBR or
//! RallySimFans installs read in place, and the retail DVD imported once; the first one's game data, NGP's physics,
//! and its plugins and community content when it has them (a RallySimFans install has both), the others read after
//! it. Without a list the window asks for a source, offering the first usual install place with NGP
//! (`install::detect`). `--data` (or `RBR_DATA`) and `RBR_PATCH` override the game data and 1.02 patch files, the
//! Settings page's Advanced field its NGP archive; the viewer and `rbr-standalone` get the game folder as `RBR_DATA`,
//! `RBR_PATCH` and `RBR_RSF`, the viewer the other sources' as `RBR_DATA_LAYERS`.
//!
//! `--command` prints the viewer command Start runs with the saved selection (`RBR_DATA=` and `RBR_PATCH=`, the
//! program, then one argument a line) and exits, for starting it unattended. `--list`, `--command` and `--screenshot`
//! never write the settings file.
//!
//! Good, random and bad are the game's weather presets, and the Drive page's Environment offers one entry per season
//! row of the map besides (the game's own weathers for the stage, exactly as authored; a saved row that is not the
//! map's falls back to good). Random draws the season row and the road wear as the game's `E74_FindBest` does, from
//! the CRT's `rand()` stream seeded with the time when the launcher starts (the game seeds it
//! at its start too; the menus' own `rand()` calls between are not modelled, ours); the Drive page shows the next
//! draw, and each Start takes it. A preset chooses the stage variant and dry, damp or wet render
//! folder; map 68's one row is in neither list, so the original stops at its int3 for good and bad; ours gives it that row. Road wetness overrides the row's (the
//! viewer's road, the auto tyre and `rbr-standalone --wetness` follow); road wear is the `.mat` road wear and ground
//! textures, chosen for any weather where the stage's wears differ (`stage_wear`; random draws it unless one is
//! chosen); the time of day is ours, not the stage's baked light; fog is ours over the stage (`viewer --fog`). The
//! viewer draws the row's weather from its words (`viewer --sky`). Road wear defaults to the game's (new, or the
//! random draw), and the tyre
//! defaults to `E74_WeatherKind` for the map surface and derived wetness. `--list` prints the startable map count and
//! any unavailable-map reasons without opening a window. The field of view is the horizontal one of the in-car views and
//! the free-fly camera (`viewer --fov`), 30 to 120 degrees, default 50; `viewer --chase-fov` sets the chase view's, default 65. The viewer keeps
//! the view last chosen and each car's camera nudges in the settings file's `[camera]` section (`viewer --cameras`,
//! `rbr_render::camera_prefs`); the launcher carries that section over when it writes the file, and the Cameras row's
//! "Reset this car's cameras" drops the selected car's nudges. The sound volume
//! (`viewer --volume`) is linear, 0 to 4, default 1 (the game's); Positional sound (`viewer --spatial`, experimental, off by
//! default) plays the car's sounds from their places on it and Rally sound (`viewer --cabin-sound`, likewise) as real cars were
//! recorded, in drives and in replays; Over the intercom (`viewer --intercom`, off by default) gives the co-driver the
//! helmets' narrow voice. The Co-driver dropdown turns the pace notes off
//! (`viewer --no-codriver`); the sound's rain is the viewer's, by the row's section (`--sky`). The co-driver voice,
//! call style, distance calls and stage notes come from a co-driver pack copied into the player's folder
//! (`codriver_packs`: `codrivers/` and `notes/`, `launcher --import-codriver SRC`) or from the RallySimFans
//! install's Pacenote plugin and MyPacenotes, read in place; without either the built-in pack plays (the viewer's
//! default, `rbr_sound::custom_codriver::Choice::resolve`); 1.02's voice is gone. The
//! launcher plays the
//! service park's ambience, at the sound volume, while a championship is at a service stop (its page and the Setup
//! page; `rbr_sound::menu`), and nothing while the viewer runs. The game's music is not played (user decision).
//! The Ghost field races a ghost car in the quick race (`viewer --ghost`): off, the best one (`--best-ghost
//! ghosts/<physics id>/<class>/<road>/Best_<map:02>.ghc` of the player's folder, one per physics version, car class and
//! road, replaced when a finished drive beats it, as `BeginWrite` keeps the faster run; ours: the game keeps it in
//! memory and saves on request), or a saved `GhostCars/<name>_<map:02>.ghc` of the stage's map. The old
//! `GhostCars/Best_<map:02>.ghc` is no longer written and lists as a saved ghost.
//! The Graphics page's Quality section sets our lighting's detail and the renderer's additions
//! (`viewer --enhance`, `--reflections`, `--detail`, `--mirrors`, `--reflection-rate`, `--reflection-res`;
//! `graphics_page::Graphics`, one `launcher-settings.ini` key each), by hand or by preset; the free ones are always on.
//! The game's own quality settings are not offered: the stage's own meshes and textures always draw in full (user
//! decision).
//! The Time of day box draws a quick race's stage at a moment of the day on its rally's date (`viewer --sun`,
//! `start_time` in the settings): the sun, its light and shadows, dusk and night lit by the car's lamps; the viewer
//! gives the start board its clock (`rbr-standalone --start-time`). The moment is where the sun stands (`time_of_day`,
//! with the sun's path drawn under the box), golden hour by default (user decision), which the viewer finds on the
//! stage, where the sun reaches the road; As baked is the sun the stage was baked with, and a championship stage always
//! has it, with the season's start clock.
//! The Wipers box is the wiper switch at the start (`viewer --wipers`: off, intermittent, continuous, or auto by the
//! weather and the mud on the glass); the wiper key (I by default, in the Controls section) steps it while driving.
//! The headlight key (L by default) switches the headlights and tail lights off and on: on from the start in the
//! dark, off by day.
//! NGP uses the install's `physics.rbz`. Physical drives pack and spec cars without the archive, and retail slots from it.
//! The catalog includes spec cars, retail slots with NGP data (`catalog::ngp_cars`) and
//! every pack car, raced from its pack in slot 5 as RSF installs it; the
//! retail slot 5 is then left out (it is the RSF car last picked). The pack cars are the game folder's RSF cache
//! (`rsfdata/cache/cars.json`, with their group) and the cars downloaded from gvrc.de's NGP car packs
//! ("Download cars…" on the Settings page: `car_packs`, in `cars/` of the player's folder, listed in `cars.ini`);
//! a car RSF also has
//! is listed once, the added one. Cars without a
//! pack are listed as unavailable with the reason (also by `--list`); cars without their model folder use the retail
//! stand-in as their fallback. The stage records, personal bests and ghosts are kept in the game's files
//! under `NGP/` in the player's folder (`home`; `NGP/SavedGames/pfresult.rst`, `NGP/SavedGames/pf<name>.rbr`,
//! `NGP/GhostCars/`; ours: the game has no NGP convention and RSF keeps its records online). RSF ghosts (`.gch`
//! files) are not supported: every race offers the game's own ghosts above.
//! The Stage and Car fields' Browse… open the stage browser (`stage_browser`) and the car browser (`car_browser`) in
//! place of the page's body. The stage browser has collections (favourites, recent, all, each country with the 1.02
//! and the RallySimFans stages together, those that cannot start), the surface and length filters, sorting, a search
//! over every stage, and the stage's picture and weathers. The car browser has the classes newest to oldest (the 1.02
//! cars in theirs), a drive filter, a search and the car turning; a car that cannot start stays in its
//! class, greyed, with the reason. The stages and cars starred in them are one click away under the fields
//! (`favourite_maps`, `favourite_cars`); the Championship page's new-season car is chosen in the car browser too. The
//! last selection, the recent picks (`recent_cars`, `recent_maps`) and the favourites are kept in
//! `launcher-settings.ini` in the player's folder; a saved car not offered gives way to the most recent one that is.
//! The maps add the game folder's community stages (`rbr_formats::rsf`); one the launcher cannot start
//! (an encrypted one) stays listed with the reason. Until saved, the NGP field defaults to `$RBR_NGP_PHYSICS`.
//!
//! The tabs follow what the player wants to do (ours, after Content Manager): Drive (car and stage, conditions, race
//! options, the previews and Start), Circuit (laps on a circuit: `circuit_page`), Championship, School (the rally school's lessons in the Drive page's car), Car
//! setup, Replays (saved drives, playback and video export), Controls, Graphics (window, camera, HUD and pace
//! notes, the renderer's additions), Sound (volumes, the car's sound) and Settings (sources, advanced paths, about). The status line under
//! every page says what the install lacks (the programs, NGP's archive, a car NGP drives), with its fix
//! (`Form::readiness`); the Drive page says what else blocks Start (`Form::blocker`). The pages change only where a
//! field is shown: the settings file and the viewer command are those of the earlier pages
//! (`command::tests::the_viewer_command_follows_the_saved_settings`).
//!
//! The Controls page (`controls_page`) sets the live mode's bindings (`rbr_input::bindings`), the wheel, pedals and
//! shifter first, the keyboard's keys collapsed below: a device input (`rbr_input::devices`) and a
//! key for each driving action. Click a binding, then move a wheel axis or press a button, or press a key; Escape cancels.
//! The launcher opens on it when a gamepad is connected and nothing drives from one yet. They are kept in the same
//! file's `[controls]` section, saved on every change, and the viewer reads that file (`viewer --bindings`); the
//! viewer, not the launcher, reads the inputs while driving. How the player shifts (`rbr_input::shifter::Shifting`)
//! is set there too. Simplified: any gear at once with the game's clutch help, the automatic gears a switch. Realistic:
//! the gearbox the car's spec states, else the one the Drive page's Gearbox row picks (sequential until picked;
//! `[gearbox]` in the settings file), with no driver aids; the launcher passes it and the grind sample from
//! RBRControls' folder in the game folder (`command::shifter_args`).
//!
//! The menu's race options (`rbr_gameplay::race_options`): the Drive page's damage level, which also sets the
//! outside-assistance penalty, and the driver aids the Controls page's shifting gives, passed as `rbr-standalone --damage`,
//! `--auto-gears`, `--gear-guard`, `--neutral-lock` and `--clutch-help`.
//!
//! The Car setup page edits the car's setup for the map's surface (`setup_page`): the values the game's setup pages edit,
//! within the car's ranges and by its steps, with named setups in the game's format. A changed setup goes to
//! `rbr-standalone --setup`. `--screenshot DIR` draws the pages, and the Car setup page's areas, offscreen
//! to PNGs and exits.
//!
//! The Championship page (`championship_page`, model `rbr_season`) builds a rally or a season from a preset on any installed
//! stage and runs it stage by stage with the service park between stages, the AI field's times, the standings and the
//! trials between rallies; its stages run as the game's championship on the event's skill and damage
//! (`rbr-standalone --championship`) with the Controls page's aids. `--screenshot` also draws it, and with
//! `--screenshot-damage FILE` (`rbr-standalone --damage-out`) its service park on that car.

// No console window on Windows: stderr goes to the log file (`rbr_render::console`).
#![windows_subsystem = "windows"]

mod air;
mod archive;
mod browser;
mod browser_state;
mod btb;
mod capture;
mod car_browser;
mod car_packs;
mod car_skins;
mod car_sounds;
mod cars_page;
mod catalog;
mod championship_page;
mod circuit_page;
mod codriver_packs;
mod codriver_page;
mod command;
mod content;
mod content_pages;
mod controls_page;
mod crash;
mod data_folder;
mod dirt_page;
mod drive_page;
mod get_page;
mod ghosts;
mod graphics_page;
mod gvrc;
mod home;
mod install;
mod job;
mod kit;
mod ngp_dll;
mod ngp_fill;
mod ngp_install;
mod official;
mod pages;
mod physics;
mod preview;
mod replay_page;
mod responsive;
mod school_page;
mod screen_page;
mod settings;
mod settings_page;
mod setup_page;
mod sidebar;
mod simhub;
mod sound_page;
mod sources;
mod stage_browser;
mod stage_wear;
mod stages_page;
mod theme;
mod time_of_day;
mod times;
mod times_page;
mod update;
mod upscaler;
mod welcome;
mod window;

use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode};

use catalog::{Catalog, TyreChoice};
use controls_page::ControlsPage;
use ghosts::GhostChoice;
use pages::Page;
use rbr_formats::data::Data;
use rbr_formats::saves::SaveDir;
use rbr_gameplay::crt::CrtRand;
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::race_options::RaceOptions;
use rbr_gameplay::weather::Season;
use rbr_input::bindings::Bindings;
use rbr_render::glass::model::Switch;
use rbr_render::renderer::AntiAliasing;
use rbr_sound::menu::MenuPlayer;
use rbr_sound::mixer::Listening;
use school_page::SchoolPage;
use settings::{load, or_folder, read_settings, Gearboxes};
use setup_page::SetupPage;
use window::App;
use winit::event_loop::EventLoop;

/// A fresh empty scratch folder for a test, unique per `name` (with the process id): names stay distinct so
/// parallel tests never share one. It is removed when the calling thread ends: with the test, passed or failed.
#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> PathBuf {
    thread_local!(static MADE: std::cell::RefCell<Vec<job::Temp>> = const { std::cell::RefCell::new(Vec::new()) });
    let dir = std::env::temp_dir().join(format!("rbr-launcher-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    MADE.with_borrow_mut(|made| made.push(job::Temp(dir.clone())));
    dir
}

/// The tests' `Start`: the canned viewer and standalone, the scratch `settings` file, and the game folders.
#[cfg(test)]
pub(crate) fn test_start(settings: PathBuf, data: Option<PathBuf>, patch: Option<PathBuf>) -> Start {
    let (viewer, standalone) = (PathBuf::from("/bin/viewer"), PathBuf::from("/bin/rbr-standalone"));
    Start { viewer, standalone, settings, data, patch, physics: None, read_only: false }
}

const SETTINGS_FILE: &str = "launcher-settings.ini";
/// The flags that run without the window (and so without its page for a moved folder that is not there).
const GUI_LESS: [&str; 7] =
    ["--list", "--command", "--screenshot", "--download-ngp", "--download-cars", "--import-codriver", "--import-disc"];
/// The folder in the player's folder with NGP's own `SavedGames/` and `GhostCars/` (ours).
const NGP_RECORDS: &str = "NGP";
/// `--help`'s text.
const USAGE: &str = "usage: rerbr [OPTIONS]
Add your sources on the Settings page, or at the first start: RBR or RallySimFans installs (only read, first to last:
the first one's stage or car is used) or the retail DVD image (imported once). From them: the game data, NGP's
physics.rbz, and their plugins and community content (rsfdata/, Maps/<id>-<name>/, Cars/).
  --data DIR                the game data instead of the sources' (default $RBR_DATA; $RBR_PATCH: the 1.02
                            patch files)
  --viewer PATH             the viewer (default: next to the launcher)
  --standalone PATH         rbr-standalone (default: next to the launcher)
  --physics NAME            override the saved choice for this session with ngp or physical (the retired
                            experimental profiles are refused, naming the ngp-frozen build)
  --list                    print the startable maps and cars, the unavailable maps and cars, and what the install lacks, and exit
  --command                 print the viewer command Start runs with the saved selection (RBR_DATA= and RBR_PATCH=,
                            the program, one argument a line), and exit
  --screenshot DIR          draw the pages to PNGs in DIR, and exit
  --screenshot-size WxH     with --screenshot: the pictures' size in pixels (default 1280x760)
  --screenshot-only TEXT    with --screenshot: only the pictures with TEXT in their file name
  --screenshot-damage FILE  with --screenshot: also the service park on this damage file's car
  --import-disc ISO         import the retail DVD image ISO as a source (only read; what ReRBR uses is copied into
                            your files' sources folder), and exit
  --extract-test-data DISC PATCH OUT
                            write the test data (docs/development.md) to OUT (new or empty) from the disc and the
                            1.02 patch: OUT/retail-install for RBR_DATA and OUT/Main_group for RBR_PATCH, and exit
  --pack FOLDER MANIFEST OUT
                            pack the car or BTB stage in FOLDER as OUT/<id>-<version>.zip (docs/packs.md), and exit
  --download-ngp            download NGP 7.4.778 from gvrc.de and keep its NGP.dll and physics.rbz in your files'
                            NGP 7.4.778 folder (no game folder is changed), and exit
  --download-cars [NAME...] download the NGP cars NAME (part of a name from gvrc.de's list) from gvrc.de and add them
                            to the cars folder of your files, and exit; without names, print the list
  --import-codriver SRC     copy a co-driver download SRC (an extracted folder, a .zip/.7z archive, or a whole
                            RBR/RSF install to copy from, only read) into your files' codrivers/ and notes/, and exit
  -V, --version             print the version
  -h, --help                print this text
Your files (settings, saves, records, ghosts, setups, added cars) are kept in ~/Library/Application Support/ReRBR on
macOS, %APPDATA%\\ReRBR on Windows, $XDG_DATA_HOME/rerbr (default ~/.local/share/rerbr) on Linux, the folder Settings'
Change… moved them to, or $RERBR_HOME; the settings in launcher-settings.ini there. --list, --command and --screenshot
do not write it.
The Settings page's Advanced field overrides the sources' NGP physics.rbz; until saved it comes
from RBR_NGP_PHYSICS. RBR_RSF is an unsaved developer override: the game folder in use when set, for pairing
extracted retail data with sample community packs.";

/// The game's data and 1.02 patch files (`rbr_formats::data`), the other game folders read after them and the first
/// RallySimFans source (`sources`), the programs and the settings file.
struct Paths {
    data: PathBuf,
    patch: Option<PathBuf>,
    layers: Vec<PathBuf>,
    rsf: Option<PathBuf>,
    viewer: PathBuf,
    standalone: PathBuf,
    settings: PathBuf,
}

impl Paths {
    /// The game folder in use: `RBR_RSF` when set (an unsaved developer override pairing the game data with
    /// sample community packs), else the first RallySimFans source, else the game data folder (`--data` or `RBR_DATA`
    /// when overridden, the first source otherwise). The plugins and the RSF cars are read from it.
    pub(crate) fn game_root(&self) -> String {
        std::env::var("RBR_RSF")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| self.rsf.as_ref().unwrap_or(&self.data).display().to_string())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("launcher: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("rerbr {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--extract-test-data") => return sources::import::test_data_cli(&args[1..]),
        Some("--pack") => return official::cli(&args[1..]),
        _ => {}
    }
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let home = home::dir(&here);
    // A moved folder that is not there (its drive not connected) is not made anew: the window says so.
    let missing = data_folder::missing(&home);
    let gui = !args.iter().any(|a| GUI_LESS.contains(&a.as_str()));
    if let (Some(path), false) = (&missing, gui) {
        return Err(format!("your files' folder {} is not there", path.display()));
    }
    let _made = missing.is_none() && std::fs::create_dir_all(&home).is_ok();
    #[cfg(windows)]
    if _made {
        rbr_render::console::log_to(&home.join(rbr_render::console::LOG_FILE));
    }
    match args.first().map(String::as_str) {
        Some("--download-ngp") => return gvrc::ngp_cli(&home, &args[1..]),
        Some("--download-cars") => return gvrc::cars_cli(&home.join(car_packs::DIR), &args[1..]),
        Some("--import-codriver") => return codriver_packs::cli(&home, &args[1..]),
        Some("--import-disc") => return sources::import::cli(&home, &args[1..]),
        _ => {}
    }
    let (start, list, command, screenshot, rally_damage) = parse_args(std::env::args().skip(1), &here, &home)?;
    let settings = read_settings(&start.settings);
    if !list && !command && screenshot.is_none() {
        // A panic of the window's is shown at the next start (`crash`).
        crash::hook(home.join(home::LOGS));
        update::start(&here);
        if missing.is_none() {
            official::catalogue::read(home.clone());
        }
        // The window opens without a game too, to choose its folder.
        let mut form = match missing {
            Some(_) => None,
            None => load(&start, settings.clone()).map_err(|e| eprintln!("launcher: {e}")).ok(),
        };
        if let Some(form) = &mut form {
            form.crash.report = crash::last_crash(&home.join(home::LOGS));
        }
        let _joysticks = rbr_input::devices::Started::start();
        let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
        let mut app = App::new(start, form);
        if let Some(path) = missing {
            app.folder.missing(path);
        }
        return event_loop.run_app(&mut app).map_err(|e| e.to_string());
    }
    let mut form = match (load(&start, settings.clone()), &screenshot) {
        (Ok(form), _) => form,
        // Without a game, the page that asks for it.
        (Err(e), Some(dir)) => return App::new(start, None).screenshots(&e, dir),
        (Err(e), None) => return Err(e),
    };
    // Only the window writes the settings file.
    form.read_only = true;
    if list {
        let (catalog, season) = (&form.catalog, &form.season);
        println!("Startable maps: {}/{}", catalog.startable_maps(season).len(), catalog.maps.len());
        for map in &catalog.maps {
            match catalog.availability(season, map) {
                Ok(_) => println!("Startable: {}", catalog::map_label(map)),
                Err(reason) => println!("Unavailable: {} — {reason}", catalog::map_label(map)),
            }
        }
        form.log_missing_programs();
        if let Some(issue) = form.lacks() {
            println!("{}", issue.text);
        }
        for car in &catalog.cars {
            if let Some(reason) = car.unavailable() {
                println!("Unavailable car: {} — {reason}", catalog::car_label(car));
                continue;
            }
            println!("Startable car: {}", catalog::car_label(car));
            if let catalog::Physics::Spec(spec) = &car.physics {
                println!("Spec car: {} — {}", catalog::car_label(car), spec.display());
                continue;
            }
            if !matches!(car.physics, catalog::Physics::Pack(_)) {
                continue;
            }
            let model = car.model.as_ref().ok().and_then(|m| m.fallback.clone()).unwrap_or_default();
            if car.added {
                let pack = car.pack().map(|p| p.display().to_string()).unwrap_or_default();
                let model = if model.is_empty() { String::new() } else { format!(" — model: {model}") };
                println!("Added car: {} — {pack}{model}", catalog::car_label(car));
            } else if !model.is_empty() {
                println!("RSF car: {} — model: {model}", catalog::car_label(car));
            }
        }
        for pack in &form.owned_voices {
            match &pack.problem {
                Some(problem) => println!("Co-driver pack: {} — not ready: {problem}", pack.name),
                None => println!(
                    "Co-driver pack: {} — {} voices, {} call styles, {} range sets",
                    pack.name,
                    pack.voices.len(),
                    pack.styles.len(),
                    pack.ranges.len()
                ),
            }
        }
        for pack in &form.owned_notes {
            println!("Stage-note pack: {} — {} files", pack.name, pack.files);
        }
        return Ok(());
    }
    if command {
        // What Start runs with the saved selection, without starting it: the game's paths, the program, then one
        // argument a line.
        let mut rand = form.rand;
        let args = form.start_args(&mut rand).ok_or_else(|| format!("cannot start: {}", form.status))?;
        form.child_env().iter().for_each(|(key, value)| println!("{key}={}", value.display()));
        println!("{}", form.paths.viewer.display());
        args.iter().for_each(|a| println!("{a}"));
        return Ok(());
    }
    if let Some(dir) = screenshot {
        capture::pages(&mut form, &dir, rally_damage)?;
    }
    Ok(())
}

/// The programs, the settings file and the game's overrides of the sources: `--data` (or `RBR_DATA`) and
/// `RBR_PATCH`.
#[derive(Clone)]
struct Start {
    viewer: PathBuf,
    standalone: PathBuf,
    settings: PathBuf,
    data: Option<PathBuf>,
    patch: Option<PathBuf>,
    /// `--physics NAME`: the session's physics over the saved choice (unsaved).
    physics: Option<physics::PhysicsProfile>,
    /// `--list`, `--command` and `--screenshot`: nothing is written for the form (`ngp_fill`).
    read_only: bool,
}

/// The start, `--list`, `--command`, `--screenshot` and `--screenshot-damage`.
type Parsed = (Start, bool, bool, Option<PathBuf>, Option<PathBuf>);

/// The programs default to `here`'s, the settings file is `home`'s (`home::dir`).
fn parse_args(mut args: impl Iterator<Item = String>, here: &Path, home: &Path) -> Result<Parsed, String> {
    let env = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut data = env("RBR_DATA");
    let exe = |name| here.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let mut viewer = exe("viewer");
    let mut standalone = exe("rbr-standalone");
    let (mut list, mut command) = (false, false);
    let mut screenshot = None;
    let mut rally_damage = None;
    let mut physics = None;
    while let Some(flag) = args.next() {
        if flag == "--help" || flag == "-h" {
            println!("{USAGE}");
            std::process::exit(0);
        }
        if flag == "--list" || flag == "--command" {
            list |= flag == "--list";
            command |= flag == "--command";
            continue;
        }
        let value = PathBuf::from(args.next().ok_or(format!("{flag} needs a value"))?);
        match flag.as_str() {
            "--data" => data = Some(value),
            "--viewer" => viewer = value,
            "--standalone" => standalone = value,
            "--screenshot" => screenshot = Some(value),
            "--screenshot-damage" => rally_damage = Some(value),
            "--screenshot-only" => capture::set_only(value.to_string_lossy().into_owned()),
            "--screenshot-size" => {
                let text = value.to_string_lossy();
                let size = text.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                capture::set_size(size.ok_or(format!("--screenshot-size {text}: WIDTHxHEIGHT"))?);
            }
            "--physics" => {
                let name = value.to_string_lossy();
                if rbr_recording::physics::is_retired(&name) {
                    return Err(format!(
                        "--physics {name}: the experimental profiles were retired; use --physics physical, or the ngp-frozen build to run {name}"
                    ));
                }
                let wrong = || format!("--physics {name}: ngp or physical");
                physics = Some(physics::PhysicsProfile::from_flag(&name).ok_or_else(wrong)?);
            }
            _ => return Err(format!("unknown argument {flag}\n{USAGE}")),
        }
    }
    let settings = home.join(SETTINGS_FILE);
    let start = Start {
        viewer,
        standalone,
        settings,
        data,
        patch: env("RBR_PATCH"),
        physics,
        read_only: list || command || screenshot.is_some(),
    };
    Ok((start, list, command, screenshot, rally_damage))
}

/// The selection and the started viewer.
struct Form {
    catalog: Catalog,
    paths: Paths,
    data: Data,
    season: Season,
    page: Page,
    /// The page each sidebar group was last on ([`pages::Section::ALL`]'s order): its shortcut opens it again.
    last_pages: [Page; 3],
    /// The page Car setup was opened from, for its back link ([`Form::open_setup`]).
    setup_from: Page,
    /// The car Car setup shows when opened from the Cars page ([`Form::open_car_setup`]), else the selected car's.
    setup_car: Option<usize>,
    /// The Get more modal open over the Cars, Stages or Co-drivers page.
    get_more: Option<get_page::GetMore>,
    /// The pack open in its own view over Get more.
    pack_view: Option<official::gallery::View>,
    /// The packs picked on the first start's step three, by id; none before the player changes what it starts with.
    picked_packs: Option<Vec<String>>,
    /// Content > Cars and Content > Stages.
    cars_page: cars_page::CarsPage,
    stages_page: stages_page::StagesPage,
    setup: SetupPage,
    /// The Championship tab (ours).
    championship: championship_page::ChampionshipPage,
    school: SchoolPage,
    /// The Drive page's stage and car previews.
    previews: preview::Previews,
    car: usize,
    map: usize,
    /// The car and stage browsers, the recent picks (car names, map numbers) and the starred ones (car names and map
    /// numbers, in the order starred).
    car_browser: car_browser::CarBrowser,
    stage_browser: stage_browser::StageBrowser,
    /// The circuit browser (the Circuit page's Browse…): the circuits and the stages that look like one.
    circuit_browser: stage_browser::StageBrowser,
    replays: replay_page::Replays,
    times: times_page::TimesPage,
    recent_cars: Vec<String>,
    recent_maps: Vec<u32>,
    favourite_cars: Vec<String>,
    favourite_maps: Vec<u32>,
    /// The skin chosen for each car (`car_skins`), and the skin import running or its result.
    skins: car_skins::Skins,
    /// The tyre set picked for each car (`classic_cars`, `pro_cars`).
    car_tyres: settings::CarTyres,
    /// Each car's gearbox for realistic shifting (`[gearbox]`).
    gearboxes: Gearboxes,
    /// The Settings page's UDP telemetry field (`[telemetry]`'s `udp`, `rbr-standalone --telemetry-udp`): sent only
    /// when `settings::udp_address` reads it, empty for off.
    telemetry_udp: String,
    /// Its SimHub field (`simhub`, `rbr-standalone --simhub`), likewise.
    simhub: String,
    /// The weather preset, the damage level and the driver aids.
    options: RaceOptions,
    /// The random weather's `rand()` stream (`srand(time)` at the launcher's start).
    rand: CrtRand,
    /// The Drive page's specific season row (its `TrackSettings.ini` section); none for the preset in `options`.
    weather_row: Option<String>,
    /// The road wetness over the weather row's (`rbr-standalone --wetness`); none takes it from the weather.
    wetness: Option<u32>,
    /// Our fog over the stage (`viewer --fog`); none takes it from the weather.
    fog: Option<settings::Fog>,
    /// Our cloud cover and our rain or snow over the stage (`viewer --clouds`, `--precipitation`); none takes them
    /// from the weather.
    clouds: Option<settings::Clouds>,
    precipitation: Option<settings::Rain>,
    /// Whether the Drive page shows the Custom weather's own controls.
    weather_adjust: bool,
    /// The road wear chosen (0 new, 1 normal, 2 worn), applied where the stage offers it (`stage_wear`); none takes
    /// the game's: drawn by the random weather, else new.
    wear: Option<u32>,
    /// Each stage's offered wears (`stage_wear::offered`), read once.
    stage_wears: std::cell::RefCell<std::collections::HashMap<String, Vec<u32>>>,
    tyre: TyreChoice,
    /// What the physical car's tyres start at (`rbr-standalone --tyre-temp`).
    tyre_start: settings::TyreStart,
    /// The air's temperature chosen for the physical car, °C (`rbr-standalone --air-temp`); none is the stage's own
    /// ([`Form::air_temp`]).
    air: Option<i32>,
    gravel_setup_maps: Vec<u32>,
    size: (u32, u32),
    sizes: Vec<(u32, u32)>,
    /// Every view's horizontal field of view, degrees.
    fov: f32,
    /// The chase view's horizontal field of view, degrees.
    chase_fov: f32,
    /// The cockpit view's choices (`[camera]`: the head, the driver's arms, the co-driver and the car's wheel,
    /// `rbr_render::camera_prefs::Cockpit`), written when changed: the viewer owns the section.
    cockpit: rbr_render::camera_prefs::Cockpit,
    /// The sound volume, linear (`viewer --volume`).
    volume: f32,
    /// The sound group volumes, linear (`viewer --volumes E,C,F,T`).
    engine_volume: f32,
    codriver_volume: f32,
    effects_volume: f32,
    tyres_volume: f32,
    /// The car's sounds at their places on it, for speakers or headphones (`viewer --spatial`, experimental).
    spatial_sound: Option<Listening>,
    /// The car sounds as a rally cabin (`viewer --cabin-sound`, experimental).
    cabin_sound: bool,
    /// The co-driver speaks over the helmets' intercom (`viewer --intercom`).
    intercom: bool,
    /// The co-driver calls the pace notes.
    codriver: bool,
    /// The co-driver mod: the active Pacenote plugin (the chosen local pack, else the game folder's; none
    /// without either), the voice chosen (none: the plugin's), the style and
    /// range set, and the stage's MyPacenotes notes.
    codriver_mods: Option<command::CodriverMods>,
    /// The locally owned voice pack (`codriver_packs::VOICES_DIR`), or the game folder's plugin when unset.
    codriver_pack: Option<String>,
    /// The built-in co-driver pack's install record (`Settings::builtin_pack`: set at load, saved with the settings).
    builtin_pack: Option<String>,
    /// The note files of every notes source (the owned packs, then the game folder's MyPacenotes), re-read by
    /// `rescan_codrivers`: the stage's notes are picked among them.
    note_sources: Vec<codriver_packs::NoteSource>,
    /// Whether the game folder holds a Pacenote plugin (offered as a source); refreshed by the rescans, never drawn.
    rsf_plugin: bool,
    /// The game folder's plugin voices, re-read by `rescan_codrivers`: the Co-driver dropdown lists them beside
    /// the owned packs' (no directory reads while drawing).
    rsf_voices: Vec<String>,
    /// Every source's voice folders by language, calls and person (`codriver_packs::choices`), re-read by
    /// `rescan_codrivers`: the Co-driver, Calls and Voice rows list them.
    codriver_choices: Vec<codriver_packs::Choice>,
    /// The catalogue's packs Get more lists first, by title: the ones a "Not added yet" entry named.
    codriver_focus: Vec<&'static str>,
    /// Whether the active plugin's listed styles actually say different things, re-read by `rescan_codrivers`:
    /// with one distinct result the row hides (the voice decides the words).
    codriver_styles_differ: bool,
    /// What the co-driver says on the cached map; recomputed when the map, the notes sources, the co-driver switch
    /// or voice, or an import changes it, never per draw.
    cached_notes_map: u32,
    notes_summary: codriver_packs::NotesSummary,
    cached_notes_dirty: bool,
    /// The owned packs, re-read by `rescan_codrivers`.
    owned_voices: Vec<codriver_packs::VoicePack>,
    owned_notes: Vec<codriver_packs::NotePack>,
    /// The last pack removal's error (`codriver_packs`).
    codriver_status: Option<Result<String, String>>,
    /// The shared Add (`content`): its run, its notice and the recent downloads.
    content: content::Add,
    codriver_voice: Option<String>,
    codriver_style: String,
    /// The quick race's ghost car.
    ghost: GhostChoice,
    /// The menus' sound, once something has played (`None` without an audio device).
    menu_sound: Option<Option<MenuPlayer>>,
    /// The HUD shown, its speed unit, and the FPS counter.
    hud: graphics_page::HudChoice,
    /// The Quality section's choices.
    graphics: graphics_page::Graphics,
    /// True when none of the Quality keys were set in `launcher-settings.ini`, so the first adapter seen
    /// (`Gfx::new`) can pick an adapter-appropriate starting preset ([`graphics_page::Quality::for_device`]).
    graphics_defaulted: bool,
    /// The render scale, percent ([`graphics_page::RENDER_SCALES`]).
    render_scale: u32,
    /// The frame's anti-aliasing (`viewer --anti-aliasing`): the temporal anti-aliasing, or one sample a pixel at
    /// 100% (`graphics_page::RENDER_CHOICES`). Below 100% always the former; the Quality presets leave it as it is.
    anti_aliasing: AntiAliasing,
    /// The car's and the stage's textures upscaled (`viewer --upscale-textures`), when [`Form::upscaler`].
    upscale_textures: bool,
    /// Whether the upscaler is installed ([`rbr_render::upscale::Upscaler::find`]), looked for at the start and after
    /// its download.
    upscaler: bool,
    /// "Download upscaler…" ([`upscaler`]).
    upscaler_download: upscaler::Download,
    /// The upscaled textures' folder: its packing, its size and "Clear…" ([`upscaler`]).
    upscaler_cache: upscaler::Cache,
    /// How the driving window presents its frames (`viewer --present`).
    present: rbr_render::present::Present,
    /// The driving window's frames a second at most (`viewer --max-fps`; 0: none), one of
    /// [`graphics_page::FRAME_CAPS`].
    max_fps: u32,
    /// The driving window fills the monitor (`viewer --fullscreen`); `size` applies when off.
    fullscreen: bool,
    /// Fullscreen's resolution (`viewer --resolution`), one of [`graphics_page::fullscreen_sizes`]; none: native.
    fullscreen_size: Option<(u32, u32)>,
    /// Triple screens (`viewer --triple`); the field of view is the centre screen's.
    triple: bool,
    /// Each screen's diagonal (inches), frame (millimetres) and eye distance (centimetres).
    triple_diagonal: f32,
    triple_bezel: f32,
    triple_distance: f32,
    /// The side screens' turn, degrees; none faces them at the eye (`viewer --triple`'s `auto`).
    triple_angle: Option<f32>,
    /// The three monitors' names (left, centre, right, `viewer --triple-monitors`); none: one wide display.
    triple_monitors: Option<[String; 3]>,
    /// One curved panel (`viewer --curved`); off for a flat screen. Triple wins when both are on.
    curved: bool,
    /// The panel's diagonal (inches), curve radius (mm) and distance (cm): the flat screen shares the two it has.
    screen_diagonal: f32,
    screen_radius: f32,
    screen_distance: f32,
    /// The aspect ratio the field-of-view math uses instead of the pixels' (`screen_page`); none: Auto.
    screen_aspect: Option<(u32, u32)>,
    /// The distance sliders' units (`screen_page`); stored centimetres either way.
    screen_units: screen_page::ScreenUnits,
    /// The in-car views' field of view follows the screen (`screen_page`, `fov_from_screen`); else `fov`.
    fov_from_screen: bool,
    /// The monitor names winit sees now, for the Displays dropdowns (never saved).
    monitors: Vec<String>,
    /// The current monitor's size, for the true field of view (never saved).
    monitor: Option<(u32, u32)>,
    /// The driving window shows the highlights past an HDR display's SDR white (`viewer --hdr`).
    hdr: bool,
    /// HDR10's and scRGB's paper white and peak, cd/m2 (`viewer --hdr-paper-white`, `--hdr-peak`; 0: the display's,
    /// else HDR10's reference), one of [`graphics_page::HDR_PAPER_WHITES`] and [`graphics_page::HDR_PEAKS`].
    hdr_paper_white: u32,
    hdr_peak: u32,
    /// The viewer writes a performance log to the player's `logs` folder (`viewer --perf-log`).
    perf_log: bool,
    /// The installed ReRBR packs, as of the load or the last car removed.
    packs: Vec<official::Manifest>,
    /// The Custom weather's start time (`viewer --clock`).
    start_time: time_of_day::StartTime,
    /// The wiper switch at the start (`viewer --wipers`).
    wipers: Switch,
    /// The Circuit page's choices and the best laps it shows.
    circuit: circuit_page::CircuitPage,
    /// The content sources (`sources.ini`; none before any is set, as with `--data` alone).
    sources: Option<sources::List>,
    /// Disc-less mode (phase 7): the list has no source, the player folder is the game folder.
    no_install: bool,
    /// The first game folder, and the first NGP `physics.rbz` of the sources.
    folder: install::Folder,
    /// The Sources list's import and messages (`sources::ui`).
    sources_ui: sources::ui::Panel,
    /// The DiRT Rally picker (`dirt_page`).
    dirt: dirt_page::Picker,
    /// "Download cars…" and the added cars (`car_packs`).
    adding: car_packs::Adding,
    /// The Settings page's downloads from gvrc.de: NGP and cars (`gvrc`).
    downloads: gvrc::Downloads,
    /// Set when the sources changed: the window loads the form again.
    reload: bool,
    /// Set by Settings' Change… of the files' folder: the window asks for it (`data_folder`).
    change_folder: bool,
    /// NGP's `physics.rbz` field (empty: the first source's with NGP).
    ngp_physics: String,
    /// Selected DLL override, or a link to the installed plugin.
    ngp_dll: ngp_dll::Choice,
    /// The archive's NGP revision (none: not NGP's), its name (`install::ngp_label`), and the car numbers it has NGP
    /// cars in (`catalog::ngp_cars`).
    ngp_revision: Option<u32>,
    /// Why NGP 7 can't drive ([`Form::find_ngp_problem`]), as last looked: with one the drives run our own physics.
    ngp_problem: Option<String>,
    ngp_label: String,
    ngp_cars: Vec<u32>,
    marker: MarkerSettings,
    child: Option<Child>,
    /// The viewer's log, and the report of a run that failed.
    crash: crash::Watch,
    /// The newer release's popup and its install.
    update: update::Updater,
    status: String,
    /// Why the car started plays another sound than asked for ([`catalog::with_player_sound`]), until the viewer exits.
    sound_problem: Option<String>,
    bindings: Bindings,
    /// The wheel's force feedback in live mode (the settings file's `[ffb]` section).
    ffb: rbr_input::ffb::Options,
    /// Each car's own force-feedback sensitivity (the settings file's `[ffb_cars]` section).
    ffb_cars: rbr_input::ffb::CarSensitivity,
    /// Each car's steering load per surface (the settings file's `[ffb_load]` section).
    ffb_load: rbr_input::ffb::Loads,
    /// NGP's `headGasketDurability` for every drive (1 leaves the engine as it is).
    head_gasket: i32,
    /// The physics for every drive (`rbr-standalone --physics`), as saved.
    physics: physics::PhysicsProfile,
    /// `rerbr --physics`: the session's physics over the saved one (never saved).
    session_physics: Option<physics::PhysicsProfile>,
    controls: ControlsPage,
    /// Never writes the settings file (`--command`, `--screenshot`).
    read_only: bool,
}

impl Form {
    /// Fills the stage browser with the maps and their availability.
    fn list_maps(&mut self) {
        let catalog = &self.catalog;
        let rows = (catalog.maps.iter().enumerate())
            .map(|(i, map)| stage_browser::StageRow::new(i, map, catalog.availability(&self.season, map).err()))
            .collect();
        self.stage_browser.set_rows(rows);
        self.list_stages_page();
        self.list_circuits();
    }

    /// Offers the cars NGP's archive drives, keeping the selected ones when they are still there, and fills the car
    /// list and NGP's name.
    fn list_cars(&mut self) {
        let archive = self.ngp_archive();
        self.ngp_revision = install::ngp_revision(Path::new(&archive));
        self.ngp_label = install::ngp_label(self.ngp_revision);
        self.ngp_problem = self.find_ngp_problem();
        self.ngp_cars = catalog::ngp_cars(Path::new(&archive));
        let name = self.car().map(|c| c.name.clone());
        self.catalog.offer(&self.ngp_cars);
        self.car = settings::pick_car(&self.catalog.cars, name.iter().chain(&self.recent_cars));
        let rows: Vec<_> =
            self.catalog.cars.iter().enumerate().map(|(i, car)| car_browser::CarRow::new(i, car)).collect();
        self.cars_page.browser.set_rows(rows.clone());
        self.car_browser.set_rows(rows);
    }

    /// The selected car, none when NGP drives none.
    fn car(&self) -> Option<&catalog::Car> {
        self.catalog.cars.get(self.car)
    }

    /// The physics the drives run: the session's `--physics`, else the saved choice where NGP 7 can drive, else our own;
    /// on the car's tyre set. A lesson's verdict is for the Pro tyres, and a season keeps the set it started on.
    fn drive_physics(&self) -> physics::PhysicsProfile {
        let ours = physics::PhysicsProfile::Physical;
        let season = self.championship.run.as_ref().map(|r| &r.event.physics);
        let set = match (self.page, season) {
            (pages::Page::School, _) => settings::TyreSet::Pro,
            (pages::Page::Championship, Some(season)) => physics::PhysicsProfile::season_tyres(season),
            _ => self.car().map_or_else(Default::default, |car| self.car_tyres.of(car)),
        };
        self.session_physics.unwrap_or(if self.ngp_problem.is_none() { self.physics } else { ours }).with_tyres(set)
    }

    /// Why NGP 7 can't drive: it is not installed, or what is wrong with its DLL.
    fn find_ngp_problem(&self) -> Option<String> {
        match self.ngp_revision {
            None => Some("Not installed.".into()),
            Some(_) => self.ngp_dll.problem(&self.data, &self.game_root()),
        }
    }

    /// NGP's `physics.rbz`: the field's, else the first source's with NGP.
    fn ngp_archive(&self) -> String {
        or_folder(Some(&self.ngp_physics), &self.folder.ngp_physics)
    }

    /// The game folder in use: the viewer and `rbr-standalone` read the game, its plugins and its community
    /// content from it.
    fn game_root(&self) -> String {
        self.paths.game_root()
    }

    /// The viewer's and `rbr-standalone`'s game (`rbr_formats::data::Data::from_env`): the game folder in use
    /// (`RBR_DATA`), the 1.02 patch (`RBR_PATCH`), the other sources' game folders (`RBR_DATA_LAYERS`, when there are
    /// any; the viewer reads them, the physics boot only the game folder), its plugins and community content
    /// (`RBR_RSF`), and the NGP DLL (`RBR_NGP_DLL`).
    fn child_env(&self) -> Vec<(&'static str, PathBuf)> {
        let patch = self.paths.patch.clone().map(|p| ("RBR_PATCH", p));
        let layers = std::env::join_paths(&self.paths.layers).ok().filter(|l| !l.is_empty());
        let layers = layers.map(|l| (rbr_formats::data::LAYERS_ENV, PathBuf::from(l)));
        let root = self.game_root();
        let dll = self.ngp_dll.resolved(&self.data, &root).map(|p| ("RBR_NGP_DLL", p));
        [("RBR_DATA", self.paths.data.clone())]
            .into_iter()
            .chain(patch)
            .chain(layers)
            .chain([("RBR_RSF", PathBuf::from(root))])
            .chain(dll)
            .collect()
    }

    /// The player's folder (`home`), where the settings and the saved setups are.
    fn here(&self) -> PathBuf {
        self.paths.settings.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// The viewer's performance logs' folder (`home::LOGS`).
    fn logs_dir(&self) -> PathBuf {
        self.here().join(home::LOGS)
    }

    /// The added cars' folder (`car_packs`).
    fn cars_dir(&self) -> PathBuf {
        self.here().join(car_packs::DIR)
    }

    /// The spec cars' folder (`catalog::VEHICLES`): one folder per car.
    fn vehicles_dir(&self) -> PathBuf {
        self.here().join(catalog::VEHICLES)
    }

    /// Where the stage records, personal bests and ghosts are: the player's folder's `NGP/` (ours), apart from the
    /// 1.02 ones earlier versions kept beside it.
    fn records(&self) -> PathBuf {
        self.here().join(NGP_RECORDS)
    }

    /// The save files of the physics a drive steps: NGP's `SavedGames`, another physics' own folder in it, where
    /// `rbr-standalone --saves` keeps its stage records, personal bests and circuit laps (`SaveDir::physics`).
    fn physics_saves(&self) -> SaveDir {
        let (saves, id) = (SaveDir::new(&self.records()), self.drive_physics().id());
        if id.is_ngp() {
            saves
        } else {
            saves.physics(&id.line().text())
        }
    }

    /// Points the Setup page at the selected car and its setup surface.
    fn select_setup(&mut self) {
        self.select_setup_of(self.car);
    }

    /// Points the Setup page at the catalog's car `index` and its setup surface.
    fn select_setup_of(&mut self, index: usize) {
        let surface = setup_page::SURFACES[self.car_surface() as usize];
        let here = self.here();
        let archive = self.ngp_archive();
        let root = PathBuf::from(self.game_root());
        if let Some(car) = self.catalog.cars.get(index) {
            let physical = self.drive_physics().is_physical();
            self.setup.select(&here, &root, car, Path::new(&archive), surface, physical);
        }
    }
}
