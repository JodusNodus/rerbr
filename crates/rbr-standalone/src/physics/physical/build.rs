//! The physical car's choice and build: which car the race drives, its build from the spec's core, and the body hull
//! fitted from the car model's collision body.

use rbr_physics::step::read::StageWorld;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::aids::Settings;

use super::car::SETTLE_SECONDS;
use super::place::start_pose;
use crate::car_tests::Prepared;

/// The chosen car's spec, for the physical build: a pack car (`--rsf-car`/`--car-pack`, resolved into the race's
/// `car_source`, its spec imported pack -> spec) or a `--car-spec` file read as it stands.
/// A retail slot car has neither: refused, since the physical car builds from a spec's core.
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
    Err("--physics physical needs a pack car (--rsf-car or --car-pack) or --car-spec FILE: the physical car is built from its spec".into())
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

/// Builds the physical car for `race` (its surface's variant, and the player's setup (`--setup`) over its default
/// setup where the race has one: `rbr_ngp_car::player`) on the catalogue's type for the race's tyre kind, sized per
/// axle by the spec (a pack's tread width gives the section; what is not stated is the reference size's), the
/// profile's `engine` model.
pub fn build(race: &crate::boot::Race, chosen: &RaceCar, engine: &str) -> Result<rerbr_car_physics::Car, String> {
    let prepared = crate::car_tests::catalogue_tyres(&chosen.spec, race.tyre, race.surface)?;
    let Some(root) = &race.setup else {
        return build_physical_car(&chosen.spec, &prepared, engine, race.surface, None);
    };
    let spec = rbr_ngp_car::player::with_player_setup(&chosen.spec, race.surface, root)
        .map_err(|e| format!("--setup: {e}"))?;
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
    runner: &rbr_physics::step::runner::Runner,
) -> Result<HullFit, String> {
    let body = crate::boot::car_model_body(data, race)?;
    let start = start_pose(car, runner);
    car.place(start);
    car.settle(1.0 / 720.0, &mut StageWorld::new(runner), SETTLE_SECONDS);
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

/// [`fit_body_hull`], reporting on stderr; the box stays where it fails.
pub fn use_body_hull(
    car: &mut rerbr_car_physics::Car,
    data: &rbr_formats::data::Data,
    race: &crate::boot::Race,
    runner: &rbr_physics::step::runner::Runner,
) {
    match fit_body_hull(car, data, race, runner) {
        Ok(fit) => eprintln!(
            "rbr-standalone: the body collides as the car model's hull ({} vertices, {:.2} x {:.2} x {:.2} m)",
            fit.vertices,
            fit.high[0] - fit.low[0],
            fit.high[1] - fit.low[1],
            fit.high[2] - fit.low[2]
        ),
        Err(why) => eprintln!("rbr-standalone: the body keeps its box ({why})"),
    }
}

/// The aids the race's settings ask for (`race.options.aids`: the player's clutch help and automatic gears).
pub fn aids(race: &crate::boot::Race) -> Settings {
    Settings { clutch_help: race.options.aids.clutch_help, auto_gears: race.options.aids.auto_gears }
}

/// Build our physical car from a spec's core, resolved for `surface` (its variant, and the named `setup` of the spec
/// or, without, its default one: `build_with`'s defaults pick `default-<variant>`). This is the one place the build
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
            setup: setup.map(str::to_owned),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_gameplay::setup::{CarSetup, Setup, Slot};

    const CAR: &str = "Ford_Fiesta_Rally2_ngp7";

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
        let prepared = crate::car_tests::catalogue_tyres(spec, 0, "tarmac").unwrap();
        match setup {
            None => build_physical_car(spec, &prepared, "curve", "tarmac", None).unwrap(),
            Some(setup) => {
                let with = rbr_ngp_car::player::with_player_setup(spec, "tarmac", &root(setup)).unwrap();
                build_physical_car(&with, &prepared, "curve", "tarmac", Some(rbr_ngp_car::player::PLAYER)).unwrap()
            }
        }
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
}
