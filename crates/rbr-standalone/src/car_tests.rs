//! `--car-tests`: the closeness tests (`notes/physical-car.md`, decision 7). The selected `--car-pack`
//! and model, or each pack directory in the RSF survey, runs the pad manoeuvres twice —
//! NGP through [`NgpCar`](crate::physics::ngp_car::NgpCar) on the booted pad, and our physical car
//! built from the same pack's spec core — our car runs only our own engine and tyre models.
//! Usage: `--ct-pairing paired|experimental|all|both|plain|brush` (default `paired`, experimental and bare NGP against the same physical build): `experimental`,
//! NGP on `Profile::EXPERIMENTAL` (the `realistic` engine, the brush tyre at the model's tuning, its aero, 17 %
//! four-wheel-drive loss, rate-preserving path) against our car on the `realistic` engine and the calibrated
//! brush (`brush-ngp`); `plain`, our car on our brush (`--ct-tyre catalogue|brush-default|brush-ngp`, default `brush-ngp`; the catalogue's type sized by the spec)
//! against bare NGP; `brush`, the attribution pairing, our car on the calibrated brush against NGP on the same
//! brush through `ngp-brush` (`both` is plain+brush, `all` all three). `--ct-engine curve|realistic` overrides our
//! engine in every pairing (otherwise `realistic` in `paired` and `experimental`, `curve` in the others). The report's headline
//! bar is the first pairing run's.
//! (`rerbr-car-tests`) compares them metric by metric against the noise floor and the note's bands.
//!
//! NGP has no placement path from `Playback` (`NgpCar::place` is unimplemented: no boot, pad-start
//! or restart path places the car at an arbitrary pose), so each run restarts from the boot
//! snapshot at the pad start (bit-exact), and the noise floor's start-pose perturbation is omitted
//! (its steering perturbation alone is reported). The physical car is placed at the pad start pose
//! header each run. The launch (accel, top), braking and coast run NGP with clutch help off, as `harness/brake_test.py`
//! drives them (the pedal must declutch, and launch under the same clutch law as ours); the other tests run with the runner's aids (the pad
//! runs' defaults unless `--clutch-help` and friends say otherwise), recorded in the report.

use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rbr_formats::car_pack;
use rbr_formats::data::Data;
use rbr_physics::step::read::StageWorld;
use rbr_physics::step::runner::{RunSnapshot, Runner};
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_tests::manoeuvre::{Kind, Manoeuvre};
use rerbr_car_tests::metrics::StageSample as MetricSample;
use rerbr_car_tests::metrics::{
    analyse_brake, analyse_circle, analyse_coast, analyse_pace, analyse_ramp, analyse_rest, analyse_roll,
    analyse_stage, analyse_step, brake_pedal_toward, stage_speed_rms, Brake, Circle, Coast, Pace, Ramp, Rest, Roll,
    StageRun, Step, FRACTIONS, RAMP_RATE,
};
use rerbr_car_tests::report::{Band, Report, Row};
use rerbr_car_tests::schedules::{run_pad, run_rest, run_straight, StraightMode, STEER_STEP};
use rerbr_car_tests::trace::Trace;

use crate::args::Args;
use crate::physics::ngp_car::NgpCar;
use crate::physics::physical::build_physical_car;
use crate::physics::{boot_playback, run_guarded, why};
use crate::stage::StageData;

/// The physical car's step (its `support::STEP`).
const PHYS_STEP: f32 = rerbr_car_physics::support::STEP;
/// Entry speed of the handling manoeuvres, km/h (`handling.py`'s `--speed`).
const ENTRY_KMH: f64 = 80.0;
/// NGP's brake-in-turn pedal: `handling.py` derives it per car from a straight-line sweep (its
/// medium level is 0.6 of the limit pedal, typically 0.4); NGP's car holds 0.4.
const BRAKE_TURN_PEDAL: f32 = 0.4;
/// Our car brakes in the turn to NGP's deceleration, not its pedal (ISO 7975 compares at one mean deceleration):
/// at most this many runs, the pedal moved toward NGP's `decel1` ([`brake_pedal_toward`]) until within
/// [`BRAKE_TURN_MATCH`] of it; the closest run counts.
const BRAKE_TURN_TRIES: usize = 4;
const BRAKE_TURN_MATCH: f64 = 0.02;
/// The stage test's cars (`--ct-tests stage` without `--ct-cars`): one per layout, the slice-4 starters.
const STAGE_CARS: [&str; 3] = ["Ford_Fiesta_Rally2_ngp7", "Citroen_C2_GT_S1600_ngp6", "Alpine_A110_Rally_RGT_ngp6"];
/// The stage test's stages and the distance driven from the start line: RSF 504 (tarmac), 345 (gravel) and 615
/// (Kaihuavaara, snow), the first 5 km (or the finish where shorter).
const STAGE_IDS: [u32; 3] = [504, 345, 615];
const STAGE_TARGET_M: f64 = 5000.0;
/// The lift and brake-in-turn bands' absolute floors: yaw rate change (deg/s) and sideslip change (deg) at 1 s.
const TURN_DR_FLOOR: f64 = 1.0;
const TURN_DB_FLOOR: f64 = 0.5;
/// Threshold braking's slip target (`brake_test.py`'s runs hold K; 0.2 is its middle).
const THRESHOLD_SLIP: f32 = 0.2;

mod ffb;
use rerbr_car_tests::schedules::trail;

/// `--car-tests` entry: the guarded run, the report files under `--out`.
pub fn run(args: &mut Args, data: &Data, stage: &StageData) -> ExitCode {
    let r = run_guarded("the car tests", || run_inner(args, data, stage));
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rbr-standalone: {e}");
            ExitCode::FAILURE
        }
    }
}

/// One pack car to test: its folder and its spec core (for the physical car, the layout and drag).
struct Entry {
    name: String,
    spec: rbr_car_spec::car::Car,
    /// The pack's files (for the tyre preparation: the pack wheels' Tyre values).
    files: Vec<rbr_ngp_car::PackFile>,
    drag_b: f64,
    layout: String,
}

/// One comparison: the report's label, NGP's profile and our car's tyre choice (the `--ct-tyre`
/// override in `plain`, else `brush-ngp`; the `brush` attribution pairing is always `brush-ngp`).
struct Pairing {
    label: &'static str,
    profile: crate::profile::Profile,
    tyre: String,
    /// Our car's engine model: the pairing's (`realistic` in `experimental`), `--ct-engine` overriding.
    engine: String,
}

/// Paired comparisons keep the physical build fixed and vary only the reference.
/// Explicit single-profile and attribution runs retain their existing defaults.
fn comparisons(args: &Args) -> Vec<Pairing> {
    use crate::profile::Profile;
    let selected = args.ct_pairing.as_deref().unwrap_or("paired");
    let profiles: &[(&str, Profile)] = match selected {
        "paired" => &[("experimental", Profile::EXPERIMENTAL), ("plain", Profile::NGP)],
        "both" => &[("plain", Profile::NGP), ("brush", Profile::NGP_BRUSH)],
        "all" => &[("experimental", Profile::EXPERIMENTAL), ("plain", Profile::NGP), ("brush", Profile::NGP_BRUSH)],
        "plain" => &[("plain", Profile::NGP)],
        "brush" => &[("brush", Profile::NGP_BRUSH)],
        "experimental" => &[("experimental", Profile::EXPERIMENTAL)],
        _ => unreachable!("validated --ct-pairing"),
    };
    profiles
        .iter()
        .map(|&(label, profile)| {
            let engine =
                if selected == "paired" || label == "experimental" { Profile::EXPERIMENTAL.engine } else { "curve" };
            let tyre = if label == "brush" { "brush-ngp" } else { args.ct_tyre.as_deref().unwrap_or("brush-ngp") };
            Pairing { label, profile, tyre: tyre.into(), engine: args.ct_engine.as_deref().unwrap_or(engine).into() }
        })
        .collect()
}

#[derive(Clone)]
struct BrakeTrial {
    pedal: f32,
    steer: f64,
    reference_inputs: bool,
    circle: Circle,
}

/// Every metric one car measured with one car physics (NGP's, ours, or a perturbed NGP run).
#[derive(Clone, Default)]
struct CarMetrics {
    trail: Vec<trail::Sample>,
    rest: Option<Rest>,
    pace: Option<Pace>,
    brake100: Option<Brake>,
    brake150: Option<Brake>,
    brake100t: Option<Brake>,
    coast: Option<Coast>,
    ramp: Option<Ramp>,
    roll: Option<Roll>,
    step_low: Option<Step>,
    step_high: Option<Step>,
    lift: Option<Circle>,
    brake_turn: Option<Circle>,
    brake_trials: Vec<BrakeTrial>,
    /// The steering the lift/brake circle was steered at (the accepted probe share's), and that share of the
    /// car's own peak g.
    lift_amp: Option<f64>,
    lift_share: Option<f64>,
}

/// A metric's read from a car's metrics.
type Getter = Box<dyn Fn(&CarMetrics) -> Option<f64>>;

/// A metric's place in the report: its test, unit, subsystem, band and read from a car's metrics.
struct Spec {
    test: String,
    metric: String,
    unit: String,
    subsystem: String,
    band: Band,
    get: Getter,
}

const SUSP: &str = "suspension";
const ENG: &str = "engine+driveline";
const BRK: &str = "brakes";
const TYRE: &str = "tyres+aero";
const HAND: &str = "suspension+steering";

fn specs() -> Vec<Spec> {
    let mut v: Vec<Spec> = Vec::new();
    let mut add = |test: &str, metric: &str, unit: &str, subsystem: &str, band: Band, get: Getter| {
        v.push(Spec {
            test: test.into(),
            metric: metric.into(),
            unit: unit.into(),
            subsystem: subsystem.into(),
            band,
            get,
        });
    };
    add("rest", "cg_height", "m", SUSP, Band::abs(0.005), Box::new(|m| m.rest.map(|r| r.cg_height)));
    for (k, w) in ["fl", "fr", "rl", "rr"].iter().enumerate() {
        add(
            "rest",
            &format!("hub_height_{w}"),
            "m",
            SUSP,
            Band::abs(0.005),
            Box::new(move |m| m.rest.map(|r| r.hub_height[k])),
        );
        add("rest", &format!("load_{w}"), "N", SUSP, Band::rel(0.02), Box::new(move |m| m.rest.map(|r| r.load[k])));
    }
    add("rest", "load_sum", "N", SUSP, Band::rel(0.02), Box::new(|m| m.rest.map(|r| r.load_sum)));
    add("accel", "t60", "s", ENG, Band::rel(0.04), Box::new(|m| m.pace.and_then(|p| p.t60)));
    add("accel", "t100", "s", ENG, Band::rel(0.04), Box::new(|m| m.pace.and_then(|p| p.t100)));
    add("accel", "t150", "s", ENG, Band::rel(0.04), Box::new(|m| m.pace.and_then(|p| p.t150)));
    add("accel", "t400", "s", ENG, Band::rel(0.04), Box::new(|m| m.pace.and_then(|p| p.t400)));
    add("top", "vtop", "km/h", ENG, Band::rel(0.02), Box::new(|m| m.pace.map(|p| p.vtop_kmh)));
    add("top", "t90_98", "s", ENG, Band::rel(0.10), Box::new(|m| m.pace.and_then(|p| p.t90_98)));
    add("brake100", "dist", "m", BRK, Band::rel(0.05), Box::new(|m| m.brake100.map(|b| b.dist)));
    add("brake100", "decel_flat", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake100.map(|b| b.decel_flat)));
    add("brake100", "band32", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake100.and_then(|b| b.band32)));
    add("brake100", "band64", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake100.and_then(|b| b.band64)));
    add("brake150", "dist", "m", BRK, Band::rel(0.05), Box::new(|m| m.brake150.map(|b| b.dist)));
    add("brake150", "decel_flat", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake150.map(|b| b.decel_flat)));
    add("brake150", "band32", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake150.and_then(|b| b.band32)));
    add("brake150", "band64", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake150.and_then(|b| b.band64)));
    add("brake150", "band100", "m/s\u{b2}", BRK, Band::rel(0.05), Box::new(|m| m.brake150.and_then(|b| b.band100)));
    add("brake-threshold", "dist", "m", BRK, Band::rel(0.05), Box::new(|m| m.brake100t.map(|b| b.dist)));
    add(
        "brake-threshold",
        "decel_flat",
        "m/s\u{b2}",
        BRK,
        Band::rel(0.05),
        Box::new(|m| m.brake100t.map(|b| b.decel_flat)),
    );
    add(
        "brake-threshold",
        "band32",
        "m/s\u{b2}",
        BRK,
        Band::rel(0.05),
        Box::new(|m| m.brake100t.and_then(|b| b.band32)),
    );
    add(
        "brake-threshold",
        "band64",
        "m/s\u{b2}",
        BRK,
        Band::rel(0.05),
        Box::new(|m| m.brake100t.and_then(|b| b.band64)),
    );
    add("coast", "crr", "-", TYRE, Band::rel(0.10), Box::new(|m| m.coast.map(|c| c.crr)));
    add("coast", "crr_free", "-", TYRE, Band::rel(0.10), Box::new(|m| m.coast.map(|c| c.crr_free)));
    add("coast", "b_free", "1/m", TYRE, Band::rel(0.10), Box::new(|m| m.coast.map(|c| c.b_free)));
    add("circle", "peak_g", "g", HAND, Band::rel(0.05), Box::new(|m| m.ramp.as_ref().map(|r| r.peak)));
    add("circle", "steer04", "-", HAND, Band::rel(0.10), Box::new(|m| m.ramp.as_ref().and_then(|r| r.steer04)));
    add("circle", "steer09", "-", HAND, Band::rel(0.10), Box::new(|m| m.ramp.as_ref().and_then(|r| r.steer09)));
    add("circle", "beta_peak", "deg", HAND, Band::abs(1.0), Box::new(|m| m.ramp.as_ref().map(|r| r.beta_peak)));
    add("circle", "dgdt", "g/s", HAND, Band::rel(0.10), Box::new(|m| m.ramp.as_ref().and_then(|r| r.dgdt)));
    add(
        "circle",
        "verdict",
        "us=1",
        HAND,
        Band::abs(0.0),
        Box::new(|m| m.ramp.as_ref().map(|r| if r.os { 0.0 } else { 1.0 })),
    );
    // The understeer gradient (steer per g between 0.4 g and 0.9 of the peak, fraction of lock
    // per g): the note's deg/g band has no per-car lock in the contract, so the 10 % band stands.
    add(
        "circle",
        "understeer_gradient",
        "-/g",
        HAND,
        Band::rel(0.10),
        Box::new(|m| {
            m.ramp.as_ref().and_then(|r| match (r.steer04, r.steer09) {
                (Some(a), Some(b)) if 0.9 * r.peak > 0.4 => Some((b - a) / (0.9 * r.peak - 0.4)),
                _ => None,
            })
        }),
    );
    add("roll", "roll04", "rad", SUSP, Band::rel(0.15), Box::new(|m| m.roll.and_then(|r| r.roll04)));
    add("roll", "roll08", "rad", SUSP, Band::rel(0.15), Box::new(|m| m.roll.and_then(|r| r.roll08)));
    add("roll", "pitch04", "rad", SUSP, Band::rel(0.15), Box::new(|m| m.roll.and_then(|r| r.pitch04)));
    add("roll", "pitch08", "rad", SUSP, Band::rel(0.15), Box::new(|m| m.roll.and_then(|r| r.pitch08)));
    for (k, w) in ["fl", "fr", "rl", "rr"].iter().enumerate() {
        add(
            "roll",
            &format!("travel_{w}04"),
            "m",
            SUSP,
            Band::abs(0.005),
            Box::new(move |m| m.roll.and_then(|r| r.travel04).map(|t| t[k])),
        );
        add(
            "roll",
            &format!("travel_{w}08"),
            "m",
            SUSP,
            Band::abs(0.005),
            Box::new(move |m| m.roll.and_then(|r| r.travel08).map(|t| t[k])),
        );
    }
    add("step-low", "yaw_gain", "deg/s", HAND, Band::rel(0.10), Box::new(|m| m.step_low.map(|s| s.yaw_gain)));
    add("step-low", "t90_yaw", "s", HAND, Band::rel(0.20), Box::new(|m| m.step_low.and_then(|s| s.t90)));
    add("step-low", "overshoot", "pt", HAND, Band::abs(5.0), Box::new(|m| m.step_low.map(|s| s.overshoot)));
    add("step-low", "beta_ss", "deg", HAND, Band::abs(1.0), Box::new(|m| m.step_low.map(|s| s.beta)));
    add("step-high", "yaw_gain", "deg/s", HAND, Band::rel(0.10), Box::new(|m| m.step_high.map(|s| s.yaw_gain)));
    add("step-high", "t90_yaw", "s", HAND, Band::rel(0.20), Box::new(|m| m.step_high.and_then(|s| s.t90)));
    add("step-high", "overshoot", "pt", HAND, Band::abs(5.0), Box::new(|m| m.step_high.map(|s| s.overshoot)));
    add("step-high", "beta_ss", "deg", HAND, Band::abs(1.0), Box::new(|m| m.step_high.map(|s| s.beta)));
    // Lift and brake in a turn: ±20 % of NGP's change, at least `TURN_DR_FLOOR`/`TURN_DB_FLOOR` (a share of a change
    // near nothing is no band: NGP's 0.07 deg/s left a 0.013 deg/s tolerance).
    let (dr, db) = (Band { rel: 0.20, abs: TURN_DR_FLOOR }, Band { rel: 0.20, abs: TURN_DB_FLOOR });
    add("lift", "dr1", "deg/s", HAND, dr, Box::new(|m| m.lift.map(|c| c.dr1)));
    add("lift", "db1", "deg", HAND, db, Box::new(|m| m.lift.map(|c| c.db1)));
    add("brake-turn", "dr1", "deg/s", HAND, dr, Box::new(|m| m.brake_turn.map(|c| c.dr1)));
    add("brake-turn", "db1", "deg", HAND, db, Box::new(|m| m.brake_turn.map(|c| c.db1)));
    // Matched by our pedal (`BRAKE_TURN_TRIES`): the row shows how close the match came.
    add("brake-turn", "decel1", "m/s2", BRK, Band::rel(0.05), Box::new(|m| m.brake_turn.map(|c| c.decel1)));
    v
}

/// A world that answers nothing (NGP's car steps on its own world).
struct NoWorld;
impl WorldQuery for NoWorld {
    fn ground(&self, _from: [f32; 3], _dir: [f32; 3], _len: f32) -> Option<GroundHit> {
        None
    }
    fn surface(&self, _tag: u32) -> SurfaceRead {
        SurfaceRead { class: 0, friction_static: 0.0, friction_kinetic: 0.0, wetness: 0.0 }
    }
}

/// The pad as a flat plane at the pad's own height and surface (the `StageWorld` alternative).
#[derive(Clone)]
struct PadPlane {
    z: f32,
    tag: u32,
    surface: SurfaceRead,
    /// The pad's soil depth, m (0 on a hard pad).
    soil: f32,
}

impl WorldQuery for PadPlane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        if dir[2] >= 0.0 || len < 0.0 {
            return None;
        }
        let t = (self.z - from[2]) / dir[2];
        if t < 0.0 || t > len {
            return None;
        }
        Some(GroundHit {
            point: [from[0] + dir[0] * t, from[1] + dir[1] * t, from[2] + dir[2] * t],
            normal: [0.0, 0.0, 1.0],
            surface_tags: [self.tag, self.tag],
            surface_blend: 0.0,
            wetness: self.surface.wetness,
            soil_depth: self.soil,
            water_depth: None,
        })
    }
    fn surface(&self, _tag: u32) -> SurfaceRead {
        self.surface
    }
}

/// The physical car's world for one run.
enum PhysWorld<'a> {
    Stage(StageWorld<'a>),
    Flat(PadPlane),
}

impl WorldQuery for PhysWorld<'_> {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        match self {
            PhysWorld::Stage(w) => w.ground(from, dir, len),
            PhysWorld::Flat(w) => w.ground(from, dir, len),
        }
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        match self {
            PhysWorld::Stage(w) => w.surface(tag),
            PhysWorld::Flat(w) => w.surface(tag),
        }
    }
}

/// One car's prepared tyres under a choice (built once per car and pairing; the brush calibration
/// is the expensive part), as `rerbr-car-physics`' `examples/pace.rs` prepares them.
/// A pack car's wheels carry the brush compound and the loose tyre (loose-v1 on soil), both calibrated from
/// the same NGP wheel.
pub(crate) enum Prepared {
    Default,
    BrushNgp(Box<[(rerbr_tyre_model::wheel::BrushCompound, rerbr_tyre_model::loose::Loose); 4]>),
    /// The catalogue's type for the race's tyre kind, sized per axle by the spec (`rerbr_tyre_model::catalogue`);
    /// the loose tyre only where the type has one.
    Catalogue(Box<[rerbr_tyre_model::catalogue::Built; 4]>),
}

impl Prepared {
    pub(crate) fn boxes(&self) -> [Box<dyn rerbr_tyre_model::wheel::Tyre>; 4] {
        match self {
            Prepared::Default => rerbr_car_physics::default_tyres(),
            Prepared::Catalogue(tyres) => rerbr_car_physics::catalogue::boxes(tyres),
            Prepared::BrushNgp(tyres) => std::array::from_fn(|i| {
                let (compound, loose) = &tyres[i];
                Box::new(rerbr_tyre_model::wheel::Brush::with_loose(*compound, loose.clone()))
                    as Box<dyn rerbr_tyre_model::wheel::Tyre>
            }),
        }
    }
}

const TYRE_WHEELS: [&str; 4] = ["CAR_WHEEL_LF", "CAR_WHEEL_RF", "CAR_WHEEL_LB", "CAR_WHEEL_RB"];

/// One key's value under a label suffix in a pack file's text (`pace.rs`'s read).
fn pack_value(text: &str, under: &[&str], key: &str) -> Option<f32> {
    let entries = rbr_ngp_car::scan::entries(text).ok()?;
    let entry = entries.iter().find(|e| e.key == key && e.under(under))?;
    entry.texts(text).first()?.parse().ok()
}

/// The four pack wheels of a pack from its files (`pace.rs`'s): each wheel's Tyre block in `surface_file`
/// (the surface the car runs on; `tarmac.lsp` where the pack has no such file) and the common file's inverse mass.
fn pack_wheels(
    files: &[rbr_ngp_car::PackFile],
    name: &str,
    surface_file: &str,
) -> Result<[rbr_tyre::pack::PackWheel; 4], String> {
    let text = |want: &str| {
        files
            .iter()
            .find(|f| f.name == want)
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .ok_or_else(|| format!("{name}: no {want}"))
    };
    let surface_file = if files.iter().any(|f| f.name == surface_file) { surface_file } else { "tarmac.lsp" };
    let tarmac = text(surface_file)?;
    let common = text("common.lsp")?;
    let inverse_mass =
        pack_value(&common, &["CAR_ROOT"], "InverseMass").ok_or_else(|| format!("{name}: no InverseMass"))?;
    let get = |t: &str, wheel: &str, key: &str| pack_value(t, &["Wheel", wheel, "Tyre"], key).unwrap_or(0.0);
    Ok(std::array::from_fn(|i| {
        let w = TYRE_WHEELS[i];
        rbr_tyre::pack::PackWheel {
            carcass_radius: get(&tarmac, w, "CarcassRadius_NGP"),
            tread_depth: get(&tarmac, w, "TreadDepth_NGP"),
            tread_width: get(&tarmac, w, "TreadWidth_NGP"),
            carcass_width: get(&tarmac, w, "CarcassWidth_NGP"),
            sidewall_height: get(&tarmac, w, "SideWallHeight_NGP"),
            carcass_thickness: get(&tarmac, w, "CarcassThickness_NGP"),
            tread_coverage: get(&tarmac, w, "TreadCoverage_NGP"),
            pressure_ratio: get(&tarmac, w, "PressureRatio_NGP"),
            carcass_stiffness_lateral: get(&tarmac, w, "CarcassStiffnessLateral_NGP"),
            carcass_stiffness_torsional: get(&tarmac, w, "CarcassStiffnessTorsional_NGP"),
            vertical_stiffness: get(&tarmac, w, "CarcassStiffnessVertical_NGP"),
            reference_friction: get(&tarmac, w, "Performance_NGP"),
            inverse_mass,
        }
    }))
}

/// The spec's per-axle tyre sizes on the catalogue's type for the tyre `kind` (`rerbr_car_physics::catalogue`), the
/// spec resolved for `surface` and `setup` (or its default setup).
pub(crate) fn catalogue_tyres(
    spec: &rbr_car_spec::car::Car,
    kind: u32,
    surface: &str,
    setup: Option<&str>,
) -> Result<Prepared, String> {
    Ok(Prepared::Catalogue(Box::new(rerbr_car_physics::catalogue::sized(spec, kind, surface, setup)?)))
}

/// One car's tyres under `choice` (`catalogue|brush-default|brush-ngp`, `pace.rs`'s choices), the pack wheels read
/// from `surface_file`, on NGP's tyre `kind` (the race's tyre, `boot::Race::tyre`: the compound the run
/// picks, as NGP's car would run it; 0 the dry tarmac tyre on the pads).
pub(crate) fn prepare_tyres(
    spec: &rbr_car_spec::car::Car,
    tables: Option<&rbr_formats::ngp::Tables>,
    files: &[rbr_ngp_car::PackFile],
    name: &str,
    choice: &str,
    surface_file: &str,
    kind: u32,
) -> Result<Prepared, String> {
    match choice {
        "brush-default" => Ok(Prepared::Default),
        "catalogue" => catalogue_tyres(spec, kind, surface_file.trim_end_matches(".lsp"), None),
        "brush-ngp" => {
            let tables = tables.ok_or("the NGP tables were not loaded")?;
            let pack = pack_wheels(files, name, surface_file)?;
            let tuning = rbr_tyre::Tuning::MODEL;
            let mut tyres = Vec::with_capacity(4);
            for (i, pack) in pack.iter().enumerate() {
                let wheel = rbr_tyre::pack::wheel_from_tables(tables, kind, i as u32, pack);
                let compound = rbr_tyre::pack::brush_compound(&wheel, &tuning).map_err(|e| format!("{name}: {e}"))?;
                let loose = rbr_tyre::fit::loose(&wheel, &tuning).map_err(|e| format!("{name}: {e}"))?;
                tyres.push((compound, loose));
            }
            let tyres: [_; 4] = tyres.try_into().map_err(|_| format!("{name}: four wheels"))?;
            Ok(Prepared::BrushNgp(Box::new(tyres)))
        }
        other => Err(format!("--ct-tyre {other}: catalogue, brush-default or brush-ngp")),
    }
}

/// Place the physical car at the pad start (NGP's boot pose, at its own init height over the pad).
fn place_physical(car: &mut rerbr_car_physics::Car, start: &CarPose, ground_z: f32) {
    let pose = CarPose {
        position: [start.position[0], start.position[1], ground_z + car.origin_height_at_init()],
        orientation: start.orientation,
        velocity: [0.0; 3],
    };
    car.place(pose);
}

/// Runs `f`, recording a failure (a stopped step, a build error) as `None` with a stderr line.
fn attempt<T>(what: &str, car: &str, f: impl FnOnce() -> Result<T, String>) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Some(v),
        Ok(Err(e)) => {
            eprintln!("car-tests: {car} {what}: {e}");
            None
        }
        Err(e) => {
            eprintln!("car-tests: {car} {what}: {}", why(e.as_ref()));
            None
        }
    }
}

fn pack_paths(args: &Args) -> Result<Vec<PathBuf>, String> {
    if let Some(pack) = &args.pack_car.pack {
        return Ok(vec![pack.clone()]);
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(v) = std::env::var_os("RBR_CAR_PACKS") {
        roots.extend(std::env::split_paths(&v));
    }
    if roots.is_empty() {
        match std::env::var_os("RBR_RSF") {
            Some(rsf) => roots.push(PathBuf::from(rsf).join("rsfdata/cars")),
            None => return Err("RBR_CAR_PACKS/RBR_RSF unset".into()),
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in &roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            dirs.extend(entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| {
                p.is_dir() || (p.extension().is_some_and(|ext| ext == "zip") && !p.with_extension("").is_dir())
            }));
        }
    }
    dirs.sort();
    Ok(dirs)
}

/// A standalone pack has its own model. Only directory surveys use the RSF catalog to boot a car.
fn select_car(args: &mut Args, name: &str) {
    if args.pack_car.pack.is_none() {
        args.rsf_car = Some(name.to_owned());
        args.pack_car.spec = None;
    }
}

/// Boots NGP for one pack car with the given clutch help.
fn boot_ngp(
    args: &mut Args,
    data: &Data,
    stage: &StageData,
    entry: &Entry,
    clutch_help: bool,
    profile: crate::profile::Profile,
) -> Result<(NgpCar, RunSnapshot), String> {
    select_car(args, &entry.name);
    args.aids.clutch_help = clutch_help;
    let (data, race) = crate::race::race(args, data.clone(), stage, car_pack::SLOT)?;
    let (playback, _image) = boot_playback(&data, stage, &args.stage, &race, false)?;
    crate::physics::fit_physics(&playback, profile, &crate::race::engine_car(args, Some(&race), race.car))?;
    let ngp = NgpCar::new(playback, 0);
    let snapshot = ngp.snapshot();
    Ok((ngp, snapshot))
}

/// The stage of one pack car's race without NGP's car: the physical side's world (`boot_world`).
fn boot_stage_world(
    args: &mut Args,
    data: &Data,
    stage: &StageData,
    entry: &Entry,
) -> Result<rbr_physics::step::runner::Playback, String> {
    select_car(args, &entry.name);
    let (data, race) = crate::race::race(args, data.clone(), stage, car_pack::SLOT)?;
    Ok(crate::physics::boot_world(&data, stage, &args.stage, &race)?.0)
}

/// The stage test (`--ct-tests stage`): RSF 504, 345 and 615, first 5 km, with any `--top-speed` applied to both drivers
/// in closed loop under the autopilot — our car through `autopilot::physical`, NGP's
/// car through the autopilot's own drive on the same boot (the physical run first: `live` is never stepped
/// by it, so NGP's car still stands at the start for its drive). Cars: `--ct-cars`' selection, else
/// [`STAGE_CARS`]. Rows join the pad report (selected pairings, floor 0).
fn run_stage_phase(
    args: &mut Args,
    data: &Data,
    entries: &[Entry],
    tables: Option<&'static rbr_formats::ngp::Tables>,
    pairing: &Pairing,
    out_dir: &Path,
) -> Vec<Row> {
    let Some(rsf_root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("car-tests: stage test skipped (RBR_RSF unset)");
        return Vec::new();
    };
    let chosen: Vec<&Entry> = if args.ct_cars.is_some() || args.pack_car.pack.is_some() {
        entries.iter().collect()
    } else {
        entries.iter().filter(|e| STAGE_CARS.contains(&e.name.as_str())).collect()
    };
    if chosen.is_empty() {
        eprintln!("car-tests: stage test: none of the stage cars is installed/selected");
        return Vec::new();
    }
    let (orig_stage, orig_rsf, orig_surface, orig_btb, orig_car) =
        (args.stage.clone(), args.rsf.clone(), args.surface, args.btb, args.rsf_car.clone());
    let mut rows: Vec<Row> = Vec::new();
    // `RBR_CT_STAGES=504,345`: a subset of the stages.
    let only: Option<Vec<u32>> =
        std::env::var("RBR_CT_STAGES").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    for id in STAGE_IDS.into_iter().filter(|i| only.as_ref().is_none_or(|o| o.contains(i))) {
        let rsf_stage = match rbr_formats::rsf::find(&rsf_root, id) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("car-tests: stage {id}: {e}");
                continue;
            }
        };
        let surface = rsf_stage.surface.map(|s| s.name()).unwrap_or_else(|| crate::boot::surface(id));
        args.rsf = Some(rsf_stage.clone());
        args.stage = String::new();
        args.surface = None;
        args.btb = None;
        let stage_name = match crate::race::race_weather(args, id) {
            Ok((_, w)) => rsf_stage.stage(w.letter_char()),
            Err(e) => {
                eprintln!("car-tests: stage {id}: {e}");
                continue;
            }
        };
        args.stage = stage_name.clone();
        let stage_data = match crate::stage::stage_data(data, &stage_name, car_pack::SLOT) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("car-tests: stage {id}: {e}");
                continue;
            }
        };
        // Corners where the plan's curve limit (5 m/s\u{b2}) is under 25 m/s, widened 15 m.
        let corners = crate::autopilot::corner_ranges(&stage_data.track, &stage_data.track_values, 25.0, 15.0);
        for entry in &chosen {
            let ran = attempt(&format!("stage {id}"), &entry.name, || {
                run_stage_one(args, data, &stage_name, &stage_data, entry, tables, pairing, surface, &corners, out_dir)
            });
            let Some((ours, ngp, ours_end, ngp_end, start_dist, target)) = ran else { continue };
            eprintln!(
                "car-tests: stage {id} {}: ours {} ({:.0} m, {:?} s), {} {} ({:.0} m, {:?} s)",
                entry.name,
                ours_end,
                ours.reached,
                ours.time_to,
                pairing.profile.name,
                ngp_end,
                ngp.reached,
                ngp.time_to
            );
            let test = match args.top_speed {
                Some(top) => format!("stage-{id}-top-{top}"),
                None => format!("stage-{id}"),
            };
            let mut row = |metric: &str, unit: &str, band: Band, ours_v: Option<f64>, ngp_v: Option<f64>| {
                rows.push(Row {
                    pairing: pairing.label.into(),
                    car: entry.name.clone(),
                    test: test.clone(),
                    metric: metric.into(),
                    unit: unit.into(),
                    subsystem: "whole-car".into(),
                    ours: ours_v,
                    ngp: ngp_v,
                    floor: 0.0,
                    band,
                });
            };
            row("time", "s", Band::rel(0.02), ours.time_to, ngp.time_to);
            row("speed_rms", "km/h", Band::abs(5.0), stage_speed_rms(&ours, &ngp), Some(0.0));
            row("off_line_max", "m", Band::abs(1.5), Some(ours.off_max), Some(ngp.off_max));
            for (i, &(a, _b)) in corners.iter().enumerate() {
                let rel_a = f64::from(a) - start_dist;
                if rel_a < 0.0 {
                    continue; // the range begins before the start line: it would measure the launch
                }
                if rel_a >= target {
                    break;
                }
                row(
                    &format!("corner_{rel_a:.0}m_min_speed"),
                    "km/h",
                    Band::rel(0.05),
                    ours.corner_min_kmh.get(i).copied().flatten(),
                    ngp.corner_min_kmh.get(i).copied().flatten(),
                );
            }
        }
    }
    args.stage = orig_stage;
    args.rsf = orig_rsf;
    args.surface = orig_surface;
    args.btb = orig_btb;
    args.rsf_car = orig_car;
    rows
}

/// The drivers compare f32 distances. Keep the sample at or beyond the f64 finish
/// so analyse_stage can interpolate the crossing even when the start is off zero.
fn stage_stop(distance: f64) -> f32 {
    let rounded = distance as f32;
    if f64::from(rounded) < distance {
        rounded.next_up()
    } else {
        rounded
    }
}

/// One stage run for one car (see [`run_stage_phase`]): the measured runs and how each ended, the start
/// line's driveline distance and the target (m from the start).
#[allow(clippy::too_many_arguments)]
fn run_stage_one(
    args: &mut Args,
    data: &Data,
    stage_name: &str,
    stage_data: &crate::stage::StageData,
    entry: &Entry,
    tables: Option<&'static rbr_formats::ngp::Tables>,
    pairing: &Pairing,
    surface: &str,
    corners: &[(f32, f32)],
    out_dir: &Path,
) -> Result<(StageRun, StageRun, String, String, f64, f64), String> {
    select_car(args, &entry.name);
    let (data2, race) = crate::race::race(args, data.clone(), stage_data, car_pack::SLOT)?;
    let mut live = crate::live::Live::boot(&data2, stage_name, &race, stage_data, args.marker_settings, false)?;
    live.set_physics(pairing.profile, crate::race::engine_car(args, Some(&race), race.car))?;
    // Ours first, on the unstepped boot's world.
    let prepared = prepare_tyres(
        &entry.spec,
        tables,
        &entry.files,
        &entry.name,
        &pairing.tyre,
        &format!("{surface}.lsp"),
        race.tyre,
    )?;
    let mut pcar = build_physical_car(&entry.spec, &prepared, &pairing.engine, surface, None)?;
    crate::physics::physical::use_body_hull(&mut pcar, &data2, &race, live.runner());
    let start_pose = crate::physics::physical::start_pose(&pcar, live.runner());
    let line = crate::physics::physical::drive_line(live.runner(), &stage_data.track);
    let hint = line.progress(start_pose.position, 0.0);
    let start_dist = f64::from(crate::autopilot::distance(&stage_data.track_values, hint));
    let total = f64::from(*stage_data.track_values.last().unwrap_or(&0.0));
    let target = STAGE_TARGET_M.min((total - 1.0 - start_dist).max(0.0));
    let stop = stage_stop(start_dist + target);
    let physical = crate::physics::physical::Physical::new(pcar, &entry.spec, line, start_pose, None)
        .with_contacts(crate::physics::physical::scenery(live.runner()), None);
    let ours_out = crate::autopilot::physical::drive_physical(
        &live,
        physical,
        stage_data,
        400_000,
        args.top_speed,
        false,
        None,
        Some(stop),
    );
    // Diagnostics: with `RERBR_CT_TRACE_DIR` set, the drives' per-step traces (the `--trace-speed` columns).
    let trace_dir = std::env::var_os("RERBR_CT_TRACE_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    let trace_of = |side: &str| {
        trace_dir
            .as_ref()
            .map(|d| d.join(format!("stage-{}-{}-{}-{side}.trace", stage_data.number, entry.name, pairing.label)))
    };
    if let Some(path) = trace_of("ours") {
        let _ = std::fs::write(path, &ours_out.trace);
    }
    let ours_samples: Vec<MetricSample> = ours_out
        .samples
        .iter()
        .map(|s| MetricSample {
            t: f64::from(s.t),
            dist: f64::from(s.dist),
            speed: f64::from(s.speed),
            off: f64::from(s.off),
        })
        .collect();
    let ours = analyse_stage(
        &ours_samples,
        start_dist,
        target,
        &corners.iter().map(|&(a, b)| (f64::from(a), f64::from(b))).collect::<Vec<_>>(),
    );
    // NGP's car on the same boot, through the autopilot's drive. Its playback (about 3 GB a car and stage)
    // goes nowhere unless `RBR_CT_KEEP_PLAYBACK` is set, then to the out dir.
    let playback = if std::env::var_os("RBR_CT_KEEP_PLAYBACK").is_some() {
        out_dir.join(format!("stage-{}-{}-{}.bin", entry.name, stage_data.number, pairing.label))
    } else {
        PathBuf::from(if cfg!(windows) { "NUL" } else { "/dev/null" })
    };
    let neutral = crate::physics::payload(&rbr_gameplay::control::QuantizedControl::default().car_control(), 0);
    let measure =
        crate::autopilot::Measure { stop_distance: Some(stop), trace_speed: trace_of("ngp"), ..Default::default() };
    let drove =
        crate::autopilot::drive(live, &[], neutral, stage_data, 800_000, args.top_speed, None, &measure, &playback)?;
    let go_t =
        drove.go_step.and_then(|g| drove.samples.iter().find(|s| s.step == g).map(|s| f64::from(s.t))).unwrap_or(0.0);
    let ngp_samples: Vec<MetricSample> = drove
        .samples
        .iter()
        .map(|s| MetricSample {
            t: f64::from(s.t) - go_t,
            dist: f64::from(s.dist),
            speed: f64::from(s.speed),
            off: f64::from(s.off),
        })
        .collect();
    let ngp = analyse_stage(
        &ngp_samples,
        start_dist,
        target,
        &corners.iter().map(|&(a, b)| (f64::from(a), f64::from(b))).collect::<Vec<_>>(),
    );
    Ok((ours, ngp, ours_out.end, drove.end, start_dist, target))
}

/// The test filter (`--ct-tests` tokens; empty means all). `brake` covers all three braking runs,
/// `accel`/`top` the one flat-out run, `circle`/`roll` the ramp, `step` both step steers.
fn wanted(filter: &Option<String>) -> HashSet<String> {
    filter.as_ref().map(|s| s.split(',').map(|x| x.trim().to_owned()).collect()).unwrap_or_default()
}

fn has(want: &HashSet<String>, tokens: &[&str]) -> bool {
    want.is_empty() || tokens.iter().any(|t| want.contains(*t))
}

fn manoeuvre(kind: Kind, kmh: f64, amp: f64, extra: f32) -> Manoeuvre {
    Manoeuvre { kind, speed: (kmh / 3.6) as f32, amp: amp as f32, extra }
}

/// One run's metrics through the contract (the schedules are `rerbr-car-tests`'s; this wires the
/// resets/places of the two cars).
struct Runner2<'a> {
    car: &'a mut dyn CarPhysics,
    world: &'a mut dyn WorldQuery,
    dt: f32,
}

impl Runner2<'_> {
    fn rest(&mut self) -> Option<Rest> {
        let trace = run_rest(self.car, self.world, self.dt, 3.0);
        Some(analyse_rest(&trace))
    }
    fn pace(&mut self, perturb: f32) -> Option<Pace> {
        let trace = run_straight(self.car, self.world, self.dt, StraightMode::FlatOut, perturb);
        analyse_pace(&trace).ok()
    }
    fn brake(&mut self, kmh: f64, threshold: Option<f32>, perturb: f32) -> Option<Brake> {
        let trace = run_straight(self.car, self.world, self.dt, StraightMode::Brake { kmh, threshold }, perturb);
        analyse_brake(&trace, kmh).ok()
    }
    fn coast(&mut self, drag_b: f64, perturb: f32) -> Option<Coast> {
        let trace = run_straight(self.car, self.world, self.dt, StraightMode::Coast { kmh: 100.0 }, perturb);
        analyse_coast(&trace, 100.0, drag_b).ok()
    }
    fn pad(&mut self, man: Manoeuvre, perturb: f32) -> Trace {
        run_pad(self.car, self.world, self.dt, man, perturb)
    }
}

fn run_inner(args: &mut Args, data: &Data, stage: &StageData) -> Result<(), String> {
    let out_dir = args.car_tests_out.clone().unwrap_or_else(|| PathBuf::from("/tmp/rerbr-car-tests"));
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let want = wanted(&args.ct_tests);
    if want.contains("stage") {
        if let Some(top) = args.top_speed {
            if !top.is_finite() || top <= 0. {
                return Err("--top-speed must be positive and finite".into());
            }
            eprintln!("car-tests: limiting both stage drivers to {top} m/s");
        }
    }
    let noise_runs = args.ct_noise.unwrap_or(8);
    let orig_clutch_help = args.aids.clutch_help;
    // The pad's surface and tyre as the race takes them (`--stage pad-gravel` sets the surface): our car's
    // variant, its pack wheels' surface file and the tyre kind its compound is calibrated on.
    let pad_surface = args.surface.unwrap_or("tarmac");
    let pad_tyre = args.tyre.unwrap_or_else(|| crate::boot::default_tyre(pad_surface));
    let pairings = comparisons(args);
    // The stage test (named in `--ct-tests`) only: the default all-tests run stays the pads (a stage run
    // is minutes per car); `--ct-tests stage` alone skips the pad loop below.
    let stage_wanted = want.contains("stage");
    // The NGP preset tables, read once from the installed DLL (only the NGP choices need them).
    let tables: Option<&'static rbr_formats::ngp::Tables> =
        if stage_wanted || pairings.iter().any(|p| p.tyre == "brush-ngp") {
            Some(rbr_formats::ngp::load(data).map_err(|e| format!("the NGP tables: {e}"))?)
        } else {
            None
        };

    let dirs = pack_paths(args)?;
    let tokens: Vec<String> =
        args.ct_cars.as_ref().map(|s| s.split(',').map(|x| x.trim().to_lowercase()).collect()).unwrap_or_default();
    let mut entries: Vec<Entry> = Vec::new();
    for dir in dirs {
        let pack = car_pack::Pack::open(&dir)?;
        let name = crate::race::pack_name(&pack);
        if !tokens.is_empty() && !tokens.iter().any(|t| name.to_lowercase().contains(t)) {
            continue;
        }
        let imported = attempt("import", &name, || {
            let files: Vec<_> =
                pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
            let mut car = rbr_ngp_car::import(&name, &files)?.car;
            crate::race::identify_pack(args, &dir, &name, &mut car);
            // Only Physical builds from this spec. Both references read the original pack files.
            if let Some(setup) = rbr_ngp_car::physical_setup::pack_default(&car, "gravel") {
                car.setups.insert("default-gravel".into(), setup);
            }
            Ok((files, car))
        });
        let Some((files, spec)) = imported else { continue };
        // The held drag: the pad's air (NGP's atmosphere at sea level) on the core's true Cd (spec v4),
        // which is NGP's drag there exactly and the physical car's at its own air.
        let rho = 101300.0 / (287.0 * 293.15);
        let drag_b = match (spec.aero.drag_coefficient, spec.aero.frontal_area, spec.mass) {
            (Some(cd), Some(a), Some(m)) if m > 0.0 => 0.5 * rho * cd * a / m,
            _ => 0.0,
        };
        let layout = format!("{:?}", spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd));
        entries.push(Entry { name, spec, files, drag_b, layout });
    }
    if entries.is_empty() {
        return Err("no car packs found".into());
    }
    // `--ct-spec`: our own car stands in for each pack's spec on the physical side (NGP's side keeps the pack).
    if let Some(path) = &args.ct_spec {
        let ours = rbr_car_spec::car::Car::read(path).map_err(|e| format!("--ct-spec {}: {e}", path.display()))?;
        for e in &mut entries {
            e.spec = ours.clone();
        }
    }
    eprintln!("car-tests: {} cars", entries.len());
    if want.contains("ffb") {
        return ffb::run(args, data, stage, &entries, tables, &out_dir);
    }

    // Floor cars: the first of each layout (at most three; all of them when few are selected).
    let mut floor_idx: Vec<usize> = Vec::new();
    if noise_runs > 0 {
        if entries.len() <= 3 {
            floor_idx = (0..entries.len()).collect();
        } else {
            let mut seen_layouts: HashSet<String> = HashSet::new();
            for (i, e) in entries.iter().enumerate() {
                if seen_layouts.insert(e.layout.clone()) {
                    floor_idx.push(i);
                }
                if floor_idx.len() == 3 {
                    break;
                }
            }
        }
    }

    // (car index, pairing index, NGP metrics, physical-car metrics), in car-major order.
    let mut results: Vec<(usize, usize, CarMetrics, CarMetrics)> = Vec::new();
    // (car index, pairing index, perturbed NGP metrics).
    let mut perturbed: Vec<(usize, usize, CarMetrics)> = Vec::new();
    let mut world_note = String::new();
    let mut ground_z = 0.0f32;
    // The flat plane's surface, read from the stage once a boot exists.
    let mut plane: Option<PadPlane> = None;

    let pad_wanted = want.is_empty() || want.iter().any(|t| t != "stage");
    for (idx, entry) in entries.iter().enumerate() {
        if !pad_wanted {
            break; // stage-only: the stage phase below runs the cars
        }
        eprintln!("car-tests: {} ({})", entry.name, entry.layout);
        let is_floor = floor_idx.contains(&idx);
        let mut start_pose: Option<CarPose> = None;
        for (pi, pairing) in pairings.iter().enumerate() {
            eprintln!("car-tests: {} pairing {}", entry.name, pairing.label);
            // --- NGP, the runner's aids, the pairing's profile ---
            let mut boot1 =
                attempt("boot", &entry.name, || boot_ngp(args, data, stage, entry, orig_clutch_help, pairing.profile));
            let mut ngp_m = CarMetrics::default();
            if let Some((ngp, snapshot)) = boot1.as_mut() {
                let ngp = &mut *ngp;
                let mut no_world = NoWorld;
                ngp.reset(snapshot);
                if start_pose.is_none() {
                    start_pose = Some(ngp.pose());
                }
                let start_here = start_pose.unwrap();
                // Settle under physics before the world probe: the ground query needs a stepped
                // collision state (it answers where the wheel probe hit, after steps).
                for _ in 0..720 {
                    ngp.step(ngp.dt(), &CarControl::default(), &mut no_world);
                }
                // The world benchmark, once (the first car and pairing that boots), on the
                // settled state.
                let settled_tag = ngp.wheels().iter().find_map(|w| w.surface);
                if world_note.is_empty() && plane.is_none() {
                    let (us, hit) = bench_stage_world(ngp.runner(), start_here.position);
                    // The pad's tag from the settled wheels when the probe ray itself answers none.
                    let tag = hit.as_ref().map(|h| h.surface_tags[0]).or(settled_tag);
                    if let Some(tag) = tag {
                        ground_z = hit.map(|h| h.point[2]).unwrap_or(0.0);
                        let soil = hit.map_or(0.0, |h| h.soil_depth);
                        let surface = StageWorld::new(ngp.runner()).surface(tag);
                        plane = Some(PadPlane { z: ground_z, surface, tag, soil });
                        let calls =
                            (entries.len() as f64 * pairings.len() as f64 * 315.0 / f64::from(PHYS_STEP) * 4.0).round();
                        let projected = us * 1e-6 * calls;
                        let forced = args.ct_world.as_deref();
                        let use_stage = match forced {
                            Some("stage") => true,
                            Some("flat") => false,
                            _ => projected < 600.0,
                        };
                        world_note = format!(
                            "StageWorld::ground {:.1} us/call over 2000 calls on the pad (projected {:.0} s for ~{calls:.0} physical-car ground calls); {} chosen{}; pad surface tag {} friction {:.3}/{:.3} wetness {:.3} at z {:.3}",
                            us,
                            projected,
                            if use_stage { "stage" } else { "flat" },
                            match forced {
                                Some(f) => format!(" (--ct-world {f})"),
                                None => if use_stage { " (projected under 600 s)" } else { " (projected over 600 s)" }.into(),
                            },
                            tag,
                            surface.friction_static,
                            surface.friction_kinetic,
                            surface.wetness,
                            ground_z
                        );
                        args.ct_world = Some(if use_stage { "stage".into() } else { "flat".into() });
                    }
                }
                ngp.reset(snapshot);
                // Nominal NGP runs.
                run_ngp_set(ngp, snapshot, &mut no_world, &mut ngp_m, 0.0, &want, entry.drag_b, true, orig_clutch_help);
                // Noise floor runs for a floor car.
                if is_floor && noise_runs > 0 {
                    for k in 0..noise_runs {
                        let perturb = if k % 2 == 0 { STEER_STEP } else { -STEER_STEP };
                        // The perturbed runs reuse the nominal accepted lift share.
                        let mut pm = CarMetrics { lift_amp: ngp_m.lift_amp, ..Default::default() };
                        run_ngp_set(
                            ngp,
                            snapshot,
                            &mut no_world,
                            &mut pm,
                            perturb,
                            &want,
                            entry.drag_b,
                            false,
                            orig_clutch_help,
                        );
                        perturbed.push((idx, pi, pm));
                    }
                }
            }
            // --- NGP, clutch help off for the launch, braking and coast when the runner's aids have it on: the clutch
            // pedal does nothing under the aid, so the launch driver's clutch law (the same one ours is driven by)
            // reaches NGP only without it (`notes/physical-car-validation.md` "Braking and launch") ---
            if orig_clutch_help && has(&want, &["brake", "coast", "accel", "top"]) {
                if let Some((mut ngp2, snapshot2)) = attempt("boot (clutch help off)", &entry.name, || {
                    boot_ngp(args, data, stage, entry, false, pairing.profile)
                }) {
                    let mut no_world = NoWorld;
                    if has(&want, &["accel", "top"]) {
                        let dt = ngp2.dt();
                        ngp2.reset(&snapshot2);
                        ngp_m.pace = Runner2 { car: &mut ngp2, world: &mut no_world, dt }.pace(0.0);
                    }
                    let mut brakes = CarMetrics::default();
                    run_ngp_brakes(&mut ngp2, &snapshot2, &mut no_world, &mut brakes, 0.0, &want, entry.drag_b);
                    ngp_m.brake100 = brakes.brake100;
                    ngp_m.brake150 = brakes.brake150;
                    ngp_m.brake100t = brakes.brake100t;
                    ngp_m.coast = brakes.coast;
                    if is_floor && noise_runs > 0 {
                        // This car's perturbed entries are the last `noise_runs` pushed.
                        let base = perturbed.len() - noise_runs as usize;
                        for k in 0..noise_runs {
                            let perturb = if k % 2 == 0 { STEER_STEP } else { -STEER_STEP };
                            let mut bm = CarMetrics::default();
                            if has(&want, &["accel", "top"]) {
                                let dt = ngp2.dt();
                                ngp2.reset(&snapshot2);
                                bm.pace = Runner2 { car: &mut ngp2, world: &mut no_world, dt }.pace(perturb);
                            }
                            run_ngp_brakes(&mut ngp2, &snapshot2, &mut no_world, &mut bm, perturb, &want, entry.drag_b);
                            if let Some((_, _, slot)) = perturbed.get_mut(base + k as usize) {
                                slot.pace = bm.pace;
                                slot.brake100 = bm.brake100;
                                slot.brake150 = bm.brake150;
                                slot.brake100t = bm.brake100t;
                                slot.coast = bm.coast;
                            }
                        }
                    }
                }
            }
            args.aids.clutch_help = orig_clutch_help;

            // --- Our physical car (the pairing's tyre, the `--ct-engine` model) ---
            let mut our_m = CarMetrics::default();
            if let (Some(start), Some(plane)) = (start_pose, plane.as_ref()) {
                let prepared = attempt("prepare tyres", &entry.name, || {
                    prepare_tyres(
                        &entry.spec,
                        tables,
                        &entry.files,
                        &entry.name,
                        &pairing.tyre,
                        &format!("{pad_surface}.lsp"),
                        pad_tyre,
                    )
                });
                if let Some(prepared) = prepared {
                    // Probe the build once so a build error is one line, not one per run.
                    if attempt("build physical (probe)", &entry.name, || {
                        build_physical_car(&entry.spec, &prepared, &pairing.engine, pad_surface, None)
                    })
                    .is_some()
                    {
                        let use_stage = args.ct_world.as_deref() == Some("stage");
                        let ngp_share = ngp_m.lift_share;
                        // The circle manoeuvres compare the two cars at one share of their peak g: where ours held its
                        // circle only at a lower share than NGP's, NGP's lift and brake-in-turn run again at that
                        // share. NGP's brake-in-turn deceleration there is the one ours brakes to.
                        let mut ngp_at = |ours: f64| {
                            if let (Some(theirs), Some((ngp, snapshot)), Some(ramp)) =
                                (ngp_m.lift_share, boot1.as_mut(), ngp_m.ramp.clone())
                            {
                                if ours < theirs - 1e-9 {
                                    if let Some(amp) = ramp.steer_at(ours) {
                                        let mut no_world = NoWorld;
                                        eprintln!(
                                            "car-tests: {} NGP's circle runs again at our share {ours}",
                                            entry.name
                                        );
                                        ngp_circle_runs(ngp, snapshot, &mut no_world, amp, 0.0, &want, &mut ngp_m);
                                        (ngp_m.lift_amp, ngp_m.lift_share) = (Some(amp), Some(ours));
                                    }
                                }
                            }
                            ngp_m.brake_turn.zip(ngp_m.lift_amp).map(|(c, amp)| (c.decel1, amp))
                        };
                        run_physical_set(
                            args,
                            data,
                            stage,
                            entry,
                            &start,
                            ground_z,
                            plane,
                            use_stage,
                            &prepared,
                            pad_surface,
                            &pairing.engine,
                            &mut our_m,
                            &want,
                            ngp_share,
                            &mut ngp_at,
                        );
                    }
                }
            }
            results.push((idx, pi, ngp_m, our_m));
        }
    }

    // The stage test (`--ct-tests stage`): closed-loop autopilot runs on RSF 504 and 345, appended to the
    // same report using the pad pairings (no noise-floor runs
    // yet for stages, floor 0).
    let mut stage_rows: Vec<Row> = Vec::new();
    if stage_wanted {
        for pairing in &pairings {
            stage_rows.extend(run_stage_phase(args, data, &entries, tables, pairing, &out_dir));
        }
        if world_note.is_empty() {
            world_note = format!(
                "stages RSF {} ({} m from the start line): the physical car through StageWorld, NGP's car on the booted stage",
                STAGE_IDS.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "),
                STAGE_TARGET_M as i64
            );
        }
    }

    // Floors: per test x metric, the spread (max - min) over the perturbed runs.
    let spec_list = specs();
    // The floor per test x metric: each floor car's own perturbed spread (max-min over its
    // runs), then the largest spread over the floor cars. Pooling the runs of different cars
    // would measure car-to-car differences, not noise.
    let floor_of = |spec: &Spec, pi: usize| -> f64 {
        let mut worst = 0.0f64;
        let mut car_idx: Vec<usize> = perturbed.iter().filter(|(_, p, _)| *p == pi).map(|(i, _, _)| *i).collect();
        car_idx.sort_unstable();
        car_idx.dedup();
        for idx in car_idx {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for (i, p, pm) in &perturbed {
                if *i == idx && *p == pi {
                    if let Some(v) = (spec.get)(pm) {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
            if hi >= lo && lo.is_finite() {
                worst = worst.max(hi - lo);
            }
        }
        worst
    };

    let mut rows: Vec<Row> = Vec::new();
    // Keep the equal-pedal observation alongside the deceleration match without counting it twice.
    use std::fmt::Write;
    let mut trials = String::new();
    let mut stops = String::new();
    let mut trails = String::new();
    let mut ramps = String::new();
    let optional = |x: Option<f64>| x.map(|v| format!("{v:.6}")).unwrap_or_default();
    for (idx, pi, ngp_m, our_m) in &results {
        let name = entries[*idx].name.replace('"', "\"\"");
        for (model, m) in [("physical", our_m), (pairings[*pi].profile.name, ngp_m)] {
            for s in &m.trail {
                let c = s.control;
                let beta = s.rear_deg.map(|v| v.to_string()).unwrap_or_default();
                let cg = s.cg_deg.map(|v| v.to_string()).unwrap_or_default();
                let arr = |v: &[f32; 4]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                let mom = s.yaw_mom.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                let lw = s.locked_wheel.iter().map(|x| u8::from(*x).to_string()).collect::<Vec<_>>().join(",");
                let _ = writeln!(
                    trails,
                    "{},\"{name}\",{model},{},{},{},{},{},{},{},{beta},{},{},{cg},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{mom},{lw}",
                    pairings[*pi].label,
                    s.brake_scale,
                    s.steer_scale,
                    s.t,
                    c.steering,
                    c.brake,
                    c.throttle,
                    s.speed_kmh,
                    s.yaw_deg_s,
                    s.locked,
                    s.gear,
                    s.engine,
                    s.pos[0],
                    s.pos[1],
                    c.handbrake,
                    c.clutch,
                    arr(&s.load),
                    arr(&s.fx),
                    arr(&s.fy),
                    arr(&s.align),
                    arr(&s.rim),
                    arr(&s.vfwd),
                    arr(&s.sx),
                    arr(&s.sy),
                    arr(&s.steer_deg),
                );
            }
            if let Some(r) = &m.ramp {
                let [time, speed, steer, throttle] =
                    r.spin.map(|s| [s.t, s.v, s.steer, s.throttle].map(|v| format!("{v:.6}"))).unwrap_or_default();
                let _ = writeln!(
                    ramps,
                    "{},\"{name}\",{model},{:.6},{:.6},{:.6},{:.6},{},{time},{speed},{steer},{throttle}",
                    pairings[*pi].label,
                    r.peak,
                    r.peak_t,
                    r.beta_after.abs(),
                    r.max_abs_beta,
                    r.spun
                );
            }
            for (test, run) in [("brake100", m.brake100), ("brake150", m.brake150), ("brake-threshold", m.brake100t)] {
                if let Some(run) = run {
                    let [fl, fr, rl, rr] = run.lock.map(optional);
                    let _ = writeln!(
                        stops,
                        "{},\"{name}\",{model},{test},{:.5},{:.3},{fl},{fr},{rl},{rr}",
                        pairings[*pi].label, run.dist, run.rear_min
                    );
                }
            }
        }
        if let Some(reference) = ngp_m.brake_turn {
            let selected = our_m.brake_turn.and_then(|best| {
                our_m
                    .brake_trials
                    .iter()
                    .position(|trial| !trial.reference_inputs && trial.circle.decel1 == best.decel1)
            });
            for (i, trial) in our_m.brake_trials.iter().enumerate() {
                let BrakeTrial { pedal, steer, circle: c, reference_inputs } = trial;
                let _ = writeln!(
                    trials,
                    "{},\"{name}\",{pedal},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{reference_inputs},{},{}",
                    pairings[*pi].label,
                    BRAKE_TURN_PEDAL,
                    selected == Some(i),
                    c.decel1,
                    reference.decel1,
                    c.dr1,
                    reference.dr1,
                    c.db1,
                    reference.db1,
                    optional(Some(*steer)),
                    optional(ngp_m.lift_amp),
                    c.v0,
                    reference.v0,
                    c.r0,
                    reference.r0,
                    c.beta0,
                    reference.beta0,
                    c.g0,
                    reference.g0,
                    c.steady,
                    reference.steady,
                    optional(c.dpath1),
                    optional(reference.dpath1)
                );
            }
        }
        let (entry, pairing) = (&entries[*idx], &pairings[*pi]);
        for spec in &spec_list {
            if !test_enabled(&want, &spec.test) {
                continue;
            }
            rows.push(Row {
                pairing: pairing.label.to_owned(),
                car: entry.name.clone(),
                test: spec.test.to_owned(),
                metric: spec.metric.to_owned(),
                unit: spec.unit.to_owned(),
                subsystem: spec.subsystem.to_owned(),
                ours: (spec.get)(our_m),
                ngp: (spec.get)(ngp_m),
                floor: floor_of(spec, *pi),
                band: spec.band,
            });
        }
    }

    rows.extend(stage_rows);
    let aids_note = format!(
        "auto-gears {}, gear-guard {}, neutral-lock {}, clutch-help {} (braking/coast: clutch-help off)",
        onoff(args.auto_gears.unwrap_or(args.aids.auto_gears)),
        onoff(args.aids.gear_guard),
        onoff(args.aids.neutral_lock),
        onoff(orig_clutch_help)
    );
    let mut noise_note = if noise_runs == 0 {
        "none (--ct-noise 0)".to_owned()
    } else {
        format!(
            "NGP perturbed per pairing (steering one payload step, 2/255, alternating sign, first 0.1 s of the run/motion), {} runs per test on {} floor car(s) ({}); the floor per pairing x test x metric is the largest per-car spread (max-min over a floor car's perturbed runs), the tolerance max(band, 3 x floor)",
            noise_runs,
            floor_idx.len(),
            floor_idx.iter().map(|&i| entries[i].name.as_str()).collect::<Vec<_>>().join(", ")
        )
    };
    if stage_wanted {
        noise_note.push_str("; stage test: no perturbed runs yet, floor 0 (tolerance = band)");
    }
    let pairings_note = pairings
        .iter()
        .map(|p| format!("{}: NGP profile {}, our tyre {}, our engine {}", p.label, p.profile.name, p.tyre, p.engine))
        .collect::<Vec<_>>()
        .join("; ");
    let mut report = Report {
        rows,
        pairings_note,
        aids: aids_note,
        world: if world_note.is_empty() { "none (no car booted)".into() } else { world_note },
        noise: noise_note,
        headline: pairings[0].label.to_owned(),
        place: "NgpCar::place unimplemented (no placement path from Playback places the car at a pose; runs restart from the boot snapshot at the pad start, bit-exact). The noise floor's start-pose perturbation (+/-5 mm, +/-0.05 deg) is therefore omitted; steering only.".into(),
    };
    let _ = &mut report;
    if want.contains("trail") || !trails.is_empty() {
        let path = out_dir.join("trail.csv");
        let header = "pairing,car,model,brake_scale,steer_scale,t,steer_right,brake,throttle,kmh,rear_deg,yaw_deg_s,locked,cg_deg,gear,engine,x,y,handbrake,clutch,load0,load1,load2,load3,fx0,fx1,fx2,fx3,fy0,fy1,fy2,fy3,align0,align1,align2,align3,rim0,rim1,rim2,rim3,vfwd0,vfwd1,vfwd2,vfwd3,sx0,sx1,sx2,sx3,sy0,sy1,sy2,sy3,steerdeg0,steerdeg1,steerdeg2,steerdeg3,yawmom_f_lat,yawmom_f_lon,yawmom_r_lat,yawmom_r_lon,yawmom_align,lock0,lock1,lock2,lock3\n";
        std::fs::write(&path, format!("{header}{trails}")).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if !ramps.is_empty() {
        let path = out_dir.join("ramp.csv");
        let header = "pairing,car,model,peak_g,peak_s,abs_beta_3s_deg,max_abs_beta_deg,spun,spin_s,spin_m_s,spin_steer,spin_throttle\n";
        std::fs::write(&path, format!("{header}{ramps}")).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if !stops.is_empty() {
        let path = out_dir.join("brake-lock.csv");
        let header = "pairing,car,model,test,dist_m,rear_min_n,fl_s,fr_s,rl_s,rr_s\n";
        std::fs::write(&path, format!("{header}{stops}")).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if !trials.is_empty() {
        let path = out_dir.join("brake-turn.csv");
        let header =
            "pairing,car,pedal,ngp_pedal,selected,decel_m_s2,ngp_decel_m_s2,dr_deg_s,ngp_dr_deg_s,db_deg,ngp_db_deg,steer,ref_steer,v0,ref_v0,r0,ref_r0,beta0,ref_beta0,g0,ref_g0,steady,ref_steady,reference_inputs,dpath_deg_s,ref_dpath_deg_s\n";
        std::fs::write(&path, format!("{header}{trials}")).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let csv_path = out_dir.join("car-tests.csv");
    let md_path = out_dir.join("car-tests.md");
    std::fs::write(&csv_path, report.csv()).map_err(|e| format!("{}: {e}", csv_path.display()))?;
    std::fs::write(&md_path, report.markdown()).map_err(|e| format!("{}: {e}", md_path.display()))?;
    for pairing in report.pairings() {
        let passed = report.rows.iter().filter(|r| r.pairing == pairing && r.pass()).count();
        let total = report.rows.iter().filter(|r| r.pairing == pairing).count();
        eprintln!(
            "car-tests: pairing {pairing} bar {:.1} % pass ({passed}/{total})",
            if total > 0 { passed as f64 / total as f64 * 100.0 } else { 100.0 }
        );
    }
    eprintln!(
        "car-tests: bar {:.1} % pass ({}/{}), {} whole-test failures; report in {}",
        report.pass_share() * 100.0,
        report.rows.iter().filter(|r| r.pass()).count(),
        report.rows.len(),
        report.whole_test_failures().len(),
        out_dir.display()
    );
    for r in report.worst(5) {
        eprintln!(
            "car-tests: worst {} {} {} {} delta {:.4} tol {:.4} ratio {:.2}",
            r.pairing,
            r.car,
            r.test,
            r.metric,
            r.delta().unwrap_or(f64::NAN),
            r.tolerance(),
            r.ratio()
        );
    }
    Ok(())
}

fn onoff(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

fn test_enabled(want: &HashSet<String>, test: &str) -> bool {
    if want.is_empty() {
        return true;
    }
    match test {
        "accel" => want.contains("accel"),
        "top" => want.contains("top"),
        "brake100" | "brake150" | "brake-threshold" => want.contains("brake"),
        "circle" => want.contains("circle"),
        "roll" => want.contains("roll"),
        "step-low" | "step-high" => want.contains("step"),
        "lift" => want.contains("lift"),
        "brake-turn" => want.contains("brake-turn"),
        other => want.contains(other),
    }
}

/// The StageWorld benchmark: time `calls` ground queries from above the pad start, and the hit
/// there (µs per call).
fn bench_stage_world(runner: &Runner, start: [f32; 3]) -> (f64, Option<GroundHit>) {
    let world = StageWorld::new(runner);
    // The pad's mesh has an edge along x = 0, where a ray straight down can miss: the next one, 0.3 m over, finds the
    // ground (and its soil depth, which a gravel pad's physical car needs to run the loose tyre).
    let hit =
        [0.0, 0.3].into_iter().find_map(|dx| world.ground([start[0] + dx, start[1], 5.0], [0.0, 0.0, -1.0], 10.0));
    let calls = 2000u32;
    let t0 = Instant::now();
    let mut acc = 0.0f32;
    for k in 0..calls {
        let from = [start[0] + (k % 50) as f32 * 0.4, start[1] + (k % 30) as f32 * 0.4, 3.0];
        if let Some(h) = world.ground(from, [0.0, 0.0, -1.0], 6.0) {
            acc += h.point[2];
        }
    }
    let us = t0.elapsed().as_secs_f64() * 1e6 / f64::from(calls);
    let _ = acc;
    (us, hit)
}

/// The trail replay's one-factor variants (`trail-hb` handbrake apex pulse, `trail-cl` clutch down,
/// `trail-ds` downshift for engine braking, `trail-st` speed tracking, `trail-x` extended scales),
/// each at the paper scales 0.75/0.75 and 1/1 unless the token carries its own grid.
fn trail_variants(want: &HashSet<String>) -> Vec<trail::Variant> {
    let mut out = Vec::new();
    let pair = |out: &mut Vec<trail::Variant>, v: trail::Variant| {
        for (b, s) in [(0.75, 0.75), (1., 1.)] {
            out.push(trail::Variant { brake_scale: b, steer_scale: s, ..v });
        }
    };
    if want.contains("trail-hb") {
        pair(&mut out, trail::Variant { handbrake: Some((3.2, 4.0, 1.)), ..Default::default() });
    }
    if want.contains("trail-cl") {
        pair(&mut out, trail::Variant { clutch_down: true, ..Default::default() });
    }
    if want.contains("trail-ds") {
        pair(&mut out, trail::Variant { downshift: true, ..Default::default() });
    }
    if want.contains("trail-st") {
        pair(&mut out, trail::Variant { speed_track: true, ..Default::default() });
    }
    if want.contains("trail-bt") {
        pair(&mut out, trail::Variant { beta_track: true, ..Default::default() });
    }
    if want.contains("trail-btst") {
        pair(&mut out, trail::Variant { beta_track: true, speed_track: true, ..Default::default() });
    }
    if want.contains("trail-x") {
        for b in [1.25, 1.5, 2.] {
            for s in [1., 1.25, 1.5] {
                out.push(trail::Variant { brake_scale: b, steer_scale: s, ..Default::default() });
            }
        }
    }
    out
}

/// The held-pedal sweep's pedals (`pedal-sweep`): 0 to full in tenths at a fixed left steer.
fn pedal_sweep() -> Vec<f32> {
    (0..=10).map(|i| i as f32 * 0.1).collect()
}

/// NGP's runs with the runner's aids (rest, pace, the handling set); braking/coast belong to the
/// clutch-off boot (or here when the runner's aids already have clutch help off and `with_brakes`).
#[allow(clippy::too_many_arguments)]
fn run_ngp_set(
    ngp: &mut NgpCar,
    snapshot: &RunSnapshot,
    world: &mut dyn WorldQuery,
    m: &mut CarMetrics,
    perturb: f32,
    want: &HashSet<String>,
    drag_b: f64,
    nominal: bool,
    clutch_help: bool,
) {
    let dt = ngp.dt();
    if nominal && want.contains("trail") {
        for (b, s) in trail::scales() {
            ngp.reset(snapshot);
            m.trail.extend(trail::run(ngp, world, dt, b, s));
        }
    }
    if nominal {
        for v in trail_variants(want) {
            ngp.reset(snapshot);
            m.trail.extend(trail::run_variant(ngp, world, dt, v));
        }
        if want.contains("pedal-sweep") {
            for p in pedal_sweep() {
                ngp.reset(snapshot);
                m.trail.extend(trail::run_fixed(ngp, world, dt, 90., p, 0.22));
            }
        }
    }
    // Rest.
    if nominal && has(want, &["rest"]) {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.rest = r.rest();
    }
    // Flat out (accel + top).
    if has(want, &["accel", "top"]) {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.pace = r.pace(perturb);
    }
    // Handling: ramp, steps, lift, brake-in-turn. Every run (nominal or perturbed) drives its
    // own ramp and reads its steers from it, as `handling.py` does per physics; only the lift
    // probe is nominal-only (a perturbed run reuses the nominal accepted share, pre-seeded).
    let run_ramp = has(want, &["circle", "roll", "step", "lift", "brake-turn"]);
    if run_ramp {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        let trace = r.pad(manoeuvre(Kind::RampSteer, ENTRY_KMH, RAMP_RATE, 1.0), perturb);
        m.ramp = analyse_ramp(&trace).ok();
        m.roll = Some(analyse_roll(&trace, -1.0));
        let ramp = m.ramp.clone();
        if let Some(ramp) = ramp {
            if has(want, &["step"]) {
                for (slot, amp) in [(0, ramp.steer04), (1, ramp.steer09)] {
                    if let Some(amp) = amp {
                        ngp.reset(snapshot);
                        let mut r = Runner2 { car: ngp, world, dt };
                        let trace = r.pad(manoeuvre(Kind::StepSteer, ENTRY_KMH, amp, 1.0), perturb);
                        let step = analyse_step(&trace, amp).ok();
                        if slot == 0 {
                            m.step_low = step;
                        } else {
                            m.step_high = step;
                        }
                    }
                }
            }
            if has(want, &["lift", "brake-turn"]) {
                let mut probe = |amp: f64| {
                    ngp.reset(snapshot);
                    let mut r = Runner2 { car: &mut *ngp, world: &mut *world, dt };
                    analyse_circle(&r.pad(manoeuvre(Kind::LiftInTurn, ENTRY_KMH, amp, 1.0), perturb)).ok()
                };
                let found = if nominal || m.lift_amp.is_none() { probe_lift(&ramp, 0.9, &mut probe) } else { None };
                if let Some((share, amp)) = found {
                    (m.lift_share, m.lift_amp) = (Some(share), Some(amp));
                }
                if let Some(amp) = m.lift_amp {
                    ngp_circle_runs(ngp, snapshot, world, amp, perturb, want, m);
                }
            }
        }
    }
    // Braking/coast here only when this boot already has clutch help off.
    if !clutch_help {
        run_ngp_brakes(ngp, snapshot, world, m, perturb, want, drag_b);
    }
}

/// NGP's lift and brake-in-turn at the circle's steering `amp`.
fn ngp_circle_runs(
    ngp: &mut NgpCar,
    snapshot: &RunSnapshot,
    world: &mut dyn WorldQuery,
    amp: f64,
    perturb: f32,
    want: &HashSet<String>,
    m: &mut CarMetrics,
) {
    let dt = ngp.dt();
    if has(want, &["lift"]) {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.lift = analyse_circle(&r.pad(manoeuvre(Kind::LiftInTurn, ENTRY_KMH, amp, 1.0), perturb)).ok();
    }
    if has(want, &["brake-turn"]) {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.brake_turn =
            analyse_circle(&r.pad(manoeuvre(Kind::BrakeInTurn, ENTRY_KMH, amp, BRAKE_TURN_PEDAL), perturb)).ok();
    }
}

/// Our brake-in-turn at NGP's deceleration `target` (m/s², NGP's `decel1` at [`BRAKE_TURN_PEDAL`]): `run` brakes at a
/// pedal; from NGP's pedal, at most [`BRAKE_TURN_TRIES`] runs toward the target, the closest kept. Without a target
/// (NGP's run failed), the one run at NGP's pedal.
fn matched_brake_turn(name: &str, target: Option<f64>, run: &mut dyn FnMut(f32) -> Option<Circle>) -> Option<Circle> {
    let mut tried: Vec<(f64, f64)> = Vec::new();
    let mut best: Option<(f64, Circle)> = None;
    let mut runs = Vec::new();
    let mut pedal = f64::from(BRAKE_TURN_PEDAL);
    for _ in 0..BRAKE_TURN_TRIES {
        let Some(circle) = run(pedal as f32) else { break };
        tried.push((pedal, circle.decel1));
        runs.push(format!("{pedal:.3}:{:.2} (dr1 {:.2}, db1 {:.2})", circle.decel1, circle.dr1, circle.db1));
        let Some(target) = target else { return Some(circle) };
        let off = (circle.decel1 - target).abs() / target.abs().max(1e-6);
        if best.as_ref().is_none_or(|(b, _)| off < *b) {
            best = Some((off, circle));
        }
        if off <= BRAKE_TURN_MATCH {
            break;
        }
        pedal = brake_pedal_toward(&tried, target);
    }
    eprintln!("car-tests: {name} brake-turn pedal:decel {} toward NGP's {target:.2?} m/s2", runs.join(", "));
    best.map(|(_, c)| c)
}

/// The lift probe: the shares of the car's peak g from `from` down (`metrics::FRACTIONS`), the first whose circle
/// `run` (a lift-in-turn at the share's steering) finds steady, as `(share, steering)`; else the last share run.
/// Both cars probe, ours from NGP's accepted share, so the two compare on one share of their peak g (a car at 0.9
/// of its limit lifting against one at 0.6 of its own measures the shares, not the cars).
fn probe_lift(ramp: &Ramp, from: f64, run: &mut dyn FnMut(f64) -> Option<Circle>) -> Option<(f64, f64)> {
    let mut last = None;
    for &f in FRACTIONS.iter().filter(|&&f| f <= from + 1e-9) {
        let Some(amp) = ramp.steer_at(f) else { continue };
        match run(amp) {
            Some(c) if c.steady => return Some((f, amp)),
            Some(_) => last = Some((f, amp)),
            None => {}
        }
    }
    last
}

/// NGP's braking and coast (clutch help off boot, or this boot when it already is).
fn run_ngp_brakes(
    ngp: &mut NgpCar,
    snapshot: &RunSnapshot,
    world: &mut dyn WorldQuery,
    m: &mut CarMetrics,
    perturb: f32,
    want: &HashSet<String>,
    drag_b: f64,
) {
    let dt = ngp.dt();
    if has(want, &["brake"]) {
        for (kmh, slot) in [(100.0, 0), (150.0, 1)] {
            ngp.reset(snapshot);
            let mut r = Runner2 { car: ngp, world, dt };
            let b = r.brake(kmh, None, perturb);
            if slot == 0 {
                m.brake100 = b;
            } else {
                m.brake150 = b;
            }
        }
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.brake100t = r.brake(100.0, Some(THRESHOLD_SLIP), perturb);
    }
    if has(want, &["coast"]) {
        ngp.reset(snapshot);
        let mut r = Runner2 { car: ngp, world, dt };
        m.coast = r.coast(drag_b, perturb);
    }
}

/// Our physical car's set (the same schedules; fresh build and place per run).
#[allow(clippy::too_many_arguments)]
fn run_physical_set(
    args: &mut Args,
    data: &Data,
    stage: &StageData,
    entry: &Entry,
    start: &CarPose,
    ground_z: f32,
    plane: &PadPlane,
    use_stage: bool,
    prepared: &Prepared,
    surface: &str,
    engine: &str,
    m: &mut CarMetrics,
    want: &HashSet<String>,
    ngp_share: Option<f64>,
    ngp_at: &mut dyn FnMut(f64) -> Option<(f64, f64)>,
) {
    // `--ct-step`: the physical car's step (its own 7 ms unless given; the live game steps it at 1/720 s).
    let dt = args.ct_step.unwrap_or(PHYS_STEP);
    // In stage mode the world is the stage alone, without NGP's car (never stepped).
    let stage_car = if use_stage {
        attempt("boot (stage world)", &entry.name, || boot_stage_world(args, data, stage, entry))
    } else {
        None
    };
    let fresh = |perturb_note: &str| -> Option<(rerbr_car_physics::Car, PhysWorld<'_>)> {
        let _ = perturb_note;
        let car = attempt("build physical", &entry.name, || {
            build_physical_car(&entry.spec, prepared, engine, surface, None)
        })?;
        let mut car = car;
        place_physical(&mut car, start, ground_z);
        let mut world = match (&stage_car, use_stage) {
            (Some(world), true) => PhysWorld::Stage(StageWorld::new(&world.runner)),
            _ => PhysWorld::Flat(plane.clone()),
        };
        // Lowered from the init pose the tyres keep their scrub as side force, which holds the car up: every
        // test starts from the car stood on its wheels, as the live start does.
        car.settle(dt, &mut world, 2.0);
        Some((car, world))
    };
    if want.contains("trail") {
        for (b, s) in trail::scales() {
            if let Some((mut car, mut world)) = fresh("trail") {
                m.trail.extend(trail::run(&mut car, &mut world, dt, b, s));
            }
        }
    }
    for v in trail_variants(want) {
        if let Some((mut car, mut world)) = fresh("trail-variant") {
            m.trail.extend(trail::run_variant(&mut car, &mut world, dt, v));
        }
    }
    if want.contains("pedal-sweep") {
        for p in pedal_sweep() {
            if let Some((mut car, mut world)) = fresh("pedal-sweep") {
                m.trail.extend(trail::run_fixed(&mut car, &mut world, dt, 90., p, 0.22));
            }
        }
    }
    // Rest.
    if has(want, &["rest"]) {
        if let Some((mut car, mut world)) = fresh("rest") {
            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
            m.rest = r.rest();
        }
    }
    if has(want, &["accel", "top"]) {
        if let Some((mut car, mut world)) = fresh("pace") {
            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
            m.pace = r.pace(0.0);
        }
    }
    if has(want, &["brake"]) {
        for (kmh, slot) in [(100.0, 0), (150.0, 1)] {
            if let Some((mut car, mut world)) = fresh("brake") {
                let mut r = Runner2 { car: &mut car, world: &mut world, dt };
                let b = r.brake(kmh, None, 0.0);
                if slot == 0 {
                    m.brake100 = b;
                } else {
                    m.brake150 = b;
                }
            }
        }
        if let Some((mut car, mut world)) = fresh("brake-threshold") {
            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
            m.brake100t = r.brake(100.0, Some(THRESHOLD_SLIP), 0.0);
        }
    }
    if has(want, &["coast"]) {
        if let Some((mut car, mut world)) = fresh("coast") {
            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
            m.coast = r.coast(entry.drag_b, 0.0);
        }
    }
    if has(want, &["circle", "roll", "step", "lift", "brake-turn"]) {
        if let Some((mut car, mut world)) = fresh("ramp") {
            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
            let trace = r.pad(manoeuvre(Kind::RampSteer, ENTRY_KMH, RAMP_RATE, 1.0), 0.0);
            m.ramp = analyse_ramp(&trace).ok();
            m.roll = Some(analyse_roll(&trace, 1.0));
        }
        if let Some(ramp) = m.ramp.clone() {
            if has(want, &["step"]) {
                for (slot, amp) in [(0, ramp.steer04), (1, ramp.steer09)] {
                    if let Some(amp) = amp {
                        if let Some((mut car, mut world)) = fresh("step") {
                            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
                            let trace = r.pad(manoeuvre(Kind::StepSteer, ENTRY_KMH, amp, 1.0), 0.0);
                            let step = analyse_step(&trace, amp).ok();
                            if slot == 0 {
                                m.step_low = step;
                            } else {
                                m.step_high = step;
                            }
                        }
                    }
                }
            }
            if has(want, &["lift", "brake-turn"]) {
                // The lift probe, from NGP's accepted share down (`probe_lift`).
                let mut probe = |amp: f64| {
                    let (mut car, mut world) = fresh("lift probe")?;
                    let mut r = Runner2 { car: &mut car, world: &mut world, dt };
                    analyse_circle(&r.pad(manoeuvre(Kind::LiftInTurn, ENTRY_KMH, amp, 1.0), 0.0)).ok()
                };
                let found = probe_lift(&ramp, ngp_share.unwrap_or(0.9), &mut probe);
                (m.lift_share, m.lift_amp) = (found.map(|f| f.0), found.map(|f| f.1));
                let target = found.and_then(|(share, _)| ngp_at(share));
                if let Some(amp) = m.lift_amp {
                    if has(want, &["lift"]) {
                        if let Some((mut car, mut world)) = fresh("lift") {
                            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
                            let trace = r.pad(manoeuvre(Kind::LiftInTurn, ENTRY_KMH, amp, 1.0), 0.0);
                            m.lift = analyse_circle(&trace).ok();
                        }
                    }
                    if has(want, &["brake-turn"]) {
                        let mut trial = |steer, pedal, reference_inputs| {
                            let (mut car, mut world) = fresh("brake-turn")?;
                            let mut r = Runner2 { car: &mut car, world: &mut world, dt };
                            let circle =
                                analyse_circle(&r.pad(manoeuvre(Kind::BrakeInTurn, ENTRY_KMH, steer, pedal), 0.0))
                                    .ok()?;
                            m.brake_trials.push(BrakeTrial { pedal, steer, reference_inputs, circle });
                            Some(circle)
                        };
                        m.brake_turn = matched_brake_turn(&entry.name, target.map(|(decel, _)| decel), &mut |pedal| {
                            trial(amp, pedal, false)
                        });
                        // Hold both commands equal as a separate observation. The entry may no longer be steady.
                        if let Some((_, steer)) = target {
                            trial(steer, BRAKE_TURN_PEDAL, true);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod pairing_tests {
    use super::*;
    use crate::profile::Profile;

    #[test]
    fn an_explicit_pack_keeps_its_model_for_both_reference_boots() {
        let mut args = Args::default();
        let path = PathBuf::from("installed/Audi quattro A1 GrpB");
        args.pack_car.pack = Some(path.clone());
        args.pack_car.model = Some("Cars/quattro/a1.sgc".into());
        let original = args.pack_car.clone();
        assert_eq!(pack_paths(&args).unwrap(), [path]);
        for _ in 0..2 {
            select_car(&mut args, "Audi quattro A1 GrpB");
            assert_eq!(args.pack_car, original);
            assert!(args.rsf_car.is_none());
        }
        let mut survey = Args::default();
        select_car(&mut survey, "one");
        select_car(&mut survey, "two");
        assert_eq!(survey.rsf_car.as_deref(), Some("two"));
    }

    #[test]
    fn stage_stop_preserves_the_finish_sample_for_interpolation() {
        let start = 0.0001;
        let target = 5000.0;
        let stop = stage_stop(start + target);
        assert_eq!(stage_stop(target), 5000.0);
        assert_eq!(stop, 5000.0_f32.next_up());
        assert_eq!(stage_stop(target + 0.0004), stop);
        let sample = |t, dist| MetricSample { t, dist, speed: 20.0, off: 0.0 };
        let samples = [sample(0.0, target), sample(1.0, f64::from(stop))];
        let time = analyse_stage(&samples, start, target, &[]).time_to.unwrap();
        assert!(time > 0.0 && time < 1.0);
    }

    #[test]
    fn both_references_use_the_same_physical_build_by_default() {
        let mut args = Args::default();
        for (engine, tyre) in [("realistic", "brush-ngp"), ("curve", "catalogue")] {
            let pair = comparisons(&args);
            assert_eq!(pair.len(), 2);
            assert_eq!(pair[0].profile, Profile::EXPERIMENTAL);
            assert_eq!(pair[1].profile, Profile::NGP);
            assert!(pair.iter().all(|p| p.engine == engine && p.tyre == tyre));
            args.ct_engine = Some("curve".into());
            args.ct_tyre = Some("catalogue".into());
        }
    }
}
