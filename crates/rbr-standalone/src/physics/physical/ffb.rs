//! The physical car's force feedback: the wheel's torque from the front tyres and the road's texture, in NGP's
//! units, and the steering axis's levers it takes them from.

use rerbr_car_contract::{CarPhysics, WorldQuery};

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
/// moves no motion and does not touch NGP's or the experimental force, and the road's texture (already in NGP's
/// units) is not scaled by it.
const FFB_LEVEL: f32 = 1.15;

impl Physical {
    /// Enable tyre force feedback with the surface sensitivity of this race.
    pub fn set_ffb(&mut self, sensitivity: f32) {
        self.ffb_sensitivity = Some(sensitivity);
    }

    /// The road's texture at `weight` (`--ffb-surface`; the pause menu's FORCE) from here on, or none.
    pub fn set_texture(&mut self, weight: Option<f32>) {
        self.texture = weight.map(rbr_ffb::surface_ffb::Texture::new);
    }

    /// Folds the step just taken into the road's texture: the synthetic sub-mesh profile's vertical force change at the
    /// surface's class about the steering axes, through [`rbr_ffb::surface_ffb`]'s filters, in NGP's torque units. The
    /// mesh term (the tyres' own forces through the levers, which NGP's texture adds because its torque filter drops
    /// them) is not added: the car's steering read already carries them unfiltered.
    pub(super) fn fold_texture(&self, dt: f32, world: &dyn WorldQuery) {
        use rbr_ffb::surface_ffb::{self, CarInputs, Step};
        let (Some(texture), Some(sensitivity)) = (&self.texture, self.ffb_sensitivity) else { return };
        let pose = self.car.pose();
        let wheels = self.car.wheels();
        let gains = self.car.steer_load_gains();
        // Each load increment goes through the very same linkage as this step's normal force.
        let synthetic = |s: f64| -> f32 {
            let mut torque = 0.0;
            for (i, gain) in gains.iter().enumerate() {
                let w = &wheels[i];
                if !w.on_ground {
                    continue;
                }
                let class = w.surface.map_or(0, |tag| world.surface(tag).class);
                let g0 = surface_ffb::roughness([class; 2], 0.0, 0.0);
                let stiffness = self.car.tyre_vertical_stiffness(i, w.load);
                torque += gain * surface_ffb::force_change(stiffness, surface_ffb::elevation(g0, s, i), w.load);
            }
            torque
        };
        let forward: f32 = pose.velocity.iter().zip(pose.forward()).map(|(v, f)| v * f).sum();
        let car = CarInputs { max_torque: sensitivity, forward_speed: forward };
        // The column torque's sign, with NGP's units' scale (the road profile's calibration: `FFB_SCALE` is the tyres').
        texture.step(Step { mesh: 0.0, synthetic: &synthetic }, car, dt);
    }

    /// The force the wheel gets, in [-1, 1] before the player's settings: the front tyres' torque
    /// ([`rbr_ffb::tyre_ffb::physical_torque`]) and the road's texture through NGP's curve at the car's sensitivity; 0 without
    /// [`Physical::set_ffb`]. NGP's curve is only the encoding to the wheel thread: `rbr_input::ffb::shape` inverts it
    /// to the line the driver feels, always on this car (the viewer reads `--physics physical`).
    pub fn wheel_force(&self) -> f32 {
        let Some(sensitivity) = self.ffb_sensitivity else { return 0.0 };
        rbr_physics::car_body::ffb_curve::curve(self.wheel_torque(), false, sensitivity)
    }

    /// The road's texture torque before the curve (0 without it).
    pub fn texture_torque(&self) -> f32 {
        self.texture.as_ref().map_or(0.0, rbr_ffb::surface_ffb::Texture::torque)
    }

    /// The front tyres' torque and the road's texture before the curve, in its units (0 without
    /// [`Physical::set_ffb`]).
    pub fn wheel_torque(&self) -> f32 {
        let texture = self.texture_torque();
        self.ffb_sensitivity.map_or(0.0, |_| column_torque(self.car.steering().steering_torque, texture))
    }
}

/// The wheel's torque before NGP's curve: the car's column torque in NGP's units at the force feedback's level
/// ([`FFB_LEVEL`]), plus the road's texture as it is.
fn column_torque(steering_torque: f32, texture: f32) -> f32 {
    rbr_ffb::tyre_ffb::physical_torque(steering_torque, FFB_SCALE * FFB_LEVEL) + texture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_scales_the_tyres_torque_and_not_the_texture() {
        for t in [-80.0_f32, -3.0, 0.0, 12.5, 250.0] {
            assert_eq!(column_torque(t, 0.0), t * FFB_SCALE * FFB_LEVEL);
            assert_eq!(column_torque(t, 7.0), t * FFB_SCALE * FFB_LEVEL + 7.0);
        }
    }
}
