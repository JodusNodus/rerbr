//! Aerodynamics from the core's `Aero`: drag from the drag area, downforce at the axles from the stated
//! forces at their reference speed (growing with its square). Air density is a documented default.

use crate::defaults;
use glam::{Mat3, Vec3};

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
pub fn forces(aero: &Aero, v_forward: f32, r: &Mat3, _pos_cg: Vec3, axle_points_iso: [Vec3; 2]) -> (Vec3, Vec3) {
    let fwd_world = *r * Vec3::X;
    let down_world = *r * (-Vec3::Z);
    let drag = -0.5 * defaults::AIR_DENSITY * aero.cd_a * v_forward * v_forward.abs();
    let mut force = fwd_world * drag;
    let mut torque = Vec3::ZERO;
    let share = (v_forward / aero.reference_speed).max(0.0);
    let share = share * share;
    for (point_iso, df) in [(axle_points_iso[0], aero.df_front), (axle_points_iso[1], aero.df_rear)] {
        let f = down_world * (df * share);
        force += f;
        torque += (*r * point_iso).cross(f);
    }
    (force, torque)
}
