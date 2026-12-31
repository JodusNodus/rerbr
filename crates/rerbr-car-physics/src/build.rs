//! Building the car from a spec's core (the entry in [`crate`] has already dropped the spec's simulator
//! simulator-specific data). Everything here reads the core only; a value the core lacks takes its documented default in
//! [`crate::defaults`], never a per-car figure. The spec is resolved (variant, then setup) before this reads it.

use crate::aero::Aero;
use crate::car::Car;
use crate::defaults;
use crate::driveline::Driveline;
use crate::kinematics::{
    ArmPoints, AxlePoints, BeamPoints, Kinematics, MultiLinkPoints, Source, SteerAxis, StrutPoints, WishbonePoints,
};
use crate::suspension::{mix, Corner};
use crate::turn::about;
use crate::BuildOptions;
use glam::{DVec3, Vec3};
use rbr_car_spec::car::{Brakes, Car as SpecCar};
use rbr_car_spec::parts::SuspensionKind;
use std::cell::RefCell;

fn plain(v: Option<f64>, default: f32) -> f32 {
    v.map(|x| x as f32).unwrap_or(default)
}

/// A damper's fast slope: the core's where it states one above zero, else the slow rate (NGP and AC both fall back so).
fn fast_rate(fast: Option<f64>, slow: f32) -> f32 {
    fast.map(|x| x as f32).filter(|x| *x > 0.0).unwrap_or(slow)
}

/// A damper's knee speed: the core's where above zero (NGP's zero break speed is no fast stage), else none.
fn knee(threshold: Option<f64>) -> f32 {
    threshold.map(|x| x as f32).filter(|x| *x > 0.0).unwrap_or(f32::INFINITY)
}

/// The most service brake torque of wheel `i`, N·m: its own parts' where the core states them, else its half of the axle's
/// share of the stated total.
fn brake_max_torque(brakes: &Brakes, i: usize) -> Option<f64> {
    brakes.max_torque(i).or_else(|| {
        let total = brakes.total_torque?;
        let front_share = brakes.front_share.unwrap_or(0.65);
        let axle = if i < 2 { total * front_share } else { total * (1.0 - front_share) };
        Some(axle / 2.0)
    })
}

/// The handbrake's rear-axle torque for a car that states none, N·m (G): a multiple of the rear service brakes' at full
/// pedal ([`defaults::HANDBRAKE_OVER_REAR_SERVICE`]).
pub fn handbrake_torque(brakes: &Brakes) -> Option<f64> {
    let rear = brake_max_torque(brakes, 2)? + brake_max_torque(brakes, 3)?;
    Some(f64::from(defaults::HANDBRAKE_OVER_REAR_SERVICE) * rear)
}

/// `loose`: the variant is built for a loose surface (gravel, snow), which picks the surface's fallbacks at the
/// wheel where the core states no spring or anti-roll bar ([`defaults::SPRING_RATE`]).
pub fn build_core(spec: &SpecCar, options: BuildOptions, loose: bool) -> Result<Car, String> {
    let BuildOptions { mut tyres, engine, .. } = options;
    // The spec's stated vertical rate (its variant and setup resolved) is the axle's tyres' linear spring.
    for (i, tyre) in tyres.iter_mut().enumerate() {
        if let Some(k) = spec.tyres[i / 2].vertical_stiffness.filter(|k| *k > 0.0) {
            tyre.set_vertical_spring(k);
        }
    }
    let mass = spec.mass.filter(|m| *m > 0.0).ok_or("mass: the core gives none")? as f32;
    let inertia = spec.inertia.ok_or("inertia: the core gives none")?;
    let cg = spec.cg.ok_or("cg: the core gives none")?;
    let radius_any = spec.tyre_radius.filter(|r| *r > 0.0);
    let driveline = Driveline::build(spec)?;

    // Some packs state a signed rack ratio (the rack's own direction in the car frame); the travel's
    // magnitude is what the road wheels take.
    let rack_full = spec
        .steering
        .rack_travel_at_full_lock()
        .filter(|r| *r != 0.0)
        .ok_or("steering: the core gives no rack travel at full lock")? as f32;
    let rack_full = rack_full.abs();
    let rack_per_turn = spec.steering.rack_travel_per_turn.map(|v| v.abs() as f32).unwrap_or(0.0);
    // The straight table's steering arm: the rack's travel at full lock over the core's road-wheel lock, so full rack
    // gives that lock; the documented constant where the core states none. A strut table's linkage gives its own
    // lock, and the stated one is only a check there.
    let steering_arm = spec
        .steering
        .road_wheel_lock_rad
        .filter(|l| l.is_finite() && *l > 0.05 && *l < 1.2)
        .map(|l| rack_full / l as f32)
        .unwrap_or(defaults::STEERING_ARM);

    let mut corners = Vec::with_capacity(4);
    let mut unlike = Vec::new();
    for i in 0..4 {
        let pose = spec.suspension[i]
            .at_init
            .as_ref()
            .ok_or_else(|| format!("suspension[{i}].at_init: the core gives no rest pose"))?;
        let front = i < 2;
        // The fitted wheel's outer (unloaded) radius: the per-axle size where the core states it, else the
        // car's stated radius. Deflection under load is the tyre model's (its loaded radius places the hub).
        let radius =
            spec.tyres[i / 2].radius.or(radius_any).filter(|r| *r > 0.0).ok_or("tyre_radius: the core gives none")?
                as f32;
        let width = spec.tyres[i / 2]
            .tread_width
            .or(spec.tyres[i / 2].width)
            .filter(|w| *w > 0.0)
            .map(|w| w as f32)
            .unwrap_or(defaults::TYRE_WIDTH);
        let corner = &spec.corners[i];
        // The strut terms as the core states them (tarmac): lengths along the strut from its foot, with the
        // documented fallbacks only where the core gives none. The rest length is the stops' blend the init
        // pose sits at (0.67 droop + 0.33 bump) plus the platform height; a fallback free length sits there,
        // just free at init.
        // The strut lengths relative to the rest length, differed in f64 from the core's own figures: the
        // corner works in those small differences (see `suspension::Corner`).
        let len64 = |v: Option<f64>, fallback: f64| v.unwrap_or(fallback);
        let platform_height = spec.suspension[i].platform_height.unwrap_or(0.0);
        let bump_len = len64(corner.bump_stop_length, f64::from(defaults::FALLBACK_BUMP_STOP_LENGTH));
        let droop_len = len64(corner.droop_stop_length, f64::from(defaults::FALLBACK_DROOP_STOP_LENGTH));
        let strut_length_rest = platform_height + 0.67 * droop_len + 0.33 * bump_len;
        let spring_zero_rel_rest =
            (len64(corner.spring_free_strut_length, strut_length_rest) - strut_length_rest) as f32;
        let packers = corner.bump_stop_packers.unwrap_or(0.0).max(0.0);
        let bump_stop_rel_rest = (bump_len + packers - strut_length_rest) as f32;
        let droop_stop_rel_rest = (droop_len - strut_length_rest) as f32;
        let helper_span = plain(corner.helper_spring_span, 0.0);
        let helper_rate = plain(corner.helper_spring_rate, 0.0);
        // The bump stop's effective figures, per corner as the core states them.
        let bump_stop_rate = plain(corner.bump_stop_rate, defaults::FALLBACK_BUMP_STOP_RATE);
        let bump_stop_damping = plain(corner.bump_stop_damping, 0.0);
        let bump_stop_damping_rebound = plain(corner.bump_stop_damping_rebound, bump_stop_damping);
        let motion_ratio = spec.suspension[i]
            .motion_ratio_at_init
            .filter(|r| *r > 0.2 && *r < 3.0)
            .map(|r| r as f32)
            .unwrap_or(defaults::FALLBACK_MOTION_RATIO);
        let unsprung =
            corner.unsprung_mass.map(|m| m as f32).unwrap_or(defaults::UNSPRUNG_MASS).max(defaults::MIN_UNSPRUNG_MASS);
        let brake_max_torque =
            brake_max_torque(&spec.brakes, i).ok_or("brakes: no per-wheel torque in the core")? as f32;
        // The wheel centre at init: the hub point the pose states, moved along the spin axis by the wheel's offset.
        let spin = DVec3::from_array(pose.spin_axis).normalize();
        let hub_offset = spec.tyres[i / 2].hub_offset.unwrap_or(0.0);
        let centre = DVec3::from_array(pose.hub) + spin * hub_offset;
        let q_range = (-(droop_stop_rel_rest + 0.02), -(bump_stop_rel_rest - 0.05));
        // The strut's linkage, its travel counted in the element's metres: the core states the element's ratio
        // to the wheel (`motion_ratio_at_init`), which for an NGP pack is the linkage's own (the centre's rise per
        // metre of strut travel, within the derivation's 10 mm difference) and for AC's rates at the wheel is 1.
        let stated = spec.suspension[i].motion_ratio_at_init.filter(|r| *r > 0.2 && *r < 3.0);
        // Why the last linkage tried did not make a table, for `unlike_stated`.
        let refused = RefCell::new(None);
        let made = |table: Result<Kinematics, String>| table.map_err(|e| refused.replace(Some(e))).ok();
        // A live axle's springs stand closer together than its wheels, and not so close that they hold no lean.
        let axle = &spec.axle_geometry[i / 2];
        let spring_base = match (axle.spring_base, axle.track) {
            (Some(base), Some(track)) if base > 0.0 && track > 0.0 => (base / track).clamp(0.3, 1.0) as f32,
            _ => defaults::SPRING_BASE,
        };
        // The corner's table with the wheel leaned in by `tilt` and toed in by `toe_in` (rad) from the pose's own: the spin
        // axis tilted in the knuckle about the wheel's forward axis (an eccentric camber bolt; NGP's
        // `WheelAxisInclination`), and turned on it or, on a steered strut, by the tie rod's length.
        let table = |tilt: f64, toe_in: f64| {
            let spin = if tilt == 0.0 { spin } else { about(DVec3::X, tilt * spin.y.signum()) * spin };
            let spin_toed =
                if toe_in == 0.0 { spin } else { about(DVec3::Z, if is_left(i) { -toe_in } else { toe_in }) * spin };
            // On independent links the points already include static alignment. Their travel is
            // wheel rise at the centred rack, converted here to the spring's metres.
            let linked = (|| {
                let ratio = f64::from(motion_ratio);
                let range = ((f64::from(q_range.0) * ratio) as f32, (f64::from(q_range.1) * ratio) as f32);
                let table = match axle.kind? {
                    SuspensionKind::DoubleWishbone => {
                        Kinematics::wishbone(wishbone_points(spec, i, centre)?, range, rack_full, front)
                    }
                    SuspensionKind::MultiLink => {
                        let origin = axle.hardpoints_origin?;
                        let at = hardpoint(i, origin);
                        let (rest, spin_axis) = wheel_at_rest(spec, i, DVec3::from_array(origin))?;
                        let points = MultiLinkPoints {
                            links: axle.wheel_links?.map(|l| [at(l.inner), at(l.outer)]),
                            centre: rest,
                            spin_axis,
                            init_rise: centre.z - rest.z,
                        };
                        Kinematics::multi_link(points, range, rack_full, front)
                    }
                    _ => return None,
                };
                Some(made(table)?.with_travel_scale(1.0 / ratio))
            })();
            let live = axle_points(spec, i, centre, f64::from(motion_ratio)).and_then(|p| {
                let spread = |own: f32, other: f32| mix(1.0 / spring_base, own, other);
                made(Kinematics::live_axle(&p, (spread(q_range.0, q_range.1), spread(q_range.1, q_range.0))))
            });
            let beam = beam_points(spec, i, centre, spin_toed).and_then(|p| {
                let kin = made(Kinematics::twist_beam(p, q_range, i % 2 == 0))?;
                let Some(ratio) = stated else { return Some(kin) };
                let scale = f64::from(kin.at(0.0, 0.0).j.z) / ratio;
                let range = ((f64::from(q_range.0) / scale) as f32, (f64::from(q_range.1) / scale) as f32);
                Some(made(Kinematics::twist_beam(p, range, i % 2 == 0))?.with_travel_scale(scale))
            });
            let arm = arm_points(spec, i, centre, spin_toed).and_then(|(p, turned)| {
                let kin = made(turned(p, q_range))?;
                let Some(ratio) = stated else { return Some(kin) };
                let scale = f64::from(kin.at(0.0, 0.0).j.z) / ratio;
                let range = ((f64::from(q_range.0) / scale) as f32, (f64::from(q_range.1) / scale) as f32);
                Some(made(turned(p, range))?.with_travel_scale(scale))
            });
            linked
                .or(live)
                .or(beam)
                .or(arm)
                .or_else(|| {
                    // A steered strut's toe is its tie rod's, trimmed below; a fixed one's is on its spin axis.
                    strut_points(spec, i, centre, if front { spin } else { spin_toed }).and_then(|mut p| {
                        let mut kin = made(Kinematics::strut(p, q_range, rack_full, front))?;
                        // Trimmed until the wheel's heading at the centred rack is the toe (found from the heading's
                        // change per metre of trim).
                        if front && toe_in.abs() > 1e-9 {
                            let toe = |k: &Kinematics| {
                                let s = k.at(0.0, 0.0).spin_axis;
                                libm::atan2(f64::from(s.x), f64::from(s.y.abs()))
                            };
                            let trimmed = StrutPoints { rod_trim: 1e-3, ..p };
                            let probe = made(Kinematics::strut(trimmed, q_range, rack_full, front))?;
                            let per_metre = (toe(&probe) - toe(&kin)) / 1e-3;
                            if per_metre.abs() > 1e-6 {
                                for _ in 0..3 {
                                    p.rod_trim += (pose.toe + toe_in - toe(&kin)) / per_metre;
                                    kin = made(Kinematics::strut(p, q_range, rack_full, front))?;
                                }
                            }
                        }
                        let Some(ratio) = stated else { return Some(kin) };
                        let scale = f64::from(kin.at(0.0, 0.0).j.z) / ratio;
                        let range = ((f64::from(q_range.0) / scale) as f32, (f64::from(q_range.1) / scale) as f32);
                        Some(made(Kinematics::strut(p, range, rack_full, front))?.with_travel_scale(scale))
                    })
                })
                .unwrap_or_else(|| {
                    Kinematics::straight(
                        centre.as_vec3(),
                        spin_toed.as_vec3(),
                        motion_ratio,
                        q_range,
                        rack_full,
                        steering_arm,
                        front,
                        steer_axis(spec),
                    )
                })
        };
        let kin = table(0.0, 0.0);
        // The core's rates are along the element; a fallback is stated at the wheel, so it takes the element's rate
        // that gives it there: `wheel × MR²`, MR the wheel's rise per metre of element travel at init.
        let mr = kin.at(0.0, 0.0).j.z;
        let at_wheel = |v: Option<f64>, wheel: f32| v.map(|x| x as f32).unwrap_or(wheel * mr * mr);
        let spring_rate =
            at_wheel(corner.spring_rate, if loose { defaults::SPRING_RATE } else { defaults::SPRING_RATE_TARMAC });
        let bump_damping = at_wheel(corner.bump_damping, defaults::BUMP_DAMPING);
        let rebound_damping = at_wheel(corner.rebound_damping, defaults::REBOUND_DAMPING);
        let mut corner = Corner {
            bushing: None,
            spring_base: if kin.source == Source::LiveAxle { spring_base } else { 1.0 },
            kin,
            side: if i % 2 == 0 { 1.0 } else { -1.0 },
            front,
            spring_rate,
            bump_damping,
            rebound_damping,
            fast_bump_damping: fast_rate(corner.fast_bump_damping, bump_damping),
            fast_bump_threshold: knee(corner.fast_bump_threshold),
            fast_rebound_damping: fast_rate(corner.fast_rebound_damping, rebound_damping),
            fast_rebound_threshold: knee(corner.fast_rebound_threshold),
            spring_zero_rel_rest,
            helper_span,
            helper_rate,
            bump_stop_rel_rest,
            droop_stop_rel_rest,
            bump_stop_rate,
            bump_stop_damping,
            bump_stop_damping_rebound,
            strut_length_rest: strut_length_rest as f32,
            unsprung_mass: unsprung,
            radius,
            width,
            brake_max_torque,
            disc: brake_disc(spec, i, radius),
            wheel_inertia: spec.tyres[i / 2]
                .spin_inertia
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
                .unwrap_or_else(|| defaults::wheel_spin_inertia(radius))
                .max(0.05),
        };
        // The axle's static camber and toe are the wheels' with the car at rest, and the pose hangs: found at the travel the
        // springs carry the car at (a pose's camber is `-asin(spin.z)`, positive with the top out, as the setup's; toe is
        // per wheel, toe-in positive). The axles built from rest points already include these angles.
        let (camber, toe) = (spec.axles[i / 2].static_camber_deg, spec.axles[i / 2].static_toe_deg);
        if !matches!(corner.kin.source, Source::Wishbone | Source::MultiLink | Source::LiveAxle)
            && (camber.is_some() || toe.is_some())
        {
            let q = corner.rest_travel(sprung_weight(spec, i, mass, unsprung));
            let (mut tilt, mut toe_in) = (0.0, 0.0);
            for _ in 0..3 {
                let s = corner.kin.at(q, if corner.kin.is_twist_beam() { q } else { 0.0 }).spin_axis.as_dvec3();
                tilt += camber.map_or(0.0, |c| -libm::asin(s.z) - c.to_radians());
                toe_in += toe.map_or(0.0, |t| t.to_radians() - libm::atan2(s.x, s.y.abs()));
                corner.kin = table(tilt, toe_in);
            }
        }
        if let Some(note) = unlike_stated(spec, i, corner.kin.source, refused.take()) {
            if !unlike.contains(&note) {
                unlike.push(note);
            }
        }
        corners.push(corner);
    }
    let corners: [Corner; 4] = corners.try_into().expect("four corners built");

    // The handbrake's rear-axle torque: the core's where it states one (`crate::build_with` puts the car's own there).
    let handbrake_rear = spec
        .brakes
        .handbrake_torque
        .or_else(|| handbrake_torque(&spec.brakes))
        .ok_or("brakes: no rear torque in the core to size the handbrake on")? as f32;

    // The anti-roll bars: the core's rate per axle (N per metre of element-travel difference along the strut).
    // Where the core states none, the surface's roll stiffness as a rate at the wheel pair, `K_φ / t²` over the
    // axle's track at init, through the sides' mean motion ratio to the element (`× MR²`, as the corners').
    let roll_stiffness =
        if loose { defaults::ANTI_ROLL_STIFFNESS_GRAVEL } else { defaults::ANTI_ROLL_STIFFNESS_TARMAC };
    let anti_roll_bars: [f32; 2] = std::array::from_fn(|a| {
        // A twist-beam axle's beam adds its torsional stiffness as a bar at the wheels: `K_t / t^2` through the
        // sides' motion ratio, whatever a separate bar adds.
        let (l, r) = (corners[2 * a].kin.at(0.0, 0.0), corners[2 * a + 1].kin.at(0.0, 0.0));
        let track = (l.centre.y - r.centre.y).abs().max(0.5);
        let mr = 0.5 * (l.j.z + r.j.z);
        let beam = if corners[2 * a].kin.is_twist_beam() {
            spec.axle_geometry[a].beam_torsional_stiffness.map_or(0.0, |k| k as f32 / (track * track) * mr * mr)
        } else {
            0.0
        };
        beam + spec.axles[a].anti_roll_bar.map(|v| v as f32).unwrap_or_else(|| {
            if beam > 0.0 {
                return 0.0;
            }
            let (l, r) = (corners[2 * a].kin.at(0.0, 0.0), corners[2 * a + 1].kin.at(0.0, 0.0));
            let track = (l.centre.y - r.centre.y).abs().max(0.5);
            let mr = 0.5 * (l.j.z + r.j.z);
            roll_stiffness / (track * track) * mr * mr
        })
    });

    // The engine model the run chose, built from the driveline's params (the core's engine data).
    let engine_model = match rbr_engine::model(&engine, &driveline.engine_params) {
        Ok(Some(model)) => model,
        Ok(None) => {
            return Err(format!(
                "engine model {}: ngp is NGP's port, not the physical car's model (curve or realistic)",
                engine
            ))
        }
        Err(e) => return Err(e),
    };
    let mut car = Car::from_parts(
        spec.name.clone(),
        mass,
        [inertia[0] as f32, inertia[1] as f32, inertia[2] as f32],
        Vec3::new(cg[0] as f32, cg[1] as f32, cg[2] as f32),
        corners,
        anti_roll_bars,
        driveline,
        Aero::build(spec),
        tyres,
        rack_full,
        rack_per_turn,
        handbrake_rear,
        engine_model,
    );
    for (a, g) in spec.axle_geometry.iter().enumerate() {
        if g.bushings.is_none() {
            continue;
        }
        let i = 2 * a;
        let centre = wheel_at_rest(spec, i, DVec3::ZERO).map(|(centre, _)| centre);
        let corners = [car.corner(i), car.corner(i + 1)];
        let preload = corners.map(|c| sprung_weight(spec, i, mass, c.unsprung_mass));
        car.bushings[a] = crate::compliance::Axle::build(g, centre, corners, preload)
            .map_err(|why| format!("axle_geometry[{a}].bushings: {why}"))?;
    }
    car.unlike_stated = unlike;
    Ok(car)
}

/// Where the axle of corner `i` runs on another linkage than the one the core states (its `axle_geometry`'s kind, else
/// the corner's own), a sentence that says so, with `refused` the reason its points gave.
fn unlike_stated(spec: &SpecCar, i: usize, runs: Source, refused: Option<String>) -> Option<String> {
    let (stated, name) = match spec.axle_geometry[i / 2].kind.or(spec.suspension[i].kind)? {
        SuspensionKind::Strut => (Some(Source::Strut), "a strut"),
        SuspensionKind::MultiLink => (Some(Source::MultiLink), "a multilink"),
        SuspensionKind::DoubleWishbone => (Some(Source::Wishbone), "a double wishbone"),
        SuspensionKind::TwistBeam => (Some(Source::TwistBeam), "a twist beam"),
        SuspensionKind::SwingAxle => (Some(Source::SwingAxle), "a swing axle"),
        SuspensionKind::SemiTrailingArm => (Some(Source::SemiTrailingArm), "a semi-trailing arm"),
        SuspensionKind::LiveAxle if i < 2 => (None, "a live axle"),
        SuspensionKind::LiveAxle => (Some(Source::LiveAxle), "a live axle"),
        SuspensionKind::Other => (None, "a linkage of another kind"),
    };
    if stated == Some(runs) {
        return None;
    }
    let why = match (stated, refused) {
        (None, _) => "not modelled".to_owned(),
        (_, Some(why)) => why,
        (_, None) => "not all its points are stated".to_owned(),
    };
    let axle = ["front", "rear"][i / 2];
    let runs = match runs {
        Source::Strut => "on struts",
        Source::MultiLink => "on five links each",
        Source::Wishbone => "on double wishbones",
        Source::TwistBeam => "on a twist beam",
        Source::SwingAxle => "on swing axles",
        Source::SemiTrailingArm => "on semi-trailing arms",
        Source::LiveAxle => "with a live axle",
        Source::Straight => "straight up and down",
    };
    Some(format!("the {axle} suspension is {name} ({why}): its wheels move {runs}"))
}

/// The weight the spring of corner `i` carries with the car level at rest, N: its half of the axle's share by the centre of
/// gravity, less its hub.
fn sprung_weight(spec: &SpecCar, i: usize, mass: f32, unsprung: f32) -> f32 {
    let hub = |w: usize| spec.suspension[w].at_init.as_ref().map_or(0.0, |p| p.hub[0]);
    let (front, rear) = ((hub(0) + hub(1)) / 2.0, (hub(2) + hub(3)) / 2.0);
    let front_share = spec.cg.map_or(0.5, |cg| (cg[0] - rear) / (front - rear)) as f32;
    let share = if i < 2 { front_share } else { 1.0 - front_share };
    (0.5 * share * mass - unsprung).max(0.0) * defaults::GRAVITY
}

/// Whether corner `i` is a left wheel (`[LF, RF, LR, RR]`).
fn is_left(i: usize) -> bool {
    i.is_multiple_of(2)
}

/// The front axle's published steering-axis figures (caster, kingpin inclination, scrub radius), where the core states
/// any; the ones it leaves out are zero. For a strut with no hardpoints, whose table is the straight one.
fn steer_axis(spec: &SpecCar) -> Option<SteerAxis> {
    let g = &spec.axle_geometry[0];
    (g.caster.is_some() || g.kingpin_inclination.is_some() || g.scrub_radius.is_some()).then(|| SteerAxis {
        caster: g.caster.unwrap_or(0.0),
        kingpin: g.kingpin_inclination.unwrap_or(0.0),
        scrub: g.scrub_radius.unwrap_or(0.0),
    })
}

/// A strut corner's points from the core, where it states them all: the body's (lower arm, the chosen top mount, the
/// rack end and axis) and the knuckle's at init (`at_init`'s ball joint, slide axis and tie-rod joint), with the wheel
/// centre and spin axis given. `None` for a corner the core does not describe as a strut that far.
fn strut_points(spec: &SpecCar, i: usize, centre: DVec3, spin: DVec3) -> Option<StrutPoints> {
    let s = &spec.suspension[i];
    if s.kind.is_some_and(|k| k != SuspensionKind::Strut) {
        return None;
    }
    let pose = s.at_init.as_ref()?;
    let v = |p: [f64; 3]| DVec3::from_array(p);
    let choice = s.top_mount_choice.map_or(0, |c| c.max(0.0) as usize);
    Some(StrutPoints {
        arm_pivot: v(s.lower_arm_pivot?),
        arm_axis: v(s.lower_arm_axis?),
        top_mount: v(*s.top_mounts.get(choice)?),
        rack_end: v(s.rack_end?),
        rack_axis: v(s.rack_axis.unwrap_or([0.0, 1.0, 0.0])).normalize(),
        ball_joint: v(pose.lower_ball_joint?),
        slide_axis: v(pose.strut_slide_axis?),
        rod_outer: v(pose.tie_rod_outer?),
        centre,
        spin_axis: spin,
        rod_trim: 0.0,
    })
}

/// Place a left hardpoint in the car, reflecting it about the centre plane for the right wheel.
fn hardpoint(i: usize, origin: [f64; 3]) -> impl Fn([f64; 3]) -> DVec3 + Copy {
    move |point| {
        let p = DVec3::from_array(point) + DVec3::from_array(origin);
        if is_left(i) {
            p
        } else {
            p.with_y(-p.y)
        }
    }
}

/// A double wishbone corner's points at rest from the axle's hardpoints, in the car's frame, with the axle's static camber
/// and toe on the wheel; `centre` is the wheel centre at init, whose height is where the table's travel is 0. `None` for an
/// axle the core does not describe as a double wishbone that far.
fn wishbone_points(spec: &SpecCar, i: usize, centre: DVec3) -> Option<WishbonePoints> {
    let (points, upper, origin) = spec.axle_geometry[i / 2].wishbone()?;
    let at = hardpoint(i, origin);
    let (rest, spin_axis) = wheel_at_rest(spec, i, DVec3::from_array(origin))?;
    Some(WishbonePoints {
        lower_pivots: points.lower_pivots.map(at),
        lower_joint: at(points.lower_ball_joint),
        upper_pivots: upper.pivots.map(at),
        upper_joint: at(upper.ball_joint),
        rack_end: at(points.track_rod.inner),
        rack_axis: DVec3::Y,
        rod_outer: at(points.track_rod.outer),
        centre: rest,
        spin_axis,
        init_rise: centre.z - rest.z,
    })
}

/// A live axle from the core, as the wheel of corner `i` has it: its links and the wheel at rest with the axle's static
/// camber and toe, `centre` and `ratio` as [`wishbone_points`]'s and the wheels' rise per metre of element travel. `None`
/// for another kind, without its links, or in front: its steering is not modelled.
fn axle_points(spec: &SpecCar, i: usize, centre: DVec3, ratio: f64) -> Option<AxlePoints> {
    let geometry = &spec.axle_geometry[i / 2];
    if geometry.kind? != SuspensionKind::LiveAxle || geometry.axle_links.is_empty() || i < 2 {
        return None;
    }
    let origin = DVec3::from_array(geometry.hardpoints_origin?);
    let at = |p: [f64; 3]| DVec3::from_array(p) + origin;
    let (rest, spin_axis) = wheel_at_rest(spec, i, origin)?;
    Some(AxlePoints {
        links: geometry.axle_links.iter().map(|l| [at(l.body), at(l.axle)]).collect(),
        centre: rest,
        spin_axis,
        init_rise: centre.z - rest.z,
        ratio,
    })
}

/// The wheel of corner `i` with the car at rest, from the axle's track, static camber and toe: its centre and its spin axis
/// (out of the car). `origin` is the hardpoints'.
fn wheel_at_rest(spec: &SpecCar, i: usize, origin: DVec3) -> Option<(DVec3, DVec3)> {
    let (a, side) = (i / 2, if is_left(i) { 1.0 } else { -1.0 });
    let axle_x = if a == 0 { spec.wheelbase? } else { 0.0 };
    let half = spec.axle_geometry[a].track? / 2.0;
    let centre = DVec3::new(axle_x, half, spec.tyres[a].radius.or(spec.tyre_radius)?) + origin;
    let camber = spec.axles[a].static_camber_deg.unwrap_or(0.0).to_radians();
    let toe_in = spec.axles[a].static_toe_deg.unwrap_or(0.0).to_radians();
    let spin =
        DVec3::new(libm::sin(toe_in) * libm::cos(camber), libm::cos(toe_in) * libm::cos(camber), -libm::sin(camber));
    let mirror = DVec3::new(1.0, side, 1.0);
    Some((centre * mirror, spin * mirror))
}

/// A twist-beam corner's points from the core: the trailing arm's pivot axis (`lower_arm_pivot`, `lower_arm_axis`) and
/// the axle's shear-centre line. `None` for a corner the core does not describe as a twist-beam arm that far.
fn beam_points(spec: &SpecCar, i: usize, centre: DVec3, spin: DVec3) -> Option<BeamPoints> {
    let s = &spec.suspension[i];
    if s.kind? != SuspensionKind::TwistBeam {
        return None;
    }
    let v = |p: [f64; 3]| DVec3::from_array(p);
    Some(BeamPoints {
        arm_pivot: v(s.lower_arm_pivot?),
        arm_axis: v(s.lower_arm_axis?).normalize(),
        shear_centre: v(spec.axle_geometry[i / 2].beam_shear_centre?),
        centre,
        spin_axis: spin,
    })
}

/// What makes the table of a wheel on one arm.
type Turned = fn(ArmPoints, (f32, f32)) -> Result<Kinematics, String>;

/// A swing axle's half axle or a semi-trailing arm from the core: the axis it turns about (`lower_arm_pivot`,
/// `lower_arm_axis`), and what makes its table. `None` for a corner of another kind, or without them.
fn arm_points(spec: &SpecCar, i: usize, centre: DVec3, spin: DVec3) -> Option<(ArmPoints, Turned)> {
    let s = &spec.suspension[i];
    let turned: Turned = match s.kind? {
        SuspensionKind::SwingAxle => Kinematics::swing_axle,
        SuspensionKind::SemiTrailingArm => Kinematics::semi_trailing_arm,
        _ => return None,
    };
    let (pivot, axis) = (DVec3::from_array(s.lower_arm_pivot?), DVec3::from_array(s.lower_arm_axis?));
    Some((ArmPoints { pivot, axis, centre, spin_axis: spin }, turned))
}

/// The stated disc radius, else the pad centre at 83% of the outer radius.
/// The brake heat model and the estimated rim must agree on the disc size.
pub(crate) fn disc_radius(spec: &SpecCar, i: usize) -> Option<f64> {
    let b = &spec.brakes;
    b.disc_radius[i / 2].or_else(|| b.wheels[i].effective_radius.map(|r| r / 0.83))
}

/// Without disc dimensions use 0.45 of the tyre radius. A missing mass comes from the ring.
fn brake_disc(spec: &SpecCar, i: usize, tyre_radius: f32) -> crate::brakes::Disc {
    let b = &spec.brakes;
    let radius = disc_radius(spec, i).map_or(0.45 * tyre_radius, |r| r as f32);
    let (mass, ventilated) = (b.disc_mass[i / 2].map(|m| m as f32), b.disc_ventilated[i / 2].unwrap_or(true));
    crate::brakes::Disc::new(radius, mass, ventilated, crate::brakes::START_C)
}
