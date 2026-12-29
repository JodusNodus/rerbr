//! What the frame carries that no step changes, from the car and the race alone: the words NGP's parked car used to
//! give the physical car's pictures (the wheel force's surface index and sensitivity, the sound's tooth counts and
//! caps, the sensors' healthy values). Nothing here reads NGP's image.

/// The electrical system's voltage while the engine charges it, with the engine stopped and while the starter turns it
/// (ours: a healthy 12 V system's usual values). Ours has no battery that drains, so none of them reaches the battery
/// lamp's 10 V (`rbr_render::hud::model::LAMPS`) or the co-driver's call at 6 V.
const VOLTS_CHARGING: f32 = 13.8;
const VOLTS_STOPPED: f32 = 12.4;
const VOLTS_CRANKING: f32 = 10.5;
/// The sensitivity `S` of NGP's force curve for a bare car: the curve's own scale, 100. A pack names its own
/// (`ForceFeedbackSensitivity_NGP`, 75 to 130 across the installed ones), a car of ours has it from its power steering.
const DEFAULT_SENSITIVITY: f32 = 100.0;
/// `rad/s` per rpm (`0.1047..`), as NGP's engine init applies it to the idle speed.
const RPM: f32 = 0.104_719_76;
/// The teeth of a gear and its pinion together. A gearbox's pairs share their shafts' distance, so their sums are near
/// one value: 49 in the median of 118 NGP packs, 46 to 49 in each of the gears 1 to 5.
const PAIR_TEETH: f64 = 49.0;

/// The pinion teeth the sound's whine takes for a gear of `ratio` (the spec has no tooth counts). They
/// rise evenly as the ratios fall; the nearest fraction to each ratio alone (`rbr_ngp_car::fill::teeth`) gave the
/// A110 13, 10, 11, 25 and 29, the whine an octave up from 3rd to 4th.
pub(super) fn pinion_teeth(ratio: f64) -> u32 {
    (PAIR_TEETH / (1.0 + ratio.abs())).round() as u32
}

/// The crown wheel's teeth for a final drive of `ratio`: it turns with the driven wheels, whose spin the sound has, so
/// NGP's drive gives the sound its count (`+0x9d4`), 35 to 60 in the packs.
pub(super) fn crown_teeth(ratio: f64) -> u32 {
    PAIR_TEETH as u32 - pinion_teeth(ratio)
}

/// The voltage at the crank's speed, rad/s; the engine charges from the speed it catches at.
pub(super) fn volts(engine_speed: f32, cranking: bool) -> f32 {
    if cranking {
        VOLTS_CRANKING
    } else if engine_speed >= rerbr_car_physics::defaults::CRANKING_SPEED {
        VOLTS_CHARGING
    } else {
        VOLTS_STOPPED
    }
}

/// The car's frame words for a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// FFB1's surface index of the race (0 gravel, 1 tarmac, 2 snow), by which the pause menu reshapes the force.
    pub surface: u32,
    /// The wheel force curve's sensitivity `S` after the player's percentage for the surface.
    pub sensitivity: f32,
    /// The speed the engine idles at, and the one under which it does not run, rpm.
    pub idle_rpm: f32,
    pub min_rpm: f32,
    /// The torques the gearbox and the final drive whine loudest at, N m.
    pub whine: [f32; 2],
    /// The final drive's crown wheel's teeth, from its ratio.
    pub diff_teeth: u32,
    /// How high the model's origin is over the car's ([`crate::boot::Race::model_origin`]), m.
    pub model_origin: f32,
    /// Whether its tyres have studs.
    pub studded: bool,
}

impl Rest {
    /// The words for `spec` on `race`'s surface, `percent` the player's force percentages (gravel, tarmac, snow).
    pub fn of(spec: &rbr_car_spec::car::Car, surface: &str, percent: [i32; 3]) -> Rest {
        let index = match surface {
            "tarmac" => 1,
            "snow" => 2,
            _ => 0,
        };
        let base = rbr_ngp_car::key_value(spec, "ForceFeedbackSensitivity_NGP")
            .unwrap_or(spec.steering.force_sensitivity()) as f32;
        // The torques NGP's engine init sets from the car's torque option (`MaxTorque_NGP`, whole N·m: a pack's peak torque
        // times its reference's ratio; the core's own peak without one) and the engine voice's low rpm from its idle
        // (`IdleRPM_NGP`, whole rpm): 1.3 and 13 times the torque, three quarters of the idle.
        let peak = || spec.engine.torque.as_ref().and_then(|c| c.peak()).map(|(y, _)| y);
        let torque = rbr_ngp_car::key_value(spec, "MaxTorque_NGP").or_else(peak).map_or(0.0, |y| y.round() as f32);
        let idle = spec.engine.idle_rpm.map_or(0.0, |r| r as i32 as f32);
        let cap = torque * 1.3;
        let misfire = idle * RPM * 0.75;
        Rest {
            surface: index,
            sensitivity: rbr_world::ffb_curve::sensitivity(base, index, percent),
            idle_rpm: idle,
            min_rpm: misfire / RPM,
            whine: [cap, cap * 10.0],
            diff_teeth: spec.driveline.final_drive.map_or(0, crown_teeth),
            model_origin: 0.0,
            studded: false,
        }
    }
}

impl Default for Rest {
    /// A car on tarmac with the curve's own sensitivity and the sound's exe defaults, for the tests' bare cars.
    fn default() -> Rest {
        Rest {
            surface: 1,
            sensitivity: DEFAULT_SENSITIVITY,
            idle_rpm: 0.0,
            min_rpm: 500.0,
            whine: [600.0, 6000.0],
            diff_teeth: 0,
            model_origin: 0.0,
            studded: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{crown_teeth, pinion_teeth, volts, Rest};

    /// The A110's gears: pinions near the packs' 12, 15, 17, 21 and 23, none a jump from the last.
    #[test]
    fn the_pinions_rise_evenly_through_the_gears() {
        assert_eq!([3.615, 2.5, 1.909, 1.48, 1.138].map(pinion_teeth), [11, 14, 17, 20, 23]);
        assert_eq!(pinion_teeth(-3.077), 12, "reverse, whichever sign");
        assert_eq!(crown_teeth(4.4), 40, "the final drive's word is the wheel's, not the pinion's");
    }

    /// A healthy car charges, rests or cranks, and never lights the battery lamp (under 10 V).
    #[test]
    fn the_voltage_follows_the_engine_and_the_starter() {
        assert_eq!([(90.0, false), (0.0, false), (15.0, true)].map(|(w, c)| volts(w, c)), [13.8, 12.4, 10.5]);
        assert_eq!(volts(5.0, false), 12.4, "turned by nothing but its own run-down it charges nothing");
    }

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
        assert_eq!(rest.whine, [260.0, 2600.0]);
        assert_eq!((rest.idle_rpm, rest.min_rpm.round()), (1000.0, 750.0));
        // The tarmac's percentage scales the sensitivity, snow's index is 2.
        assert_eq!(Rest::of(&car, "tarmac", [100, 80, 100]).sensitivity, 80.0);
        assert_eq!(Rest::of(&car, "snow", [100, 100, 100]).surface, 2);
        // Power steering that takes half the torque off halves the force: twice the sensitivity.
        car.steering.assist = Some(0.5);
        assert_eq!(Rest::of(&car, "tarmac", [100, 80, 100]).sensitivity, 160.0);
    }
}
