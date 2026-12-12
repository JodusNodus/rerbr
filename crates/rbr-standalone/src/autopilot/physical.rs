//! Our physical car on a real stage (`--physics physical --autopilot`, slice 4): the stage boots as
//! today and stays the world — `StageWorld` ground and surfaces for the car, the typed `DriveLine` for its
//! progress, the stage's `.trk` driveline for the controller — while the car itself is
//! `rerbr-car-physics`' (built by [`crate::car_tests::build_physical_car`] from the chosen car's spec core),
//! placed at the pose the boot gave NGP's car and stepped at its own step (0.007 s) through the contract.
//! The autopilot drives it through [`SenseCar`]: `pose`, `wheels`, `drive` and `DriveLine::progress`, never
//! through NGP's image.
//!
//! NGP's car stays where the boot left it: `live` is never stepped by this loop, so its car sits parked and
//! frozen at the start in the booted world. It cannot interfere: there are no contacts between the cars yet
//! (contract item 5), and the ground queries run over the stage's static meshes, as they do under the pad
//! closeness tests with NGP's car parked beside the physical one. The gameplay loop (countdown, timing,
//! finish) is not stepped either: the loop holds the handbrake for the race clock's countdown itself, and
//! the drive ends at the driveline's end, at `stop_distance` (the closeness tests' first 5 km), when the
//! controller gives up (stuck, rolled), when the car is over `OFF_ROAD` m off the driveline for
//! `OFF_ROAD_STEPS` steps, or when it falls (no wheel on the ground, sinking) or its pose goes non-finite.
//! Saves, records and replays are out of scope (rejected in `args`).
//!
//! The controller is the same [`Driver`] the NGP drive runs, at its 7 ms step (`per == 1`, so none of its
//! NGP-only launch, declutch and stall logic runs: our car has its own clutch, and no clutch help). The
//! countdown holds the handbrake with the engine revved in neutral, as the NGP drive does. On gravel the
//! brush runs at the world's friction for the surface: the loose-surface tyre is not wired through the
//! `Tyre` interface yet (slice 4 reports the behaviour as it is).

use std::fmt::Write as _;

use rbr_gameplay::control::QuantizedControl;
use rbr_gameplay::race_clock::COUNTDOWN;
use rbr_physics::engine_driveline::drive_line::DriveLinePoint;
use rbr_physics::stage::typed::DriveLine;
use rbr_physics::step::read::StageWorld;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, WorldQuery};

use super::drive::{specific_force, yaw_and_sideslip};
use super::{distance, point, sub, Driver, Sense, SenseCar, StageSample, OFF_ROAD, OFF_ROAD_STEPS, TOP_SPEED};
use crate::live::Live;
use crate::stage::StageData;

/// The physical car's step (its `support::STEP`, the game's 7 ms).
pub const STEP: f32 = rerbr_car_physics::support::STEP;
/// Steps airborne and sinking before the drive ends as fallen through the ground (about 2 s).
const FALL_STEPS: u32 = 300;
/// The trace header, the NGP trace's columns (`drive.rs`'s `TRACE_HEADER` plus the past/yaw/beta columns).
const TRACE_HEADER: &str =
    "# step time speed thr brk gear engine x y z off str locked wfl wfr wrl wrr ffb glong glat since yaw beta\n";

/// The sense state the physical car needs beyond its contract reads: the world's drive line and the last
/// progress (its hint), and the spec figures the geared engine speed takes (the total ratio per gear, the
/// driven wheels and their radii).
pub struct PhysicalSense {
    line: DriveLine,
    hint: f32,
    /// Total ratio (gear × final drive) per forward gear, first first.
    ratios: Vec<f32>,
    driven: Vec<usize>,
    radii: [f32; 4],
}

/// Our physical car behind [`SenseCar`], owning the car so the loop steps it between senses.
pub struct PhysicalCar {
    pub car: rerbr_car_physics::Car,
    sense: PhysicalSense,
}

impl PhysicalCar {
    /// The car from its spec (the geared figures from the spec's core) on `line`, its progress hint at
    /// `start`.
    pub fn new(car: rerbr_car_physics::Car, spec: &rbr_car_spec::car::Car, line: DriveLine, start: CarPose) -> Self {
        let final_drive = spec.driveline.final_drive.unwrap_or(1.0) as f32;
        let ratios: Vec<f32> = spec.driveline.gear_ratios.iter().map(|r| *r as f32 * final_drive).collect();
        let driven = match spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd) {
            rbr_car_spec::Layout::Fwd => vec![0, 1],
            rbr_car_spec::Layout::Rwd => vec![2, 3],
            rbr_car_spec::Layout::Awd => vec![0, 1, 2, 3],
        };
        let any_radius = spec.tyre_radius.unwrap_or(0.3) as f32;
        let radii = std::array::from_fn(|i| {
            spec.tyres[i / 2].radius.map(|r| r as f32).filter(|r| *r > 0.0).unwrap_or(any_radius)
        });
        let hint = line.progress(start.position, 0.0);
        PhysicalCar { car, sense: PhysicalSense { line, hint, ratios, driven, radii } }
    }
}

impl SenseCar for PhysicalCar {
    /// The sense through the contract: pose and wheels and drive as reads, progress from the world's drive
    /// line at the pose. `held` is false (the loop's countdown is its own; no outside assistance is modelled).
    /// `geared` is the driven wheels' mean spin times the gear's total ratio (0 out of a forward gear).
    fn sense(&mut self) -> Sense {
        let pose = self.car.pose();
        self.sense.hint = self.sense.line.progress(pose.position, self.sense.hint);
        let drive = self.car.drive();
        let wheels = self.car.wheels();
        let geared = if drive.gear >= 1 {
            let ratio = self.sense.ratios.get((drive.gear - 1) as usize).copied().unwrap_or(0.0);
            let spin = self.sense.driven.iter().map(|&i| wheels[i].rim_speed / self.sense.radii[i]).sum::<f32>()
                / self.sense.driven.len().max(1) as f32;
            spin * ratio
        } else {
            0.0
        };
        Sense {
            pose,
            parameter: self.sense.hint,
            gear: (drive.gear + 1).max(0) as u32,
            engine: drive.engine_speed,
            held: false,
            wheels: wheels.map(|w| w.rim_speed.abs()),
            geared,
        }
    }
}

/// The typed drive line of the booted stage: the runner's held one where it holds it, else the line built
/// from the stage's `.trk` records (the same entries).
pub fn drive_line(live: &Live, stage: &StageData) -> DriveLine {
    let held = live.runner().with_held(|t| t.and_then(|t| t.stage.line.as_ref().map(|(_, l)| l.clone())));
    held.unwrap_or_else(|| {
        // The `.trk` records as drive-line entries (`stage::drive_line_entries`, over the records directly).
        let points: Vec<DriveLinePoint> = stage
            .track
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

/// Place `car` at the start: the pose the boot gave NGP's car (position x/y and orientation), at its own
/// init height over the ground sampled under it (the pad tests' placement).
pub fn place_at_start(car: &mut rerbr_car_physics::Car, live: &Live) {
    let boot = rbr_physics::step::read::car_pose(live.runner());
    let world = StageWorld::new(live.runner());
    let ground = world.ground([boot.position[0], boot.position[1], boot.position[2] + 5.0], [0.0, 0.0, -1.0], 10.0);
    let pose = match ground {
        Some(hit) => CarPose {
            position: [boot.position[0], boot.position[1], hit.point[2] + car.origin_height_at_init()],
            orientation: boot.orientation,
            velocity: [0.0; 3],
        },
        None => CarPose { velocity: [0.0; 3], ..boot },
    };
    car.place(pose);
}

/// The chosen car's spec and pack files, for the physical build: a pack car (`--rsf-car`/`--car-pack`,
/// resolved into the race's `car_pack`) imported pack -> spec, or a `--car-spec` file read as it stands.
/// A retail slot car has neither: refused, since the physical car builds from a spec's core.
pub struct RaceCar {
    pub spec: rbr_car_spec::car::Car,
    pub files: Vec<rbr_ngp_car::PackFile>,
}

pub fn race_car(race: &crate::boot::Race, spec_path: Option<&std::path::Path>) -> Result<RaceCar, String> {
    if let Some(pack) = race.car_pack.as_ref().and_then(|cp| cp.pack.as_ref()) {
        let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let files: Vec<rbr_ngp_car::PackFile> =
            pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
        let spec = rbr_ngp_car::import(&name, &files)?.car;
        return Ok(RaceCar { spec, files });
    }
    if let Some(path) = spec_path {
        let spec = rbr_car_spec::car::Car::read(path).map_err(|e| format!("--car-spec {}: {e}", path.display()))?;
        return Ok(RaceCar { spec, files: Vec::new() });
    }
    Err("--physics physical needs a pack car (--rsf-car or --car-pack) or --car-spec FILE: the physical car is built from its spec".into())
}

/// A `QuantizedControl` as the contract's `CarControl` for the physical car: the replay entry's mapping,
/// with a gear select read in the HUD's numbers the driver emits (0 reverse, 1 neutral, 2 first) turned
/// into the drive's gear number the driveline selects by (-1, 0, 1; -1 wraps, and the driveline's cast
/// back to `i32` recovers it).
fn control_of(q: &QuantizedControl) -> CarControl {
    let mut c = q.car_control();
    if c.flags & 0x04 != 0 {
        if let Some(g) = c.gear {
            c.gear = Some((g as i32 - 1) as u32);
        }
    }
    c
}

/// How a physical stage drive ended.
pub struct PhysicalDrove {
    pub steps: u32,
    pub end: String,
    /// Reached the driveline's end (or `stop_distance`).
    pub reached: bool,
    pub samples: Vec<StageSample>,
    /// The trace text (the `--trace-speed` columns; the ffb column 0: no NGP steering torque is read).
    pub trace: String,
}

/// Drive the physical car from the stage start for at most `steps` of its steps, at most `top` m/s
/// ([`TOP_SPEED`] if `None`), stopping at `stop_distance` (m along the driveline) if given, else at the
/// driveline's end (a circuit's unrolled line runs to the step limit). `live` supplies only the booted
/// world and is never stepped.
pub fn drive_physical(
    live: &Live,
    mut car: PhysicalCar,
    stage: &StageData,
    steps: u32,
    top: Option<f32>,
    flat_out: bool,
    stop_distance: Option<f32>,
) -> PhysicalDrove {
    let top = top.unwrap_or(TOP_SPEED);
    let (line, line_values) = stage.line();
    let mut driver = Driver::new(line, line_values.to_vec(), top, None)
        .with_step(STEP)
        .with_flat_out(flat_out)
        .with_obstacles(&stage.obstacles);
    if let Some(period) = stage.period() {
        driver = driver.with_period(period);
    }
    let rev_limit = car.car.drive().rev_limit * 30.0 / std::f32::consts::PI;
    if rev_limit > 0.0 {
        driver = driver.with_limit(rev_limit);
    }
    let total = *line_values.last().unwrap_or(&0.0);
    let finish_dist = if stage.period().is_some() { f32::INFINITY } else { (total - 1.0).max(0.0) };
    let mut world = StageWorld::new(live.runner());
    let mut samples: Vec<StageSample> = Vec::new();
    let mut trace = String::from(TRACE_HEADER);
    let mut before: Option<[f32; 3]> = None;
    let mut prev_q = QuantizedControl::default();
    let mut end = format!("the step limit ({steps})");
    let mut reached = false;
    let mut done = 0u32;
    let mut off_road = 0u32;
    let mut airborne = 0u32;
    for k in 0..steps {
        done = k + 1;
        let sense = car.sense();
        let elapsed = k as f32 * STEP;
        let pose = sense.pose;
        if !pose.position.iter().chain(pose.velocity.iter()).chain(pose.orientation.iter()).all(|v| v.is_finite()) {
            end = format!("a non-finite pose at step {k}");
            break;
        }
        let at_dist = distance(&driver.values, sense.parameter);
        let off_pt = sub(pose.position, point(driver.track, sense.parameter));
        let off = off_pt[0].hypot(off_pt[1]);
        samples.push(StageSample { step: k, t: elapsed - COUNTDOWN, dist: at_dist, speed: pose.speed(), off });
        let (glong, glat) = before.map_or((0.0, 0.0), |v| specific_force(&pose, v, STEP));
        before = Some(pose.velocity);
        let (yaw, beta) = yaw_and_sideslip(&pose);
        let _ = writeln!(
            trace,
            "{k} {elapsed:.4} {:.3} {:.3} {:.3} {} {:.0} {:.2} {:.2} {:.2} {off:.2} {:.3} {:.0} {:.3} {:.3} {:.3} {:.3} {:.3} {glong:.4} {glat:.4} -1 {:.4} {beta:.5}",
            pose.speed(),
            f32::from(prev_q.throttle) / 255.0,
            f32::from(prev_q.brake) / 255.0,
            sense.gear,
            sense.engine,
            pose.position[0],
            pose.position[1],
            pose.position[2],
            f32::from(prev_q.steering) * (2.0 / 255.0),
            sense.geared,
            sense.wheels[0],
            sense.wheels[1],
            sense.wheels[2],
            sense.wheels[3],
            0.0,
            yaw,
        );
        if let Some(limit) = stop_distance {
            if at_dist >= limit {
                end = format!("the stop distance ({limit} m)");
                reached = true;
                break;
            }
        }
        if at_dist >= finish_dist {
            end = "the finish (the driveline's end)".to_owned();
            reached = true;
            break;
        }
        if let Some(why) = &driver.gave_up {
            end = why.clone();
            break;
        }
        off_road = if off > OFF_ROAD { off_road + 1 } else { 0 };
        if off_road >= driver.steps(OFF_ROAD_STEPS) {
            end = format!("off the road at step {k} (over {OFF_ROAD} m from the driveline for {OFF_ROAD_STEPS} steps)");
            break;
        }
        let wheels = car.car.wheels();
        airborne = if wheels.iter().all(|w| !w.on_ground) { airborne + 1 } else { 0 };
        if airborne >= FALL_STEPS && pose.velocity[2] < -3.0 {
            end = format!("fell through the ground at step {k} (airborne, sinking at {:.1} m/s)", pose.velocity[2]);
            break;
        }
        if k % 500 == 0 {
            eprintln!(
                "physical: step {k}: at {at_dist:.1} of {total:.1} m, {off:.1} m off the driveline, {:.1} m/s, gear {}, engine {:.0} rad/s, at {:.0},{:.0},{:.1}",
                pose.speed(),
                sense.gear,
                sense.engine,
                pose.position[0],
                pose.position[1],
                pose.position[2]
            );
        }
        // The countdown (the race clock's 7 s): handbrake on, engine revved in neutral, as the NGP drive
        // holds it (no jump start); the car settles on its suspension meanwhile.
        let q = if elapsed < COUNTDOWN {
            driver.countdown(k + 1, &sense).unwrap_or(QuantizedControl {
                handbrake: 255,
                throttle: 255,
                ..QuantizedControl::default()
            })
        } else {
            let finished = at_dist >= finish_dist;
            driver.control(k + 1, &sense, finished)
        };
        prev_q = q;
        car.car.step(STEP, &control_of(&q), &mut world);
    }
    PhysicalDrove { steps: done, end, reached, samples, trace }
}
