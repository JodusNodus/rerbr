//! The puncture rule (ours; the game has no punctures): a tyre cut by a pinch of the wall against the rim's
//! edge. The tyre reports the pinch as the energy in its crushed layer over the energy that cuts it
//! (`rerbr_tyre_model::flat`, 1 at the limit); the rule is the impact rules' own shape: the level's threshold times the
//! pinch, drawn with the seeded spread of 0.9 to 1.1 ([`crate::rules`]'s functor value), against 1. At the level Off the
//! threshold is 0 and no tyre is cut; at Safe (0.2) it takes five times the limit, Reduced (0.7) 1.3 to 1.6 times, and
//! Realistic one with the draw between 0.91 and 1.11 times. A cut tyre is the tyre's part words falling
//! ([`DamageState::set_tyre_deflation`]); the seed steps only for a pinch that could cut (so a drive without one leaves the
//! seed, and with it every later impact's draw, as it was).
//!
//! For scale: a real 205/55R16 at 30 degrees is cut from 30 km/h on a 90 mm kerb and from 20 on a 110 mm one (patent
//! US10369849B2).

use crate::rules::{functor_value, next_draw};
use crate::state::{at, DamageState};

/// The smallest `threshold x pinch` a draw can turn into a cut: below `1 / 1.1` (the top of the game's spread) none
/// can.
const LEAST: f32 = 1.0 / 1.1;

/// Whether the pinch of `ratio` cuts the tyre of wheel `w`, which `leaking` already is not (a cut tyre is cut). Returns
/// the pinch `ratio` for the leak when it does (the tyre sets the leak's rate from it). One draw of the seed, taken only
/// when the pinch could cut.
pub fn pinch(state: &mut DamageState, leaking: bool, ratio: f32) -> Option<f32> {
    let scale = state.f32(at::THRESHOLD) * ratio;
    if leaking || !(scale > LEAST) {
        return None;
    }
    let (seed, draw) = next_draw(state.u32(at::SEED));
    state.set_u32(at::SEED, seed);
    (functor_value(draw, scale) > 1.0).then_some(ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Level;

    fn cuts(level: Level, ratio: f32, seed: u32) -> bool {
        pinch(&mut DamageState::new(level, seed), false, ratio).is_some()
    }

    #[test]
    fn no_tyre_is_cut_at_the_level_off_or_by_a_pinch_below_the_limit() {
        for seed in 0..200u32 {
            assert!(!cuts(Level::Off, 50.0, seed));
            assert!(!cuts(Level::Realistic, 0.9, seed));
            assert!(cuts(Level::Realistic, 1.2, seed));
        }
    }

    #[test]
    fn the_level_scales_the_pinch_that_cuts() {
        let count = |level, ratio| (0..2000u32).filter(|s| cuts(level, ratio, s * 7919 + 1)).count();
        // Around the limit a draw decides: some cut, some do not.
        let near = count(Level::Realistic, 1.0);
        assert!(near > 600 && near < 1400, "{near}");
        assert_eq!((count(Level::Reduced, 1.2), count(Level::Reduced, 1.7)), (0, 2000));
        assert_eq!((count(Level::Safe, 4.0), count(Level::Safe, 5.6)), (0, 2000));
    }

    #[test]
    fn a_leaking_tyre_is_not_cut_again_and_a_small_pinch_leaves_the_seed() {
        let mut s = DamageState::new(Level::Realistic, 77);
        assert_eq!(pinch(&mut s, true, 3.0), None);
        assert_eq!(pinch(&mut s, false, 0.5), None);
        assert_eq!(s.seed(), 77);
        assert!(pinch(&mut s, false, 3.0).is_some());
        assert_ne!(s.seed(), 77);
    }

    #[test]
    fn the_same_seed_cuts_the_same_and_the_words_carry_the_deflation() {
        let (mut a, mut b) = (DamageState::new(Level::Realistic, 5), DamageState::new(Level::Realistic, 5));
        let run = |s: &mut DamageState| (0..50).map(|_| pinch(s, false, 1.0).is_some()).collect::<Vec<_>>();
        assert_eq!(run(&mut a), run(&mut b));
        a.set_tyre_deflation(2, 0.37);
        assert!((a.tyre_deflation(2) - 0.37).abs() < 1e-6 && a.tyre_deflation(1) == 0.0);
        let back = DamageState::from_carried(a.to_carried());
        assert_eq!(back.tyre_deflation(2), a.tyre_deflation(2));
        a.set_tyre_deflation(2, 7.0);
        assert_eq!(a.tyre_deflation(2), 1.0);
    }
}
