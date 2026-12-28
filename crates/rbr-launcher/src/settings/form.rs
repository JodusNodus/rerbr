//! Building the launcher's form from the settings file ([`load`]).
use std::path::{Path, PathBuf};

use rbr_formats::data::Data;
use rbr_gameplay::crt::CrtRand;
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::race_options::{DriverAids, RaceOptions};
use rbr_gameplay::weather::{Preset, Season};
use rbr_render::coords;
use rbr_render::playback::CHASE_FOV_DEGREES;
use rbr_render::present::Present;
use rbr_render::renderer::AntiAliasing;
use rbr_sound::custom_codriver;

use crate::catalog::{self, Catalog, TyreChoice};
use crate::controls_page::ControlsPage;
use crate::graphics_page::{Graphics, DEFAULT_GRAPHICS};
use crate::hud_page::HudChoice;
use crate::pages::Page;
use crate::school_page::SchoolPage;
use crate::screen_page::{
    SCREEN_DIAGONAL_DEFAULT, SCREEN_DISTANCE_DEFAULT, SCREEN_RADIUS_DEFAULT, TRIPLE_BEZEL_DEFAULT,
    TRIPLE_DIAGONAL_DEFAULT, TRIPLE_DISTANCE_DEFAULT,
};
use crate::setup_page::SetupPage;
use crate::{install, official, preview, Form, Paths, Start};

use super::weather::WeatherChoice;
use super::{pick_car, Settings, DEFAULT_SIZE};
#[cfg(test)]
use crate::catalog::Car;

/// The settings file's settings (the defaults without one).
pub fn read_settings(path: &Path) -> Settings {
    std::fs::read(path).map(|t| Settings::parse(&String::from_utf8_lossy(&t))).unwrap_or_default()
}

/// The form for the game of `settings`: its sources (`sources.ini`, or the list `install_folder` gives), or
/// `start`'s overrides; or why there is none. The game folder is the first source's, the others are `Data`'s layers
/// in list order (`crate::sources`). With an empty list (phase 7) the game folder is a dedicated, otherwise-empty folder
/// inside the player folder (`<player folder>/game`, [`rbr_btb::player::GAME`]): `Data::new(<player folder>/game, None)`
/// and `--data`/`RBR_DATA` point at it, so the game's paths can never collide with the player's own `cars/` etc.
pub fn load(start: &Start, mut settings: Settings) -> Result<Form, String> {
    let player = start.settings.parent().unwrap_or(Path::new("")).to_path_buf();
    let sources = crate::sources::List::load(&player, &settings);
    let no_install = sources.as_ref().is_some_and(|l| l.sources.is_empty());
    // The dedicated no-install game folder, created if missing; never anything else in there.
    let game = player.join(rbr_btb::player::GAME);
    if no_install {
        std::fs::create_dir_all(&game).map_err(|e| format!("{}: {e}", game.display()))?;
    }
    let folders = sources.as_ref().map(crate::sources::List::game_folders).unwrap_or_default();
    let first = folders.first().map(|s| s.path.clone());
    // `--data` (or `RBR_DATA`) stands for the whole list.
    let listed = |s: &&crate::sources::Source| start.data.is_none().then(|| s.path.clone());
    let paths = Paths {
        data: start
            .data
            .clone()
            .or_else(|| first.clone())
            .or(no_install.then_some(game))
            .ok_or("no game: add a source on the Settings page (or --data)")?,
        patch: start.patch.clone().or_else(|| first.clone()),
        layers: folders.iter().skip(1).filter_map(listed).collect(),
        rsf: folders.iter().find(|s| s.kind == crate::sources::Kind::Rsf).and_then(listed),
        viewer: start.viewer.clone(),
        standalone: start.standalone.clone(),
        settings: start.settings.clone(),
    };
    // NGP's physics from the first game folder that has NGP's.
    let folder = install::Folder {
        game: first,
        ngp_physics: folders.iter().find_map(|s| install::Folder::read(&s.path.display().to_string()).ngp_physics),
    };
    // Unsaved, the NGP paths come from the environment; and NGP physics is on by default when its archive
    // is there.
    let env = |key| std::env::var(key).ok().filter(|v| !v.is_empty());
    settings.ngp_physics = settings.ngp_physics.or_else(|| env("RBR_NGP_PHYSICS"));
    settings.ngp_dll = settings.ngp_dll.or_else(|| env("RBR_NGP_DLL"));
    let here = paths.settings.parent().unwrap_or(Path::new(""));
    use_kept_ngp(&mut settings, here);
    // Each game folder in list order, then the player's own: the first that has a stage or car gives it.
    let labelled: Vec<(String, PathBuf)> = match start.data.is_some() || folders.is_empty() {
        true => vec![("Game data".to_owned(), paths.data.clone())],
        false => folders.iter().map(|s| (s.label(), s.path.clone())).collect(),
    };
    let mut catalog = Catalog::scan_sources(&labelled)?;
    catalog.hide_unlisted();
    let root = paths.game_root();
    catalog.set_community_stages(&labelled_roots(&labelled, &root));
    catalog.add_tracks_folder(&official::Kind::Stage.dir(here), official::SOURCE);
    catalog.add_tracks_folder(&here.join(rbr_btb::player::TRACKS), crate::sources::PLAYER);
    catalog.add_classic_stages(&here.join(rbr_btb::player::TRACKS));
    catalog.set_community_cars(&paths.data, &root, &here.join(crate::car_packs::DIR));
    // Before the scan lists them, the cars ReRBR installed get their NGP physics, and a copy whose pack is installed
    // goes; the read-only starts (`--list`, `--command`, `--screenshot`) write nothing.
    if !start.read_only {
        official::drop_replaced_copies(here);
        let errors = crate::ngp_fill::update(here, &pack_corpus(&catalog, here));
        errors.iter().for_each(|e| eprintln!("launcher: NGP physics for a car: {e}"));
    }
    catalog.add_vehicles(&here.join(crate::catalog::VEHICLES), &paths.data);
    catalog.add_pack_cars(&official::Kind::Car.dir(here), &paths.data);
    move_renamed_keys(&mut settings, &catalog.renamed);
    catalog.offer(&catalog::ngp_cars(Path::new(&or_folder(settings.ngp_physics.as_deref(), &folder.ngp_physics))));
    let packs = official::installed(here);
    let data = Data::new(&paths.data, paths.patch.clone()).with_layers(paths.layers.clone());
    let season = Season::load();
    // Without an install the form loads with an empty catalog (no maps, no cars): Start stays blocked by the
    // readiness reasons on the pages, as with any missing content. With an install, no maps is still an error.
    if catalog.maps.is_empty() && !no_install {
        return Err(format!("no maps in {}", paths.data.display()));
    }
    let startable = catalog.startable_maps(&season);
    eprintln!("launcher: {} cars, {}/{} maps startable", catalog.cars.len(), startable.len(), catalog.maps.len());
    let mut form = Form::new(catalog, &settings, paths, data, season, folder);
    form.sources = sources;
    form.no_install = no_install;
    form.packs = packs;
    Ok(Form { session_physics: start.physics, ..form })
}

/// The folders whose community stages are listed, with their names: the game folders in list order, the game folder
/// in use (`root`, `RBR_RSF` when set) in place of the first when it is not among them.
fn labelled_roots(labelled: &[(String, PathBuf)], root: &str) -> Vec<(String, PathBuf)> {
    let root = PathBuf::from(root.trim());
    let mut roots = labelled.to_vec();
    if !root.as_os_str().is_empty() && !roots.iter().any(|(_, p)| *p == root) {
        match roots.first_mut() {
            Some(first) => first.1 = root,
            None => roots.push(("Game data".to_owned(), root)),
        }
    }
    roots
}

/// The folders of the NGP physics packs a car's physics is learnt from: the ones holding the catalog's pack cars, and
/// the added cars' own `rsfdata/cars`.
fn pack_corpus(catalog: &Catalog, here: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    let packs = catalog.all_cars.iter().filter_map(|car| match &car.physics {
        catalog::Physics::Pack(path) => path.parent().map(Path::to_path_buf),
        _ => None,
    });
    for folder in packs.chain([here.join(crate::car_packs::DIR).join("rsfdata").join("cars")]) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The FFB sensitivities and camera nudges saved under a pack car's earlier key (`Catalog::renamed`) go to its key
/// now (at the load for the form, at each save for the file, which the viewer reads); one already there stays.
fn move_renamed_keys(settings: &mut Settings, renamed: &[(String, String)]) {
    for (old, now) in renamed {
        if let Some(value) = settings.ffb_cars.cars.remove(old) {
            settings.ffb_cars.cars.entry(now.clone()).or_insert(value);
        }
        settings.ffb_load.rename(old, now);
        if let Some(nudges) = settings.camera.cars.remove(old) {
            settings.camera.cars.entry(now.clone()).or_insert(nudges);
        }
    }
}

/// The built-in pack's install record, the co-driver pack to use and an install error's text. The pack installs
/// into the player's folder `home` once (the record keeps a later deletion deleted) and becomes the chosen pack
/// at that moment unless the settings already choose a co-driver: a pack, a voice (the original 1.02 one
/// included), a call style other than the default (saved with the plugin's default voice), or the co-driver off.
/// Afterwards the saved choice stands. A record of an earlier built-in voice replaces that pack where it is still
/// installed (a deletion stays deleted), keeping the player's choice.
fn builtin_default(home: &Path, settings: &Settings) -> (Option<String>, Option<String>, Option<String>) {
    use crate::codriver_packs::builtin::{self, VOICE};
    use rbr_sound::custom_codriver::DEFAULT_STYLE;
    let record = Some(VOICE.to_owned());
    let failed = |e: String| {
        (settings.builtin_pack.clone(), settings.codriver_pack.clone(), Some(format!("built-in co-driver: {e}")))
    };
    match settings.builtin_pack.as_deref() {
        Some(VOICE) => return (record, settings.codriver_pack.clone(), None),
        Some(_) if builtin::present(home) => {
            return match builtin::replace(home) {
                Ok(_) => (record, settings.codriver_pack.clone(), None),
                Err(e) => failed(e),
            };
        }
        Some(_) => return (record, settings.codriver_pack.clone(), None),
        None => {}
    }
    if let Err(e) = builtin::install(home) {
        return failed(e);
    }
    let styled = settings.codriver_style.as_deref().is_some_and(|s| !s.eq_ignore_ascii_case(DEFAULT_STYLE));
    let chosen = settings.codriver_pack.is_some()
        || settings.codriver_voice.is_some()
        || styled
        || settings.codriver == Some(false);
    let pack =
        if chosen { settings.codriver_pack.clone() } else { Some(crate::codriver_packs::BUILTIN_PACK.to_owned()) };
    (record, pack, None)
}

/// Each unset NGP path takes NGP 7.4.778's kept copy in the player's folder `here` when it keeps one
/// (`ngp_install::kept`): a set DLL with an unset archive (or the other way round) still takes its kept
/// counterpart, so a half-set environment cannot leave an empty path in the viewer command.
fn use_kept_ngp(settings: &mut Settings, here: &Path) {
    let unset = |field: &Option<String>| field.as_deref().is_none_or(|f| f.trim().is_empty());
    if unset(&settings.ngp_dll) || unset(&settings.ngp_physics) {
        if let Some((dll, physics)) = crate::ngp_install::kept(here) {
            if unset(&settings.ngp_dll) {
                settings.ngp_dll = Some(dll.display().to_string());
            }
            if unset(&settings.ngp_physics) {
                settings.ngp_physics = Some(physics.display().to_string());
            }
        }
    }
}

/// A path field's text, or the install folder's path when it is empty.
pub fn or_folder(field: Option<&str>, folder: &Option<PathBuf>) -> String {
    match field.map(str::trim).filter(|f| !f.is_empty()) {
        Some(field) => field.to_owned(),
        None => folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

impl Form {
    pub fn new(
        catalog: Catalog,
        settings: &Settings,
        paths: Paths,
        data: Data,
        season: Season,
        folder: install::Folder,
    ) -> Form {
        // A saved car not in the list gives way to the most recent one that is, else the first that starts.
        let car = pick_car(&catalog.cars, settings.car.iter().chain(&settings.recent_cars));
        let plays_on_drive = |map: &catalog::Map| !map.btb().is_some_and(|btb| btb.circuit);
        let default_map = catalog
            .maps
            .iter()
            .position(|map| plays_on_drive(map) && catalog.availability(&season, map).is_ok())
            .unwrap_or(0);
        let map = settings.map.and_then(|number| catalog.map_index(number)).unwrap_or(default_map);
        let aids = DriverAids::default();
        // A specific row launches like Random with that row; a section that is not this map's falls back to Good.
        let (mut preset, mut weather_row) =
            match settings.weather.clone().unwrap_or(WeatherChoice::Preset(Preset::Good)) {
                WeatherChoice::Preset(preset) => (preset, None),
                WeatherChoice::Row(section) => (Preset::Random, Some(section)),
            };
        // With an empty catalog (no-install with no content yet) there is no map: Good with no row.
        let map_entry = catalog.maps.get(map);
        let map_number = map_entry.map(|m| m.number).unwrap_or(0);
        let row_missing = match (map_entry, &weather_row) {
            (None, _) => true,
            (Some(entry), Some(section)) => {
                catalog::row_by_section(&entry.season(&season), map_number, section).is_none()
            }
            _ => false,
        };
        if row_missing {
            (preset, weather_row) = (Preset::Good, None);
        }
        let options = RaceOptions {
            weather: preset,
            damage: settings.damage.unwrap_or_default(),
            aids: DriverAids { auto_gears: settings.auto_gears.unwrap_or(aids.auto_gears), ..aids },
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let size = settings.size.unwrap_or(DEFAULT_SIZE);
        // Below 100% the temporal anti-aliasing must stay on to upscale: a hand-edited `off` reads as TAA.
        let render_scale = settings.render_scale.unwrap_or(100);
        let anti_aliasing = match settings.anti_aliasing.unwrap_or(AntiAliasing::Taa) {
            AntiAliasing::Off if render_scale == 100 => AntiAliasing::Off,
            _ => AntiAliasing::Taa,
        };
        let defaults = MarkerSettings::default();
        let marker = MarkerSettings {
            callout_distance: settings.callout_distance.unwrap_or(defaults.callout_distance),
            marker_threshold: settings.marker_threshold.unwrap_or(defaults.marker_threshold),
        };
        let adding = crate::car_packs::Adding::new(&paths.settings.with_file_name(crate::car_packs::DIR));
        let home = paths.settings.parent().unwrap_or(Path::new(".")).to_path_buf();
        let game_root = paths.game_root();
        let (builtin_pack, codriver_pack, install_error) = builtin_default(&home, settings);
        let mut form = Form {
            catalog,
            paths,
            previews: preview::Previews::new(data.clone()),
            school: SchoolPage::new(),
            championship: crate::championship_page::ChampionshipPage::new(),
            data,
            season,
            page: Page::Drive,
            last_pages: [Page::Drive, Page::Cars, Page::Settings],
            setup_from: Page::Drive,
            setup_car: None,
            get_more: None,
            pack_view: None,
            picked_packs: None,
            cars_page: Default::default(),
            stages_page: Default::default(),
            setup: SetupPage::new(settings.setups.clone()),
            car,
            map,
            // Filled by `list_cars`.
            car_browser: Default::default(),
            gearboxes: settings.gearboxes.clone(),
            telemetry_udp: settings.telemetry_udp.clone().unwrap_or_default(),
            simhub: settings.simhub.clone().unwrap_or_default(),
            // Filled by `list_maps`.
            stage_browser: Default::default(),
            circuit_browser: Default::default(),
            times: Default::default(),
            replays: Default::default(),
            recent_cars: settings.recent_cars.clone(),
            recent_maps: settings.recent_maps.clone(),
            favourite_cars: settings.favourite_cars.clone(),
            favourite_maps: settings.favourite_maps.clone(),
            skins: crate::car_skins::Skins::new(home.clone(), settings.car_skins.clone())
                .with_light_pod(settings.light_pod.unwrap_or_default()),
            car_tyres: settings.car_tyres.clone(),
            options,
            rand: CrtRand::srand(now.as_secs() as u32),
            weather_row,
            wetness: settings.wetness,
            fog: settings.fog,
            clouds: settings.clouds,
            precipitation: settings.precipitation,
            weather_adjust: false,
            stage_wears: Default::default(),
            wear: settings.wear.map(|w| w.min(2)),
            gravel_setup_maps: settings.gravel_setup_maps.clone(),
            tyre: settings.tyre.unwrap_or(TyreChoice::Auto),
            tyre_start: settings.tyre_start.unwrap_or_default(),
            air: settings.air,
            size,
            sizes: vec![size],
            fov: settings.fov.unwrap_or(coords::FOV_DEGREES),
            chase_fov: settings.chase_fov.unwrap_or(CHASE_FOV_DEGREES),
            cockpit: settings.camera.cockpit,
            volumes: settings.volumes.unwrap_or_default(),
            spatial_sound: settings.spatial_sound.unwrap_or_default(),
            intercom: settings.intercom.unwrap_or(false),
            codriver: settings.codriver.unwrap_or(true),
            codriver_mods: crate::command::CodriverMods::scan(&game_root),
            codriver_pack,
            builtin_pack,
            note_sources: Vec::new(),
            rsf_plugin: false,
            rsf_voices: Vec::new(),
            codriver_choices: Vec::new(),
            codriver_focus: Vec::new(),
            codriver_styles_differ: false,
            cached_notes_map: u32::MAX,
            notes_summary: Default::default(),
            cached_notes_dirty: true,
            owned_voices: crate::codriver_packs::voice_packs(&home),
            owned_notes: crate::codriver_packs::note_packs(&home),
            codriver_status: None,
            content: Default::default(),
            codriver_voice: settings.codriver_voice.clone(),
            codriver_style: settings.codriver_style.clone().unwrap_or_else(|| custom_codriver::DEFAULT_STYLE.into()),
            ghost: settings.ghost.clone().unwrap_or_default(),
            menu_sound: None,
            hud: HudChoice {
                show: settings.hud.unwrap_or(true),
                mph: settings.mph.unwrap_or(false),
                fps: settings.fps.unwrap_or(false),
                stack: settings.pace_stack.unwrap_or(0),
                card: settings.pace_card.unwrap_or_default(),
                parts: settings.hud_hide.unwrap_or_default(),
                layout: settings.hud_layout.unwrap_or_default(),
            },
            graphics_defaulted: settings.grass.is_none()
                && settings.windscreen.is_none()
                && settings.relief.is_none()
                && settings.wet_roads.is_none()
                && settings.detail.is_none()
                && settings.cockpit_lighting.is_none()
                && settings.mirrors.is_none()
                && settings.reflection_rate.is_none()
                && settings.reflection_scale.is_none(),
            graphics: Graphics {
                grass: settings.grass.unwrap_or(DEFAULT_GRAPHICS.grass),
                windscreen: settings.windscreen.unwrap_or(DEFAULT_GRAPHICS.windscreen),
                relief: settings.relief.unwrap_or(DEFAULT_GRAPHICS.relief),
                motion_blur: settings.motion_blur.unwrap_or(DEFAULT_GRAPHICS.motion_blur),
                wet_roads: settings.wet_roads.unwrap_or(DEFAULT_GRAPHICS.wet_roads),
                detail: settings.detail.unwrap_or(DEFAULT_GRAPHICS.detail),
                cockpit_lighting: settings.cockpit_lighting.unwrap_or(DEFAULT_GRAPHICS.cockpit_lighting),
                mirrors: settings.mirrors.unwrap_or(DEFAULT_GRAPHICS.mirrors),
                reflection_rate: settings.reflection_rate.unwrap_or(DEFAULT_GRAPHICS.reflection_rate),
                reflection_scale: settings.reflection_scale.unwrap_or(DEFAULT_GRAPHICS.reflection_scale),
            },
            render_scale,
            anti_aliasing,
            upscale_textures: settings.upscale_textures.unwrap_or(false),
            upscaler: rbr_render::upscale::Upscaler::find(&home.join(rbr_render::upscale::DIR)).is_some(),
            upscaler_download: Default::default(),
            upscaler_cache: Default::default(),
            present: settings.present.map_or_else(Present::default, Present::offered),
            max_fps: settings.max_fps.unwrap_or(0),
            fullscreen: settings.fullscreen.unwrap_or(true),
            fullscreen_size: settings.fullscreen_size.flatten(),
            triple: settings.triple.unwrap_or(false),
            triple_diagonal: settings.triple_diagonal.unwrap_or(TRIPLE_DIAGONAL_DEFAULT),
            triple_bezel: settings.triple_bezel.unwrap_or(TRIPLE_BEZEL_DEFAULT),
            triple_distance: settings.triple_distance.unwrap_or(TRIPLE_DISTANCE_DEFAULT),
            triple_angle: settings.triple_angle.unwrap_or(None),
            triple_monitors: settings.triple_monitors.clone(),
            curved: settings.curved.unwrap_or(false),
            screen_diagonal: settings.screen_diagonal.unwrap_or(SCREEN_DIAGONAL_DEFAULT),
            screen_radius: settings.screen_radius.unwrap_or(SCREEN_RADIUS_DEFAULT),
            screen_distance: settings.screen_distance.unwrap_or(SCREEN_DISTANCE_DEFAULT),
            screen_aspect: settings.screen_aspect,
            screen_units: settings.screen_units.unwrap_or_default(),
            fov_from_screen: settings.fov_from_screen.unwrap_or(false),
            monitors: Vec::new(),
            monitor: None,
            hdr: settings.hdr.unwrap_or(false),
            hdr_paper_white: settings.hdr_paper_white.unwrap_or(0),
            hdr_peak: settings.hdr_peak.unwrap_or(0),
            perf_log: settings.perf_log.unwrap_or(false),
            packs: Vec::new(),
            start_time: settings.start_time.unwrap_or_default(),
            wipers: settings.wipers.unwrap_or_default(),
            circuit: crate::circuit_page::CircuitPage::from_settings(
                settings.circuit,
                settings.circuit_laps,
                settings.circuit_notes,
            ),
            sources: None,
            no_install: false,
            folder,
            sources_ui: Default::default(),
            dirt: Default::default(),
            adding,
            downloads: Default::default(),
            reload: false,
            change_folder: false,
            ngp_physics: settings.ngp_physics.clone().unwrap_or_default(),
            ngp_dll: crate::ngp_dll::Choice::new(settings.ngp_dll.clone().unwrap_or_default()),
            // Filled by `list_cars`.
            ngp_revision: None,
            ngp_problem: None,
            ngp_label: String::new(),
            ngp_cars: Vec::new(),
            marker,
            child: None,
            crash: Default::default(),
            update: Default::default(),
            status: String::new(),
            sound_problem: None,
            bindings: settings.bindings.clone(),
            ffb: settings.ffb.clone(),
            ffb_cars: settings.ffb_cars.clone(),
            ffb_load: settings.ffb_load.clone(),
            head_gasket: settings.head_gasket.unwrap_or(1),
            physics: settings.physics.unwrap_or_default(),
            session_physics: None,
            controls: ControlsPage::new(),
            saved: None,
            read_only: false,
        };
        if let Some(error) = install_error {
            form.codriver_status = Some(Err(error));
        }
        form.list_cars();
        form.list_maps();
        form.stage_browser.restore(&settings.stage_browser);
        form.car_browser.restore(&settings.car_browser);
        form.rescan_codrivers();
        form.repair_codriver_style();
        form.controls.read_last_drive(&form.logs_dir());
        form
    }

    /// The settings as the form has them. What the viewer writes while driving and the pages at once (the force
    /// feedback's strength and smoothing, `[ffb_cars]`, `[ffb_load]` and `[camera]`) is left at its default:
    /// [`Form::save`] keeps the file's.
    pub fn settings(&self) -> Settings {
        // The list decides; the settings keep its first folder for the scripts that read them (`crate::sources`).
        let (install_folder, no_install) =
            self.sources.as_ref().map_or((None, None), crate::sources::List::settings_keys);
        let file_s = rbr_input::ffb::Options::default();
        Settings {
            car: self.car().map(|c| c.name.clone()),
            map: self.catalog.maps.get(self.map).map(|m| m.number),
            circuit: self.circuit.map,
            circuit_laps: Some(self.circuit.laps),
            circuit_notes: Some(self.circuit.pace_notes),
            recent_cars: self.recent_cars.clone(),
            recent_maps: self.recent_maps.clone(),
            favourite_cars: self.favourite_cars.clone(),
            favourite_maps: self.favourite_maps.clone(),
            car_skins: self.skins.chosen.clone(),
            car_tyres: self.car_tyres.clone(),
            light_pod: Some(self.skins.light_pod),
            stage_browser: self.stage_browser.state(),
            car_browser: self.car_browser.state(),
            weather: Some(match &self.weather_row {
                Some(section) => WeatherChoice::Row(section.clone()),
                None => WeatherChoice::Preset(self.options.weather),
            }),
            wetness: self.wetness,
            fog: self.fog,
            clouds: self.clouds,
            precipitation: self.precipitation,
            wear: self.wear,
            gravel_setup_maps: self.gravel_setup_maps.clone(),
            tyre: Some(self.tyre),
            tyre_start: Some(self.tyre_start),
            air: self.air,
            size: Some(self.size),
            fov: Some(self.fov),
            chase_fov: Some(self.chase_fov),
            volumes: Some(self.volumes),
            spatial_sound: Some(self.spatial_sound),
            intercom: Some(self.intercom),
            codriver: Some(self.codriver),
            codriver_voice: self.codriver_voice.clone(),
            codriver_style: Some(self.codriver_style.clone()),
            codriver_pack: self.codriver_pack.clone(),
            builtin_pack: self.builtin_pack.clone(),
            hud: Some(self.hud.show),
            mph: Some(self.hud.mph),
            fps: Some(self.hud.fps),
            pace_stack: Some(self.hud.stack),
            pace_card: Some(self.hud.card),
            hud_hide: Some(self.hud.parts),
            hud_layout: Some(self.hud.layout),
            grass: Some(self.graphics.grass),
            windscreen: Some(self.graphics.windscreen),
            relief: Some(self.graphics.relief),
            motion_blur: Some(self.graphics.motion_blur),
            wet_roads: Some(self.graphics.wet_roads),
            detail: Some(self.graphics.detail),
            cockpit_lighting: Some(self.graphics.cockpit_lighting),
            mirrors: Some(self.graphics.mirrors),
            reflection_rate: Some(self.graphics.reflection_rate),
            reflection_scale: Some(self.graphics.reflection_scale),
            render_scale: Some(self.render_scale),
            anti_aliasing: Some(self.anti_aliasing),
            upscale_textures: Some(self.upscale_textures),
            present: Some(self.present),
            max_fps: Some(self.max_fps),
            fullscreen: Some(self.fullscreen),
            fullscreen_size: Some(self.fullscreen_size),
            triple: Some(self.triple),
            triple_diagonal: Some(self.triple_diagonal),
            triple_bezel: Some(self.triple_bezel),
            triple_distance: Some(self.triple_distance),
            triple_angle: Some(self.triple_angle),
            triple_monitors: self.triple_monitors().cloned(),
            curved: Some(self.curved),
            screen_diagonal: Some(self.screen_diagonal),
            screen_radius: Some(self.screen_radius),
            screen_distance: Some(self.screen_distance),
            screen_aspect: self.screen_aspect,
            screen_units: Some(self.screen_units),
            fov_from_screen: Some(self.fov_from_screen),
            hdr: Some(self.hdr),
            hdr_paper_white: Some(self.hdr_paper_white),
            hdr_peak: Some(self.hdr_peak),
            perf_log: Some(self.perf_log),
            start_time: Some(self.start_time),
            wipers: Some(self.wipers),
            callout_distance: Some(self.marker.callout_distance),
            marker_threshold: Some(self.marker.marker_threshold),
            damage: Some(self.options.damage),
            auto_gears: Some(self.options.aids.auto_gears),
            ghost: Some(self.ghost.clone()),
            install_folder,
            no_install,
            ngp_physics: Some(self.ngp_physics.trim().to_owned()).filter(|p| !p.is_empty()),
            ngp_dll: Some(self.ngp_dll.path.trim().to_owned()),
            head_gasket: Some(self.head_gasket),
            physics: Some(self.physics),
            bindings: self.bindings.clone(),
            ffb: rbr_input::ffb::Options {
                settings: rbr_gameplay::ffb::Settings { strength: file_s.settings.strength, ..self.ffb.settings },
                smoothing: file_s.smoothing,
                ..self.ffb.clone()
            },
            ffb_cars: Default::default(),
            ffb_load: Default::default(),
            camera: Default::default(),
            gearboxes: self.gearboxes.clone(),
            setups: self.setup.choices.clone(),
            telemetry_udp: super::udp_address(&self.telemetry_udp).map(str::to_owned),
            simhub: super::udp_address(&self.simhub).map(str::to_owned),
        }
    }

    /// Whether [`Form::settings`] differ from the ones last written (or opened with). Where an open browser stands
    /// (its search, scroll and row) counts once it closes.
    pub fn unsaved(&self) -> bool {
        self.saved.as_ref().is_some_and(|saved| {
            let mut now = self.settings();
            if self.stage_browser.open {
                now.stage_browser = saved.stage_browser.clone();
            }
            if self.car_browser.open {
                now.car_browser = saved.car_browser.clone();
            }
            now != *saved
        })
    }

    /// Each frame: saves what changed, whichever setting it is. Not what the form opened with, nor in the middle of a
    /// drag or while a text field has the keyboard: the difference is still there after it.
    pub fn save_changes(&mut self, ctx: &egui::Context) {
        if self.saved.is_none() {
            self.saved = Some(self.settings());
        }
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.text_edit_focused() && self.unsaved() {
            self.save();
        }
    }

    /// Writes [`Form::settings`] to the settings file, with the file's own for what they leave out; whether it worked.
    pub fn save(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let mut settings = self.settings();
        // A write that fails is not tried again at every frame.
        self.saved = Some(settings.clone());
        let mut file = read_settings(&self.paths.settings);
        move_renamed_keys(&mut file, &self.catalog.renamed);
        // No stage listed (no install, or the last one removed): keep the saved one.
        settings.map = settings.map.or(file.map);
        match &self.sources {
            Some(list) => {
                if let Err(e) = list.write(&self.here()) {
                    eprintln!("launcher: {e}");
                }
            }
            None => (settings.install_folder, settings.no_install) = (file.install_folder, file.no_install),
        }
        settings.ffb.settings.strength = file.ffb.settings.strength;
        settings.ffb.smoothing = file.ffb.smoothing;
        (settings.ffb_cars, settings.ffb_load, settings.camera) = (file.ffb_cars, file.ffb_load, file.camera);
        rbr_formats::saves::edit_text(&self.paths.settings, |_| settings.to_text())
            .map_err(|e| eprintln!("launcher: {}: {e}", self.paths.settings.display()))
            .is_ok()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rbr_sound::Lever;

    /// Saved FFB sensitivities and camera nudges follow a car to its new key; one already there stays.
    #[test]
    fn saved_car_settings_move_to_the_new_keys() {
        let mut settings = Settings::parse(
            "[ffb_cars]\nrsf-24 = 90,100,110\nrsf-1 = 1,2,3\npack-b = 7,8,9\n[camera]\nrsf-24 chase = 0 0.5 -1\n",
        );
        let renamed = [("rsf-24", "pack-a"), ("rsf-1", "pack-b")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        move_renamed_keys(&mut settings, &renamed);
        let ffb: Vec<(&str, [i32; 3])> = settings.ffb_cars.cars.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(ffb, [("pack-a", [90, 100, 110]), ("pack-b", [7, 8, 9])]);
        assert_eq!(settings.camera.cars.keys().collect::<Vec<_>>(), ["pack-a"]);
    }

    /// The built-in pack installs on first run and drives unless the settings choose otherwise.
    #[test]
    fn builtin_pack_installs_and_defaults() {
        use crate::codriver_packs::{builtin, BUILTIN_PACK};
        let home = crate::test_dir("settings-builtin-default");
        std::fs::create_dir_all(&home).unwrap();
        // Fresh settings: the pack installs and is the default.
        let (installed, pack, error) = builtin_default(&home, &Settings::default());
        assert!(error.is_none(), "{error:?}");
        assert_eq!(installed.as_deref(), Some(builtin::VOICE));
        assert_eq!(pack.as_deref(), Some(BUILTIN_PACK));
        assert!(builtin::present(&home));
        assert!(home.join("codrivers").join(BUILTIN_PACK).join("PaceNote.ini").is_file());
        // An explicit pack, voice, call style or switch-off keeps the saved source.
        for settings in [
            Settings { codriver_pack: Some("luppis".into()), ..Settings::default() },
            Settings { codriver_voice: Some("Janne Laahanen EnNu A".into()), ..Settings::default() },
            Settings { codriver_style: Some("Numeric.ini".into()), ..Settings::default() },
            Settings { codriver: Some(false), ..Settings::default() },
        ] {
            let (_, pack, _) = builtin_default(&home, &settings);
            assert_eq!(pack, settings.codriver_pack, "explicit choice respected");
        }
        // A saved default style is no choice: the pack still drives.
        let plain = Settings { codriver_style: Some("Rbr.ini".into()), ..Settings::default() };
        let (_, pack, _) = builtin_default(&home, &plain);
        assert_eq!(pack.as_deref(), Some(BUILTIN_PACK));
        // An earlier built-in voice's record replaces the installed pack and keeps the saved choice.
        let earlier =
            Settings { builtin_pack: Some("on".into()), codriver_pack: Some("luppis".into()), ..Settings::default() };
        assert_eq!(builtin_default(&home, &earlier), (Some(builtin::VOICE.into()), Some("luppis".into()), None));
        assert!(builtin::present(&home));
        // Once recorded the saved choice stands, and a deletion stays deleted, whichever voice the record names.
        crate::codriver_packs::remove_voice(&home, BUILTIN_PACK).unwrap();
        for record in [builtin::VOICE, "on"] {
            let recorded = Settings { builtin_pack: Some(record.into()), ..Settings::default() };
            assert_eq!(builtin_default(&home, &recorded), (Some(builtin::VOICE.into()), None, None));
            assert!(!builtin::present(&home));
        }
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// NGP 7.4.778's kept copy fills each unset NGP path; a chosen path is kept.
    #[test]
    fn a_kept_ngp_fills_unset_paths() {
        let data = Data::from_env().unwrap_or_else(|| Data::new("", None));
        let Some(dll) = rbr_formats::ngp::path(&data) else {
            return;
        };
        let here = crate::test_dir("settings-kept-ngp");
        let kept = here.join(crate::ngp_install::KEPT);
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::copy(dll, kept.join("NGP.dll")).unwrap();
        std::fs::write(kept.join("physics.rbz"), b"archive").unwrap();
        let mut settings = Settings::parse("[launcher]\nngp_dll = \n");
        use_kept_ngp(&mut settings, &here);
        assert_eq!(settings.ngp_dll, Some(kept.join("NGP.dll").display().to_string()));
        assert_eq!(settings.ngp_physics, Some(kept.join("physics.rbz").display().to_string()));
        // One path set (the smoke's RBR_NGP_DLL with no RBR_NGP_PHYSICS): the other still takes its kept
        // counterpart, never an empty argument.
        let mut dll_only =
            Settings { ngp_dll: Some(kept.join("NGP.dll").display().to_string()), ..Settings::default() };
        use_kept_ngp(&mut dll_only, &here);
        assert_eq!(dll_only.ngp_physics, Some(kept.join("physics.rbz").display().to_string()));
        let mut chosen = Settings { ngp_physics: Some("/games/ngp/physics.rbz".into()), ..Settings::default() };
        use_kept_ngp(&mut chosen, &here);
        assert_eq!(chosen.ngp_physics.as_deref(), Some("/games/ngp/physics.rbz"));
        assert_eq!(chosen.ngp_dll, Some(kept.join("NGP.dll").display().to_string()));
        std::fs::remove_dir_all(&here).unwrap();
    }
    /// With no install the game folder is `<player>/game`: `load` succeeds with only the player's tracks,
    /// the retail slots are none, and the patch is none.
    #[test]
    fn load_with_no_install_uses_the_player_folder() {
        let player = crate::test_dir("settings-no-install");
        let tracks = player.join(rbr_btb::player::TRACKS);
        let folder = tracks.join("777-Test Stage");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Tracks777.ini"), "[Map777]\r\nTrackName=\"Maps\\777-Test Stage\\track-777\"\r\n")
            .unwrap();
        std::fs::write(
            folder.join("TrackSettings777.ini"),
            "[777O_E_crisp_clear]\r\nFogEnd = 5\r\n[777M_E_crisp_clear]\r\nFogEnd = 5\r\n",
        )
        .unwrap();
        for letter in ['O', 'M'] {
            for ext in ["lbs", "col", "trk", "dls", "mat", "ini"] {
                std::fs::write(folder.join(format!("track-777_{letter}.{ext}")), b"plain").unwrap();
            }
        }
        let settings_file = player.join(crate::SETTINGS_FILE);
        let settings = Settings { no_install: Some(true), ..Settings::default() };
        std::fs::write(&settings_file, settings.to_text()).unwrap();
        let start = crate::test_start(settings_file.clone(), None, None);
        let form = load(&start, read_settings(&settings_file)).expect("no-install loads");
        assert!(form.no_install);
        assert_eq!(form.paths.data, player.join(rbr_btb::player::GAME));
        assert!(form.paths.data.is_dir(), "the dedicated game folder is created");
        assert_eq!(form.paths.patch, None);
        assert!(form.catalog.map(777).is_some());
        // No retail slots disc-less, and ReRBR brings no car of its own (`RBR_RSF` may lend pack cars).
        let cars = &form.catalog.all_cars;
        assert!(cars.iter().all(|c| matches!(c.physics, catalog::Physics::Pack(_))));
        // Without the flag the same folder is no game.
        let plain = Settings::default();
        std::fs::write(&settings_file, plain.to_text()).unwrap();
        let start = crate::test_start(settings_file.clone(), None, None);
        assert!(load(&start, read_settings(&settings_file)).is_err());
        std::fs::remove_dir_all(&player).unwrap();
    }

    /// Two sources (a RallySimFans install, then an imported disc) both with map 10: it is listed once, from the first,
    /// and is also in the second; the second's own map is listed from it; `Data` reads the second after the first,
    /// and the viewer gets it as `RBR_DATA_LAYERS`. The physics' game folder stays the first.
    #[test]
    fn two_sources_layer_and_collapse_their_duplicates() {
        use crate::sources::{Kind, List, Source};
        let player = crate::test_dir("settings-two-sources");
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let rsf = player.join("Richard Burns Rally");
        let disc = player.join(crate::sources::DIR).join("RBR");
        std::fs::create_dir_all(rsf.join("rsfdata")).unwrap();
        for (root, maps) in [(&rsf, &[10][..]), (&disc, &[10, 11][..])] {
            write(root.join("Cars/Cars.ini"), "");
            for map in maps {
                write(root.join(format!("Maps/track-{map}_O.lbs")), "stage");
            }
        }
        write(disc.join("audio.dat"), "SND1");
        let list = List {
            sources: vec![
                Source::folder(rsf.clone()),
                Source { kind: Kind::Disc, path: disc.clone(), image: Some("RBR.iso".into()) },
            ],
        };
        list.write(&player).unwrap();
        let settings_file = player.join(crate::SETTINGS_FILE);
        let start = crate::test_start(settings_file.clone(), None, None);
        let mut form = load(&start, read_settings(&settings_file)).expect("two sources load");
        assert!(!form.no_install);
        assert_eq!((form.paths.data.clone(), form.paths.layers.clone()), (rsf.clone(), vec![disc.clone()]));
        let names: Vec<String> = list.sources.iter().map(Source::label).collect();
        assert_eq!(names, ["RallySimFans: Richard Burns Rally", "Imported disc: RBR.iso"]);
        assert_eq!(form.catalog.found_in.get(&10), Some(&names));
        assert_eq!(form.catalog.found_in.get(&11), Some(&names[1..].to_vec()));
        assert_eq!(form.catalog.also_in_fact(10), Some(("Also in", names[1].clone())));
        assert_eq!(form.catalog.maps.iter().chain(&form.catalog.unlisted).filter(|m| m.number == 10).count(), 1);
        assert_eq!(form.data.resolve("Root\\audio.dat"), Some(disc.join("audio.dat")));
        let layers = form.child_env().into_iter().find(|(k, _)| *k == rbr_formats::data::LAYERS_ENV);
        assert_eq!(layers, Some((rbr_formats::data::LAYERS_ENV, disc.clone())));
        // The settings keep the first folder for the scripts.
        assert!(form.save());
        assert_eq!(read_settings(&settings_file).install_folder, Some(rsf.display().to_string()));
        assert_eq!(List::load(&player, &Settings::default()), Some(list));
        std::fs::remove_dir_all(&player).unwrap();
    }

    /// With no install and no content `load` succeeds: the game folder is `<player>/game`, and an emptied
    /// catalog (no maps, no cars) stays blocked by the readiness reasons instead of panicking.
    #[test]
    fn load_with_no_install_and_no_content_is_empty() {
        let player = crate::test_dir("settings-no-install-empty");
        let settings_file = player.join(crate::SETTINGS_FILE);
        let settings = Settings { no_install: Some(true), map: Some(54), ..Settings::default() };
        std::fs::write(&settings_file, settings.to_text()).unwrap();
        let start = crate::test_start(settings_file.clone(), None, None);
        let mut form = load(&start, read_settings(&settings_file)).expect("no-install empty loads");
        assert!(form.no_install);
        assert_eq!(form.paths.data, player.join(rbr_btb::player::GAME));
        assert!(form.paths.data.is_dir(), "the dedicated game folder is created");
        // Empty the catalog (RSF may lend content under `dev-env`): the guards hold.
        form.catalog.maps.clear();
        form.catalog.cars.clear();
        assert!(form.ghost_weather().is_none());
        assert!(form.selection().is_err());
        assert!(form.catalog.startable_maps(&form.season).is_empty());
        // Saving with no stage keeps the saved one (#15: it indexed the empty list).
        assert!(form.save());
        assert_eq!(read_settings(&settings_file).map, Some(54));
        std::fs::remove_dir_all(&player).unwrap();
    }

    /// The form of the settings file `settings`, with one car and one stage and no game.
    fn one_car(settings: &Path) -> Form {
        let here = settings.parent().unwrap();
        let catalog = Catalog {
            cars: vec![Car { name: "COROLLA".into(), ..Default::default() }],
            all_cars: Vec::new(),
            unlisted: Vec::new(),
            renamed: Vec::new(),
            found_in: Default::default(),
            maps: vec![catalog::Map {
                number: 54,
                stages: vec![catalog::Stage { name: "track-54_O".into(), map: 54, letter: 'O' }],
                origin: catalog::Origin::Retail,
            }],
        };
        let paths = Paths {
            data: here.join("data"),
            patch: None,
            layers: Vec::new(),
            rsf: None,
            viewer: PathBuf::from("/bin/viewer"),
            standalone: PathBuf::from("/bin/rbr-standalone"),
            settings: settings.to_path_buf(),
        };
        let season = Season { rows: Vec::new(), nice: Vec::new(), bad: Vec::new(), sky: None };
        let data = Data::new(here.join("data"), None);
        Form::new(catalog, &read_settings(settings), paths, data, season, install::Folder::default())
    }

    /// A form opened and left alone writes nothing; any setting changed in it is written once, not before the button is
    /// up and the text field left.
    #[test]
    fn a_changed_setting_is_written_once() {
        use egui::{Event, Id, Modifiers, PointerButton, Pos2};
        let here = crate::test_dir("settings-changed");
        let settings = here.join(crate::SETTINGS_FILE);
        let mut form = one_car(&settings);
        let ctx = egui::Context::default();
        let field = Id::unique("a text field");
        let frame = |form: &mut Form, events: Vec<Event>| {
            ctx.run_pass(egui::RawInput { events, ..Default::default() }, |ctx| {
                ctx.root_ui(|ui| ui.add(egui::TextEdit::singleline(&mut String::new()).id(field)));
                form.save_changes(ctx);
            })
            .textures_delta
            .clear();
        };
        let button = |pressed| {
            let (pos, button) = (Pos2::new(500.0, 500.0), PointerButton::Primary);
            vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]
        };
        frame(&mut form, Vec::new());
        frame(&mut form, Vec::new());
        assert!(!form.unsaved() && !settings.exists());

        form.volumes[Lever::Overall] = 0.5;
        assert!(form.unsaved());
        frame(&mut form, button(true));
        assert!(form.unsaved() && !settings.exists());
        frame(&mut form, button(false));
        assert_eq!(read_settings(&settings).volumes, Some(form.volumes));

        form.hud.mph = true;
        assert!(form.unsaved());
        ctx.memory_mut(|m| m.request_focus(field));
        frame(&mut form, Vec::new());
        assert_eq!(read_settings(&settings).mph, Some(false));
        ctx.memory_mut(|m| m.surrender_focus(field));
        frame(&mut form, Vec::new());
        assert_eq!(read_settings(&settings).mph, Some(true));

        // An open browser's place waits for it to close.
        form.stage_browser.open_on(0, &[], None);
        assert!(!form.unsaved());
        form.stage_browser.open = false;
        assert!(form.unsaved());
        frame(&mut form, Vec::new());

        std::fs::remove_file(&settings).unwrap();
        frame(&mut form, Vec::new());
        assert!(!form.unsaved() && !settings.exists());
        std::fs::remove_dir_all(&here).unwrap();
    }

    /// Saving carries the viewer's `[ffb_cars]`, `[ffb_load]` and strength over from the file as it
    /// is, leaving the form's own alone, earlier car keys moved.
    #[test]
    fn saving_carries_the_viewer_s_ffb_cars_over() {
        let here = crate::test_dir("settings-ffb-cars-carry");
        let settings = here.join(crate::SETTINGS_FILE);
        std::fs::write(&settings, "[launcher]\ncar = COROLLA\n[ffb_cars]\nrsf-24 = 90,100,110\n").unwrap();
        let mut form = one_car(&settings);
        assert_eq!(form.ffb_cars.cars, [("rsf-24".to_owned(), [90, 100, 110])].into());
        assert!(form.save());
        let text = std::fs::read_to_string(&settings).unwrap();
        assert!(text.contains("[ffb_cars]\nrsf-24 = 90,100,110\n"), "{text}");
        // The form's own edits do not overwrite the viewer's: the file's section is carried over.
        form.ffb_cars.cars.insert("COROLLA".into(), [120, 120, 130]);
        assert!(form.save());
        let text = std::fs::read_to_string(&settings).unwrap();
        assert!(text.contains("[ffb_cars]\nrsf-24 = 90,100,110\n"), "{text}");
        assert!(!text.contains("COROLLA"), "{text}");
        // The viewer's steering loads and strength are carried over the same way.
        let viewer = rbr_input::ffb::Loads::parse("[ffb_load]\nrsf-24 tarmac = 0,12,340\n");
        let file = rbr_formats::ini::set_value(&viewer.replace_in(&text), "ffb", "strength", "0.35");
        let file = rbr_formats::ini::set_value(&file, "ffb", "smoothing", "8");
        std::fs::write(&settings, file).unwrap();
        form.ffb.settings.strength = 0.8;
        form.ffb.sensitivity = [280, 250, 280];
        form.ffb.tyres = true;
        form.ffb_load = Default::default();
        assert!(form.save());
        let saved = read_settings(&settings);
        assert_eq!((saved.ffb.settings.strength, saved.ffb.sensitivity), (0.35, [280, 250, 280]));
        // The force from the tyres is the launcher's own (Settings > Experimental).
        assert_eq!((saved.ffb.smoothing, saved.ffb.tyres), (8, true));
        assert_eq!(saved.ffb_load, viewer);
        // A car's earlier key is written as its key now: the viewer reads the file.
        form.catalog.renamed = vec![("rsf-24".into(), "pack-evo".into())];
        assert!(form.save());
        let text = std::fs::read_to_string(&settings).unwrap();
        assert!(text.contains("[ffb_cars]\npack-evo = 90,100,110\n") && !text.contains("rsf-24"), "{text}");
        assert!(text.contains("[ffb_load]\npack-evo tarmac = 0,12,340\n"), "{text}");
        std::fs::remove_dir_all(&here).unwrap();
    }
}
