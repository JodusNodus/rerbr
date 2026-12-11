//! NGP's tyre behind the car-neutral interface ([`rerbr_tyre_model::wheel::Tyre`]): the port's patch forces
//! (`rbr_physics::tyre::patch_forces` with its friction limits) adapted to the car's inputs and signs, on a
//! [`Wheel`]'s tables. This is NGP's tyre physics as a model for our car, not the port's step: the patch
//! forces are evaluated directly at each step (no carcass-deflection transient, no sticking clamp, no soil
//! forces, no temperature or wear — the inputs a car-neutral step does not carry), the patch length comes
//! from the wheel's vertical solve at the load, and rolling resistance is the brush default compound's
//! smooth drag (NGP's is a step term outside the patch forces). A run on this tyre still shows the car's own
//! error apart from the tyre model's.

use crate::fit;
use crate::pack::vertical_of;
use crate::Wheel;
use rbr_physics::tyre::patch_forces::{patch_forces, PatchInput};
use rerbr_tyre_model::brush;
use rerbr_tyre_model::wheel::{Force, Input, Tyre};

/// NGP's tyre on one wheel's tables.
#[derive(Clone, Debug)]
pub struct Ngp {
    wheel: Wheel,
    rolling_resistance: f32,
}

impl Ngp {
    pub fn new(wheel: &Wheel) -> Ngp {
        Ngp { wheel: wheel.clone(), rolling_resistance: rerbr_tyre_model::wheel::default_compound().rolling_resistance }
    }

    /// The wheel's per-class friction factor at `class` and wetness (NGP's form over the wheel's tables;
    /// 1 where the wheel states none), blended over a hit's two classes.
    fn class_factor(&self, class: u32, wetness: f32) -> f32 {
        let base = self.wheel.class_friction.get(class as usize).copied().unwrap_or(0.0);
        if base == 0.0 {
            return 1.0;
        }
        let slope = self.wheel.class_wet_slope.get(class as usize).copied().unwrap_or(0.0);
        base + slope * (self.wheel.design_wetness - wetness).abs()
    }
}

impl Tyre for Ngp {
    fn reset(&mut self) {}

    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        rerbr_tyre_model::wheel::loaded_radius(f64::from(radius), f64::from(load.max(0.0)), &vertical_of(&self.wheel))
            as f32
    }

    fn contact(&mut self, x: &Input) -> Force {
        let vertical = vertical_of(&self.wheel);
        let loaded = rerbr_tyre_model::wheel::loaded_radius(f64::from(x.radius), f64::from(x.load), &vertical) as f32;
        if x.load <= 1.0 || x.radius <= 0.0 || x.dt <= 0.0 || self.wheel.load_axis.is_empty() {
            return Force { loaded_radius: x.radius.max(loaded), ..Force::default() };
        }
        let Ok((weight, tables, cornering_stiffness, traction_stiffness)) = fit::blend_at(&self.wheel, x.load) else {
            return Force { loaded_radius: loaded, ..Force::default() };
        };
        let wetness = x.surface.wetness;
        let blend = x.surface.blend.clamp(0.0, 1.0);
        let factor = (1.0 - blend) * self.class_factor(x.surface.class[0], wetness)
            + blend * self.class_factor(x.surface.class[1], wetness);
        // The patch length at the load: the contact solve's half-length from the penetration.
        let pen = (x.radius - loaded).max(0.0);
        let half = ((2.0 * x.radius - pen) * pen).max(0.0).sqrt();
        let out = patch_forces(&PatchInput {
            speed: (x.v_forward * x.v_forward + x.v_left * x.v_left).sqrt(),
            lateral_velocity: x.v_left,
            longitudinal_velocity: -x.v_forward,
            spin: x.spin,
            effective_radius: x.radius,
            static_friction: x.surface.friction_static * factor,
            kinetic_friction: x.surface.friction_kinetic * factor,
            reference_friction: if self.wheel.reference_friction > 0.0 { self.wheel.reference_friction } else { 1.0 },
            normal_force: x.load,
            cornering_stiffness,
            traction_stiffness,
            inclination_sin: x.camber_sin,
            patch_length: 2.0 * half,
            sink_depth: 0.0,
            weight,
            tables,
        });
        if !out.longitudinal_force.is_finite() || !out.lateral_force.is_finite() {
            return Force { loaded_radius: loaded, ..Force::default() };
        }
        // Our signs: the patch's longitudinal force opposes driving's slip (negative driving), the lateral
        // force opposes sliding (negative sliding left), as the brush's do.
        let rr = self.rolling_resistance * x.load * x.v_forward / (x.v_forward * x.v_forward + 0.25).sqrt();
        let vr = f64::from(x.spin * x.radius).abs().max(brush::V_MIN);
        let camber_slip = brush::camber_slip_velocity(f64::from(x.camber_sin), f64::from(x.spin * x.radius));
        Force {
            forward: -out.longitudinal_force - rr,
            left: out.lateral_force,
            moment_up: -out.pneumatic_trail * out.lateral_force,
            long_slip: ((f64::from(x.spin * x.radius - x.v_forward)) / vr) as f32,
            lat_slip: ((f64::from(x.v_left) + camber_slip) / vr) as f32,
            loaded_radius: loaded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rerbr_tyre_model::wheel::Surface;

    fn rolling(speed: f32, alpha: f32) -> Input {
        let (s, c) = alpha.sin_cos();
        Input {
            dt: 0.007,
            load: 4000.0,
            v_forward: speed * c,
            v_left: speed * s,
            spin: speed * c / 0.3,
            radius: 0.3,
            width: 0.2,
            camber_sin: 0.0,
            surface: Surface {
                class: [2, 2],
                blend: 0.0,
                friction_static: 1.3,
                friction_kinetic: 1.04,
                wetness: 0.0,
                soil_depth: 0.0,
            },
        }
    }

    #[test]
    fn ngp_forces_oppose_sliding_in_the_car_signs_without_a_transient() {
        let mut t = Ngp::new(&crate::fit::tests::wheel());
        let straight = t.contact(&rolling(15.0, 0.0));
        assert!(straight.forward < 0.0 && straight.forward > -300.0, "{straight:?}");
        let driving = t.contact(&Input { spin: rolling(15.0, 0.0).spin * 1.1, ..rolling(15.0, 0.0) });
        assert!(driving.forward > 1000.0 && driving.long_slip > 0.05, "{driving:?}");
        let braking = t.contact(&Input { spin: rolling(15.0, 0.0).spin * 0.85, ..rolling(15.0, 0.0) });
        assert!(braking.forward < -1000.0, "{braking:?}");
        let slide = t.contact(&rolling(15.0, 5f32.to_radians()));
        assert!(slide.left < -500.0 && slide.lat_slip > 0.05, "{slide:?}");
        // No transient state: the same input answers the same force, and a reset changes nothing.
        let (a, b) = (t.contact(&rolling(15.0, 0.1)), t.contact(&rolling(15.0, 0.1)));
        assert_eq!((a.forward, a.left, a.moment_up), (b.forward, b.left, b.moment_up));
        // At the peak slip the lateral force is of NGP's friction level (the synthetic wheel's tables at a
        // unit-ish surface: static 1.3 over the wheel's reference 1).
        let peak = t.contact(&rolling(15.0, 10f32.to_radians()));
        assert!(peak.left.abs() / 4000.0 > 0.8 && peak.left.abs() / 4000.0 < 1.6, "{peak:?}");
    }
}
