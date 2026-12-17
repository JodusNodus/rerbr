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

/// Builds the physical car for `race` (its surface's variant and default setup) on the catalogue's type for the
/// race's tyre kind, sized per axle by the spec (a pack's tread width gives the section; what is not stated is the
/// reference size's), the profile's `engine` model.
pub fn build(race: &crate::boot::Race, chosen: &RaceCar, engine: &str) -> Result<rerbr_car_physics::Car, String> {
    let prepared = crate::car_tests::catalogue_tyres(&chosen.spec, race.tyre, race.surface)?;
    build_physical_car(&chosen.spec, &prepared, engine, race.surface)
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

/// Build our physical car from a spec's core, resolved for `surface` (its variant and default setup:
/// `build_with`'s defaults pick `default-<variant>`). This is the one place the build is called.
pub(crate) fn build_physical_car(
    spec: &rbr_car_spec::car::Car,
    prepared: &Prepared,
    engine: &str,
    surface: &str,
) -> Result<rerbr_car_physics::Car, String> {
    rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions {
            tyres: prepared.boxes(),
            engine: engine.to_string(),
            variant: spec.variant_for(surface).map(str::to_owned),
            ..Default::default()
        },
    )
}
