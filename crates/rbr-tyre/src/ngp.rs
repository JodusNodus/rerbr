//! NGP's tyre behind the car-neutral interface ([`rerbr_tyre_model::wheel::Tyre`]): the port's patch forces
//! (`rbr_physics::tyre::patch_forces` with its friction limits) adapted to the car's inputs and signs, on a
//! [`Wheel`]'s tables. This is NGP's tyre physics as a model for our car, not the port's step: the sliding
//! patch forces are evaluated directly at each step (no sliding-deflection transient, no soil forces, no
//! temperature or wear — the inputs a car-neutral step does not carry), the patch length comes from the
//! wheel's vertical solve at the load, and rolling resistance is the brush default compound's smooth drag
//! (NGP's is a step term outside the patch forces). The low-speed sticking model is kept (the deflection and
//! torsion state integrated from the slip velocity and clamped to the friction circle, blended by the
//! contact speed): without it a locked wheel at walking pace is a limit cycle against the brakes, where the
//! original holds the car. A run on this tyre still shows the car's own error apart from the tyre model.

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
    /// The sticking model's lateral deflection, m, and torsion, rad; integrated from the slip velocity each
    /// contact and clamped to the friction circle (`rbr_physics::tyre::grip`'s shape, simplified to our
    /// signs; the camber growth term of the port's step is not carried).
    deflection: f32,
    torsion: f32,
    /// Whether the last contact clamped the state to the circle (the circle's radius then reads the static
    /// friction, as the port's does).
    clamped: bool,
}

impl Ngp {
    pub fn new(wheel: &Wheel) -> Ngp {
        Ngp {
            wheel: wheel.clone(),
            rolling_resistance: rerbr_tyre_model::wheel::default_compound().rolling_resistance,
            deflection: 0.0,
            torsion: 0.0,
            clamped: false,
        }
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

    fn clear(&mut self) {
        self.deflection = 0.0;
        self.torsion = 0.0;
        self.clamped = false;
    }
}

impl Tyre for Ngp {
    fn reset(&mut self) {
        self.clear();
    }

    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        rerbr_tyre_model::wheel::loaded_radius(f64::from(radius), f64::from(load.max(0.0)), &vertical_of(&self.wheel))
            as f32
    }

    fn contact(&mut self, x: &Input) -> Force {
        let vertical = vertical_of(&self.wheel);
        let loaded = rerbr_tyre_model::wheel::loaded_radius(f64::from(x.radius), f64::from(x.load), &vertical) as f32;
        if x.load <= 1.0 || x.radius <= 0.0 || x.dt <= 0.0 || self.wheel.load_axis.is_empty() {
            self.clear();
            return Force { loaded_radius: x.radius.max(loaded), ..Force::default() };
        }
        let Ok((weight, tables, cornering_stiffness, traction_stiffness)) = fit::blend_at(&self.wheel, x.load) else {
            self.clear();
            return Force { loaded_radius: loaded, ..Force::default() };
        };
        let wetness = x.surface.wetness;
        let blend = x.surface.blend.clamp(0.0, 1.0);
        let factor = (1.0 - blend) * self.class_factor(x.surface.class[0], wetness)
            + blend * self.class_factor(x.surface.class[1], wetness);
        let static_friction = x.surface.friction_static * factor;
        let kinetic_friction = x.surface.friction_kinetic * factor;
        // The patch length at the load: the contact solve's half-length from the penetration.
        let pen = (x.radius - loaded).max(0.0);
        let half = ((2.0 * x.radius - pen) * pen).max(0.0).sqrt();
        let speed = (x.v_forward * x.v_forward + x.v_left * x.v_left).sqrt();
        let out = patch_forces(&PatchInput {
            speed,
            lateral_velocity: x.v_left,
            longitudinal_velocity: -x.v_forward,
            spin: x.spin,
            effective_radius: x.radius,
            static_friction,
            kinetic_friction,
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
            self.clear();
            return Force { loaded_radius: loaded, ..Force::default() };
        }
        // The sticking state: the lateral deflection grows by the lateral slip velocity times dt, the torsion
        // by the spin slip (the longitudinal slip velocity over the radius less the spin, negated), as the
        // port's step grows them. The torsional stiffness takes the port's speed scaling (its full weight
        // beyond 10 m/s of contact speed, a tenth at rest).
        self.deflection += x.v_left * x.dt;
        let spin_slip = x.v_forward / x.radius - x.spin;
        self.torsion -= spin_slip * x.dt;
        let w = ((speed - 10.0) * 0.1).clamp(0.0, 1.0);
        let torsional = if self.wheel.carcass_stiffness_torsional > 0.0 {
            self.wheel.carcass_stiffness_torsional
        } else {
            traction_stiffness * x.radius * x.radius
        } * (w * 0.9 + 0.1);
        // The sticking forces in our signs: left = -deflection · cornering stiffness; forward from the
        // torsion spring ((-1/R) · torsion · stiffness in NGP's longitudinal sign, negated here).
        let stick_left = -self.deflection * cornering_stiffness;
        let stick_forward = self.torsion * torsional / x.radius;
        // The friction circle: beyond the radius (the static friction while clamped, else the kinetic) both
        // state words scale by the kinetic radius over the force's length, at most 1.
        let (stick_left, stick_forward) = {
            let limit = x.load * if self.clamped { static_friction } else { kinetic_friction };
            let force_sq = stick_forward * stick_forward + stick_left * stick_left;
            if force_sq > limit * limit {
                let scale = if force_sq > 1e-5 && x.load > 0.001 {
                    ((x.load * kinetic_friction) / force_sq.sqrt()).min(1.0)
                } else {
                    0.0
                };
                self.deflection *= scale;
                self.torsion *= scale;
                self.clamped = true;
                (-self.deflection * cornering_stiffness, self.torsion * torsional / x.radius)
            } else {
                self.clamped = false;
                (stick_left, stick_forward)
            }
        };
        // The models' weights by the contact speed (the port's `weigh_models`): sliding above 2 m/s, sticking
        // at 1 m/s or below, blended between.
        let sliding_weight = if speed >= 2.0 {
            1.0
        } else if speed >= 1.0 {
            speed - 1.0
        } else {
            0.0
        };
        let sticking_weight = 1.0 - sliding_weight;
        // Our signs for the sliding forces: the patch's longitudinal force opposes driving's slip (negative
        // driving), the lateral force opposes sliding (negative sliding left), as the brush's do.
        let rr = self.rolling_resistance * x.load * x.v_forward / (x.v_forward * x.v_forward + 0.25).sqrt();
        let left = sticking_weight * stick_left + sliding_weight * out.lateral_force;
        let vr = f64::from(x.spin * x.radius).abs().max(brush::V_MIN);
        let camber_slip = brush::camber_slip_velocity(f64::from(x.camber_sin), f64::from(x.spin * x.radius));
        Force {
            forward: sticking_weight * stick_forward - sliding_weight * out.longitudinal_force - rr,
            left,
            moment_up: -out.pneumatic_trail * left,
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

    fn wheel() -> Wheel {
        Wheel { carcass_stiffness_torsional: 80_000.0, ..crate::fit::tests::wheel() }
    }

    #[test]
    fn ngp_forces_oppose_sliding_in_the_car_signs_without_a_transient() {
        let mut t = Ngp::new(&wheel());
        let straight = t.contact(&rolling(15.0, 0.0));
        assert!(straight.forward < 0.0 && straight.forward > -300.0, "{straight:?}");
        let driving = t.contact(&Input { spin: rolling(15.0, 0.0).spin * 1.1, ..rolling(15.0, 0.0) });
        assert!(driving.forward > 1000.0 && driving.long_slip > 0.05, "{driving:?}");
        let braking = t.contact(&Input { spin: rolling(15.0, 0.0).spin * 0.85, ..rolling(15.0, 0.0) });
        assert!(braking.forward < -1000.0, "{braking:?}");
        let slide = t.contact(&rolling(15.0, 5f32.to_radians()));
        assert!(slide.left < -500.0 && slide.lat_slip > 0.05, "{slide:?}");
        // Above 2 m/s the sticking weight is 0: the same input answers the same force, reset or not.
        let (a, b) = (t.contact(&rolling(15.0, 0.1)), t.contact(&rolling(15.0, 0.1)));
        assert_eq!((a.forward, a.left, a.moment_up), (b.forward, b.left, b.moment_up));
        // At the peak slip the lateral force is of NGP's friction level (the synthetic wheel's tables at a
        // unit-ish surface: static 1.3 over the wheel's reference 1).
        let peak = t.contact(&rolling(15.0, 10f32.to_radians()));
        assert!(peak.left.abs() / 4000.0 > 0.8 && peak.left.abs() / 4000.0 < 1.6, "{peak:?}");
    }

    #[test]
    fn the_sticking_state_holds_a_locked_wheel_at_walking_pace() {
        let mut t = Ngp::new(&wheel());
        // A locked wheel (spin 0) sliding forward at 0.19 m/s: the torsion winds up over steps and the force
        // brakes, reaching the friction circle instead of answering the slide at full kinetic force at once.
        let locked = Input { spin: 0.0, ..rolling(0.19, 0.0) };
        let mut f = t.contact(&locked);
        assert!(f.forward < 0.0 && f.forward > -500.0, "first step {f:?}");
        for _ in 0..200 {
            f = t.contact(&locked);
        }
        assert!(f.forward < -3000.0, "wound up to the circle {f:?}");
        // At rest with the wheel held the deflection holds its force (the hold against the brakes' torque);
        // a spinning-up wheel (rim speed past the contact) unwinds it and the force turns driving.
        let held = t.contact(&Input { spin: 0.0, ..rolling(0.0, 0.0) });
        assert!(
            held.forward < -3000.0 && (held.forward - f.forward).abs() / f.forward.abs() < 0.1,
            "holds at rest {held:?} vs {f:?}"
        );
        let mut driving = held;
        for _ in 0..200 {
            driving = t.contact(&Input { spin: 1.0, ..rolling(0.0, 0.0) });
        }
        assert!(driving.forward > 1000.0, "unwound driving {driving:?}");
        t.reset();
        let cleared = t.contact(&Input { spin: 0.0, ..rolling(0.0, 0.0) });
        assert!(cleared.forward.abs() < 1.0, "reset clears the hold {cleared:?}");
    }
}
