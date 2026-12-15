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
        let mut cd_a = spec.aero.cd_a().map(|v| v as f32).unwrap_or(0.65);
        let (mut front, mut rear, reference) = match &spec.aero.downforce {
            Some(df) => (df.front as f32, df.rear as f32, df.reference_speed as f32),
            None => (0.0, 0.0, 41.7),
        };
        // An NGP file's downforce is the game's: the real cars have its devices' drag on top of the body's and half
        // its downforce (`defaults::WING_DRAG`, `NGP_DOWNFORCE_LEVEL`). Any other source's figures stand as stated.
        if matches!(spec.source_of("aero.downforce.front"), Some(rbr_car_spec::car::Source::Ngp)) {
            let lift_area = (front + rear) / (0.5 * defaults::AIR_DENSITY * reference.max(1.0).powi(2));
            cd_a += defaults::WING_DRAG * lift_area * lift_area;
            front *= defaults::NGP_DOWNFORCE_LEVEL;
            rear *= defaults::NGP_DOWNFORCE_LEVEL;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_car_spec::car::{Car, Source};
    use rbr_car_spec::Downforce;

    fn car(source: Source) -> Car {
        let mut car = Car::default();
        car.source = Some(source);
        car.aero.drag_coefficient = Some(0.35);
        car.aero.frontal_area = Some(2.0);
        car.aero.downforce = Some(Downforce { reference_speed: 41.666668, front: 1700.0, rear: 2000.0 });
        car
    }

    #[test]
    fn an_ngp_files_downforce_gets_the_devices_drag_and_the_real_level() {
        let a = Aero::build(&car(Source::Ngp));
        // 3700 N at 41.67 m/s and 1.225: 3.48 m² of lift area; 0.7 + 0.074 × 3.48² = 1.60 m².
        assert!((a.cd_a - 1.596).abs() < 0.005, "{}", a.cd_a);
        assert_eq!((a.df_front, a.df_rear), (850.0, 1000.0));
    }

    #[test]
    fn another_source_s_aero_stands_as_stated() {
        let a = Aero::build(&car(Source::Ac));
        assert_eq!((a.cd_a, a.df_front, a.df_rear), (0.7, 1700.0, 2000.0));
    }

    #[test]
    fn no_downforce_adds_no_drag() {
        let mut c = car(Source::Ngp);
        c.aero.downforce = None;
        assert_eq!(Aero::build(&c).cd_a, 0.7);
    }
}
