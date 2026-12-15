//! Corners: one spring-damper element per wheel on the corner's kinematics ([`crate::kinematics`]). The element's
//! compression `q` (m, from the init pose) is the corner's coordinate: the wheel centre, its spin axis and
//! `J = d(centre)/dq` are the table's at `q` and the rack. The wheel is massless: `q` is where the ground holds the
//! tyre at its loaded radius, and the element's force reaches the ground by virtual work through the wheel's path,
//! `F . J = F_element` for the contact force `F` (so the normal load is what is left of the element force after the
//! tyre's in-plane forces' share, over `n . J`). The force elements are the core's strut terms: lengths along the strut
//! from its foot (the spring's free length, the helper spring's span, the stops' lengths), rates and damping per metre
//! of element travel. The travel limits are the clamp on the strut length (0.05 m past the bump stop's length, 0.02 m
//! past full extension).

use crate::kinematics::{Kinematics, Pose};
use glam::{Mat3, Vec3};
use rerbr_car_contract::{GroundHit, WorldQuery};

/// The travel clamp margins beyond the stops, m of strut length.
const TRAVEL_LOW_MARGIN: f32 = 0.05;
const TRAVEL_HIGH_MARGIN: f32 = 0.02;
/// The steepest face a wheel stands on: a hit whose normal is more than 60° from the body's up (cosine under this) is
/// a wall, a kerb's riser or an object's side, not ground the wheel's travel can carry the car on. Through the
/// virtual-work load (`element / n . J`) such a face asks for an unbounded force (RSF 504's 4.0 km hairpin: a rear
/// wheel's ray met a vertical face, n . J 0.021, a 6.2 MN load and a 26 m/s kick in one 7 ms step). The wheel hangs
/// instead; the body's contacts meet the face.
const MIN_GROUND_COS: f32 = 0.5;

/// One corner's built parameters (from the core, tarmac layered values; everything along the strut
/// unless said).
#[derive(Clone, Debug)]
pub struct Corner {
    /// The wheel's path and axes over the element travel and the rack.
    pub kin: Kinematics,
    /// +1 left, -1 right.
    pub side: f32,
    pub front: bool,
    pub spring_rate: f32,
    pub bump_damping: f32,
    pub rebound_damping: f32,
    pub fast_bump_damping: f32,
    pub fast_bump_threshold: f32,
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
    /// Wheel spin inertia (tyre, rim, disc), kg m².
    pub wheel_inertia: f32,
}

impl Corner {
    /// Element travel (positive compression, from the init pose) at the droop end of the clamp.
    pub fn travel_min(&self) -> f32 {
        -(self.droop_stop_rel_rest + TRAVEL_HIGH_MARGIN)
    }

    /// Element travel at the bump end of the clamp.
    pub fn travel_max(&self) -> f32 {
        -(self.bump_stop_rel_rest - TRAVEL_LOW_MARGIN)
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

    /// The damping force along the element at compression `q` and its rate `rate` (m/s, positive compressing), N:
    /// by direction (the fast bump stage above its threshold), plus the bump rubber's while it is engaged.
    pub fn damping_force(&self, q: f32, rate: f32) -> f32 {
        let damping = if rate > 0.0 {
            if rate > self.fast_bump_threshold && self.fast_bump_damping > 0.0 {
                self.fast_bump_damping
            } else {
                self.bump_damping
            }
        } else {
            self.rebound_damping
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
        (damping + stop_damping) * rate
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
    /// The element's force (spring, bump rubber, damping), N, positive resisting compression.
    pub element_force: f32,
    /// The spring and bump rubber alone (no damping), N: the quasi-static force the tyre's loaded radius is asked
    /// at (the damping's rate term would make that iteration hunt).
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
    /// The normal load for the element force `element` (N along the element): virtual work through `J` with the
    /// contact's whole force, `(N n + F_t) . J_c = element` (`J_c` the contact point's path, `n . J_c = n . J`). The tyre's in-plane force scales with its load, so it
    /// enters per newton of load, `F_t = N t` with `t` (`traction`, world) from the wheel's last step:
    /// `N = element / ((n + t) . J_c)`. Taking `t` rather than the last step's force keeps the load's own response
    /// in the step (a lagged force turns a step-to-step load wobble into a growing one). The denominator is kept
    /// to at least half of `n . J`, where the in-plane force would carry most of the element's.
    pub fn normal_load(&self, element: f32, traction: Vec3) -> f32 {
        if !self.on_ground {
            return 0.0;
        }
        let nj = self.normal.dot(self.j_world);
        if nj <= 1e-3 {
            return 0.0;
        }
        let den = (nj + traction.dot(self.j_contact)).max(0.5 * nj);
        (element / den).max(0.0)
    }
}

/// Probe one corner against the world. `r` is the body's rotation (ISO car frame to world), `pos_cg` the centre of
/// gravity in world, `cg_iso` the centre of gravity in the ISO car frame, `rack` the rightward rack travel and
/// `loaded_radius` the tyre's loaded radius from its last step (the unloaded radius at placement).
#[allow(clippy::too_many_arguments)]
pub fn probe(
    corner: &Corner,
    r: &Mat3,
    pos_cg: Vec3,
    cg_iso: Vec3,
    prev_travel: f32,
    rack: f32,
    dt: f32,
    world: &dyn WorldQuery,
    loaded_radius: f32,
) -> Probe {
    let world_of = |p: Vec3| pos_cg + *r * (p - cg_iso);
    let up_world = *r * Vec3::Z;
    let (q_min, q_max) = (corner.travel_min(), corner.travel_max());
    let (high, low) = (world_of(corner.kin.at(q_max, rack).centre), world_of(corner.kin.at(q_min, rack).centre));
    // Cast from a little above the most compressed centre, down the body's vertical, past the droop centre plus one
    // loaded radius.
    let origin = high + up_world * 0.10;
    let len = 0.10 + (high - low).dot(up_world).max(0.0) + loaded_radius + 0.05;
    let hit = world.ground(origin.to_array(), (-up_world).to_array(), len);
    let at = |q: f32| {
        let pose = corner.kin.at(q, rack);
        (pose, world_of(pose.centre), *r * pose.j)
    };
    let ground = hit.filter(|h| Vec3::from_array(h.normal).normalize().dot(up_world) >= MIN_GROUND_COS);
    let (travel, on_ground, normal) = match &ground {
        Some(h) => {
            let n = Vec3::from_array(h.normal).normalize();
            let point = Vec3::from_array(h.point);
            // The centre stands one loaded radius out of the ground plane along its normal: g(q) = 0, rising with q.
            let g = |q: f32| {
                let (_, c, j) = at(q);
                (n.dot(c - point) - loaded_radius, n.dot(j))
            };
            if g(q_min).0 > 0.0 {
                // The ground is beyond droop: the wheel hangs at the droop limit, carrying nothing.
                (q_min, false, n)
            } else if g(q_max).0 < 0.0 {
                (q_max, true, n)
            } else {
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
                (q, true, n)
            }
        }
        None => (q_min, false, up_world),
    };
    let (pose, centre_world, j_world) = at(travel);
    let turn = (*r * pose.spin_axis).cross(*r * pose.spin_rate);
    let j_contact = j_world + turn.cross(-normal * loaded_radius);
    let rate = if dt > 0.0 { ((travel - prev_travel) / dt).clamp(-8.0, 8.0) } else { 0.0 };
    let element_spring = corner.static_force(travel);
    let element_force = element_spring + corner.damping_force(travel, rate);
    Probe {
        travel,
        rate,
        element_force: if on_ground { element_force } else { 0.0 },
        element_spring: if on_ground { element_spring } else { 0.0 },
        on_ground,
        pose,
        centre_world,
        j_world,
        j_contact,
        normal,
        hit: ground,
    }
}

#[cfg(test)]
mod tests {
    use super::anti_roll_bar_forces;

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
