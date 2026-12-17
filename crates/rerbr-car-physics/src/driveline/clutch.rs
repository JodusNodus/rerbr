//! The friction clutch: the pedal's bite-point curve and the stick-slip torque it passes (see the module doc of
//! [`super`]).

use crate::defaults;

/// The clutch pedal's bite-point curve: the share of full capacity at pedal position `pedal` (1 fully
/// pressed, 0 released). No capacity until the release passes [`defaults::CLUTCH_BITE_START`], full by
/// [`defaults::CLUTCH_BITE_END`]; between, over the window's fraction `x`, the cubic `x² (2 - x)`: a slow onset
/// at the kiss point (zero slope, the cushion spring), near-linear through the rest (slope 1.33 at its steepest)
/// and still rising at full (slope 1), the measured cushion-spring shape ([`defaults::CLUTCH_BITE_START`]).
pub(super) fn bite_fraction(pedal: f32) -> f32 {
    let released = (1.0 - pedal.clamp(0.0, 1.0) - defaults::CLUTCH_BITE_START)
        / (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START);
    let x = released.clamp(0.0, 1.0);
    x * x * (2.0 - x)
}

/// The pedal position whose [`bite_fraction`] is `fraction` (0..1): the clutch pedal an aid sets to ask for that share
/// of the clutch's capacity. The curve rises monotonically over its window, so the cubic's root is found by bisection;
/// 0 gives the pedal at the bite start, 1 a released pedal.
pub fn pedal_for_fraction(fraction: f32) -> f32 {
    let target = fraction.clamp(0.0, 1.0);
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let x = 0.5 * (low + high);
        if x * x * (2.0 - x) < target {
            low = x;
        } else {
            high = x;
        }
    }
    let x = 0.5 * (low + high);
    1.0 - (defaults::CLUTCH_BITE_START + x * (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START))
}

/// One step's clutch output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClutchOut {
    /// Transmitted crank torque this step, N·m (positive engine-to-wheels).
    pub torque: f32,
    /// The clutch stuck this step (the slip was brought to zero and held).
    pub locked: bool,
}

/// One step of the clutch, as a pure function of plain values (kept small and library-shaped: slip,
/// pedal, capacity and the two sides' inertias in; the transmitted torque and whether it locked out):
/// `engine_inertia` is the crank-side inertia and `output_coeff` the gearbox-output side's slip rate
/// per unit impulse (the caller derives it from the wheel inertias, ratio, efficiency and shares).
/// Karnopp stick-slip against the step's other torques already folded into `slip` (the predicted slip
/// after engine and wheel torques): the impulse that would bring the slip to zero this step is
/// `needed = slip / (1/engine_inertia + output_coeff)`. Inside the stick band the clutch sticks
/// (`locked`) if that impulse is under the pedal-shaped capacity x dt and breaks away at capacity
/// otherwise; outside the band it slides at capacity with the slip's sign, limited to `needed` so one
/// step never reverses the slip. Both branches are the one clamp, written out so the stick/slide
/// decision reads as it is. Because the impulse never overshoots equalising the slip, the clutch is
/// dissipative and stable at any step the frozen other torques are (checked at 1/720 s and at the 7 ms
/// test step in the unit tests). The returned torque is that impulse over the step, for the shaft.
pub fn clutch(slip: f32, pedal: f32, capacity: f32, engine_inertia: f32, output_coeff: f32, dt: f32) -> ClutchOut {
    let zero = ClutchOut { torque: 0.0, locked: false };
    let coeff = if engine_inertia > 0.0 { 1.0 / engine_inertia + output_coeff.max(0.0) } else { 0.0 };
    let capacity = capacity * bite_fraction(pedal);
    if coeff <= 0.0 || capacity <= 0.0 || dt <= 0.0 || !slip.is_finite() {
        return zero;
    }
    let needed = slip / coeff;
    let limit = capacity * dt;
    let impulse = if slip.abs() <= defaults::CLUTCH_STICK_BAND_RAD_S {
        needed.clamp(-limit, limit)
    } else {
        slip.signum() * limit.min(needed.abs())
    };
    ClutchOut { torque: impulse / dt, locked: impulse.abs() >= needed.abs() - 1e-9 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bite_curve_is_dead_then_slow_then_near_linear_to_full() {
        assert_eq!(bite_fraction(1.0), 0.0, "fully pressed: no capacity");
        assert_eq!(bite_fraction(1.0 - defaults::CLUTCH_BITE_START), 0.0, "contact at the bite start");
        assert_eq!(bite_fraction(0.0), 1.0, "fully released: full capacity");
        let at = |x: f32| {
            bite_fraction(
                1.0 - (defaults::CLUTCH_BITE_START + x * (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START)),
            )
        };
        assert!((at(0.5) - 0.375).abs() < 1e-6, "mid {}", at(0.5));
        // Slow onset: the first tenth of the window gives about 2 % of capacity, under its linear share.
        assert!(at(0.1) < 0.02 && at(0.1) > 0.0, "onset {}", at(0.1));
        // Still rising at full: the last tenth of the window adds about a tenth of capacity (smoothstep's 3 %).
        assert!(1.0 - at(0.9) > 0.09, "end slope {}", 1.0 - at(0.9));
        // Monotone through the window.
        assert!((0..=100).map(|k| at(k as f32 / 100.0)).collect::<Vec<_>>().windows(2).all(|w| w[1] >= w[0]));
        assert!(bite_fraction(0.3) > bite_fraction(0.4) && bite_fraction(0.4) > 0.0);
        assert_eq!(bite_fraction(0.5), 0.0, "still in the dead travel just before the bite");
    }

    #[test]
    fn the_pedal_for_a_share_of_capacity_inverts_the_bite_curve() {
        for k in 0..=20 {
            let share = k as f32 / 20.0;
            let got = bite_fraction(pedal_for_fraction(share));
            assert!((got - share).abs() < 1e-4, "asked {share}, the pedal gives {got}");
        }
        // The ends: a share of nothing sits at the bite start (still no capacity), all of it at the window's end.
        assert!((pedal_for_fraction(0.0) - (1.0 - defaults::CLUTCH_BITE_START)).abs() < 1e-5);
        assert!((pedal_for_fraction(1.0) - (1.0 - defaults::CLUTCH_BITE_END)).abs() < 1e-5);
    }

    #[test]
    fn the_clutch_sticks_under_capacity_and_slides_at_it() {
        // The pure function's terms: engine inertia 0.25 and output coeff 1 (total coeff 5), capacity
        // 100 N m for 10 ms at a released pedal, so the cap impulse is 1.0 N m s.
        let at = |slip: f32| clutch(slip, 0.0, 100.0, 0.25, 1.0, 0.01);
        // Inside the band, a needed impulse under the cap sticks and transmits exactly the demand:
        // slip 2 needs 0.4 N m s, a torque of 40 over 10 ms.
        let out = at(2.0);
        assert!((out.torque - 40.0).abs() < 1e-4 && out.locked, "{out:?}");
        // Outside the band, sliding at capacity with the slip's sign, either way, not locked.
        let out = at(100.0);
        assert!((out.torque - 100.0).abs() < 1e-4 && !out.locked, "{out:?}");
        let out = at(-100.0);
        assert!((out.torque + 100.0).abs() < 1e-4 && !out.locked, "{out:?}");
        // A pressed pedal (in the bite curve's dead travel) transmits nothing; so does no capacity.
        assert_eq!(clutch(100.0, 1.0, 100.0, 0.25, 1.0, 0.01), ClutchOut { torque: 0.0, locked: false });
        assert_eq!(clutch(100.0, 0.0, 0.0, 0.25, 1.0, 0.01).torque, 0.0);
        // Breakaway inside the band: slip 3 (the band edge) needs 0.6 N m s, over a 10 N m capacity's
        // 0.1 N m s cap for 10 ms, so it slides at that capacity instead of sticking.
        let out = clutch(3.0, 0.0, 10.0, 0.25, 1.0, 0.01);
        assert!((out.torque - 10.0).abs() < 1e-4 && !out.locked, "{out:?}");
        // The torque never reverses the slip in one step: the impulse it implies is at most the
        // impulse that would bring the slip to zero.
        for slip in [-50.0f32, -2.0, 0.0, 2.0, 50.0] {
            let j = at(slip).torque * 0.01;
            assert!(j.abs() <= (slip / 5.0).abs() + 1e-6, "{slip}: {j} overshoots equalising");
        }
    }
}
