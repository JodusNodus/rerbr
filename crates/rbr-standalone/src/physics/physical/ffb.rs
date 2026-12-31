//! The physical car's force feedback: the wheel's torque from the front tyres about their steering axes, in NGP's units.

use rerbr_car_contract::CarPhysics;

use super::car::Physical;

/// The force feedback's scale on the column torque ([`rbr_ffb::tyre_ffb::physical_torque`]'s `scale` over the car's
/// `SteerRead`, N m): puts our car's torque in the units NGP's curve and the car's sensitivity take. 1, as both are
/// rack travel per turn: on tarmac the Fiesta Rally2 gives per g of lateral acceleration what NGP's front tyres give
/// through NGP's own levers (322 against 324 on RSF 107, 299 against 354 on RSF 117, at 0.2 to 0.5 g). A car with
/// little caster is lighter by its own geometry, and gravel by the loose tyre's (227 against 306 on RSF 101): the
/// per-surface sensitivity is the player's knob for that.
const FFB_SCALE: f32 = 1.0;

/// The force feedback's level (S), a presentation scale on the tyres' column torque, the same for every car and
/// surface, on top of [`FFB_SCALE`] and the car's own sensitivity: the wheel a driver feels is `S` times the car's own
/// torque before NGP's curve. The owner's choice, to the strength of NGP's car on our brush tyre with its force rebuilt
/// from the front tyres (`--ffb-tyres`), over the Golf, the Fiesta Rally2 and the Porsche 911 SC RS: the autopilot's
/// stage drives want 1.08 (force rms and corner force), the pads' ramps 1.25 (peaks), and 1.15 saturates no more than
/// that force does. It moves no motion.
const FFB_LEVEL: f32 = 1.15;

impl Physical {
    /// Enable tyre force feedback with the surface sensitivity of this race.
    pub fn set_ffb(&mut self, sensitivity: f32) {
        self.ffb_sensitivity = Some(sensitivity);
    }

    /// The force the wheel gets, in [-1, 1] before the player's settings: the front tyres' torque
    /// ([`rbr_ffb::tyre_ffb::physical_torque`]) through NGP's curve at the car's sensitivity; 0 without [`Physical::set_ffb`].
    /// The road's bumps are in it through the tyres' loads, so it takes no texture of its own. NGP's curve is only the
    /// encoding to the wheel thread: `rbr_input::ffb::shape` inverts it to the line the driver feels, always on this
    /// car (the viewer reads `--physics physical`).
    pub fn wheel_force(&self) -> f32 {
        let Some(sensitivity) = self.ffb_sensitivity else { return 0.0 };
        rbr_world::ffb_curve::curve(self.wheel_torque(), false, sensitivity)
    }

    /// The front tyres' torque before the curve, in its units (0 without [`Physical::set_ffb`]).
    pub fn wheel_torque(&self) -> f32 {
        self.ffb_sensitivity.map_or(0.0, |_| column_torque(self.car.steering().steering_torque))
    }
}

/// The wheel's torque before NGP's curve: the car's column torque in NGP's units at the force feedback's level
/// ([`FFB_LEVEL`]).
fn column_torque(steering_torque: f32) -> f32 {
    rbr_ffb::tyre_ffb::physical_torque(steering_torque, FFB_SCALE * FFB_LEVEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_scales_the_tyres_torque() {
        for t in [-80.0_f32, -3.0, 0.0, 12.5, 250.0] {
            assert_eq!(column_torque(t), t * FFB_SCALE * FFB_LEVEL);
        }
    }
}
