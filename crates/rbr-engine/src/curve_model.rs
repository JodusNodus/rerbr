//! The `curve` model: the plain torque-curve engine, behind the same [`Model`] interface as `realistic` and with
//! no NGP wrapper involved (the physical car's engine, `notes/physical-car.md` "Alignment after slice 2").
//!
//! It is slice 1's curve engine from `rerbr-car-physics` moved here, with its guessed closed-throttle braking
//! replaced by the car's brake coefficient: the full-throttle curve times the throttle (cut to the car's
//! shift-cut share while a shift runs, and to nothing at or over the rev limit), less closed-throttle braking
//! `(1 - throttle) · brake_coefficient · max_torque · (speed / rev limit)`, so the braking at the limit under a
//! closed throttle is the coefficient's share of peak torque and it tapers linearly to nothing at a standstill.
//! The idle hold is the slice-1 governor (a clamped gain on the speed error below idle, acting under 5 %
//! throttle): the model's own constants, not the car's data. It only adds torque: an idle valve opens below idle and
//! is shut above it, where the closed-throttle braking is the whole of the engine's drag (the governor pulling at its
//! clamp above idle had trebled the engine braking on a lift, 0.35 of peak torque on top of the coefficient's). Air pressure, temperature and the turbo are not
//! read: a curve already states the torque the fitted engine makes.

use crate::{Inputs, Model, Params};

/// The idle governor's gain, N·m per rad/s of speed error (guess).
const IDLE_GAIN: f32 = 2.0;
/// The idle hold's most torque, as a share of peak torque (guess).
const IDLE_MAX_FRACTION: f32 = 0.35;
/// The throttle under which the idle hold acts (guess: ECUs call the pedal closed under 0.5 to 1 %, Link and MoTeC,
/// older road systems under 5 to 10 %, msextra.com).
const IDLE_PEDAL: f32 = 0.05;
/// Friction fades in over this speed, rad/s, as in `realistic` (inferred: no stiction at rest).
const FRICTION_FADE: f32 = 5.0;

fn positive(v: f32, default: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        default
    }
}

/// The curve engine for one car: its full-throttle curve in N·m, the limit and idle speeds, the
/// closed-throttle brake coefficient (a share of peak torque at the rev limit) and the shift-cut share.
#[derive(Clone, Debug)]
pub struct CurveModel {
    /// Full-throttle torque knots `(rad/s, N·m)`, ascending speed.
    knots: Vec<(f32, f32)>,
    max_torque: f32,
    rev_limit: f32,
    idle_speed: f32,
    brake_coefficient: f32,
    torque_cut: f32,
}

impl CurveModel {
    /// The model for `params`, with the same fallbacks the `realistic` calibration uses where a value is
    /// missing or not finite.
    pub fn new(params: &Params) -> Self {
        let max_torque = positive(params.max_torque, 200.0);
        let mut knots: Vec<(f32, f32)> = params
            .torque_knots
            .iter()
            .filter(|k| k.0.is_finite() && k.1.is_finite() && k.0 >= 0.0)
            .map(|&(w, t)| (w, t.max(0.0) * max_torque))
            .collect();
        knots.dedup_by(|b, a| b.0 <= a.0);
        let rad_s_per_rpm = std::f32::consts::TAU / 60.0;
        Self {
            knots,
            max_torque,
            rev_limit: positive(params.rev_limit, 7000.0 * rad_s_per_rpm),
            idle_speed: positive(params.idle_speed, 1000.0 * rad_s_per_rpm),
            brake_coefficient: positive(params.brake_coefficient, 0.25),
            torque_cut: if params.torque_cut.is_finite() { params.torque_cut.clamp(0.0, 1.0) } else { 1.0 },
        }
    }

    /// Full-throttle torque, N·m, at the crank speed, rad/s (the curve's ends held).
    fn torque_at(&self, rad_s: f32) -> f32 {
        let p = &self.knots;
        let Some(&(x0, y0)) = p.first() else { return 0.0 };
        if !rad_s.is_finite() || rad_s <= x0 {
            return y0;
        }
        match p.iter().position(|k| k.0 >= rad_s) {
            None => p.last().map(|k| k.1).unwrap_or(0.0),
            Some(0) => p[0].1,
            Some(i) => {
                let (a, b) = (p[i - 1], p[i]);
                if b.0 <= a.0 {
                    b.1
                } else {
                    a.1 + (b.1 - a.1) * (rad_s - a.0) / (b.0 - a.0)
                }
            }
        }
    }
}

impl Model for CurveModel {
    fn torque(&mut self, input: &Inputs) -> f32 {
        let finite = |v: f32, default: f32| if v.is_finite() { v } else { default };
        let speed = finite(input.speed, 0.0);
        let throttle = finite(input.throttle, 0.0).clamp(0.0, 1.0);
        let damage = finite(input.damage, 1.0).clamp(0.0, 1.0);
        let at_limit = self.rev_limit > 0.0 && speed >= self.rev_limit;
        let mut drive = throttle;
        // Turned backwards, or stalled, it neither fires nor idles.
        let dead = input.stalled || speed < 0.0;
        if at_limit || dead {
            drive = 0.0;
        }
        if input.shift_cut {
            drive *= self.torque_cut;
        }
        let indicated = drive * self.torque_at(speed) * damage;
        let frac = if self.rev_limit > 0.0 { (speed / self.rev_limit).clamp(-1.0, 1.0) } else { 0.0 };
        let braking = (1.0 - throttle) * self.brake_coefficient * self.max_torque * frac;
        let friction = finite(input.friction, 0.0) * (speed / FRICTION_FADE).clamp(-1.0, 1.0);
        let idle = if throttle < IDLE_PEDAL && !at_limit && !dead {
            (IDLE_GAIN * (self.idle_speed - speed)).clamp(0.0, self.max_torque * IDLE_MAX_FRACTION)
        } else {
            0.0
        };
        indicated - braking - friction + idle
    }

    /// The closed-throttle braking at the limit, about what `realistic` holds. Guess.
    fn breakaway(&self) -> f32 {
        self.brake_coefficient * self.max_torque
    }

    fn restart(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> CurveModel {
        let rad_s = |rpm: f32| rpm * std::f32::consts::TAU / 60.0;
        let params = Params {
            torque_knots: vec![(rad_s(0.0), 0.5), (rad_s(1000.0), 0.75), (rad_s(4000.0), 1.0), (rad_s(7000.0), 0.8)],
            max_torque: 400.0,
            rev_limit: rad_s(7000.0),
            idle_speed: rad_s(1000.0),
            brake_coefficient: 0.25,
            torque_cut: 0.4,
            ..Params::default()
        };
        CurveModel::new(&params)
    }

    fn at(m: &mut CurveModel, speed_rpm: f32, throttle: f32) -> f32 {
        let rad_s = std::f32::consts::TAU / 60.0;
        m.torque(&Inputs { speed: speed_rpm * rad_s, throttle, damage: 1.0, ..Inputs::default() })
    }

    #[test]
    fn wide_open_throttle_follows_the_curve_and_the_limit_cuts_it() {
        let mut m = model();
        assert!((at(&mut m, 4000.0, 1.0) - 400.0).abs() < 1e-3);
        // Half throttle at 2000 rpm: half the curve there, less the closed share's braking.
        let half = 0.5 * (300.0 + 100.0 / 3.0) - 0.5 * 0.25 * 400.0 * (2000.0 / 7000.0);
        assert!((at(&mut m, 2000.0, 0.5) - half).abs() < 1e-3);
        assert_eq!(at(&mut m, 7000.0, 1.0), 0.0);
        assert_eq!(at(&mut m, 8000.0, 1.0), 0.0);
    }

    #[test]
    fn closed_throttle_braking_is_the_coefficient_at_the_limit_and_tapers() {
        let mut m = model();
        // At the idle speed the governor is 0 and the braking is the coefficient tapered by idle/limit.
        let idle_braking = at(&mut m, 1000.0, 0.0);
        assert!((idle_braking + 0.25 * 400.0 / 7.0).abs() < 0.1, "{idle_braking}");
        // Halfway to the limit the governor is shut (above idle): the braking alone.
        let mid = at(&mut m, 3500.0, 0.0);
        assert!((mid + 0.5 * 0.25 * 400.0).abs() < 0.1, "{mid}");
        // Below idle the governor holds, up to its clamp.
        assert!((at(&mut m, 0.0, 0.0) - 0.35 * 400.0).abs() < 0.1);
    }

    #[test]
    fn shift_cut_and_stall_cut_the_drive() {
        let mut m = model();
        let rad_s = std::f32::consts::TAU / 60.0;
        let cut = m.torque(&Inputs {
            speed: 4000.0 * rad_s,
            throttle: 1.0,
            damage: 1.0,
            shift_cut: true,
            ..Inputs::default()
        });
        assert!((cut - 0.4 * 400.0).abs() < 1e-3, "{cut}");
        let stalled =
            m.torque(&Inputs { speed: 4000.0 * rad_s, throttle: 1.0, damage: 1.0, stalled: true, ..Inputs::default() });
        assert_eq!(stalled, 0.0);
    }

    #[test]
    fn any_input_gives_finite_torque() {
        let mut m = model();
        for speed in [f32::NAN, f32::INFINITY, -100.0, 0.0, 1e9] {
            for throttle in [f32::NAN, -1.0, 0.0, 2.0] {
                let t = m.torque(&Inputs {
                    dt: 0.007,
                    speed,
                    throttle,
                    damage: f32::NAN,
                    friction: f32::INFINITY,
                    ..Inputs::default()
                });
                assert!(t.is_finite(), "{speed} {throttle}: {t}");
                m.restart();
            }
        }
    }
}
