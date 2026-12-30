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
/// physics folder in NGP's `physics.rbz` (`--ngp-physics`) imported as a spec (`rbr_ngp_car::import_retail`).
pub struct RaceCar {
    pub spec: rbr_car_spec::car::Car,
}

pub fn race_car(race: &crate::boot::Race, spec_path: Option<&std::path::Path>) -> Result<RaceCar, String> {
    if let Some(source) = &race.car_source {
        return Ok(RaceCar { spec: source.car.clone() });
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

/// Builds the physical car for `race` (its surface's variant, and the player's setup over its default setup where the
/// race has one) on the type its tyre set has for the race's tyre kind, sized per axle by the spec (a pack's tread width
/// gives the section; what is not stated is the reference size's), in the race's air, on its road and started at its tyre
/// temperature, the profile's `engine` model.
pub fn build(race: &crate::boot::Race, chosen: &RaceCar, engine: &str) -> Result<rerbr_car_physics::Car, String> {
    use rbr_recording::physics::{pressure_trial, PressureTrial};
    build_on_stage(race, chosen, engine, pressure_trial() == Some(PressureTrial::Dynamic))
}

fn build_on_stage(
    race: &crate::boot::Race,
    chosen: &RaceCar,
    engine: &str,
    dynamic_pressure: bool,
) -> Result<rerbr_car_physics::Car, String> {
    let tyres = |spec: &rbr_car_spec::car::Car, setup: Option<&str>| {
        let ty = rerbr_tyre_model::catalogue::of(race.tyre_set, race.tyre);
        let sized = rerbr_car_physics::catalogue::sized_on(spec, ty, race.surface, setup)?;
        Ok::<_, String>(Prepared::Catalogue(Box::new(sized)).on_stage(race, dynamic_pressure))
    };
    let on_stage = |mut car: rerbr_car_physics::Car| {
        for note in car.unlike_stated() {
            eprintln!("rbr-standalone: not as the car's file states: {note}");
        }
        car.set_air(race.air_temp);
        car
    };
    let Some(setup) = &race.spec_setup else {
        let prepared = tyres(&chosen.spec, None)?;
        return build_physical_car(&chosen.spec, &prepared, engine, race.surface, None).map(on_stage);
    };
    let spec =
        rbr_ngp_car::player::with_spec_setup(&chosen.spec, race.surface, setup).map_err(|e| format!("--setup: {e}"))?;
    let prepared = tyres(&spec, Some(rbr_ngp_car::player::PLAYER))?;
    build_physical_car(&spec, &prepared, engine, race.surface, Some(rbr_ngp_car::player::PLAYER)).map(on_stage)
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
/// rest at `model`) moved across and along by the mean of `ours` less `model` over the four wheels, and up by `origin`,
/// how high the model's origin is in our frame ([`crate::boot::Race::model_origin`]): the wheel nodes are at one ride
/// height, and the car's is its surface's. This is how the viewer places the model's body meshes on our car
/// (`Playback`), applied to the collision body, which the car loader emits in the model's frame: the hull sits where the
/// drawn car does.
fn hull_in_our_frame(
    mesh: &[[f32; 3]],
    model: &[[f32; 3]; 4],
    ours: &[[f32; 3]; 4],
    origin: f32,
) -> ([f32; 3], Vec<[f32; 3]>) {
    let mean = |a: usize| (0..4).map(|k| ours[k][a] - model[k][a]).sum::<f32>() / 4.0;
    let offset = [mean(0), mean(1), origin];
    (offset, mesh.iter().map(|v| std::array::from_fn(|a| v[a] + offset[a])).collect())
}

/// Gives `car` the shape of the car model's collision body (`c_e_body`, the mesh NGP's own body grid is built from) to
/// collide as, in place of its guessed box: the vertices of the convex hull, placed as the viewer places the model
/// ([`hull_in_our_frame`]; the viewer's first frame has the car settled on its springs at the start, so our wheel
/// centres are the settled ones: the hubs stand 6 to 12 cm higher in the body there than at their design places). The
/// car is placed and settled at the boot's start on `world` for that, and left placed there. Fails (leaving the
/// box) where the model has no collision body or wheel nodes.
pub fn fit_body_hull(
    car: &mut rerbr_car_physics::Car,
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    world: &WorldHandle,
) -> Result<HullFit, String> {
    let body = crate::boot::car_model_body(data, race)?;
    let start = start_pose(car, world);
    car.place(start);
    car.settle(1.0 / 720.0, &mut StageWorld::new(world), SETTLE_SECONDS);
    let ours = car.wheels().map(|w| w.pose.centre());
    car.place(start);
    let (offset, vertices) = hull_in_our_frame(&body.vertices, &body.wheels, &ours, race.model_origin());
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
    world: &WorldHandle,
) -> Option<HullFit> {
    match fit_body_hull(car, data, race, world) {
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

/// `chosen` for a drive of `race` on `world`: built ([`build`]), its body the car model's hull ([`use_body_hull`]), and
/// the damage it takes ([`race_damage`]).
pub fn fitted(
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    chosen: &RaceCar,
    engine: &str,
    world: &WorldHandle,
) -> Result<(rerbr_car_physics::Car, Damage), String> {
    let mut car = build(race, chosen, engine)?;
    let fit = use_body_hull(&mut car, data, race, world);
    let damage = race_damage(data, race, &car, fit);
    Ok((car, damage))
}

/// The damage `race` gives `car` (`notes/physical-damage.md`): the race's level and the damage a championship carried
/// in, the zones of the car model's collision body (`fit`, where [`use_body_hull`] found it) when its maps are there,
/// else the hull's octants (labelled G, [`rerbr_car_damage::zones::octant`]).
fn race_damage(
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
    use rbr_car_spec::fixture::checks_spec;
    use rbr_ngp_car::player::{with_spec_setup, PLAYER};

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

    /// The Fiesta Rally2's spec from RSF's pack; `None` (skipped) without it.
    fn fiesta() -> Option<rbr_car_spec::car::Car> {
        let root = std::env::var_os("RBR_RSF")?;
        let path = std::path::Path::new(&root).join("rsfdata/cars").join(format!("{CAR}.zip"));
        crate::car_spec::from_pack(&rbr_formats::car_pack::Pack::open(&path).ok()?).ok()
    }

    fn tarmac_race() -> crate::boot::Race {
        use rbr_gameplay::weather::Weather;
        let weather =
            Weather { map: 54, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
        let race = crate::boot::Race::quick_race(54, 5, 0, weather, Default::default());
        crate::boot::Race { surface: "tarmac", ..race }
    }

    /// The car starts, and restarts, on tyres at the race's tyre temperature, 35 °C unless given and never colder than
    /// its air, as worn as the race says.
    #[test]
    fn the_race_sets_the_tyres_start_temperature_and_wear() {
        let Some(spec) = checks_spec() else { return };
        let race = tarmac_race();
        let preheated = crate::boot::Race { tyre_temp: 60.0, ..race.clone() };
        let hot_day = crate::boot::Race { air_temp: 38.0, tyre_wear: [0.5, 0.25, 0.125, 0.0], ..race.clone() };
        for (race, want) in [(race, 35.0), (preheated, 60.0), (hot_day, 38.0)] {
            let mut car = build(&race, &RaceCar { spec: spec.clone() }, "curve").unwrap();
            for _ in 0..2 {
                for (tread, worn) in car.tread_reports().into_iter().zip(race.tyre_wear) {
                    assert!((tread.unwrap().tread - want).abs() < 1e-9, "{tread:?}, not {want}");
                    assert_eq!(tread.unwrap().worn, f64::from(worn));
                }
                car.renew_tyres();
            }
        }
    }

    #[test]
    fn the_pressure_trial_keeps_each_wheels_setup_through_a_leak_and_restart() {
        let Some(spec) = checks_spec() else { return };
        let edits = [
            ("corners.LF.tyre_pressure".to_owned(), 240_000.0.into()),
            ("corners.RF.tyre_pressure".to_owned(), 200_000.0.into()),
        ];
        let mut race = tarmac_race();
        race.spec_setup = Some(spec.setup_over_default("tarmac", edits.into_iter().collect()));
        let chosen = RaceCar { spec };
        let build = |race: &crate::boot::Race, dynamic| build_on_stage(race, &chosen, "curve", dynamic).unwrap();
        let fixed = build(&race, false).tyre_pressures();
        assert_eq!(&fixed[..2], &[240_000.0, 200_000.0]);
        let mut car = build(&race, true);
        let cold = car.tyre_pressures();
        assert!(cold[0] > cold[1] && cold[0] < fixed[0] && cold[1] < fixed[1], "{cold:?}");
        car.set_tyre_deflation([0.5, 0.0, 0.0, 0.0]);
        assert!(car.tyre_leaking()[0] && car.tyre_pressures()[0] < cold[0]);
        car.renew_tyres();
        assert!(!car.tyre_leaking()[0]);
        assert_eq!(car.tyre_pressures(), cold);
        race.tyre_temp = 60.0;
        assert_eq!(build(&race, false).tyre_pressures(), fixed);
        let hot = build(&race, true).tyre_pressures();
        assert!(hot[0] > fixed[0] && hot[1] > fixed[1], "{hot:?}");
    }

    #[test]
    fn pressure_at_a_warm_start_respects_a_cooler_wet_compound_and_leaves_snow_alone() {
        let Some(spec) = checks_spec() else { return };
        let chosen = RaceCar { spec };
        let mut race = tarmac_race();
        for set in [rerbr_tyre_model::catalogue::Set::Classic, rerbr_tyre_model::catalogue::Set::Pro] {
            race.tyre_set = set;
            let pressures = |kind, dynamic| {
                let race = crate::boot::Race { tyre: kind, ..race.clone() };
                build_on_stage(&race, &chosen, "curve", dynamic).unwrap().tyre_pressures()
            };
            assert!(pressures(2, true)[0] > pressures(2, false)[0]);
            assert!(pressures(3, true)[0] < pressures(3, false)[0]);
            assert_eq!(pressures(6, true), pressures(6, false));
        }
    }

    /// `spec` on its tarmac default setup.
    fn resolved(spec: &rbr_car_spec::car::Car) -> rbr_car_spec::car::Car {
        spec.resolve(spec.variant_for("tarmac"), spec.default_setup_for("tarmac")).unwrap()
    }

    /// `spec` with `edits` over its tarmac default setup as the player's.
    fn with(spec: &rbr_car_spec::car::Car, edits: &[(&str, f64)]) -> rbr_car_spec::car::Car {
        let edits = edits.iter().map(|(path, v)| ((*path).to_owned(), (*v).into())).collect();
        with_spec_setup(spec, "tarmac", &spec.setup_over_default("tarmac", edits)).unwrap()
    }

    /// The car on its tarmac default setup, or the player's where `spec` has one ([`with`]).
    fn built(spec: &rbr_car_spec::car::Car) -> rerbr_car_physics::Car {
        let setup = spec.setups.contains_key(PLAYER).then_some(PLAYER);
        let prepared = crate::car_tests::catalogue_tyres(spec, 0, "tarmac", setup).unwrap();
        build_physical_car(spec, &prepared, "curve", "tarmac", setup).unwrap()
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

    /// A setup with a changed spring rate and final drive builds a car that reads them and is the default's otherwise;
    /// a setup with no edits builds the default car.
    #[test]
    fn a_changed_setup_builds_a_car_that_reads_it() {
        for spec in fiesta().into_iter().chain(checks_spec()) {
            let (own, plain, same) = (resolved(&spec), built(&spec), built(&with(&spec, &[])));
            assert_eq!(same.corner(0).spring_rate, plain.corner(0).spring_rate);
            assert_eq!(same.gear_ratio(1), plain.gear_ratio(1));
            let rate = own.corners[0].spring_rate.unwrap();
            let drive = own.driveline.final_drive.unwrap();
            let edits = [("corners.LF.spring_rate", rate + 5000.0), ("driveline.final_drive", drive * 1.2)];
            let car = built(&with(&spec, &edits));
            assert!(car.corner(0).spring_rate > plain.corner(0).spring_rate);
            for w in 1..4 {
                assert_eq!(car.corner(w).spring_rate, plain.corner(w).spring_rate);
                assert_eq!(car.corner(w).brake_max_torque, plain.corner(w).brake_max_torque);
            }
            assert!((car.gear_ratio(1) / plain.gear_ratio(1) - 1.2).abs() < 1e-3);
        }
    }

    /// The setup's steering lock reaches the core's: the rack's travel at full lock, and with it the road wheels' angle
    /// at full lock, follows it.
    #[test]
    fn a_changed_steering_lock_changes_the_road_wheel_angle_at_full_lock() {
        const LOCK: &str = "steering.steering_wheel_lock_rad";
        let Some(spec) = fiesta() else { return eprintln!("RBR_RSF has no {CAR}; skipped") };
        let full_lock = |lock: f64| {
            let spec = with(&spec, &[(LOCK, lock)]);
            let steering = spec.resolve(spec.variant_for("tarmac"), Some(PLAYER)).unwrap().steering;
            let (car, rack) = (built(&spec), steering.rack_travel_at_full_lock().unwrap() as f32);
            [0, 1].map(|w| car.kinematics(w).steer_angle(rack).abs())
        };
        let lock = resolved(&spec).steering.steering_wheel_lock_rad.unwrap();
        let (plain, less) = (full_lock(lock), full_lock(0.8 * lock));
        assert!(less[0] < 0.9 * plain[0] && less[1] < 0.9 * plain[1], "{less:?} against {plain:?}");
    }

    /// The checks' car's core, the Golf's, states no pressure, its default setups do: an edited wheel's built tyre
    /// follows its setup's, the others keep the default setup's.
    #[test]
    fn a_golf_pressure_step_sets_the_wheel_s_running_pressure() {
        let Some(spec) = checks_spec() else { return };
        assert_eq!(spec.corners[0].tyre_pressure, None);
        let pressure = resolved(&spec).corners[0].tyre_pressure.unwrap();
        let tyres =
            |spec: &rbr_car_spec::car::Car, setup| match crate::car_tests::catalogue_tyres(spec, 0, "tarmac", setup)
                .unwrap()
            {
                crate::car_tests::Prepared::Catalogue(tyres) => tyres,
                _ => panic!("the catalogue's tyres"),
            };
        let edited = with(&spec, &[("corners.LF.tyre_pressure", pressure + 30_000.0)]);
        let (tyres, default) = (tyres(&edited, Some(PLAYER)), tyres(&spec, None));
        let stiffness = |w: usize| tyres[w].compound.vertical.stiffness;
        assert!(stiffness(0) > stiffness(1), "{} {}", stiffness(0), stiffness(1));
        for w in 1..4 {
            assert_eq!(format!("{:?}", tyres[w]), format!("{:?}", default[w]), "wheel {w}");
        }
    }

    #[test]
    fn the_hull_stands_at_the_model_s_origin_whatever_the_wheels_ride() {
        // Wheels 4 cm lower in the body than the model's nodes (a car on gravel) and 1 cm further back.
        let model = [[0.7, -2.5, 0.2], [-0.7, -2.5, 0.2], [0.7, 0.0, 0.2], [-0.7, 0.0, 0.2]];
        let ours = model.map(|[x, y, z]| [x, y + 0.01, z - 0.04]);
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        for z in [0.0, 0.12] {
            let (offset, hull) = hull_in_our_frame(&[[0.0, -1.0, 0.1]], &model, &ours, z);
            assert!(near(offset, [0.0, 0.01, z]) && near(hull[0], [0.0, -0.99, 0.1 + z]), "{offset:?} {hull:?}");
        }
    }
}
