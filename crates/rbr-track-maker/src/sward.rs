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

/// Metres from the paved edge a side's kind holds over (the GPU grass's rank verge reaches as far).
pub const REACH: f64 = 8.;
/// The map's cell (m).
const CELL: f64 = 1.;
/// The step (m) at which a side is searched out from its edge for a fence.
pub const FENCE_STEP: f64 = 0.25;
/// A side whose first [`REACH`] m are under crowns for this share or more is a closed wood's: no grass ([`Kind::None`]).
pub const CLOSED: f64 = 0.7;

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

/// A side's default kind: rank at a barrier or a scrub row (or any shrub row by a building, as before), mown by a building,
/// none under a closed wood's crowns
/// ([`CLOSED`]: the video's wooded sides are leaf litter and a brown bank to the asphalt, Chevron 9.0-10.0 km, where every one
/// drew a green tufted band), rank by a row of understorey bushes, the verge left since summer under lighter woods, else
/// grazed. The understorey alone made 70-100 % of the closed woods' stations rank (MEASURE.md, /tmp/spa26/woods).
pub fn default_kind(a: &Around) -> Kind {
    match () {
        _ if a.barrier || a.scrub_row || (a.built && a.shrub_row) => Kind::Rank,
        _ if a.built => Kind::Mown,
        _ if a.crown_share >= CLOSED => Kind::None,
        _ if a.shrub_row => Kind::Rank,
        _ if a.wooded => Kind::Verge,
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

/// A hand stretch: arcs along the road (m), the sides it holds for (left, right) and its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub sides: [bool; 2],
    pub kind: Kind,
}

/// The kinds along the road, by place.
#[derive(Default)]
pub struct Map {
    cells: HashMap<(i64, i64), Kind>,
}

impl Map {
    /// Each station side's kind over the ground from its paved edge to [`REACH`]: the last of `stretches` that holds
    /// there, else `default(side, at)`, `at(t)` the side's point `t` m off the edge. Where that default is grazed or verge and a fence
    /// (`fence(e, n)`, within [`FENCE_STEP`] of one) runs within the reach, the ground between the edge and the fence is
    /// the uncut verge and the ground beyond it is left to the field (no kind). `step` is the stations' spacing.
    pub fn new(
        stations: &[Station],
        step: f64,
        stretches: &[Stretch],
        default: &SideDefault,
        fence: &dyn Fn(f64, f64) -> bool,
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
                // The first fence out from the edge, where the default's grass would run under it.
                let fenced = (hand.is_none() && matches!(kind, Kind::Grazed | Kind::Verge))
                    .then(|| {
                        (0..=(REACH / FENCE_STEP) as usize).map(|k| k as f64 * FENCE_STEP).find(|&t| {
                            let p = at(t);
                            fence(p[0], p[1])
                        })
                    })
                    .flatten();
                for k in 0..=(REACH / (CELL / 2.)) as usize {
                    let t = k as f64 * CELL / 2.;
                    let p = at(t);
                    match fenced {
                        Some(f) if t > f => {}
                        Some(_) => {
                            cells.insert(cell(p[0], p[1]), Kind::Verge);
                        }
                        None => {
                            cells.insert(cell(p[0], p[1]), kind);
                        }
                    }
                }
            }
        }
        Map { cells }
    }

    /// The kind at a place, none beyond the road's sides.
    pub fn at(&self, e: f64, n: f64) -> Option<Kind> {
        self.cells.get(&cell(e, n)).copied()
    }

    /// Every cell's south-west corner, size (m) and kind.
    pub fn cells(&self) -> impl Iterator<Item = ([f64; 2], f64, Kind)> + '_ {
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

fn cell(e: f64, n: f64) -> (i64, i64) {
    ((e / CELL).floor() as i64, (n / CELL).floor() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_splits_the_default_into_the_verge_before_it_and_the_field_beyond() {
        // A road east along y = 0, 4 m wide, a fence along y = 5 on the left (2.5 m... 3 m off the edge).
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let fence = |_: f64, n: f64| (n - 5.).abs() < FENCE_STEP;
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Grazed };
        let map = Map::new(&stations, 0.5, &[stretch], &|_, _| Kind::Grazed, &fence);
        // Before the fence the verge, beyond it nothing set; the right side has no fence: grazed.
        assert_eq!(
            (map.at(2.2, 3.5), map.at(2.2, 6.5), map.at(2.2, -6.5)),
            (Some(Kind::Verge), None, Some(Kind::Grazed))
        );
        // A hand stretch holds its whole reach.
        assert_eq!(map.at(7.2, 7.5), Some(Kind::Grazed));
        // Rank by a hedge is not split.
        let map = Map::new(&stations, 0.5, &[], &|_, _| Kind::Rank, &fence);
        assert_eq!(map.at(2.2, 6.5), Some(Kind::Rank));
    }

    #[test]
    fn a_hand_stretch_overrides_the_default_on_its_side_only() {
        // A road east along y = 0, 4 m wide.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Rank };
        let default = |side: usize, _: &dyn Fn(f64) -> [f64; 2]| if side == 0 { Kind::Grazed } else { Kind::Verge };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false);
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
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Verge };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false);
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
        assert_eq!(default_kind(&Around { built: true, shrub_row: true, ..closed }), Kind::Rank);
    }
}
