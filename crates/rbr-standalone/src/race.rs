//! The race `--boot` starts (`boot::Race`) from the command line: the weather, the car (a community car under NGP), the
//! tyre, the setup, the race options and a championship's, with the recording's `.auto` words as the defaults.

use std::path::{Path, PathBuf};

use rbr_formats::data::Data;
use rbr_formats::lsp::{self, Node};
use rbr_formats::{car_pack, rsf, stage_files};
use rbr_gameplay::race_options::{DamageLevel, DriverAids, RaceOptions};
use rbr_gameplay::setup::{self, Setup};
use rbr_gameplay::weather::{self, CrtRand, Draws, Preset, Season, Weather};
use rbr_recording::physics::PhysicsId;

use crate::args::Args;
use crate::stage::StageData;
use crate::{boot, rally};

/// Word `k` of a recording's `.auto` (`map car weather tyre ...`, `StartGame`'s numbers), if there is one.
pub fn recorded_word(recording: &Path, k: usize) -> Option<u32> {
    std::fs::read_to_string(recording.with_extension("auto")).ok()?.split_whitespace().nth(k)?.parse().ok()
}

/// The race's weather (`rbr_gameplay::weather`): the `--weather`, else the recording's `.auto` third word, else good;
/// the draws from `--rand-seed`, then `--season-row` and `--wear`.
pub fn race_weather(args: &Args, map: u32) -> Result<(Preset, Weather), String> {
    let id = args.weather.or_else(|| args.recording.as_deref().and_then(|r| recorded_word(r, 2))).unwrap_or(0);
    let preset = Preset::from_id(id).ok_or(format!("weather {id}: 0 good, 1 random or 2 bad"))?;
    let season = match &args.rsf {
        // A variant named by the `--stage` path keeps its weathers, unless a `--season-row` counts in all of them (the
        // launcher's).
        Some(stage) => {
            let letter = (!args.stage.is_empty() && args.season_row.is_none())
                .then(|| stage_files::parts(&args.stage))
                .flatten()
                .map(|(_, l)| l);
            Season::of_rsf(stage, letter)
        }
        None => match args.btb {
            Some(sky) => {
                let [good, bad] = rbr_btb::stage::own_weather(&args.stage);
                Season::of_btb(&Season::load(), map, sky).with_own(map, good.as_deref(), bad.as_deref())
            }
            None => Season::load(),
        },
    };
    let drawn = match args.rand_seed {
        Some(seed) if preset == Preset::Random => Some(
            weather::random_draws(&season, map, &mut CrtRand::srand(seed))
                .ok_or(format!("map {map} has no season row (the original stops at its int3)"))?,
        ),
        _ => None,
    };
    // `--wear` is set after the weather: a championship stage's road wear can be new under the random preset (its
    // row is the season's, `season::road_wear`), which the random draw never gives.
    let draws = Draws {
        row: args.season_row.or(drawn.and_then(|d| d.row)),
        wear: drawn.map_or(u32::from(preset == Preset::Random), |d| d.wear),
    };
    let mut selected = weather::quick_race(&season, map, preset, draws)?;
    if let Some(wear) = args.wear {
        if wear > 2 {
            return Err(format!("wear {wear}: not new, normal or worn"));
        }
        // The launcher makes the previous-race wear explicit, including for good weather.
        selected.wear = wear;
    }
    // Ours: the launcher's road wetness over the row's; the `.mat` entry and the wet meshes follow.
    if let Some(wetness) = args.wetness {
        selected.wetness = wetness.min(2);
    }
    Ok((preset, selected))
}

/// A pack's folder name (a zip's without `.zip`).
pub(crate) fn pack_name(pack: &car_pack::Pack) -> String {
    let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match pack {
        car_pack::Pack::Zip(_) => name.strip_suffix(".zip").map(str::to_string).unwrap_or(name),
        car_pack::Pack::Dir(_) => name,
    }
}

/// A pack car, with its import as a spec.
pub(crate) fn pack_source(pack: car_pack::Pack, tyre_brand: &'static str) -> Result<boot::CarSource, String> {
    let car = crate::car_spec::from_pack(&pack)?;
    Ok(boot::CarSource { name: pack_name(&pack), pack: Some(pack), tyre_brand, car })
}

/// `--rsf-car KEY`: the data with the car's model in the pack slot, and its pack with its tyres.
fn rsf_car(data: Data, key: &str) -> Result<(Data, boot::CarSource), String> {
    let selected = rsf::select(data, key, std::env::var_os("RBR_RSF").as_deref().map(Path::new))?;
    eprintln!("{}", selected.describe());
    Ok((selected.data, pack_source(selected.pack, selected.tyre_brand)?))
}

/// The root group of a setup file (`--setup`), checked as a setup (`rbr_gameplay::setup`).
fn setup_root_of(path: &Path, text: &str) -> Result<Vec<Node>, String> {
    let file = lsp::parse(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = setup::root(&file).ok_or(format!("{}: no root group", path.display()))?;
    Setup::default().layer(root).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(root.to_vec())
}

/// The player's setup file (`--setup`): NGP's root group, or the physical car's own (JSON,
/// `rbr_car_spec::car::Setup`). Each physics takes only its own. Told by what the file holds: the copy beside a replay
/// has no extension.
fn read_setup(path: &Path, physical: bool) -> Result<(Option<Vec<Node>>, Option<rbr_car_spec::car::Setup>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match (text.trim_start().starts_with('{'), physical) {
        (false, false) => Ok((Some(setup_root_of(path, &text)?), None)),
        (true, true) => {
            let setup = rbr_car_spec::car::Setup::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok((None, Some(setup)))
        }
        (true, false) => Err(format!("{}: a Physical setup; NGP takes NGP setups (.lsp) only", path.display())),
        (false, true) => Err(format!("{}: an NGP setup; Physical takes its own setups (.json) only", path.display())),
    }
}

/// The data the run loads (with `--rsf-car`'s model in RSF's slot) and, with `--boot`, the race on `stage`.
pub fn race(args: &Args, data: Data, stage: &StageData, car: u32) -> Result<(Data, boot::Race), String> {
    let recording = args.recording.as_deref();
    let surface = args.surface.unwrap_or_else(|| match args.rsf.as_ref() {
        Some(rsf) => rsf.surface.map_or(boot::surface(stage.number), rsf::Surface::name),
        None => boot::surface(stage.number),
    });
    let asked =
        args.tyre.or_else(|| recording.and_then(|r| recorded_word(r, 3))).unwrap_or(boot::default_tyre(surface));
    let tyre = args.physics.tyre_kind(asked);
    if tyre != asked {
        eprintln!("tyre: {} has no tyre {asked}, running tyre {tyre}", args.physics.name);
    }
    let (data, mut car_source) = match (args.rsf_car.as_deref(), args.pack_car.spec.as_deref()) {
        (Some(key), _) => {
            let (data, pack) = rsf_car(data, key)?;
            (data, Some(pack))
        }
        // `--car-spec --car-model`: the car comes from the spec and has no pack — its model resolves as a pack
        // car's would, but nothing opens or reads a pack for it.
        (None, Some(spec)) => {
            let (data, model) = args.pack_car.spec_model(data)?;
            eprintln!("spec car {} (model {})", spec.display(), model.entry.file_name);
            let car = crate::car_spec::from_spec(spec, !args.physics.is_physical())?;
            (data, Some(boot::CarSource { pack: None, name: car.name.clone(), tyre_brand: "pirelli", car }))
        }
        (None, None) if args.pack_car.pack.is_some() => {
            let key = args.pack_car.key.as_deref().unwrap_or("pack car");
            let selected = args.pack_car.resolve(data)?;
            eprintln!("{}", selected.describe(key, None));
            (selected.data, Some(pack_source(selected.pack, selected.tyre_brand)?))
        }
        (None, None) => (data, None),
    };
    if args.physics.is_physical() {
        if let Some(boot::CarSource { pack: Some(pack), name, car, .. }) = &mut car_source {
            identify_pack(args, pack.path(), name, car);
        }
    }
    let (preset, weather) = race_weather(args, stage.number)?;
    let (wear, wetness) = weather.mat_words();
    eprintln!(
        "weather: season row {:?}, {}, .mat {wear} {wetness}, wet meshes {}",
        weather.row,
        weather.stage(),
        weather.wet_meshes()
    );
    // A replay plays only on the physics' version that drove it (`replay::physics_path`); one from before they were kept
    // is its profile's from before versioning, which plays on NGP only.
    let physics = PhysicsId::current(args.physics.name);
    if let Some(replay) = &args.replay {
        let drove = rbr_recording::replay::kept_physics(replay).or_else(|| PhysicsId::unversioned(args.physics.name));
        if let Some(drove) = drove.as_ref().filter(|drove| drove.is_retired()) {
            return Err(format!(
                "{}: recorded under {} ({}@{}), which was retired; it plays on the ngp-frozen build",
                replay.display(),
                drove.label(),
                drove.profile,
                drove.version
            ));
        }
        if let Some(drove) = drove.filter(|drove| Some(drove) != physics.as_ref()) {
            return Err(format!(
                "{}: recorded under {}, which this version does not run; a replay plays only on its own physics",
                replay.display(),
                drove.label()
            ));
        }
    }
    // A replay runs on the setup its drive kept beside it (`replay::setup_path`): `--setup`'s file is the launcher's
    // current setup, which a later drive overwrote. Replays from before the drives kept theirs have `--setup`'s only.
    use rbr_recording::replay::{damage_path, keep, keep_physics, setup_path};
    let kept = args.replay.as_deref().map(setup_path).filter(|kept| kept.exists());
    let (setup, spec_setup) = match kept.as_deref().or(args.setup.as_deref()) {
        Some(path) => read_setup(path, args.physics.is_physical())?,
        None => (None, None),
    };
    if let Some(replay) = &args.replay_out {
        for (what, kept) in [
            ("setup", keep(&setup_path(replay), args.setup.as_deref())),
            ("damage", keep(&damage_path(replay), args.damage_in.as_deref())),
            ("physics", physics.as_ref().map_or(Ok(()), |id| keep_physics(replay, id))),
        ] {
            if let Err(e) = kept {
                eprintln!("rbr-standalone: {}: {e}; the replay keeps no {what}", replay.display());
            }
        }
    }
    // The damage a replay's drive started with likewise.
    let kept = args.replay.as_deref().map(damage_path).filter(|kept| kept.exists());
    let carried = kept.as_deref().or(args.damage_in.as_deref()).map(rally::read_damage).transpose()?;
    // The harness's `.auto` fifth and sixth words set 0x1660850 and 0x1660814 before `StartGame`.
    let damage = args.damage.or_else(|| recording.and_then(|r| recorded_word(r, 4)).map(DamageLevel::from_word));
    let auto_gears = args.auto_gears.or_else(|| recording.and_then(|r| recorded_word(r, 5)).map(|w| w != 0));
    let aids = DriverAids { auto_gears: auto_gears.unwrap_or(args.aids.auto_gears), ..args.aids };
    let options = RaceOptions { damage: damage.unwrap_or_default(), aids, weather: preset };
    // Our physical car boots the stage alone: no NGP archive (the world's tables are built in).
    let ngp_physics = match &args.ngp_physics {
        Some(path) => path.clone(),
        None if args.physics.is_physical() => PathBuf::new(),
        None => return Err("--boot needs --ngp-physics (unless --physics physical)".into()),
    };
    let air_temp = args.air_temp.unwrap_or(boot::AIR_TEMP);
    let race = boot::Race {
        setup,
        spec_setup,
        ffb_sensitivity: args.ffb_sensitivity.unwrap_or([100; 3]),
        head_gasket_durability: args.head_gasket_durability.unwrap_or(1),
        keep_tyre_image: args.tyre_image.is_some(),
        car_source,
        options,
        damage: carried,
        surface,
        laps: args.laps,
        water_map: args.physics.is_physical(),
        tyre_set: args.physics.tyres,
        air_temp,
        road_temp: args.road_temp.unwrap_or(air_temp + boot::ROAD_OVER_AIR),
        tyre_temp: args.tyre_temp.unwrap_or(match args.lesson {
            Some(_) => boot::SCHOOL_TYRE_TEMP,
            None => boot::TYRE_TEMP,
        }),
        tyre_wear: args.tyre_wear.unwrap_or_default(),
        road_bumps: args.road_bumps,
        ..boot::Race::quick_race(args.btb.unwrap_or(stage.number), car, tyre, weather, ngp_physics)
    };
    let race = match (args.championship, args.lesson) {
        (Some(championship), _) => boot::Race { false_starts: args.false_starts, ..race.in_championship(championship) },
        (None, Some(lesson)) => race.in_school(lesson),
        (None, None) => race,
    };
    Ok((data, race))
}

/// The physical engine takes its identity from the imported core. Use the same pack stem
/// and metadata on the pads and in a race. A standalone spec already owns its identity.
pub(crate) fn identify_pack(args: &Args, path: &Path, name: &str, car: &mut rbr_car_spec::car::Car) {
    car.name = name.to_owned();
    (car.group, car.year) = engine_metadata(args, Some(path));
}

fn engine_metadata(args: &Args, path: Option<&Path>) -> (Option<String>, Option<u32>) {
    let (group, year) = (args.car_group.clone(), args.car_year);
    let Some(path) = path else { return (group, year) };
    if group.is_some() && year.is_some() {
        return (group, year);
    }
    let listed = |root: &Path| {
        let install = rsf::Install::open(root).ok()?;
        install.find_pack(path).map(|c| (c.group.clone(), c.year))
    };
    let env = std::env::var_os("RBR_RSF");
    let (listed_group, listed_year) =
        rsf_root(path).and_then(listed).or_else(|| env.as_deref().map(Path::new).and_then(listed)).unwrap_or_default();
    (group.or(listed_group), year.or(listed_year))
}

/// The RSF install holding the pack at `path`: `<root>` of `<root>/rsfdata/cars/<pack>`.
fn rsf_root(path: &Path) -> Option<&Path> {
    let cars = path.parent()?;
    let rsfdata = cars.parent()?;
    let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
    (named(cars, "cars") && named(rsfdata, "rsfdata")).then(|| rsfdata.parent()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_rsf_pack_s_install_is_two_folders_up() {
        let root = rsf_root(Path::new("/games/rbr/rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip"));
        assert_eq!(root, Some(Path::new("/games/rbr")));
        assert_eq!(rsf_root(Path::new("/games/rbr/RSFdata/Cars/pack")), Some(Path::new("/games/rbr")));
        assert_eq!(rsf_root(Path::new("/home/me/packs/pack")), None);
        assert_eq!(rsf_root(Path::new("pack")), None);
    }

    /// A pack car's group and year: the flags over the install that holds the pack, which comes before `RBR_RSF`.
    #[test]
    fn a_pack_car_s_group_and_year_come_from_the_flags_else_its_install() {
        let root = std::env::temp_dir().join(format!("rbr-engine-car-{}", std::process::id()));
        let cache = root.join("rsfdata/cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::create_dir_all(root.join("rsfdata/cars/My_Car_ngp7")).unwrap();
        let files = [
            ("cars.json", r#"[{"id":"7","name":"My Car","path":"My_Car_ngp7","base_group_id":"3","carmodel_id":"1"}]"#),
            ("cargroups.json", r#"[{"id":"3","name":"Rally 2"}]"#),
            ("cars_data.json", r#"[{"car_id":"7","year":"2019"}]"#),
            ("carmodels.json", "[]"),
        ];
        for (name, text) in files {
            std::fs::write(cache.join(name), text).unwrap();
        }
        car_pack::Pack::open(&root.join("rsfdata/cars/My_Car_ngp7")).unwrap();
        let folder = "My_Car_ngp7".to_owned();
        let mut spec = rbr_car_spec::car::Car::new("My_Car_ngp7.zip");
        let zip = root.join("rsfdata/cars/My_Car_ngp7.zip");
        identify_pack(&Args::default(), &zip, &folder, &mut spec);
        assert_eq!((&spec.name, &spec.group, spec.year), (&folder, &Some("Rally 2".to_owned()), Some(2019)));
        // The flags over the install listing.
        let args = Args { car_group: Some("Group A8".into()), car_year: Some(2020), ..Args::default() };
        identify_pack(&args, &zip, &folder, &mut spec);
        assert_eq!((&spec.group, spec.year), (&Some("Group A8".to_owned()), Some(2020)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn each_physics_takes_only_its_own_setups() {
        let dir = std::env::temp_dir().join("each-physics-own-setups");
        std::fs::create_dir_all(&dir).unwrap();
        let (json, lsp) = (dir.join("tarmac_x.json"), dir.join("tarmac_x.lsp"));
        std::fs::write(&json, "{\"variant\": null, \"patch\": {}}").unwrap();
        std::fs::write(&lsp, "((\"CarSetup\"))").unwrap();
        assert!(matches!(read_setup(&json, true), Ok((None, Some(_)))));
        assert!(matches!(read_setup(&lsp, false), Ok((Some(_), None))));
        assert!(read_setup(&json, false).unwrap_err().contains("a Physical setup"));
        assert!(read_setup(&lsp, true).unwrap_err().contains("an NGP setup"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
