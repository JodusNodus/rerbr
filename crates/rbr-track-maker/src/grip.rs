//! Grip across and along the road, by the collision's surface ids alone. NGP's static friction (`materials` example):
//! the road's own `Tarmac_Fine_Clean` 37 at 1.300, the paved edge's `Fine_Sprinkled` 45 at 1.268 (-2.5 %), damp
//! shade's `Fine_Covered` 53 at 1.235 (-5 %), dirty stretches' `Coarse_Covered` 85 at 1.188 (-8.7 %); beside the edge
//! the open verge's `Dirt_Hard` 133 at 0.840 and the woods' `141` at 0.800, over the grass 113 at 0.700. So grip falls
//! from the middle outwards, and every verge id lies under every tarmac one. Each lies where the drawn road already
//! shows it: dirt at the aprons of side-road and track mouths, leaves under the crowns where the road's leaf level is
//! up, damp where the look has a patch, the grit band [`OPEN_BAND`] of the verge painted in the open; a patched or
//! rough stretch of the road look is the medium or coarse tarmac ([`WORN`]).
use crate::leaffall::noise;

pub const EDGE: u32 = 45;
pub const DAMP: u32 = 53;
pub const DIRTY: u32 = 85;
/// An unpaved stretch of the stage road (a hand-set section's `grip`): `Gravel_Fine_Shallow_Dry` and `Dirt_Hard_Dry`,
/// the ids `--yards` lays on drives and tracks.
pub const GRAVEL: u32 = 17;
pub const DIRT: u32 = 133;
/// The lane's id by the road's wear variant (`roadwear`), `None` the road's own: a patched stretch `Tarmac_Medium_Clean`
/// (-1.9 %), a rough one `Tarmac_Coarse_Clean` (-3.8 %), whose bumps are 1.6 and 2 times the fine tarmac's. Their paved
/// edge is the same family's sprinkled id, [`SPRINKLED`] over it.
pub const WORN: [Option<u32>; crate::roadwear::VARIANTS] = [None, None, Some(65), Some(69), None, None];
const SPRINKLED: u32 = 8;
pub const VERGE_OPEN: u32 = 133;
pub const VERGE_WOOD: u32 = 141;
/// The ids this adds, for the tally.
pub const IDS: [u32; 9] = [EDGE, DAMP, DIRTY, VERGE_OPEN, VERGE_WOOD, 65, 69, 65 + SPRINKLED, 69 + SPRINKLED];

/// Metres a mouth's dirt covers either side of its middle (the apron's drawn half length, `look::MOUTH_LENGTH / 2`),
/// and over how many metres more it thins out.
const APRON: f64 = 5.5;
const TAIL: f64 = 5.;
/// Crown coverage from which the road lies under leaves (the lane's own is thin: the crowns are cleared by it).
const WOOD: f32 = 0.25;
/// Metres outside the paved edge the verge's dirt reaches: the drawn grit band (`verge::OPEN_OUT` 0.7, a metre cell's
/// centroid) and the woods' band (`verge::OUTSIDE`).
const OPEN_BAND: f64 = 0.9;
const WOOD_BAND: f64 = 1.2;

/// What lies on the road to be dirty: where, in the course's arc lengths.
pub struct Grip<'a> {
    /// Arcs of the mouths of side roads, tracks and yards.
    pub mouths: Vec<f64>,
    /// The look's damp ranges.
    pub damps: Vec<(f64, f64)>,
    /// Whether the road carries leaves at an arc.
    pub leafy: &'a dyn Fn(f64) -> bool,
    /// The woods' crown coverage at a point.
    pub cover: &'a dyn Fn(f64, f64) -> f32,
    /// How worn the drawn edge is (`look.surface.wear`), which widens the paved edge band.
    pub wear: f64,
    /// Hand-set grip ([`crate::look::Section::grip`]): arc ranges and the surface id they lay on the paved strip.
    pub hand: Vec<(f64, f64, u32)>,
    /// Patched and rough stretches: arc ranges and the lane's id there ([`WORN`]).
    pub worn: Vec<(f64, f64, u32)>,
}

impl Grip<'_> {
    /// The id of a road triangle whose centre `(e, n)` lies at arc `arc` and `inside` metres within the paved edge,
    /// `None` for the road's own.
    pub fn road(&self, e: f64, n: f64, arc: f64, inside: f64) -> Option<u32> {
        let at = |seed, freq| noise(seed, e, n, freq);
        // A hand-set section: its id on every texel inside, thinning out over the ramp at its ends.
        for &(a, b, id) in &self.hand {
            if (a..b).contains(&arc) {
                let ramp = ((arc - a).min(b - arc) / crate::look::RAMP).clamp(0., 1.);
                if ramp >= 1. || at(38, 0.3) < ramp {
                    return Some(id);
                }
            }
        }
        if self.damps.iter().any(|d| (d.0..d.1).contains(&arc)) && at(37, 0.03) > 0.68 && at(31, 0.3) > 0.3 {
            return Some(DAMP);
        }
        let near = self.mouths.iter().map(|m| (arc - m).abs()).fold(f64::MAX, f64::min);
        if near <= APRON + TAIL && at(32, 0.35) > 0.2 + 0.7 * ((near - APRON) / TAIL).clamp(0., 1.) {
            return Some(DIRTY);
        }
        if (self.leafy)(arc) && (self.cover)(e, n) >= WOOD && at(33, 0.035) > 0.58 && at(34, 0.25) > 0.3 {
            return Some(DIRTY);
        }
        let width = 0.15 + 0.5 * at(35, 0.08) + 0.3 * self.wear.clamp(0., 1.) * at(36, 0.2);
        let own = self.worn.iter().find(|w| (w.0..w.1).contains(&arc)).map(|w| w.2);
        if inside < width {
            Some(own.map_or(EDGE, |id| id + SPRINKLED))
        } else {
            own
        }
    }

    /// The id of a ground triangle `outside` metres beyond the paved edge, `None` for the ground's own.
    pub fn verge(&self, e: f64, n: f64, outside: f64) -> Option<u32> {
        if (self.cover)(e, n) >= 0.5 {
            (outside <= WOOD_BAND).then_some(VERGE_WOOD)
        } else {
            (outside <= OPEN_BAND).then_some(VERGE_OPEN)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grip<'a>(mouths: Vec<f64>, leafy: &'a dyn Fn(f64) -> bool, cover: &'a dyn Fn(f64, f64) -> f32) -> Grip<'a> {
        Grip { mouths, damps: vec![(100., 140.)], leafy, cover, wear: 0., hand: vec![], worn: vec![] }
    }

    #[test]
    fn the_middle_is_clean_and_the_edge_is_a_little_less() {
        let g = grip(vec![], &|_| false, &|_, _| 0.);
        for k in 0..200 {
            let (e, n) = (f64::from(k) * 3.7, f64::from(k) * 1.3);
            assert_eq!(g.road(e, n, 50., 2.), None);
            assert_eq!(g.road(e, n, 50., 0.1), Some(EDGE));
        }
    }

    #[test]
    fn a_hand_set_grip_lays_its_id_inside_and_thins_out_at_the_ends() {
        let mut g = grip(vec![], &|_| false, &|_, _| 0.);
        g.hand = vec![(200., 300., DIRTY)];
        assert!((0..100).all(|k| g.road(f64::from(k) * 1.7, 3., 250., 2.) == Some(DIRTY)));
        assert!((0..100).all(|k| g.road(f64::from(k) * 1.7, 3., 310., 2.).is_none()));
        let end = (0..400).filter(|k| g.road(f64::from(*k) * 0.7, 3., 203., 2.) == Some(DIRTY)).count();
        assert!(end > 20 && end < 380, "{end}");
    }

    #[test]
    fn a_rough_stretch_is_coarse_tarmac_to_its_edge() {
        let mut g = grip(vec![], &|_| false, &|_, _| 0.);
        g.worn = vec![(200., 300., WORN[3].unwrap())];
        assert_eq!((g.road(5., 3., 250., 2.), g.road(5., 3., 250., 0.1)), (Some(69), Some(77)));
        assert_eq!((g.road(5., 3., 350., 2.), g.road(5., 3., 350., 0.1)), (None, Some(EDGE)));
    }

    #[test]
    fn dirt_lies_at_a_mouth_and_thins_out_with_the_distance() {
        let g = grip(vec![500.], &|_| false, &|_, _| 0.);
        let share = |arc: f64| (0..400).filter(|k| g.road(f64::from(*k) * 0.7, arc, arc, 2.) == Some(DIRTY)).count();
        assert!(share(500.) > 250 && share(504.) > 250, "{} {}", share(500.), share(504.));
        assert!(share(509.) < share(500.) && share(530.) == 0);
    }

    #[test]
    fn damp_and_woods_are_patchy_and_the_open_has_neither() {
        let g = grip(vec![], &|_| true, &|_, _| 1.);
        let patch =
            |arc: f64| (0..800).filter(|k| g.road(f64::from(*k) * 0.9, 3. * arc, arc, 2.) == Some(DIRTY)).count();
        assert!(patch(300.) > 20 && patch(300.) < 400, "{}", patch(300.));
        assert!((0..400).any(|k| g.road(f64::from(k), 7., 120., 2.) == Some(DAMP)));
        let open = grip(vec![], &|_| false, &|_, _| 0.);
        assert!((0..400).all(|k| open.road(f64::from(k), 7., 300., 2.).is_none()));
    }

    #[test]
    fn the_verge_is_dirt_by_the_edge_only() {
        let open = grip(vec![], &|_| false, &|_, _| 0.);
        assert_eq!(open.verge(0., 0., 0.5), Some(VERGE_OPEN));
        assert_eq!(open.verge(0., 0., 1.5), None);
        let wood = grip(vec![], &|_| true, &|_, _| 1.);
        assert_eq!(wood.verge(0., 0., 1.0), Some(VERGE_WOOD));
        assert_eq!(wood.verge(0., 0., 1.5), None);
    }
}
