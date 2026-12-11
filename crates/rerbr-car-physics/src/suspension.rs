//! Corners: one vertical spring-damper per wheel at its `at_init` hub (slice 1, no linkage). The wheel's
//! travel is kinematical — where the ground holds the hub along the body's vertical — and the spring-damper
//! force at that travel is the wheel's normal load (a massless wheel: the load is what the spring pushes
//! through it). The force elements are the core's strut terms as the source states them (spring free
//! length and helper spring, stop positions, rubber rate and damping, all along the strut). This corner
//! converts between strut travel and wheel travel by the motion ratio at the init pose (the wheel rises
//! `motion_ratio` metres per metre the strut travel falls there, linearised at init), and takes the
//! strut force's vertical component (by the strut axis at init) as the load: at NGP's rest travels that
//! component carries the body's weight share, which the massless wheel in this corner does not augment
//! with the wheel's own weight. The travel
//! limits are NGP's step clamp on the strut travel (0.05 m below the bump stop position, 0.02 m above
//! the droop stop position), converted the same way.

use glam::{Mat3, Vec3};
use rerbr_car_contract::{GroundHit, WorldQuery};

/// NGP's travel clamp margins beyond its stop positions, m of strut travel (`wheel_step`).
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
    /// The main spring's free length, m of strut travel.
    pub spring_free_length: f32,
    /// The helper spring's minimum length, m of strut travel.
    pub helper_min_length: f32,
    /// The helper spring's length, m of strut travel.
    pub helper_length: f32,
    /// The helper spring's rate, N/m.
    pub helper_rate: f32,
    /// Where the bump rubber engages, in the strut coordinate (`platform_height` + travel), m.
    pub bump_stop_pos: f32,
    /// The droop stop's position in the same coordinate, m.
    pub droop_stop_pos: f32,
    /// The bump rubber's effective rate, N/m (the axle setup's where the core gives one, else the
    /// corner's rubber rate).
    pub bump_stop_rate: f32,
    /// The bump rubber's effective damping in bump, N s/m, likewise.
    pub bump_stop_damping: f32,
    /// Its damping in rebound, N s/m (the axle setup's where given, else the bump damping).
    pub bump_stop_damping_rebound: f32,
    /// `StrutPlatformHeight`, m: the strut coordinate is this plus the travel.
    pub platform_height: f32,
    /// The strut travel at the `at_init` hub (the stops' rest blend), m.
    pub travel_rest: f32,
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
        self.motion_ratio * (self.travel_rest - (self.droop_stop_pos + TRAVEL_HIGH_MARGIN))
    }

    /// Wheel travel at the bump end of the clamp.
    pub fn travel_max(&self) -> f32 {
        self.motion_ratio * (self.travel_rest - (self.bump_stop_pos - TRAVEL_LOW_MARGIN))
    }

    /// The strut travel at a wheel travel: the conversion, linear at the init ratio.
    fn strut_travel(&self, wheel_travel: f32) -> f32 {
        self.travel_rest - wheel_travel / self.motion_ratio
    }

    /// The spring force along the strut, N: the main spring, or in series with the helper spring while
    /// the main spring's force is below the helper's span (NGP's `step`).
    fn spring_force(&self, travel: f32) -> f32 {
        let main = self.spring_rate * (self.spring_free_length - (travel - self.helper_min_length));
        let helper_span = (self.helper_length - self.helper_min_length) * self.helper_rate;
        if helper_span <= main {
            main
        } else {
            let series = self.spring_rate + self.helper_rate;
            if series > 0.0 {
                (self.spring_rate * self.helper_rate / series)
                    * ((self.helper_length + self.spring_free_length) - travel)
            } else {
                0.0
            }
        }
    }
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
    // In strut terms: the travel, its coordinate against the stops, and the compression rate along it.
    let strut_travel = corner.strut_travel(travel);
    let coordinate = corner.platform_height + strut_travel;
    let strut_rate = rate / corner.motion_ratio;
    // Spring and bump rubber along the strut (the droop stop's force is not modelled in this vertical
    // corner: beyond its position the wheel hangs at the clamp above, carrying nothing).
    let spring = corner.spring_force(strut_travel);
    let bump_stop = if coordinate < corner.bump_stop_pos {
        corner.bump_stop_rate * (corner.bump_stop_pos - coordinate)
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
    let stop_damping = if coordinate < corner.bump_stop_pos {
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
