//! What the frame carries that no step changes, from the car and the race alone: the words NGP's parked car used to
//! give the physical car's pictures (the wheel force's surface index and sensitivity, the sound's tooth counts and
//! caps, the sensors' healthy values). Nothing here reads NGP's image.

use rbr_recording::sound::NgpSound;

/// The sensor block's scale and the brake count a healthy car reports: the dash's battery lamp reads the scale times
/// [`rbr_recording::sound::BATTERY_SCALE`] and the brake lamp the count (`Sample9800`); ours has no battery or brake
/// to fail, so a healthy car's.
pub(super) const SENSOR_SCALE: f32 = 1.0;
pub(super) const SENSOR_BRAKES: u32 = 1;
/// The engine voice's cylinder flags (`p[8..12]`): every cylinder fires (a flag at 0 misfires). The word NGP's engine
/// writes is the integer 1.
pub(super) const CYLINDER_FIRES: u32 = 1;
/// The sensitivity `S` of NGP's force curve for a car that names none (`ForceFeedbackSensitivity_NGP`, 75 to 130 across
/// the installed packs): the curve's own scale, 100.
const DEFAULT_SENSITIVITY: f32 = 100.0;
/// `rad/s` per rpm (`0.1047..`), as NGP's engine init applies it to the idle speed.
const RPM: f32 = 0.104_719_76;

/// The car's frame words for a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// FFB1's surface index of the race (0 gravel, 1 tarmac, 2 snow), by which the pause menu reshapes the force.
    pub surface: u32,
    /// The wheel force curve's sensitivity `S` after the player's percentage for the surface.
    pub sensitivity: f32,
    /// NSD1: the gear and diff whine caps, the engine voice's low rpm and the idle rpm.
    pub sound: NgpSound,
    /// SND1 `p[3]` of the drivetrain: the final drive's pinion teeth, from its ratio.
    pub diff_teeth: u32,
}

impl Rest {
    /// The words for `spec` on `race`'s surface, `percent` the player's force percentages (gravel, tarmac, snow).
    pub fn of(spec: &rbr_car_spec::car::Car, surface: &str, percent: [i32; 3]) -> Rest {
        let index = match surface {
            "tarmac" => 1,
            "snow" => 2,
            _ => 0,
        };
        let base =
            rbr_ngp_car::key_value(spec, "ForceFeedbackSensitivity_NGP").map_or(DEFAULT_SENSITIVITY, |s| s as f32);
        // The caps NGP's engine init sets from the car's torque option (`MaxTorque_NGP`, whole N·m: a pack's peak torque
        // times its reference's ratio; the core's own peak without one) and the engine voice's low rpm from its idle
        // (`IdleRPM_NGP`, whole rpm): 1.3 and 13 times the torque, three quarters of the idle.
        let peak = || spec.engine.torque.as_ref().and_then(|c| c.peak()).map(|(y, _)| y);
        let torque = rbr_ngp_car::key_value(spec, "MaxTorque_NGP").or_else(peak).map_or(0.0, |y| y.round() as f32);
        let idle = spec.engine.idle_rpm.map_or(0.0, |r| r as i32 as f32);
        let cap = torque * 1.3;
        let misfire = idle * RPM * 0.75;
        Rest {
            surface: index,
            sensitivity: rbr_physics::car_body::ffb_curve::sensitivity(base, index, percent),
            sound: NgpSound { gear_load_cap: cap, diff_load_cap: cap * 10.0, min_rpm: misfire / RPM, idle_rpm: idle },
            diff_teeth: spec.driveline.final_drive.map_or(0, |ratio| rbr_ngp_car::fill::teeth(ratio).0),
        }
    }
}

impl Default for Rest {
    /// A car on tarmac with the curve's own sensitivity and the sound's exe defaults, for the tests' bare cars.
    fn default() -> Rest {
        Rest { surface: 1, sensitivity: DEFAULT_SENSITIVITY, sound: NgpSound::default(), diff_teeth: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::Rest;

    /// A car with no `ngp` namespace (a spec of our own) gets the curve's sensitivity and its core's torque and idle.
    #[test]
    fn a_car_without_an_ngp_namespace_has_words_from_its_core() {
        let mut car = rbr_car_spec::car::Car::default();
        car.engine.torque = Some(rbr_car_spec::car::Curve {
            x: rbr_car_spec::car::Axis::new("rpm", "rpm"),
            y: rbr_car_spec::car::Axis::new("torque", "N m"),
            points: vec![[1000.0, 150.0], [4000.0, 200.0], [7000.0, 170.0]],
        });
        car.engine.idle_rpm = Some(1000.0);
        car.driveline.final_drive = Some(4.0);
        let rest = Rest::of(&car, "gravel", [100, 100, 100]);
        assert_eq!((rest.surface, rest.sensitivity), (0, 100.0));
        assert_eq!((rest.sound.gear_load_cap, rest.sound.diff_load_cap), (260.0, 2600.0));
        assert_eq!((rest.sound.idle_rpm, rest.sound.min_rpm.round()), (1000.0, 750.0));
        // The tarmac's percentage scales the sensitivity, snow's index is 2.
        assert_eq!(Rest::of(&car, "tarmac", [100, 80, 100]).sensitivity, 80.0);
        assert_eq!(Rest::of(&car, "snow", [100, 100, 100]).surface, 2);
    }
}
