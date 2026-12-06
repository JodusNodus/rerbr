//! The roadside sward: what kind of grass stands on each side of the road, decided once and read by the verge tufts
//! (`grass`), the GPU grass's cover map (`meadow`) and the ground material's verge band (`build`).
//!
//! The build's default is by what stands there ([`default_kind`]); the road look's `verges` override it per stretch and side.

use crate::verge::Station;
use std::collections::HashMap;

/// A side's sward within [`REACH`] of the paved edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No grass: a gravel or dirt edge.
    None,
    /// Mown short and even, as beside houses.
    Mown,
    /// Grazed or cut pasture to the asphalt: short sward, few low tufts.
    Grazed,
    /// The verge left since summer: tufts of middling height on a rank sward.
    Verge,
    /// Rank, tall and partly dead: the foot of a hedge, scrub or a wall, where no mower or stock reaches.
    Rank,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        Some(match name {
            "none" => Kind::None,
            "mown" => Kind::Mown,
            "grazed" => Kind::Grazed,
            "verge" => Kind::Verge,
            "rank" => Kind::Rank,
            _ => return None,
        })
    }

    /// Whether the sward is short: no rank grass, no olive verge band on the ground.
    pub fn short(self) -> bool {
        matches!(self, Kind::None | Kind::Mown | Kind::Grazed)
    }
}

/// A place's sward: its kind, whether a hand stretch set it, and the tufts' height that stretch gives (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub kind: Kind,
    pub hand: bool,
    pub height: Option<f64>,
}

impl Side {
    /// A default's kind, no hand stretch.
    pub fn of(kind: Kind) -> Side {
        Side { kind, hand: false, height: None }
    }

    /// Whether the sward is cut to the foot of a hedge, wall or fence: mown, or grazed by hand (the stretch's word
    /// holds over a hedge's rank band: Theux route 7600-7830 right and 4995-5385 left drew tall tufts at a hedge's foot).
    pub fn spares_lines(self) -> bool {
        self.kind == Kind::Mown || (self.hand && self.kind == Kind::Grazed)
    }
}

/// Metres from the paved edge a side's kind holds over (the GPU grass's rank verge reaches as far).
pub const REACH: f64 = 8.;
/// The map's cell (m).
const CELL: f64 = 1.;
/// The step (m) at which a side is searched out from its edge for a fence.
pub const FENCE_STEP: f64 = 0.25;
/// A side whose first [`REACH`] m are under crowns for this share or more is a closed wood's: no grass ([`Kind::None`]).
pub const CLOSED: f64 = 0.7;
/// A default rank side's band: metres in front of the first hedge, wall, rail or scrub crown out from the edge, and
/// past it. Before the band the sward is grazed short, beyond it the field's own. The video's scrub and bramble
/// edges have short grass for 0.3-0.5 m and a band about a metre wide of 0.4-0.6 m growth against the scrub (Chevron
/// s1704 right, s2900 left; Theux s5667, s5990 and s7286 right; /tmp/spa26/verge/REPORT.md); rank across the whole
/// reach drew a wall of tufts from the asphalt.
pub const RANK_BAND: (f64, f64) = (1., 0.5);
/// The tufts' height a hand stretch may give (m).
pub const HEIGHT: (f64, f64) = (0.03, 1.);

/// A side's default kind (side 0 left, 1 right) from its point `t` m off the paved edge, as [`Map::new`] asks it.
pub type SideDefault<'a> = dyn Fn(usize, &dyn Fn(f64) -> [f64; 2]) -> Kind + 'a;

/// What stands about a side, for [`default_kind`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Around {
    /// A wall, hedge way or guard rail within 2 m of the point 1.5 m off the edge.
    pub barrier: bool,
    /// A row of shrubs there that are no understorey (hedge, scrub, hand cover; not `fill`).
    pub scrub_row: bool,
    /// A row of any shrubs there, the understorey's `fill` too.
    pub shrub_row: bool,
    /// A building within 8 m.
    pub built: bool,
    /// The share of the side's first [`REACH`] m under crowns ([`crown_share`]).
    pub crown_share: f64,
    /// Under or near the woods' crowns (grown by the litter's reach).
    pub wooded: bool,
}

/// A side's default kind: mown by a building (a village's hedges have short grass to their foot: Chevron s5114, Theux
/// s2428, s5019), rank at a barrier or a scrub row ([`Map::new`] lays it as a band against it, [`RANK_BAND`]), none under
/// a closed wood's crowns ([`CLOSED`]: the video's wooded sides are leaf litter and a brown bank to the asphalt, Chevron
/// 9.0-10.0 km, where every one drew a green tufted band), the verge left since summer under lighter woods or by a row of
/// understorey bushes (wood edges 0.1-0.2 m at the asphalt, 0.2-0.4 m broken tufts at 1-2 m: Chevron s730, s7062, Theux
/// s2104, s5343), else grazed. The understorey made 70-100 % of the closed woods' stations rank (MEASURE.md,
/// /tmp/spa26/woods).
pub fn default_kind(a: &Around) -> Kind {
    match () {
        _ if a.built => Kind::Mown,
        _ if a.barrier || a.scrub_row => Kind::Rank,
        _ if a.crown_share >= CLOSED => Kind::None,
        _ if a.wooded || a.shrub_row => Kind::Verge,
        _ => Kind::Grazed,
    }
}

/// The share of a side's first [`REACH`] m under crowns: `at(t)` is the point `t` m out from the paved edge, `covered(e, n)`
/// whether a crown is over it; sampled every half cell from a quarter cell out.
pub fn crown_share(at: &dyn Fn(f64) -> [f64; 2], covered: &dyn Fn(f64, f64) -> bool) -> f64 {
    let samples = (REACH / (CELL / 2.)) as usize;
    let under = (0..samples)
        .filter(|&k| {
            let p = at((k as f64 + 0.5) * CELL / 2.);
            covered(p[0], p[1])
        })
        .count();
    under as f64 / samples as f64
}

/// A hand stretch: arcs along the road (m), the sides it holds for (left, right), its kind and its tufts' height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub sides: [bool; 2],
    pub kind: Kind,
    pub height: Option<f64>,
}

/// The sward along the road, by place.
#[derive(Default)]
pub struct Map {
    cells: HashMap<(i64, i64), Side>,
}

impl Map {
    /// Each station side's kind over the ground from its paved edge to [`REACH`]: the last of `stretches` that holds
    /// there, else `default(side, at)`, `at(t)` the side's point `t` m off the edge. Where that default is grazed or verge
    /// and a fence (`fence(e, n)`, within [`FENCE_STEP`] of one) runs within the reach, the ground beyond the fence is left
    /// to the field (no kind): the video's pastures are short to the fence (Chevron s2191 and s2678 right, Theux s4047 and
    /// s4371 left), where the uncut verge to the fence drew a tall band. Where it is rank, the first point out that `rank`
    /// (a hedge, wall, rail or scrub crown) or a fence holds is what the rank grows up: grazed before its [`RANK_BAND`],
    /// rank in it, the field's beyond; grazed where none is. `step` is the stations' spacing.
    pub fn new(
        stations: &[Station],
        step: f64,
        stretches: &[Stretch],
        default: &SideDefault,
        fence: &dyn Fn(f64, f64) -> bool,
        rank: &dyn Fn(f64, f64) -> bool,
    ) -> Map {
        let mut cells = HashMap::new();
        for (i, st) in stations.iter().enumerate() {
            let arc = i as f64 * step;
            for (side, sign, extent) in [(0usize, 1., st.left), (1, -1., st.right)] {
                let at = |off: f64| {
                    let t = sign * (extent + off);
                    [st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t]
                };
                let hand = stretches.iter().rfind(|s| s.sides[side] && (s.from..=s.to).contains(&arc));
                let kind = hand.map_or_else(|| default(side, &at), |s| s.kind);
                let sward = Side { kind, hand: hand.is_some(), height: hand.and_then(|s| s.height) };
                // The first point out from the edge that `of` holds, asked only where the default splits.
                let first = |of: &dyn Fn(f64, f64) -> bool| {
                    (0..=(REACH / FENCE_STEP) as usize).map(|k| k as f64 * FENCE_STEP).find(|&t| {
                        let p = at(t);
                        of(p[0], p[1])
                    })
                };
                let split = match (hand, kind) {
                    (None, Kind::Grazed | Kind::Verge) => first(fence),
                    (None, Kind::Rank) => first(&|e, n| rank(e, n) || fence(e, n)),
                    _ => None,
                };
                for k in 0..=(REACH / (CELL / 2.)) as usize {
                    let t = k as f64 * CELL / 2.;
                    let p = at(t);
                    if let Some(kind) = lay(kind, hand.is_some(), split, t) {
                        cells.insert(cell(p[0], p[1]), Side { kind, ..sward });
                    }
                }
            }
        }
        Map { cells }
    }

    /// The kind at a place, none beyond the road's sides.
    pub fn at(&self, e: f64, n: f64) -> Option<Kind> {
        self.side(e, n).map(|s| s.kind)
    }

    /// The sward at a place, none beyond the road's sides.
    pub fn side(&self, e: f64, n: f64) -> Option<Side> {
        self.cells.get(&cell(e, n)).copied()
    }

    /// Every cell's south-west corner, size (m) and sward.
    pub fn cells(&self) -> impl Iterator<Item = ([f64; 2], f64, Side)> + '_ {
        self.cells.iter().map(|(&(x, y), &k)| ([x as f64 * CELL, y as f64 * CELL], CELL, k))
    }

    /// How many stations' sides (of `stations`) hold each kind, in [`Kind`]'s order, for the build's log.
    pub fn tally(&self, stations: &[Station]) -> [usize; 5] {
        let mut count = [0; 5];
        for st in stations {
            for (sign, extent) in [(1., st.left), (-1., st.right)] {
                let t = sign * (extent + 1.5);
                if let Some(k) = self.at(st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t) {
                    count[k as usize] += 1;
                }
            }
        }
        count
    }
}

/// A side's kind `t` m off the paved edge (none: the field's own) from its kind, whether a hand stretch set it, and
/// the first fence (grazed, verge) or what the rank grows up (rank) out from the edge, as [`Map::new`] lays them.
fn lay(kind: Kind, hand: bool, split: Option<f64>, t: f64) -> Option<Kind> {
    match (hand, kind, split) {
        (false, Kind::Grazed | Kind::Verge, Some(f)) => (t <= f).then_some(kind),
        (false, Kind::Rank, Some(f)) if t < f - RANK_BAND.0 => Some(Kind::Grazed),
        (false, Kind::Rank, Some(f)) => (t <= f + RANK_BAND.1).then_some(Kind::Rank),
        (false, Kind::Rank, None) => Some(Kind::Grazed),
        _ => Some(kind),
    }
}

fn cell(e: f64, n: f64) -> (i64, i64) {
    ((e / CELL).floor() as i64, (n / CELL).floor() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_ends_the_default_and_a_rank_side_is_a_band_against_what_it_grows_up() {
        // A road east along y = 0, 4 m wide, a fence along y = 5 on the left (3 m off the edge).
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let fence = |_: f64, n: f64| (n - 5.).abs() < FENCE_STEP;
        let none = |_: f64, _: f64| false;
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Grazed, height: None };
        let map = Map::new(&stations, 0.5, &[stretch], &|_, _| Kind::Grazed, &fence, &none);
        // Before the fence grazed to it, beyond it nothing set; the right side has no fence: grazed.
        assert_eq!(
            (map.at(2.2, 3.5), map.at(2.2, 6.5), map.at(2.2, -6.5)),
            (Some(Kind::Grazed), None, Some(Kind::Grazed))
        );
        // A hand stretch holds its whole reach.
        assert_eq!(map.at(7.2, 7.5), Some(Kind::Grazed));
        assert!(map.side(7.2, 3.5).is_some_and(|s| s.hand && s.spares_lines()));
        assert!(!map.side(2.2, 3.5).unwrap().spares_lines());
        // Rank by a hedge along y = 6 (4 m off the edge): grazed to 1 m before it, rank to 0.5 m past it, then the field.
        let hedge = |_: f64, n: f64| (n - 6.).abs() < FENCE_STEP;
        let map = Map::new(&stations, 0.5, &[], &|_, _| Kind::Rank, &none, &hedge);
        assert_eq!(
            (map.at(2.2, 3.5), map.at(2.2, 5.5), map.at(2.2, 6.2), map.at(2.2, 8.5)),
            (Some(Kind::Grazed), Some(Kind::Rank), Some(Kind::Rank), None)
        );
        // A fence takes the hedge's place; with neither in reach the side is grazed.
        let map = Map::new(&stations, 0.5, &[], &|_, _| Kind::Rank, &fence, &none);
        assert_eq!((map.at(2.2, 3.5), map.at(2.2, 4.5), map.at(2.2, 7.)), (Some(Kind::Grazed), Some(Kind::Rank), None));
        let map = Map::new(&stations, 0.5, &[], &|_, _| Kind::Rank, &none, &none);
        assert_eq!(map.at(2.2, 4.5), Some(Kind::Grazed));
        // A hand rank stretch with a height holds its whole reach and carries the height.
        let stretch = Stretch { from: 0., to: 20., sides: [true, true], kind: Kind::Rank, height: Some(0.3) };
        let map = Map::new(&stations, 0.5, &[stretch], &|_, _| Kind::Grazed, &fence, &hedge);
        assert_eq!(map.side(2.2, 7.5), Some(Side { kind: Kind::Rank, hand: true, height: Some(0.3) }));
    }

    #[test]
    fn a_hand_stretch_overrides_the_default_on_its_side_only() {
        // A road east along y = 0, 4 m wide.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Rank, height: None };
        let default = |side: usize, _: &dyn Fn(f64) -> [f64; 2]| if side == 0 { Kind::Grazed } else { Kind::Verge };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false, &|_, _| false);
        assert_eq!(
            (map.at(2.2, 4.), map.at(7.2, 4.), map.at(7.2, 9.7)),
            (Some(Kind::Grazed), Some(Kind::Rank), Some(Kind::Rank))
        );
        assert_eq!((map.at(7.2, -4.), map.at(7.2, 12.)), (Some(Kind::Verge), None));
        assert_eq!(Kind::parse("grazed"), Some(Kind::Grazed));
        assert!(Kind::parse("lawn").is_none() && Kind::Grazed.short() && !Kind::Verge.short());
        // (a cell is the last station's that reaches it, so the stretch's last station reads the next one's kind)
        let tally = map.tally(&stations);
        assert_eq!((tally[Kind::Rank as usize], tally[Kind::Verge as usize]), (10, 41));
    }

    #[test]
    fn a_closed_canopy_side_is_bare_unless_a_row_or_a_hand_stretch_says_otherwise() {
        // A road east along y = 0, 4 m wide; crowns over the left side from y = 2 to 8 (6 of its first 8 m), none on the right.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let covered = |_: f64, n: f64| (2. ..8.).contains(&n);
        let default = |_: usize, at: &dyn Fn(f64) -> [f64; 2]| {
            let wooded = covered(at(1.5)[0], at(1.5)[1]);
            // The understorey makes a shrub row everywhere in the wood.
            default_kind(&Around {
                shrub_row: wooded,
                crown_share: crown_share(at, &covered),
                wooded,
                ..Default::default()
            })
        };
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Verge, height: None };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false, &|_, _| false);
        assert_eq!(
            (map.at(2.2, 4.), map.at(7.2, 4.), map.at(2.2, -4.)),
            (Some(Kind::None), Some(Kind::Verge), Some(Kind::Grazed))
        );
        // Under lighter cover (half the reach) the verge stays; a scrub row or a barrier stays rank under any cover.
        let light = Around { crown_share: 0.5, wooded: true, ..Default::default() };
        assert_eq!(default_kind(&light), Kind::Verge);
        let closed = Around { crown_share: 0.75, wooded: true, ..Default::default() };
        assert_eq!(default_kind(&closed), Kind::None);
        assert_eq!(default_kind(&Around { scrub_row: true, ..closed }), Kind::Rank);
        assert_eq!(default_kind(&Around { barrier: true, ..closed }), Kind::Rank);
        assert_eq!(default_kind(&Around { built: true, ..closed }), Kind::Mown);
        // A village's hedge is mown to its foot; a row of understorey bushes is the wood's verge.
        assert_eq!(default_kind(&Around { built: true, barrier: true, ..closed }), Kind::Mown);
        assert_eq!(default_kind(&Around { shrub_row: true, ..light }), Kind::Verge);
    }
}
