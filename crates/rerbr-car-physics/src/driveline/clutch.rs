//! The friction clutch: the pedal's bite-point curve. What the clutch passes is solved with the differentials and
//! brakes (`state/solve.rs`).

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
}
