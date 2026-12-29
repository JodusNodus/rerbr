//! Our own figures for what NGP asks of a car and the core does not state (pads and calipers, dampers' and diffs'
//! ranges, gearbox times, the engine's cooling), and the core's values the slot table has no key for (diffs, bump
//! stops). They are written over the reference pack's before the fill computes anything ([`crate::fill`]), so no value
//! of that car gets into this one's: the values of a filled car are the same whichever pack it was filled from
//! ([`crate::own`] checks it).

use crate::fill::{Edit, PackEdit, SURFACES, WHEELS};
use rbr_car_spec::car::{Car, GearboxKind};
use rbr_car_spec::parts::{Diff, DiffKind};
use rbr_car_spec::Layout;

/// The brakes' piston area per wheel, m², front and rear: the pressures are solved with it, so it only sets their size
/// (60 to 90 bar at full pedal on our cars).
const PISTON_AREA: [f64; 2] = [0.0045, 0.0030];
/// A rally pad's friction at working temperature, where the core states none, and its shares cold (0 °C) and
/// overheated (900 °C): the physical car's curve (`rerbr_car_physics::brakes::pad_mu_scale`) on NGP's three knots.
const PAD_FRICTION: f64 = 0.45;
const PAD_COLD: f64 = 0.90;
const PAD_HOT: f64 = 0.70;
/// NGP's temperatures are microkelvin; the working and the overheated knot, 500 and 900 °C.
const PAD_KNOTS: [f64; 2] = [773.15e6, 1173.15e6];
/// The handbrake's torque over the rear service brakes' at full pedal: the physical car's
/// (`rerbr_car_physics::defaults::HANDBRAKE_OVER_REAR_SERVICE`).
pub(crate) const HANDBRAKE_OVER_REAR_SERVICE: f64 = 3.0;
/// `InletPipeArea_NGP` per displacement, m²/m³: 10.8 cm² per litre, the installed packs' median, turbo or not.
const INLET_PER_DISPLACEMENT: f64 = 1.08;
/// Engine braking at the limiter as a share of the peak torque and the torque kept in a shift: the physical car's
/// fallbacks (`rerbr_car_physics::defaults`).
const BRAKE_COEFFICIENT: f64 = 0.25;
const TORQUE_CUT: f64 = 0.5;
/// The strut travels of the bump and droop stops where the core states none.
const STOPS: [f64; 2] = [0.14, 0.32];
/// The physical car's viscous coupling (`rerbr_car_physics::defaults`): rated at 100 rpm, rising with the root of the
/// speed difference, as NGP's does.
const VISCOUS_RATED_SPEED: f64 = 100.0 * std::f64::consts::TAU / 60.0;

/// The gearbox's `[disengage, engage, latency]` times, s: the physical car's phases by its kind
/// (`rerbr_car_physics::defaults::shift_phases`).
fn shift_times(car: &Car) -> [f64; 3] {
    let d = &car.driveline;
    let [out, engage, latency] = match d.gearbox_kind {
        Some(GearboxKind::HPattern) => [0.20, 0.15, 0.05],
        Some(GearboxKind::SequentialManual) => [0.04, 0.05, 0.03],
        Some(GearboxKind::SequentialPaddle) => [0.015, 0.025, 0.01],
        None => [0.08, 0.12, 0.05],
    };
    [d.gear_disengage_time.unwrap_or(out), d.gear_engage_time.unwrap_or(engage), d.shift_latency.unwrap_or(latency)]
}

/// A driven diff's nibble in `Features_NGP` (`rbr_physics::engine_driveline::diff`).
fn diff_type(d: &Diff) -> u32 {
    match d.kind {
        Some(DiffKind::Mapped) => 1,
        Some(DiffKind::Open) => 2,
        Some(DiffKind::Locked) => 3,
        Some(DiffKind::TorqueBiasing) => 4,
        Some(DiffKind::Viscous) => 5,
        None if [d.lock_power, d.lock_coast, d.preload_torque].into_iter().flatten().any(|v| v > 0.0) => 4,
        None => 2,
    }
}

/// The car's diffs as NGP names them, `None` where its drive layout has none: centre, front, rear.
fn diffs(car: &Car, layout: Layout) -> [(&'static str, Option<&Diff>); 3] {
    let d = &car.driveline.diffs;
    let awd = layout == Layout::Awd;
    [
        ("Center", awd.then_some(&d.centre)),
        ("Front", (awd || layout == Layout::Fwd).then_some(&d.front)),
        ("Rear", (awd || layout == Layout::Rwd).then_some(&d.rear)),
    ]
}

/// A viscous coupling's NGP lock for its rated torque: NGP's coupling makes `2 x MaxTorque_NGP x lock x sqrt(dw)` at the
/// wheels' speeds, the core rates it at the propeller shaft's.
fn viscous_lock(torque: f64, final_drive: f64, peak_torque: f64) -> f64 {
    (torque * libm::pow(final_drive, 1.5) / VISCOUS_RATED_SPEED.sqrt() / (2.0 * peak_torque)).min(1.0)
}

fn put_all(e: &mut Edit, path: &[&str], values: &[(&str, f64)]) -> Result<(), String> {
    values.iter().try_for_each(|(key, v)| e.put(path, key, *v))
}

/// `<prefix>Min`, `Max` and `Step` of an options block: the car's own range of `field` where its setup has one.
fn range(e: &mut Edit, path: &[&str], prefix: &str, own: Option<(f64, f64, f64)>, or: [f64; 3]) -> Result<(), String> {
    let (min, max, step) = own.unwrap_or((or[0], or[1], or[2]));
    put_all(
        e,
        path,
        &[(&format!("{prefix}Min"), min), (&format!("{prefix}Max"), max), (&format!("{prefix}Step"), step)],
    )
}

/// Writes the figures into the pack.
pub(crate) fn write(car: &Car, peak_torque: f64, pack: &mut PackEdit) -> Result<(), String> {
    let layout = car.driveline.layout.ok_or("no drive layout in the core")?;
    let driven = diffs(car, layout);
    pack.edit("common.lsp", |e| common(e, car))?;
    for s in SURFACES {
        pack.edit(&format!("{s}.lsp"), surface)?;
        pack.edit(&format!("r_{s}.lsp"), |e| options(e, car, layout, &driven))?;
        pack.edit(&format!("setups/d_{s}.lsp"), |e| setup(e, car, peak_torque, &driven))?;
    }
    Ok(())
}

fn common(e: &mut Edit, car: &Car) -> Result<(), String> {
    let drive = ["CAR_ROOT", "Drive"];
    for (wheel, area) in ["LF", "RF", "LR", "RR"].into_iter().zip([0, 0, 1, 1].map(|a| PISTON_AREA[a])) {
        e.put(&drive, &format!("BrakePistonArea_{wheel}_NGP"), area)?;
        e.put(&drive, &format!("BrakeConvFtr_{wheel}_NGP"), 30.0)?;
    }
    let pad = car.brakes.pad_friction.unwrap_or(PAD_FRICTION);
    let [out, engage, latency] = shift_times(car);
    put_all(
        e,
        &drive,
        &[
            ("LowBrakeTempCOF_NGP", pad * PAD_COLD),
            ("MidBrakeTempCOF_NGP", pad),
            ("HighBrakeTempCOF_NGP", pad * PAD_HOT),
            ("BrakeTempThresholdMid_NGP", PAD_KNOTS[0]),
            ("BrakeTempThresholdHigh_NGP", PAD_KNOTS[1]),
            ("GearActuatorDisengageTime_NGP", out),
            ("GearActuatorEngageTime_NGP", engage),
            ("ShiftLatency_NGP", latency),
            ("GearBoxInertiaIn", car.driveline.gearbox_inertia.map_or(0.02, |g| g[0])),
        ],
    )?;
    let displacement = car.engine.displacement.unwrap_or(0.002);
    put_all(
        e,
        &["CAR_ROOT", "Engine"],
        &[
            ("InletPipeArea_NGP", INLET_PER_DISPLACEMENT * displacement),
            // The engine's thermal mass, 20 kg a litre as in every installed pack.
            ("EngineMass_NGP", 20e3 * displacement),
            ("TorqueCut_NGP", TORQUE_CUT),
            ("OilCapacity_NGP", 5.0),
            ("RadiatorArea_NGP", 2.0),
            ("RadiatorCoolantMassUpperBound_NGP", 6.0),
            ("RadiatorCoolantHeatStateMassUpperBound_NGP", 6.0),
            ("EngineCoolantDuctArea_NGP", 0.75),
            ("EngineCoolantHeatStateMassUpperBound_NGP", 2.0),
        ],
    )?;
    put_all(e, &["CAR_ROOT", "ControlUnit"], &[("CenterDiffHandbrakeRelease", 1.0)])?;
    put_all(
        e,
        &["CAR_ROOT"],
        &[
            ("ForceFeedbackSensitivity_NGP", car.steering.force_sensitivity()),
            ("FrontDownforce_NGP", 0.0),
            ("RearDownforce_NGP", 0.0),
        ],
    )
}

fn surface(e: &mut Edit) -> Result<(), String> {
    for (wheel, ..) in WHEELS {
        put_all(e, &[wheel], &[("BumpStopRebound_NGP", 1.0)])?;
        // The wheel centre is the hub's own point.
        put_all(e, &[wheel, "Tyre"], &[("HubOffset_NGP", 0.0), ("Performance_NGP", 1.0), ("TreadDepth_NGP", 0.010)])?;
        put_all(
            e,
            &[wheel, "SpringDamper"],
            &[("InnerBumpRubberPos", STOPS[0]), ("OuterBumpRubberPos", STOPS[1]), ("DampingBumpRubber", 0.0)],
        )?;
    }
    Ok(())
}

fn options(e: &mut Edit, car: &Car, layout: Layout, driven: &[(&str, Option<&Diff>); 3]) -> Result<(), String> {
    let drive = ["DriveOptions"];
    for (name, diff) in driven {
        let on = f64::from(diff.is_some());
        range(e, &drive, &format!("{name}DiffTorque"), None, [0.0, 500.0 * on, 5.0 * on])?;
        put_all(
            e,
            &drive,
            &[(&format!("{name}DiffMapLockPctMin_NGP"), 0.0), (&format!("{name}DiffMapLockPctMax_NGP"), 100.0 * on)],
        )?;
    }
    // Bit 16: a fast rebound stage of its own (`HighSpeedDampingRebound`).
    let fast_rebound = u32::from(car.corners.iter().any(|c| c.fast_rebound_damping.is_some()));
    let kinds = driven.iter().enumerate().map(|(i, (_, d))| d.map_or(0, diff_type) << (4 * (i + 1))).sum::<u32>();
    let train = match layout {
        Layout::Fwd => 4,
        Layout::Rwd => 5,
        Layout::Awd => 7,
    };
    put_all(
        e,
        &drive,
        &[
            ("Features_NGP", f64::from(train | kinds | fast_rebound << 16)),
            ("FrontBrakeVelSlope_NGP", 0.0),
            ("RearBrakeVelSlope_NGP", 0.0),
            ("FrontBrakePressureMax", 15e6),
            ("RearBrakePressureMax", 15e6),
        ],
    )?;
    if layout == Layout::Awd {
        let rear = car.driveline.rear_torque_split.unwrap_or(0.5).clamp(0.0, 1.0);
        e.put(&drive, "TorqueSplit_NGP", (rear * 100.0).round())?;
    }
    if let Some(efficiency) = car.driveline.efficiency {
        e.put(&drive, "DriveTrainLoss_NGP", ((1.0 - efficiency) * 100.0).round())?;
    }
    // No setup stops: the stops of the wheels' own definitions (`BumpRubberStiffness`) stand.
    for key in ["BumpStopStiffness", "BumpStopDamping"] {
        for end in ["Min", "Max", "Step"] {
            e.put(&drive, &format!("{key}{end}_NGP"), 0.0)?;
        }
    }
    let control = ["ControlOptions"];
    range(e, &control, "DiffMapLockRange", None, [0.0, 1.0, 0.01])?;
    range(e, &control, "CenterDiffHandbrakeReleaseRange", None, [0.0, 1.0, 0.05])?;
    e.put(&["EngineOptions"], "BrakeCoefficient_NGP", BRAKE_COEFFICIENT * 100.0)?;
    let own = |field: &str| car.setup.get(field).and_then(|p| Some((p.min?, p.max?, p.step?)));
    for axle in ["Front", "Rear"] {
        let bar = own(&format!("axles.{}.anti_roll_bar", axle.to_lowercase()));
        range(e, &["CarOptions"], &format!("{axle}RollBarStiffness"), bar, [0.0, 60e3, 200.0])?;
    }
    for ((_, _, damper, _), w) in WHEELS.into_iter().zip(["LF", "RF", "LR", "RR"]) {
        let options = damper.replacen("SpringDamper", "SpringDamperOptions", 1);
        let path = [options.as_str()];
        let of = |field: &str| own(&format!("corners.{w}.{field}"));
        range(e, &path, "SpringLength", None, [0.01, 1.0, 0.005])?;
        range(e, &path, "SpringStiffness", of("spring_rate"), [15e3, 150e3, 500.0])?;
        range(e, &path, "HelperSpringLength", None, [0.0; 3])?;
        range(e, &path, "HelperSpringStiffness", None, [0.0; 3])?;
        range(e, &path, "DampBump", of("bump_damping"), [500.0, 15e3, 50.0])?;
        range(e, &path, "DampRebound", of("rebound_damping"), [500.0, 15e3, 50.0])?;
        // One range for the fast stages, bump and rebound.
        range(e, &path, "DampBumpHiSpeed", None, [0.0, 15e3, 50.0])?;
        range(e, &path, "DampSpeedBrake", None, [0.0, 1.0, 0.01])?;
        let tyre = damper.replacen("SpringDamper", "TyreOptions", 1);
        range(e, &[&tyre], "Pressure", of("tyre_pressure"), [120e3, 350e3, 1e3])?;
    }
    Ok(())
}

/// NGP's bias_ratio saturates at 0.99. Only limit newly generated locks, so a native
/// pack still round-trips exactly (including its original values above the cap).
fn setup_lock(diff: &Diff, lock: f64) -> f64 {
    if diff_type(diff) == 4 {
        crate::slots::Conv::Lock.inverse(&[lock])[0].clamp(0.0, 0.99)
    } else {
        lock
    }
}

fn setup(e: &mut Edit, car: &Car, peak_torque: f64, driven: &[(&str, Option<&Diff>); 3]) -> Result<(), String> {
    let (drive, unit) = (["Drive"], ["VehicleControlUnit"]);
    let final_drive = car.driveline.final_drive.unwrap_or(1.0);
    for (name, diff) in driven {
        let d = Diff::default();
        let d = diff.unwrap_or(&d);
        let floor = if d.kind == Some(DiffKind::Mapped) { d.scale_torque } else { d.preload_torque };
        e.put(&drive, &format!("{name}DiffMaxTorque"), floor.unwrap_or(0.0))?;
        let viscous = d.viscous_torque.map(|t| viscous_lock(t, final_drive, peak_torque));
        for (pedal, lock, map) in [("Throttle", d.lock_power, &d.lock_throttle), ("Brake", d.lock_coast, &d.lock_brake)]
        {
            // Only a mapped diff's lock follows the pedal; the others read the first knot.
            let map = map.as_ref().filter(|_| d.kind == Some(DiffKind::Mapped));
            let first = viscous.unwrap_or_else(|| setup_lock(d, lock.unwrap_or(0.0)));
            for k in 0..=10 {
                let v = map.map_or(if k == 0 { first } else { 0.0 }, |m| m.at(f64::from(k) / 10.0));
                e.put(&unit, &format!("{name}Diff{pedal}_{k:02}"), v)?;
            }
        }
    }
    put_all(e, &unit, &[("CenterDiffHandbrakeRelease", 1.0)])?;
    put_all(e, &drive, &[("HandbrakePercentage_NGP", 1.0)])?;
    for (a, axle) in ["Front", "Rear"].into_iter().enumerate() {
        let c = &car.corners[2 * a];
        e.put(&drive, &format!("HighSpeedDampingRebound{axle}_NGP"), c.fast_rebound_damping.unwrap_or(0.0))?;
        e.put(&drive, &format!("HighSpeedBreakRebound{axle}_NGP"), c.fast_rebound_threshold.unwrap_or(0.0))?;
    }
    for (_, _, damper, _) in WHEELS {
        // The core's spring is one spring that goes slack at its free length.
        put_all(
            e,
            &[damper],
            &[
                ("HelperSpringMinLength", 0.0),
                ("HelperSpringLength", 0.0),
                ("HelperSpringStiffness", 0.0),
                ("BumpHighSpeedBreak", 0.0),
                ("DampingBumpHighSpeed", 0.0),
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_biasing_diff_doubles_the_requested_lock_up_to_the_ngp_cap() {
        let mut d = Diff { lock_power: Some(0.35), ..Diff::default() };
        assert_eq!(setup_lock(&d, 0.35), 0.70);
        d.lock_power = Some(0.0);
        d.lock_coast = Some(0.04);
        assert_eq!(setup_lock(&d, 0.04), 0.08);
        d.kind = Some(DiffKind::TorqueBiasing);
        assert_eq!(setup_lock(&d, 0.04), 0.08);
        assert_eq!(setup_lock(&d, 0.55), 0.99);
        for kind in [DiffKind::Open, DiffKind::Locked, DiffKind::Viscous, DiffKind::Mapped] {
            d.kind = Some(kind);
            assert_eq!(setup_lock(&d, 0.35), 0.35);
        }
    }

    #[test]
    fn a_viscous_lock_gives_its_rated_torque_at_the_wheels_speeds() {
        let (torque, final_drive, peak) = (120.0, 3.62, 400.0);
        let lock = viscous_lock(torque, final_drive, peak);
        // 100 rpm between the propeller shafts is that over the final drive between the axles, its torque that times it.
        let ngp = 2.0 * peak * lock * (VISCOUS_RATED_SPEED / final_drive).sqrt();
        assert!((ngp - torque * final_drive).abs() < 1e-9, "{ngp}");
    }

    #[test]
    fn a_diff_without_a_kind_locks_only_if_it_states_a_lock() {
        assert_eq!(diff_type(&Diff::default()), 2);
        assert_eq!(diff_type(&Diff { preload_torque: Some(40.0), ..Diff::default() }), 4);
        assert_eq!(diff_type(&Diff { kind: Some(DiffKind::Viscous), ..Diff::default() }), 5);
    }
}
