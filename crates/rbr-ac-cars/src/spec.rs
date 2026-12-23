//! An AC car as a [`Car`]: ReRBR's own description of what the car physically is (SI units, ReRBR's frame, no
//! physics engine's names), with where each value came from. [`to_core`] is AC's values only; [`derive_groups`]
//! adds what the rules of `rbr_car_spec::derive` give where AC is silent (brake discs, engine displacement and
//! mass); [`from_car_dir`] reads a car folder and also measures the frontal area from the model and the
//! displacement from `ui_car.json`. What only NGP's physics reads is not here: `rbr_ngp_car::fill_ngp` fills it
//! from the installed packs.
//!
//! Frames. AC's car frame is `x` left, `y` up, `z` forward, and an axle's points are relative to the wheel's centre at
//! rest with `x` toward the car's centre (the left wheel's, mirrored for the right). The core's frame is `x` forward,
//! `y` left, `z` up, origin on the ground under the rear axle's centre line: a left-wheel point `p` of an axle at
//! `axle_x` (0 rear, wheelbase front) with tyre radius `r` and track `t` is `[axle_x + p.z, t/2 - p.x, r + p.y]`
//! (`point` below). The centre of gravity and the inertia are the whole car's, from the body's and the hubs AC states.
use crate::car::{AcCar, Axle as AcAxle, Drive, SuspensionKind as AcKind};
use crate::source::{CarData, Prefer};
use rbr_car_spec::car::{Axis, Car, Curve, GearboxKind, Source, TyreAxle};
use rbr_car_spec::derive;
use rbr_car_spec::parts::{AxleGeometry, SuspensionKind};
use rbr_car_spec::{Downforce, Layout, Point};
use std::path::Path;

/// NGP's reference speed for the downforce figures, 150 km/h (`car::aero_downforce`).
const DOWNFORCE_SPEED: f64 = 41.666668;
/// Where the pad's force acts on a disc: `(1 + ring) / 2` of the outer radius (`derive::DISC_RING`).
const EFFECTIVE_RADIUS: f64 = (1.0 + derive::DISC_RING) / 2.0;

fn kind(a: &AcAxle) -> SuspensionKind {
    match (a.kind, a.type_name.as_str()) {
        (AcKind::Strut, _) => SuspensionKind::Strut,
        (AcKind::DoubleWishbone, _) => SuspensionKind::DoubleWishbone,
        (AcKind::Other, "AXLE") => SuspensionKind::LiveAxle,
        (AcKind::Other, _) => SuspensionKind::Other,
    }
}

/// An AC point of a left wheel (relative to its centre) in the core's frame.
fn point(p: [f64; 3], axle_x: f64, track: f64, radius: f64) -> Point {
    [axle_x + p[2], track / 2.0 - p[0], radius + p[1]]
}

fn hardpoints(a: &AcAxle, axle_x: f64, radius: f64) -> Option<rbr_car_spec::Hardpoints> {
    if a.kind == AcKind::Other {
        return None;
    }
    let m = |p: [f64; 3]| point(p, axle_x, a.track, radius);
    Some(rbr_car_spec::Hardpoints {
        lower_pivots: [m(a.arm_bottom_front), m(a.arm_bottom_rear)],
        lower_ball_joint: m(a.arm_bottom_tyre),
        upper: match (a.arm_top_front, a.arm_top_rear, a.arm_top_tyre) {
            (Some(f), Some(r), Some(t)) if a.kind == AcKind::DoubleWishbone => {
                Some(rbr_car_spec::UpperArm { pivots: [m(f), m(r)], ball_joint: m(t) })
            }
            _ => None,
        },
        strut: a
            .strut_car
            .zip(a.strut_tyre)
            .map(|(top, bottom)| rbr_car_spec::Strut { top: m(top), bottom: m(bottom) }),
        track_rod: rbr_car_spec::TrackRod { inner: m(a.steer_car), outer: m(a.steer_tyre) },
    })
}

fn axle_geometry(a: &AcAxle, axle_x: f64, tyre: &crate::car::Tyre) -> AxleGeometry {
    AxleGeometry {
        kind: Some(kind(a)),
        kind_name: Some(a.type_name.clone()),
        track: Some(a.track),
        hardpoints: hardpoints(a, axle_x, tyre.radius),
        ..AxleGeometry::default()
    }
}

/// The full-throttle torque curve: AC's `power.lut` times its boost. A naturally aspirated car's is the table's own knots
/// (the interpolation is exact); a turbo's boost is smooth between them, so it is also sampled every 100 rpm to the
/// limiter (a 0.2 % error of the linear curve against the formula; every 250 rpm gave 1 %).
fn torque_curve(car: &AcCar) -> Vec<[f64; 2]> {
    let mut rpms: Vec<f64> = car.torque.iter().map(|k| k.0).collect();
    if car.turbo.is_some() {
        let top = car.limiter.max(rpms.last().copied().unwrap_or(0.0));
        rpms.extend((0..=(top / 100.0).ceil() as i32).map(|k| f64::from(k) * 100.0));
    }
    rpms.sort_by(f64::total_cmp);
    rpms.dedup();
    rpms.into_iter().map(|rpm| [rpm, car.wot_torque(rpm)]).collect()
}

/// A box `[width, height, length]` of mass `m`'s inertia about its centre: `[roll, pitch, yaw]`, `I = m/12 (a² + b²)`
/// (roll about the length axis: width and height; pitch about the width axis; yaw about the height axis). Checked
/// against the NGP Fiesta R2 and the AC mod of the same car: pitch and yaw within 3 %, roll 34 % under (the box has
/// no low centre of mass).
fn box_inertia(m: f64, [w, h, l]: [f64; 3]) -> [f64; 3] {
    let i = |a: f64, b: f64| m / 12.0 * (a * a + b * b);
    [i(w, h), i(h, l), i(w, l)]
}

/// The whole car's centre of gravity and its inertia about it, as the core states them. AC states its body's, the mass
/// without the hubs: the centre is `CG_LOCATION` of the wheelbase ahead of the rear axle and `BASEY` under the wheel
/// centres (negative: over them), the inertia a box about it. The hubs are masses at the wheel centres.
fn whole_body(car: &AcCar) -> (Point, [f64; 3]) {
    let axles = [(&car.front, car.wheelbase, car.tyre_front.radius), (&car.rear, 0.0, car.tyre_rear.radius)];
    let [front, rear] = axles.map(|(a, _, radius)| radius - a.base_y);
    let body = [car.wheelbase * car.front_weight, 0.0, rear + (front - rear) * car.front_weight];
    let hubs: f64 = axles.iter().map(|(a, ..)| 2.0 * a.hub_mass).sum();
    let body_mass = (car.mass - hubs).max(0.5 * car.mass);
    // Each mass with its place, both wheels of an axle as one (`y` is the half-track of either).
    let parts = [
        (body_mass, body),
        (2.0 * car.front.hub_mass, [car.wheelbase, car.front.track / 2.0, car.tyre_front.radius]),
        (2.0 * car.rear.hub_mass, [0.0, car.rear.track / 2.0, car.tyre_rear.radius]),
    ];
    let mean = |k: usize| parts.iter().map(|(m, p)| m * p[k]).sum::<f64>() / (body_mass + hubs);
    let cg = [mean(0), 0.0, mean(2)];
    let mut inertia = box_inertia(body_mass, car.inertia);
    for (m, p) in parts {
        let [x, y, z] = std::array::from_fn(|k| (p[k] - cg[k]).powi(2));
        for (sum, d2) in inertia.iter_mut().zip([y + z, x + z, x + y]) {
            *sum += m * d2;
        }
    }
    (cg, inertia)
}

/// The centre diff's lock under power and under coast as a 0 to 1 value. AC's clutch pack holds `preload +
/// lock x torque through it`, so the preload counts as a share of the engine's peak torque: Polo and DS3 WRC have
/// lock 0 and a 500 N·m preload, which is a locked diff, not an open one.
fn centre_lock(power_lock: f64, coast_lock: f64, preload: f64, peak_torque: f64) -> (f64, f64) {
    let share = if peak_torque > 0.0 { preload / peak_torque } else { 0.0 };
    ((power_lock + share).clamp(0.0, 1.0), (coast_lock + share).clamp(0.0, 1.0))
}

/// The core of `car`, AC's values only: the groups AC does not give (frontal area, brake discs, engine
/// displacement and mass) are unset ([`derive_groups`], [`from_car_dir`]). The centre of gravity carries only its
/// forward component (see the module doc).
pub fn to_core(car: &AcCar) -> Car {
    let layout = match car.drive {
        Drive::Fwd => Layout::Fwd,
        Drive::Rwd => Layout::Rwd,
        Drive::Awd => Layout::Awd,
    };
    let points = torque_curve(car);
    let peak = points.iter().map(|k| k[1]).fold(0.0, f64::max);
    let mut out = Car::new(&car.name);
    out.source = Some(Source::Ac);
    out.mass = Some(car.mass);
    let (cg, inertia) = whole_body(car);
    (out.cg, out.inertia) = (Some(cg), Some(inertia));
    out.wheelbase = Some(car.wheelbase);
    out.tyre_radius = Some(car.tyre_front.radius);
    let tyre = |t: &crate::car::Tyre| TyreAxle {
        width: Some(t.width),
        radius: Some(t.radius),
        rim_radius: Some(t.rim_radius),
        spin_inertia: t.angular_inertia,
        vertical_stiffness: t.rate,
        ..TyreAxle::default()
    };
    out.tyres = [tyre(&car.tyre_front), tyre(&car.tyre_rear)];
    out.aero.downforce = car.downforce.map(|[front, rear]| Downforce { reference_speed: DOWNFORCE_SPEED, front, rear });
    out.engine.torque = Some(Curve { x: Axis::new("engine speed", "rpm"), y: Axis::new("torque", "N·m"), points });
    out.engine.idle_rpm = Some(car.idle);
    out.engine.rev_limit_rpm = Some(car.limiter);
    out.engine.inertia = Some(car.engine_inertia);
    out.driveline.layout = Some(layout);
    out.driveline.gear_ratios = car.gears.clone();
    out.driveline.reverse_ratio = Some(car.reverse);
    out.driveline.final_drive = Some(car.final_drive);
    // A fraction, clamped: a mod's junk share (0 or 1 on an AWD2 placeholder never reaches here; over 100 % or
    // negative is clamped, as AC's split factor would saturate the axle). The core's is the rear axle's share.
    out.driveline.rear_torque_split =
        (layout == Layout::Awd).then_some(car.awd_front_share.map(|p| 1.0 - (p / 100.0).clamp(0.0, 1.0))).flatten();
    for (label, d) in &car.diffs {
        let (slot, folded) = match label.as_str() {
            "front" => (out.driveline.diffs.get_mut(1), None),
            "rear" => (out.driveline.diffs.get_mut(2), None),
            "centre" => (out.driveline.diffs.get_mut(0), Some(centre_lock(d.power, d.coast, d.preload, peak))),
            _ => match layout {
                Layout::Fwd => (out.driveline.diffs.get_mut(1), None),
                _ => (out.driveline.diffs.get_mut(2), None),
            },
        };
        let (power, coast) = folded.unwrap_or((d.power, d.coast));
        slot.lock_power = Some(power);
        slot.lock_coast = Some(coast);
        // The preload torque itself is not the core's lock: a fill keeps the reference pack's preload floors.
    }
    for (a, axle) in [&car.front, &car.rear].into_iter().enumerate() {
        for w in 2 * a..2 * a + 2 {
            out.corners[w].unsprung_mass = Some(axle.hub_mass);
            out.corners[w].spring_rate = axle.spring_rate;
            out.corners[w].bump_damping = axle.damp_bump;
            out.corners[w].rebound_damping = axle.damp_rebound;
            out.corners[w].fast_bump_damping = axle.fast_bump.map(|f| f.0);
            out.corners[w].fast_bump_threshold = axle.fast_bump.map(|f| f.1);
            out.corners[w].fast_rebound_damping = axle.fast_rebound.map(|f| f.0);
            out.corners[w].fast_rebound_threshold = axle.fast_rebound.map(|f| f.1);
            // AC states its rates at the wheel: the element is the wheel here, explicitly (see Corner).
            out.suspension[w].motion_ratio_at_init = Some(1.0);
            out.corners[w].bump_stop_rate = (axle.bump_stop_rate > 0.0).then_some(axle.bump_stop_rate);
        }
        out.axles[a].anti_roll_bar = axle.arb;
        out.axles[a].static_camber_deg = Some(axle.static_camber_deg);
    }
    out.brakes.total_torque = Some(car.brake_torque);
    out.brakes.front_share = Some(car.brake_front_share);
    out.brakes.handbrake_torque = Some(car.handbrake_torque);
    out.driveline.clutch_capacity = car.clutch_max_torque;
    out.driveline.shift_time_up = car.change_up_time;
    out.driveline.shift_time_down = car.change_down_time;
    out.driveline.gearbox_kind = gearbox_kind(car);
    out.steering.steering_wheel_lock_rad = car.steer_lock_deg.map(f64::to_radians);
    out.steering.ratio = car.steer_ratio.map(f64::abs);
    // AC turns the road wheels by the steering wheel's angle over the ratio: its full lock is the lock over the ratio.
    out.steering.road_wheel_lock_rad =
        out.steering.steering_wheel_lock_rad.zip(out.steering.ratio).and_then(|(l, r)| (r > 0.0).then_some(l / r));
    out.axle_geometry =
        [axle_geometry(&car.front, car.wheelbase, &car.tyre_front), axle_geometry(&car.rear, 0.0, &car.tyre_rear)];
    // The steered axle's steering axis from its hardpoints (the left wheel's contact patch under its centre).
    let front = &mut out.axle_geometry[0];
    if let Some(axis) =
        front.hardpoints.as_ref().and_then(|h| derive::steering_axis(h, [car.wheelbase, car.front.track / 2.0, 0.0]))
    {
        front.caster = Some(axis.caster);
        front.kingpin_inclination = Some(axis.kingpin_inclination);
        front.scrub_radius = Some(axis.scrub_radius);
    }
    mark_ac(&mut out, car);
    out
}

/// The gearbox's kind where `drivetrain.ini` says it plainly: a car that takes an H-shifter has an H-pattern box; one
/// that does not and blips by its electronics is paddle-shifted (Kunos's convention). Anything else is not stated.
fn gearbox_kind(car: &AcCar) -> Option<GearboxKind> {
    if car.supports_shifter {
        Some(GearboxKind::HPattern)
    } else if car.electronic_blip {
        Some(GearboxKind::SequentialPaddle)
    } else {
        None
    }
}

/// Provenance for what AC states ([`Source::Ac`]) and what is computed from AC's values alone
/// ([`Source::Derived`]). A fill adds its own marks for values computed with a reference pack's.
fn mark_ac(car: &mut Car, src: &AcCar) {
    let derived = |rule: &str| Source::Derived(rule.to_owned());
    let mut mark = |field: &str, s: Source| {
        car.provenance.insert(field.to_owned(), s);
    };
    mark("mass", Source::Ac);
    mark("inertia", derived("the body's box from car.ini [BASIC] INERTIA dimensions, and the hubs"));
    mark("cg", derived("the body's from CG_LOCATION and BASEY, and the hubs"));
    mark("tyre_radius", Source::Ac);
    for (a, name) in ["front", "rear"].into_iter().enumerate() {
        for f in ["width", "radius", "rim_radius"] {
            mark(&format!("tyres.{name}.{f}"), Source::Ac);
        }
        if car.tyres[a].spin_inertia.is_some() {
            mark(&format!("tyres.{name}.spin_inertia"), Source::Ac);
        }
        if car.tyres[a].vertical_stiffness.is_some() {
            mark(&format!("tyres.{name}.vertical_stiffness"), Source::Ac);
        }
        mark(&format!("axles.{name}.static_camber_deg"), Source::Ac);
        mark(&format!("axle_geometry.{name}.track"), Source::Ac);
        if car.axle_geometry[a].hardpoints.is_some() {
            mark(&format!("axle_geometry.{name}.hardpoints"), Source::Ac);
        }
        let tyre = if a == 0 { &src.front } else { &src.rear };
        for w in 2 * a..2 * a + 2 {
            let wn = ["LF", "RF", "LR", "RR"][w];
            mark(&format!("corners.{wn}.unsprung_mass"), Source::Ac);
            for (f, v) in [
                ("spring_rate", tyre.spring_rate),
                ("bump_damping", tyre.damp_bump),
                ("rebound_damping", tyre.damp_rebound),
                ("fast_bump_damping", tyre.fast_bump.map(|x| x.0)),
                ("fast_bump_threshold", tyre.fast_bump.map(|x| x.1)),
            ] {
                if v.is_some() {
                    mark(&format!("corners.{wn}.{f}"), Source::Ac);
                }
            }
        }
        if tyre.arb.is_some() {
            mark(&format!("axles.{name}.anti_roll_bar"), Source::Ac);
        }
        if tyre.bump_stop_rate > 0.0 {
            for w in 2 * a..2 * a + 2 {
                mark(&format!("corners.{}.bump_stop_rate", ["LF", "RF", "LR", "RR"][w]), Source::Ac);
            }
        }
        if tyre.fast_rebound.is_some() {
            for w in 2 * a..2 * a + 2 {
                mark(&format!("corners.{}.fast_rebound_damping", ["LF", "RF", "LR", "RR"][w]), Source::Ac);
                mark(&format!("corners.{}.fast_rebound_threshold", ["LF", "RF", "LR", "RR"][w]), Source::Ac);
            }
        }
        for w in 2 * a..2 * a + 2 {
            mark(
                &format!("suspension.{}.motion_ratio_at_init", ["LF", "RF", "LR", "RR"][w]),
                derived("AC rates are wheel rates, stated as an equivalent element at the wheel (ratio 1)"),
            );
        }
    }
    if car.aero.downforce.is_some() {
        mark(
            "aero.downforce",
            derived(
                "each wing's 0.5 rho (150 km/h)^2 CL chord span at its ANGLE, shared between the axles by position",
            ),
        );
    }
    mark("engine.torque", derived("AC torque curve (power.lut with boost)"));
    for f in ["idle_rpm", "rev_limit_rpm", "inertia"] {
        mark(&format!("engine.{f}"), Source::Ac);
    }
    for (label, _) in &src.diffs {
        let (name, centre) = match label.as_str() {
            "front" => ("front", false),
            "rear" => ("rear", false),
            "centre" => ("centre", true),
            _ if src.drive == Drive::Fwd => ("front", false),
            _ => ("rear", false),
        };
        for f in ["lock_power", "lock_coast"] {
            mark(
                &format!("driveline.diffs.{name}.{f}"),
                if centre { derived("AC centre lock with its preload as a share of peak torque") } else { Source::Ac },
            );
        }
    }
    if car.driveline.rear_torque_split.is_some() {
        mark("driveline.rear_torque_split", derived("1 - the AWD front share (FRONT_SHARE)"));
    }
    mark("brakes.total_torque", Source::Ac);
    mark("brakes.front_share", Source::Ac);
    mark("brakes.handbrake_torque", Source::Ac);
    if car.steering.steering_wheel_lock_rad.is_some() {
        mark("steering.steering_wheel_lock_rad", Source::Ac);
    }
    if car.steering.ratio.is_some() {
        mark("steering.ratio", Source::Ac);
    }
    if car.steering.road_wheel_lock_rad.is_some() {
        mark(
            "steering.road_wheel_lock_rad",
            derived("STEER_LOCK / STEER_RATIO (AC's angle over its ratio; taken as the inner wheel's)"),
        );
    }
    for (field, present) in [
        ("driveline.clutch_capacity", car.driveline.clutch_capacity.is_some()),
        ("driveline.shift_time_up", car.driveline.shift_time_up.is_some()),
        ("driveline.shift_time_down", car.driveline.shift_time_down.is_some()),
    ] {
        if present {
            mark(field, Source::Ac);
        }
    }
    if car.driveline.gearbox_kind.is_some() {
        mark(
            "driveline.gearbox_kind",
            derived("[GEARBOX] SUPPORTS_SHIFTER 1: h_pattern; else [AUTOBLIP] ELECTRONIC 1: sequential_paddle"),
        );
    }
    if car.axle_geometry[0].caster.is_some() {
        for f in ["caster", "kingpin_inclination", "scrub_radius"] {
            mark(&format!("axle_geometry.front.{f}"), derived("the steering axis of the front hardpoints at rest"));
        }
    }
}

/// Fills what AC does not give by the rules of `rbr_car_spec::derive`: the brake discs from the rim sizes, the car's
/// mass and the brake's front share, and the engine's displacement (if unset, from peak power) and mass (from the
/// displacement). `turbo` says whether the torque curve includes a turbo's boost.
pub fn derive_groups(car: &mut Car, turbo: bool) {
    let derived = |rule: &str| Source::Derived(rule.to_owned());
    let mut mark = |field: &str, s: Source| {
        car.provenance.insert(field.to_owned(), s);
    };
    if let (Some(rf), Some(rr), Some(share), Some(mass)) =
        (car.tyres[0].rim_radius, car.tyres[1].rim_radius, car.brakes.front_share, car.mass)
    {
        let [f, r] = derive::brake_discs([rf, rr], mass, share);
        car.brakes.disc_radius = [Some(f.outer_radius), Some(r.outer_radius)];
        car.brakes.disc_mass = [Some(f.mass), Some(r.mass)];
        for w in 0..4 {
            let outer = car.brakes.disc_radius[w / 2].unwrap();
            car.brakes.wheels[w].effective_radius = Some(EFFECTIVE_RADIUS * outer);
            mark(
                &format!("brakes.wheels.{}.effective_radius", ["LF", "RF", "LR", "RR"][w]),
                derived("0.81 of the derived disc outer radius (0.75 of the rim radius)"),
            );
        }
        for (a, name) in ["front", "rear"].into_iter().enumerate() {
            mark(&format!("brakes.disc_radius.{name}"), derived("0.75 of the rim radius (derive::brake_discs)"));
            mark(
                &format!("brakes.disc_mass.{name}"),
                derived("heat of a stop from 200 km/h on the axle's share (derive::brake_discs)"),
            );
            let _ = a;
        }
    }
    if car.engine.turbo.is_none() {
        car.engine.turbo = Some(turbo);
        mark("engine.turbo", Source::Ac);
    }
    if car.engine.displacement.is_none() {
        if let (Some(curve), Some(limit)) = (&car.engine.torque, car.engine.rev_limit_rpm) {
            // As the v1 converter derived it: the peak power over the curve's knots and every 100 rpm, at the rpm
            // of the peak over every 100 rpm alone.
            let power = peak_power(curve, limit);
            let rpm = power_peak_rpm(curve, limit);
            car.engine.displacement = Some(derive::displacement_from_power(power, rpm, turbo));
            mark("engine.displacement", derived("from peak power (derive::displacement_from_power)"));
        }
    }
    if let Some(v) = car.engine.displacement {
        car.engine.mass = Some(derive::engine_mass(v));
        mark("engine.mass", derived("70 kg per litre (derive::engine_mass)"));
    }
}

/// Peak power (W) over the curve's knots and every 100 rpm to the limiter.
fn peak_power(curve: &Curve, limit: f64) -> f64 {
    let steps = (limit / 100.0).floor() as i64;
    curve
        .points
        .iter()
        .map(|k| k[0])
        .chain((0..=steps).map(|k| k as f64 * 100.0))
        .filter(|r| *r <= limit)
        .map(|rpm| curve.at(rpm) * rpm * std::f64::consts::TAU / 60.0)
        .fold(0.0, f64::max)
}

/// The rpm of peak power over every 100 rpm to the limiter.
fn power_peak_rpm(curve: &Curve, limit: f64) -> f64 {
    (0..=(limit / 100.0) as i64)
        .map(|k| k as f64 * 100.0)
        .map(|rpm| (curve.at(rpm) * rpm * std::f64::consts::TAU / 60.0, rpm))
        .fold((0.0, 0.0), |b, c| if c.0 > b.0 { c } else { b })
        .1
}

/// The engine displacement (m³) a car's `ui/ui_car.json` states, in its spec lines or its description: a number followed by
/// `cc`, `cm3`, `litre` or `liter`, or a bare `L` with engine words just after it. Between 0.4 and 9 litres, else
/// ignored (a fuel tank, a wheel).
pub fn ui_displacement(json: &str) -> Option<f64> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut texts: Vec<&str> = Vec::new();
    if let Some(specs) = value.get("specs").and_then(|s| s.as_object()) {
        texts.extend(specs.values().filter_map(|v| v.as_str()));
    }
    texts.extend(value.get("description").and_then(|d| d.as_str()));
    texts.iter().find_map(|t| displacement_in(t))
}

fn displacement_in(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b',') {
            i += 1;
        }
        let number: String = text[start..i].chars().filter(|c| *c != ',').collect();
        let rest = text[i..].trim_start_matches([' ', '\u{a0}']);
        let word: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let tail = rest[word.len()..].chars().take(14).collect::<String>().to_lowercase();
        let litres = match (number.trim_end_matches('.').parse::<f64>().ok()?, word.as_str()) {
            (v, "cc" | "cm3") => Some(v / 1000.0),
            (v, "litre" | "liter" | "litres" | "liters") => Some(v),
            (v, "l")
                if ["engine", "v6", "v8", "v10", "v12", "turbo", "flat", "inline", "boxer", "motor"]
                    .iter()
                    .any(|w| tail.contains(w)) =>
            {
                Some(v)
            }
            _ => None,
        };
        if let Some(l) = litres.filter(|l| (0.4..=9.0).contains(l)) {
            return Some(l / 1000.0);
        }
    }
    None
}

/// What reading a car folder as a core found, and what it could not.
pub struct Made {
    pub car: Car,
    pub notes: Vec<String>,
}

/// The core of the car folder `dir` (its `data.acd` or `data/`): AC's values, the derived groups, the frontal area
/// measured from the best-LOD model (a car with no readable model keeps no area and states its drag area,
/// `aero.drag_area`, for a fill to divide by the reference pack's area) and the displacement from
/// `ui/ui_car.json` where it states one.
pub fn from_car_dir(dir: &Path, prefer: Prefer) -> Result<Made, String> {
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let car = AcCar::read(&name, &CarData::open(dir, prefer)?)?;
    let mut core = to_core(&car);
    let mut notes = Vec::new();
    match std::fs::read_to_string(dir.join("ui/ui_car.json")).ok().as_deref().and_then(ui_displacement) {
        Some(v) => {
            core.engine.displacement = Some(v);
            core.provenance.insert("engine.displacement".into(), Source::Ac);
            notes.push(format!("displacement {:.0} cc from ui_car.json", v * 1e6));
        }
        None => notes.push("displacement from peak power (no volume in ui_car.json)".into()),
    }
    derive_groups(&mut core, car.turbo.is_some());
    match crate::model::frontal_area(dir) {
        Ok((area, bbox)) => {
            notes.push(format!(
                "frontal area {area:.2} m² from the model's outline ({:.0} % of its bounding box)",
                area / bbox * 100.0
            ));
            core.aero.frontal_area = Some(area);
            if car.drag_area > 0.0 {
                core.aero.drag_coefficient = Some(car.drag_area / area);
                core.provenance
                    .insert("aero.drag_coefficient".into(), Source::Derived("drag area over frontal area".into()));
            }
        }
        Err(e) => {
            notes.push(format!("no frontal area ({e}): the target's stays"));
            if car.drag_area > 0.0 {
                // No area measured: the drag area as AC states it; a fill divides it by the reference's area.
                core.aero.drag_area = Some(car.drag_area);
                core.provenance.insert("aero.drag_area".into(), Source::Ac);
            }
        }
    }
    Ok(Made { car: core, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tyre() -> crate::car::Tyre {
        crate::car::Tyre {
            name: "t".into(),
            width: 0.2,
            radius: 0.3,
            rim_radius: 0.2,
            angular_inertia: Some(1.1),
            rate: Some(240_000.0),
        }
    }

    /// A strut car by hand: left-hand points relative to the wheel centre as AC gives them.
    fn synthetic() -> AcCar {
        let axle = |top: f64| AcAxle {
            kind: AcKind::Strut,
            type_name: "STRUT".into(),
            track: 1.5,
            hub_mass: 30.0,
            static_camber_deg: -2.0,
            spring_rate: Some(30000.0),
            damp_bump: Some(2000.0),
            damp_rebound: Some(3000.0),
            bump_stop_rate: 0.0,
            arb: Some(8000.0),
            fast_bump: Some((900.0, 0.1)),
            strut_car: Some([0.1, top, 0.0]),
            strut_tyre: Some([0.0, 0.1, 0.0]),
            arm_bottom_front: [0.5, -0.1, 0.2],
            arm_bottom_rear: [0.5, -0.1, -0.2],
            arm_bottom_tyre: [0.05, -0.1, 0.0],
            steer_car: [0.4, 0.0, -0.1],
            steer_tyre: [0.1, 0.0, -0.1],
            ..Default::default()
        };
        AcCar {
            name: "synthetic".into(),
            mass: 1000.0,
            inertia: [1.6, 1.4, 4.0],
            steer_lock_deg: Some(450.0),
            steer_ratio: Some(-14.0),
            wheelbase: 2.5,
            front_weight: 0.6,
            front: AcAxle { base_y: -0.1, ..axle(0.4) },
            rear: AcAxle { base_y: -0.2, ..axle(0.4) },
            torque: vec![(1000.0, 100.0), (3000.0, 200.0), (6000.0, 150.0)],
            limiter: 6500.0,
            idle: 900.0,
            engine_inertia: 0.2,
            turbo: None,
            drive: Drive::Awd,
            gears: vec![3.5, 2.0, 1.4, 1.0],
            reverse: 3.3,
            final_drive: 4.1,
            diffs: vec![
                ("front".into(), crate::car::Diff { power: 0.5, coast: 0.2, preload: 10.0 }),
                ("centre".into(), crate::car::Diff { power: 0.3, coast: 0.1, preload: 50.0 }),
            ],
            awd_front_share: Some(40.0),
            drag_area: 0.7,
            downforce: Some([100.0, 200.0]),
            brake_torque: 3000.0,
            handbrake_torque: 700.0,
            brake_front_share: 0.65,
            tyre_front: tyre(),
            tyre_rear: tyre(),
            clutch_max_torque: Some(650.0),
            change_up_time: Some(0.1),
            change_down_time: Some(0.13),
            supports_shifter: false,
            electronic_blip: false,
        }
    }

    #[test]
    fn a_synthetic_car_becomes_a_core_in_the_spec_frame() {
        let car = to_core(&synthetic());
        assert_eq!((car.mass, car.wheelbase), (Some(1000.0), Some(2.5)));
        // The body's 880 kg at 60 % of the wheelbase and 0.44 up, the hubs' 30 kg each at the wheel centres.
        let cg = car.cg.unwrap();
        assert!((cg[0] - 1.47).abs() < 1e-12 && cg[1] == 0.0 && (cg[2] - 0.4232).abs() < 1e-12, "{cg:?}");
        // The strut's top mount (AC: 0.1 toward the centre, 0.4 up, 0 along) of the front (left) wheel: 0.1 inboard of the
        // wheel centre at y = 0.75 is 0.65, 0.3 + 0.4 above the ground, on the front axle (x = wheelbase).
        let front = car.axle_geometry[0].hardpoints.unwrap();
        let top = front.strut.unwrap().top;
        assert!(
            (top[0] - 2.5).abs() < 1e-12 && (top[1] - 0.65).abs() < 1e-12 && (top[2] - 0.7).abs() < 1e-12,
            "{top:?}"
        );
        // The rear axle is at x = 0; a point 0.2 ahead of the wheel centre is at x = 0.2.
        let rear = car.axle_geometry[1].hardpoints.unwrap();
        assert_eq!(rear.lower_pivots[0][0], 0.2);
        assert_eq!(rear.lower_pivots[1][0], -0.2);
        assert!(front.upper.is_none() && front.strut.is_some());
        assert_eq!(car.axle_geometry[0].kind, Some(SuspensionKind::Strut));
        // Box inertia, the diffs (the centre's lock folded with its preload share of the 200 N·m peak), the AWD
        // share as the rear split, the steering ratio as a magnitude and the wheel lock in radians, the downforce speed.
        assert!(car.inertia.unwrap()[0] < car.inertia.unwrap()[1] && car.inertia.unwrap()[1] < car.inertia.unwrap()[2]);
        assert_eq!(car.driveline.diffs.front.lock_power, Some(0.5));
        assert!((car.driveline.diffs.centre.lock_power.unwrap() - 0.55).abs() < 1e-12);
        assert_eq!(car.driveline.rear_torque_split, Some(0.6));
        assert_eq!(car.steering.ratio, Some(14.0));
        assert_eq!(car.steering.steering_wheel_lock_rad, Some(450.0f64.to_radians()));
        assert!((car.aero.downforce.unwrap().reference_speed - 150.0 / 3.6).abs() < 1e-4);
        assert!(car.corners[0].bump_stop_rate.is_none());
        assert_eq!(car.axles[0].static_camber_deg, Some(-2.0));
        assert_eq!(car.brakes.total_torque, Some(3000.0));
        assert_eq!(car.tyres[0].width, Some(0.2));
        // The clutch, the shift times, the tyre's rate and the road-wheel lock (450° over 14: 32.1°); no gearbox kind
        // stated (neither SUPPORTS_SHIFTER nor an electronic blip).
        assert_eq!(car.driveline.clutch_capacity, Some(650.0));
        assert_eq!((car.driveline.shift_time_up, car.driveline.shift_time_down), (Some(0.1), Some(0.13)));
        assert_eq!(car.driveline.gearbox_kind, None);
        assert_eq!(car.tyres[1].vertical_stiffness, Some(240_000.0));
        assert!((car.steering.road_wheel_lock_rad.unwrap() - (450.0f64 / 14.0).to_radians()).abs() < 1e-12);
        // The front steering axis: strut top 0.1 inboard and 0.5 over the ball joint (0.05 inboard, 0.1 under the
        // centre, 0.2 over the ground): KPI atan(0.05 / 0.5), no caster, the axis meeting the ground 0.05 - 0.05 x
        // 0.2 / 0.5 = 0.03 inboard of the patch.
        let g = &car.axle_geometry[0];
        assert!((g.kingpin_inclination.unwrap() - 0.1f64.atan()).abs() < 1e-12, "{g:?}");
        assert!(g.caster.unwrap().abs() < 1e-12 && (g.scrub_radius.unwrap() - 0.03).abs() < 1e-12, "{g:?}");
        assert!(car.axle_geometry[1].caster.is_none());
        let kind =
            |shifter, blip| gearbox_kind(&AcCar { supports_shifter: shifter, electronic_blip: blip, ..synthetic() });
        assert_eq!(kind(true, true), Some(GearboxKind::HPattern));
        assert_eq!(kind(false, true), Some(GearboxKind::SequentialPaddle));
        // A naturally aspirated curve is the table's own knots; nothing derived yet.
        assert_eq!(car.engine.torque.as_ref().unwrap().points, vec![[1000.0, 100.0], [3000.0, 200.0], [6000.0, 150.0]]);
        assert!(
            car.aero.frontal_area.is_none()
                && car.brakes.disc_radius == [None, None]
                && car.engine.displacement.is_none()
        );
        assert_eq!(Car::from_json(&car.to_json()).unwrap(), car);
    }

    #[test]
    fn the_derived_groups_follow_the_rules() {
        let mut car = to_core(&synthetic());
        derive_groups(&mut car, false);
        let [rf, rr] = car.brakes.disc_radius.map(|r| r.unwrap());
        assert!((rf - 0.75 * 0.2).abs() < 1e-12 && rf == rr);
        let [mf, mr] = car.brakes.disc_mass.map(|r| r.unwrap());
        assert!(mf > mr, "the front takes 65 % of the braking");
        // 200 N·m at 3000 rpm is 62.8 kW; 150 N·m at 6000 is 94.2 kW at 6000: V = 2 P / (bmep n) with the NA bmep.
        let v = car.engine.displacement.unwrap();
        assert!((v - 2.0 * 94247.8 / (derive::BMEP_NA * 100.0)).abs() < 2e-5, "{v}");
        assert!((car.engine.mass.unwrap() - 70.0 * v * 1000.0).abs() < 1e-9);
        // A displacement given (ui_car.json) is kept.
        let mut given = to_core(&synthetic());
        given.engine.displacement = Some(0.002);
        derive_groups(&mut given, false);
        assert_eq!((given.engine.displacement, given.engine.mass), (Some(0.002), Some(140.0)));
    }

    #[test]
    fn a_turbo_curve_is_sampled_between_the_knots() {
        let mut car = synthetic();
        car.turbo = Some(crate::car::Turbo { max_boost: 1.0, reference_rpm: 3000.0, gamma: 2.0 });
        let core = to_core(&car);
        let points = core.engine.torque.unwrap().points;
        assert!(points.len() > 60);
        for k in &points {
            assert!((k[1] - car.wot_torque(k[0])).abs() < 1e-9);
        }
    }

    #[test]
    fn inertia_of_the_r2_box_is_near_ngps() {
        // AC R2: 1130 kg, box 1.695 x 1.481 x 3.982; NGP's Fiesta R2 inverse [pitch, roll, yaw]: 0.000577, 0.00281, 0.000562.
        let [roll, pitch, yaw] = box_inertia(1130.0, [1.695, 1.481, 3.982]);
        assert!((1.0 / pitch / 0.000577 - 1.0).abs() < 0.05);
        assert!((1.0 / yaw / 0.000562 - 1.0).abs() < 0.1);
        assert!(roll > 0.0 && roll < pitch && pitch < yaw);
    }

    /// AC states its body: the whole car's centre of gravity and inertia less the hubs, as the physical car takes them off,
    /// are the body's place and the box of the mass without them.
    #[test]
    fn the_hubs_stand_beside_the_body() {
        let car = synthetic();
        let core = to_core(&car);
        let (cg, whole) = (core.cg.unwrap(), core.inertia.unwrap());
        let mut mass = car.mass;
        let mut moment = cg.map(|c| c * car.mass);
        let mut inertia = whole;
        let about = |m: f64, p: [f64; 3]| {
            let [x, y, z] = std::array::from_fn(|k| (p[k] - cg[k]).powi(2));
            [m * (y + z), m * (x + z), m * (x + y)]
        };
        for (w, corner) in core.corners.iter().enumerate() {
            let (a, m) = (w / 2, corner.unsprung_mass.unwrap());
            let y = core.axle_geometry[a].track.unwrap() / 2.0 * if w % 2 == 0 { 1.0 } else { -1.0 };
            let at = [if a == 0 { car.wheelbase } else { 0.0 }, y, core.tyres[a].radius.unwrap()];
            mass -= m;
            for k in 0..3 {
                moment[k] -= m * at[k];
                inertia[k] -= about(m, at)[k];
            }
        }
        let body = moment.map(|m| m / mass);
        // 0.1 over the front wheels' centres (0.3) and 0.2 over the rear's (0.3), 60 % to the front.
        for (body, want) in body.iter().zip([1.5, 0.0, 0.44]) {
            assert!((body - want).abs() < 1e-9, "{body} {want}");
        }
        for ((whole, own), of_box) in inertia.iter().zip(about(mass, body)).zip(box_inertia(mass, car.inertia)) {
            assert!((whole - own - of_box).abs() < 1e-9 * of_box, "{whole} {own} {of_box}");
        }
    }

    #[test]
    fn displacement_is_read_from_the_text() {
        let d = |t: &str| ui_displacement(&format!("{{\"description\": \"{t}\"}}")).map(|v| (v * 1e6).round());
        assert_eq!(d("A 1800cc four with 130 hp"), Some(1800.0));
        assert_eq!(d("The 2,993.17 cc flat six"), Some(2993.0));
        assert_eq!(d("a 3.8 litre twin turbo"), Some(3800.0));
        assert_eq!(d("2.0 L turbo engine"), Some(2000.0));
        assert_eq!(d("fuel tank of 60 L, 15 L reserve"), None);
        assert_eq!(d("bigger than 12 litre?"), None);
        let from_specs = ui_displacement(r#"{"specs": {"bhp": "200 bhp", "engine": "1598cc"}}"#);
        assert_eq!(from_specs.map(|v| (v * 1e6).round()), Some(1598.0));
    }

    #[test]
    fn a_preloaded_centre_diff_is_not_open() {
        let (power, coast) = centre_lock(0.0, 0.0, 500.0, 400.0);
        assert_eq!((power, coast), (1.0, 1.0));
        let (power, coast) = centre_lock(0.9, 0.45, 10.0, 588.0);
        assert!((power - 0.917).abs() < 1e-3 && (coast - 0.467).abs() < 1e-3);
        assert_eq!(centre_lock(0.3, 0.2, 0.0, 0.0), (0.3, 0.2));
    }
}
