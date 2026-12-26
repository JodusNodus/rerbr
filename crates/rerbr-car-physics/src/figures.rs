//! The engineering figures of a built car at rest (`notes/physical-setup.md`, gap 6): what a setup page shows beside
//! its values, read from the model's own built values (the corners, kinematics, bars, brakes and gears the physics
//! runs), not from the spec's raw numbers, so a figure is what the car will do. [`figures`] stands the car on a flat
//! plane ([`support::settle_rolled`]) and reads it; nothing is fitted and nothing steps the car after the settle.
//!
//! Left and right of an axle are averaged where the car differs by side (the loads differ a little with the rest
//! attitude; the springs, bars and tracks are the same by build). Textbook relations: wheel rate `k / J^2` through the
//! installation ratio (Milliken & Milliken, *Race Car Vehicle Dynamics*, ch. 16), ride rate as the wheel rate in series
//! with the tyre's rate and the ride frequency `sqrt(K_ride / m_sprung) / 2 pi` (Milliken ch. 16; Gillespie,
//! *Fundamentals of Vehicle Dynamics*, ch. 8), roll stiffness of springs and bars `K_phi = k_w t^2 / 2` and
//! `k_bar t^2` (Milliken ch. 18; Gillespie ch. 8), the ideal brake force split `F_xf / F = w_f + a h / L` (Gillespie
//! ch. 3; Milliken ch. 16), the static stability factor `T / (2 h)` (NHTSA's NCAP rollover rating).
//!
//! Modelling choices, stated where they bind:
//! - The element's force is not linear (the helper spring in series, the bump rubber, the corner's travel along the
//!   linkage): the wheel rate is the slope of [`Corner::static_force`] at the rest travel over `J^2` (`J` the wheel
//!   centre's rise per metre of element travel at rest), a central difference over 2 mm of travel. At a kink (the helper
//!   dropping out exactly at rest) it is the mean of the two slopes. The flags `helper_engaged` and `bump_stop_engaged`
//!   say whether those terms are in the rate.
//! - The tyre's rate is its vertical force's slope at the corner's static load ([`Car::tyre_vertical_stiffness`]).
//! - A twist beam's torsional stiffness is built into the axle's bar ([`Car::anti_roll_bar`]); the figures do not
//!   split them, so `roll_stiffness_bar` is the bar and the beam together and `twist_beam` says which axle has one.
//! - Roll stiffness here is the springs' and the bars' alone, no tyre in series and no roll-centre geometry: the
//!   roll stiffness split (the front's share) is the one the roll couple divides by (Milliken ch. 18).
//! - The road speed at the limiter uses the tyre's unloaded outer radius, the radius the model's wheel speed is
//!   read at (`WheelRead::rim_speed`), the driven wheels' mean; no slip, no clutch.
//! - Brakes: the set share is the front's share of the built maximum torques at the pad's own friction (`Corner::
//!   brake_max_torque`, the pressure, area, radius and friction the spec states); the disc's temperature fade is not in it.
//! - The ideal share is the static load share plus the transfer `a h / L` for a deceleration of `a` g (which takes a
//!   tyre friction of `a`); it neglects aero lift, rolling resistance, the tyres' load sensitivity and anti-dive.
//! - The wheels' angles are to the road and the car's heading, with the body's rest attitude in them. The travel left is
//!   the element's, through its slope at rest (`J`): the linkage's curve over the travel is not followed.

use crate::car::Car;
use crate::defaults::GRAVITY;
use crate::support::{self, FlatPlane};
use glam::Vec3;
use rbr_car_spec::Layout;
use rerbr_car_contract::{CarPhysics, CarPose};
use std::f32::consts::TAU;

/// The decelerations the ideal brake split is given at, in g.
pub const BRAKE_DECELERATIONS_G: [f32; 3] = [0.6, 0.8, 1.0];

/// Seconds the car settles on the plane for before the read, and the parts it does so in.
const SETTLE_SECONDS: f32 = 4.0;
const SETTLE_RELEASES: usize = 16;

/// Half the central difference over the element's travel for the spring's slope, m.
const SLOPE_H: f32 = 1.0e-3;

/// One axle's figures (left and right averaged where they differ).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxleFigures {
    /// The track, m: the wheel centres' lateral distance at rest.
    pub track: f32,
    /// The wheel rate, N/m: the spring's rate at the wheel through the motion ratio at rest (`k_element / J^2`).
    pub wheel_rate: f32,
    /// The helper spring is in series with the main one at rest (on either side).
    pub helper_engaged: bool,
    /// The bump rubber is on at rest (on either side): its rate is in the wheel rate.
    pub bump_stop_engaged: bool,
    /// The corner's sprung mass, kg: its static load over g, less the corner's unsprung mass.
    pub sprung_mass: f32,
    /// The tyre's vertical rate at the static load, N/m.
    pub tyre_rate: f32,
    /// The ride rate, N/m: the wheel rate in series with the tyre's.
    pub ride_rate: f32,
    /// The ride frequency, Hz: `sqrt(ride_rate / sprung_mass) / 2 pi`.
    pub ride_frequency: f32,
    /// The springs' roll stiffness, N·m/rad: `wheel_rate * track^2 / 2`, on a live axle over the springs' spacing instead of
    /// the track.
    pub roll_stiffness_springs: f32,
    /// The anti-roll bar's roll stiffness at the wheels, N·m/rad: the bar's wheel rate (the element rate over `J^2`)
    /// times `track^2`; with the twist beam's, where the axle has one.
    pub roll_stiffness_bar: f32,
    /// The axle's roll stiffness, N·m/rad: the springs' and the bar's.
    pub roll_stiffness: f32,
    /// The axle is a twist beam: `roll_stiffness_bar` carries the beam's torsion.
    pub twist_beam: bool,
    /// The axle's most brake torque, N·m (both wheels).
    pub brake_torque: f32,
}

/// One wheel's stance at rest, angles in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelFigures {
    /// The camber to the road, negative with the top leaning in.
    pub camber: f32,
    /// The toe to the car's heading, positive toe-in.
    pub toe_in: f32,
    /// The steering axis' lean back, seen from the side (a front wheel's figure; so are the next two).
    pub caster: f32,
    /// The steering axis' lean in, seen from the front.
    pub kingpin: f32,
    /// The mechanical trail, m: how far ahead of the wheel's centre the steering axis meets the road.
    pub trail: f32,
    /// The wheel's travel up to the bump rubber, m; 0 on it.
    pub bump_travel: f32,
    /// The wheel's travel down to full extension, m.
    pub droop_travel: f32,
}

/// The car's figures at rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// Each wheel's static load, N, `[left front, right front, left rear, right rear]`.
    pub static_load: [f32; 4],
    /// The front axle's share of the total weight.
    pub front_weight_share: f32,
    /// Each wheel's stance, in the order of `static_load`.
    pub wheels: [WheelFigures; 4],
    /// The axles, `[front, rear]`.
    pub axles: [AxleFigures; 2],
    /// The front's share of the total roll stiffness.
    pub front_roll_share: f32,
    /// The whole car's centre of gravity above the ground at rest, m.
    pub cg_height: f32,
    /// The wheelbase, m: the front and rear axles' centres' distance along the car at rest.
    pub wheelbase: f32,
    /// The static stability factor: the mean track over twice the CG height.
    pub static_stability_factor: f32,
    /// The front's share of the maximum brake torque as built (the set bias).
    pub brake_front_share: f32,
    /// The ideal front share of the braking force at [`BRAKE_DECELERATIONS_G`].
    pub ideal_brake_front_share: [f32; 3],
    /// The road speed at the rev limit in each forward gear, km/h, first gear first.
    pub gear_speed_at_limit_kmh: Vec<f32>,
    /// What of the suspension the car does not run as its spec states ([`Car::unlike_stated`]).
    pub unlike_stated: Vec<String>,
}

impl Figures {
    /// The deceleration, in g, above which the set brake split puts more on the rear than the ideal one does (the rear
    /// locks first): where the ideal front share `w_f + a h / L` rises to the set share. `0` where the set share is
    /// under the static weight share (the rear leads at any braking).
    pub fn rear_locks_first_above_g(&self) -> f32 {
        ((self.brake_front_share - self.front_weight_share) * self.wheelbase / self.cg_height).max(0.0)
    }
}

/// The figures of `spec` as a physical drive builds it for `surface`: its variant and `setup` (the named setup of the
/// spec, else its default on the surface), on the catalogue's tyres for the tyre `kind` ([`crate::catalogue`]) and the
/// `realistic` engine.
pub fn of_spec(
    spec: &rbr_car_spec::car::Car,
    surface: &str,
    setup: Option<&str>,
    kind: u32,
) -> Result<Figures, String> {
    let tyres = crate::catalogue::boxes(&crate::catalogue::sized(spec, kind, surface, setup)?);
    let mut car = crate::build_with(
        spec,
        crate::BuildOptions {
            tyres,
            engine: "realistic".into(),
            variant: spec.variant_for(surface).map(str::to_owned),
            setup: setup.or_else(|| spec.default_setup_for(surface)).map(str::to_owned),
        },
    )?;
    Ok(figures(&mut car))
}

/// The figures of `car`: placed on the flat plane and settled at rest ([`SETTLE_SECONDS`]), then read. The car is left
/// at rest on the plane (its state changes: place it again after).
pub fn figures(car: &mut Car) -> Figures {
    let rest = support::settle_rolled(car, &mut FlatPlane, SETTLE_SECONDS, SETTLE_RELEASES);
    let wheels = car.wheels();
    let static_load: [f32; 4] = std::array::from_fn(|i| wheels[i].load);
    let weight: f32 = static_load.iter().sum();
    let front_weight_share = (static_load[0] + static_load[1]) / weight;

    let poses: [_; 4] = std::array::from_fn(|i| car.corner_pose(i));
    let stance = std::array::from_fn(|i| wheel(car, i, &poses[i]));
    let wheelbase = 0.5 * (poses[0].centre.x + poses[1].centre.x - poses[2].centre.x - poses[3].centre.x);
    let axles: [AxleFigures; 2] = std::array::from_fn(|a| axle(car, a, &static_load, &poses));
    let roll = axles[0].roll_stiffness + axles[1].roll_stiffness;
    let mean_track = 0.5 * (axles[0].track + axles[1].track);

    let brake_total = axles[0].brake_torque + axles[1].brake_torque;
    let ideal_brake_front_share = BRAKE_DECELERATIONS_G.map(|a| front_weight_share + a * rest.cg_height / wheelbase);

    // The driven wheels' mean unloaded radius (the radius the wheel speed is read at).
    let driven: &[usize] = match car.layout() {
        Layout::Fwd => &[0, 1],
        Layout::Rwd => &[2, 3],
        Layout::Awd => &[0, 1, 2, 3],
    };
    let radius = driven.iter().map(|&i| car.corner(i).radius).sum::<f32>() / driven.len() as f32;
    let rev_limit = car.drive().rev_limit;
    let gear_speed_at_limit_kmh =
        (1..=car.top_gear()).map(|g| rev_limit / car.gear_ratio(g).abs() * radius * 3.6).collect();

    Figures {
        static_load,
        front_weight_share,
        wheels: stance,
        axles,
        front_roll_share: axles[0].roll_stiffness / roll,
        cg_height: rest.cg_height,
        wheelbase,
        static_stability_factor: mean_track / (2.0 * rest.cg_height),
        brake_front_share: axles[0].brake_torque / brake_total,
        ideal_brake_front_share,
        gear_speed_at_limit_kmh,
        unlike_stated: car.unlike_stated().to_vec(),
    }
}

/// The stance of wheel `i` on the flat plane, from its pose in the car's ISO frame.
fn wheel(car: &Car, i: usize, pose: &crate::kinematics::Pose) -> WheelFigures {
    let body = car.pose();
    let (up, height) = (road_up(&body), body.position[2]);
    let outward = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let forward = (Vec3::X - up * up.x).normalize();
    let out = up.cross(forward) * outward;
    let (spin, axis) = (pose.spin_axis, pose.steer_axis);
    let at_road = pose.steer_point - axis * ((height + pose.steer_point.dot(up)) / axis.dot(up));
    let (corner, q, jz) = (car.corner(i), car.corner_travel(i), pose.j.z);
    WheelFigures {
        camber: -libm::asinf(spin.dot(up).clamp(-1.0, 1.0)),
        toe_in: libm::atan2f(spin.dot(forward), spin.dot(out)),
        caster: libm::atan2f(-axis.dot(forward), axis.dot(up)),
        kingpin: libm::atan2f(-axis.dot(out), axis.dot(up)),
        trail: (at_road - pose.centre).dot(forward),
        bump_travel: ((-corner.bump_stop_rel_rest - q) * jz).max(0.0),
        droop_travel: ((q + corner.droop_stop_rel_rest) * jz).max(0.0),
    }
}

/// The road's normal in the car's ISO frame (the contract's body frame is x left, y back, z up).
fn road_up(body: &CarPose) -> Vec3 {
    Vec3::new(body.rotate([0.0, -1.0, 0.0])[2], body.rotate([1.0, 0.0, 0.0])[2], body.rotate([0.0, 0.0, 1.0])[2])
}

/// The wheel rate of corner `i` at its rest travel, N/m, and whether the helper and the bump rubber are in it.
fn wheel_rate(car: &Car, i: usize, jz: f32) -> (f32, bool, bool) {
    let (corner, q) = (car.corner(i), car.corner_travel(i));
    let slope = (corner.static_force(q + SLOPE_H) - corner.static_force(q - SLOPE_H)) / (2.0 * SLOPE_H);
    (slope / (jz * jz), corner.helper_engaged(q), corner.on_bump_stop(q))
}

fn axle(car: &Car, a: usize, load: &[f32; 4], poses: &[crate::kinematics::Pose; 4]) -> AxleFigures {
    let sides = [2 * a, 2 * a + 1];
    let mean = |f: &dyn Fn(usize) -> f32| 0.5 * (f(sides[0]) + f(sides[1]));
    let rates = sides.map(|i| wheel_rate(car, i, poses[i].j.z));
    let wheel_rate = 0.5 * (rates[0].0 + rates[1].0);
    let track = (poses[sides[0]].centre.y - poses[sides[1]].centre.y).abs();
    let sprung_mass = mean(&|i| load[i] / GRAVITY - car.corner(i).unsprung_mass);
    let tyre_rate = mean(&|i| car.tyre_vertical_stiffness(i, load[i]));
    let ride_rate = wheel_rate * tyre_rate / (wheel_rate + tyre_rate);
    let jz = mean(&|i| poses[i].j.z);
    let roll_stiffness_springs = 0.5 * wheel_rate * (track * car.corner(sides[0]).spring_base).powi(2);
    let roll_stiffness_bar = car.anti_roll_bar(a) / (jz * jz) * track * track;
    AxleFigures {
        track,
        wheel_rate,
        helper_engaged: rates.iter().any(|r| r.1),
        bump_stop_engaged: rates.iter().any(|r| r.2),
        sprung_mass,
        tyre_rate,
        ride_rate,
        ride_frequency: (ride_rate / sprung_mass).sqrt() / TAU,
        roll_stiffness_springs,
        roll_stiffness_bar,
        roll_stiffness: roll_stiffness_springs + roll_stiffness_bar,
        twist_beam: car.kinematics(sides[0]).is_twist_beam(),
        brake_torque: car.corner(sides[0]).brake_max_torque + car.corner(sides[1]).brake_max_torque,
    }
}
