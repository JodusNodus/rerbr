//! Our physical car on a real stage (`--physics physical --autopilot`, slice 4): the stage boots as
//! today and stays the world — `StageWorld` ground and surfaces for the car, the typed `DriveLine` for its
//! progress, the stage's `.trk` driveline for the controller — while the car itself is
//! `rerbr-car-physics`' (built by [`physical::build_physical_car`] from the chosen car's spec core),
//! placed at the pose the boot gave NGP's car and stepped at its own step (0.007 s) through the contract.
//! The autopilot drives it through [`SenseCar`]: `pose`, `wheels`, `drive` and `DriveLine::progress`, never
//! through NGP's image.
//!
//! NGP's car stays where the boot left it: `live` is never stepped by this loop, so its car sits parked and
//! frozen at the start in the booted world. It cannot interfere: there are no contacts between the cars yet
//! (contract item 5), and the ground queries run over the stage's static meshes, as they do under the pad
//! closeness tests with NGP's car parked beside the physical one. The gameplay loop (countdown, timing,
//! finish) is not stepped either: the loop holds the handbrake for the race clock's countdown itself, and
//! the drive ends at the finish line (the driveline's end without one), at `stop_distance` (the closeness tests' first
//! 5 km), when the controller gives up (stuck, rolled), when the car is over `OFF_ROAD` m off the driveline for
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
use rbr_world::StageWorld;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::aids;

use super::drive::{specific_force, yaw_and_sideslip};
use super::{distance, point, sub, Driver, Sense, SenseCar, StageSample, OFF_ROAD, OFF_ROAD_STEPS, TOP_SPEED};
use crate::live::Live;
use crate::physics::physical::{self, Physical, STEP};
use crate::stage::StageData;

/// Preserve the original 300-step window at 7 ms, including when tracing at a different rate.
const FALL_TIME: f32 = 300.0 * STEP;

/// A rolling car can have all wheels clear while the body is still hitting the road.
fn falling(unsupported: &mut u32, dt: f32, supported: bool, vz: f32) -> bool {
    *unsupported = if supported { 0 } else { *unsupported + 1 };
    *unsupported as f32 * dt >= FALL_TIME && vz < -3.0
}

/// The trace header, the NGP trace's columns (`drive.rs`'s `TRACE_HEADER` plus the past/yaw/beta columns).
const TRACE_HEADER: &str =
    "# step time speed thr brk gear engine x y z off str locked wfl wfr wrl wrr ffb glong glat since yaw beta\n";

/// The research trace's front wheel columns (`RERBR_TRACE_WHEELS`).
const WHEEL_HEADER: &str = " fl_fz fl_fy fl_fx fl_sy fl_mz fl_travel fr_fz fr_fy fr_fx fr_sy fr_mz fr_travel \
     align lateral longitudinal load struck fl_gz fl_nx fl_ny fr_gz fr_nx fr_ny rl_fz rl_travel rr_fz rr_travel vz\n";

/// The front wheels' columns after the step: load, lateral and longitudinal force, lateral slip, aligning moment,
/// strut travel; then the column torque's parts summed over the two wheels, the ground under them, the rear wheels'
/// load and strut travel, and the car's vertical speed (the ride).
fn front_wheels(car: &Physical) -> String {
    let wheels = car.car.wheels();
    let mut line = String::new();
    for w in &wheels[..2] {
        let _ = write!(
            line,
            " {:.1} {:.1} {:.1} {:.5} {:.3} {:.5}",
            w.load, w.lateral_force, w.longitudinal_force, w.lateral_slip, w.aligning_moment, w.pose.strut_travel
        );
    }
    let parts = car.car.steer_parts();
    for (left, right) in parts[0].iter().zip(&parts[1]) {
        let _ = write!(line, " {:.3}", left + right);
    }
    for g in &car.car.ground_reads()[..2] {
        let _ = write!(line, " {:.5} {:.5} {:.5}", g[2], g[3], g[4]);
    }
    for w in &wheels[2..] {
        let _ = write!(line, " {:.1} {:.5}", w.load, w.pose.strut_travel);
    }
    let _ = write!(line, " {:.4}", car.pose().velocity[2]);
    line
}

/// Our physical car behind [`SenseCar`]: the shared adapter ([`Physical`]), stepped by the loop between senses.
pub type PhysicalCar = Physical;

impl SenseCar for Physical {
    fn sense(&mut self) -> Sense {
        sense(self)
    }
}

/// The sense through the contract: pose and wheels and drive as reads, progress from the world's drive line after
/// the last step. `held` is false (the headless loop's countdown is its own; no outside assistance is modelled).
/// `geared` is the driven wheels' mean spin times the gear's total ratio (0 out of a forward gear).
pub fn sense(car: &Physical) -> Sense {
    let drive = car.car.drive();
    let wheels = car.car.wheels();
    Sense {
        pose: car.pose(),
        parameter: car.parameter(),
        gear: (drive.gear + 1).max(0) as u32,
        engine: drive.engine_speed,
        held: false,
        wheels: wheels.map(|w| w.rim_speed.abs()),
        geared: car.gearing.geared(drive.gear, &wheels),
    }
}

/// A `QuantizedControl` as the contract's `CarControl` for the physical car: the replay entry's mapping, a gear
/// select in the HUD's numbers the driver emits (0 reverse, 1 neutral, 2 first, NGP's) as the drive's
/// ([`physical::car_control`]).
fn control_of(q: &QuantizedControl) -> CarControl {
    physical::car_control(q.car_control())
}

/// How a physical stage drive ended.
pub struct PhysicalDrove {
    pub steps: u32,
    pub end: String,
    /// Reached the finish line (or the driveline's end without one, or `stop_distance`).
    pub reached: bool,
    pub samples: Vec<StageSample>,
    /// The trace text (the `--trace-speed` columns; the ffb column is our tyres' torque before the curve, NGP's
    /// filtered torque's units, 0 without the car's force feedback set).
    pub trace: String,
    /// The damage the car carries out of the drive (`--damage-out`), where it has any rules.
    pub damage: Option<rbr_gameplay::car_damage::CarriedDamage>,
}

/// Drive the physical car from the stage start for at most `steps` of its steps, at most `top` m/s
/// ([`TOP_SPEED`] if `None`), stopping at `stop_distance` (m along the driveline) if given, else at the
/// finish line (the driveline's end without one; a circuit's unrolled line runs to the step limit). `live` supplies only the booted
/// world and is never stepped.
#[allow(clippy::too_many_arguments)]
pub fn drive_physical(
    live: &Live,
    mut car: PhysicalCar,
    stage: &StageData,
    steps: u32,
    top: Option<f32>,
    flat_out: bool,
    plan: Option<super::Plan>,
    stop_distance: Option<f32>,
) -> PhysicalDrove {
    let top = top.unwrap_or(TOP_SPEED);
    // Research (force feedback detail): `RERBR_DRIVE_HZ` steps the car at that rate (the live clock's 720), and
    // `RERBR_TRACE_WHEELS` adds the front wheels' columns to the trace.
    let step_s = std::env::var("RERBR_DRIVE_HZ").ok().and_then(|v| v.parse::<f32>().ok()).map_or(STEP, |hz| 1.0 / hz);
    let trace_wheels = std::env::var_os("RERBR_TRACE_WHEELS").is_some();
    // The autopilot drives with the clutch help, the game's default (`DriverAids::default`) and what it drives NGP's
    // car with: it works the clutch only in its launch law and has no restart for a stalled engine (its NGP stall
    // logic is off for this car), which a car with a stall rule needs once the engine dies in gear.
    car.set_aids(aids::Settings { clutch_help: true, auto_gears: false });
    let (line, line_values) = stage.line();
    let mut driver = Driver::new(line, line_values.to_vec(), top, None)
        .with_step(step_s)
        .with_physical_car()
        .with_gears(car.top_gear())
        .with_flat_out(flat_out)
        .with_obstacles(&stage.obstacles);
    if let Some(plan) = plan {
        driver = driver.with_plan(plan);
    } else if !flat_out {
        driver = driver.with_hairpins();
    }
    if let Some(period) = stage.period() {
        driver = driver.with_period(period);
    }
    let rev_limit = car.rev_limit_rpm();
    if rev_limit > 0.0 {
        driver = driver.with_limit(rev_limit);
    }
    let total = *line_values.last().unwrap_or(&0.0);
    // The finish line's key, where the stage has one: the brake walls past it stop the car short of the driveline's end,
    // as they stop NGP's (whose drive ends at the time keeper's finish).
    let end_dist = match live.game().time_card().finish {
        line if line > 0.0 => line.min(total - 1.0),
        _ => total - 1.0,
    };
    let finish_dist = if stage.period().is_some() { f32::INFINITY } else { end_dist.max(0.0) };
    let handle = live.runner().world_handle();
    let mut world = StageWorld::new(&handle);
    let mut samples: Vec<StageSample> = Vec::new();
    let mut trace = String::from(TRACE_HEADER);
    if trace_wheels {
        trace.pop();
        trace.push_str(WHEEL_HEADER);
    }
    let mut before: Option<[f32; 3]> = None;
    let mut prev_q = QuantizedControl::default();
    let mut end = format!("the step limit ({steps})");
    let mut reached = false;
    let mut done = 0u32;
    let mut off_road = 0u32;
    let (mut peak_disc, mut coolest_disc) = (0.0f32, f32::MAX);
    // The tyres' temperatures (°C: skin and carcass highest, tread lowest and highest) and the grip factor's range.
    let (mut skin_max, mut carcass_max, mut tread_min, mut tread_max) = (f64::MIN, f64::MIN, f64::MAX, f64::MIN);
    let (mut grip_min, mut grip_max, mut grip_sum, mut grip_n) = (f64::MAX, f64::MIN, 0.0, 0u64);
    // Per wheel (front left, front right, rear left, rear right): the tread's coolest and hottest, the grip factor's lowest.
    let mut wheel_tread = [(f64::MAX, f64::MIN, f64::MAX); 4];
    let mut airborne = 0u32;
    // The body's greatest tilt from upright (deg) and the steps with a wheel off the ground at speed.
    let (mut tilt_max, mut tilt_step, mut wheel_up_steps) = (0.0f32, 0u32, 0u32);
    // Wheel-off steps per wheel at speed, split by the lateral acceleration (g) under 0.3 / from 0.3 to 0.6 / over 0.6.
    let mut up_by = [[0u32; 3]; 4];
    let (mut contact_steps, mut deepest, mut deepest_step) = (0u32, 0.0f32, 0u32);
    let (mut props_awake, mut prop_steps) = (0usize, 0u32);
    // The brake walls: steps inside their segments (and the first), steps they clamped the car (and the largest change
    // along the normal, with its step), the longest contact time.
    let (mut wall_zone, mut wall_first, mut wall_acted) = (0u32, None::<u32>, 0u32);
    let (mut wall_dv, mut wall_dv_step, mut wall_contact) = (0.0f32, 0u32, 0.0f32);
    for k in 0..steps {
        done = k + 1;
        let sense = car.sense();
        let elapsed = k as f32 * step_s;
        let pose = sense.pose;
        if !pose.position.iter().chain(pose.velocity.iter()).chain(pose.orientation.iter()).all(|v| v.is_finite()) {
            end = format!("a non-finite pose at step {k}");
            break;
        }
        let resets = car.car.resets();
        if !resets.none() {
            end = format!("a non-finite state put back at step {k} (hubs {}, tyres {})", resets.hubs, resets.tyres);
            break;
        }
        let at_dist = distance(&driver.values, sense.parameter);
        let off_pt = sub(pose.position, point(driver.track, sense.parameter));
        let off = libm::hypotf(off_pt[0], off_pt[1]);
        samples.push(StageSample { step: k, t: elapsed - COUNTDOWN, dist: at_dist, speed: pose.speed(), off });
        let (glong, glat) = before.map_or((0.0, 0.0), |v| specific_force(&pose, v, step_s));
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
            car.wheel_torque(),
            yaw,
        );
        if trace_wheels {
            trace.pop();
            trace.push_str(&front_wheels(&car));
            trace.push('\n');
        }
        if let Some(limit) = stop_distance {
            if at_dist >= limit {
                end = format!("the stop distance ({limit} m)");
                reached = true;
                break;
            }
        }
        if at_dist >= finish_dist {
            end = "the finish (the finish line)".to_owned();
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
        let tilt = libm::acosf(pose.rotate([0.0, 0.0, 1.0])[2].clamp(-1.0, 1.0)).to_degrees();
        if tilt > tilt_max {
            (tilt_max, tilt_step) = (tilt, k);
        }
        wheel_up_steps += u32::from(pose.speed() > 5.0 && wheels.iter().any(|w| !w.on_ground));
        if pose.speed() > 5.0 {
            let band = if glat.abs() < 0.3 {
                0
            } else if glat.abs() < 0.6 {
                1
            } else {
                2
            };
            for (w, read) in wheels.iter().enumerate() {
                up_by[w][band] += u32::from(!read.on_ground);
            }
        }
        let touch = car.contacts();
        let supported = wheels.iter().any(|w| w.on_ground) || touch.count > 0 || touch.prop_impulse > 0.;
        if falling(&mut airborne, step_s, supported, pose.velocity[2]) {
            end = format!("fell through the ground at step {k} (airborne, sinking at {:.1} m/s)", pose.velocity[2]);
            break;
        }
        let discs = car.car.disc_temperatures();
        peak_disc = discs.into_iter().fold(peak_disc, f32::max);
        coolest_disc = discs.into_iter().fold(coolest_disc, f32::min);
        for (w, r) in car.car.tread_reports().into_iter().enumerate() {
            let Some(r) = r else { continue };
            let t = &mut wheel_tread[w];
            *t = (t.0.min(r.tread), t.1.max(r.tread), t.2.min(r.grip));
            skin_max = skin_max.max(r.surface);
            carcass_max = carcass_max.max(r.carcass);
            (tread_min, tread_max) = (tread_min.min(r.tread), tread_max.max(r.tread));
            (grip_min, grip_max) = (grip_min.min(r.grip), grip_max.max(r.grip));
            (grip_sum, grip_n) = (grip_sum + r.grip, grip_n + 1);
        }
        if k % 500 == 0 {
            eprintln!(
                "physical: step {k}: at {at_dist:.1} of {total:.1} m, {off:.1} m off the driveline, {:.1} m/s, gear {}, engine {:.0} rad/s, at {:.0},{:.0},{:.1}, discs now {:.0} to {:.0} C, {peak_disc:.0} at most",
                pose.speed(),
                sense.gear,
                sense.engine,
                pose.position[0],
                pose.position[1],
                pose.position[2],
                discs.into_iter().fold(f32::MAX, f32::min),
                discs.into_iter().fold(0.0, f32::max)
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
        car.step(step_s, control_of(&q), &mut world);
        let touch = car.contacts();
        if touch.count > 0 {
            contact_steps += 1;
            if touch.deepest > deepest {
                deepest_step = k;
            }
            deepest = deepest.max(touch.deepest);
        }
        props_awake = props_awake.max(touch.props_awake);
        prop_steps += u32::from(touch.prop_impulse > 0.0);
        let wall = car.walls().last;
        wall_zone += u32::from(wall.zone);
        wall_first = wall_first.or(wall.zone.then_some(k));
        wall_acted += u32::from(wall.acted);
        if wall.dv > wall_dv {
            (wall_dv, wall_dv_step) = (wall.dv, k);
        }
        wall_contact = wall_contact.max(car.walls().contact());
    }
    eprintln!(
        "physical: the brake discs ranged {coolest_disc:.0} to {peak_disc:.0} C, the pad's lowest friction share {:.2}",
        rerbr_car_physics::brakes::pad_mu_scale(coolest_disc).min(rerbr_car_physics::brakes::pad_mu_scale(peak_disc))
    );
    let reports: Vec<_> = car.car.tread_reports().into_iter().flatten().collect();
    if let Some(first) = reports.first() {
        // The heat budget: the average over the four tyres and the run, W per path (in: the tread blocks' kept
        // deformation heat, the tyre's share of the surface's friction and the rolling resistance; out: the tread's
        // air, the road, the sidewalls).
        let per = |f: fn(&rerbr_tyre_model::tread::Budget) -> f64| {
            reports.iter().map(|r| f(&r.budget)).sum::<f64>() / reports.len() as f64 / first.budget.seconds.max(1e-9)
        };
        eprintln!(
            "physical: tyre heat budget per tyre, W over {:.0} s: in tread deformation {:.0} + surface friction {:.0} (of {:.0} slip power: {:.0} longitudinal, {:.0} lateral) + rolling {:.0} + brake-disc radiation onto the rim {:.0}; out air {:.0}, road {:.0}, sidewalls {:.0}",
            first.budget.seconds,
            per(|b| b.deformation),
            per(|b| b.friction),
            per(|b| b.slip_long) + per(|b| b.slip_lat),
            per(|b| b.slip_long),
            per(|b| b.slip_lat),
            per(|b| b.rolling),
            per(|b| b.rim),
            per(|b| b.air),
            per(|b| b.road),
            per(|b| b.sidewalls)
        );
    }
    // Each tyre's state at the end of the run (the finish, or the step limit): the tread worn is the share of its depth
    // and the distance's share of 20 km is the Sardinia stage the abrasion coefficient is set to
    // (`rerbr_tyre_model::tread::Data::abrasion`).
    let driven = samples.last().map_or(0.0, |s| s.dist - samples.first().map_or(0.0, |f| f.dist));
    for (name, r) in ["front left", "front right", "rear left", "rear right"].iter().zip(car.car.tread_reports()) {
        if let Some(r) = r {
            eprintln!(
                "physical: {name} tyre after {driven:.0} m: tread {:.1} C, skin {:.1} C, carcass {:.1} C, grip {:.3}, worn {:.2} % of the tread ({:.2} % per 20 km); frictional work {:.2} MJ",
                r.tread,
                r.surface,
                r.carcass,
                r.grip,
                100.0 * r.worn,
                100.0 * r.worn * 20_000.0 / f64::from(driven).max(1.0),
                (r.budget.slip_long + r.budget.slip_lat) * 1e-6
            );
        }
    }
    if grip_min <= grip_max {
        eprintln!(
            "physical: the tyres' tread ranged {tread_min:.0} to {tread_max:.0} C (skin {skin_max:.0} at most, carcass {carcass_max:.0} at most), the grip curve ({}) {grip_min:.3} to {grip_max:.3}, mean {:.3}",
            if rerbr_tyre_model::tread::GRIP_FROM_TEMPERATURE { "applied" } else { "not applied" },
            grip_sum / grip_n as f64
        );
    }
    if grip_min <= grip_max {
        eprintln!(
            "physical: tread coolest-hottest C and the grip factor's lowest, front left / right, rear left / right: {}",
            wheel_tread.map(|(lo, hi, g)| format!("{lo:.0}-{hi:.0} {g:.3}")).join(" / ")
        );
    }
    eprintln!(
        "physical: wheel off the ground at speed by wheel (fl fr rl rr) and lateral g under 0.3 / 0.3-0.6 / over 0.6: {:?}",
        up_by
    );
    eprintln!(
        "physical: the body's greatest tilt from upright {tilt_max:.1} deg (step {tilt_step}); a wheel off the ground at speed on {wheel_up_steps} of {done} steps"
    );
    eprintln!(
        "physical: the body touched the stage on {contact_steps} of {done} steps (deepest {deepest:.3} m at step \
         {deepest_step}); it touched props on {prop_steps} steps, {} moved, at most {props_awake} awake at once",
        car.prop_poses().len()
    );
    eprintln!(
        "physical: the brake walls held the car's centre on {wall_zone} steps (first at {:?}), clamped its velocity on {wall_acted} (at most {wall_dv:.2} m/s along the normal, at step {wall_dv_step}); the wall contact time reached {wall_contact:.2} s",
        wall_first
    );
    if let Some(d) = car.damage() {
        let p = d.peaks();
        eprintln!(
            "physical: the wheel loads at most {:.2} of the top mount's, {:.2} of the hub's and {:.2} of the steering rod's thresholds (1 wears), over them on {:?} wheel-steps; the tyres' pinch {:.2} of the cutting energy at most; {} tyres cut",
            p.top_mount, p.hub, p.rod, p.over, p.pinch, p.punctures
        );
        let fx = d.effects();
        let most = |words: &mut dyn Iterator<Item = f32>| words.fold(0.0f32, |m, w| m.max(w.abs()));
        eprintln!(
            "physical: the wheel words at the end, the most of the four wheels: top mount {:.3} up / {:.3} side, steering rod {:.3}, control arm {:.3}, hub {:.3}",
            most(&mut fx.top_mount.iter().map(|w| w[0])),
            most(&mut fx.top_mount.iter().map(|w| w[1])),
            most(&mut fx.steering_rod.iter().copied()),
            most(&mut fx.control_arm.iter().copied()),
            most(&mut fx.hub.iter().copied())
        );
    }
    PhysicalDrove { steps: done, end, reached, samples, trace, damage: car.damage().map(|d| d.carried()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falling_requires_continuous_loss_of_support_at_either_step_rate() {
        for dt in [STEP, 1. / 720.] {
            let mut steps = 0;
            let n = (FALL_TIME / dt).round() as u32;
            for _ in 1..n {
                assert!(!falling(&mut steps, dt, false, -4.));
            }
            assert!(!falling(&mut steps, dt, true, -4.));
            assert!(!falling(&mut steps, dt, false, -4.));
            for _ in 0..n {
                assert!(!falling(&mut steps, dt, false, 1.));
            }
            assert!(falling(&mut steps, dt, false, -4.));
        }
    }
}
