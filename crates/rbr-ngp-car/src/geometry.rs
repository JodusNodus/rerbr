//! An AC car's suspension points as NGP's per-wheel suspension keys.
//!
//! NGP's wheel is a MacPherson strut at all four corners: a lower wishbone that swings about a hinge axis, a strut whose
//! axis is fixed in the knuckle and whose top mount is fixed on the body, and a steering rod from the knuckle to the rack
//! (`rbr_physics::wheel::refresh`, the stages [`pose`] repeats in f64). AC's `STRUT` suspension is the same linkage: the
//! lower arm's two pivots are the hinge axis, `WBTYRE_BOTTOM` the end of the wishbone, `STRUT_CAR`/`STRUT_TYRE` the strut
//! axis, `WBCAR_STEER`/`WBTYRE_STEER` the steering rod. So a strut car converts exactly: the points at rest are
//! reproduced to rounding (`pose` at the static travel, tested). Frames and signs, with their evidence, are in
//! `notes/ac-cars.md`.
//!
//! Frames. The input is a core [`Car`]: its hardpoints are in ReRBR's frame (`x` forward from the rear axle, `y` left,
//! `z` up from the ground; AC's points, relative to the wheel centre with `x` toward the car's centre, `y` up, `z`
//! forward, are converted by the AC importer, checked against the NGP pack of the same car). NGP's vehicle frame (`_VF`)
//! has `x` lateral (left positive), `y` longitudinal (forward negative, the rear axle at 0), `z` up from an origin that
//! is not the ground (the corpus puts the ground at
//! -0.03 to -0.2 m: [`Params::ground_z`]). The strut frame (`_SF`) is the knuckle's: its origin is the wishbone's tip (the
//! lower ball joint), `z` along the strut axis (up), `x` across it toward the top mount's offset, `y = z x x`.
//!
//! Approximated: a `DoubleWishbone` axle becomes a strut whose axis is the kingpin line (lower to upper ball joint) and
//! whose top mount is the foot on that line of the instant centre of the two arms in the front view, so the two linkages
//! share their instant centre at rest (see [`axle_geometry`]). NGP has no upper arm, so the camber gain beyond the first
//! order differs.

use crate::linkage::{solve, Rest};
use crate::lsp_patch::Lsp;
use rbr_car_spec::car::{Car, Source};
use rbr_car_spec::parts::SuspensionKind;
use rbr_car_spec::Point;

pub type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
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
    /// The strut travel at which the keys reproduce AC's static pose; the spring's free length must put the car at
    /// rest there (see [`spring_free_length`]).
    pub static_travel: f64,
    /// How far these keys' wheel is from AC's linkage over +-80 mm of travel (0 for a strut that closes exactly).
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
        -self.axle[2].asin().to_degrees()
    }

    /// Toe in degrees, positive toe-out (the wheel's front points away from the car).
    pub fn toe_out_deg(&self) -> f64 {
        self.axle[1].asin().to_degrees()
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
    let s = g.strut_dim_x.hypot(dim_z);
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
    let axle = add(mul(x_axis, a.cos()), mul(z_axis, a.sin()));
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
/// helper_min + load / rate`. `load` is the force along the strut: the wheel load over the motion ratio (1.0 to 1.1 in
/// the corpus: the wheel rises about 1 m per m of travel).
pub fn spring_free_length(load: f64, rate: f64, travel: f64, helper_min: f64) -> f64 {
    travel - helper_min + load / rate
}

/// Where the spec's point `p` (its frame: `x` forward from the rear axle, `y` left for the left wheel, `z` up from the
/// ground) is in NGP's vehicle frame for a wheel on `side` (+1 left, -1 right): `x` lateral (left positive), `y`
/// longitudinal (forward negative, the rear axle at 0), `z` up with the ground at `ground_z`.
fn map_point(p: Point, side: f64, ground_z: f64) -> V3 {
    [side * p[1], -p[0], ground_z + p[2]]
}

/// The point on the line through `a` and `b` nearest `p`.
fn foot(p: V3, a: V3, dir: V3) -> V3 {
    add(a, mul(dir, dot(sub(p, a), dir)))
}

/// The front-view (x-z) intersection of the lines `p1 + t d1` and `p2 + u d2`, `None` when they are near parallel.
fn intersect_xz(p1: V3, d1: V3, p2: V3, d2: V3) -> Option<[f64; 2]> {
    let det = d1[0] * d2[2] - d1[2] * d2[0];
    if det.abs() < 1e-3 * len([d1[0], 0.0, d1[2]]) * len([d2[0], 0.0, d2[2]]) {
        return None;
    }
    let (dx, dz) = (p2[0] - p1[0], p2[2] - p1[2]);
    let t = (dx * d2[2] - dz * d2[0]) / det;
    Some([p1[0] + t * d1[0], p1[2] + t * d1[2]])
}

/// The farthest an equivalent strut's top mount is put above the lower ball joint (m) when a double wishbone's arms are
/// near parallel (an instant centre at infinity).
const MAX_EQUIVALENT_STRUT: f64 = 1.5;

/// The core's hardpoints of one wheel at rest in the vehicle frame (the wheel's axle is the static camber's). The axle
/// must have hardpoints, a track and a tyre radius (`axle_geometry` checks).
pub fn ac_rest(car: &Car, rear: bool, side: f64, params: &Params) -> Rest {
    let a = usize::from(rear);
    let geo = &car.axle_geometry[a];
    let hp = geo.hardpoints.as_ref().expect("the axle has hardpoints");
    let axle_x = if rear { 0.0 } else { car.wheelbase.expect("the car has a wheelbase") };
    let track = geo.track.expect("the axle has a track");
    let radius = car.tyres[a].radius.or(car.tyre_radius).expect("the axle has a tyre radius");
    let m = |p: Point| map_point(p, side, params.ground_z);
    let c = car.axles[a].static_camber_deg.unwrap_or(0.0).to_radians();
    Rest {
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
        wheel_centre: m([axle_x, track / 2.0, radius]),
        axle: [side * c.cos(), 0.0, -c.sin()],
    }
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

/// States where the hardpoints of each double wishbone axle are in the car's frame
/// ([`rbr_car_spec::parts::AxleGeometry::hardpoints_origin`]), for a car with a pack that does not say. The fill rests every
/// axle, fitted or kept from the reference, at [`Params::static_travel`]: the pack's wheel centre there is the
/// hardpoints' own. Their wheels are straight at rest, so an axle with no static toe of its own gets that one.
pub fn place_hardpoints(car: &mut Car) -> Result<(), String> {
    let unplaced = |car: &Car, a: usize| {
        let g = &car.axle_geometry[a];
        g.kind == Some(SuspensionKind::DoubleWishbone)
            && g.hardpoints.is_some_and(|h| h.upper.is_some())
            && g.hardpoints_origin.is_none()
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
        let radius = car.tyres[a].radius.or(car.tyre_radius);
        let (Some(track), Some(radius), Some(wheelbase)) = (car.axle_geometry[a].track, radius, car.wheelbase) else {
            continue;
        };
        if !unplaced(car, a) {
            continue;
        }
        let wheel = from_pack(&tarmac, &setup, &opts, 2 * a)?;
        let [left, back, up] = pose(&wheel, Params::default().static_travel, 0.0).wheel_centre;
        let axle_x = if a == 0 { wheelbase } else { 0.0 };
        car.axle_geometry[a].hardpoints_origin = Some([-back - axle_x, left - track / 2.0, up - radius]);
        let rule = "the pack's wheel centre at the travel the fill rests it at, less the hardpoints'";
        car.provenance.insert(format!("axle_geometry.{name}.hardpoints_origin"), Source::Derived(rule.into()));
        if car.axles[a].static_toe_deg.is_none() {
            car.axles[a].static_toe_deg = Some(0.0);
            let rule = "the hardpoints' wheels are straight at rest";
            car.provenance.insert(format!("axles.{name}.static_toe_deg"), Source::Derived(rule.into()));
        }
    }
    Ok(())
}

/// The two wheels (left, right) of one axle. `rear` puts the axle at `y = 0` (the front at `-wheelbase`).
pub fn axle_geometry(car: &Car, rear: bool, params: &Params) -> Result<[WheelGeometry; 2], String> {
    let a = usize::from(rear);
    let name = ["front", "rear"][a];
    let geo = &car.axle_geometry[a];
    let kind_name = geo.kind_name.clone().unwrap_or_else(|| format!("{:?}", geo.kind));
    if !matches!(geo.kind, Some(SuspensionKind::Strut) | Some(SuspensionKind::DoubleWishbone))
        || geo.hardpoints.is_none()
    {
        return Err(format!("the {name} axle is a {kind_name} suspension, which has no strut equivalent here"));
    }
    if geo.track.is_none() || car.tyres[a].radius.or(car.tyre_radius).is_none() || car.wheelbase.is_none() {
        return Err(format!("the {name} axle has no track, tyre radius or wheelbase recorded"));
    }
    let wheel =
        |side: f64| corner(&ac_rest(car, rear, side, params), side, params).map_err(|e| format!("{name} axle: {e}"));
    Ok([wheel(1.0)?, wheel(-1.0)?])
}

/// The four wheels in the order LF, RF, LB, RB.
pub fn wheel_geometry(car: &Car) -> Result<[WheelGeometry; 4], String> {
    wheel_geometry_with(car, &Params::default())
}

/// [`wheel_geometry`] with the free choices given.
pub fn wheel_geometry_with(car: &Car, params: &Params) -> Result<[WheelGeometry; 4], String> {
    let [lf, rf] = axle_geometry(car, false, params)?;
    let [lb, rb] = axle_geometry(car, true, params)?;
    Ok([lf, rf, lb, rb])
}

/// How far the keys' wheel is from AC's rigid-body linkage over the travel [`FIT_BUMPS`]: the largest differences in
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

/// The wheel-centre heights (m from rest) the equivalent strut is fitted at and checked at.
pub const FIT_BUMPS: [f64; 5] = [-0.08, -0.04, 0.0, 0.04, 0.08];

/// What the rigid-body linkage does at each of [`FIT_BUMPS`]: wheel centre and axle.
fn truth(rest: &Rest) -> Vec<(V3, V3)> {
    FIT_BUMPS.iter().filter_map(|&d| solve(rest, d)).collect()
}

/// AC's steering gain at rest as [`steering_gain`] measures the keys': degrees to the left per metre of the rack's travel
/// toward the left, `None` if the linkage does not solve.
fn truth_gain(rest: &Rest, side: f64) -> Option<f64> {
    let yaw = |dx: f64| {
        let mut r = rest.clone();
        r.rack_end[0] += dx;
        solve(&r, 0.0).map(|(_, w)| w[1].asin().to_degrees() * side)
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
    for (c, w) in truth(rest) {
        let (t, p) = pose_at_height(g, c[2]);
        e.travel_mm = e.travel_mm.max(1000.0 * (g.static_travel - t - (c[2] - rest.wheel_centre[2])).abs());
        e.camber_deg = e.camber_deg.max((p.camber_deg() - -w[2].asin().to_degrees()).abs());
        e.toe_deg = e.toe_deg.max((p.toe_out_deg() - w[1].asin().to_degrees()).abs());
        e.track_mm = e.track_mm.max(1000.0 * (p.wheel_centre[0].abs() - c[0].abs()).abs());
    }
    if let Some(t) = truth_gain(rest, g.side) {
        e.steer_deg_per_mm = (steering_gain(g) - t).abs() / 1000.0;
    }
    e
}

/// The keys of one wheel from the strut axis direction (up the knuckle) and the top mount.
fn build(rest: &Rest, side: f64, params: &Params, strut_axis: V3, top_mount: V3) -> Result<WheelGeometry, String> {
    let tip = rest.lower_joint;
    let centre = rest.wheel_centre;
    // The lower arm: the hinge axis through its two pivots, forward (-y) as in every pack of the corpus.
    let [pf, pr] = rest.lower_pivots;
    let mut axis = unit(sub(pf, pr));
    if axis[1] > 0.0 {
        axis = mul(axis, -1.0);
    }
    if axis[1] > -0.5 {
        return Err(format!("the lower arm's pivots are not along the car (axis {axis:.2?})"));
    }
    let joint_mount = foot(tip, pr, axis);
    let wishbone_length = len(sub(tip, joint_mount));
    if wishbone_length < 0.05 {
        return Err(format!("the lower arm is {wishbone_length:.3} m long"));
    }
    if strut_axis[2] < 0.3 {
        return Err("the strut axis is not upward".into());
    }
    // The strut frame: the tip's offset from the strut axis is its x (the top mount is at (dim_x, 0) from the tip).
    let d = sub(top_mount, tip);
    let along_axis = dot(d, strut_axis);
    let offset = across(d, strut_axis);
    let x_sf = if len(offset) > 1e-4 { unit(offset) } else { unit(across(rest.axle, strut_axis)) };
    let dim_x = if len(offset) > 1e-4 { len(offset) } else { 0.0 };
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
        wheel_axis_inclination: axle_in_sf[2].atan2(axle_in_sf[0]),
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

/// The strut axes and top mounts to start the fit from: a strut's own, or a double wishbone's at the arms' instant
/// centre (clamped to 0.15 to 1.5 m along the kingpin) and at fixed heights.
fn first_guesses(rest: &Rest) -> Result<Vec<(V3, V3)>, String> {
    let tip = rest.lower_joint;
    if let Some((top, [base, _])) = rest.strut {
        return Ok(vec![(unit(sub(top, base)), top)]);
    }
    let Some(([tf, tr], tt)) = rest.upper else { return Err("neither a strut nor an upper arm".into()) };
    let kingpin = sub(tt, tip);
    if len(kingpin) < 0.05 || kingpin[2] < 0.5 * len(kingpin) {
        return Err("the upper ball joint is not above the lower one".into());
    }
    let k = unit(kingpin);
    // The instant centre of the arms in the front view: each arm's line from the middle of its pivots to its ball
    // joint.
    let [pf, pr] = rest.lower_pivots;
    let mid_b = mul(add(pf, pr), 0.5);
    let mid_u = mul(add(tf, tr), 0.5);
    let ic = match intersect_xz(mid_b, sub(tip, mid_b), mid_u, sub(tt, mid_u)) {
        Some([x, z]) => dot(sub([x, tip[1], z], tip), k),
        None => MAX_EQUIVALENT_STRUT,
    };
    Ok([ic.clamp(0.15, MAX_EQUIVALENT_STRUT), 0.25, 0.5, 1.0].map(|s| (k, add(tip, mul(k, s)))).to_vec())
}

/// Largest rest offset (degrees) of the wheel's axle from the strut frame's x-z plane that a strut is taken as is.
const MAX_OUT_OF_PLANE_DEG: f64 = 0.25;

fn corner(rest: &Rest, side: f64, params: &Params) -> Result<WheelGeometry, String> {
    let guesses = first_guesses(rest)?;
    let want = truth(rest);
    let mut best: Option<(f64, WheelGeometry)> = None;
    for (axis0, top0) in guesses {
        let mut g = build(rest, side, params, axis0, top0)?;
        let mut err = fit_error(&g, rest);
        let exact = rest.strut.is_some() && err.camber_deg < MAX_OUT_OF_PLANE_DEG && err.toe_deg < MAX_OUT_OF_PLANE_DEG;
        if !exact {
            // The equivalent strut: move the top mount (3) and tilt the axis (2) to follow the linkage's wheel.
            let tilt = |x: &[f64; 5]| {
                let e1 = unit(cross(axis0, [0.0, 1.0, 0.0]));
                let e2 = cross(axis0, e1);
                unit(add(axis0, add(mul(e1, x[3]), mul(e2, x[4]))))
            };
            let gain = truth_gain(rest, side);
            let cost = |x: &[f64; 5]| -> f64 {
                let Ok(c) = build(rest, side, params, tilt(x), add(top0, [x[0], x[1], x[2]])) else { return 1e9 };
                // The steering's gain counts as one degree for each 0.1 deg/mm.
                let steer = gain.map_or(0.0, |t| ((steering_gain(&c) - t) / 100.0).powi(2));
                steer
                    + want
                        .iter()
                        .zip(FIT_BUMPS)
                        .map(|((wc, w), bump)| {
                            let (t, p) = pose_at_height(&c, wc[2]);
                            let tr = 200.0 * (c.static_travel - t - (wc[2] - rest.wheel_centre[2]));
                            let dc = p.camber_deg() + w[2].asin().to_degrees();
                            let dt = p.toe_out_deg() - w[1].asin().to_degrees();
                            let dx = 200.0 * (p.wheel_centre[0].abs() - wc[0].abs());
                            // The rest pose counts 25 times: the setup's camber and toe are what the car drives on.
                            (dc * dc + dt * dt + dx * dx + tr * tr) * if bump == 0.0 { 25.0 } else { 1.0 }
                        })
                        .sum::<f64>()
            };
            let x = nelder_mead(&cost, [0.0; 5], [0.03, 0.03, 0.03, 0.05, 0.05]);
            let x = nelder_mead(&cost, x, [0.01, 0.01, 0.01, 0.02, 0.02]);
            if let Ok(c) = build(rest, side, params, tilt(&x), add(top0, [x[0], x[1], x[2]])) {
                let e = fit_error(&c, rest);
                if e.camber_deg + e.toe_deg < err.camber_deg + err.toe_deg {
                    g = c;
                    err = e;
                }
            }
        }
        if !exact {
            // The rest camber is the setup's: put it where the car has it.
            trim_camber(&mut g, rest);
            err = fit_error(&g, rest);
        }
        g.fit = err;
        let score = err.camber_deg + err.toe_deg + err.track_mm / 5.0;
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, g));
        }
    }
    best.map(|b| b.1).ok_or_else(|| "no equivalent strut".into())
}

/// Moves the wheel's rest camber to the static axle's by `WheelAxisInclination`, which turns the axle in the knuckle
/// and moves nothing else.
fn trim_camber(g: &mut WheelGeometry, rest: &Rest) {
    let camber = -rest.axle[2].asin().to_degrees();
    for _ in 0..4 {
        g.wheel_axis_inclination += (pose(g, g.static_travel, 0.0).camber_deg() - camber).to_radians();
    }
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

    fn mirror(r: &Rest) -> Rest {
        let m = |p: V3| [-p[0], p[1], p[2]];
        Rest {
            lower_pivots: r.lower_pivots.map(m),
            lower_joint: m(r.lower_joint),
            upper: r.upper.map(|(p, j)| (p.map(m), m(j))),
            strut: r.strut.map(|(t, b)| (m(t), b.map(m))),
            rack_end: m(r.rack_end),
            rod_outer: m(r.rod_outer),
            rod_length: r.rod_length,
            wheel_centre: m(r.wheel_centre),
            axle: m(r.axle),
        }
    }

    #[test]
    fn a_strut_is_reproduced_at_rest_and_over_travel() {
        let rest = left_strut();
        let g = corner(&rest, 1.0, &Params::default()).unwrap();
        let e = fit_error(&g, &rest);
        assert!(e.rest_miss < 1e-9, "{e:?}");
        // The ball joint is off the axis out of the lateral plane, so the axle is out of the strut frame's plane: fitted.
        assert!(e.camber_deg < 0.2 && e.toe_deg < 0.2 && e.track_mm < 1.0 && e.steer_deg_per_mm < 0.05, "{e:?}");
        let p = pose(&g, g.static_travel, 0.0);
        assert!((p.camber_deg() + 2.0).abs() < 0.05, "{}", p.camber_deg());
    }

    #[test]
    fn the_right_wheel_is_the_left_mirrored_with_the_signs_flipped() {
        // The axis through the ball joint: exact, so the two sides are not the work of a fit.
        let mut left = left_strut();
        left.strut = Some(([0.56, -2.44, 0.60], [left.lower_joint, [0.56, -2.44, 0.60]]));
        let (gl, gr) = (
            corner(&left, 1.0, &Params::default()).unwrap(),
            corner(&mirror(&left), -1.0, &Params::default()).unwrap(),
        );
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
        let g = corner(&left_strut(), 1.0, &Params::default()).unwrap();
        let (down, rest, up) = (pose(&g, 0.25, 0.0), pose(&g, 0.17, 0.0), pose(&g, 0.09, 0.0));
        assert!(down.wheel_centre[2] < rest.wheel_centre[2] && rest.wheel_centre[2] < up.wheel_centre[2]);
        assert!(up.camber_deg() < rest.camber_deg() && rest.camber_deg() < down.camber_deg());
    }

    #[test]
    fn a_double_wishbone_follows_its_linkage_near_rest() {
        let mut rest = left_strut();
        rest.strut = None;
        rest.upper = Some(([[0.40, -2.65, 0.36], [0.40, -2.35, 0.36]], [0.66, -2.5, 0.40]));
        let g = corner(&rest, 1.0, &Params::default()).unwrap();
        assert!(g.fit.rest_miss < 1e-9 && g.fit.camber_deg < 1.0 && g.fit.toe_deg < 1.0, "{:?}", g.fit);
        let p = pose(&g, g.static_travel, 0.0);
        assert!((p.camber_deg() + 2.0).abs() < 0.3, "{}", p.camber_deg());
    }

    #[test]
    fn a_lateral_hinge_is_refused() {
        let mut rest = left_strut();
        rest.lower_pivots = [[0.2, -2.5, 0.04], [0.5, -2.5, 0.04]];
        assert!(corner(&rest, 1.0, &Params::default()).unwrap_err().contains("not along the car"));
    }

    #[test]
    fn the_spring_balances_the_load_at_the_travel() {
        let free = spring_free_length(3500.0, 50000.0, 0.17, 0.032);
        let force = 50000.0 * (free - (0.17 - 0.032));
        assert!((force - 3500.0).abs() < 1e-9);
    }
}
