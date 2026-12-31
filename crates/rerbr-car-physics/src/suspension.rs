//! Corners: one spring-damper element per wheel on the corner's kinematics ([`crate::kinematics`]). The element's
//! compression `q` (m, from the init pose) is the corner's coordinate: the wheel centre, its spin axis and
//! `J = d(centre)/dq` are the table's at `q` and the rack. `q` is the state of a hub of the corner's unsprung mass
//! (`car.rs` steps it against the tyre's vertical force on the ground's plane); the element's force reaches the
//! body by virtual work through the wheel's path, `F . J = F_element` for the contact force `F` (so the body's
//! normal load is what is left of the element force after the tyre's in-plane forces' share, over `n . J`). The
//! force elements are the core's strut terms: lengths along the strut from its foot (the spring's free length, the
//! helper spring's span, the stops' lengths), rates and damping per metre of element travel. The travel limits are
//! the clamp on the strut length (0.05 m past the bump stop's length, 0.02 m past full extension), the droop end
//! behind a stiff strap from the stop's length.
//!
//! A live axle's two hubs are its two ends, each half of its mass. A hub's coordinate is then its own rise, in the element's
//! metres, and the elements work at their seats on the axle ([`mix`]), so each one's force is shared by the two hubs.

use crate::kinematics::{Kinematics, Pose};
use glam::{DVec3, Mat3, Vec3};
use rerbr_car_contract::{GroundHit, WorldQuery};

/// The travel clamp margins beyond the stops, m of strut length (the solver's settings).
const TRAVEL_LOW_MARGIN: f32 = 0.05;
const TRAVEL_HIGH_MARGIN: f32 = 0.02;
/// The steepest face a wheel stands on: a hit whose normal is more than 60° from the body's up (cosine under this) is
/// a wall, a kerb's riser or an object's side, not ground the wheel's travel can carry the car on. Through the
/// virtual-work load (`element / n . J`) such a face asks for an unbounded force (RSF 504's 4.0 km hairpin: a rear
/// wheel's ray met a vertical face, n . J 0.021, a 6.2 MN load and a 26 m/s kick in one 7 ms step). The wheel hangs
/// instead; the body's contacts meet the face. The angle is a setting of ours: past any bank a car drives on (about
/// 45°), short of an upright face.
pub const MIN_GROUND_COS: f32 = 0.5;
/// The droop strap's rate along the element, N/m: stiff against the hub's mass (about 24 Hz on 45 kg, resolved by the
/// hub's substeps) and soft against a body's shocks (20 kN at the 20 mm margin). A guess: a VW Rabbit's rebound stops
/// in a simulation start at 0.18-0.51 MN/m and pass 1 within 4-12 mm (`deleys-parada-1986-rollover-vol2`, table 32).
const STRAP_RATE: f32 = 1.0e6;

/// A damper's force magnitude at speed `v` >= 0, N: the `slow` rate (N s/m) up to the `knee` speed, then the `fast`
/// rate as the slope past it, continuing from the knee's force `slow * knee` (continuous and monotone). The curve
/// NGP's `spring_damper::step` (`breakpoint + damping * v`) and AC's `Damper::getForce` both state, per direction.
fn two_slope(slow: f32, fast: f32, knee: f32, v: f32) -> f32 {
    if v > knee {
        // Equal slopes are the straight damper to the bit.
        slow * v + (fast - slow) * (v - knee)
    } else {
        slow * v
    }
}

/// What a travel at one end of an axle is `spread` of the ends' distance apart about its middle, from the travels of the
/// ends: a live axle's spring seat from its wheels at the seats' spacing over the track, and back at the inverse. The same
/// shares take a force at the seats to the wheels. At a spread of 1 it is `own`.
pub(crate) fn mix(spread: f32, own: f32, other: f32) -> f32 {
    0.5 * (1.0 + spread) * own + 0.5 * (1.0 - spread) * other
}

/// One corner's built parameters (from the core with its variant and setup applied; everything along the strut
/// unless said).
#[derive(Clone, Debug)]
pub struct Corner {
    /// The wheel's path and axes over the element travel and the rack.
    pub kin: Kinematics,
    /// Elastic motion relative to the linkage, where the spec gives bushing data.
    pub bushing: Option<crate::compliance::Motion>,
    /// +1 left, -1 right.
    pub side: f32,
    pub front: bool,
    /// The springs' spacing over the track on a live axle ([`mix`]); 1 where the element moves with its own wheel alone.
    pub spring_base: f32,
    pub spring_rate: f32,
    pub bump_damping: f32,
    pub rebound_damping: f32,
    /// The slope of the bump force over the speed past the knee, N s/m (the slow rate where the core states none).
    pub fast_bump_damping: f32,
    /// The bump knee speed, m/s; infinite for no knee.
    pub fast_bump_threshold: f32,
    /// The rebound's slope past its knee, N s/m (the slow rate where the core states none: the fallback).
    pub fast_rebound_damping: f32,
    /// The rebound knee speed, m/s; infinite for no knee.
    pub fast_rebound_threshold: f32,
    /// The main spring's free strut length relative to the rest length (where its force is zero), m: the
    /// core's length less the rest length below, computed at build so the corner works in the small
    /// difference, not in two long lengths.
    pub spring_zero_rel_rest: f32,
    /// The helper spring's span along the strut (its free length less its solid length), m.
    pub helper_span: f32,
    /// The helper spring's rate, N/m.
    pub helper_rate: f32,
    /// The strut length where the bump stop first touches, relative to the rest length, m.
    pub bump_stop_rel_rest: f32,
    /// The strut length at full extension (the droop stop), relative to the rest length, m.
    pub droop_stop_rel_rest: f32,
    /// The bump stop's rate, N/m (the core's effective figure per corner).
    pub bump_stop_rate: f32,
    /// The bump stop's damping in bump, N s/m, likewise.
    pub bump_stop_damping: f32,
    /// Its damping in rebound, N s/m, likewise.
    pub bump_stop_damping_rebound: f32,
    /// The strut length at the init pose: the stops' rest blend plus the setup's platform height, m from
    /// the foot. The lengths above are relative to it; it is kept here as the reference they came from.
    pub strut_length_rest: f32,
    pub unsprung_mass: f32,
    /// The fitted wheel's tread width, m (the tyre's, passed to it each step).
    pub width: f32,
    /// The fitted wheel's unloaded outer radius, m (the tyre's deflection under load places the hub, see
    /// [`probe`]'s `loaded_radius`).
    pub radius: f32,
    /// The brake's most torque at this wheel, N·m.
    pub brake_max_torque: f32,
    /// The brake disc's heat (`crate::brakes`).
    pub disc: crate::brakes::Disc,
    /// Wheel spin inertia (tyre, rim, disc), kg m².
    pub wheel_inertia: f32,
}

impl Corner {
    /// The table stays rigid. All wheel geometry reads in a step include the same mount motion.
    pub fn pose(&self, travel: f32, rack: f32) -> Pose {
        let p = self.kin.at(travel, rack);
        self.bushing.as_ref().map_or(p, |b| b.apply(p))
    }

    pub(crate) fn hub_motion(&self) -> Vec3 {
        self.bushing.as_ref().map_or(Vec3::ZERO, |b| b.velocity.translation)
    }

    /// Element travel (positive compression, from the init pose) at the droop end of the clamp.
    pub fn travel_min(&self) -> f32 {
        -(self.droop_stop_rel_rest + TRAVEL_HIGH_MARGIN)
    }

    /// Element travel at the bump end of the clamp.
    pub fn travel_max(&self) -> f32 {
        -(self.bump_stop_rel_rest - TRAVEL_LOW_MARGIN)
    }

    /// The wheel's own travel range, `[droop, bump]`: the element's, and on a live axle further, as one wheel rises and the
    /// other falls about the springs between them.
    pub fn wheel_travel(&self) -> [f32; 2] {
        let (low, high) = (self.travel_min(), self.travel_max());
        [mix(1.0 / self.spring_base, low, high), mix(1.0 / self.spring_base, high, low)]
    }

    /// The spring force along the strut, N: the main spring, or in series with the helper spring while
    /// the main spring's force is below the helper spring's span force.
    fn spring_force(&self, length_rel: f32) -> f32 {
        let main = self.spring_rate * (self.spring_zero_rel_rest - length_rel);
        let helper_span_force = self.helper_span * self.helper_rate;
        if helper_span_force <= main {
            main
        } else {
            let series = self.spring_rate + self.helper_rate;
            if series > 0.0 {
                (self.spring_rate * self.helper_rate / series)
                    * ((self.spring_zero_rel_rest + self.helper_span) - length_rel)
            } else {
                0.0
            }
        }
    }

    /// Whether the helper spring is in series with the main spring at element travel `q` (positive compression): the
    /// main spring's force is still under the helper's span force, as [`Corner::static_force`] reads it.
    pub fn helper_engaged(&self, q: f32) -> bool {
        let main = self.spring_rate * (self.spring_zero_rel_rest + q);
        self.helper_span * self.helper_rate > main && self.spring_rate + self.helper_rate > 0.0
    }

    /// Whether the bump rubber is engaged at element travel `q` (positive compression).
    pub fn on_bump_stop(&self, q: f32) -> bool {
        -q < self.bump_stop_rel_rest
    }

    /// The spring and bump rubber along the element at compression `q`, N (no damping).
    pub fn static_force(&self, q: f32) -> f32 {
        let length_rel = -q;
        let bump_stop = if length_rel < self.bump_stop_rel_rest {
            self.bump_stop_rate * (self.bump_stop_rel_rest - length_rel)
        } else {
            0.0
        };
        self.spring_force(length_rel) + bump_stop
    }

    /// The travel where the spring and bump rubber carry `weight` (N) at the wheel with nothing moving: the car level at
    /// rest, a beam's two wheels alike.
    pub fn rest_travel(&self, weight: f32) -> f32 {
        let (mut low, mut high) = (self.travel_min(), self.travel_max());
        for _ in 0..40 {
            let q = 0.5 * (low + high);
            let rise = self.kin.at(q, if self.kin.reads_other_wheel() { q } else { 0.0 }).j.z;
            if self.static_force(q) < weight * rise {
                low = q;
            } else {
                high = q;
            }
        }
        0.5 * (low + high)
    }

    /// The damping force along the element at compression `q` and its rate `rate` (m/s, positive compressing), N:
    /// each direction's two-slope curve ([`two_slope`]), plus the bump rubber's while it is engaged.
    pub fn damping_force(&self, q: f32, rate: f32) -> f32 {
        let damper = if rate > 0.0 {
            two_slope(self.bump_damping, self.fast_bump_damping, self.fast_bump_threshold, rate)
        } else {
            -two_slope(self.rebound_damping, self.fast_rebound_damping, self.fast_rebound_threshold, -rate)
        };
        let stop_damping = if self.on_bump_stop(q) {
            if rate >= 0.0 {
                self.bump_stop_damping
            } else {
                self.bump_stop_damping_rebound
            }
        } else {
            0.0
        };
        damper + stop_damping * rate
    }

    /// What NGP's rule for the top mount reads of the strut at compression `q` and rate `rate`, N: the spring, the bump rubber
    /// and the damper's step past its knee, with the damping proper (`rate` times the slope there) of the other sign than
    /// [`Corner::damping_force`]'s: off a compressing strut's force, onto an extending one's (`wheel_step`'s `damper_sum`,
    /// `vel * damping + stops + offset`). Not a force on the mount; the rule's limits are stated in it.
    pub fn mount_load(&self, q: f32, rate: f32) -> f32 {
        let (slow, fast, knee) = if rate > 0.0 {
            (self.bump_damping, self.fast_bump_damping, self.fast_bump_threshold)
        } else {
            (self.rebound_damping, self.fast_rebound_damping, self.fast_rebound_threshold)
        };
        let slope = if rate.abs() > knee { fast } else { slow };
        let stop = match (self.on_bump_stop(q), rate >= 0.0) {
            (false, _) => 0.0,
            (true, true) => self.bump_stop_damping,
            (true, false) => self.bump_stop_damping_rebound,
        };
        self.static_force(q) + self.damping_force(q, rate) - 2.0 * (slope + stop) * rate
    }

    /// The droop stop's strap along the element at compression `q` and rate `rate`, N (zero or negative: it resists
    /// extension past the stop's length): a stiff spring-damper ([`STRAP_RATE`], half critical against the hub's
    /// mass), where the hub would otherwise reach the end of its travel with no force.
    pub fn strap_force(&self, q: f32, rate: f32) -> f32 {
        let past = -self.droop_stop_rel_rest - q;
        if past <= 0.0 {
            return 0.0;
        }
        let damping = (STRAP_RATE * self.unsprung_mass).sqrt();
        -(STRAP_RATE * past + if rate < 0.0 { -damping * rate } else { 0.0 })
    }

    /// The element's whole force (spring, bump rubber, damping, droop strap) at `q` and `rate`, N, positive resisting
    /// compression: what the hub feels from the body along its travel, and the body from the hub.
    pub fn element_force(&self, q: f32, rate: f32) -> f32 {
        self.static_force(q) + self.damping_force(q, rate) + self.strap_force(q, rate)
    }
}

/// The anti-roll bar's element forces along the strut, N, for one axle: `rate` (N per metre of
/// element-travel difference between the two sides) times the difference of the sides' element
/// travels (positive in compression). The more compressed side gains the force (the bar transfers
/// load to it, as in a corner), the other loses the same: equal and opposite, and none at equal
/// travel.
pub fn anti_roll_bar_forces(rate: f32, left_element_travel: f32, right_element_travel: f32) -> (f32, f32) {
    let force = rate * (left_element_travel - right_element_travel);
    (force, -force)
}

/// One corner's probe this step.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    /// Element travel, m from the init pose (positive compression).
    pub travel: f32,
    /// Its rate, m/s (positive compressing).
    pub rate: f32,
    /// The spring and bump rubber at the travel (no damping), N, positive resisting compression: the quasi-static force
    /// the tyre's loaded radius is asked at (the damping's rate term would make that iteration hunt).
    pub element_spring: f32,
    pub on_ground: bool,
    /// The table's read at this travel and the rack (car frame).
    pub pose: Pose,
    /// Wheel centre in the world at this travel.
    pub centre_world: Vec3,
    /// `J` in the world.
    pub j_world: Vec3,
    /// The contact point's path per metre of travel (world): `J` plus the knuckle's turn (camber and bump steer)
    /// swinging the point one loaded radius below the centre. The tyre's forces act there and its slip is
    /// measured there, so this, not `J`, carries the jacking and the scrub; its part along the normal is `J`'s.
    pub j_contact: Vec3,
    /// The ground's unit normal (world), up where there is no ground.
    pub normal: Vec3,
    /// The ground hit, where there is one.
    pub hit: Option<GroundHit>,
}

impl Probe {
    /// The normal load that holds the element force `element` (N along the element) with no force in the ground's plane:
    /// virtual work through `J`, `N n . J = element`.
    pub fn normal_load(&self, element: f32) -> f32 {
        let nj = self.normal.dot(self.j_world);
        if nj <= 1e-3 {
            return 0.0;
        }
        element / nj
    }

    /// The contact force's work per metre of travel per newton of normal load, `(n + t) . J_c` (`J_c` the contact point's
    /// path, `n . J_c = n . J`; `t` the tyre's in-plane force per newton of load): the load times it is the element
    /// force the hub's tyre force asks of the travel.
    pub fn path_ratio(&self, traction: Vec3) -> f32 {
        path_ratio(self.normal, self.j_world, self.j_contact, traction)
    }

    /// The wheel centre's velocity over the body (world), m/s, with the axle's other wheel travelling at `other_rate`.
    pub fn hub_velocity(&self, rotation: &Mat3, other_rate: f32) -> Vec3 {
        self.j_world * self.rate + *rotation * self.pose.other.j * other_rate
    }

    /// The contact point's, likewise, `loaded_radius` under the centre.
    pub fn contact_velocity(&self, rotation: &Mat3, other_rate: f32, loaded_radius: f32) -> Vec3 {
        let over = self.pose.over_other();
        self.j_contact * self.rate
            + contact_path(&over, *rotation, *rotation * over.j, self.normal, loaded_radius) * other_rate
    }
}

/// The knuckle turns the patch about the hub as the suspension moves. The hub substeps
/// project tyre force through the same path that the tyre uses for contact velocity.
pub(crate) fn contact_path(pose: &Pose, rotation: Mat3, j: Vec3, normal: Vec3, loaded_radius: f32) -> Vec3 {
    let turn = (rotation * pose.spin_axis).cross(rotation * pose.spin_rate);
    j + turn.cross(-normal * loaded_radius)
}

/// See [`Probe::path_ratio`]. Never under zero: `traction` is the last step's, which a load falling away can leave many
/// times the tyre's grip. A swing axle's outer wheel at 1.2 g is near 0.4 (its joint is high for its half axle's
/// length), and that is the jacking: a limit above it holds the car down.
pub(crate) fn path_ratio(normal: Vec3, j: Vec3, j_contact: Vec3, traction: Vec3) -> f32 {
    (normal.dot(j) + traction.dot(j_contact)).max(0.0)
}

/// Cast corner's ray for the ground under it, from a little above the most compressed centre down the body's vertical,
/// past the droop centre plus one loaded radius. A face steeper than [`MIN_GROUND_COS`] is no ground.
#[allow(clippy::too_many_arguments)]
pub fn cast(
    corner: &Corner,
    r: &Mat3,
    pos_cg: impl Into<DVec3>,
    cg_iso: Vec3,
    rack: f32,
    world: &dyn WorldQuery,
    loaded_radius: f32,
) -> Option<GroundHit> {
    let pos_cg = pos_cg.into();
    let arm = |p: Vec3| *r * (p - cg_iso);
    let up_world = *r * Vec3::Z;
    let [q_min, q_max] = corner.wheel_travel();
    let (high, low) = (arm(corner.pose(q_max, rack).centre), arm(corner.pose(q_min, rack).centre));
    let origin = high + up_world * 0.10;
    let len = 0.10 + (high - low).dot(up_world).max(0.0) + loaded_radius + 0.05;
    let down = (-up_world).to_array();
    let ray = |from: Vec3| {
        world
            .ground((pos_cg + from.as_dvec3()).as_vec3().to_array(), down, len)
            .filter(|h| Vec3::from_array(h.normal).normalize().dot(up_world) >= MIN_GROUND_COS)
    };
    ray(origin).or_else(|| {
        // The centre ray found no face: a crack between two faces or two meshes, narrower than the tyre, is not a gap
        // under it. NGP's probe casts three rays, the hub's and the carcass's two edges
        // (the hub moved along the axle by half the carcass width), and with no centre hit takes the edges' contact:
        // the mean of the two where both hit, the one where one does (`wheel::layout::probe::ground_probe`).
        let axle = *r * corner.pose(q_max, rack).spin_axis;
        let reach = axle * (0.5 * corner.width);
        let (minus, plus) = (ray(origin - reach), ray(origin + reach));
        let mean = |a: GroundHit, b: GroundHit| {
            let mid = |k: usize| 0.5 * (a.point[k] + b.point[k]);
            let n = Vec3::from_array(a.normal) + Vec3::from_array(b.normal);
            let n = if n.length() > 1e-3 { n.normalize() } else { Vec3::from_array(a.normal) };
            GroundHit { point: [mid(0), mid(1), mid(2)], normal: n.to_array(), ..a }
        };
        match (minus, plus) {
            (Some(a), Some(b)) => Some(mean(a, b)),
            (a, b) => a.or(b),
        }
    })
}

/// The corner at element travel `travel` (rate `rate`) against `ground`: the table's read, the paths and the element's
/// force. `on_ground` says the tyre touches; the contact point is `loaded_radius` under the centre along the ground's
/// normal (the body's up where there is no ground).
#[allow(clippy::too_many_arguments)]
pub fn assemble(
    corner: &Corner,
    r: &Mat3,
    pos_cg: Vec3,
    cg_iso: Vec3,
    rack: f32,
    travel: f32,
    rate: f32,
    ground: Option<GroundHit>,
    on_ground: bool,
    loaded_radius: f32,
) -> Probe {
    let normal = match &ground {
        Some(h) if on_ground => Vec3::from_array(h.normal).normalize(),
        _ => *r * Vec3::Z,
    };
    let pose = corner.pose(travel, rack);
    let centre_world = pos_cg + *r * (pose.centre - cg_iso);
    let j_world = *r * pose.j;
    let j_contact = contact_path(&pose, *r, j_world, normal, loaded_radius);
    let element_spring = corner.static_force(travel);
    Probe {
        travel,
        rate,
        element_spring,
        on_ground,
        pose,
        centre_world,
        j_world,
        j_contact,
        normal,
        hit: if on_ground { ground } else { None },
    }
}

/// The travel where the ground holds the centre one `loaded_radius` out of its plane, geometrically (no dynamics):
/// the placement of a hub that has no state yet. `prev_travel` starts the search.
#[allow(clippy::too_many_arguments)]
pub fn solve_travel(
    corner: &Corner,
    r: &Mat3,
    pos_cg: Vec3,
    cg_iso: Vec3,
    prev_travel: f32,
    rack: f32,
    ground: Option<GroundHit>,
    loaded_radius: f32,
) -> Option<f32> {
    let h = ground?;
    let [q_min, q_max] = corner.wheel_travel();
    let n = Vec3::from_array(h.normal).normalize();
    let point = Vec3::from_array(h.point);
    let g = |q: f32| {
        let pose = corner.pose(q, rack);
        let c = pos_cg + *r * (pose.centre - cg_iso);
        (n.dot(c - point) - loaded_radius, n.dot(*r * pose.j))
    };
    if g(q_min).0 > 0.0 {
        return None;
    }
    if g(q_max).0 < 0.0 {
        return Some(q_max);
    }
    let mut q = prev_travel.clamp(q_min, q_max);
    for _ in 0..6 {
        let (v, d) = g(q);
        if d <= 1e-3 {
            break;
        }
        let next = (q - v / d).clamp(q_min, q_max);
        let done = (next - q).abs() < 1e-7;
        q = next;
        if done {
            break;
        }
    }
    Some(q)
}

#[cfg(test)]
mod tests {
    use super::{anti_roll_bar_forces, contact_path, path_ratio, two_slope};
    use crate::kinematics::{ArmPoints, Kinematics};
    use glam::{DVec3, Mat3, Vec3};

    /// A half axle `length` long whose joint stands `height` over the ground lifts the car by `height / length` of its
    /// outer wheel's side force, however near that comes to the wheel's load.
    #[test]
    fn a_swing_axle_jacks_by_its_joints_height_over_its_length_up_to_the_grip_of_the_tyre() {
        let (height, length, radius) = (0.29, 0.58, 0.29);
        let k = Kinematics::swing_axle(
            ArmPoints {
                pivot: DVec3::new(0.0, 0.1, height),
                axis: DVec3::X,
                centre: DVec3::new(0.0, 0.1 + length, radius),
                spin_axis: DVec3::Y,
            },
            (-0.05, 0.05),
        )
        .unwrap();
        let pose = k.at(0.0, 0.0);
        let path = contact_path(&pose, Mat3::IDENTITY, pose.j, Vec3::Z, radius as f32);
        for mu in [0.4f32, 0.8, 1.0, 1.2, 1.5] {
            let want = pose.j.z * (1.0 - mu * (height / length) as f32);
            let got = path_ratio(Vec3::Z, pose.j, path, -mu * Vec3::Y);
            assert!((got - want).abs() < 1e-3, "side force {mu} of the load: {got}, by the joint's height {want}");
        }
        assert_eq!(path_ratio(Vec3::Z, pose.j, path, -5.0 * Vec3::Y), 0.0);
    }

    #[test]
    fn the_damper_curve_is_continuous_at_the_knee_and_monotone() {
        let (slow, fast, knee) = (3000.0, 1200.0, 0.1);
        assert_eq!(two_slope(slow, fast, knee, 0.05), 150.0);
        let below = two_slope(slow, fast, knee, knee);
        let above = two_slope(slow, fast, knee, knee + 1e-6);
        assert!((above - below).abs() < 1e-2, "{below} {above}");
        assert!((two_slope(slow, fast, knee, 0.3) - (300.0 + 240.0)).abs() < 1e-3);
        let samples: Vec<f32> = (0..400).map(|i| two_slope(slow, fast, knee, i as f32 * 0.005)).collect();
        assert!(samples.windows(2).all(|w| w[1] >= w[0]));
        // No knee: the slow rate throughout.
        assert_eq!(two_slope(slow, fast, f32::INFINITY, 5.0), 15000.0);
    }

    #[test]
    fn the_anti_roll_bar_is_silent_at_equal_travel() {
        assert_eq!(anti_roll_bar_forces(20000.0, 0.03, 0.03), (0.0, 0.0));
        assert_eq!(anti_roll_bar_forces(20000.0, 0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn the_anti_roll_bar_splits_a_difference_equal_and_opposite() {
        // 20000 N/m over a 0.02 m element-travel difference: 400 N to the more compressed side,
        // taken from the other.
        let (l, r) = anti_roll_bar_forces(20000.0, 0.05, 0.03);
        assert!((l - 400.0).abs() < 1e-3 && (r + 400.0).abs() < 1e-3 && (l + r).abs() < 1e-6, "{l} {r}");
        let (l, r) = anti_roll_bar_forces(20000.0, 0.03, 0.05);
        assert!((l + 400.0).abs() < 1e-3 && (r - 400.0).abs() < 1e-3 && (l + r).abs() < 1e-6, "{l} {r}");
        assert_eq!(anti_roll_bar_forces(0.0, 0.05, 0.03), (0.0, 0.0));
    }
}
