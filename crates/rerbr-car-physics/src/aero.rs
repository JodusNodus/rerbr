//! Aerodynamics from the core's `Aero`: drag from the drag area, downforce at the axles from the stated
//! forces at their reference speed (growing with its square). Air density is a documented default.

use crate::defaults;
use crate::math3::{self, V3};

/// Aerodynamic parameters built from the core.
#[derive(Clone, Copy, Debug)]
pub struct Aero {
    pub cd_a: f32,
    /// Front-axle downforce at the reference speed, N.
    pub df_front: f32,
    /// Rear-axle downforce at the reference speed, N.
    pub df_rear: f32,
    pub reference_speed: f32,
}

impl Aero {
    pub fn build(spec: &rbr_car_spec::car::Car) -> Aero {
        let cd_a = spec.aero.cd_a().map(|v| v as f32).unwrap_or(0.65);
        let (front, rear, reference) = match &spec.aero.downforce {
            Some(df) => (df.front as f32, df.rear as f32, df.reference_speed as f32),
            None => (0.0, 0.0, 41.7),
        };
        Aero { cd_a, df_front: front, df_rear: rear, reference_speed: reference.max(1.0) }
    }
}

/// The aero force this step: drag at the centre of gravity (no moment) and the downforce at each axle's
/// centre point (ISO-frame points relative the centre of gravity, supplied by the caller). `v_forward` is
/// the car's speed along its forward axis, m/s; `r` rotates ISO to world. Returns (force, torque) at the
/// centre of gravity, world.
pub fn forces(aero: &Aero, v_forward: f32, r: &math3::Mat3, pos_cg: V3, axle_points_iso: [V3; 2]) -> (V3, V3) {
    let fwd_world = math3::mul_v(r, [1.0, 0.0, 0.0]);
    let down_world = math3::mul_v(r, [0.0, 0.0, -1.0]);
    let drag = -0.5 * defaults::AIR_DENSITY * aero.cd_a * v_forward * v_forward.abs();
    let mut force = math3::scale(fwd_world, drag);
    let mut torque = math3::ZERO;
    let share = (v_forward / aero.reference_speed).max(0.0);
    let share = share * share;
    for (point_iso, df) in [(axle_points_iso[0], aero.df_front), (axle_points_iso[1], aero.df_rear)] {
        let f = math3::scale(down_world, df * share);
        force = math3::add(force, f);
        let arm = math3::mul_v(r, point_iso);
        torque = math3::add(torque, math3::cross(arm, f));
    }
    let _ = pos_cg;
    (force, torque)
}
