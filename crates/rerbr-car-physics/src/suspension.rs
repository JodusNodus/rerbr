//! Corners: one vertical spring-damper per wheel at its `at_init` hub (slice 1, no linkage). The wheel's
//! travel is kinematical — where the ground holds the hub along the body's vertical — and the spring-damper
//! force at that travel is the wheel's normal load (a massless wheel: the load is what the spring pushes
//! through it). Rates and damping are the core's as given; the free length, droop and bump-stop engagement
//! are the documented defaults in [`crate::defaults`].

use crate::defaults;
use crate::math3::{self, V3};
use rerbr_car_contract::{GroundHit, WorldQuery};

/// One corner's built parameters (from the core, tarmac layered values).
#[derive(Clone, Debug)]
pub struct Corner {
    /// `at_init` hub, m, ISO car frame relative the spec origin.
    pub mount_iso: V3,
    /// `at_init` spin axis, unit, pointing out of the car.
    pub spin_axis_iso: V3,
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
    pub bump_stop_rate: f32,
    pub unsprung_mass: f32,
    pub radius: f32,
    /// The brake's most torque at this wheel, N·m.
    pub brake_max_torque: f32,
    /// Wheel spin inertia (tyre, rim, disc), kg m².
    pub wheel_inertia: f32,
}

/// One corner's probe this step.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    /// Travel, m from the `at_init` hub (positive compression).
    pub travel: f32,
    /// Travel rate, m/s (positive compressing).
    pub rate: f32,
    /// Spring-damper-bump-stop force, N: the normal load when on the ground.
    pub force: f32,
    pub on_ground: bool,
    /// Hub (tyre centre) world position at this travel.
    pub centre_world: V3,
    /// The ground hit, where there is one.
    pub hit: Option<GroundHit>,
}

/// Probe one corner against the world. `r` is the body's rotation (ISO car frame to world), `pos_cg` the
/// centre of gravity in world, `cg_iso` the centre of gravity in the ISO car frame.
#[allow(clippy::too_many_arguments)]
pub fn probe(
    corner: &Corner,
    r: &math3::Mat3,
    pos_cg: V3,
    cg_iso: V3,
    prev_travel: f32,
    dt: f32,
    world: &dyn WorldQuery,
) -> Probe {
    let mount_rel_cg = math3::sub(corner.mount_iso, cg_iso);
    let mount_world = math3::add(pos_cg, math3::mul_v(r, mount_rel_cg));
    let up_world = math3::mul_v(r, [0.0, 0.0, 1.0]);
    // Cast from a little above the mount, down the body's vertical, past droop travel plus one radius.
    let origin = math3::add(mount_world, math3::scale(up_world, 0.10));
    let len = 0.10 - defaults::TRAVEL_DROOP + corner.radius + 0.05;
    let hit = world.ground(origin, math3::neg(up_world), len);
    let (travel, on_ground, centre_world) = match &hit {
        Some(h) => {
            // The centre stands one radius out of the ground along its normal.
            let centre = math3::add(h.point, math3::scale(math3::norm(h.normal), corner.radius));
            let raw = math3::dot(math3::sub(centre, mount_world), up_world);
            if raw < defaults::TRAVEL_DROOP {
                // The ground is beyond droop: the wheel hangs at the droop limit, carrying nothing.
                (defaults::TRAVEL_DROOP, false, math3::add(mount_world, math3::scale(up_world, defaults::TRAVEL_DROOP)))
            } else {
                let s = raw.clamp(defaults::TRAVEL_DROOP, defaults::TRAVEL_BUMP);
                (s, true, math3::add(mount_world, math3::scale(up_world, s)))
            }
        }
        None => {
            (defaults::TRAVEL_DROOP, false, math3::add(mount_world, math3::scale(up_world, defaults::TRAVEL_DROOP)))
        }
    };
    let rate = if dt > 0.0 { ((travel - prev_travel) / dt).clamp(-8.0, 8.0) } else { 0.0 };
    // Spring from its free length, damper by direction (the fast bump stage above its threshold), bump stop.
    let spring = corner.spring_rate * (travel - defaults::SPRING_FREE_TRAVEL).max(0.0);
    let damping = if rate > 0.0 {
        if rate > corner.fast_bump_threshold && corner.fast_bump_damping > 0.0 {
            corner.fast_bump_damping
        } else {
            corner.bump_damping
        }
    } else {
        corner.rebound_damping
    };
    let bump_stop = if travel > defaults::BUMP_STOP_ENGAGE {
        corner.bump_stop_rate * (travel - defaults::BUMP_STOP_ENGAGE)
    } else {
        0.0
    };
    let force = if on_ground { (spring + damping * rate + bump_stop).max(0.0) } else { 0.0 };
    Probe { travel, rate, force, on_ground, centre_world, hit }
}
