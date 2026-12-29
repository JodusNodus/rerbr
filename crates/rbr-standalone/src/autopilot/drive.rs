//! The autopilot's runs: `--autopilot`'s drive to a playback, and `--live --pilot`'s payloads.

use std::io::Write;
use std::path::Path;

use rbr_gameplay::control::QuantizedControl;
use rbr_recording::{read_u32, CONTROL_BYTES, HEADER_BYTES};

use super::*;
use crate::live::Live;
use crate::physics::payload;
use crate::stage::StageData;

/// 1.02 steps between the live pilot's progress lines (10 s).
const PILOT_REPORT: u32 = 1430;

/// `--live --pilot`: what drives a live run instead of the viewer's payloads (ours, for unattended live runs: the
/// viewer paces and draws them as it does a player's).
pub enum Pilot<'a> {
    /// Each step's control from a recording, by the step it feeds; the countdown's frames, which step nothing, take
    /// the first one, as `live::tests::a_paced_live_boot_with_the_recorded_controls_is_the_recording` feeds them.
    Recording(std::collections::HashMap<u32, [u8; CONTROL_BYTES]>),
    /// The controller, once a frame from the last answer: on the handbrake, revving in neutral, until the start
    /// countdown is out (a jump start would add its penalty), then along the driveline.
    Autopilot { driver: Box<Driver<'a>>, report: u32 },
}

impl<'a> Pilot<'a> {
    /// `autopilot` for `live`'s car, or the recording at `path`.
    pub fn new(what: &str, stage: &'a StageData, live: &Live) -> Result<Self, String> {
        if what == "autopilot" {
            let (line, values) = stage.line();
            let driver = Driver::new(line, values.to_vec(), TOP_SPEED, None)
                .with_step(live.step_clock().step)
                .with_limit(live.physical().map_or_else(|| rev_limit(live), |p| p.rev_limit_rpm()))
                .with_obstacles(&stage.obstacles);
            let driver = match live.physical() {
                Some(p) => driver.with_physical_car().with_gears(p.top_gear()),
                None => driver,
            };
            let driver = driver.with_hairpins();
            let driver = match stage.period() {
                Some(period) => driver.with_period(period),
                None => driver,
            };
            return Ok(Pilot::Autopilot { driver: Box::new(with_lesson(driver, live, stage)), report: 0 });
        }
        let bytes = std::fs::read(what).map_err(|e| format!("--pilot {what}: {e}"))?;
        let frames = rbr_recording::read_all(&bytes).map_err(|e| format!("--pilot {what}: {e}"))?;
        Ok(Pilot::Recording(frames.into_iter().map(|f| (f.pre, f.control)).collect()))
    }

    /// The payload for `live`'s next frame, after `last` (its last answer); `None` keeps the viewer's.
    pub fn payload(&mut self, live: &Live, last: Option<&[u8]>) -> Option<[u8; CONTROL_BYTES]> {
        match self {
            Pilot::Recording(controls) => controls.get(&live.next_step()).copied(),
            Pilot::Autopilot { driver, report } => {
                let q = if live.game().race_clock().start_pending(live.game().assist_settings()) {
                    QuantizedControl { handbrake: 255, throttle: 255, ..QuantizedControl::default() }
                } else if driver.gave_up.is_some() {
                    QuantizedControl { brake: 255, ..QuantizedControl::default() }
                } else {
                    // A lesson ends by the school, not the card (lesson 10's map has no finish, its card a finish time).
                    // Our physical car's finish is the game's card: its boot has no image time keeper to follow it.
                    let finished = live.school().is_none()
                        && match live.physical() {
                            Some(_) => live.game().time_card().finish_time.is_some(),
                            None => rbr_physics::step::read::time_keeper(live.runner()).card.finish_time.is_some(),
                        };
                    let (step, sense) = (live.next_step(), {
                        last?;
                        match live.physical() {
                            Some(car) => physical::sense(car),
                            None => NgpSense::new(live).sense(),
                        }
                    });
                    if step >= *report {
                        *report = step + driver.steps(PILOT_REPORT);
                        eprintln!(
                            "pilot: step {step}: at {:.1} of {:.1} m, {:.1} m/s, gear {}, engine {:.0} rad/s",
                            distance(&driver.values, sense.parameter),
                            driver.values.last().unwrap_or(&0.0),
                            sense.pose.speed(),
                            sense.gear,
                            sense.engine
                        );
                    }
                    driver.control(step, &sense, finished)
                };
                Some(payload(&q.car_control(), 0))
            }
        }
    }
}

/// How an autopilot run ended.
pub struct Drove {
    pub start: u32,
    pub steps: u32,
    pub finish: Option<u32>,
    /// The first step after the start countdown (the go), if the drive reached it.
    pub go_step: Option<u32>,
    /// One sample per driven step (the closeness tests' stage runs).
    pub samples: Vec<StageSample>,
    pub end: String,
    /// The stage's end for the rally flow, read after the last step.
    pub out: Option<crate::rally::StageOut>,
}

/// `--aim`'s coast: `steps` frames from `step` on (the one that stopped), each `frame` (the last good step's) with its
/// own step counters and the control `q` without gear pulses. Returns the frames written.
fn coast(
    file: &mut impl Write,
    frame: &[u8],
    q: &QuantizedControl,
    word6: u32,
    step: u32,
    steps: u32,
) -> std::io::Result<u32> {
    let control = payload(&QuantizedControl { flags: 0, ..*q }.car_control(), word6);
    let mut frame = frame.to_vec();
    frame[HEADER_BYTES..HEADER_BYTES + CONTROL_BYTES].copy_from_slice(&control);
    for k in 0..steps {
        frame[4..8].copy_from_slice(&(step + k).to_le_bytes());
        frame[8..12].copy_from_slice(&(step + k + 1).to_le_bytes());
        file.write_all(&frame)?;
    }
    Ok(steps)
}

/// A `--trace-speed FILE` line: the step, its seconds since the run's first step, the speed (m/s), the pedals
/// (0-1), the gear, the engine speed (rad/s), the position (m), the distance from the driveline (m), the
/// steering (-1-1), the engine speed the gear gives with the clutch engaged (rad/s, 0 in neutral), the wheels'
/// rim speeds |ωR| (m/s, FL FR RL RR, `Sense::wheels`), the steering's filtered force-feedback torque (car `+0xaec`,
/// before NGP's curve; read only) and the car's specific force along its forward and left axes (g, [`specific_force`];
/// 0 on the first line).
const TRACE_HEADER: &str = "# step time speed thr brk gear engine x y z off str locked wfl wfr wrl wrr ffb glong glat";

/// The trace's last columns: the seconds since the car first ran wide on `--circle-past` (-1 before and without it),
/// the heading of the car's forward axis in the ground plane (rad, counter-clockwise from +x, unwrapped by the reader)
/// and the body sideslip (rad, the ground velocity's angle from the forward axis, counter-clockwise positive;
/// [`yaw_and_sideslip`]).
const PAST_HEADER: &str = " since yaw beta";

/// `--trace-body`'s columns: the body's roll and pitch (rad, roll positive to the right) and the four struts' travel (m, FL
/// FR RL RR).
const BODY_HEADER: &str = " roll pitch tfl tfr trl trr";

/// [`BODY_HEADER`]'s values for the typed wheel poses `wheels` and the car pose `pose` (contract item 1: the
/// strut travels are the typed reads', not the frame bytes').
fn body_columns(wheels: &[rerbr_car_contract::WheelPose; 4], pose: &rbr_recording::pose::CarPose) -> String {
    let (left, forward) = (pose.rotate([1.0, 0.0, 0.0]), pose.forward());
    let travel = |w: usize| wheels[w].strut_travel;
    format!(
        " {:.5} {:.5} {:.4} {:.4} {:.4} {:.4}",
        libm::asinf(left[2]),
        libm::asinf(forward[2]),
        travel(0),
        travel(1),
        travel(2),
        travel(3)
    )
}

/// The heading of the car's forward axis in the ground plane and the angle from it to the ground velocity (rad,
/// counter-clockwise positive, z up; 0 under 0.5 m/s).
pub(crate) fn yaw_and_sideslip(pose: &rbr_recording::pose::CarPose) -> (f32, f32) {
    let f = pose.forward();
    let yaw = libm::atan2f(f[1], f[0]);
    let [vx, vy, _] = pose.velocity;
    if libm::hypotf(vx, vy) < 0.5 {
        return (yaw, 0.0);
    }
    let beta = libm::atan2f(f[0] * vy - f[1] * vx, f[0] * vx + f[1] * vy);
    (yaw, beta)
}

/// What an accelerometer at the car's centre reads, g, along the body's forward (`-Y`) and `+X` axes (left in a
/// right-handed frame; the lateral sign is not proven, `rbr_recording::pose`): the velocity's change over `dt` less
/// gravity (z-up, the physics' 9.81 m/s²), so a level brake reads negative `glong`.
pub(crate) fn specific_force(pose: &rbr_recording::pose::CarPose, before: [f32; 3], dt: f32) -> (f32, f32) {
    const GRAVITY: f32 = 9.81;
    let a =
        std::array::from_fn::<f32, 3, _>(|i| (pose.velocity[i] - before[i]) / dt + if i == 2 { GRAVITY } else { 0.0 });
    let along = |axis: [f32; 3]| (a[0] * axis[0] + a[1] * axis[1] + a[2] * axis[2]) / GRAVITY;
    (along(pose.forward()), along(pose.rotate([1.0, 0.0, 0.0])))
}

/// Drives `live` from its next step for at most `steps` steps, at most `top` m/s ([`TOP_SPEED`] if `None`), and writes
/// the playback to `out`: `head`, then the live steps. The first step takes `control`; the controller's payloads keep
/// its word 6.
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut live: Live,
    head: &[u8],
    mut control: [u8; CONTROL_BYTES],
    stage: &StageData,
    steps: u32,
    top: Option<f32>,
    aim: Option<Aim>,
    measure: &Measure,
    out: &Path,
) -> Result<Drove, String> {
    let start = live.next_step();
    let mut file = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?);
    let failed = |e: std::io::Error| format!("{}: {e}", out.display());
    file.write_all(head).map_err(failed)?;

    eprintln!(
        "autopilot: {} m of driveline; start {:?}, finish {:?}, end {:?}",
        stage.track.last().map_or(0.0, |r| r.value),
        stage.markers.start(),
        stage.markers.finish(),
        stage.markers.end()
    );
    let limit = rev_limit(&live);
    eprintln!("autopilot: rev limit {limit} rpm");
    let top = top.unwrap_or(if measure.race.is_some() { race::TOP } else { TOP_SPEED });
    let (line, line_values) = stage.line();
    let mut driver = Driver::new(line, line_values.to_vec(), top, aim)
        .with_step(live.step_clock().step)
        .with_limit(limit)
        .with_obstacles(&stage.obstacles)
        .with_flat_out(measure.flat_out);
    if let Some(period) = stage.period() {
        driver = driver.with_period(period);
    }
    if measure.flat_out && driver.is_ngp() {
        if let Some(curve) = Driver::start_curve(&live) {
            driver = driver.with_start_curve(curve);
        }
    }
    if let Some(k) = measure.drive_slip {
        driver = driver.with_drive_slip(k);
    }
    if measure.clutch {
        driver = driver.with_clutch();
    }
    if let Some(circle) = measure.circle {
        driver = driver.with_circle(circle);
    }
    if let Some(ramp) = measure.circle_ramp {
        driver = driver.with_circle_ramp(ramp);
    }
    if let Some(throttle) = measure.circle_past {
        driver = driver.with_circle_past(throttle);
    }
    if let Some(man) = measure.manoeuvre {
        driver = driver.with_manoeuvre(man);
    }
    if let Some(plan) = measure.plan {
        eprintln!("autopilot: the plan's lateral {} m/s², braking {} m/s² (--plan)", plan.lateral, plan.braking);
        driver = driver.with_plan(plan);
    }
    if !measure.zones.is_empty() {
        eprintln!("autopilot: {} speed zones (--speed-zone)", measure.zones.len());
        driver = driver.with_zones(measure.zones.clone());
    }
    if let Some(v) = measure.brake_from {
        driver = driver.with_brake_from(v);
    }
    if let Some(r) = &measure.race {
        let line = race::Line::build(line, line_values, &r.ground, driver.props(), r.limits, top, &measure.zones);
        eprintln!("autopilot: {} (--race)", line.summary(r.limits));
        driver = driver.with_race(line);
    }
    if measure.plain() {
        driver = driver.with_hairpins();
    }
    driver = driver.with_declutch(measure.brake_declutch).with_brake_throttle(measure.brake_throttle.unwrap_or(0.0));
    if let Some(k) = measure.brake_slip {
        driver = driver.with_brake(Brake::slip(k));
    } else if let Some(k) = measure.brake_abs {
        driver = driver.with_brake(Brake::abs(k));
    } else if let Some(p) = measure.brake_pedal {
        driver = driver.with_brake(Brake::Pedal(p));
    }
    // The brake test's end: the steps on the brake after the stop (`--brake-hold`), and those taken so far.
    let hold = measure.brake_hold.map_or(0, |s| (s / live.step_clock().step).round() as u32);
    let mut held = 0;
    // The per-wheel ABS's scales (`Brake::Abs`) stay on this thread's steps only for this drive, however it ends.
    struct ClearBrakeScale;
    impl Drop for ClearBrakeScale {
        fn drop(&mut self) {
            rbr_physics::engine_driveline::layout::car::set_brake_scale(None);
        }
    }
    let _clear = ClearBrakeScale;
    let mut driver = with_lesson(driver, &live, stage);
    eprintln!("autopilot: {} heavy props by the driveline", driver.props.len());
    let mut trace = match &measure.trace_speed {
        Some(path) => {
            let mut file =
                std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?);
            let wheels = if measure.trace_wheels { crate::replay_trace::front_wheels_header() } else { String::new() }
                + if measure.trace_hubs { crate::replay_trace::hubs_header() } else { "" };
            let body = if measure.trace_body { BODY_HEADER } else { "" };
            writeln!(file, "{TRACE_HEADER}{PAST_HEADER}{body}{wheels}")
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Some((file, path.display().to_string(), live.step_clock().step, None))
        }
        None => None,
    };
    let mut probe = match &measure.tyre_probe {
        Some(path) => Some(crate::tyre_probe::TyreProbe::create(path, measure.tyre_probe_every)?),
        None => None,
    };
    let mut steer_log = match &measure.steer_breakdown {
        Some(path) => {
            live.keep_steer_torques();
            Some(crate::headless::steer::SteerLog::create(path, live.step_clock().step)?)
        }
        None => None,
    };
    let mut hit: Option<u32> = None;
    let mut last: Option<(Vec<u8>, QuantizedControl)> = None;
    let word6 = read_u32(&control, 24).expect("payload word 6");
    let mut drove = Drove {
        start,
        steps: 0,
        finish: None,
        go_step: None,
        samples: Vec::new(),
        end: format!("the step limit ({steps})"),
        out: None,
    };
    let mut off_road = 0;
    for k in 0..steps {
        let step = start + k;
        let pre = live.next_step();
        live.answer(&control)?;
        if live.stopped() {
            drove.end = format!("the step stopped at step {step} (stderr)");
            if let (Some(aim), Some((frame, q))) = (aim, &last) {
                drove.steps += coast(&mut file, frame, q, word6, step, aim.coast).map_err(failed)?;
                drove.end += &format!(", then {} steps of its last control", aim.coast);
            }
            break;
        }
        let frame = live.recording_frame(pre, &control);
        file.write_all(&frame).map_err(failed)?;
        drove.steps += 1;
        if let Some(log) = &mut steer_log {
            log.frame(live.runner(), step, &live.take_steer_torques(), &[])?;
        }
        if let Some(probe) = &mut probe {
            probe.step(live.runner(), step, false)?;
        }
        if measure.tyre_image_step == Some(step) {
            let path = measure.tyre_image.as_ref().expect("--tyre-image-step needs --tyre-image");
            crate::tyre_probe::write_image(live.runner(), step, path)?;
            eprintln!("autopilot: step {step}: tyre image written to {}", path.display());
        }
        // A lesson ends by the school or at the race's end, not the card (lesson 10's map has no finish, its card a
        // finish time). A circle run never finishes (it laps the school compound to the step limit).
        let school = live.school().is_some() || live.laps().is_some();
        for event in live.take_lap_events() {
            eprintln!("autopilot: step {step}: {event:?}");
        }
        let finished = !school
            && measure.circle.is_none()
            && measure.manoeuvre.is_none()
            && rbr_physics::step::read::time_keeper(live.runner()).card.finish_time.is_some();
        if finished && drove.finish.is_none() {
            drove.finish = Some(step);
        }
        if live.has_saves() || school {
            if live.game().stage().state() == rbr_gameplay::stage::State::Ended {
                drove.end = "the race's end".to_owned();
                break;
            }
        } else if drove.finish.is_some_and(|f| step >= f + driver.steps(AFTER_FINISH)) {
            drove.end = format!("{AFTER_FINISH} steps after the finish");
            break;
        }
        let sense = NgpSense::new(&live).sense();
        let at_dist = distance(&driver.values, sense.parameter);
        {
            let off_pt = sub(sense.pose.position, point(driver.track, sense.parameter));
            drove.samples.push(StageSample {
                step,
                t: (step - start) as f32 * live.step_clock().step,
                dist: at_dist,
                speed: sense.pose.speed(),
                off: libm::hypotf(off_pt[0], off_pt[1]),
            });
        }
        if let Some((trace, path, dt, before)) = &mut trace {
            let time = f64::from(step - start) * f64::from(*dt);
            let thr = f32::from_le_bytes([control[0], control[1], control[2], control[3]]);
            let brk = f32::from_le_bytes([control[4], control[5], control[6], control[7]]);
            let steer = f32::from_le_bytes([control[16], control[17], control[18], control[19]]);
            let at = sense.pose.position;
            // The distance from the driveline, as the controller's tracking guard reads it (`control`).
            let line = point(driver.track, sense.parameter);
            let off = libm::hypotf(at[0] - line[0], at[1] - line[1]);
            let runner = live.runner();
            let (glong, glat) = before.map_or((0.0, 0.0), |v| specific_force(&sense.pose, v, *dt));
            *before = Some(sense.pose.velocity);
            write!(
                trace,
                "{step} {time:.4} {:.3} {thr:.3} {brk:.3} {} {:.0} {:.2} {:.2} {:.2} {off:.2} {steer:.3} {:.0} {:.3} {:.3} \
                 {:.3} {:.3} {:.3} {glong:.4} {glat:.4}",
                sense.pose.speed(),
                sense.gear,
                sense.engine,
                at[0],
                at[1],
                at[2],
                sense.geared,
                sense.wheels[0],
                sense.wheels[1],
                sense.wheels[2],
                sense.wheels[3],
                rbr_physics::step::read::ffb_torque_value(runner),
            )
            .map_err(|e| format!("{path}: {e}"))?;
            let (yaw, beta) = yaw_and_sideslip(&sense.pose);
            let wheels = if measure.trace_wheels { crate::replay_trace::front_wheels(runner) } else { String::new() }
                + &if measure.trace_hubs { crate::replay_trace::hubs(runner) } else { String::new() };
            let body = if measure.trace_body {
                body_columns(&rbr_physics::step::read::wheel_poses(runner), &sense.pose)
            } else {
                String::new()
            };
            writeln!(trace, " {:.4} {yaw:.5} {beta:.5}{body}{wheels}", driver.past_since().unwrap_or(-1.0))
                .map_err(|e| format!("{path}: {e}"))?;
        }
        let speed = sense.pose.speed();
        if driver.braking && (held > 0 || speed < 0.3) {
            if held == hold {
                drove.end = "the brake test is done".to_owned();
                break;
            }
            held += 1;
        }
        let off = sub(sense.pose.position, point(driver.track, sense.parameter));
        let height = off[2];
        let off = libm::hypotf(off[0], off[1]);
        off_road = if off > OFF_ROAD { off_road + 1 } else { 0 };
        if driver.pad_done() {
            drove.end = "the manoeuvre is done".to_owned();
            break;
        }
        if let Some(why) = &driver.gave_up {
            drove.end = why.clone();
            break;
        }
        if off_road == driver.steps(OFF_ROAD_STEPS)
            && aim.is_none()
            && measure.circle.is_none()
            && measure.manoeuvre.is_none()
        {
            drove.end = format!(
                "off the road at step {step} (over {OFF_ROAD} m from the driveline for {OFF_ROAD_STEPS} steps)"
            );
            break;
        }
        if let Some(aim) = aim {
            let to = sub([aim.at[0], aim.at[1], sense.pose.position[2]], sense.pose.position);
            if hit.is_none() && libm::hypotf(to[0], to[1]) < AIM_HIT {
                eprintln!("autopilot: step {step}: within {AIM_HIT} m of the aim point");
                hit = Some(step);
            }
            if hit.is_some_and(|h| step >= h + driver.steps(AIM_AFTER)) {
                drove.end = format!("{AIM_AFTER} steps after reaching the aim point");
                break;
            }
        }
        if measure.stop_distance.is_some_and(|limit| at_dist >= limit) {
            drove.end = format!("the stop distance ({} m) at step {step}", measure.stop_distance.unwrap());
            break;
        }
        // The drive waits on the handbrake until the start countdown is out (none in the rally school), as a jump start
        // would add its penalty (and its playback would take it again under `--live --pilot` or in the game), with the
        // engine revved in neutral (NGP's clutch help stalls a car put into first at idle, `notes/ngp.md`).
        let pending = live.game().race_clock().start_pending(live.game().assist_settings());
        if !pending && drove.go_step.is_none() {
            drove.go_step = Some(step);
        }
        let q = if pending {
            driver.countdown(step + 1, &sense).unwrap_or(QuantizedControl {
                handbrake: 255,
                throttle: 255,
                ..QuantizedControl::default()
            })
        } else {
            driver.control(step + 1, &sense, finished)
        };
        rbr_physics::engine_driveline::layout::car::set_brake_scale(driver.brake_scale());
        last = Some((frame, q));
        if k % 500 == 0 {
            eprintln!(
                "autopilot: step {step}: at {:.1} of {:.1} m, {off:.1} m off the driveline, {speed:.1} m/s (target {:.1}), gear {}, engine {:.0} rad/s, steering {}, {height:.1} m above the driveline, at {:.0},{:.0},{:.1}",
                distance(&driver.values, sense.parameter),
                driver.values.last().unwrap(),
                driver.target_speed(distance(&driver.values, sense.parameter)),
                sense.gear,
                sense.engine,
                q.steering,
                sense.pose.position[0],
                sense.pose.position[1],
                sense.pose.position[2]
            );
        }
        control = payload(&q.car_control(), word6);
        if let Some(steering) = driver.pad_steering() {
            control[16..20].copy_from_slice(&steering.to_le_bytes());
        }
    }
    if let Some(probe) = &mut probe {
        let step = start + drove.steps.saturating_sub(1);
        probe.step(live.runner(), step, true)?;
    }
    // The transient lab's memory image: at the chosen step, else the final one (read-only, research tooling).
    if let Some(path) = &measure.tyre_image {
        if measure.tyre_image_step.is_none() {
            let step = start + drove.steps.saturating_sub(1);
            crate::tyre_probe::write_image(live.runner(), step, path)?;
            eprintln!("autopilot: step {step}: tyre image written to {}", path.display());
        }
    }
    // NGP's tyres at the end of the run (the skin's mean and the tread's temperature, the mean wear): a cross-check for the
    // physical car's, never a source.
    for (name, wheel) in ["front left", "front right", "rear left", "rear right"].iter().zip(live.car().wheels) {
        let t = wheel.tyre;
        if t.tread > 0.0 {
            let skin = t.sectors.iter().map(|sector| sector.temperature).sum::<f32>() / t.sectors.len() as f32;
            eprintln!(
                "autopilot: NGP's {name} tyre: tread {:.1} C, skin {:.1} C, grip {:.3}, worn {:.2} % of the tread",
                t.tread - 273.15,
                skin - 273.15,
                t.grip,
                100.0 * t.wear()
            );
        }
    }
    if measure.race.is_some() {
        let [lock, track] = driver.guarded;
        eprintln!(
            "autopilot: race guards held the speed under the plan for {lock} steps (full lock), {track} (tracking)"
        );
    }
    file.flush().map_err(failed)?;
    if let Some(log) = steer_log {
        log.finish()?;
    }
    drove.out = Some(live.stage_out(live.game().end_now(), live.game().race_clock().jumped));
    Ok(drove)
}

/// `driver` for `live`'s rally school lesson: it holds the bank's judged speed bands (the checks with both speed
/// bounds, which trip the verdict outside them; lesson 1 cruises at 108 km/h through its 90 km/h band), and, if the
/// lesson has a stop box (its bank's first mode-4 sub, `SchoolIncident`'s standing test), it stops in the box,
/// keeping off the brakes where a no-brake sub (mode 6 on the brake word, flag 4: braking fails) watches, or runs
/// down the driveline to a box behind the start. Both the headless drive and the viewer's `--pilot autopilot` take
/// it.
fn with_lesson<'a>(driver: Driver<'a>, live: &Live, stage: &StageData) -> Driver<'a> {
    // The wet track-22_O hairpin at 3796 m holds 7.2 m/s dry and slides wide at 8.6 m/s wet.
    let grip = match live.wetness() {
        0 => 1.0,
        1 => 0.8,
        _ => 0.6,
    };
    let driver = driver.with_grip(grip);
    let Some(bank) = live.school().map(|s| s.bank()) else { return driver };
    let driver = driver.in_lesson();
    let bands: Vec<SpeedBand> = bank
        .checks
        .iter()
        .filter(|c| c.hi != 0.0 && c.lo != 0.0)
        .map(|c| SpeedBand { from: c.pos, to: c.pos + c.span, hi: (c.hi - 2.0) * 1000.0 / 3600.0 })
        .collect();
    if !bands.is_empty() {
        eprintln!("autopilot: the lesson's judged speed bands: {bands:.1?}");
    }
    let driver = driver.with_bands(bands);
    let Some(stop) = bank.subs.iter().find(|sub| sub.tag == 4) else { return driver };
    let brake_from = bank
        .subs
        .iter()
        .filter(|sub| sub.tag == 6 && sub.flags & 4 != 0)
        .map(|sub| sub.center + sub.hi)
        .fold(0.0, f32::max);
    let behind = stage.markers.start().is_some_and(|start| stop.center < start);
    eprintln!(
        "autopilot: the lesson's stop box at {} m{}, no brakes before {brake_from} m",
        stop.center,
        if behind { " (behind the start)" } else { "" }
    );
    if behind {
        driver.with_stop_behind(stop.center)
    } else {
        driver.with_stop(brake_from, stop.center)
    }
}
