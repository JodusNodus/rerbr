//! Our physical car in the game (`--physics physical`, `notes/physical-car.md`; the live drive's plan is
//! `notes/physical-live-plan.md`): the stage boots as today and stays the world — `StageWorld` ground and surfaces
//! for the car, the typed `DriveLine` for its progress — while the car is `rerbr-car-physics`' (built by
//! [`crate::car_tests::build_physical_car`] from the chosen car's spec core), placed at the pose the boot gave NGP's
//! car and stepped through the contract. NGP's car stays where the boot left it, parked and never stepped (no
//! contacts between the cars exist yet). The body's contacts with the stage are the world's ([`super::contacts`]),
//! resolved after each car step once [`Physical::with_contacts`] gave them the scenery.
//!
//! [`Physical`] is the car with what the game reads beside the contract (its progress, its gearing, its force
//! feedback's scale); [`PhysicalStep`] is the gameplay loop's [`PhysicsStep`] over it, one car step per game step at
//! the game's step. Everything presentation needs (the frame's car and wheel blocks, HUD, gearbox, shift points,
//! FMOD block, sound words, dash, force) is made here from the contract's reads; nothing is written into NGP's
//! image.

use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::control::CarControl;
use rbr_gameplay::game::{PhysicsStep, StepSample};
use rbr_physics::engine_driveline::drive_line::DriveLinePoint;
use rbr_physics::engine_driveline::line_search::{hermite_point_f32, tangent_lerp_f32};
use rbr_physics::stage::typed::DriveLine;
use rbr_physics::step::read::StageWorld;
use rbr_physics::step::runner::{Playback, CAR_BYTES};
use rbr_recording::gearbox::{self, Gearbox};
use rbr_recording::hud::{Hud, RaceHud};
use rbr_recording::particles::CarDamage;
use rbr_recording::shift::{self, ShiftPoints};
use rbr_recording::sound::{FmodBlock, Sound};
use rbr_recording::{pose, WHEELS, WHEEL_BYTES};
use rerbr_car_contract::{CarPhysics, CarPose, WheelRead, WorldQuery};
use rerbr_car_physics::aids::{Aids, Settings};

use super::contacts::{Contacts, StageObjects, StepContacts};
use super::rescue::Rescue;
use super::walls::Walls;

/// The physical car's own step (its `support::STEP`, 1.02's 7 ms): the headless autopilot's and the pad tests'.
/// The live game steps it at the game's step (1/720 s under NGP), one car step per game step.
pub const STEP: f32 = rerbr_car_physics::support::STEP;
/// Seconds of settling at the placement, handbrake and brake on, before the first frame (and at a restart): the
/// suspension takes the load, so the drive starts from rest rather than from the drop onto the springs.
const SETTLE_SECONDS: f32 = 2.0;
/// The water temperature the dash and the sound read, °C. A placeholder: our car has no cooling model, so it shows a
/// warm engine's coolant at a thermostat's regulated level (90 °C, a typical opening; not measured, not NGP's).
pub const WATER: f32 = 90.0;
/// `CCar` +0x17c, the drive-line parameter the viewer reads from the frame's car block (`playback/drive.rs`).
const CAR_TRACK: usize = 0x17c;
/// `CCar` +0x4b0 +0x3c, the drive's brake the viewer's brake lamps follow (`playback/drive.rs`).
const CAR_DRIVE_BRAKE: usize = 0x4b0 + 0x3c;
/// `CCar` +0x15e4, +0x9f0 and +0x1670: the countdown to the outside assistance's placement, its partial-contact flag
/// and the held control's time, the words the viewer's flip spectators read to see an assistance
/// (`rbr_render::characters::scripted::Assist`).
const CAR_ASSIST_COUNTDOWN: usize = 0x15e4;
const CAR_ASSIST_FLIPPED: usize = 0x9f0;
const CAR_ASSIST_OVERRIDE: usize = 0x1670;
/// The force feedback's scale on the column torque ([`rbr_ffb::tyre_ffb::physical_torque`]'s `scale` over the car's
/// `SteerRead`, N m): puts our car's torque in the units NGP's curve and the car's sensitivity take. Matched on tarmac
/// against NGP's own geometry levers (Fiesta Rally2, S 105, headless autopilot over 10 m/s, 2026-12-16, torque per g of
/// lateral acceleration at 0.2-0.5 g, `notes/physical-car.md` "Force feedback"): RSF 107 322 against 324, RSF 117 299
/// against 354. The torque is now the car's geometry's (its caster, scrub and KPI), so a car with little caster, the
/// Golf's 1.5 degrees, is lighter by its own geometry, not by this scale. Gravel is lighter (RSF 101: 227 against 306):
/// our loose tyre's own physics, left as it is; the per-surface sensitivity is the knob for a heavier gravel wheel.
pub const FFB_SCALE: f32 = 1.0;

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
    crate::car_tests::build_physical_car(&chosen.spec, &prepared, engine, race.surface)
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

/// The typed drive line of the booted stage: the runner's held one where it holds it, else the line built
/// from the stage's `.trk` records (the same entries).
pub fn drive_line(runner: &rbr_physics::step::runner::Runner, track: &[DriveLineRecord]) -> DriveLine {
    let held = runner.with_held(|t| t.and_then(|t| t.stage.line.as_ref().map(|(_, l)| l.clone())));
    held.unwrap_or_else(|| {
        // The `.trk` records as drive-line entries (`stage::drive_line_entries`, over the records directly).
        let points: Vec<DriveLinePoint> = track
            .iter()
            .map(|r| {
                let v = |k: usize| rbr_physics::math::vec::Vec4 {
                    x: r.vectors[k].x,
                    y: r.vectors[k].y,
                    z: r.vectors[k].z,
                    w: 0.0,
                };
                DriveLinePoint {
                    position: v(0),
                    tangent: v(1),
                    distance: r.value,
                    tag: u32::from(r.unknown_u16[0]) << 16 | u32::from(r.unknown_u16[1]),
                }
            })
            .collect();
        rbr_physics::stage::typed::Stage::build_drive_line(&points)
    })
}

pub use super::contacts::scenery;

/// The start pose for `car`: NGP's car's at the boot (its orientation, its position x/y for our centre of gravity:
/// NGP's car's position is its centre of gravity, ours is the spec's origin on the rear axle), at the car's own init
/// height over the ground sampled under its origin (the pad tests' placement), at rest.
pub fn start_pose(car: &rerbr_car_physics::Car, runner: &rbr_physics::step::runner::Runner) -> CarPose {
    let boot = rbr_physics::step::read::car_pose(runner);
    let cg = boot.rotate(car.body().cg);
    let at = [boot.position[0] - cg[0], boot.position[1] - cg[1], boot.position[2] - cg[2]];
    let world = StageWorld::new(runner);
    let ground = world.ground([at[0], at[1], at[2] + 5.0], [0.0, 0.0, -1.0], 10.0);
    let z = ground.map_or(at[2], |hit| hit.point[2] + car.origin_height_at_init());
    CarPose { position: [at[0], at[1], z], orientation: boot.orientation, velocity: [0.0; 3] }
}

/// NGP's lane test on the car at `pose` (at its centre of gravity) whose progress is `hint` on `line`: the lane
/// verdict ([`rbr_physics::car_body::assist::lane_verdict`]) on its offset from the line's point there.
fn lane_test(line: &DriveLine, hint: f32, pose: &CarPose) -> u32 {
    let (index, t) = (hint.max(0.0).trunc(), hint.max(0.0).fract());
    let point = hermite_point_f32(line, index as i32, t);
    let v = |a: [f32; 3]| rbr_physics::math::vec::Vec3 { x: a[0], y: a[1], z: a[2] };
    let d = v(std::array::from_fn(|i| pose.position[i] - point[i]));
    rbr_physics::car_body::assist::lane_verdict(d, |u| v(pose.rotate([u.x, u.y, u.z])))
}

/// The pose (at the body origin) of `car` standing at rest with its centre of gravity over `centre` (x, y), on the
/// ground found within 10 m above or below it (NGP's vote), facing along `forward`, at the car's own init height (the
/// start's placement). Tilted to the plane fitted through the ground under its four wheels (the face under the centre
/// alone can be a crest's, leaving a wheel hanging and the body on the ground), or to the face under the centre where
/// a wheel has no ground; upright where that is steeper than 60°. `None` without ground under the centre.
pub fn on_ground(
    car: &rerbr_car_physics::Car,
    world: &dyn WorldQuery,
    centre: [f32; 3],
    forward: [f32; 3],
) -> Option<CarPose> {
    use glam::{Mat3, Quat, Vec3};
    let down = |p: Vec3| world.ground([p.x, p.y, p.z + 10.0], [0.0, 0.0, -1.0], 20.0);
    let hit = down(Vec3::from_array(centre))?;
    let frame = |n: Vec3| {
        let n = if n.z > 0.5 { n } else { Vec3::Z };
        let f = Vec3::from_array(forward);
        let f = (f - n * f.dot(n)).try_normalize()?;
        let (y, z) = (-f, n);
        Some((n, Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))))
    };
    let (n, q) = frame(Vec3::from_array(hit.normal).normalize_or(Vec3::Z))?;
    let at = Vec3::from_array(hit.point);
    let under: Option<Vec<Vec3>> = car
        .wheels()
        .iter()
        .map(|w| down(at + q * Vec3::from_array(w.pose.centre())).map(|h| Vec3::from_array(h.point)))
        .collect();
    let (n, q, at) = match under.and_then(|g| plane(&g)) {
        Some((m, fitted)) => {
            let (n, q) = frame(fitted)?;
            // The fitted plane's point under the centre.
            let d = Vec3::new(at.x - m.x, at.y - m.y, 0.0);
            (n, q, Vec3::new(at.x, at.y, m.z - (fitted.x * d.x + fitted.y * d.y) / fitted.z))
        }
        None => (n, q, at),
    };
    let cg = q * Vec3::from_array(car.body().cg);
    let origin = at + n * car.origin_height_at_init() - Vec3::new(cg.x, cg.y, 0.0);
    Some(CarPose { position: origin.to_array(), orientation: q.to_array(), velocity: [0.0; 3] })
}

/// The least-squares plane `z = m.z + a (x - m.x) + b (y - m.y)` through `points` (their mean `m`) as `m` and its
/// upward unit normal; `None` when the points do not span one.
fn plane(points: &[glam::Vec3]) -> Option<(glam::Vec3, glam::Vec3)> {
    let m = points.iter().sum::<glam::Vec3>() / points.len() as f32;
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let d = *p - m;
        (xx, xy, yy, xz, yz) = (xx + d.x * d.x, xy + d.x * d.y, yy + d.y * d.y, xz + d.x * d.z, yz + d.y * d.z);
    }
    let det = xx * yy - xy * xy;
    if det.abs() < 1e-6 {
        return None;
    }
    let (a, b) = ((xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det);
    Some((m, glam::Vec3::new(-a, -b, 1.0).normalize()))
}

/// `pose` (the contract's, at the body origin) moved to the point `cg` (the body frame): the pose of the car the
/// game reads, whose position is its centre of gravity as NGP's car's is (the frame, the timing, the progress).
fn at_cg(pose: CarPose, cg: [f32; 3], angular_velocity: [f32; 3]) -> CarPose {
    let arm = pose.rotate(cg);
    let omega = pose.rotate(angular_velocity);
    let cross = [
        omega[1] * arm[2] - omega[2] * arm[1],
        omega[2] * arm[0] - omega[0] * arm[2],
        omega[0] * arm[1] - omega[1] * arm[0],
    ];
    CarPose {
        position: std::array::from_fn(|i| pose.position[i] + arm[i]),
        velocity: std::array::from_fn(|i| pose.velocity[i] + cross[i]),
        orientation: pose.orientation,
    }
}

/// The aids the race's settings ask for (`race.options.aids`: the player's clutch help and automatic gears).
pub fn aids(race: &crate::boot::Race) -> Settings {
    Settings { clutch_help: race.options.aids.clutch_help, auto_gears: race.options.aids.auto_gears }
}

/// The game's control as the physical car's: NGP's live handler's control ([`rbr_gameplay::control::ngp`]) selects a
/// gear in NGP's numbers (0 reverse, 1 neutral, 2 first); the driveline selects by the drive's (-1, 0, 1; -1 wraps,
/// and the driveline's cast back to `i32` recovers it).
pub fn car_control(c: CarControl) -> CarControl {
    match c.gear {
        Some(g) if c.flags & 0x04 != 0 => CarControl { gear: Some((g as i32 - 1) as u32), ..c },
        _ => c,
    }
}

/// The spec's gearing the reads need beside the contract: the total ratios (gear × final drive) of the forward
/// gears and of reverse, the driven wheels and the wheels' radii (the engine speed the gear gives, the gearbox
/// record).
#[derive(Clone, Debug)]
pub struct Gearing {
    forward: Vec<f32>,
    reverse: f32,
    driven: Vec<usize>,
    radii: [f32; 4],
    /// The sound's tooth counts: each forward gear's and reverse's input pinion, from the nearest whole counts to the
    /// spec's ratio ([`rbr_ngp_car::fill::teeth`]; the spec has no tooth counts).
    pinions: Vec<u32>,
    reverse_pinion: u32,
}

impl Gearing {
    pub fn of(spec: &rbr_car_spec::car::Car) -> Gearing {
        let final_drive = spec.driveline.final_drive.unwrap_or(1.0) as f32;
        let forward = spec.driveline.gear_ratios.iter().map(|r| *r as f32 * final_drive).collect();
        let reverse = spec.driveline.reverse_ratio.unwrap_or(0.0).abs() as f32 * final_drive;
        let driven = match spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd) {
            rbr_car_spec::Layout::Fwd => vec![0, 1],
            rbr_car_spec::Layout::Rwd => vec![2, 3],
            rbr_car_spec::Layout::Awd => vec![0, 1, 2, 3],
        };
        let any_radius = spec.tyre_radius.unwrap_or(0.3) as f32;
        let radii = std::array::from_fn(|i| {
            spec.tyres[i / 2].radius.map(|r| r as f32).filter(|r| *r > 0.0).unwrap_or(any_radius)
        });
        let pinion = |ratio: f64| rbr_ngp_car::fill::teeth(ratio).0;
        let pinions = spec.driveline.gear_ratios.iter().map(|r| pinion(*r)).collect();
        let reverse_pinion = spec.driveline.reverse_ratio.map_or(0, pinion);
        Gearing { forward, reverse, driven, radii, pinions, reverse_pinion }
    }

    /// The total ratio (gear × final drive) of `gear` (the drive's numbers: -1 reverse, 0 neutral), 0 out of gear.
    fn total(&self, gear: i32) -> f32 {
        match gear {
            -1 => self.reverse,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)).copied().unwrap_or(0.0),
        }
    }

    /// The input pinion's tooth count in `gear` (the drive's numbers), 0 in neutral.
    fn pinion(&self, gear: i32) -> u32 {
        match gear {
            -1 => self.reverse_pinion,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.pinions.get(g)).copied().unwrap_or(0),
        }
    }

    /// The driven wheels' mean spin, rad/s (their rim speeds over their radii).
    pub fn drive_speed(&self, wheels: &[WheelRead; 4]) -> f32 {
        let spin: f32 = self.driven.iter().map(|&i| wheels[i].rim_speed / self.radii[i]).sum();
        spin / self.driven.len().max(1) as f32
    }

    /// The engine speed forward gear `gear` gives the wheels' drive speed, rad/s (0 out of a forward gear).
    pub fn geared(&self, gear: i32, wheels: &[WheelRead; 4]) -> f32 {
        match usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)) {
            Some(ratio) => ratio * self.drive_speed(wheels),
            None => 0.0,
        }
    }

    /// The GBX1 record: the drive speed and the ratios in the HUD's gear numbers (0 reverse, 1 neutral, 2 first).
    pub fn gearbox(&self, wheels: &[WheelRead; 4]) -> Gearbox {
        let mut ratios = [0.0; gearbox::GEARS];
        ratios[0] = self.reverse;
        for (slot, ratio) in ratios[2..].iter_mut().zip(&self.forward) {
            *slot = *ratio;
        }
        let count = (2 + self.forward.len()).min(gearbox::GEARS) as u32;
        Gearbox { drive_speed: self.drive_speed(wheels), count, ratios }
    }
}

/// The TYR1 record's tyres from the tread reports (the HUD, `rbr_render::hud::telemetry::tyre_view`), in NGP's own terms.
/// What NGP's HUD value means is the temperature its grip follows (0.6 of the contact sector's surface and 0.4 of the
/// tread, its tyre step's weights); ours follows the tread's temperature alone (the makers' windows are probe readings in
/// the tread, `tread::Tread::grip_temperature`), so `surface` and `tread` both carry the tread's temperature (K): the
/// HUD shows what the grip reads, not our 0.5 mm skin's slide spikes and cooling (30 to 150 °C over a stage, not what
/// NGP's sector surface does, which stays within a few kelvin of its tread). `grip` is our factor of that temperature
/// (NGP's is its `RubMyFct`), `optimum` the middle of the compound's window (NGP's is the temperature of its best
/// `RubMyFct` entry) and `wear` the share of the tread's depth worn off (NGP's is the mean of its eight sectors'
/// 0 to 1). The carcass is not in the record, as NGP's is not. A tyre without a temperature is zeros, as NGP's wheel
/// not built.
pub fn tyre_views(reports: &[Option<rerbr_tyre_model::tread::Report>; 4]) -> [rbr_recording::tyre::Tyre; 4] {
    let kelvin = |celsius: f64| (celsius + 273.15) as f32;
    reports.map(|r| {
        r.map_or_else(rbr_recording::tyre::Tyre::default, |r| rbr_recording::tyre::Tyre {
            surface: kelvin(r.tread),
            tread: kelvin(r.tread),
            grip: r.grip as f32,
            optimum: kelvin(r.optimum),
            wear: r.worn as f32,
        })
    })
}

/// The force feedback from our car's tyres (decision 9: the only one it has): the texture's gain on the column
/// torque (the steering factor) and NGP's curve's sensitivity for the car (the boot's
/// setup word after `--ffb-sensitivity`, read once).
#[derive(Clone, Copy, Debug)]
pub struct Ffb {
    pub gain: f32,
    pub sensitivity: f32,
    /// The front axle's steering axis for the road's texture ([`Axis`]).
    pub axis: Axis,
}

/// The front axle's steering axis as the road's texture needs it: the lever (m) of a front tyre's vertical force about
/// it, for the left wheel (the right's is the mirror), and the tyre's vertical stiffness (N/m). The car's own forces
/// through the levers are the steering read's ([`rerbr_car_contract::SteerRead`]); the texture only adds the sub-mesh
/// road profile's load change through the vertical one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// The moment about the axis (up) per newton of the vertical force at the patch: the lean's jacking arm, `-(caster * scrub + kingpin * caster trail)`
    /// for small angles.
    pub vertical: f32,
    pub stiffness: f32,
}

/// The tyre's vertical stiffness the road's texture takes where the spec states none, N/m (a road tyre's 190-260 kN/m,
/// `notes/vehicle-dynamics-evidence.md`).
const VERTICAL_STIFFNESS: f32 = 200_000.0;
/// The tyre's loaded radius the axis's caster trail takes where the spec states none, m.
const LOADED_RADIUS: f64 = 0.30;

impl Axis {
    /// The axis of `spec`'s left front wheel: the line from the strut's lower ball joint to its top mount against the
    /// patch under the hub at the init pose (the levers are the unit forces' moments about it), else the stated
    /// caster, kingpin inclination and scrub radius (small angles; the figures it leaves out are zero).
    pub fn of(spec: &rbr_car_spec::car::Car) -> Axis {
        let stiffness = spec.tyres[0].vertical_stiffness.map_or(VERTICAL_STIFFNESS, |k| k as f32);
        let strut = &spec.suspension[0];
        let choice = strut.top_mount_choice.map_or(0, |c| c.max(0.0) as usize);
        let points = strut.at_init.as_ref().zip(strut.top_mounts.get(choice));
        if let Some((init, top)) = points.filter(|(init, _)| init.lower_ball_joint.is_some()) {
            let ball = init.lower_ball_joint.unwrap_or_default();
            let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
            };
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let up = sub(*top, ball);
            let length = dot(up, up).sqrt();
            if up[2] > 0.0 && length > 0.0 {
                let k = up.map(|x| x / length);
                let r = sub([init.hub[0], init.hub[1], init.contact[2]], ball);
                let lever = |force: [f64; 3]| dot(k, cross(r, force)) as f32;
                return Axis { vertical: lever([0.0, 0.0, 1.0]), stiffness };
            }
        }
        let g = &spec.axle_geometry[0];
        let (caster, kingpin, scrub) =
            (g.caster.unwrap_or(0.0), g.kingpin_inclination.unwrap_or(0.0), g.scrub_radius.unwrap_or(0.0));
        let radius = spec.tyres[0].radius.unwrap_or(LOADED_RADIUS);
        Axis { vertical: -(caster.tan() * scrub + kingpin.tan() * radius * caster.tan()) as f32, stiffness }
    }
}

impl Ffb {
    /// The force feedback for the car built from `spec` on the booted `runner`'s car: the texture's steering factor (`rack_travel_per_turn` over the steering arm), and the parked NGP car's sensitivity (its setup word, the curve's `S`).
    pub fn of(spec: &rbr_car_spec::car::Car, runner: &rbr_physics::step::runner::Runner) -> Ffb {
        let per_turn = spec.steering.rack_travel_per_turn.unwrap_or(0.0).abs() as f32;
        if per_turn == 0.0 {
            eprintln!("rbr-standalone: {}: no rack travel per turn in the spec, so no wheel force", spec.name);
        }
        Ffb {
            gain: per_turn / rerbr_car_physics::defaults::STEERING_ARM,
            sensitivity: rbr_physics::step::read::ffb_inputs(runner).max_torque,
            axis: Axis::of(spec),
        }
    }
}

/// Our physical car and what the game reads of it beside the contract.
pub struct Physical {
    pub car: rerbr_car_physics::Car,
    line: DriveLine,
    /// The drive-line parameter after the last step (the progress search's hint).
    hint: f32,
    /// The start: the placement pose and its progress.
    start: CarPose,
    start_hint: f32,
    pub gearing: Gearing,
    ffb: Option<Ffb>,
    /// The road's texture (`--ffb-surface`), folded a step at a time ([`Physical::set_texture`]).
    texture: Option<rbr_ffb::surface_ffb::Texture>,
    /// The control the last step took (the brake lamps, the FMOD block's brake).
    control: CarControl,
    /// The body's contacts with the stage (contract item 5), once [`Physical::with_contacts`] gave the scenery.
    contacts: Option<Contacts>,
    /// The `CSigCarDamage` emits of the steps since the last picture ([`Physical::take_impacts`]).
    impacts: Vec<CarDamage>,
    /// Seconds the starter's word stays up after the starter last turned the engine ([`STARTER_WORD_HOLD`]).
    starter_word: f32,
    /// The outside assistance (the call for help, the fall rescue) the game's step runs ([`PhysicalStep`]).
    rescue: Rescue,
    /// A script character's box was reached since the game's step took it ([`Physical::take_character_hit`]).
    character_hit: bool,
    /// The stage's brake walls on the car ([`Walls`]).
    walls: Walls,
    /// The player's driver aids in front of the car ([`rerbr_car_physics::aids`]); none by default (the headless
    /// drives and the closeness tests step the bare car).
    aids: Aids,
}

impl Physical {
    /// `car` (built from `spec`) on `line`, placed at `start` and settled there (`settle`'s world, at `dt`; none: as
    /// placed).
    pub fn new(
        car: rerbr_car_physics::Car,
        spec: &rbr_car_spec::car::Car,
        line: DriveLine,
        start: CarPose,
        settle: Option<(&mut dyn WorldQuery, f32)>,
    ) -> Physical {
        let body = car.body();
        let start_hint = line.progress(at_cg(start, body.cg, [0.0; 3]).position, 0.0);
        let mut physical = Physical {
            car,
            line,
            hint: start_hint,
            start,
            start_hint,
            gearing: Gearing::of(spec),
            ffb: None,
            texture: None,
            control: CarControl::default(),
            contacts: None,
            impacts: Vec::new(),
            starter_word: 0.0,
            rescue: Rescue::default(),
            character_hit: false,
            walls: Walls::default(),
            aids: Aids::new(Settings::default()),
        };
        physical.place(settle);
        physical
    }

    /// The player's driver aids (the race's clutch help and automatic gears) work in front of the car from here on.
    pub fn with_aids(mut self, settings: Settings) -> Physical {
        self.set_aids(settings);
        self
    }

    /// [`Physical::with_aids`] on a car already made.
    pub fn set_aids(&mut self, settings: Settings) {
        self.aids = Aids::new(settings);
    }

    /// The body collides with the stage from here on: `world`'s ground mesh, the fixed scenery and the props
    /// (`objects`, [`scenery`]); placed and settled again with them when `settle` is given.
    pub fn with_contacts(mut self, objects: StageObjects, settle: Option<(&mut dyn WorldQuery, f32)>) -> Physical {
        self.contacts = Some(Contacts::new(objects));
        if settle.is_some() {
            self.place(settle);
        }
        self
    }

    /// The drive line's point at the car's progress (the fall rescue's road), for the tests.
    #[cfg(test)]
    pub fn road_point(&self) -> [f32; 3] {
        let (index, t) = (self.hint.max(0.0).trunc(), self.hint.max(0.0).fract());
        hermite_point_f32(&self.line, index as i32, t)
    }

    /// The last step's contacts themselves, for the tests' traces.
    #[cfg(test)]
    pub fn found(&self) -> &[rerbr_contacts::Contact] {
        self.contacts.as_ref().map_or(&[], |c| &c.found)
    }

    /// The last step's contacts (none without [`Physical::with_contacts`]).
    pub fn contacts(&self) -> StepContacts {
        self.contacts.as_ref().map_or_else(StepContacts::default, |c| c.last)
    }

    /// The props moved since the boot or the last placement, at their poses now (the picture's SCN1 scenery: the
    /// viewer keeps a prop's last pose and draws the others at their placements).
    pub fn prop_poses(&self) -> Vec<rbr_physics::step::read::InteractivePose> {
        self.contacts.as_ref().map_or_else(Vec::new, |c| {
            c.moved_props()
                .map(|p| rbr_physics::step::read::InteractivePose {
                    handle: p.handle,
                    position: p.position,
                    orientation: p.orientation,
                })
                .collect()
        })
    }

    /// Back to the start (a restart): placed, settled with `settle`'s world at its step.
    pub fn place(&mut self, settle: Option<(&mut dyn WorldQuery, f32)>) {
        if let Some(contacts) = self.contacts.as_mut() {
            contacts.reset();
        }
        self.rescue = Rescue::default();
        self.walls = Walls::default();
        if let Some(texture) = &self.texture {
            texture.reset();
        }
        self.place_at(self.start, self.start_hint, settle);
        // A start (the first or a restart) is on new tyres: the settle's scrub left no heat or wear on them.
        self.car.renew_tyres();
    }

    /// Placed at `pose` (the contract's, at the body origin) near the drive-line parameter `hint`, settled with
    /// `settle`'s world at its step as at the start; the props stay where they are (an outside assistance).
    pub fn place_at(&mut self, pose: CarPose, hint: f32, settle: Option<(&mut dyn WorldQuery, f32)>) {
        self.car.place(pose);
        if let Some(contacts) = self.contacts.as_mut() {
            contacts.car_placed();
        }
        if let Some((world, dt)) = settle {
            let hold = CarControl { brake: 1.0, handbrake: 1.0, ..CarControl::default() };
            // Dropped from the init pose, the wheels scrub across as they rise: the tyres are let go twice on the
            // way down (`relax_tyres`), as rolling to the start would, so the car stands at its springs' height.
            let steps = (SETTLE_SECONDS / dt).round() as u32;
            for k in 0..steps {
                if k == steps / 2 || k == 3 * steps / 4 {
                    self.car.relax_tyres();
                }
                self.car.step(dt, &hold, world);
                if let Some(contacts) = self.contacts.as_mut() {
                    contacts.step(dt, &mut self.car, world);
                }
            }
        }
        self.hint = self.line.progress(self.pose().position, hint);
        self.control = CarControl::default();
        self.aids.reset();
    }

    /// Steps the car under the game's `control` (NGP's gear numbers) for `dt` against `world`; the progress after.
    pub fn step(&mut self, dt: f32, control: CarControl, world: &mut dyn WorldQuery) {
        self.control = self.aids.control(dt, car_control(control), &self.car);
        self.car.step(dt, &self.control, world);
        self.starter_word =
            if self.car.drive().cranking { STARTER_WORD_HOLD } else { (self.starter_word - dt).max(0.0) };
        self.fold_texture(dt, world);
        if let Some(contacts) = self.contacts.as_mut() {
            let hit = contacts.step(dt, &mut self.car, world);
            self.character_hit |= hit.character_hit;
            // A picture takes them; a headless run never does, so the list stops at a record's worth.
            if self.impacts.len() < rbr_recording::particles::MAX_EVENTS {
                self.impacts.extend(car_damage(&hit, self.car.body().mass));
            }
        }
        // After the body's step, as NGP's `step_car` raycasts into the walls after the solid's: the wall's clamp acts
        // on the centre of gravity.
        let (pose, mass) = (self.pose(), self.car.body().mass);
        if let Some(impulse) = self.walls.step(dt, &pose, mass, world) {
            self.car.apply_impulse(pose.position, impulse);
        }
        self.hint = self.line.progress(self.pose().position, self.hint);
    }

    /// The game's `control` before a step through the outside assistance: a call for help asks to stop first or
    /// starts the assistance ([`Rescue::control`]); the control the car takes.
    pub fn assisted(&mut self, control: CarControl) -> CarControl {
        let (pose, line, hint) = (self.pose(), &self.line, self.hint);
        self.rescue.control(control, pose.speed(), || lane_test(line, hint, &pose))
    }

    /// The assistance without the stop check (the fall rescue).
    pub fn assist(&mut self) {
        let (pose, line, hint) = (self.pose(), &self.line, self.hint);
        self.rescue.assist(|| lane_test(line, hint, &pose));
    }

    /// The assistance a script character's box gives when the assistance gate is shut ([`Rescue::assist_held`]).
    pub fn assist_held(&mut self) {
        self.rescue.assist_held();
    }

    /// Whether the last steps reached a script character's box (once for each time), cleared by the call.
    pub fn take_character_hit(&mut self) -> bool {
        std::mem::take(&mut self.character_hit)
    }

    /// After a step of `dt`: the assistance's countdown, and the placement when it runs out ([`Physical::rescue`]).
    pub fn after_assisted_step(&mut self, dt: f32, world: &mut dyn WorldQuery) {
        let on_ground = self.car.wheels().iter().filter(|w| w.on_ground).count();
        if self.rescue.after_step(dt, on_ground) {
            self.rescue(world, dt);
        }
    }

    /// The body's hits since the last picture, as the damage handler would have emitted them (PEV1's kind 1).
    pub fn take_impacts(&mut self) -> Vec<CarDamage> {
        std::mem::take(&mut self.impacts)
    }

    /// The brake walls' state: the wall contact time the game's stuck check reads, and the last step's emit.
    pub fn walls(&self) -> &Walls {
        &self.walls
    }

    /// The wall contact time cleared (the stuck check's assistance, [`rbr_gameplay::stuck`]).
    pub fn clear_wall_contact(&mut self) {
        self.walls.clear();
    }

    /// The outside assistance's code the last steps emitted, for the step's sample.
    pub fn take_outside_assistance(&mut self) -> Option<u32> {
        self.rescue.take_code()
    }

    /// The HUD's signals since the last picture: no stand-still count (NGP's stuck check is not ported), the car
    /// problem a call for help raised.
    pub fn take_hud_signals(&mut self) -> (Option<[u32; 2]>, Option<u32>) {
        (None, self.rescue.take_problem())
    }

    /// The assistance's placement: on the drive line at the car's progress (NGP's `run_countdown`: the line's
    /// point and tangent there), facing along the line, on the ground under it and settled at rest as at the start
    /// (`place_at`; the props it moved onto the road there go back to their places, the others stay). No placement
    /// where the line has no ground under it.
    pub fn rescue(&mut self, world: &mut dyn WorldQuery, dt: f32) {
        let (index, t) = (self.hint.max(0.0).trunc(), self.hint.max(0.0).fract());
        let point = hermite_point_f32(&self.line, index as i32, t);
        let tangent = tangent_lerp_f32(&self.line, index as i32, t);
        match on_ground(&self.car, world, point, tangent) {
            Some(pose) => {
                // The road cleared of the props the car moved there, which would hold it up off its wheels.
                if let Some(contacts) = self.contacts.as_mut() {
                    contacts.clear_props(&self.car, &pose);
                }
                self.place_at(pose, self.hint, Some((world, dt)));
            }
            None => {
                eprintln!("rbr-standalone: no ground under the drive line at {:.2}: the car is not placed", self.hint)
            }
        }
    }

    /// The car's pose as the game reads it: at its centre of gravity, as NGP's car's position is (the frame, the
    /// HUD, the timing and the progress read it, and the autopilot drives by it).
    pub fn pose(&self) -> CarPose {
        let body = self.car.body();
        at_cg(self.car.pose(), body.cg, body.angular_velocity)
    }

    /// The wheels' reads with their anchors from the centre of gravity (the frame's car frame, [`Physical::pose`]).
    pub fn wheels(&self) -> [WheelRead; 4] {
        let cg = self.car.body().cg;
        self.car.wheels().map(|mut w| {
            w.pose.anchor = std::array::from_fn(|i| w.pose.anchor[i] - cg[i]);
            w
        })
    }

    /// The drive-line parameter after the last step.
    pub fn parameter(&self) -> f32 {
        self.hint
    }

    /// The rev limit, rpm.
    pub fn rev_limit_rpm(&self) -> f32 {
        self.car.drive().rev_limit * 30.0 / std::f32::consts::PI
    }

    /// The force feedback from the tyres from here on.
    pub fn set_ffb(&mut self, ffb: Ffb) {
        self.ffb = Some(ffb);
    }

    /// The road's texture at `weight` (`--ffb-surface`; the pause menu's FORCE) from here on, or none.
    pub fn set_texture(&mut self, weight: Option<f32>) {
        self.texture = weight.map(rbr_ffb::surface_ffb::Texture::new);
    }

    /// Folds the step just taken into the road's texture: the synthetic sub-mesh profile's vertical force change at the
    /// surface's class about the steering axes, through [`rbr_ffb::surface_ffb`]'s filters, in NGP's torque units. The
    /// mesh term (the tyres' own forces through the levers, which NGP's texture adds because its torque filter drops
    /// them) is not added: the car's steering read already carries them unfiltered.
    fn fold_texture(&self, dt: f32, world: &dyn WorldQuery) {
        use rbr_ffb::surface_ffb::{self, CarInputs, Step};
        let (Some(texture), Some(ffb)) = (&self.texture, self.ffb) else { return };
        let pose = self.car.pose();
        let wheels = self.car.wheels();
        // Each grounded front wheel with its side (+1 left): the moment about body up of a unit force along its
        // vertical force, and its surface class.
        let fronts: Vec<(usize, f32, u32, &WheelRead)> = wheels[..2]
            .iter()
            .enumerate()
            .filter(|(_, w)| w.on_ground)
            .map(|(k, w)| (k, if k == 0 { 1.0 } else { -1.0 }, w.surface.map_or(0, |tag| world.surface(tag).class), w))
            .collect();
        let synthetic = |s: f64| -> f32 {
            fronts
                .iter()
                .map(|(k, side, class, w)| {
                    let g0 = surface_ffb::roughness([*class; 2], 0.0, 0.0);
                    let change =
                        surface_ffb::force_change(ffb.axis.stiffness, surface_ffb::elevation(g0, s, *k), w.load);
                    side * ffb.axis.vertical * change
                })
                .sum()
        };
        let forward: f32 = pose.velocity.iter().zip(pose.forward()).map(|(v, f)| v * f).sum();
        let car = CarInputs { max_torque: ffb.sensitivity, forward_speed: forward };
        // The column torque's sign, with NGP's units' scale (the road profile's calibration: `FFB_SCALE` is the tyres').
        texture.step(Step { mesh: 0.0, synthetic: &|s| -ffb.gain * synthetic(s) }, car, dt);
    }

    /// The force the wheel gets, in [-1, 1] before the player's settings: the front tyres' torque
    /// ([`rbr_ffb::tyre_ffb::physical_torque`]) and the road's texture through NGP's curve at the car's sensitivity; 0 without
    /// [`Physical::set_ffb`].
    pub fn wheel_force(&self) -> f32 {
        let Some(ffb) = self.ffb else { return 0.0 };
        rbr_physics::car_body::ffb_curve::curve(self.wheel_torque(), false, ffb.sensitivity)
    }

    /// The road's texture torque before the curve (0 without it).
    pub fn texture_torque(&self) -> f32 {
        self.texture.as_ref().map_or(0.0, rbr_ffb::surface_ffb::Texture::torque)
    }

    /// The front tyres' torque and the road's texture before the curve, in its units (0 without
    /// [`Physical::set_ffb`]).
    pub fn wheel_torque(&self) -> f32 {
        let texture = self.texture_torque();
        self.ffb.map_or(0.0, |_| {
            rbr_ffb::tyre_ffb::physical_torque(self.car.steering().steering_torque, FFB_SCALE) + texture
        })
    }

    /// The frame's car and wheel blocks (FRM1's body after the header and control): the pose, the drive-line
    /// parameter and the brake at the offsets the viewer reads, the rest zero.
    pub fn frame_bytes(&self) -> Vec<u8> {
        let mut body = vec![0; CAR_BYTES + WHEELS * WHEEL_BYTES];
        pose::put_car_pose(&mut body[..CAR_BYTES], &self.pose());
        body[CAR_TRACK..CAR_TRACK + 4].copy_from_slice(&self.hint.to_le_bytes());
        body[CAR_DRIVE_BRAKE..CAR_DRIVE_BRAKE + 4].copy_from_slice(&self.control.brake.to_le_bytes());
        let (countdown, flipped, held) = self.rescue.car_words();
        body[CAR_ASSIST_COUNTDOWN..CAR_ASSIST_COUNTDOWN + 4].copy_from_slice(&countdown.to_le_bytes());
        body[CAR_ASSIST_FLIPPED..CAR_ASSIST_FLIPPED + 4].copy_from_slice(&u32::from(flipped).to_le_bytes());
        body[CAR_ASSIST_OVERRIDE..CAR_ASSIST_OVERRIDE + 4].copy_from_slice(&held.to_le_bytes());
        for (k, wheel) in self.wheels().iter().enumerate() {
            let at = CAR_BYTES + k * WHEEL_BYTES;
            pose::put_wheel_pose(&mut body[at..at + WHEEL_BYTES], &wheel.pose);
        }
        body
    }

    /// The HUD record: the gear in the HUD's numbers (0 reverse, 1 neutral, 2 first), the engine speed (rad/s) and
    /// the speed (m/s).
    pub fn hud(&self, race: RaceHud) -> Hud {
        let drive = self.car.drive();
        Hud {
            gear: (drive.gear + 1).max(0) as u32,
            engine_speed: drive.engine_speed,
            speed: self.pose().speed(),
            race: Some(race),
        }
    }

    /// The TYR1 record's tyres (the HUD's temperatures and tread worn): see [`tyre_views`].
    pub fn tyres(&self) -> [rbr_recording::tyre::Tyre; 4] {
        tyre_views(&self.car.tread_reports())
    }

    /// The GBX1 record ([`Gearing::gearbox`] at the wheels now).
    pub fn gearbox(&self) -> Gearbox {
        self.gearing.gearbox(&self.car.wheels())
    }

    /// The SHF1 record: each forward gear's race shift point (rpm, HUD gear numbers), no downshift points, the rev
    /// limit (rpm).
    pub fn shift_points(&self) -> ShiftPoints {
        let rpm = |rad_s: f32| rad_s * 30.0 / std::f32::consts::PI;
        let top = self.car.top_gear();
        let mut up = [0.0; shift::GEARS];
        for gear in 1..top {
            if let Some(slot) = up.get_mut(gear as usize + 1) {
                *slot = rpm(self.car.shift_rpm(gear));
            }
        }
        ShiftPoints { up, down: [0.0; shift::GEARS], limit: rpm(self.car.drive().rev_limit) }
    }

    /// The FMB1 record: the gear in NGP's numbers, the brake, the transmission's speed (the driven wheels' mean
    /// rim speed, m/s) and each wheel's rim speed.
    pub fn fmod_block(&self) -> FmodBlock {
        let wheels = self.car.wheels();
        let driven = &self.gearing.driven;
        FmodBlock {
            gear: self.car.drive().gear + 1,
            brake: self.control.brake,
            transmission_speed: driven.iter().map(|&i| wheels[i].rim_speed).sum::<f32>() / driven.len().max(1) as f32,
            wheel_speeds: wheels.map(|w| w.rim_speed),
        }
    }

    /// The SND1 record over `idle` (the parked NGP car's: its engine's cylinder and turbo words, its tyres at
    /// rest, its sensors): ours are the engine speed (rad/s) and its load (the effective throttle), the speed, the
    /// water ([`WATER`]) and the gear and diff whine's words as NGP's drive fills them (`rbr_recording::sound`; a
    /// Fiesta Rally2 drive under NGP: `p[0]` the engine speed, `p[2]` the driven wheels' spin, `p[6]` the clutch's
    /// torque, `p[7]` that times the total ratio): the gearbox input speed, the gear's pinion teeth, the driven
    /// wheels' mean spin and the loads, the clutch's torque at the crank and at the diff. The diff's tooth word
    /// `p[3]` stays the parked car's (its pack's final drive row; the spec has none, and a ring count derived from the
    /// final drive's ratio alone is arbitrary). The tyre blocks, the dampers and the strut velocities are ours too
    /// ([`tyre_block`], [`damper_words`]); the parked car's slot and owner ids stay.
    pub fn sound(&self, idle: Sound) -> Sound {
        let drive = self.car.drive();
        let mut sound = Sound { speed: self.pose().speed(), water: WATER, fires: 0, speech: 0, ..idle };
        sound.engine[0] = drive.engine_speed.to_bits();
        sound.engine[1] = drive.throttle.to_bits();
        let clutch = self.car.clutch_torque();
        sound.drivetrain[0] = drive.engine_speed.to_bits();
        sound.drivetrain[1] = self.gearing.pinion(drive.gear);
        sound.drivetrain[2] = self.gearing.drive_speed(&self.car.wheels()).to_bits();
        sound.drivetrain[6] = clutch.abs().to_bits();
        sound.drivetrain[7] = (clutch * self.gearing.total(drive.gear)).abs().to_bits();
        // The starter word NGP's drive writes (`speed_factor`, 1 as a crank begins on a full battery, falling as it drains):
        // ours has no battery, so 1 while the starter turns the engine and a moment after ([`STARTER_WORD_HOLD`]); the
        // ignition sound reads its rise from 0.
        sound.drivetrain[9] = if self.starter_word > 0.0 { 1.0f32 } else { 0.0 }.to_bits();
        let (wheels, heard, pose) = (self.car.wheels(), self.car.wheel_sounds(), self.pose());
        for k in 0..4 {
            let at = pose.to_world(wheels[k].pose.anchor);
            sound.tyres[k] = tyre_block(idle.tyres[k][0], &wheels[k], &heard[k], at);
            sound.dampers[k] = damper_words(idle.dampers[k][0], &heard[k]);
            sound.strut_velocity[k] = heard[k].strut_velocity;
        }
        sound
    }

    /// The dash's inputs over `idle` (the parked NGP car's sensors: brakes, battery): the drive-line parameter, the
    /// motion, whether the engine runs, the water ([`WATER`]) and the boost are ours. The boost is the engine model's
    /// charge pressure (Pa) on a turbo car, 0 on another, as NGP's gauge reads; the `curve` model has none (0).
    pub fn dash_state(&self, idle: rbr_physics::step::read::DashState) -> rbr_physics::step::read::DashState {
        let pose = self.pose();
        let (engine, turbo) = self.car.engine_telemetry();
        let mut state = idle;
        state.parameter = self.hint;
        state.motion.position = pose.position;
        state.motion.orientation = pose.orientation;
        state.motion.linear_velocity = pose.velocity;
        state.engine_runs = self.car.drive().engine_speed > 0.0;
        state.water = WATER;
        state.boost = if turbo { engine.boost_pressure } else { 0.0 };
        state
    }

    /// The input poll's car words: the gear in use in NGP's numbers (2 first); the automatic gearbox the player's
    /// settings turned on (which, as NGP's, takes the direct gear actions out of the poll).
    pub fn poll_state(&self) -> rbr_physics::step::read::PollState {
        rbr_physics::step::read::PollState {
            car_missing: false,
            vcu_enabled: u32::from(self.aids.settings().auto_gears),
            gear_in_use: (self.car.drive().gear + 1).max(0) as u32,
        }
    }
}

/// Ours (G, presentation): how long the sound's starter word stays up after the starter last turned the engine, s. The
/// starter spins the dead engine to cranking speed in about 25 ms, shorter than a live frame can be (a picture reads
/// the word once), so the word would be missed.
const STARTER_WORD_HOLD: f32 = 0.1;

/// The emit's force per m/s of speed the hit takes off the car (G). NGP's emit is the penalty force of a contact point
/// times 0.08 (`rbr_physics::car_body::damage::impact_scale`), which grows with the car's speed loss in the step: the
/// Corolla's live emits in drive-tanner-damage ran 1030 to 1400 per m/s of speed lost in a step
/// (`rbr_render::particles::car::FORCE_PER_SPEED_DROP`, 1400), and the scream (8000, `rbr_sound::impact`) comes at a
/// loss of about 6 m/s (21 km/h) in one step. Ours resolves a hit as an impulse in a step or two, so the same
/// measure is the strongest contact's impulse over the mass: independent of the step (the impulse over the step,
/// times 0.08, was 5 times higher at the live 1/720 s than at 7 ms, and 100 to 1000 times NGP's: any hit screamed, and a
/// body resting on its side emitted every step).
const EMIT_PER_SPEED_DROP: f32 = 1400.0;
/// The damage handler's emit threshold (1.02's 500; NGP scales it per car): a lighter hit (under 0.36 m/s of speed
/// lost) emits nothing, as NGP's.
const EMIT_IMPACT: f32 = 500.0;
/// `CSigCarDamage`'s state word at an emit (`apply_impact` stores 2), which the sound plays as a ranged impact.
const IMPACT_STATE: u32 = 2;

/// The step's strongest body contact as the damage emit NGP's would make of it (ours, a conversion): the speed the
/// contact's impulse takes off a car of `mass` kg, times [`EMIT_PER_SPEED_DROP`]. `None` below [`EMIT_IMPACT`]. The
/// window code and index stay 0 (no zone is raised: the sound reads neither).
fn car_damage(hit: &StepContacts, mass: f32) -> Option<CarDamage> {
    let force = hit.strongest / mass.max(1.0) * EMIT_PER_SPEED_DROP;
    (force > EMIT_IMPACT).then_some(CarDamage { code: 0, kind: IMPACT_STATE, index: 0, force, at: hit.strongest_at })
}

/// Ours: NGP's soil flow sum times 1000 (m³/s x 1000, `tyre::noise_signal`) from our patch's drag speeds, m/s, which
/// it follows closely: NGP's Fiesta Rally2 pack on gravel (RSF stage 101 Autiovaara II, the autopilot, 12000 steps at 0
/// to 30 m/s, front left wheel under load) gave a least-squares fit `2.92 |R w + v_long| + 4.87 |v_lat|` (corr 0.988,
/// the long slip velocity alone 0.95, the tyre's force magnitude 0.35: it sits at the friction limit whenever
/// sliding). Median 2.5 and 90th percentile 12.3 there, so the gravel hits' period `50 / (sum + 0.01)` frames runs from
/// 4 to 20 frames; a freely rolling wheel (sum 0.3) one every 3 s or so, as NGP's.
const SOIL_SLIP: f32 = 2.92;
const SOIL_LATERAL: f32 = 4.87;

/// One wheel's `CSigTyreNoise` block (`rbr_recording::sound`, `tyres`) from our wheel: `slot` is the parked car's word
/// 0, `at` the wheel's centre in the world. The words `rbr-sound` reads, with NGP's meaning and ours:
/// `[4]` the scaled grip maximum `0.75 * phase + 0.5`, NGP's slip phase 1 at the friction peak and 2 sliding; ours the
/// brush's combined slip psi (1 where the patch slides whole, the force's peak for a pure slip), so the skid fades in
/// from psi 0.5 and is full at 1; `[5]` the tyre factor, the normal force (N); `[8]` the spin slip, rad/s;
/// `[9]` the contact point's speed over the ground; `[0xc..0xf]` the position; `[0x14..0x16]` the two surface ids
/// and the blend (NGP's `last_tags`); `[0x17]` the contact flag. Left 0 (the no-contact path's clear, and ours):
/// `[2]` the soil flow sum times 1000 that sets the gravel hits' rate: ours, a proxy ([`SOIL_SLIP`]). Left 0: `[1]` the
/// frame's tyre-compression term (the rumble adds 1 to it: it only matters below -1 m/s), `[0x10..]` the contact
/// velocity (unread).
fn tyre_block(slot: u32, wheel: &WheelRead, heard: &rerbr_car_physics::WheelSound, at: [f32; 3]) -> [u32; 24] {
    let mut block = [0u32; 24];
    block[0] = slot;
    for (word, v) in block[0xc..].iter_mut().zip(at) {
        *word = v.to_bits();
    }
    if wheel.on_ground {
        block[4] = (0.75 * heard.slide + 0.5).to_bits();
        block[2] = (SOIL_SLIP * heard.slip_speed + SOIL_LATERAL * heard.lateral_speed).to_bits();
        block[5] = wheel.load.to_bits();
        block[8] = heard.spin_slip.to_bits();
        block[9] = heard.ground_speed.to_bits();
        block[0x14] = heard.tags[0];
        block[0x15] = heard.tags[1];
        block[0x16] = heard.blend.to_bits();
        block[0x17] = 1;
    }
    block
}

/// One strut's damper signal words: `owner` the parked car's id, the peak (the strut's velocity, which `rbr-sound`
/// takes its frame maximum of from `strut_velocity`), the bump (the compression speed while the strut rides its
/// bump rubber, as NGP's `bump_velocity`), no droop velocity (unread), valid.
fn damper_words(owner: u32, heard: &rerbr_car_physics::WheelSound) -> [u32; 5] {
    [owner, heard.strut_velocity.to_bits(), heard.bump.to_bits(), 0, 1]
}

/// The gameplay loop's physics over our car: one car step per game substep at the game's step, the sample after
/// the step (as NGP's runner samples the car after its `StepForward`).
pub struct PhysicalStep<'a, 'w> {
    pub car: &'a mut Physical,
    pub world: &'a mut StageWorld<'w>,
    /// The booted stage's image, for the static drive-line reads.
    pub playback: &'a Playback,
    pub track: &'a [DriveLineRecord],
    pub dt: f32,
    /// The race's start is pending (the countdown): with no throttle the car stands on its brakes
    /// ([`start_hold`]).
    pub start_pending: bool,
}

/// The control in the countdown: with no throttle, foot brake and handbrake on, so the car stays where it was placed
/// (NGP's parked car holds on the start's slope; ours rolled off a 3 % slope on RSF 504 into the jump start in about
/// 5 s). With throttle the player's control as it is: a launch before the go still jumps the start.
pub fn start_hold(control: CarControl, start_pending: bool) -> CarControl {
    match start_pending && control.throttle <= 0.0 {
        true => CarControl { brake: control.brake.max(1.0), handbrake: control.handbrake.max(1.0), ..control },
        false => control,
    }
}

impl PhysicsStep for PhysicalStep<'_, '_> {
    fn step(&mut self, control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        let control = self.car.assisted(start_hold(control.unwrap_or_default(), self.start_pending));
        self.car.step(self.dt, control, self.world);
        self.car.after_assisted_step(self.dt, self.world);
        let pose = self.car.pose();
        let outside_assistance = self.car.take_outside_assistance();
        let sample = super::CarState {
            driveline_parameter: self.car.parameter(),
            velocity: pose.velocity,
            position: pose.position,
            // `CCar` +0x15f8: the body's forward velocity (`-MB560[1]`).
            notify_a_speed: {
                let forward = pose.forward();
                (0..3).map(|i| pose.velocity[i] * forward[i]).sum()
            },
        }
        .sample(self.track);
        // The walls' emit is the school's: inside an emitting wall, or across its edge.
        let emitted = self.car.walls().emitted();
        inside_step(StepSample {
            outside_assistance,
            character_hit: self.car.take_character_hit(),
            wall_inside: emitted == Some(false),
            wall_crossed: emitted == Some(true),
            wall_contact: Some(self.car.walls().contact()),
            ..sample
        });
    }

    /// The fall rescue's assist ([`Physical::assist`]): placed after the countdown, its code with the next sample.
    fn assist(&mut self) {
        self.car.assist();
    }

    fn assist_held(&mut self) {
        self.car.assist_held();
    }

    fn clear_wall_contact(&mut self) {
        self.car.clear_wall_contact();
    }

    fn drive_gear(&self) -> Option<u32> {
        Some((self.car.car.drive().gear + 1).max(0) as u32)
    }

    fn drive_line_point(&self, distance: f32) -> Option<[f32; 3]> {
        Some(super::layout::drive_line_point(self.playback, distance))
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use rbr_sound::voice::Material;
    use rerbr_car_contract::{WheelPose, WheelRead};
    use rerbr_car_physics::WheelSound;

    #[test]
    fn the_hud_reads_our_tyres_temperatures_and_wear() {
        use rerbr_tyre_model::tread::Report;
        let report = |surface: f64, tread: f64, worn: f64| Report {
            budget: Default::default(),
            surface,
            tread,
            carcass: 60.0,
            grip: 0.97,
            worn,
            optimum: 70.0,
        };
        let views = super::tyre_views(&[Some(report(95.0, 65.0, 0.02)), None, Some(report(30.0, 31.0, 0.0)), None]);
        // K, as NGP's record, both the tread's (what the grip reads), the worn share as NGP's 0 to 1, a wheel with no
        // temperature zeros.
        assert!((views[0].surface - 338.15).abs() < 1e-3 && (views[0].tread - 338.15).abs() < 1e-3);
        assert_eq!((views[0].grip, views[0].wear, views[0].optimum), (0.97, 0.02, 343.15));
        assert_eq!(views[1], rbr_recording::tyre::Tyre::default());
        // Warmer and more worn reads differently: it follows the tyre.
        assert!(views[0].tread > views[2].tread && views[0].wear > views[2].wear);
    }

    fn read(load: f32, on_ground: bool) -> WheelRead {
        WheelRead {
            pose: WheelPose {
                anchor: [0.0; 3],
                orientation: [0.0, 0.0, 0.0, 1.0],
                axle: [1.0, 0.0, 0.0],
                hub_offset: 0.0,
                roll: 0.0,
                strut_travel: 0.0,
            },
            spin: 0.0,
            rim_speed: 0.0,
            load,
            longitudinal_slip: 0.0,
            lateral_slip: 0.0,
            surface: None,
            on_ground,
            lateral_force: 0.0,
            longitudinal_force: 0.0,
            aligning_moment: 0.0,
            contact_forward_speed: 0.0,
        }
    }

    /// The first surface id whose first material is `material`, a road surface of one material.
    fn surface(material: Material) -> u32 {
        let probe = |id: u32| {
            let block = super::tyre_block(
                0,
                &read(4000.0, true),
                &WheelSound { tags: [id; 2], ..Default::default() },
                [0.0; 3],
            );
            rbr_sound::tyre::wheel(&block, &[id]).filter(|w| w.materials[0].0 == material && w.materials[1].1 == 0.0)
        };
        (1..256).find(|&id| probe(id).is_some()).unwrap()
    }

    fn heard(tag: u32, slide: f32, spin_slip: f32) -> WheelSound {
        WheelSound { tags: [tag; 2], slide, spin_slip, ground_speed: 25.0, ..Default::default() }
    }

    #[test]
    fn a_rolling_wheel_rolls_and_a_sliding_one_screeches_by_its_surface() {
        let play = |tag: u32, slide: f32, spin_slip: f32| {
            let block = super::tyre_block(7, &read(4000.0, true), &heard(tag, slide, spin_slip), [1.0, 2.0, 3.0]);
            assert_eq!((block[0], block[0x17], f32::from_bits(block[0xd])), (7, 1, 2.0));
            rbr_sound::tyre::wheel(&block, &[tag]).unwrap()
        };
        for material in [Material::Tarmac, Material::Gravel] {
            let tag = surface(material);
            let rolling = play(tag, 0.0, 0.0);
            assert_eq!(rolling.materials[0].0, material);
            assert!(rolling.materials[0].1 > 0.0, "{material:?} rolls");
            assert_eq!(rolling.skid, 0.0, "{material:?} rolling: no skid");
            let sliding = play(tag, 1.2, 40.0);
            assert_eq!(sliding.skid, 1.0, "{material:?} sliding: the skid loops are on");
            if material == Material::Tarmac {
                assert!(sliding.squeal[0] > 0.1, "{material:?} squeals {:?}", sliding.squeal);
            } else {
                assert!(sliding.skid_level[0] > 0.5, "{material:?} skids {:?}", sliding.skid_level);
            }
        }
        // Each wheel plays the surface it stands on: tarmac and gravel differ in material.
        assert_ne!(
            play(surface(Material::Tarmac), 0.0, 0.0).materials[0].0,
            play(surface(Material::Gravel), 0.0, 0.0).materials[0].0
        );
    }

    fn contacts(strongest: f32) -> super::StepContacts {
        super::StepContacts { strongest, strongest_at: [1.0, 2.0, 3.0], ..Default::default() }
    }

    #[test]
    fn a_body_hit_is_a_ranged_impact_and_a_harder_one_is_stronger() {
        use rbr_recording::particles::{read_events, Event};
        use rbr_sound::impact::Impacts;
        use rbr_sound::voice::{Command, Shot};
        // A 1200 kg body stopped at 3 m/s: 3600 N s, an emit of 4200; at 8 m/s 9600 N s, 11200 (a scream).
        let soft = super::car_damage(&contacts(3600.0), 1200.0).unwrap();
        let hard = super::car_damage(&contacts(9600.0), 1200.0).unwrap();
        assert!((soft.force - 4200.0).abs() < 1.0 && (hard.force - 11200.0).abs() < 1.0, "{soft:?} {hard:?}");
        assert_eq!((soft.kind, soft.at), (2, [1.0, 2.0, 3.0]));
        // A body resting on a face (the weight over one 1/720 s step, 16 N s) and a graze make none; no contact none.
        assert!(super::car_damage(&contacts(16.0), 1200.0).is_none());
        assert!(super::car_damage(&contacts(300.0), 1200.0).is_none());
        assert!(super::car_damage(&Default::default(), 1200.0).is_none());
        // The record round-trips through PEV1 into the impact model, which plays a ranged shot.
        let record = rbr_recording::particles::events_record(&[(rbr_recording::particles::CAR_DAMAGE, soft.payload())]);
        let [Event::CarDamage(read)] = read_events(&record[8..]).unwrap()[..] else { panic!() };
        assert_eq!(read, soft);
        let out = Impacts::new(1.0, 0.5, 20, 2).step(&[read], 3.0, true, None, || 0);
        assert!(out.iter().any(|c| matches!(c, Command::Shot { shot: Shot::Ranged(_), .. })), "{out:?}");
        // Only the hard one screams.
        assert!(!out.iter().any(|c| matches!(c, Command::Shot { shot: Shot::Scream(_), .. })), "{out:?}");
        let out = Impacts::new(1.0, 0.5, 20, 2).step(&[hard], 8.0, true, None, || 0);
        assert!(out.iter().any(|c| matches!(c, Command::Shot { shot: Shot::Scream(_), .. })), "{out:?}");
    }

    #[test]
    fn gravel_hits_come_faster_with_the_slip_and_tarmac_has_none() {
        let period = |tag: u32, slip: f32| {
            let h = WheelSound { tags: [tag; 2], slip_speed: slip, ground_speed: 20.0, ..Default::default() };
            let block = super::tyre_block(0, &read(4000.0, true), &h, [0.0; 3]);
            rbr_sound::tyre::wheel(&block, &[tag]).unwrap().grus_frames
        };
        let gravel = surface(Material::Gravel);
        let (rolling, spinning, sliding) = (period(gravel, 0.1), period(gravel, 3.0), period(gravel, 10.0));
        assert!(rolling > spinning && spinning > sliding && sliding >= 1, "{rolling} {spinning} {sliding}");
        assert_eq!(period(surface(Material::Tarmac), 10.0), 0);
    }

    #[test]
    fn a_wheel_in_the_air_has_no_contact_and_keeps_its_place() {
        let block = super::tyre_block(3, &read(0.0, false), &heard(1, 2.0, 50.0), [1.0, 2.0, 3.0]);
        assert!(rbr_sound::tyre::wheel(&block, &[1]).is_none());
        assert_eq!((block[0], f32::from_bits(block[0xc])), (3, 1.0));
    }

    #[test]
    fn a_strut_riding_its_bump_rubber_knocks() {
        use rbr_recording::sound::Sound;
        let frame = 1.0 / 60.0;
        let mut s = rbr_sound::suspension::Suspension::new([1.0; 3], [18, 8, 20]);
        let sound = |bump: f32| {
            let mut sound = Sound::default();
            for k in 0..4 {
                let h = WheelSound { strut_velocity: -bump, bump, ..Default::default() };
                sound.dampers[k] = super::damper_words(k as u32, &h);
                sound.strut_velocity[k] = h.strut_velocity;
            }
            sound
        };
        assert!(s.step(&sound(0.0), true, [0.0; 4], frame, || 0).0.is_empty());
        let (out, calls) = s.step(&sound(0.3), true, [0.0; 4], frame, || 0);
        assert!(!out.is_empty() && calls.is_empty(), "{out:?} {calls:?}");
    }

    #[test]
    fn the_rescue_tilts_to_the_plane_under_the_wheels() {
        // Four wheel contacts on a 10 % slope up +x, one 2 cm off it: the plane's normal leans back along -x.
        let g = [
            Vec3::new(1.3, 0.8, 0.13),
            Vec3::new(1.3, -0.8, 0.15),
            Vec3::new(-1.3, 0.8, -0.13),
            Vec3::new(-1.3, -0.8, -0.13),
        ];
        let (m, n) = super::plane(&g).unwrap();
        assert!((m.z - 0.005).abs() < 1e-6, "{m}");
        assert!((n.x / n.z + 0.1038).abs() < 1e-3 && n.y.abs() < 0.01 && n.z > 0.99, "{n}");
        // In a line (no plane): none.
        assert!(super::plane(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0]).is_none());
    }
}
