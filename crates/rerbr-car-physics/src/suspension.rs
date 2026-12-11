//! Corners: one vertical spring-damper per wheel at its `at_init` hub (slice 1, no linkage). The wheel's
//! travel is kinematical — where the ground holds the hub along the body's vertical — and the spring-damper
//! force at that travel is the wheel's normal load (a massless wheel: the load is what the spring pushes
//! through it). The force elements are the core's strut terms: lengths along the strut axis from its foot
//! on the lower arm (the spring's free length, the helper spring's span, the stops' lengths), with the rates
//! and damping per metre along the strut. This corner converts between the strut length and wheel travel by
//! the motion ratio at the init pose (the wheel rises `motion_ratio` metres per metre the strut length falls
//! there, linearised at init), and takes the strut force's vertical component (by the strut axis at init) as
//! the load: at the rest length that component carries the body's weight share, which the massless wheel in
//! this corner does not augment with the wheel's own weight. The travel limits are the clamp on the strut
//! length (0.05 m past the bump stop's length, 0.02 m past full extension), converted the same way.

use glam::{Mat3, Vec3};
use rerbr_car_contract::{GroundHit, WorldQuery};

/// The travel clamp margins beyond the stops, m of strut length.
const TRAVEL_LOW_MARGIN: f32 = 0.05;
const TRAVEL_HIGH_MARGIN: f32 = 0.02;

/// One corner's built parameters (from the core, tarmac layered values; everything along the strut
/// unless said).
#[derive(Clone, Debug)]
pub struct Corner {
    /// `at_init` hub, m, ISO car frame relative the spec origin.
    pub mount_iso: Vec3,
    /// `at_init` spin axis, unit, pointing out of the car.
    pub spin_axis_iso: Vec3,
    /// `at_init` camber, rad (positive: top leaning out).
    pub camber: f32,
    /// `at_init` toe, rad (positive turn-in, both sides alike, as the core states it).
    pub toe: f32,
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
    /// The strut length at the `at_init` hub: the stops' rest blend plus the setup's platform height, m
    /// from the foot. The lengths above are relative to it; it is kept here as the reference they came from.
    pub strut_length_rest: f32,
    /// Wheel rise per metre of strut travel fallen at init, m/m (positive).
    pub motion_ratio: f32,
    /// The strut axis's vertical component at init (foot to top mount): the share of a strut force
    /// that acts vertically on the body.
    pub strut_axis_z: f32,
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
    /// Wheel travel (positive compression, from the `at_init` hub) at the droop end of the travel clamp.
    pub fn travel_min(&self) -> f32 {
        -self.motion_ratio * (self.droop_stop_rel_rest + TRAVEL_HIGH_MARGIN)
    }

    /// Wheel travel at the bump end of the clamp.
    pub fn travel_max(&self) -> f32 {
        -self.motion_ratio * (self.bump_stop_rel_rest - TRAVEL_LOW_MARGIN)
    }

    /// The strut length relative to its rest length at a wheel travel: the conversion, linear at the init
    /// ratio (negative in compression).
    fn length_rel_rest(&self, wheel_travel: f32) -> f32 {
        -wheel_travel / self.motion_ratio
    }

    /// The element (strut) travel at a wheel travel, m (positive in compression): the wheel travel
    /// converted by the motion ratio, as every other strut term here.
    pub fn element_travel(&self, wheel_travel: f32) -> f32 {
        wheel_travel / self.motion_ratio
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
    /// Wheel travel, m from the `at_init` hub (positive compression).
    pub travel: f32,
    /// Wheel travel rate, m/s (positive compressing).
    pub rate: f32,
    /// Spring-damper-bump-stop force at the wheel, N: the normal load when on the ground.
    pub force: f32,
    /// The spring and bump-stop force alone (no damping), N: the quasi-static load the tyre's deflection
    /// under load is asked at (the damping force's rate term would make that iteration hunt).
    pub spring_force: f32,
    pub on_ground: bool,
    /// Hub (tyre centre) world position at this travel.
    pub centre_world: Vec3,
    /// The ground hit, where there is one.
    pub hit: Option<GroundHit>,
}

/// Probe one corner against the world. `r` is the body's rotation (ISO car frame to world), `pos_cg` the
/// centre of gravity in world, `cg_iso` the centre of gravity in the ISO car frame, and `loaded_radius`
/// the tyre's loaded radius from its last step (the hub's height over the ground under load; the unloaded
/// radius at placement).
#[allow(clippy::too_many_arguments)]
pub fn probe(
    corner: &Corner,
    r: &Mat3,
    pos_cg: Vec3,
    cg_iso: Vec3,
    prev_travel: f32,
    dt: f32,
    world: &dyn WorldQuery,
    loaded_radius: f32,
) -> Probe {
    let mount_world = pos_cg + *r * (corner.mount_iso - cg_iso);
    let up_world = *r * Vec3::Z;
    let travel_min = corner.travel_min();
    let travel_max = corner.travel_max();
    // Cast from a little above the mount, down the body's vertical, past droop travel plus one loaded radius.
    let origin = mount_world + up_world * 0.10;
    let len = 0.10 - travel_min + loaded_radius + 0.05;
    let hit = world.ground(origin.to_array(), (-up_world).to_array(), len);
    let hanging = mount_world + up_world * travel_min;
    let (travel, on_ground, centre_world) = match &hit {
        Some(h) => {
            // The centre stands one loaded radius out of the ground along its normal.
            let centre = Vec3::from_array(h.point) + Vec3::from_array(h.normal).normalize() * loaded_radius;
            let raw = (centre - mount_world).dot(up_world);
            if raw < travel_min {
                // The ground is beyond droop: the wheel hangs at the droop limit, carrying nothing.
                (travel_min, false, hanging)
            } else {
                let s = raw.clamp(travel_min, travel_max);
                (s, true, mount_world + up_world * s)
            }
        }
        None => (travel_min, false, hanging),
    };
    let rate = if dt > 0.0 { ((travel - prev_travel) / dt).clamp(-8.0, 8.0) } else { 0.0 };
    // In strut terms: the length relative to rest, and the compression rate along it.
    let length_rel = corner.length_rel_rest(travel);
    let strut_rate = rate / corner.motion_ratio;
    // Spring and bump rubber along the strut (the droop stop's force is not modelled in this vertical
    // corner: beyond its length the wheel hangs at the clamp above, carrying nothing).
    let spring = corner.spring_force(length_rel);
    let bump_stop = if length_rel < corner.bump_stop_rel_rest {
        corner.bump_stop_rate * (corner.bump_stop_rel_rest - length_rel)
    } else {
        0.0
    };
    // Damping along the strut by direction (the fast bump stage above its threshold strut speed), the
    // bump rubber's damping while it is engaged (bump in compression, rebound in extension).
    let damping = if rate > 0.0 {
        if strut_rate > corner.fast_bump_threshold && corner.fast_bump_damping > 0.0 {
            corner.fast_bump_damping
        } else {
            corner.bump_damping
        }
    } else {
        corner.rebound_damping
    };
    let stop_damping = if length_rel < corner.bump_stop_rel_rest {
        if rate >= 0.0 {
            corner.bump_stop_damping
        } else {
            corner.bump_stop_damping_rebound
        }
    } else {
        0.0
    };
    // To the wheel: the strut force's vertical component (spring, bump rubber and damping alike).
    let spring_force = if on_ground { ((spring + bump_stop) * corner.strut_axis_z).max(0.0) } else { 0.0 };
    let force = if on_ground {
        (((spring + bump_stop) + (damping + stop_damping) * strut_rate) * corner.strut_axis_z).max(0.0)
    } else {
        0.0
    };
    Probe { travel, rate, force, spring_force, on_ground, centre_world, hit }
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
