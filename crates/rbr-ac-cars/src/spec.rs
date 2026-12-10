//! An AC car as a [`CarSpec`]: ReRBR's own description of what the car physically is (SI units, ReRBR's frame, no
//! physics engine's names). [`to_spec`] is AC's values only; [`derive_groups`] adds what the rules of
//! `rbr_car_spec::derive` give where AC is silent (brake discs, engine displacement and mass); [`from_car_dir`] reads a
//! car folder and also measures the frontal area from the model and the displacement from `ui_car.json`.
//!
//! [`car_from_spec`] is the version 2 car the converter writes (`--car-spec`): the adapted pack of
//! [`crate::ngp_adapter::adapt_files`] imported through `rbr_ngp_car` (the one pack<->core mapping, `slots`), with
//! the core fields the adapter took from AC marked [`Source::Ac`]/[`Source::Derived`] and everything else — the
//! reference pack's thermal, tyre, setup-range and map values, kept verbatim in the `ngp` namespace — left at the
//! file's source, [`Source::Guess`]: v2 has no per-file provenance in a namespace, so the guess is the file's.
//! The version 1 spec stays the adapter's input (its hardpoints, tyre sizes and disc sizes have no v2 core field;
//! they reach the car as the fit and the derived values below, as `from_v1` drops them too).
//!
//! Frames. AC's car frame is `x` left, `y` up, `z` forward, and an axle's points are relative to the wheel's centre at
//! rest with `x` toward the car's centre (the left wheel's, mirrored for the right). The spec's frame is `x` forward,
//! `y` left, `z` up, origin on the ground under the rear axle's centre line: a left-wheel point `p` of an axle at
//! `axle_x` (0 rear, wheelbase front) with tyre radius `r` and track `t` is `[axle_x + p.z, t/2 - p.x, r + p.y]`.
use crate::car::{AcCar, Axle as AcAxle, Drive, SuspensionKind as AcKind};
use crate::corpus::Peer;
use crate::ngp_adapter::Report;
use crate::source::{CarData, Prefer};
use rbr_car_spec as spec;
use rbr_car_spec::car::{Car, Source};
use rbr_car_spec::derive;
use rbr_car_spec::{CarSpec, Point};
use std::path::Path;

/// NGP's reference speed for the downforce figures, 150 km/h (`car::aero_downforce`).
const DOWNFORCE_SPEED: f64 = 41.666668;

fn kind(a: &AcAxle) -> spec::SuspensionKind {
    match (a.kind, a.type_name.as_str()) {
        (AcKind::Strut, _) => spec::SuspensionKind::Strut,
        (AcKind::DoubleWishbone, _) => spec::SuspensionKind::DoubleWishbone,
        (AcKind::Other, "AXLE") => spec::SuspensionKind::LiveAxle,
        (AcKind::Other, _) => spec::SuspensionKind::Other,
    }
}

/// An AC point of a left wheel (relative to its centre) in the spec's frame.
fn point(p: [f64; 3], axle_x: f64, track: f64, radius: f64) -> Point {
    [axle_x + p[2], track / 2.0 - p[0], radius + p[1]]
}

fn hardpoints(a: &AcAxle, axle_x: f64, radius: f64) -> Option<spec::Hardpoints> {
    if a.kind == AcKind::Other {
        return None;
    }
    let m = |p: [f64; 3]| point(p, axle_x, a.track, radius);
    Some(spec::Hardpoints {
        lower_pivots: [m(a.arm_bottom_front), m(a.arm_bottom_rear)],
        lower_ball_joint: m(a.arm_bottom_tyre),
        upper: match (a.arm_top_front, a.arm_top_rear, a.arm_top_tyre) {
            (Some(f), Some(r), Some(t)) if a.kind == AcKind::DoubleWishbone => {
                Some(spec::UpperArm { pivots: [m(f), m(r)], ball_joint: m(t) })
            }
            _ => None,
        },
        strut: a.strut_car.zip(a.strut_tyre).map(|(top, bottom)| spec::Strut { top: m(top), bottom: m(bottom) }),
        track_rod: spec::TrackRod { inner: m(a.steer_car), outer: m(a.steer_tyre) },
    })
}

fn axle(a: &AcAxle, axle_x: f64, tyre: &crate::car::Tyre) -> spec::Axle {
    let fast = |f: Option<(f64, f64)>| f.map(|(rate, threshold)| spec::FastDamping { rate, threshold });
    spec::Axle {
        kind: kind(a),
        kind_name: a.type_name.clone(),
        hardpoints: hardpoints(a, axle_x, tyre.radius),
        track: a.track,
        spring_rate: a.spring_rate,
        bump_damping: a.damp_bump,
        rebound_damping: a.damp_rebound,
        fast_bump: fast(a.fast_bump),
        fast_rebound: fast(a.fast_rebound),
        anti_roll_bar: a.arb,
        bump_stop_rate: (a.bump_stop_rate > 0.0).then_some(a.bump_stop_rate),
        static_camber_deg: a.static_camber_deg,
        toe_out: a.toe_out,
        hub_mass: a.hub_mass,
        tyre: spec::Tyre { width: tyre.width, radius: tyre.radius, rim_radius: tyre.rim_radius },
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

/// The spec of `car`, AC's values only: the groups AC does not give (frontal area, brake discs, engine displacement
/// and mass) are `None` ([`derive_groups`], [`from_car_dir`]).
pub fn to_spec(car: &AcCar) -> CarSpec {
    let diff = |(label, d): &(String, crate::car::Diff)| spec::Diff {
        position: match label.as_str() {
            "front" => spec::DiffPosition::Front,
            "centre" => spec::DiffPosition::Centre,
            "rear" => spec::DiffPosition::Rear,
            _ => spec::DiffPosition::Axle,
        },
        power_lock: d.power,
        coast_lock: d.coast,
        preload: d.preload,
    };
    CarSpec {
        version: spec::VERSION,
        name: car.name.clone(),
        body: spec::Body {
            mass: car.mass,
            inertia: box_inertia(car.mass, car.inertia),
            cg_x: car.wheelbase * car.front_weight,
            wheelbase: car.wheelbase,
            drag_area: car.drag_area,
            frontal_area: None,
        },
        front: axle(&car.front, car.wheelbase, &car.tyre_front),
        rear: axle(&car.rear, 0.0, &car.tyre_rear),
        tyre_model: spec::TyreModel::Ngp,
        engine: spec::Engine {
            torque_curve: torque_curve(car),
            idle_rpm: car.idle,
            rev_limit_rpm: car.limiter,
            inertia: car.engine_inertia,
            displacement: None,
            mass: None,
        },
        driveline: spec::Driveline {
            layout: match car.drive {
                Drive::Fwd => spec::Layout::Fwd,
                Drive::Rwd => spec::Layout::Rwd,
                Drive::Awd => spec::Layout::Awd,
            },
            gear_ratios: car.gears.clone(),
            reverse_ratio: car.reverse,
            final_drive: car.final_drive,
            diffs: car.diffs.iter().map(diff).collect(),
            // A fraction, clamped: a mod's junk share (0 or 1 on an AWD2 placeholder never reaches here; over
            // 100 % or negative is clamped, as AC's split factor would saturate the axle).
            awd_front_share: car.awd_front_share.map(|p| (p / 100.0).clamp(0.0, 1.0)),
        },
        brakes: spec::Brakes {
            max_torque: car.brake_torque,
            front_share: car.brake_front_share,
            handbrake_torque: car.handbrake_torque,
            disc_radius: None,
            disc_mass: None,
        },
        aero: spec::Aero {
            downforce: car.downforce.map(|[front, rear]| spec::Downforce {
                reference_speed: DOWNFORCE_SPEED,
                front,
                rear,
            }),
        },
        steering: spec::Steering { lock_deg: car.steer_lock_deg, ratio: car.steer_ratio.map(f64::abs) },
    }
}

/// Fills what AC does not give by the rules of `rbr_car_spec::derive`: the brake discs from the rim sizes, the car's
/// mass and the brake's front share, and the engine's displacement (if unset, from peak power) and mass (from the
/// displacement). `turbo` says whether the torque curve includes a turbo's boost.
pub fn derive_groups(spec: &mut CarSpec, turbo: bool) {
    let [f, r] = derive::brake_discs(
        [spec.front.tyre.rim_radius, spec.rear.tyre.rim_radius],
        spec.body.mass,
        spec.brakes.front_share,
    );
    spec.brakes.disc_radius = Some([f.outer_radius, r.outer_radius]);
    spec.brakes.disc_mass = Some([f.mass, r.mass]);
    if spec.engine.displacement.is_none() {
        let (_, rpm) = power_peak(&spec.engine);
        spec.engine.displacement = Some(derive::displacement_from_power(spec.engine.peak_power(), rpm, turbo));
    }
    spec.engine.mass = spec.engine.displacement.map(derive::engine_mass);
}

/// Peak power (W) and the rpm it is at.
fn power_peak(e: &spec::Engine) -> (f64, f64) {
    (0..=(e.rev_limit_rpm / 100.0) as i32)
        .map(|k| f64::from(k) * 100.0)
        .map(|rpm| (e.torque_at(rpm) * rpm * std::f64::consts::TAU / 60.0, rpm))
        .fold((0.0, 0.0), |b, c| if c.0 > b.0 { c } else { b })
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

/// The version 2 car of `spec` on the installed pack nearest it: the adapted pack ([`crate::ngp_adapter::adapt_files`])
/// imported to a [`Car`], its `ngp` namespace the adapted files verbatim with a hole where the core owns a value, and
/// every core field marked where it came from ([`mark_sources`]; the rest is the reference's, at the file's
/// [`Source::Guess`]). The notes are the adapter's (the reference pack, the kept axles, the torque scale).
pub fn car_from_spec(spec: &CarSpec, corpus: &[Peer]) -> Result<(Car, Vec<String>), String> {
    let (files, report) = crate::ngp_adapter::adapt_files(spec, corpus)?;
    let pack: Vec<rbr_ngp_car::PackFile> =
        files.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
    let imported = rbr_ngp_car::import(&spec.name, &pack)?;
    let mut car = imported.car;
    car.source = Some(Source::Guess);
    mark_sources(&mut car, spec, &report);
    let mut notes = report.notes;
    if !imported.report.unclaimed.is_empty() {
        notes.push(format!(
            "{} core slots stay verbatim in the ngp namespace (their pack values do not read back from a core field)",
            imported.report.unclaimed.len()
        ));
    }
    Ok((car, notes))
}

/// Where each core field of a car adapted from `spec` came from: [`Source::Ac`] for a value AC states, [`Source::Derived`]
/// (with its rule) for one computed from AC's values — with a reference value in the computation where the rule says so —
/// and nothing for a value the reference pack supplied (the file's [`Source::Guess`] covers it). The derived views the
/// import itself computed (wheelbase, gear ratios, diff kinds, the init poses) already carry their entries.
fn mark_sources(car: &mut Car, spec: &CarSpec, report: &Report) {
    let derived = |rule: &str| Source::Derived(rule.to_owned());
    let mut mark = |field: &str, source: Source| {
        car.provenance.insert(field.to_owned(), source);
    };
    if car.mass.is_some() {
        mark("mass", Source::Ac);
    }
    if car.inertia.is_some() {
        mark("inertia", derived("box inertia from car.ini [BASIC] INERTIA dimensions"));
    }
    if car.cg.is_some() {
        mark("cg", derived("x from CG_LOCATION x wheelbase; height the reference pack's"));
    }
    if car.tyre_radius.is_some() {
        mark("tyre_radius", Source::Ac);
    }
    if spec.body.frontal_area.is_some() && car.aero.frontal_area.is_some() {
        mark("aero.frontal_area", derived("the model's projected outline (frontal_area)"));
    }
    if spec.body.drag_area > 0.0 && car.aero.drag_coefficient.is_some() {
        mark("aero.drag_coefficient", derived("drag area over frontal area"));
    }
    if spec.aero.downforce.is_some() && car.aero.downforce.is_some() {
        mark(
            "aero.downforce",
            derived(
                "each wing's 0.5 rho (150 km/h)^2 CL chord span at its ANGLE, shared between the axles by position",
            ),
        );
    }
    if car.engine.torque.is_some() {
        mark("engine.torque", derived("AC torque curve on 16 knots, scaled by the reference MaxTorque ratio"));
    }
    for field in ["idle_rpm", "rev_limit_rpm", "inertia"] {
        let present = match field {
            "idle_rpm" => car.engine.idle_rpm.is_some(),
            "rev_limit_rpm" => car.engine.rev_limit_rpm.is_some(),
            _ => car.engine.inertia.is_some(),
        };
        if present {
            mark(&format!("engine.{field}"), Source::Ac);
        }
    }
    if spec.steering.lock_deg.is_some() && car.steering.road_wheel_lock_rad.is_some() {
        mark("steering.road_wheel_lock_rad", Source::Ac);
    }
    if report.fitted[0] && spec.steering.ratio.is_some() && car.steering.rack_travel_per_turn.is_some() {
        mark("steering.rack_travel_per_turn", derived("the fitted front linkage's steering gain and STEER_RATIO"));
    }
    let wheels = ["LF", "RF", "LR", "RR"];
    for (w, name) in wheels.iter().enumerate() {
        let ax = if w < 2 { &spec.front } else { &spec.rear };
        let corner = &car.corners[w];
        if corner.unsprung_mass.is_some() {
            mark(&format!("corners.{name}.unsprung_mass"), Source::Ac);
        }
        for (field, from_ac) in [
            ("spring_rate", ax.spring_rate.is_some()),
            ("bump_damping", ax.bump_damping.is_some()),
            ("rebound_damping", ax.rebound_damping.is_some()),
            ("fast_bump_damping", ax.fast_bump.is_some()),
            ("fast_bump_threshold", ax.fast_bump.is_some()),
        ] {
            let present = match field {
                "spring_rate" => !corner.spring_rate.is_empty(),
                "bump_damping" => !corner.bump_damping.is_empty(),
                "rebound_damping" => !corner.rebound_damping.is_empty(),
                "fast_bump_damping" => !corner.fast_bump_damping.is_empty(),
                _ => !corner.fast_bump_threshold.is_empty(),
            };
            if from_ac && present {
                mark(&format!("corners.{name}.{field}"), Source::Ac);
            }
        }
        if spec.brakes.disc_radius.is_some() && !car.brakes.wheels[w].effective_radius.is_empty() {
            mark(
                &format!("brakes.wheels.{name}.effective_radius"),
                derived("0.81 of the derived disc outer radius (0.75 of the rim radius)"),
            );
        }
        if report.fitted[w / 2] {
            let fit = derived("strut fit of the AC linkage (geometry)");
            let s = &car.suspension[w];
            for (field, present) in [
                ("lower_arm_pivot", s.lower_arm_pivot.is_some()),
                ("lower_arm_axis", s.lower_arm_axis.is_some()),
                ("lower_arm_length", s.lower_arm_length.is_some()),
                ("rack_end", s.rack_end.is_some()),
                ("tie_rod_length", !s.tie_rod_length.is_empty()),
                ("top_mount_choice", !s.top_mount_choice.is_empty()),
                ("platform_height", !s.platform_height.is_empty()),
                ("top_mounts", !s.top_mounts.is_empty()),
            ] {
                if present {
                    // top_mounts[0] is the fit's; any further mounts are the reference's positions.
                    let rule = if field == "top_mounts" {
                        derived("strut fit of the AC linkage (geometry); mounts past the first are the reference's")
                    } else {
                        fit.clone()
                    };
                    mark(&format!("suspension.{name}.{field}"), rule);
                }
            }
        }
        if !car.suspension[w].axle_inclination.is_empty() {
            if report.fitted[w / 2] {
                mark(&format!("suspension.{name}.axle_inclination"), derived("strut fit of the AC linkage (geometry)"));
            } else if report.camber_solved[w] {
                mark(
                    &format!("suspension.{name}.axle_inclination"),
                    derived("solved for AC's static camber on the reference linkage"),
                );
            }
        }
    }
    for (a, ax) in [("front", &spec.front), ("rear", &spec.rear)] {
        if ax.anti_roll_bar.is_some() && !car.axles[usize::from(a == "rear")].anti_roll_bar.is_empty() {
            mark(&format!("axles.{a}.anti_roll_bar"), Source::Ac);
        }
        if ax.bump_stop_rate.is_some() && !car.axles[usize::from(a == "rear")].bump_stop_rate.is_empty() {
            mark(&format!("axles.{a}.bump_stop_rate"), Source::Ac);
        }
        if ax.fast_rebound.is_some() {
            let setup = &car.axles[usize::from(a == "rear")];
            if !setup.fast_rebound_damping.is_empty() {
                mark(&format!("axles.{a}.fast_rebound_damping"), Source::Ac);
            }
            if !setup.fast_rebound_threshold.is_empty() {
                mark(&format!("axles.{a}.fast_rebound_threshold"), Source::Ac);
            }
        }
    }
    if !car.brakes.max_pressure[0].is_empty() {
        mark(
            "brakes.max_pressure.front",
            derived(
                "AC MAX_TORQUE x FRONT_SHARE solved at the reference pad friction, piston area and effective radius",
            ),
        );
    }
    if !car.brakes.max_pressure[1].is_empty() {
        mark(
            "brakes.max_pressure.rear",
            derived(
                "AC MAX_TORQUE x (1 - FRONT_SHARE) solved at the reference pad friction, piston area and effective radius",
            ),
        );
    }
    // The diffs the adapter writes (an axle diff's locks; the centre's scaled by its preload share). The diffs'
    // preload floors (MaxTorque keys) it does not write: those stay the reference's.
    let diff_at = |pos: spec::DiffPosition| spec.driveline.diffs.iter().find(|d| d.position == pos);
    let (front_d, rear_d, centre_d) = match spec.driveline.layout {
        spec::Layout::Fwd => (diff_at(spec::DiffPosition::Axle), None, None),
        spec::Layout::Rwd => (None, diff_at(spec::DiffPosition::Axle), None),
        spec::Layout::Awd => {
            (diff_at(spec::DiffPosition::Front), diff_at(spec::DiffPosition::Rear), diff_at(spec::DiffPosition::Centre))
        }
    };
    for (name, d, locks) in [
        ("front", &front_d, &car.driveline.diffs.front),
        ("rear", &rear_d, &car.driveline.diffs.rear),
        ("centre", &centre_d, &car.driveline.diffs.centre),
    ] {
        let Some(_) = d else { continue };
        let centre = name == "centre";
        if !locks.lock_power.is_empty() {
            mark(
                &format!("driveline.diffs.{name}.lock_power"),
                if centre {
                    derived("AC centre lock with its preload as a share of peak torque, on the reference map shape")
                } else {
                    Source::Ac
                },
            );
        }
        if !locks.lock_coast.is_empty() {
            mark(
                &format!("driveline.diffs.{name}.lock_coast"),
                if centre {
                    derived("AC centre lock with its preload as a share of peak torque, on the reference map shape")
                } else {
                    Source::Ac
                },
            );
        }
    }
}

/// What reading a car folder as a spec found, and what it could not.
pub struct Made {
    pub spec: CarSpec,
    pub notes: Vec<String>,
}

/// The spec of the car folder `dir` (its `data.acd` or `data/`): AC's values, the derived groups, the frontal area
/// measured from the best-LOD model (a car with no readable model keeps `None` and a note) and the displacement from
/// `ui/ui_car.json` where it states one.
pub fn from_car_dir(dir: &Path, prefer: Prefer) -> Result<Made, String> {
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let car = AcCar::read(&name, &CarData::open(dir, prefer)?)?;
    let mut spec = to_spec(&car);
    let mut notes = Vec::new();
    match std::fs::read_to_string(dir.join("ui/ui_car.json")).ok().as_deref().and_then(ui_displacement) {
        Some(v) => {
            spec.engine.displacement = Some(v);
            notes.push(format!("displacement {:.0} cc from ui_car.json", v * 1e6));
        }
        None => notes.push("displacement from peak power (no volume in ui_car.json)".into()),
    }
    derive_groups(&mut spec, car.turbo.is_some());
    match crate::model::frontal_area(dir) {
        Ok((area, bbox)) => {
            notes.push(format!(
                "frontal area {area:.2} m² from the model's outline ({:.0} % of its bounding box)",
                area / bbox * 100.0
            ));
            spec.body.frontal_area = Some(area);
        }
        Err(e) => notes.push(format!("no frontal area ({e}): the target's stays")),
    }
    Ok(Made { spec, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tyre() -> crate::car::Tyre {
        crate::car::Tyre { name: "t".into(), width: 0.2, radius: 0.3, rim_radius: 0.2 }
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
            front: axle(0.4),
            rear: axle(0.4),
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
        }
    }

    #[test]
    fn a_synthetic_car_becomes_a_spec_in_the_spec_frame() {
        let spec = to_spec(&synthetic());
        assert_eq!((spec.body.mass, spec.body.wheelbase, spec.body.cg_x), (1000.0, 2.5, 1.5));
        // The strut's top mount (AC: 0.1 toward the centre, 0.4 up, 0 along) of the front (left) wheel: 0.1 inboard of the
        // wheel centre at y = 0.75 is 0.65, 0.3 + 0.4 above the ground, on the front axle (x = wheelbase).
        let front = spec.front.hardpoints.unwrap();
        let top = front.strut.unwrap().top;
        assert!(
            (top[0] - 2.5).abs() < 1e-12 && (top[1] - 0.65).abs() < 1e-12 && (top[2] - 0.7).abs() < 1e-12,
            "{top:?}"
        );
        // The rear axle is at x = 0; a point 0.2 ahead of the wheel centre is at x = 0.2.
        let rear = spec.rear.hardpoints.unwrap();
        assert_eq!(rear.lower_pivots[0][0], 0.2);
        assert_eq!(rear.lower_pivots[1][0], -0.2);
        assert!(front.upper.is_none() && front.strut.is_some());
        // Box inertia, the diffs, the AWD share as a fraction, the steering ratio as a magnitude, the downforce speed.
        assert!(spec.body.inertia[0] < spec.body.inertia[1] && spec.body.inertia[1] < spec.body.inertia[2]);
        assert_eq!(spec.driveline.diffs.len(), 2);
        assert_eq!(spec.driveline.diffs[1].position, spec::DiffPosition::Centre);
        assert_eq!(spec.driveline.awd_front_share, Some(0.4));
        assert_eq!(spec.steering.ratio, Some(14.0));
        assert!((spec.aero.downforce.unwrap().reference_speed - 150.0 / 3.6).abs() < 1e-4);
        assert_eq!(spec.front.bump_stop_rate, None);
        // A naturally aspirated curve is the table's own knots; nothing derived yet.
        assert_eq!(spec.engine.torque_curve, vec![[1000.0, 100.0], [3000.0, 200.0], [6000.0, 150.0]]);
        assert!(
            spec.body.frontal_area.is_none() && spec.brakes.disc_radius.is_none() && spec.engine.displacement.is_none()
        );
        assert_eq!(spec::CarSpec::from_json(&spec.to_json()).unwrap(), spec);
    }

    #[test]
    fn the_derived_groups_follow_the_rules() {
        let mut spec = to_spec(&synthetic());
        derive_groups(&mut spec, false);
        let [rf, rr] = spec.brakes.disc_radius.unwrap();
        assert!((rf - 0.75 * 0.2).abs() < 1e-12 && rf == rr);
        let [mf, mr] = spec.brakes.disc_mass.unwrap();
        assert!(mf > mr, "the front takes 65 % of the braking");
        // 200 N·m at 3000 rpm is 62.8 kW; 150 N·m at 6000 is 94.2 kW at 6000: V = 2 P / (bmep n) with the NA bmep.
        let v = spec.engine.displacement.unwrap();
        assert!((v - 2.0 * 94247.8 / (derive::BMEP_NA * 100.0)).abs() < 2e-5, "{v}");
        assert!((spec.engine.mass.unwrap() - 70.0 * v * 1000.0).abs() < 1e-9);
        // A displacement given (ui_car.json) is kept.
        let mut given = to_spec(&synthetic());
        given.engine.displacement = Some(0.002);
        derive_groups(&mut given, false);
        assert_eq!((given.engine.displacement, given.engine.mass), (Some(0.002), Some(140.0)));
    }

    #[test]
    fn a_turbo_curve_is_sampled_between_the_knots() {
        let mut car = synthetic();
        car.turbo = Some(crate::car::Turbo { max_boost: 1.0, reference_rpm: 3000.0, gamma: 2.0 });
        let spec = to_spec(&car);
        assert!(spec.engine.torque_curve.len() > 60);
        for k in &spec.engine.torque_curve {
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
    fn the_version_2_provenance_marks_ac_derived_and_leaves_the_rest_to_guess() {
        use rbr_car_spec::car::{Layered, Source};
        let mut spec = to_spec(&synthetic());
        spec.brakes.disc_radius = Some([0.15, 0.14]);
        let base = |v: f64| Layered { base: Some(v), ..Layered::default() };
        let mut car = Car::new("synthetic");
        car.mass = Some(spec.body.mass);
        car.inertia = Some(spec.body.inertia);
        car.cg = Some([1.5, 0.0, 0.3]);
        car.tyre_radius = Some(0.3);
        car.engine.idle_rpm = Some(spec.engine.idle_rpm);
        car.engine.rev_limit_rpm = Some(spec.engine.rev_limit_rpm);
        car.engine.inertia = Some(spec.engine.inertia);
        car.engine.torque = Some(rbr_car_spec::car::Curve {
            x: rbr_car_spec::car::Axis::new("engine speed", "rpm"),
            y: rbr_car_spec::car::Axis::new("torque", "N·m"),
            points: spec.engine.torque_curve.clone(),
        });
        car.steering.road_wheel_lock_rad = Some(1.25);
        car.steering.rack_travel_per_turn = Some(0.07);
        car.brakes.pad_friction = Some(0.4);
        car.brakes.max_pressure = [base(1.0e7), base(8.0e6)];
        for w in car.brakes.wheels.iter_mut() {
            w.effective_radius = base(0.12);
            w.piston_area = base(0.004);
        }
        for c in car.corners.iter_mut() {
            c.unsprung_mass = Some(30.0);
            c.spring_rate = base(30000.0);
            c.bump_damping = base(2000.0);
            c.rebound_damping = base(3000.0);
            c.fast_bump_damping = base(900.0);
            c.fast_bump_threshold = base(0.1);
        }
        for a in car.axles.iter_mut() {
            a.anti_roll_bar = base(8000.0);
        }
        for d in [&mut car.driveline.diffs.front, &mut car.driveline.diffs.centre] {
            d.lock_power = base(0.5);
            d.lock_coast = base(0.2);
            d.preload_torque = base(10.0);
        }
        for s in car.suspension.iter_mut() {
            s.lower_arm_pivot = Some([0.0, 0.5, 0.2]);
            s.tie_rod_length = base(0.3);
            s.top_mounts = vec![[0.0, 0.6, 0.7]];
            s.axle_inclination = base(0.02);
        }
        let report = Report { fitted: [true, false], camber_solved: [false, false, true, true], ..Report::default() };
        mark_sources(&mut car, &spec, &report);
        let src = |f: &str| car.provenance.get(f).cloned();
        assert_eq!(src("mass"), Some(Source::Ac));
        assert!(matches!(src("inertia"), Some(Source::Derived(_))), "{:?}", src("inertia"));
        assert!(matches!(src("cg"), Some(Source::Derived(_))));
        assert_eq!(src("corners.LF.spring_rate"), Some(Source::Ac));
        assert_eq!(src("corners.LR.fast_bump_threshold"), Some(Source::Ac));
        assert!(matches!(src("engine.torque"), Some(Source::Derived(_))));
        assert_eq!(src("engine.idle_rpm"), Some(Source::Ac));
        assert!(matches!(src("steering.rack_travel_per_turn"), Some(Source::Derived(_))));
        assert!(matches!(src("brakes.max_pressure.front"), Some(Source::Derived(_))));
        assert!(matches!(src("brakes.wheels.LF.effective_radius"), Some(Source::Derived(_))));
        assert_eq!(src("driveline.diffs.front.lock_power"), Some(Source::Ac));
        assert!(matches!(src("driveline.diffs.centre.lock_power"), Some(Source::Derived(_))));
        // The reference's values carry no entry: the file's source (guess, set by car_from_spec) covers them.
        assert_eq!(src("brakes.pad_friction"), None);
        assert_eq!(src("brakes.wheels.LF.piston_area"), None);
        assert_eq!(src("driveline.diffs.front.preload_torque"), None);
        assert!(matches!(src("suspension.LF.lower_arm_pivot"), Some(Source::Derived(_))));
        assert_eq!(src("suspension.LR.lower_arm_pivot"), None, "a kept axle's geometry is the reference's");
        assert!(
            matches!(src("suspension.LR.axle_inclination"), Some(Source::Derived(_))),
            "camber solved on the kept rear"
        );
        assert!(matches!(src("suspension.LF.axle_inclination"), Some(Source::Derived(_))));
    }
}
