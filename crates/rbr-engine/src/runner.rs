//! A throttle on each cylinder's own runner. The piston draws during its intake stroke alone and the short runner stores
//! little, so most of a cycle's air has to pass the plate in a quarter of the time. The engine's step keeps one mean
//! pressure: [`shares`] gives it the steady opening that fills the cylinders as much. A throttle before a plenum, which
//! the cylinders draw from in turn, has none of this. `harness/runner_check.py` holds it against two race cars' logs.
//!
//! A narrower place in the runner, such as a carburettor's choke, is left out. As a second orifice it gives none of its
//! pressure back, and the fit makes up at full pedal what that costs. A venturi gives most of it back, but by how much
//! no source says for these cars.

use crate::curve::Curve;
use crate::engine::residual;
use crate::gas::psi;
use crate::solve::root;
use libm::{exp, sin};
use std::f64::consts::PI;

/// The runner's volume from the plate to the valve over the cylinder's displacement (guess).
pub const VOLUME: f64 = 0.3;
/// The share of the cycle a cylinder draws in: the intake stroke. Its demand follows the piston's speed, a half sine
/// (inferred: valve overlap, the late closing and pressure waves are left out).
const STROKE: f64 = 0.25;
/// Steps a cycle, and the most cycles to a periodic one.
const STEPS: usize = 240;
const CYCLES: usize = 60;
/// The table's range in ln(capacity) and its intervals: choked throughout below, a constant share above (settings).
const TABLE: (f64, f64, usize) = (-2.0, 7.0, 90);

/// The share of its opening a runner's throttle is worth to a steady flow, at compression ratio `r_c`, over ln(capacity):
/// the capacity is C_D·A·√(RT) over the volume the cylinders would take in a second at the pressure before the throttle.
pub fn shares(r_c: f64) -> Curve {
    let (low, high, n) = TABLE;
    let at = |i: usize| low + (high - low) * i as f64 / n as f64;
    Curve((0..=n).map(|i| (at(i), share(exp(at(i)), r_c))).collect())
}

/// The charge a cylinder takes a cycle, over what it would at the outside pressure: the runner's mass balance around the
/// cycle until it repeats. Pressures are over the outside air's, which the exhaust is taken to be at.
fn charge(capacity: f64, r_c: f64) -> f64 {
    let open = (STEPS as f64 * STROKE) as usize;
    let h = 1.0 / (STEPS as f64 * VOLUME);
    // The midpoints of a half sine sum to 1/sin(π/2n): the peak that makes the cycle's demand exactly 1. A nearly open
    // throttle's whole pressure drop is smaller than the integral's own error.
    let peak = STEPS as f64 * sin(PI / (2 * open) as f64);
    let (mut p, mut mass) = (1.0, 0.0);
    for _ in 0..CYCLES {
        let start = p;
        mass = 0.0;
        for i in 0..STEPS {
            let draw = if i < open { peak * sin(PI * (i as f64 + 0.5) / open as f64) } else { 0.0 };
            // Backward Euler: stable where the nearly open plate fills the runner within a step.
            p = root(0.0, 1.0, |q| q - p - h * (capacity * psi(q) - draw * demand(q, r_c)), 1e-10, 1e-12);
            mass += draw * demand(p, r_c) / STEPS as f64;
        }
        if (p - start).abs() < 1e-7 {
            break;
        }
    }
    mass
}

/// The charge at a constant runner pressure `p`, over that at the outside pressure.
fn demand(p: f64, r_c: f64) -> f64 {
    p * residual(r_c, 1.0 / p.max(1e-9))
}

/// The opening, over the throttle's own, that gives [`charge`] at a steady flow.
fn share(capacity: f64, r_c: f64) -> f64 {
    let mass = charge(capacity, r_c);
    let p = root(0.0, 1.0, |p| demand(p, r_c) - mass, 1e-13, 0.0);
    (mass / (capacity * psi(p))).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shut_throttle_passes_all_it_can_and_an_open_one_is_held_to_the_stroke() {
        let shares = shares(11.0);
        // Choked through the whole cycle the flow does not know when the cylinder draws.
        assert!((shares.at(-2.0) - 1.0).abs() < 1e-3, "{:?}", shares.0[0]);
        // A wider throttle always passes more.
        assert!(shares.0.windows(2).all(|w| exp(w[1].0) * w[1].1 > exp(w[0].0) * w[0].1), "{:?}", shares.0);
        // Wide open the runner follows the draw. Where Ψ is linear in the pressure drop, the mean drop the cylinder sees
        // is the draw's mean square over its mean, π²/8 over the stroke's share of the cycle.
        let (last, bound) = (shares.at(7.0), STROKE * 8.0 / (PI * PI));
        assert!((last / bound - 1.0).abs() < 0.03, "{last} against {bound}");
    }

    #[test]
    fn the_table_is_fine_enough() {
        let shares = shares(11.0);
        for x in [-0.33, 0.71, 1.27, 2.09, 3.33, 4.51] {
            let exact = share(exp(x), 11.0);
            assert!((shares.at(x) / exact - 1.0).abs() < 0.01, "at {x}: {} against {exact}", shares.at(x));
        }
    }
}
