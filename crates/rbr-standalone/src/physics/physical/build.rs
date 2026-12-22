//! The physical car's choice and build: which car the race drives, its build from the spec's core, and the body hull
//! fitted from the car model's collision body.

use rbr_world::StageWorld;
use rbr_world::WorldHandle;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::aids::Settings;

use super::car::SETTLE_SECONDS;
use super::damage::{Damage, Zones};
use super::place::start_pose;
use crate::car_tests::Prepared;

/// The chosen car's spec, for the physical build: a pack car (`--rsf-car`/`--car-pack`, resolved into the race's
/// `car_source`, its spec imported pack -> spec), a `--car-spec` file read as it stands, or a retail slot car's
/// physics folder in NGP's `physics.rbz` (`--ngp-physics`) imported as a spec, as NGP's boot does (`rbr_ngp_car::import_retail`).
pub struct RaceCar {
    pub spec: rbr_car_spec::car::Car,
}

pub fn race_car(race: &crate::boot::Race, spec_path: Option<&std::path::Path>) -> Result<RaceCar, String> {
    if let Some(source) = &race.car_source {
        let mut spec = source.car.clone();
        if source.pack.is_some() && race.spec_setup.is_none() && race.setup.is_none() {
            if let Some(setup) = rbr_ngp_car::physical_setup::pack_default(&spec, race.surface) {
                spec.setups.insert(format!("default-{}", race.surface), setup);
            }
        }
        return Ok(RaceCar { spec });
    }
    if let Some(path) = spec_path {
        let spec = rbr_ngp_car::read_car(path).map_err(|e| format!("--car-spec {e}"))?;
        return Ok(RaceCar { spec });
    }
    if race.ngp_physics.as_os_str().is_empty() {
        return Err("--physics physical: a retail slot car needs NGP's physics.rbz (--ngp-physics), where its physics folder is; else a pack car (--rsf-car or --car-pack) or --car-spec FILE".into());
    }
    let dir = crate::boot::retail_dir(race.car)?;
    let spec = rbr_ngp_car::import_retail(&race.ngp_physics, &dir)?;
    // A slot no NGP car was installed into keeps 1.02's stock files, which state no engine (NGP 7.4.778's own archive
    // has only these; the launcher lists the slots with NGP data alone, `catalog::ngp_cars`).
    if spec.engine.torque.is_none() {
        return Err(format!("car {} ({dir}): the archive's slot holds 1.02's stock files, not an NGP car", race.car));
    }
    Ok(RaceCar { spec })
}

/// Whether our car drives `race` live: tarmac, gravel and snow, on the tyre catalogue's types for the race's tyre
/// kind (`rerbr_tyre_model::catalogue`: the brush, loose-v1 on soil for the gravel and snow types; on the ice under
/// snow stages, NGP's class 5 hard ground, the snow tyre's studs and the slip stiffnesses' fall on low friction).
pub fn drivable(race: &crate::boot::Race, _chosen: &RaceCar) -> Result<(), &'static str> {
    match race.surface {
        "tarmac" | "gravel" | "snow" => Ok(()),
        _ => Err("the physical car drives tarmac, gravel and snow stages only"),
    }
}

/// Builds the physical car for `race` (its surface's variant, and the player's setup (`--setup`: a spec setup as it
/// is, an NGP setup file through the import's mapping, `rbr_ngp_car::player`) over its default setup where the race has one) on the catalogue's type for the race's tyre kind, sized per
/// axle by the spec (a pack's tread width gives the section; what is not stated is the reference size's), the
/// profile's `engine` model.
pub fn build(race: &crate::boot::Race, chosen: &RaceCar, engine: &str) -> Result<rerbr_car_physics::Car, String> {
    let spec = match (&race.spec_setup, &race.setup) {
        (Some(setup), _) => rbr_ngp_car::player::with_spec_setup(&chosen.spec, race.surface, setup),
        (None, Some(root)) => rbr_ngp_car::player::with_player_setup(&chosen.spec, race.surface, root),
        (None, None) => {
            let prepared = crate::car_tests::catalogue_tyres(&chosen.spec, race.tyre, race.surface, None)?;
            return build_physical_car(&chosen.spec, &prepared, engine, race.surface, None);
        }
    }
    .map_err(|e| format!("--setup: {e}"))?;
    let prepared =
        crate::car_tests::catalogue_tyres(&spec, race.tyre, race.surface, Some(rbr_ngp_car::player::PLAYER))?;
    build_physical_car(&spec, &prepared, engine, race.surface, Some(rbr_ngp_car::player::PLAYER))
}

/// What [`fit_body_hull`] set: the hull's vertex count, the offset from the model's body frame to ours, and the hull's
/// bounds in our body frame (for the logs and the tests).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullFit {
    pub vertices: usize,
    pub offset: [f32; 3],
    pub low: [f32; 3],
    pub high: [f32; 3],
}

/// The body hull's vertices in our body frame: `mesh` (the model's collision body, in the model's body frame, whose wheels
/// rest at `model`) moved by the mean of `ours` less `model` over the four wheels. This is how the viewer places the
/// model's body meshes on our car (`Playback`: one rigid offset, the mean of our wheel centres less the model's wheel
/// nodes), applied to the collision body, which the car loader emits in the model's frame: the hull sits where the
/// drawn car does.
fn hull_in_our_frame(mesh: &[[f32; 3]], model: &[[f32; 3]; 4], ours: &[[f32; 3]; 4]) -> ([f32; 3], Vec<[f32; 3]>) {
    let offset: [f32; 3] = std::array::from_fn(|a| (0..4).map(|k| ours[k][a] - model[k][a]).sum::<f32>() / 4.0);
    (offset, mesh.iter().map(|v| std::array::from_fn(|a| v[a] + offset[a])).collect())
}

/// Gives `car` the shape of the car model's collision body (`c_e_body`, the mesh NGP's own body grid is built from) to
/// collide as, in place of its guessed box: the vertices of the convex hull, placed as the viewer places the model
/// ([`hull_in_our_frame`]; the viewer's first frame has the car settled on its springs at the start, so our wheel
/// centres are the settled ones: the hubs stand 6 to 12 cm higher in the body there than at their design places). The
/// car is placed and settled at the boot's start on `runner`'s world for that, and left placed there. Fails (leaving the
/// box) where the model has no collision body or wheel nodes.
pub fn fit_body_hull(
    car: &mut rerbr_car_physics::Car,
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    boot: rerbr_car_contract::CarPose,
    world: &WorldHandle,
) -> Result<HullFit, String> {
    let body = crate::boot::car_model_body(data, race)?;
    let start = start_pose(car, boot, world);
    car.place(start);
    car.settle(1.0 / 720.0, &mut StageWorld::new(world), SETTLE_SECONDS);
    let ours = car.wheels().map(|w| w.pose.centre());
    car.place(start);
    let (offset, vertices) = hull_in_our_frame(&body.vertices, &body.wheels, &ours);
    let fold = |f: fn(f32, f32) -> f32, init: f32| -> [f32; 3] {
        std::array::from_fn(|a| vertices.iter().map(|v| v[a]).fold(init, f))
    };
    let fit =
        HullFit { vertices: vertices.len(), offset, low: fold(f32::min, f32::MAX), high: fold(f32::max, f32::MIN) };
    car.set_body_hull(vertices);
    Ok(fit)
}

/// [`fit_body_hull`], reporting on stderr; the box stays where it fails. The fit, where there was one.
pub fn use_body_hull(
    car: &mut rerbr_car_physics::Car,
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    boot: rerbr_car_contract::CarPose,
    world: &WorldHandle,
) -> Option<HullFit> {
    match fit_body_hull(car, data, race, boot, world) {
        Ok(fit) => {
            eprintln!(
                "rbr-standalone: the body collides as the car model's hull ({} vertices, {:.2} x {:.2} x {:.2} m)",
                fit.vertices,
                fit.high[0] - fit.low[0],
                fit.high[1] - fit.low[1],
                fit.high[2] - fit.low[2]
            );
            Some(fit)
        }
        Err(why) => {
            eprintln!("rbr-standalone: the body keeps its box ({why})");
            None
        }
    }
}

/// The damage `race` gives `car` (`notes/physical-damage.md`): the race's level and the damage a championship carried
/// in, the zones of the car model's collision body (`fit`, where [`use_body_hull`] found it) when its maps are there,
/// else the hull's octants (labelled G, [`rerbr_car_damage::zones::octant`]).
pub fn race_damage(
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    car: &rerbr_car_physics::Car,
    fit: Option<HullFit>,
) -> Damage {
    let zones = match (crate::boot::car_model_body(data, race), fit) {
        (Ok(body), Some(fit)) if body.zones.has_maps() => Zones::Model { map: body.zones, offset: fit.offset },
        (_, Some(fit)) => Zones::Octants { centre: std::array::from_fn(|a| 0.5 * (fit.low[a] + fit.high[a])) },
        (_, None) => Zones::Octants { centre: [0.0; 3] },
    };
    eprintln!(
        "rbr-standalone: the damage ({}) takes its zones from {}",
        rbr_gameplay::race_options::DamageLevel::from_word(race.damage_level()).name(),
        if zones.is_model() {
            "the car model's collision body"
        } else {
            "the hull's octants (the model has no zone maps)"
        }
    );
    Damage::new(race.damage_level(), race.damage.clone(), car.body().mass, zones)
}

/// The aids the race's settings ask for (`race.options.aids`: the player's clutch help and automatic gears).
pub fn aids(race: &crate::boot::Race) -> Settings {
    Settings { clutch_help: race.options.aids.clutch_help, auto_gears: race.options.aids.auto_gears }
}

/// Build our physical car from a spec's core, resolved for `surface` (its variant, and the named `setup` of the spec
/// or, without, its default one on the surface: `Car::default_setup_for`). This is the one place the build
/// is called.
pub(crate) fn build_physical_car(
    spec: &rbr_car_spec::car::Car,
    prepared: &Prepared,
    engine: &str,
    surface: &str,
    setup: Option<&str>,
) -> Result<rerbr_car_physics::Car, String> {
    rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions {
            tyres: prepared.boxes(),
            engine: engine.to_string(),
            variant: spec.variant_for(surface).map(str::to_owned),
            setup: setup.or_else(|| spec.default_setup_for(surface)).map(str::to_owned),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_gameplay::setup::{CarSetup, Setup, Slot};

    const CAR: &str = "Ford_Fiesta_Rally2_ngp7";

    /// A retail slot car's spec is its physics folder in NGP's archive: every slot an NGP car was installed into
    /// builds, a slot with 1.02's stock files is refused by name, and none without the archive.
    #[test]
    fn a_retail_slot_car_builds_from_ngp_s_archive() {
        use rbr_gameplay::weather::Weather;
        let Some(archive) = std::env::var_os("RBR_NGP_PHYSICS") else { return };
        let weather =
            Weather { map: 54, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
        let race = |car| crate::boot::Race::quick_race(54, car, 4, weather, archive.clone().into());
        for car in 0..8 {
            let dir = rbr_gameplay::setup::CAR_FOLDERS[car as usize];
            let stock = !rbr_ngp_car::import_retail(std::path::Path::new(&archive), dir).unwrap().namespaces
                [rbr_ngp_car::NAMESPACE]
                .files
                .iter()
                .any(|f| f.name.eq_ignore_ascii_case("common.lsp") && f.lines.iter().any(|l| l.contains("_NGP")));
            match race_car(&race(car), None) {
                Ok(chosen) => {
                    assert!(!stock, "car {car}");
                    build(&race(car), &chosen, "curve").unwrap();
                }
                Err(e) => assert!(stock && e.contains("stock files"), "car {car}: {e}"),
            }
        }
        let bare = crate::boot::Race { ngp_physics: Default::default(), ..race(4) };
        assert!(race_car(&bare, None).is_err_and(|e| e.contains("--ngp-physics")));
    }

    #[test]
    fn only_a_pack_with_no_player_setup_gets_the_physical_gravel_default() {
        use crate::boot::{CarSource, Race};
        use rbr_gameplay::weather::Weather;

        let Some(root) = std::env::var_os("RBR_RSF") else { return };
        let name = "Ford_Fiesta_Rally3_Evo_ngp7";
        let path = std::path::Path::new(&root).join("rsfdata/cars").join(format!("{name}.zip"));
        if !path.exists() {
            return;
        }
        let pack = rbr_formats::car_pack::Pack::open(&path).unwrap();
        let car = crate::car_spec::from_pack(&pack).unwrap();
        let stock = car.setup_over_default("gravel", Default::default());
        let weather =
            Weather { map: 54, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
        let mut race = Race::quick_race(54, 0, 4, weather, "ngp".into());
        race.surface = "gravel";
        race.car_source = Some(CarSource { pack: Some(pack), name: name.into(), tyre_brand: "pirelli", car });
        let chosen = |race: &Race| race_car(race, None).unwrap().spec.setup_over_default("gravel", Default::default());
        let mut expected = stock.clone();
        expected.patch.insert("driveline.diffs.rear.lock_power".into(), 0.35.into());
        assert_ne!(expected, stock);
        assert_eq!(chosen(&race), expected);
        race.surface = "snow";
        assert_eq!(chosen(&race), stock);
        race.surface = "gravel";
        race.spec_setup = Some(stock.clone());
        assert_eq!(chosen(&race), stock);
        race.spec_setup = None;
        race.setup = Some(Vec::new());
        assert_eq!(chosen(&race), stock);
        race.setup = None;
        race.car_source.as_mut().unwrap().pack = None;
        assert_eq!(chosen(&race), stock);
    }

    /// The Fiesta Rally2's spec and its tarmac default setup and ranges, from RSF's pack; `None` (skipped) without it.
    fn fiesta() -> Option<(rbr_car_spec::car::Car, CarSetup)> {
        let root = std::env::var_os("RBR_RSF")?;
        let path = std::path::Path::new(&root).join("rsfdata/cars").join(format!("{CAR}.zip"));
        let pack = rbr_formats::car_pack::Pack::open(&path).ok()?;
        let files = pack.files().ok()?;
        let text = |name: &str| {
            let bytes = &files.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))?.1;
            Some(String::from_utf8_lossy(bytes).into_owned())
        };
        let setup = CarSetup::parse(&text("setups/d_tarmac.lsp")?, &text("r_tarmac.lsp")?).ok()?;
        Some((crate::car_spec::from_pack(&pack).ok()?, setup))
    }

    fn root(setup: &Setup) -> Vec<rbr_formats::lsp::Node> {
        let file = rbr_formats::lsp::parse(&setup.to_text()).unwrap();
        rbr_gameplay::setup::root(&file).unwrap().to_vec()
    }

    fn built(spec: &rbr_car_spec::car::Car, setup: Option<&Setup>) -> rerbr_car_physics::Car {
        match setup {
            None => {
                let prepared = crate::car_tests::catalogue_tyres(spec, 0, "tarmac", None).unwrap();
                build_physical_car(spec, &prepared, "curve", "tarmac", None).unwrap()
            }
            Some(setup) => {
                let with = rbr_ngp_car::player::with_player_setup(spec, "tarmac", &root(setup)).unwrap();
                let player = Some(rbr_ngp_car::player::PLAYER);
                let prepared = crate::car_tests::catalogue_tyres(&with, 0, "tarmac", player).unwrap();
                build_physical_car(&with, &prepared, "curve", "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap()
            }
        }
    }

    /// A wheel's running pressure (the core's `corners[w].tyre_pressure`) reaches its built tyre, as the catalogue's
    /// pressure terms move it; a wheel without one is the type's reference build.
    #[test]
    fn a_running_pressure_reaches_the_built_tyre() {
        let mut car = rbr_car_spec::car::Car::new("t");
        car.corners[0].tyre_pressure = Some(250_000.0);
        car.corners[2].tyre_pressure = Some(190_000.0);
        let crate::car_tests::Prepared::Catalogue(tyres) =
            crate::car_tests::catalogue_tyres(&car, 0, "tarmac", None).unwrap()
        else {
            panic!("the catalogue's tyres")
        };
        let k = |w: usize| tyres[w].compound.vertical.stiffness;
        assert!(k(0) > k(1) && k(2) < k(1), "{} {} {}", k(0), k(1), k(2));
        assert_eq!(format!("{:?}", tyres[1]), format!("{:?}", tyres[3]));
    }

    /// A setup with a changed spring rate and drop gear builds a car that reads them; the default setup's text builds
    /// the default car.
    #[test]
    fn a_changed_setup_builds_a_car_that_reads_it() {
        let Some((spec, defaults)) = fiesta() else { return eprintln!("RBR_RSF has no {CAR}; skipped") };
        let plain = built(&spec, None);
        let same = built(&spec, Some(&defaults.default));
        assert_eq!(same.corner(0).spring_rate, plain.corner(0).spring_rate);
        assert_eq!(same.gear_ratio(1), plain.gear_ratio(1));
        let mut edited = defaults.default;
        edited.corners[0].spring_stiffness += 5000.0;
        edited.drop_gear += 1;
        let car = built(&spec, Some(&edited));
        assert!(car.corner(0).spring_rate > plain.corner(0).spring_rate);
        assert_eq!(car.corner(1).spring_rate, plain.corner(1).spring_rate);
        assert!(car.gear_ratio(1) != plain.gear_ratio(1), "{} {}", car.gear_ratio(1), plain.gear_ratio(1));
        assert_eq!(car.gear_ratio(1) / car.gear_ratio(2), plain.gear_ratio(1) / plain.gear_ratio(2));
    }

    /// A `--setup x.json` spring on the physical build gives the same car as the `.lsp` that sets the same spring, and
    /// on NGP's boot the `.json` spring reaches the CarSetup (the text the boot walks); the rest of the car is the
    /// default's.
    #[test]
    fn a_spec_setup_builds_as_the_lsp_one_and_reaches_the_ngp_setup() {
        let Some((spec, defaults)) = fiesta() else { return eprintln!("RBR_RSF has no {CAR}; skipped") };
        let mut edited = defaults.default;
        edited.corners[0].spring_stiffness += 5000.0;
        let by_lsp = built(&spec, Some(&edited));
        let rate = by_lsp.corner(0).spring_rate;
        let want = rbr_ngp_car::player::with_player_setup(&spec, "tarmac", &root(&edited)).unwrap().setups
            [rbr_ngp_car::player::PLAYER]
            .patch["corners.LF.spring_rate"]
            .clone();
        let json = spec.setup_over_default("tarmac", [("corners.LF.spring_rate".to_owned(), want)].into());
        let with = rbr_ngp_car::player::with_spec_setup(
            &spec,
            "tarmac",
            &rbr_car_spec::car::Setup::from_json(&json.to_json()).unwrap(),
        )
        .unwrap();
        let prepared =
            crate::car_tests::catalogue_tyres(&with, 0, "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap();
        let by_json =
            build_physical_car(&with, &prepared, "curve", "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap();
        assert_eq!(by_json.corner(0).spring_rate, rate);
        assert!(rate > built(&spec, None).corner(0).spring_rate);
        for w in 1..4 {
            assert_eq!(by_json.corner(w).spring_rate, by_lsp.corner(w).spring_rate);
        }
        assert_eq!(by_json.gear_ratio(1), by_lsp.gear_ratio(1));
        // NGP: the text is the car's default CarSetup with the spring in place.
        let text = rbr_ngp_car::player::ngp_setup_text(&spec, "tarmac", &json).unwrap();
        let file = rbr_formats::lsp::parse(&text).unwrap();
        let ngp = Setup::parse(rbr_gameplay::setup::root(&file).unwrap()).unwrap();
        assert!((ngp.corners[0].spring_stiffness - edited.corners[0].spring_stiffness).abs() < 1.0);
        assert_eq!(ngp.corners[1].spring_stiffness, defaults.default.corners[1].spring_stiffness);
        // A path the car does not have is refused with a message.
        let bad = spec.setup_over_default("tarmac", [("corners.LF.nope".to_owned(), 1.0.into())].into());
        assert!(rbr_ngp_car::player::with_spec_setup(&spec, "tarmac", &bad).is_err());
    }

    /// A spec setup on the Golf, whose namespace is frozen text (`--keep-core`: no holes for the core to fill): NGP gets
    /// its default CarSetup, the core's values do not reach it, and no path is an error (the physical car reads the
    /// core).
    #[test]
    fn a_spec_setup_on_the_golf_leaves_ngp_s_frozen_setup_as_it_is() {
        let Some((spec, defaults)) = golf() else { return eprintln!("RBR_RSF has no the Golf pack; skipped") };
        let rate = spec.resolve(spec.variant_for("tarmac"), spec.default_setup_for("tarmac")).unwrap().corners[0]
            .spring_rate
            .unwrap();
        let edits = [("corners.LF.spring_rate".to_owned(), (rate + 5000.0).into())].into();
        let json = spec.setup_over_default("tarmac", edits);
        let text = rbr_ngp_car::player::ngp_setup_text(&spec, "tarmac", &json).unwrap();
        let file = rbr_formats::lsp::parse(&text).unwrap();
        let ngp = Setup::parse(rbr_gameplay::setup::root(&file).unwrap()).unwrap();
        assert_eq!(ngp.corners[0].spring_stiffness, defaults.default.corners[0].spring_stiffness);
        let camber =
            spec.setup_over_default("tarmac", [("axles.front.static_camber_deg".to_owned(), (-2.5).into())].into());
        rbr_ngp_car::player::ngp_setup_text(&spec, "tarmac", &camber).unwrap();
        // The physical car reads the core: the spring is built.
        let with = rbr_ngp_car::player::with_spec_setup(&spec, "tarmac", &json).unwrap();
        let prepared =
            crate::car_tests::catalogue_tyres(&with, 0, "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap();
        let car = build_physical_car(&with, &prepared, "curve", "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap();
        assert!(car.corner(0).spring_rate > built(&spec, None).corner(0).spring_rate);
    }

    /// The setup's steering lock reaches the core's: the rack's travel at full lock, and with it the road wheels' angle
    /// at full lock, follows it (the default setup's text gives the default's).
    #[test]
    fn a_changed_steering_lock_changes_the_road_wheel_angle_at_full_lock() {
        let Some((spec, defaults)) = fiesta() else { return eprintln!("RBR_RSF has no {CAR}; skipped") };
        let full_lock = |setup: Option<&Setup>| {
            let car = built(&spec, setup);
            let rack = match setup {
                None => spec.resolve(spec.variant_for("tarmac"), Some("default-tarmac")),
                Some(setup) => {
                    let with = rbr_ngp_car::player::with_player_setup(&spec, "tarmac", &root(setup)).unwrap();
                    with.resolve(with.variant_for("tarmac"), Some(rbr_ngp_car::player::PLAYER))
                }
            }
            .unwrap()
            .steering
            .rack_travel_at_full_lock()
            .unwrap() as f32;
            (car.kinematics(0).steer_angle(rack).abs(), car.kinematics(1).steer_angle(rack).abs())
        };
        let plain = full_lock(None);
        assert_eq!(full_lock(Some(&defaults.default)), plain);
        let mut edited = defaults.default;
        edited.steering_lock *= 0.8;
        let less = full_lock(Some(&edited));
        assert!(less.0 < 0.9 * plain.0 && less.1 < 0.9 * plain.1, "{less:?} against {plain:?}");
    }

    /// Every value the setup pages edit, stepped once, against the spec's setup patch: which core paths it reaches.
    /// Prints the table (`--nocapture`).
    #[test]
    fn every_setup_key_against_the_core() {
        let Some((spec, defaults)) = fiesta() else { return eprintln!("RBR_RSF has no {CAR}; skipped") };
        let base = &spec.setups["default-tarmac"].patch;
        let mut index = 0;
        defaults.default.clone().visit(&mut |_, _| index += 1);
        for n in 0..index {
            let (mut edited, mut label) = (defaults.default, String::new());
            let mut k = 0;
            edited.visit(&mut |s, slot| {
                if k == n {
                    let range = defaults.ranges[n];
                    label = format!("{} {}{}", s.group, s.key, s.index.map_or(String::new(), |i| format!("[{i}]")));
                    match slot {
                        Slot::Real(v) => *v = if range.up(*v) != *v { range.up(*v) } else { range.down(*v) },
                        Slot::Unsigned(v) => *v += 1,
                    }
                }
                k += 1;
            });
            let with = rbr_ngp_car::player::with_player_setup(&spec, "tarmac", &root(&edited)).unwrap();
            let patch = &with.setups[rbr_ngp_car::player::PLAYER].patch;
            let paths: Vec<&String> = patch.iter().filter(|(p, v)| base.get(*p) != Some(*v)).map(|(p, _)| p).collect();
            eprintln!("SETUPKEY {label} -> {paths:?}");
        }
    }

    /// Our Golf (`data/cars`) filled once from the RSF install's Golf pack, its core kept (`ngp-car fill --keep-core`,
    /// as `scripts/build-golf-car.sh` does), and its tarmac default setup and ranges from the namespace's files, as the
    /// launcher's setup page reads them; `None` (skipped) without the pack.
    fn golf() -> Option<(rbr_car_spec::car::Car, CarSetup)> {
        let rsf = std::path::PathBuf::from(std::env::var_os("RBR_RSF")?);
        let (mut peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(Some(&rsf)));
        peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
        if peers.is_empty() {
            return None;
        }
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
        let mut filled = rbr_ngp_car::read_car(&path).ok()?;
        rbr_ngp_car::fill::fill_ngp(&mut filled, &peers).ok()?;
        let mut car = rbr_ngp_car::read_car(&path).ok()?;
        car.namespaces.insert(rbr_ngp_car::NAMESPACE.to_owned(), rbr_ngp_car::frozen_namespace(&filled).ok()?);
        let files = rbr_ngp_car::export(&car).ok()?;
        let text = |name: &str| {
            let file = files.iter().find(|f| f.name.eq_ignore_ascii_case(name))?;
            Some(String::from_utf8_lossy(&file.bytes).into_owned())
        };
        let setup = CarSetup::parse(&text("setups/d_tarmac.lsp")?, &text("r_tarmac.lsp")?).ok()?;
        Some((car, setup))
    }

    /// The numbers that differ between two cars' JSON, by path (`corners.fl.spring_rate`, array items by index).
    fn leaves(a: &serde_json::Value, b: &serde_json::Value, path: &str, out: &mut Vec<(String, f64, f64)>) {
        use serde_json::Value::*;
        match (a, b) {
            (Object(x), Object(y)) => {
                for k in x.keys().filter(|k| y.contains_key(*k)) {
                    leaves(&x[k], &y[k], &if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, out);
                }
                // A number the first car states none of (a field serialized only when set).
                for (k, v) in y.iter().filter(|(k, v)| v.is_number() && !x.contains_key(*k)) {
                    out.push((format!("{path}.{k}"), f64::NAN, v.as_f64().unwrap()));
                }
            }
            (Array(x), Array(y)) if x.len() == y.len() => {
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    leaves(p, q, &format!("{path}[{i}]"), out);
                }
            }
            (Number(x), Number(y)) if x != y => out.push((path.to_owned(), x.as_f64().unwrap(), y.as_f64().unwrap())),
            (x, y) if x != y && !matches!((x, y), (Number(_), Number(_))) => {
                out.push((path.to_owned(), f64::NAN, f64::NAN))
            }
            _ => {}
        }
    }

    /// The resolved cars of `spec`'s own default setup and of the player's `edited` setup, and the numbers that differ.
    fn changed(spec: &rbr_car_spec::car::Car, edited: &Setup) -> Result<Vec<(String, f64, f64)>, String> {
        let with = rbr_ngp_car::player::with_player_setup(spec, "tarmac", &root(edited))?;
        let variant = spec.variant_for("tarmac");
        let json = |car: &rbr_car_spec::car::Car, setup: &str| {
            let plain = car.resolve(variant, Some(setup).filter(|s| car.setups.contains_key(*s))).unwrap();
            serde_json::to_value(plain).unwrap()
        };
        let mut out = Vec::new();
        leaves(&json(spec, "default-tarmac"), &json(&with, rbr_ngp_car::player::PLAYER), "", &mut out);
        out.retain(|(p, _, _)| !p.starts_with("setups") && !p.starts_with("namespaces") && !p.starts_with("variants"));
        Ok(out)
    }

    /// The Golf's tarmac default setup, its key `key` of wheel/axle `index` stepped `steps` times (from the range's end
    /// where the default is past it), as the setup page edits it.
    fn stepped(defaults: &CarSetup, key: &str, index: Option<usize>, steps: i32) -> Setup {
        let (mut edited, mut n) = (defaults.default, 0);
        edited.visit(&mut |s, slot| {
            if s.key == key && s.index == index {
                if let Slot::Real(v) = slot {
                    let range = defaults.ranges[n];
                    for _ in 0..steps.abs() {
                        *v = if steps > 0 { range.up(*v) } else { range.down(*v) };
                    }
                }
            }
            n += 1;
        });
        edited
    }

    /// The unedited default text gives the Golf's own default car: no patch beyond the car's own default setup's, and
    /// the same built car.
    #[test]
    fn the_golfs_default_text_is_its_default_car() {
        let Some((spec, defaults)) = golf() else { return eprintln!("RBR_RSF has no Golf pack; skipped") };
        let with = rbr_ngp_car::player::with_player_setup(&spec, "tarmac", &root(&defaults.default)).unwrap();
        assert_eq!(with.setups[rbr_ngp_car::player::PLAYER].patch, spec.setups["default-tarmac"].patch);
        let (plain, same) = (built(&spec, None), built(&spec, Some(&defaults.default)));
        for i in 0..4 {
            assert_eq!(same.corner(i).spring_rate, plain.corner(i).spring_rate);
            assert_eq!(same.corner(i).brake_max_torque, plain.corner(i).brake_max_torque);
        }
        assert_eq!(same.gear_ratio(1), plain.gear_ratio(1));
    }

    /// A spring step and a brake pressure step on the Golf change the built car by about the step (the import's own
    /// conversion to the core's rates), the one wheel or axle only, and nothing else of note.
    #[test]
    fn a_golf_spring_step_and_a_brake_step_change_the_built_car() {
        let Some((spec, defaults)) = golf() else { return eprintln!("RBR_RSF has no Golf pack; skipped") };
        let plain = built(&spec, None);
        // 10 steps of 100 N/m on the front left spring.
        let sprung = built(&spec, Some(&stepped(&defaults, "SpringStiffness", Some(0), 10)));
        let rise = sprung.corner(0).spring_rate - plain.corner(0).spring_rate;
        assert!((500.0..2000.0).contains(&rise), "a 1000 N/m step moved the spring by {rise}");
        for i in 0..4 {
            assert_eq!(sprung.corner(i).brake_max_torque, plain.corner(i).brake_max_torque);
            if i > 0 {
                assert_eq!(sprung.corner(i).spring_rate, plain.corner(i).spring_rate, "corner {i}");
            }
        }
        // 100 steps (1 MPa) more on the rear brake pressure: the rear brakes by about the pressure's ratio, the front's
        // torque as it was.
        let rear = stepped(&defaults, "MaxBrakePressureRear", None, 100);
        let braked = built(&spec, Some(&rear));
        let factor = braked.corner(2).brake_max_torque / plain.corner(2).brake_max_torque;
        assert!((1.1..1.5).contains(&factor), "the rear brake torque x{factor}");
        assert_eq!(braked.corner(0).brake_max_torque, plain.corner(0).brake_max_torque);
        assert_eq!(braked.corner(0).spring_rate, plain.corner(0).spring_rate);
    }

    /// A tyre pressure step on the Golf, whose default setups state its running pressures (its core none): the page
    /// shows the default setup's, the stepped wheel's field is the edited absolute value, the built tyre follows it,
    /// and the other wheels keep the default setup's.
    #[test]
    fn a_golf_pressure_step_sets_the_wheel_s_running_pressure() {
        let Some((spec, defaults)) = golf() else { return eprintln!("RBR_RSF has no Golf pack; skipped") };
        assert_eq!(spec.corners[0].tyre_pressure, None, "the Golf's core states no pressure");
        let own = &spec.setups["default-tarmac"].patch;
        let (mut edited, mut shown) = (defaults.default, 0.0);
        edited.visit(&mut |s, slot| {
            if let (Some(0), "Pressure", Slot::Real(v)) = (s.index, s.key.as_str(), slot) {
                shown = *v;
                *v += 30_000.0;
            }
        });
        assert_eq!(serde_json::json!(f64::from(shown)), own["corners.LF.tyre_pressure"], "the page shows the setup's");
        let with = rbr_ngp_car::player::with_player_setup(&spec, "tarmac", &root(&edited)).unwrap();
        let patch = &with.setups[rbr_ngp_car::player::PLAYER].patch;
        assert_eq!(patch["corners.LF.tyre_pressure"], serde_json::json!(f64::from(shown + 30_000.0)));
        for w in ["RF", "LR", "RR"] {
            let path = format!("corners.{w}.tyre_pressure");
            assert_eq!(patch.get(&path), own.get(&path), "{w}");
        }
        let player = Some(rbr_ngp_car::player::PLAYER);
        let built = |car, setup| match crate::car_tests::catalogue_tyres(car, 0, "tarmac", setup).unwrap() {
            crate::car_tests::Prepared::Catalogue(tyres) => tyres,
            _ => panic!("the catalogue's tyres"),
        };
        let (tyres, default) = (built(&with, player), built(&spec, None));
        let stiffness = |w: usize| tyres[w].compound.vertical.stiffness;
        assert!(stiffness(0) > stiffness(1), "{} {}", stiffness(0), stiffness(1));
        for w in 1..4 {
            assert_eq!(format!("{:?}", tyres[w]), format!("{:?}", default[w]), "wheel {w}");
        }
    }

    /// The Golf's key table: every value the setup page edits, stepped once on the filled Golf, against the resolved core
    /// of its own default setup: each number that changes, old and new. Prints it (`--nocapture`, `GOLFKEY` lines).
    #[test]
    fn every_setup_key_against_the_golfs_core() {
        let Some((spec, defaults)) = golf() else { return eprintln!("RBR_RSF has no Golf pack; skipped") };
        let mut index = 0;
        defaults.default.clone().visit(&mut |_, _| index += 1);
        for n in 0..index {
            let (mut edited, mut label) = (defaults.default, String::new());
            let mut k = 0;
            edited.visit(&mut |s, slot| {
                if k == n {
                    let range = defaults.ranges[n];
                    label = format!("{} {}{}", s.group, s.key, s.index.map_or(String::new(), |i| format!("[{i}]")));
                    match slot {
                        // A default beyond the range's end (the front rebound's) steps down.
                        Slot::Real(v) => *v = if range.up(*v) > *v { range.up(*v) } else { range.down(*v) },
                        Slot::Unsigned(v) => *v += 1,
                    }
                }
                k += 1;
            });
            let range = defaults.ranges[n];
            let line = match changed(&spec, &edited) {
                Ok(moved) => {
                    let moved: Vec<String> = moved.iter().map(|(p, a, b)| format!("{p} {a:.6} -> {b:.6}")).collect();
                    format!("{moved:?}")
                }
                Err(e) => format!("ERROR {e}"),
            };
            let mut now = None;
            let mut k = 0;
            edited.clone().visit(&mut |_, slot| {
                if k == n {
                    now = Some(match slot {
                        Slot::Real(v) => f64::from(*v),
                        Slot::Unsigned(v) => f64::from(*v),
                    });
                }
                k += 1;
            });
            eprintln!("GOLFKEY {label} [{}..{} step {}] now {now:?} -> {line}", range.min, range.max, range.step);
        }
    }
}
