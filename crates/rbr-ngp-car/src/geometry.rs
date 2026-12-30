//! A car's suspension as NGP's per-wheel suspension keys.
//!
//! NGP's wheel is a MacPherson strut at all four corners: a lower wishbone that swings about a hinge axis, a strut whose
//! axis is fixed in the knuckle and whose top mount is fixed on the body, and a steering rod from the knuckle to the rack
//! (`rbr_physics::wheel::refresh`, the stages [`pose`] repeats in f64). NGP reads its points only as numbers, so an axle of
//! any kind is given the strut that moves its wheel as its own linkage does ([`strut_for`], [`corner`]), wherever that
//! strut's points fall. NGP loads the strut with the tyre's force along the slide axis, not through the wheel's path
//! (`notes/physics.md` "Force path"), so the slide axis follows the contact patch's path: that is what lifts and rolls the
//! body. A real strut's own axis does not, so a strut axle is fitted like the others.
//!
//! Frames, with their evidence in `notes/ngp-fill.md`. The input is a core [`Car`]: ReRBR's frame (`x` forward from the
//! rear axle, `y` left, `z` up from the ground). NGP's vehicle frame (`_VF`) has `x` lateral (left positive), `y`
//! longitudinal (forward negative, the rear axle at 0), `z` up from an origin that is not the ground (the corpus puts the
//! ground at -0.03 to -0.2 m: [`Params::ground_z`]). The strut frame (`_SF`) is the knuckle's: its origin is the
//! wishbone's tip, `z` along the slide axis (up), `x` across it toward the wheel, `y = z x x`.

use crate::linkage::{moved, solve, Rest};
use crate::lsp_patch::Lsp;
use rbr_car_spec::car::{Car, Source};
use rbr_car_spec::linkage::eliminate;
use rbr_car_spec::parts::SuspensionKind;
use rbr_car_spec::Point;

pub type V3 = [f64; 3];

pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / len(a))
}
/// `a` less its part along the unit vector `n`.
fn across(a: V3, n: V3) -> V3 {
    sub(a, mul(n, dot(a, n)))
}

/// One wheel's suspension keys, in NGP's vehicle frame.
#[derive(Clone, Debug, PartialEq)]
pub struct WheelGeometry {
    /// `+1` for a left wheel, `-1` for a right wheel.
    pub side: f64,
    // `CAR_WHEEL_<LF|RF|LB|RB>`
    pub drive_axle_joint_pos: V3,
    pub drive_axle_mount_offset: f64,
    pub steering_axis: V3,
    pub wishbone_length: f64,
    pub joint_mount: V3,
    pub joint_axis: V3,
    pub steering_mount: V3,
    pub strut_rod_mount: V3,
    pub strut_hub_point: V3,
    pub strut_hub_axis: V3,
    pub strut_dim_x: f64,
    pub strut_dim_z: f64,
    pub wishbone_sign: f64,
    pub steering_sign: f64,
    pub pos_offset: V3,
    pub top_mount_deform_up_axis: V3,
    pub top_mount_deform_side_axis: V3,
    pub top_mount_max_deform_side: f64,
    pub top_mount_max_deform_up: f64,
    // `setups/d_<surface>.lsp` `Wheel<LF|RF|LB|RB>`
    pub top_mount_slot: u32,
    pub steering_rod_length: f64,
    pub strut_platform_height: f64,
    pub wheel_axis_inclination: f64,
    // `r_<surface>.lsp` `WheelOptions<..>`: `vecTopMount00` (with `nTopMountPositions 0`, slot 0).
    pub top_mount: V3,
    /// The tyre's `HubOffset_NGP` the hub point assumes (the wheel centre is the hub moved `-hub_offset` along the axle).
    pub hub_offset: f64,
    /// The strut travel at which the keys reproduce the car's static pose; the spring's free length must put the car at
    /// rest there (see [`spring_free_length`]).
    pub static_travel: f64,
    /// How far these keys' wheel is from the car's linkage over +-80 mm of travel.
    pub fit: FitError,
}

/// The conversion's free choices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// The ground's `z` in the vehicle frame. The corpus of 42 NGP packs has it at -0.03 to -0.2 m (median -0.12): the
    /// frame's origin is each author's own. The converted pack must agree with its CoG height and body parts.
    pub ground_z: f64,
    /// `HubOffset_NGP` of the tyre the pack will carry.
    pub hub_offset: f64,
    /// The strut travel at rest. The corpus rests at 0.16 to 0.2 m (the bump rubber at 0.12 and the droop stop at 0.32
    /// bracket it).
    pub static_travel: f64,
    /// `StrutPlatformHeight` (the setup's range starts at 0.025 in every pack).
    pub platform_height: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params { ground_z: -0.12, hub_offset: 0.0, static_travel: 0.17, platform_height: 0.025 }
    }
}

/// The wheel's pose at a strut travel: the lower ball joint, the wheel centre and the unit axle (outward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub tip: V3,
    pub wheel_centre: V3,
    pub axle: V3,
    /// The knuckle's axes (strut frame `x`, `y`, `z`) in the vehicle frame.
    pub knuckle: [V3; 3],
}

impl Pose {
    /// Camber in degrees, negative with the top leaning in.
    pub fn camber_deg(&self) -> f64 {
        -libm::asin(self.axle[2]).to_degrees()
    }

    /// Toe in degrees, positive toe-out (the wheel's front points away from the car).
    pub fn toe_out_deg(&self) -> f64 {
        libm::asin(self.axle[1]).to_degrees()
    }
}

/// The cosine of an angle from the law of cosines clamped to [-1, 1], with its sine's magnitude.
fn clamped(c: f64) -> (f64, f64) {
    let c = c.clamp(-1.0, 1.0);
    (c, (1.0 - c * c).max(0.0).sqrt())
}

/// The wheel's pose at strut `travel` and a steering rack offset `rack` along the steering axis: NGP's refresh
/// (`wheel/refresh.rs`: `strut_geometry`, `linkage`, `hub_frame`, `place_hub`) in f64 on the typed keys.
pub fn pose(g: &WheelGeometry, travel: f64, rack: f64) -> Pose {
    let p = g.top_mount;
    let ax = unit(g.joint_axis);
    // The wishbone's angle: the strut's length closes a triangle with the wishbone and the top mount's offset from the
    // hinge axis.
    let along = dot(ax, sub(g.joint_mount, p));
    let radial = add(mul(ax, along), p);
    let radial = sub(radial, g.joint_mount);
    let r = len(radial);
    let radial_dir = mul(radial, 1.0 / r);
    let dim_z = g.strut_dim_z + g.strut_platform_height + travel;
    let s = libm::hypot(g.strut_dim_x, dim_z);
    let l = g.wishbone_length;
    let (c, sn) = clamped((l * l + r * r - (s * s - along * along)) / (2.0 * l * r));
    let tangent = cross(ax, radial_dir);
    let tip = add(g.joint_mount, mul(add(mul(radial_dir, c), mul(tangent, sn * g.wishbone_sign)), l));
    let o = unit(sub(p, tip));
    // The strut direction and the rod mount in the strut frame, and the steering rod's closing triangle about `o`.
    let u = [g.strut_dim_x / s, 0.0, dim_z / s];
    let rod = g.strut_rod_mount;
    let rod_along = dot(rod, u);
    let rod_across = across(rod, u);
    let rod_radius = len(rod_across);
    let rod_across_dir = mul(rod_across, 1.0 / rod_radius);
    let rod_tangent = cross(u, rod_across_dir);
    let x_across = [1.0 - u[0] * u[0], 0.0, -u[2] * u[0]];
    let x_across_len = len(x_across);
    let x_across_dir = mul(x_across, 1.0 / x_across_len);
    let dot_a = dot(x_across_dir, rod_across_dir);
    let dot_b = dot(rod_tangent, x_across_dir);
    let steer_point = add(g.steering_mount, mul(g.steering_axis, rack));
    let axis_point = add(tip, mul(o, rod_along));
    let axial = dot(o, sub(axis_point, steer_point));
    let offset = sub(add(mul(o, axial), steer_point), axis_point);
    let off_len = len(offset);
    let rl = g.steering_rod_length;
    let (cs, sn2) = clamped(
        (off_len * off_len + rod_radius * rod_radius - (rl * rl - axial * axial)) / (2.0 * off_len * rod_radius),
    );
    let sn2 = sn2 * g.steering_sign;
    let off_dir = mul(offset, 1.0 / off_len);
    let off_tangent = cross(o, off_dir);
    let t1 = cs * dot_a - sn2 * dot_b;
    let t2 = cs * dot_b + sn2 * dot_a;
    let x_axis = add(mul(add(mul(off_tangent, t2), mul(off_dir, t1)), x_across_len), mul(o, u[0]));
    let y_axis = unit(cross(o, x_axis));
    let z_axis = cross(x_axis, y_axis);
    let at = |w: V3| add(add(add(mul(x_axis, w[0]), mul(y_axis, w[1])), mul(z_axis, w[2])), tip);
    let hub = at(g.strut_hub_point);
    // The axle at the knuckle's inclination, in its x-z plane.
    let a = g.wheel_axis_inclination;
    let axle = add(mul(x_axis, libm::cos(a)), mul(z_axis, libm::sin(a)));
    Pose { tip, wheel_centre: sub(hub, mul(axle, g.hub_offset)), axle, knuckle: [x_axis, y_axis, z_axis] }
}

/// How the wheel turns for the rack's travel at rest: degrees to the left per metre of the steering mount's travel along
/// its axis (+x, to the left). Its sign is the car's `SteeringRackRatio` sign flipped: the corpus has the key negative on
/// the cars whose rack is ahead of the axle (gain positive) and positive on the others (gain negative), ±0.5 deg/mm.
pub fn steering_gain(g: &WheelGeometry) -> f64 {
    let yaw = |rack: f64| pose(g, g.static_travel, rack).toe_out_deg() * g.side;
    (yaw(0.001) - yaw(-0.001)) / 0.002
}

/// A spring's free length (`SpringLength`) that puts a wheel carrying `load` N through the spring, `rate` N/m, at
/// `travel` (NGP's spring force is `rate x (free - (travel - helper_min))`, the helper spring out of the way): `travel -
/// helper_min + load / rate`. `load` is the force along the strut: the wheel load's part along the slide axis.
pub fn spring_free_length(load: f64, rate: f64, travel: f64, helper_min: f64) -> f64 {
    travel - helper_min + load / rate
}

/// Where the spec's point `p` (its frame: `x` forward from the rear axle, `y` left for the left wheel, `z` up from the
/// ground) is in NGP's vehicle frame for a wheel on `side` (+1 left, -1 right): `x` lateral (left positive), `y`
/// longitudinal (forward negative, the rear axle at 0), `z` up with the ground at `ground_z`.
fn map_point(p: Point, side: f64, ground_z: f64) -> V3 {
    [side * p[1], -p[0], ground_z + p[2]]
}

/// How the physical car stands on an axle's springs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// The wheel centres' height, the car's frame.
    pub height: f64,
    /// The wheel's travel from there up to the bump stop and down to the droop stop, m.
    pub bump: f64,
    pub droop: f64,
}

/// The axle's [`Stance`] with the springs carrying the car: the pose the wheel hangs at, up by the travel at which its
/// spring carries its load. The rates are the elements'. `None` where the core does not state them.
pub fn stance(car: &Car, rear: bool) -> Option<Stance> {
    let (c, s) = (&car.corners[2 * usize::from(rear)], &car.suspension[2 * usize::from(rear)]);
    let front_share = car.cg?[0] / car.wheelbase?;
    let share = if rear { 1.0 - front_share } else { front_share };
    let load = 9.81 * (car.mass? * share / 2.0 - c.unsprung_mass?);
    let ratio = s.motion_ratio_at_init?;
    // The pose hangs at the stops' blend the physics starts the strut at (`derive::rest_travel`).
    let (bump_stop, droop_stop) = (c.bump_stop_length?, c.droop_stop_length?);
    let hanging = s.platform_height.unwrap_or(0.0) + 0.67 * droop_stop + 0.33 * bump_stop;
    let travel = load * ratio / c.spring_rate? - (c.spring_free_strut_length? - hanging);
    let length = 0.67 * droop_stop + 0.33 * bump_stop - travel;
    Some(Stance {
        height: s.at_init.as_ref()?.hub[2] + ratio * travel,
        bump: ratio * (length - bump_stop - c.bump_stop_packers.unwrap_or(0.0)),
        droop: ratio * (droop_stop - length),
    })
}

/// The left wheel of an axle at rest in the vehicle frame, whose `ground_z` is the car's height 0. `height` is the wheel
/// centre's ([`stance`]); without one, a tyre radius over the hardpoints' ground.
fn axle_rest(car: &Car, rear: bool, params: &Params, height: Option<f64>) -> Option<Rest> {
    let a = usize::from(rear);
    let geo = &car.axle_geometry[a];
    let kind = geo.kind?;
    let on_radius = || Some(car.tyres[a].radius.or(car.tyre_radius)? + geo.hardpoints_origin.map_or(0.0, |o| o[2]));
    let posed = match kind {
        SuspensionKind::Strut => strut_pose(car, a, params).or_else(|| hardpoints_pose(car, a, params))?,
        SuspensionKind::DoubleWishbone => hardpoints_pose(car, a, params)?,
        SuspensionKind::TwistBeam | SuspensionKind::SwingAxle | SuspensionKind::SemiTrailingArm => {
            arm_pose(car, a, params)?
        }
        SuspensionKind::LiveAxle => live_axle_pose(car, a, params, height)?,
        _ => return None,
    };
    let mut rest = moved(&posed, height.or_else(on_radius)? + params.ground_z - posed.wheel_centre[2])?;
    // The static camber and toe are the wheels' with the car at rest; a double wishbone's are in its hardpoints, a swing
    // axle's camber is its half axle's lean.
    if !matches!(kind, SuspensionKind::DoubleWishbone | SuspensionKind::SwingAxle) {
        rest.axle = static_axle(car, a);
    }
    if posed.upper.is_none() && posed.strut.is_none() {
        rest.rod_outer = add(rest.wheel_centre, ARM_ROD_MOUNT);
        rest.rack_end = add(rest.rod_outer, [-0.4, 0.0, 0.0]);
    }
    Some(rest)
}

/// A strut as the core has it hang (`at_init`), from its own points.
fn strut_pose(car: &Car, a: usize, params: &Params) -> Option<Rest> {
    let s = &car.suspension[2 * a];
    let init = s.at_init.as_ref()?;
    let m = |p: Point| map_point(p, 1.0, params.ground_z);
    let pivot = m(s.lower_arm_pivot?);
    let top = m(*s.top_mounts.get(s.top_mount_choice.map_or(0, |c| c.max(0.0) as usize))?);
    let lower_joint = m(init.lower_ball_joint?);
    let (rack_end, rod_outer) = (m(s.rack_end?), m(init.tie_rod_outer?));
    Some(Rest {
        lower_pivots: [pivot, add(pivot, map_point(s.lower_arm_axis?, 1.0, 0.0))],
        lower_joint,
        upper: None,
        strut: Some((top, [top, sub(top, map_point(init.strut_slide_axis?, 1.0, 0.0))])),
        rack_end,
        rod_outer,
        rod_length: s.tie_rod_length.unwrap_or(len(sub(rod_outer, rack_end))),
        wheel_centre: m(init.hub),
        axle: map_point(init.spin_axis, 1.0, 0.0),
    })
}

/// A wheel on an arm of its own as the core has it hang: the arm's hinge and the wheel. The arm has no strut and no
/// steering rod.
fn arm_pose(car: &Car, a: usize, params: &Params) -> Option<Rest> {
    let s = &car.suspension[2 * a];
    let init = s.at_init.as_ref()?;
    let pivot = map_point(s.lower_arm_pivot?, 1.0, params.ground_z);
    let wheel_centre = map_point(init.hub, 1.0, params.ground_z);
    Some(Rest {
        lower_pivots: [pivot, add(pivot, map_point(s.lower_arm_axis?, 1.0, 0.0))],
        lower_joint: wheel_centre,
        upper: None,
        strut: None,
        rack_end: wheel_centre,
        rod_outer: wheel_centre,
        rod_length: 0.0,
        wheel_centre,
        axle: map_point(init.spin_axis, 1.0, 0.0),
    })
}

/// A live axle's wheel as one on an arm of its own: the hinge it turns about as it goes up alone on the axle's links, the
/// other wheel staying where it is, at the wheel centre's `height`. NGP's wheels each move on their own, so this is half
/// of the axle's lean and roll centre as the car rolls. All of them, a swing axle's, have NGP's tyre force lift the car:
/// the Volvo 242 tipped over on tarmac.
fn live_axle_pose(car: &Car, a: usize, params: &Params, height: Option<f64>) -> Option<Rest> {
    let geo = &car.axle_geometry[a];
    let ground_z = params.ground_z + geo.hardpoints_origin?[2];
    let half = geo.track? / 2.0;
    let radius = car.tyres[a].radius.or(car.tyre_radius)?;
    let axle_x = if a == 1 { 0.0 } else { car.wheelbase? };
    let at_rest = map_point([axle_x, half, radius], 1.0, ground_z);
    let wheel_centre = [at_rest[0], at_rest[1], height.map_or(at_rest[2], |h| h + params.ground_z)];
    let up = [0.0, 0.0, wheel_centre[2] - at_rest[2]];
    let middle = [0.0, wheel_centre[1], wheel_centre[2]];
    // Per metre this wheel rises: the middle's rise and the lean, then what the links' lengths ask of the middle's way
    // across and along the car, the pitch and the yaw, in the least squares.
    let (rise, lean) = (0.5, -0.5 / half);
    let mut rows = [[0.0; 5]; 4];
    for link in &geo.axle_links {
        let joint = add(map_point(link.axle, 1.0, ground_z), up);
        let (along, arm) = (unit(sub(joint, map_point(link.body, 1.0, ground_z))), sub(joint, middle));
        // The rod's stretch as the axle turns about each axis.
        let turned = cross(arm, along);
        let free = [along[0], along[1], turned[0], turned[2]];
        for (row, x) in rows.iter_mut().zip(free) {
            for (cell, y) in row.iter_mut().zip(free) {
                *cell += x * y;
            }
            row[4] -= x * (along[2] * rise + turned[1] * lean);
        }
    }
    let [across, back, pitch, yaw] = eliminate(&mut rows)?;
    let turn = [pitch, lean, yaw];
    let way = add([across, back, rise], cross(turn, sub(wheel_centre, middle)));
    let pivot = add(wheel_centre, mul(cross(turn, way), 1.0 / dot(turn, turn)));
    Some(Rest {
        lower_pivots: [pivot, add(pivot, turn)],
        lower_joint: wheel_centre,
        upper: None,
        strut: None,
        rack_end: wheel_centre,
        rod_outer: wheel_centre,
        rod_length: 0.0,
        wheel_centre,
        axle: static_axle(car, a),
    })
}

/// Where the steering rod joins a wheel that has none, from its centre: the packs' rear struts' (the median).
const ARM_ROD_MOUNT: V3 = [-0.075, 0.15, -0.11];

/// The left wheel's axle (out of the car) at the axle's static camber and toe, in the vehicle frame.
fn static_axle(car: &Car, a: usize) -> V3 {
    let camber = car.axles[a].static_camber_deg.unwrap_or(0.0).to_radians();
    let toe_in = car.axles[a].static_toe_deg.unwrap_or(0.0).to_radians();
    [libm::cos(toe_in) * libm::cos(camber), -libm::sin(toe_in) * libm::cos(camber), -libm::sin(camber)]
}

/// An axle's hardpoints (the wheel a tyre radius over their ground, its axle the static camber's and toe's).
fn hardpoints_pose(car: &Car, a: usize, params: &Params) -> Option<Rest> {
    let geo = &car.axle_geometry[a];
    let hp = geo.hardpoints.as_ref()?;
    let axle_x = if a == 1 { 0.0 } else { car.wheelbase? };
    let radius = car.tyres[a].radius.or(car.tyre_radius)?;
    let ground_z = params.ground_z + geo.hardpoints_origin.map_or(0.0, |o| o[2]);
    let m = |p: Point| map_point(p, 1.0, ground_z);
    Some(Rest {
        lower_pivots: [m(hp.lower_pivots[0]), m(hp.lower_pivots[1])],
        lower_joint: m(hp.lower_ball_joint),
        upper: hp
            .upper
            .filter(|_| geo.kind == Some(SuspensionKind::DoubleWishbone))
            .map(|u| ([m(u.pivots[0]), m(u.pivots[1])], m(u.ball_joint))),
        strut: hp.strut.map(|s| (m(s.top), [m(s.bottom), m(s.top)])),
        rack_end: m(hp.track_rod.inner),
        rod_outer: m(hp.track_rod.outer),
        rod_length: len(sub(m(hp.track_rod.outer), m(hp.track_rod.inner))),
        wheel_centre: m([axle_x, geo.track? / 2.0, radius]),
        axle: static_axle(car, a),
    })
}

/// The other side's wheel: every point across the car's centre plane.
fn mirrored(r: &Rest) -> Rest {
    Rest {
        lower_pivots: r.lower_pivots.map(across_car),
        lower_joint: across_car(r.lower_joint),
        upper: r.upper.map(|(p, j)| (p.map(across_car), across_car(j))),
        strut: r.strut.map(|(t, b)| (across_car(t), b.map(across_car))),
        rack_end: across_car(r.rack_end),
        rod_outer: across_car(r.rod_outer),
        rod_length: r.rod_length,
        wheel_centre: across_car(r.wheel_centre),
        axle: across_car(r.axle),
    }
}

fn across_car(p: V3) -> V3 {
    [-p[0], p[1], p[2]]
}

/// The `WheelGeometry` of wheel `i` (LF, RF, LB, RB) read from a pack's `tarmac.lsp`, `setups/d_tarmac.lsp` and
/// `r_tarmac.lsp`; its `static_travel` is 0 (see [`rest_travel`]).
pub fn from_pack(tarmac: &Lsp, setup: &Lsp, opts: &Lsp, i: usize) -> Result<WheelGeometry, String> {
    const NAMES: [(&str, &str, &str); 4] = [
        ("CAR_WHEEL_LF", "WheelLF", "WheelOptionsLF"),
        ("CAR_WHEEL_RF", "WheelRF", "WheelOptionsRF"),
        ("CAR_WHEEL_LB", "WheelLB", "WheelOptionsLB"),
        ("CAR_WHEEL_RB", "WheelRB", "WheelOptionsRB"),
    ];
    let (w, s, o) = NAMES[i];
    let num = |l: &Lsp, path: &[&str], key: &str| -> Result<f64, String> {
        l.get(path, key)?.split_whitespace().next().and_then(|t| t.parse().ok()).ok_or_else(|| key.to_owned())
    };
    let vec3 = |l: &Lsp, path: &[&str], key: &str| -> Result<V3, String> {
        let v: Vec<f64> = l.get(path, key)?.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        V3::try_from(v).map_err(|_| key.to_owned())
    };
    let wp = [w];
    let slot = num(setup, &[s], "TopMountSlot")? as u32;
    Ok(WheelGeometry {
        side: if i.is_multiple_of(2) { 1.0 } else { -1.0 },
        drive_axle_joint_pos: vec3(tarmac, &wp, "vecDriveAxleJointPos_VF")?,
        drive_axle_mount_offset: num(tarmac, &wp, "DriveAxleMountOffset")?,
        steering_axis: vec3(tarmac, &wp, "vecSteeringAxis_VF")?,
        wishbone_length: num(tarmac, &wp, "WishboneLength")?,
        joint_mount: vec3(tarmac, &wp, "vecJointMount_VF")?,
        joint_axis: vec3(tarmac, &wp, "vecJointAxis_VF")?,
        steering_mount: vec3(tarmac, &wp, "vecSteeringMount_VF")?,
        strut_rod_mount: vec3(tarmac, &wp, "vecStrutRodMount_SF")?,
        strut_hub_point: vec3(tarmac, &wp, "vecStrutHubPoint_SF")?,
        strut_hub_axis: vec3(tarmac, &wp, "vecStrutHubAxis_SF")?,
        strut_dim_x: num(tarmac, &wp, "StrutDimX")?,
        strut_dim_z: num(tarmac, &wp, "StrutDimZ")?,
        wishbone_sign: num(tarmac, &wp, "WishboneSign")?,
        steering_sign: num(tarmac, &wp, "SteeringSign")?,
        pos_offset: [0.0; 3],
        top_mount_deform_up_axis: [0.0, 0.0, 1.0],
        top_mount_deform_side_axis: [0.0; 3],
        top_mount_max_deform_side: 0.05,
        top_mount_max_deform_up: 0.05,
        top_mount_slot: slot,
        steering_rod_length: num(setup, &[s], "SteeringRodLength")?,
        strut_platform_height: num(setup, &[s], "StrutPlatformHeight")?,
        wheel_axis_inclination: num(setup, &[s], "WheelAxisInclination")?,
        top_mount: vec3(opts, &[o], &format!("vecTopMount{slot:02}"))?,
        hub_offset: num(tarmac, &[w, "Tyre"], "HubOffset_NGP")?,
        static_travel: 0.0,
        fit: Default::default(),
    })
}

/// The strut travel at which the pack's spring `damper` (a `SpringDamper<xx>` block of its setup) carries `load` N of
/// wheel load on geometry `g`: NGP's spring force `rate x (free - (travel - helper_min))` (the helper spring in series
/// below its span) against the load over the wheel's rise per metre of travel.
pub fn rest_travel(g: &WheelGeometry, setup: &Lsp, damper: &str, load: f64) -> Result<f64, String> {
    let num = |key: &str| -> Result<f64, String> {
        setup.get(&[damper], key)?.split_whitespace().next().and_then(|t| t.parse().ok()).ok_or_else(|| key.to_owned())
    };
    let (k, free, hmin, hl, hr) = (
        num("SpringStiffness")?,
        num("SpringLength")?,
        num("HelperSpringMinLength")?,
        num("HelperSpringLength")?,
        num("HelperSpringStiffness")?,
    );
    let spring = |t: f64| {
        let s = (free - (t - hmin)) * k;
        if (hl - hmin) * hr <= s {
            s
        } else {
            k * hr / (k + hr) * ((hl + free) - t)
        }
    };
    for n in 0..1000 {
        let t = -0.1 + 0.001 * n as f64;
        let dz = (pose(g, t + 1e-4, 0.0).wheel_centre[2] - pose(g, t - 1e-4, 0.0).wheel_centre[2]) / 2e-4;
        if spring(t) <= load * -dz {
            return Ok(t);
        }
    }
    Err(format!("{damper}: no rest travel under {load:.0} N"))
}

/// States where the hardpoints of each double wishbone or multilink axle are in the car's frame
/// ([`rbr_car_spec::parts::AxleGeometry::hardpoints_origin`]), for a car with a pack that does not say. Both frames stand
/// on the rear axle's centre line, so only the height is the pack's: the fill rests every axle, fitted or kept from its
/// reference, at [`Params::static_travel`], where the pack's wheel centre is at the height of the hardpoints'. (A kept axle
/// may have the reference's track and place.) The hardpoints' wheels are straight at rest, so an axle with no static toe
/// of its own gets that one.
pub fn place_hardpoints(car: &mut Car) -> Result<(), String> {
    let unplaced = |car: &Car, a: usize| {
        let g = &car.axle_geometry[a];
        g.hardpoints_origin.is_none()
            && match g.kind {
                Some(SuspensionKind::DoubleWishbone) => g.hardpoints.is_some_and(|h| h.upper.is_some()),
                Some(SuspensionKind::MultiLink) => g.wheel_links.is_some(),
                _ => false,
            }
    };
    if !car.namespaces.contains_key(crate::NAMESPACE) || !(0..2).any(|a| unplaced(car, a)) {
        return Ok(());
    }
    let files = crate::export(car)?;
    let lsp = |name: &str| {
        let file = files.iter().find(|f| f.name.eq_ignore_ascii_case(name)).ok_or(format!("the pack has no {name}"))?;
        Ok::<_, String>(Lsp::new(String::from_utf8_lossy(&file.bytes).into_owned()))
    };
    let (tarmac, setup, opts) = (lsp("tarmac.lsp")?, lsp("setups/d_tarmac.lsp")?, lsp("r_tarmac.lsp")?);
    for (a, name) in ["front", "rear"].into_iter().enumerate() {
        let Some(radius) = car.tyres[a].radius.or(car.tyre_radius).filter(|_| unplaced(car, a)) else { continue };
        let wheel = from_pack(&tarmac, &setup, &opts, 2 * a)?;
        let [_, _, up] = pose(&wheel, Params::default().static_travel, 0.0).wheel_centre;
        car.axle_geometry[a].hardpoints_origin = Some([0.0, 0.0, up - radius]);
        let rule = "the height of the pack's wheel centre at the travel the fill rests it at, less the hardpoints'";
        car.provenance.insert(format!("axle_geometry.{name}.hardpoints_origin"), Source::Derived(rule.into()));
        if car.axles[a].static_toe_deg.is_none() {
            car.axles[a].static_toe_deg = Some(0.0);
            let rule = "the hardpoints' wheels are straight at rest";
            car.provenance.insert(format!("axles.{name}.static_toe_deg"), Source::Derived(rule.into()));
        }
    }
    Ok(())
}

/// The two wheels (left, right) of one axle, the right the left's mirror, with the wheel centres `height` over the car's
/// height 0 at rest ([`stance`]). `rear` puts the axle at `y = 0` (the front at `-wheelbase`).
pub fn axle_geometry(
    car: &Car,
    rear: bool,
    params: &Params,
    height: Option<f64>,
) -> Result<[WheelGeometry; 2], String> {
    let name = ["front", "rear"][usize::from(rear)];
    let geo = &car.axle_geometry[usize::from(rear)];
    let kind_name = geo.kind_name.clone().unwrap_or_else(|| format!("{:?}", geo.kind));
    let rest = axle_rest(car, rear, params, height)
        .ok_or_else(|| format!("the {name} axle is a {kind_name} suspension the core does not state the points of"))?;
    corner(&rest, !rear, params).map_err(|e| format!("{name} axle: {e}"))
}

/// How far the keys' wheel is from the car's rigid-body linkage over the travel [`FIT_BUMPS`]: the largest differences in
/// camber and toe (degrees) and half-track (mm), and the wheel centre's miss at rest (m).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FitError {
    pub camber_deg: f64,
    pub toe_deg: f64,
    pub track_mm: f64,
    /// The difference in steering gain (degrees of wheel angle per mm of the rack's travel).
    pub steer_deg_per_mm: f64,
    /// The strut's travel against the wheel's: the spring rates are the wheel's, so the travel must follow the wheel
    /// 1:1 (mm of the largest difference).
    pub travel_mm: f64,
    pub rest_miss: f64,
}

/// The wheel-centre heights (m from rest) the strut is fitted at and checked at.
pub const FIT_BUMPS: [f64; 5] = [-0.08, -0.04, 0.0, 0.04, 0.08];

/// The heights the strut is fitted at too: the ends of its travel, which only a hard landing or a wheel in the air
/// reaches. A strut fitted without them can turn the wheel far or stop short of it there.
const FAR_BUMPS: [f64; 4] = [-0.15, -0.12, 0.12, 0.15];

/// What the rigid-body linkage does at each of `bumps`: wheel centre and axle.
fn truth(rest: &Rest, bumps: &[f64]) -> Vec<(V3, V3)> {
    bumps.iter().filter_map(|&d| solve(rest, d)).collect()
}

/// The linkage's steering gain at rest as [`steering_gain`] measures the keys': degrees to the left per metre of the rack's travel
/// toward the left, `None` if the linkage does not solve.
fn truth_gain(rest: &Rest, side: f64) -> Option<f64> {
    let yaw = |dx: f64| {
        let mut r = rest.clone();
        r.rack_end[0] += dx;
        solve(&r, 0.0).map(|(_, w)| libm::asin(w[1]).to_degrees() * side)
    };
    Some((yaw(0.001)? - yaw(-0.001)?) / 0.002)
}

/// The keys' pose with the wheel centre at height `z`: the wheel rises about 1 m per m of strut travel, so Newton's method
/// with that slope and a secant refinement.
fn pose_at_height(g: &WheelGeometry, z: f64) -> (f64, Pose) {
    let h = |t: f64| pose(g, t, 0.0).wheel_centre[2] - z;
    let (mut t0, mut t1) = (g.static_travel, g.static_travel - h(g.static_travel));
    let (mut h0, mut h1) = (h(t0), h(t1));
    for _ in 0..8 {
        if (h1 - h0).abs() < 1e-15 || h1.abs() < 1e-10 {
            break;
        }
        let t2 = t1 - h1 * (t1 - t0) / (h1 - h0);
        (t0, h0) = (t1, h1);
        t1 = t2;
        h1 = h(t1);
    }
    (t1, pose(g, t1, 0.0))
}

/// The keys against the linkage solved at `bumps`.
pub fn fit_error(g: &WheelGeometry, rest: &Rest) -> FitError {
    let mut e = FitError {
        rest_miss: len(sub(pose(g, g.static_travel, 0.0).wheel_centre, rest.wheel_centre)),
        ..Default::default()
    };
    for (c, w) in truth(rest, &FIT_BUMPS) {
        let (t, p) = pose_at_height(g, c[2]);
        e.travel_mm = e.travel_mm.max(1000.0 * (g.static_travel - t - (c[2] - rest.wheel_centre[2])).abs());
        e.camber_deg = e.camber_deg.max((p.camber_deg() - -libm::asin(w[2]).to_degrees()).abs());
        e.toe_deg = e.toe_deg.max((p.toe_out_deg() - libm::asin(w[1]).to_degrees()).abs());
        e.track_mm = e.track_mm.max(1000.0 * (p.wheel_centre[0].abs() - c[0].abs()).abs());
    }
    if let Some(t) = truth_gain(rest, g.side) {
        e.steer_deg_per_mm = (steering_gain(g) - t).abs() / 1000.0;
    }
    e
}

/// The strut and lower arm NGP's keys are written from, on the left wheel at rest: the wishbone's hinge (a point and a unit
/// direction) and tip, the slide axis (a unit direction up the knuckle) and the top mount.
#[derive(Clone, Copy, Debug)]
struct Strut {
    joint: V3,
    hinge: V3,
    tip: V3,
    axis: V3,
    top: V3,
}

impl Strut {
    fn mirrored(&self) -> Strut {
        // The hinge turns the other way across the car: as an axis it is the mirror's reverse, `build` signs it.
        let Strut { joint, hinge, tip, axis, top } = *self;
        Strut {
            joint: across_car(joint),
            hinge: across_car(hinge),
            tip: across_car(tip),
            axis: across_car(axis),
            top: across_car(top),
        }
    }
}

/// The keys of one wheel on `strut`.
fn build(rest: &Rest, side: f64, params: &Params, strut: &Strut) -> Result<WheelGeometry, String> {
    let Strut { joint: joint_mount, tip, axis: strut_axis, top: top_mount, .. } = *strut;
    let centre = rest.wheel_centre;
    // The hinge points forward (-y), as in every pack of the corpus.
    let axis = if strut.hinge[1] > 0.0 { mul(strut.hinge, -1.0) } else { strut.hinge };
    let wishbone_length = len(sub(tip, joint_mount));
    if strut_axis[2] < 0.3 {
        return Err("the strut axis is not upward".into());
    }
    // The strut frame, as the packs have it: `x` across the strut toward the wheel, in the plane of the axle (which NGP
    // keeps in the frame's x-z plane), so the top mount, inboard of the slide axis, is at a negative `StrutDimX`.
    let d = sub(top_mount, tip);
    let along_axis = dot(d, strut_axis);
    let x_sf = unit(across(rest.axle, strut_axis));
    let dim_x = dot(d, x_sf);
    let y_sf = cross(strut_axis, x_sf);
    let in_sf = |p: V3| {
        let v = sub(p, tip);
        [dot(v, x_sf), dot(v, y_sf), dot(v, strut_axis)]
    };
    // The hub point: the wheel centre moved `+hub_offset` along the axle (the pose takes it back).
    let hub = add(centre, mul(rest.axle, params.hub_offset));
    let axle_in_sf = in_sf(add(tip, rest.axle));
    let radial = across(sub(top_mount, joint_mount), axis);
    let wishbone_sign = {
        let s = dot(sub(tip, joint_mount), cross(axis, unit(radial)));
        if s.abs() > 1e-6 {
            s.signum()
        } else {
            -side
        }
    };
    let mut g = WheelGeometry {
        side,
        drive_axle_joint_pos: [side * 0.3, centre[1], centre[2] - 0.02],
        drive_axle_mount_offset: -0.05,
        steering_axis: [1.0, 0.0, 0.0],
        wishbone_length,
        joint_mount,
        joint_axis: axis,
        steering_mount: rest.rack_end,
        strut_rod_mount: in_sf(rest.rod_outer),
        strut_hub_point: in_sf(hub),
        strut_hub_axis: [1.0, 0.0, 0.0],
        strut_dim_x: dim_x,
        strut_dim_z: along_axis - params.static_travel - params.platform_height,
        wishbone_sign,
        steering_sign: 1.0,
        pos_offset: [0.0; 3],
        top_mount_deform_up_axis: [0.0, 0.0, 1.0],
        top_mount_deform_side_axis: [-side, 0.0, 0.0],
        top_mount_max_deform_side: 0.05,
        top_mount_max_deform_up: 0.05,
        top_mount_slot: 0,
        steering_rod_length: len(sub(rest.rod_outer, rest.rack_end)),
        strut_platform_height: params.platform_height,
        wheel_axis_inclination: libm::atan2(axle_in_sf[2], axle_in_sf[0]),
        top_mount,
        hub_offset: params.hub_offset,
        static_travel: params.static_travel,
        fit: FitError::default(),
    };
    // The steering rod closes two ways; the sign that puts the knuckle's x where the points have it.
    g.steering_sign = [1.0, -1.0]
        .into_iter()
        .map(|s| {
            g.steering_sign = s;
            (dot(pose(&g, params.static_travel, 0.0).knuckle[0], x_sf), s)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(1.0, |b| b.1);
    let miss = len(sub(pose(&g, params.static_travel, 0.0).wheel_centre, centre));
    if miss.is_nan() || miss >= 1e-3 {
        return Err(format!("the keys miss the wheel centre by {miss:.4} m at rest (the linkage does not close)"));
    }
    Ok(g)
}

/// What the strut is free in beyond the wheel's first-order motion ([`strut_for`]).
#[derive(Clone, Copy, Debug)]
struct Reach {
    /// How far down the steering line the wishbone's tip is from the top mount, m: the strut's length at rest.
    strut: f64,
    /// The wishbone's length, m.
    wishbone: f64,
}

/// Where `p`, fixed to the wheel's carrier at rest, is with the wheel at `(centre, axle)`. The carrier's turn about the axle
/// is left out: it changes neither camber nor toe, and a short trailing arm's would swing a point under the wheel far
/// along the car.
fn carried(rest: &Rest, (centre, axle): (V3, V3), p: V3) -> V3 {
    let v = sub(p, rest.wheel_centre);
    // The shortest turn from the rest axle to this one.
    let turn = cross(rest.axle, axle);
    let once = cross(turn, v);
    add(centre, add(v, add(once, mul(cross(turn, once), 1.0 / (1.0 + dot(rest.axle, axle))))))
}

/// The strut that carries the left wheel as its linkage does near rest, whatever the linkage: NGP's points are only
/// numbers, so they go where the first-order motion is the wheel's own. The top mount is the knuckle's point that slides
/// along the slide axis, so with the slide axis along that point's own path the knuckle turns as it does on the linkage.
/// At the ground, on the line the wheel steers about (an unsteered wheel's: under its patch), that path is the contact
/// patch's, which makes the axis the way NGP's tyre force loads the strut, too (`notes/physics.md` "Force path"). The tip
/// is further down the same line, the wishbone across the way the linkage moves it.
fn strut_for(rest: &Rest, steered: bool, params: &Params, reach: Reach) -> Result<Strut, String> {
    const STEP: f64 = 0.001;
    const ARC: f64 = 0.05;
    let at = |dz: f64, p: V3| {
        solve(rest, dz).map(|wheel| carried(rest, wheel, p)).ok_or("the linkage does not move over the wheel's travel")
    };
    let path = |p: V3| -> Result<V3, String> {
        let d = sub(at(STEP, p)?, at(-STEP, p)?);
        Ok(mul(d, 1.0 / d[2]))
    };
    let (top, axis, line) = if steered {
        let kingpin = match (rest.upper, rest.strut) {
            (Some((_, joint)), _) => sub(joint, rest.lower_joint),
            (_, Some((top, _))) => sub(top, rest.lower_joint),
            _ => return Err("nothing to steer about".into()),
        };
        if len(kingpin) < 0.05 || kingpin[2] < 0.5 * len(kingpin) {
            return Err("the upper ball joint is not above the lower one".into());
        }
        let line = unit(kingpin);
        let top = add(rest.lower_joint, mul(line, (params.ground_z - rest.lower_joint[2]) / line[2]));
        // NGP keeps the axle, the steering line and the slide axis in one plane, so the axis leans off the line only
        // toward the wheel.
        let (want, w) = (path(top)?[0], rest.axle);
        let lean = (want * line[2] - line[0]) / (w[0] - want * w[2]);
        (top, unit(add(line, mul(w, lean))), line)
    } else {
        let down = unit(across([0.0, 0.0, -1.0], rest.axle));
        let top = add(rest.wheel_centre, mul(down, rest.wheel_centre[2] - params.ground_z));
        let axis = unit(path(top)?);
        (top, axis, axis)
    };
    let tip = sub(top, mul(line, reach.strut));
    // The circle through three of the tip's places.
    let low = at(-ARC, tip)?;
    let (ab, ac) = (sub(tip, low), sub(at(ARC, tip)?, low));
    let normal = cross(ab, ac);
    let to_centre = mul(
        add(mul(cross(normal, ab), dot(ac, ac)), mul(cross(ac, normal), dot(ab, ab))),
        1.0 / (2.0 * dot(normal, normal)),
    );
    let arm = sub(to_centre, ab);
    if !len(arm).is_finite() {
        return Err("the strut's foot moves on a straight line".into());
    }
    Ok(Strut { joint: add(tip, mul(unit(arm), reach.wishbone)), hinge: unit(normal), tip, axis, top })
}

/// The two wheels of an axle from its left one at rest: on the strut with its linkage's first-order motion
/// ([`strut_for`]), whose lengths and rod's inner end then take the camber, toe and track nearest the linkage's over
/// [`FIT_BUMPS`] and [`FAR_BUMPS`]. The rest camber and toe are the car's.
fn corner(rest: &Rest, steered: bool, params: &Params) -> Result<[WheelGeometry; 2], String> {
    let want = [truth(rest, &FIT_BUMPS), truth(rest, &FAR_BUMPS)].concat();
    let gain = steered.then(|| truth_gain(rest, 1.0)).flatten();
    // The rod's inner end from the car's, then the two lengths, m.
    let place = |x: &[f64; 5]| -> Result<(Rest, Strut), String> {
        let rack_end = add(rest.rack_end, [x[0], x[1], x[2]]);
        let reach = Reach { strut: x[3], wishbone: x[4] };
        let rod_length = len(sub(rest.rod_outer, rack_end));
        let lengths = [(reach.strut, 0.3..=1.0), (reach.wishbone, 0.2..=1.5), (rod_length, 0.2..=1.5)];
        if lengths.iter().any(|(length, range)| !range.contains(length)) {
            return Err("a length out of range".into());
        }
        let moved = Rest { rack_end, rod_length, ..rest.clone() };
        Ok((moved, strut_for(rest, steered, params, reach)?))
    };
    let cost = |x: &[f64; 5]| -> f64 {
        let Ok(g) = place(x).and_then(|(rest, strut)| build(&rest, 1.0, params, &strut)) else { return 1e9 };
        let bumps = want.iter().map(|(centre, axle)| {
            let (t, p) = pose_at_height(&g, centre[2]);
            let rise = centre[2] - rest.wheel_centre[2];
            let camber = p.camber_deg() + libm::asin(axle[2]).to_degrees();
            // Toe is slip angle: it counts double, track and travel a degree per 5 mm.
            let toe = 2.0 * (p.toe_out_deg() - libm::asin(axle[1]).to_degrees());
            let track = 200.0 * (p.wheel_centre[0] - centre[0]);
            let travel = 200.0 * ((g.static_travel - t) * strut_rise(&g) - rise);
            // The wheel spends its time near rest, next to none at the travel's ends.
            let often = if rise.abs() < 0.1 { 1.0 } else { 0.1 };
            (camber * camber + toe * toe + track * track + travel * travel)
                * (0.04 / rise.abs().max(0.04)).powi(2)
                * often
        });
        // The steering's gain counts a degree per 2 %.
        bumps.sum::<f64>() + gain.map_or(0.0, |t| (50.0 * (steering_gain(&g) / t - 1.0)).powi(2))
    };
    let x = [0.35, 0.6, 0.9]
        .map(|strut| {
            let x = nelder_mead(&cost, [0.0, 0.0, 0.0, strut, 0.6], [-0.1, 0.05, 0.05, 0.05, 0.2]);
            nelder_mead(&cost, x, [-0.05, 0.02, 0.02, 0.02, 0.1])
        })
        .into_iter()
        .min_by(|a, b| cost(a).total_cmp(&cost(b)))
        .expect("three starts");
    let (moved, strut) = place(&x)?;
    let mut left = build(&moved, 1.0, params, &strut)?;
    let mut right = build(&mirrored(&moved), -1.0, params, &strut.mirrored())?;
    left.fit = fit_error(&left, rest);
    right.fit = left.fit;
    Ok([left, right])
}

/// The wheel centre's rise per metre the strut shortens, at rest.
fn strut_rise(g: &WheelGeometry) -> f64 {
    let z = |t: f64| pose(g, g.static_travel + t, 0.0).wheel_centre[2];
    (z(-1e-4) - z(1e-4)) / 2e-4
}

/// Nelder-Mead on five parameters from `start` with the initial steps `step`, a fixed number of iterations.
fn nelder_mead(f: &impl Fn(&[f64; 5]) -> f64, start: [f64; 5], step: [f64; 5]) -> [f64; 5] {
    let mut pts: Vec<([f64; 5], f64)> = vec![(start, f(&start))];
    for i in 0..5 {
        let mut p = start;
        p[i] += step[i];
        pts.push((p, f(&p)));
    }
    let comb = |a: &[f64; 5], b: &[f64; 5], t: f64| -> [f64; 5] { std::array::from_fn(|i| a[i] + t * (b[i] - a[i])) };
    for _ in 0..600 {
        pts.sort_by(|a, b| a.1.total_cmp(&b.1));
        let worst = pts[5];
        let mut centroid = [0.0; 5];
        for p in &pts[..5] {
            for (c, v) in centroid.iter_mut().zip(p.0) {
                *c += v / 5.0;
            }
        }
        let reflected = comb(&centroid, &worst.0, -1.0);
        let fr = f(&reflected);
        if fr < pts[0].1 {
            let expanded = comb(&centroid, &worst.0, -2.0);
            let fe = f(&expanded);
            pts[5] = if fe < fr { (expanded, fe) } else { (reflected, fr) };
        } else if fr < pts[4].1 {
            pts[5] = (reflected, fr);
        } else {
            let contracted = comb(&centroid, &worst.0, 0.5);
            let fc = f(&contracted);
            if fc < worst.1 {
                pts[5] = (contracted, fc);
            } else {
                let best = pts[0].0;
                for p in pts.iter_mut().skip(1) {
                    p.0 = comb(&best, &p.0, 0.5);
                    p.1 = f(&p.0);
                }
            }
        }
    }
    pts.sort_by(|a, b| a.1.total_cmp(&b.1));
    pts[0].0
}

/// One line per wheel for a report: the keys' values and the pose at rest.
pub fn describe(g: &WheelGeometry) -> String {
    let p = pose(g, g.static_travel, 0.0);
    let f = |v: V3| format!("{:+.3} {:+.3} {:+.3}", v[0], v[1], v[2]);
    format!(
        "joint {} axis {} L {:.3} sign {:+}; strut dim {:+.3} {:+.3} (+{:.3}) top {}; rod mount {} hub {} steering mount {} rod {:.4} sign {:+} incl {:+.4}; at rest centre {} camber {:+.2} toe-out {:+.2}",
        f(g.joint_mount),
        f(g.joint_axis),
        g.wishbone_length,
        g.wishbone_sign,
        g.strut_dim_x,
        g.strut_dim_z,
        g.strut_platform_height,
        f(g.top_mount),
        f(g.strut_rod_mount),
        f(g.strut_hub_point),
        f(g.steering_mount),
        g.steering_rod_length,
        g.steering_sign,
        g.wheel_axis_inclination,
        f(p.wheel_centre),
        p.camber_deg(),
        p.toe_out_deg()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A left front strut corner with made-up round numbers: the ball joint 5 cm off the strut axis, the strut leaning in
    /// at the top and back, the rack ahead of and above the knuckle.
    fn left_strut() -> Rest {
        let tip = [0.69, -2.5, 0.045];
        let base = [0.72, -2.52, 0.12];
        Rest {
            lower_pivots: [[0.36, -2.75, 0.04], [0.36, -2.25, 0.05]],
            lower_joint: tip,
            upper: None,
            strut: Some(([0.56, -2.44, 0.60], [base, [0.56, -2.44, 0.60]])),
            rack_end: [0.40, -2.62, 0.10],
            rod_outer: [0.68, -2.58, 0.09],
            rod_length: len(sub([0.68, -2.58, 0.09], [0.40, -2.62, 0.10])),
            wheel_centre: [0.74, -2.5, 0.195],
            axle: {
                let c = (-2.0f64).to_radians();
                [c.cos(), 0.0, -c.sin()]
            },
        }
    }

    fn left_of(rest: &Rest) -> WheelGeometry {
        let [left, _] = corner(rest, true, &Params::default()).unwrap();
        left
    }

    /// A left rear wheel on one arm hinged along the car's centre line, as a swing axle's.
    fn left_swing_axle() -> Rest {
        let wheel = [0.675, 0.0, 0.153];
        Rest {
            lower_pivots: [[0.09, 0.0, 0.17], [0.09, -0.5, 0.17]],
            lower_joint: wheel,
            upper: None,
            strut: None,
            rack_end: [0.20, 0.15, 0.043],
            rod_outer: [0.60, 0.15, 0.043],
            rod_length: 0.4,
            wheel_centre: wheel,
            axle: [0.9986, 0.0, -0.0523],
        }
    }

    /// The largest differences in camber and toe (degrees) and track (mm) with the wheel up to 40 mm from rest.
    fn near_rest(g: &WheelGeometry, rest: &Rest) -> [f64; 3] {
        [-0.04, -0.02, 0.02, 0.04].iter().fold([0.0; 3], |worst: [f64; 3], &dz| {
            let (centre, axle) = solve(rest, dz).unwrap();
            let (_, p) = pose_at_height(g, centre[2]);
            let off = [
                p.camber_deg() + axle[2].asin().to_degrees(),
                p.toe_out_deg() - axle[1].asin().to_degrees(),
                1000.0 * (p.wheel_centre[0] - centre[0]),
            ];
            std::array::from_fn(|i| worst[i].max(off[i].abs()))
        })
    }

    #[test]
    fn a_strut_stands_as_it_rests_and_follows_near_rest() {
        let rest = left_strut();
        let g = left_of(&rest);
        assert!(g.fit.rest_miss < 1e-9 && g.fit.steer_deg_per_mm < 0.01, "{:?}", g.fit);
        let [camber, toe, track] = near_rest(&g, &rest);
        assert!(camber < 0.25 && toe < 0.1 && track < 2.0, "{camber} {toe} {track}");
        let p = pose(&g, g.static_travel, 0.0);
        assert!((p.camber_deg() + 2.0).abs() < 1e-6 && p.toe_out_deg().abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn a_wheel_on_one_arm_is_loaded_along_its_patchs_path() {
        let rest = left_swing_axle();
        let params = Params::default();
        let [g, right] = corner(&rest, false, &params).unwrap();
        let [camber, toe, track] = near_rest(&g, &rest);
        assert!(camber < 0.25 && toe < 0.1 && track < 2.0, "{camber} {toe} {track}");
        // The patch turns about the hinge with the wheel: its path is square to the line from the hinge.
        let patch = [rest.wheel_centre[0], params.ground_z];
        let arm = [patch[0] - rest.lower_pivots[0][0], patch[1] - rest.lower_pivots[0][2]];
        let [left_slide, right_slide] = [&g, &right].map(|g| pose(g, g.static_travel, 0.0).knuckle[2]);
        assert!((left_slide[0] / left_slide[2] + arm[1] / arm[0]).abs() < 0.03, "{left_slide:?}");
        assert!((left_slide[0] + right_slide[0]).abs() < 1e-9);
    }

    /// Level arms along the car and a level Panhard rod: the axle leans about the rod's height, a wheel going up alone by
    /// its rise over the track, and neither steers nor pitches.
    #[test]
    fn a_live_axles_wheel_goes_up_as_it_does_alone() {
        use rbr_car_spec::parts::AxleLink;
        let link = |body, axle| AxleLink { body, axle };
        let mut car = Car::new("t");
        car.tyre_radius = Some(0.3);
        car.axle_geometry[1].kind = Some(SuspensionKind::LiveAxle);
        car.axle_geometry[1].track = Some(1.4);
        car.axle_geometry[1].hardpoints_origin = Some([0.0; 3]);
        car.axle_geometry[1].axle_links = vec![
            link([0.6, 0.5, 0.25], [0.0, 0.5, 0.25]),
            link([0.6, -0.5, 0.25], [0.0, -0.5, 0.25]),
            link([0.4, 0.4, 0.45], [0.0, 0.4, 0.45]),
            link([0.4, -0.4, 0.45], [0.0, -0.4, 0.45]),
            link([-0.1, 0.5, 0.35], [-0.1, -0.5, 0.35]),
        ];
        let params = Params::default();
        let rest = axle_rest(&car, true, &params, None).unwrap();
        let patch = [0.7, 0.0, params.ground_z];
        let (up, down) = (solve(&rest, 0.001).unwrap(), solve(&rest, -0.001).unwrap());
        let across = (carried(&rest, up, patch)[0] - carried(&rest, down, patch)[0]) / 0.002;
        let lean = (down.1[2] - up.1[2]) / 0.002;
        assert!((lean.abs() - 1.0 / 1.4).abs() < 1e-4 && (across - 0.35 / 1.4).abs() < 1e-4, "{lean} {across}");
        assert!((up.1[1] - down.1[1]).abs() < 1e-9 && (up.0[1] - down.0[1]).abs() < 1e-9);
        let [camber, toe, track] = near_rest(&corner(&rest, false, &params).unwrap()[0], &rest);
        assert!(camber < 0.25 && toe < 0.1 && track < 2.0, "{camber} {toe} {track}");
    }

    #[test]
    fn a_wheel_keeps_moving_with_the_strut_to_the_ends_of_its_travel() {
        let params = Params::default();
        for (rest, steered) in [(left_strut(), true), (left_swing_axle(), false)] {
            let [g, _] = corner(&rest, steered, &params).unwrap();
            // The bump stop's end and the droop stop's (the packs' 0.32).
            for t in [0.02, 0.32] {
                let rise = pose(&g, t - 0.005, 0.0).wheel_centre[2] - pose(&g, t + 0.005, 0.0).wheel_centre[2];
                assert!((0.6..1.4).contains(&(rise / 0.01)), "{rise} at {t}");
            }
            for (centre, axle) in truth(&rest, &FAR_BUMPS) {
                let toe = pose_at_height(&g, centre[2]).1.toe_out_deg() - axle[1].asin().to_degrees();
                assert!(toe.abs() < 5.0, "toe {toe} off at {}", centre[2]);
            }
        }
    }

    #[test]
    fn the_right_wheel_is_the_left_mirrored_with_the_signs_flipped() {
        let [gl, gr] = corner(&left_strut(), true, &Params::default()).unwrap();
        assert_eq!((gl.wishbone_sign, gr.wishbone_sign), (-1.0, 1.0));
        assert_eq!(gl.steering_sign, -gr.steering_sign);
        for t in [0.09, 0.17, 0.25] {
            let (a, b) = (pose(&gl, t, 0.0), pose(&gr, t, 0.0));
            assert!((a.wheel_centre[0] + b.wheel_centre[0]).abs() < 1e-9);
            assert!((a.camber_deg() - b.camber_deg()).abs() < 1e-9);
            assert!((a.toe_out_deg() - b.toe_out_deg()).abs() < 1e-9);
        }
    }

    #[test]
    fn bump_lifts_the_wheel_and_gains_negative_camber() {
        let g = left_of(&left_strut());
        let (down, rest, up) = (pose(&g, 0.25, 0.0), pose(&g, 0.17, 0.0), pose(&g, 0.09, 0.0));
        assert!(down.wheel_centre[2] < rest.wheel_centre[2] && rest.wheel_centre[2] < up.wheel_centre[2]);
        assert!(up.camber_deg() < rest.camber_deg() && rest.camber_deg() < down.camber_deg());
    }

    #[test]
    fn a_double_wishbone_follows_its_linkage_near_rest() {
        let mut rest = left_strut();
        rest.strut = None;
        rest.upper = Some(([[0.40, -2.65, 0.36], [0.40, -2.35, 0.36]], [0.66, -2.5, 0.40]));
        let g = left_of(&rest);
        assert!(g.fit.rest_miss < 1e-9 && g.fit.camber_deg < 1.0 && g.fit.toe_deg < 1.0, "{:?}", g.fit);
        let p = pose(&g, g.static_travel, 0.0);
        assert!((p.camber_deg() + 2.0).abs() < 0.3, "{}", p.camber_deg());
    }

    #[test]
    fn the_spring_balances_the_load_at_the_travel() {
        let free = spring_free_length(3500.0, 50000.0, 0.17, 0.032);
        let force = 50000.0 * (free - (0.17 - 0.032));
        assert!((force - 3500.0).abs() < 1e-9);
    }
}
