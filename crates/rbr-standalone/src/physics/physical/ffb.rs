//! The physical car's force feedback: the wheel's torque from the front tyres about their steering axes, in NGP's units.

use std::f32::consts::TAU;

use rbr_recording::realtime::{FORCE_COLUMN, FORCE_SHAFTS, FORCE_SPIN};
use rerbr_car_contract::CarPhysics;

use super::car::Physical;

/// The force feedback's scale on the column torque ([`rbr_ffb::tyre_ffb::physical_torque`]'s `scale` over the car's
/// `SteerRead`, N m): puts our car's torque in the units NGP's curve and the car's sensitivity take. Matched on tarmac
/// against NGP's own geometry levers (Fiesta Rally2, S 105, headless autopilot over 10 m/s, 2026-12-16, torque per g of
/// lateral acceleration at 0.2-0.5 g, `notes/physical-car.md` "Force feedback"): RSF 107 322 against 324, RSF 117 299
/// against 354. The torque is now the car's geometry's (its caster, scrub and KPI), so a car with little caster, the
/// Golf's 1.5 degrees, is lighter by its own geometry, not by this scale. Gravel is lighter (RSF 101: 227 against 306):
/// our loose tyre's own physics, left as it is; the per-surface sensitivity is the knob for a heavier gravel wheel.
const FFB_SCALE: f32 = 1.0;

/// The force feedback's level (S), a presentation scale on the tyres' column torque, the same for every car and
/// surface, on top of [`FFB_SCALE`] and the car's own sensitivity: the wheel a driver feels is `S` times the car's own
/// torque before NGP's curve. Chosen to match the strength of the reference (NGP and the experimental physics with
/// `--ffb-tyres`, wheel linearity 100, the user's strength 1; the physical car's wheel is always linearity 100), over
/// the Golf, the Fiesta Rally2 and the Porsche 911 SC RS
/// on the pads' ramps and the autopilot's stage drives (2026-12-19): the stage drives want 1.08 (force rms and corner
/// force), the pads' peaks 1.25, so 1.15 sits between them with no more saturation than the reference.
/// `notes/physical-car.md` "Force feedback against the reference" has the candidates and the table. Not physics: it
/// moves no motion and does not touch NGP's or the experimental force.
const FFB_LEVEL: f32 = 1.15;

impl Physical {
    /// Enable tyre force feedback with the surface sensitivity of this race.
    pub fn set_ffb(&mut self, sensitivity: f32) {
        self.ffb_sensitivity = Some(sensitivity);
    }

    /// The parts on trial in the force from here on, `rbr_recording::realtime::FORCE_PARTS`' bits; none by default. The
    /// car drives the same with any of them.
    pub fn set_ffb_parts(&mut self, bits: u32) {
        if (bits ^ self.ffb_parts) & FORCE_COLUMN != 0 {
            self.column = Default::default();
        }
        self.ffb_parts = bits;
    }

    /// The car's column torque with the parts chosen, before the steering column's give, in its units.
    fn road_torque(&self) -> f32 {
        let on = |bit: u32, part: f32| if self.ffb_parts & bit != 0 { part } else { 0.0 };
        let [shafts, spin] = self.car.steer_bearing();
        self.car.steering().steering_torque + on(FORCE_SHAFTS, shafts) + on(FORCE_SPIN, spin)
    }

    /// Steps the steering column's friction and give, when chosen, after the car's step of `dt`.
    pub(super) fn step_column(&mut self, dt: f32) {
        if self.ffb_parts & FORCE_COLUMN != 0 {
            self.column.step(self.road_torque() / TAU, self.car.rim_angle(), dt);
        }
    }

    /// The force the wheel gets, in [-1, 1] before the player's settings: the front tyres' torque
    /// ([`rbr_ffb::tyre_ffb::physical_torque`]) through NGP's curve at the car's sensitivity; 0 without [`Physical::set_ffb`].
    /// The road's bumps are in it through the tyres' loads, so it takes no texture of its own. NGP's curve is only the encoding to the wheel thread: `rbr_input::ffb::shape` inverts it
    /// to the line the driver feels, always on this car (the viewer reads `--physics physical`).
    pub fn wheel_force(&self) -> f32 {
        let Some(sensitivity) = self.ffb_sensitivity else { return 0.0 };
        rbr_world::ffb_curve::curve(self.wheel_torque(), false, sensitivity)
    }

    /// The front tyres' torque before the curve, in its units, with the parts on trial that are on (0 without
    /// [`Physical::set_ffb`]).
    pub fn wheel_torque(&self) -> f32 {
        let column = self.ffb_parts & FORCE_COLUMN != 0;
        let torque = || if column { self.column.torque() * TAU } else { self.road_torque() };
        self.ffb_sensitivity.map_or(0.0, |_| column_torque(torque()))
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
