//! Aerodynamics from the core's `Aero`: drag from the drag area, downforce at the axles from the stated
//! forces at their reference speed (growing with its square), both with the air's density ([`crate::air`]).
//!
//! Neither follows the body's yaw, pitch or height. A 20 % model of a World Rally Car gains drag and loses front
//! downforce with yaw, worth at most 0.3-0.4 s on a 2 km stage (`dominy-richardson-2004`). Its drag area is about 0.85
//! m², its lift area about -0.75, its centre of pressure 30 % of the wheelbase from the front.

use crate::air::STATED_DENSITY;
use crate::defaults;
use glam::{Mat3, Vec3};

/// Aerodynamic parameters built from the core.
#[derive(Clone, Copy, Debug)]
pub struct Aero {
    pub cd_a: f32,
    /// The side drag area (side Cd x side area), m², for the air's speed across the car; 0 until the body's box is
    /// known ([`Aero::with_body`]).
    pub side_cd_a: f32,
    /// Front-axle downforce at the reference speed, N.
    pub df_front: f32,
    /// Rear-axle downforce at the reference speed, N.
    pub df_rear: f32,
    pub reference_speed: f32,
}

impl Aero {
    /// The side drag area from the body's box: `SIDE_CD x SIDE_FILL x length x height`, m x m.
    pub fn with_body(mut self, length: f32, height: f32) -> Aero {
        self.side_cd_a = defaults::SIDE_CD * defaults::SIDE_FILL * length * height;
        self
    }

    pub fn build(spec: &rbr_car_spec::car::Car) -> Aero {
        // Where the core states no drag, a guess: hatchbacks and saloons coasting down have 0.62-0.70 m² (Fiesta, Focus),
        // the Lancer Evolution 0.71-0.74 and the Impreza 0.72-0.84 (`epa-2012-test-car-list-road-load`).
        let mut cd_a = spec.aero.cd_a().map(|v| v as f32).unwrap_or(0.65);
        let (mut front, mut rear, reference) = match &spec.aero.downforce {
            Some(df) => (df.front as f32, df.rear as f32, df.reference_speed as f32),
            None => (0.0, 0.0, 41.7),
        };
        // An NGP file's downforce is the game's: the real cars have its devices' drag on top of the body's and half
        // its downforce (`defaults::WING_DRAG`, `NGP_DOWNFORCE_LEVEL`). Any other source's figures stand as stated.
        if matches!(spec.source_of("aero.downforce.front"), Some(rbr_car_spec::car::Source::Ngp)) {
            let lift_area = (front + rear) / (0.5 * STATED_DENSITY * reference.max(1.0).powi(2));
            cd_a += defaults::WING_DRAG * lift_area * lift_area;
            front *= defaults::NGP_DOWNFORCE_LEVEL;
            rear *= defaults::NGP_DOWNFORCE_LEVEL;
        }
        Aero { cd_a, side_cd_a: 0.0, df_front: front, df_rear: rear, reference_speed: reference.max(1.0) }
    }
}

/// The aero force this step in air of `density` kg/m³: drag on the air's velocity across the body (forward by the drag
/// area, sideways by the side drag area, each along its axis: ½ρ·CdA·v|v|) at the centre of gravity (no moment: the
/// centre of pressure's height has no source) and the downforce at each axle's centre point (ISO-frame points relative
/// the centre of gravity, supplied by the caller). `v_forward` is the car's speed along its forward axis and `v_left`
/// along its left axis, m/s; `r` rotates ISO to world. Returns (force, torque) at the centre of gravity, world.
pub fn forces(
    aero: &Aero,
    density: f32,
    v_forward: f32,
    v_left: f32,
    r: &Mat3,
    axle_points_iso: [Vec3; 2],
) -> (Vec3, Vec3) {
    let fwd_world = *r * Vec3::X;
    let down_world = *r * (-Vec3::Z);
    let drag = -0.5 * density * aero.cd_a * v_forward * v_forward.abs();
    let side = -0.5 * density * aero.side_cd_a * v_left * v_left.abs();
    let mut force = fwd_world * drag + (*r * Vec3::Y) * side;
    let mut torque = Vec3::ZERO;
    let share = (v_forward / aero.reference_speed).max(0.0);
    let share = share * share * (density / STATED_DENSITY);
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
        let mut car = Car { source: Some(source), ..Car::default() };
        car.aero.drag_coefficient = Some(0.35);
        car.aero.frontal_area = Some(2.0);
        car.aero.downforce = Some(Downforce { reference_speed: 41.666668, front: 1700.0, rear: 2000.0 });
        car
    }

    #[test]
    fn drag_at_zero_sideslip_is_the_forward_term_alone_and_a_slide_drags_sideways() {
        let a = Aero::build(&car(Source::Ac)).with_body(4.0, 1.4);
        let r = Mat3::IDENTITY;
        let pts = [Vec3::ZERO; 2];
        let (f, _) = forces(&a, STATED_DENSITY, 30.0, 0.0, &r, pts);
        assert_eq!(f.x, -0.5 * STATED_DENSITY * a.cd_a * 900.0);
        assert_eq!(f.y, 0.0);
        // Sliding sideways at 20 m/s to the left: a drag to the right of 1.1 x 0.75 x 4 x 1.4 = 4.62 m² at q.
        let (f, _) = forces(&a, STATED_DENSITY, 0.0, 20.0, &r, pts);
        assert!((a.side_cd_a - 4.62).abs() < 1e-4);
        // Every force follows the density.
        let (whole, _) = forces(&a, STATED_DENSITY, 30.0, 5.0, &r, pts);
        let (thin, _) = forces(&a, 0.8 * STATED_DENSITY, 30.0, 5.0, &r, pts);
        assert!((thin - whole * 0.8).length() < 1e-3 * whole.length() && whole.z < -1000.0, "{thin} of {whole}");
        assert!((f.y + 0.5 * 1.225 * 4.62 * 400.0).abs() < 0.5 && f.x == 0.0, "{f:?}");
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
