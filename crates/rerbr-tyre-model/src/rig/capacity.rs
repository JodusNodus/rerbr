//! Grip in a particular force direction on the wheel rig.
use crate::wheel::{Brush, Force, Input, Tyre};

/// Approximate maximum sustained contact force (N) along the measured (forward, left) vector.
/// Keep the tyre as it was just before contact and the contact speed, load, inclination and ground.
/// Sweep slip ratio from lock to twice free rolling and slip angle through ±45°. The actual force
/// may briefly exceed this steady estimate. No direction at zero force, no rig comparison at
/// walking pace, in reverse, without load or after a state reset.
pub fn capacity(tyre: &Brush, x: &Input, actual: &Force) -> Option<f32> {
    let v = libm::hypotf(x.v_forward, x.v_left);
    let force = libm::hypotf(actual.forward, actual.left);
    if actual.lost || x.load <= 1.0 || x.v_forward <= 0.0 || v < 3.0 || force == 0.0 {
        return None;
    }
    let direction = [actual.forward / force, actual.left / force];
    let peak = sweep(tyre, x, v, direction, 24);
    (peak > 0.0 && peak.is_finite()).then_some(peak)
}

/// Intersect each edge of the slip grid in force space with the requested ray. Projecting
/// the largest force onto that ray would credit a tyre for force it supplies in another direction.
fn crossing([along, across]: [f32; 2], [other, offset]: [f32; 2]) -> f32 {
    if across == 0.0 && offset == 0.0 {
        along.max(other)
    } else if (across <= 0.0 && offset >= 0.0) || (across >= 0.0 && offset <= 0.0) {
        along + (other - along) * (across / (across - offset))
    } else {
        0.0
    }
}

fn sweep(tyre: &Brush, x: &Input, speed: f32, [dx, dy]: [f32; 2], n: i32) -> f32 {
    // Concentrate the grid near rolling, where the peaks on ice are narrow.
    let axis = |i: i32| {
        let t = i as f32 / n as f32;
        t * t.abs()
    };
    let radius = tyre.rolling_radius(x.radius);
    let mut previous = vec![[0.0; 2]; (2 * n + 1) as usize];
    let mut peak = 0.0_f32;
    for i in -n..=n {
        let tangent = axis(i);
        let v_forward = speed / (1.0 + tangent * tangent).sqrt();
        let v_left = v_forward * tangent;
        let mut last = None;
        for (j, above) in (-n..=n).zip(&mut previous) {
            let spin = v_forward * (1.0 + axis(j)) / radius;
            // The carcass integrates a held slip by exact exponential. Give it two seconds
            // in one step. The tread updates only after the force, on a disposable copy.
            let mut probe = tyre.clone();
            probe.reset();
            let f = probe.contact(&Input { dt: 2.0, v_forward, v_left, spin, ..*x });
            let point = [dx * f.forward + dy * f.left, dx * f.left - dy * f.forward];
            if i > -n {
                peak = peak.max(crossing(*above, point));
            }
            if let Some(left) = last {
                peak = peak.max(crossing(left, point));
            }
            *above = point;
            last = Some(point);
        }
    }
    peak
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::settle;
    use crate::wheel::{default_compound, Surface};

    fn rolling(tyre: &Brush) -> Input {
        Input {
            dt: 1.0 / 720.0,
            load: 4000.0,
            radius: 0.315,
            width: 0.20,
            surface: Surface::hard(2, 1.3),
            ..Input::rolling([18.0, 0.0], tyre.rolling_radius(0.315))
        }
    }

    #[test]
    fn small_slip_leaves_capacity_and_a_settled_peak_uses_it() {
        let tyre = Brush::new(default_compound());
        let x = rolling(&tyre);
        let side = |angle: f32| {
            let (s, c) = angle.to_radians().sin_cos();
            let x = Input { spin: x.spin * c, v_forward: x.v_forward * c, v_left: x.v_forward * s, ..x };
            settle(&mut tyre.clone(), &x, 720)
        };
        let small = side(0.3);
        let peak = capacity(&tyre, &x, &small).unwrap();
        assert!(small.left.abs() < peak * 0.2);
        let held = (1..=90).map(|i| side(i as f32 * 0.5).left.abs()).fold(0.0, f32::max);
        assert!((held / peak - 1.0).abs() < 0.01, "held {held}, estimated {peak}");
    }

    #[test]
    fn combined_braking_cannot_borrow_the_larger_pure_side_peak() {
        let mut compound = default_compound();
        compound.grip.tarmac.dry.brake *= 0.5;
        let tyre = Brush::new(compound);
        let x = rolling(&tyre);
        let along = |forward, left| capacity(&tyre, &x, &Force { forward, left, ..Force::default() }).unwrap();
        let brake = along(-1.0, 0.0);
        let mixed = along(-1.0, 1.0);
        let side = along(0.0, 1.0);
        assert!(brake < mixed && mixed < 0.8 * side, "{brake} {mixed} {side}");
        assert!((along(-8.0, -8.0) - mixed).abs() < 1.0);
    }

    #[test]
    fn no_utilisation_without_a_direction_or_a_loaded_moving_contact() {
        let tyre = Brush::new(default_compound());
        let x = rolling(&tyre);
        let f = Force { forward: 10.0, ..Force::default() };
        assert_eq!(capacity(&tyre, &x, &Force::default()), None);
        assert_eq!(capacity(&tyre, &Input { load: 0.0, ..x }, &f), None);
        assert_eq!(capacity(&tyre, &Input { v_forward: 0.0, ..x }, &f), None);
    }
}
