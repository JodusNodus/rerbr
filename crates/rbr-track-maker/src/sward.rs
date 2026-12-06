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

/// A place's sward: its kind, whether a hand stretch set it, the tufts' height that stretch gives (m), and whether it is
/// the woods' floor ([`default_side`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub kind: Kind,
    pub hand: bool,
    pub height: Option<f64>,
    /// The forest floor (a [`Kind::Verge`] default under the woods' crowns) and its short grass strip's width (m,
    /// [`FLOOR_STRIP`]): the woods' litter past the strip, sparse low tufts over it, no GPU sward.
    pub floor: Option<f64>,
}

impl Side {
    /// A default's kind, no hand stretch, not the woods' floor.
    pub fn of(kind: Kind) -> Side {
        Side { kind, hand: false, height: None, floor: None }
    }

    /// Whether the sward is cut to the foot of a hedge, wall or fence: mown, or grazed by hand (the stretch's word
    /// holds over a hedge's rank band: Theux route 7600-7830 right and 4995-5385 left drew tall tufts at a hedge's foot).
    pub fn spares_lines(self) -> bool {
        self.kind == Kind::Mown || (self.hand && self.kind == Kind::Grazed)
    }

    /// Whether a hand stretch's kind owns the ground over the side's whole reach, canopy or not: grass ground, no woods'
    /// litter (all but `none`). Under trees a hand verge or mown stretch drew the litter floor with a 1.5 m green strip
    /// (Chevron s2440-2500 left; Street View has short grass 4-5 m to the trees).
    pub fn owns_ground(self) -> bool {
        self.hand && self.kind != Kind::None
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
/// The forest floor's short grass strip (m) under dense crowns and under lighter ones ([`FLOOR_DENSE`]); the woods'
/// litter is whole [`FLOOR_RAMP`] m past it, so the lighter strip draws about 0.4 m wide (at 0.4 it drew 0.6-0.8 m,
/// Chevron s1250 left). Under the crowns the video and Street View have litter, soil, moss and
/// ivy from the asphalt under dense woods (Chevron s1460 left, s14300 left; Theux s2150, s3150) and a strip of short
/// grass of 0.3-0.5 m at wood edges and tree rows over banks (Chevron s725, s1275 left, s1475 right; Theux s2725 right;
/// /tmp/spa26/canopy/REPORT.md), where the grass ground ran 1.2-3 m out (`build::VERGE_LITTER_LOOK`) and drew a lawn to
/// the trunks.
pub const FLOOR_STRIP: (f64, f64) = (0.1, 0.2);
/// Metres over which the floor's litter comes in past its strip: the ground's corners blend the layers over their
/// triangles (at 0.4-0.8 m the drawn strip was 0.6-0.9 m wide, Chevron s1460).
pub const FLOOR_RAMP: f64 = 0.4;
/// The first metres off the paved edge whose share under the crowns' discs ([`crown_share`], samples every 0.5 m) makes a
/// wooded side the forest floor at [`FLOOR_OVER`] or more (one sample: a crown within about 2.25 m of the asphalt). A
/// wood standing back with open sky over the verge keeps its grass: of the 34 stations 3-20 m ahead the floor holds 7 at
/// Chevron s2191 left (grass, nettle and bramble in the video; 31 before), 30 at s1460 left, 24 at s14300 left and 20 at
/// Theux s2700 left (litter); 17 at s14225 left (grass in the video), whose crowns stand 1-1.5 m out on half its
/// stations. Over 3 m: 11, 33, 30, 24 and 18.
pub const VERGE_CROWNS: f64 = 2.5;
pub const FLOOR_OVER: f64 = 0.2;
/// The share of a floor side's first [`REACH`] m under crowns from which it is dense, litter to the asphalt (Chevron s1460
/// left 0.69, s14300 left 0.75, Theux s2700 left 0.69); below it a wood edge or a tree row with a continuous strip
/// (Chevron s1250 left 0.5: short grass at the asphalt in the video).
pub const FLOOR_DENSE: f64 = 0.6;

/// Metres along the road either way over which a side's forest floor is decided by the most of its stations
/// ([`smooth`]): per 0.5 m station the floor test flipped in blocks of 5-15 m with hard seams across the verge where the
/// video has one verge along the whole wood edge (Chevron s730 both sides, s1460 left, s14225 left: 17 of 34 stations).
pub const FLOOR_ALONG: f64 = 10.;
/// Metres along the road over which the ground changes where a forest floor meets grass ([`blend`]), centred on the seam.
pub const FLOOR_BLEND: f64 = 6.;

/// What stands about a side (side 0 left, 1 right) from its point `t` m off the paved edge, as [`Map::new`] asks it.
pub type SideDefault<'a> = dyn Fn(usize, &dyn Fn(f64) -> [f64; 2]) -> Around + 'a;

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
    /// The share of its first [`VERGE_CROWNS`] m under them.
    pub verge_share: f64,
    /// Under or near the woods' crowns (grown by the litter's reach).
    pub wooded: bool,
}

/// A side's default sward. Where the woods' crowns stand over the verge ([`FLOOR_OVER`] of its first [`VERGE_CROWNS`]
/// m) the forest floor ([`Side::floor`]) whatever else stands there, none under a closed wood ([`CLOSED`]): the video's
/// and Street View's sides under trees are litter, soil, moss and ivy with sparse 0.15-0.3 m tufts, by a house too (litter
/// lies there in November), where the buildings' mown sward, the scrub's grazed lawn before its rank band and the verge
/// drew a flat lawn to the trunks (Chevron s1250 left, s1460 left; /tmp/spa26/canopy/REPORT.md). Elsewhere
/// [`default_kind`].
pub fn default_side(a: &Around) -> Side {
    if !under_crowns(a) {
        return Side::of(default_kind(a));
    }
    if a.crown_share >= CLOSED {
        return Side::of(Kind::None);
    }
    let strip = if a.crown_share >= FLOOR_DENSE { FLOOR_STRIP.0 } else { FLOOR_STRIP.1 };
    Side { floor: Some(strip), ..Side::of(Kind::Verge) }
}

/// The floor test: the woods' crowns over the side's verge ([`FLOOR_OVER`] of its first [`VERGE_CROWNS`] m), a closed
/// wood's side too.
fn under_crowns(a: &Around) -> bool {
    a.wooded && a.verge_share >= FLOOR_OVER
}

/// One side's sward along the road from what stands about each station (`None`: a hand stretch's station), `step` m
/// apart: [`default_side`] with the floor decided by the most of the side's stations within [`FLOOR_ALONG`] m by the
/// floor test (closed woods' too), ties keeping the station's own, and its strip likewise by the most of those under the
/// crowns. A closed wood's station keeps its own (none); a hand stretch's station is left out and ends the count.
pub fn smooth(around: &[Option<Around>], step: f64) -> Vec<Option<Side>> {
    let reach = (FLOOR_ALONG / step).round() as usize;
    let near = |i: usize| {
        let ahead = around[i + 1..].iter().take(reach).map_while(Option::as_ref);
        around[..i].iter().rev().take(reach).map_while(Option::as_ref).chain(ahead)
    };
    // Whether `yes` holds for more of `of` than not, a tie keeping `own`.
    let most = |yes: usize, of: usize, own: bool| 2 * yes > of || (2 * yes == of && own);
    (0..around.len())
        .map(|i| {
            let a = around[i].as_ref()?;
            let own = default_side(a);
            if own.kind == Kind::None {
                return Some(own);
            }
            let under: Vec<&Around> = near(i).chain([a]).filter(|b| under_crowns(b)).collect();
            if !most(under.len(), near(i).count() + 1, under_crowns(a)) {
                return Some(Side::of(default_kind(a)));
            }
            let dense = under.iter().filter(|b| b.crown_share >= FLOOR_DENSE).count();
            let strip =
                if most(dense, under.len(), a.crown_share >= FLOOR_DENSE) { FLOOR_STRIP.0 } else { FLOOR_STRIP.1 };
            Some(Side { floor: Some(strip), ..Side::of(Kind::Verge) })
        })
        .collect()
}

/// A forest floor's short grass strip (m) and its share of the ground (0 to 1), as [`blend`] gives them.
pub type Floor = (f64, f64);

/// One side's forest floor share of the ground along the road (`sides` from [`smooth`], `step` m apart): where a floor
/// and a default's grass meet, it goes from 1 to 0 linearly over [`FLOOR_BLEND`] m about the seam halfway between
/// their stations, with the floor's strip (m) on both sides; whole on the floor elsewhere, none on grass. A closed wood
/// (none) and a hand stretch end it: they own their ground.
pub fn blend(sides: &[Option<Side>], step: f64) -> Vec<Option<Floor>> {
    let open = |i: usize| sides[i].filter(|s| s.kind != Kind::None);
    let reach = (FLOOR_BLEND / 2. / step + 0.5) as usize;
    (0..sides.len())
        .map(|i| {
            let own = open(i)?;
            // The nearest station the other way within reach, either side, until a closed wood or a hand stretch.
            let other = |dir: isize| {
                (1..=reach)
                    .map_while(|k| {
                        Some((k, open(i.checked_add_signed(dir * k as isize).filter(|&j| j < sides.len())?)?))
                    })
                    .find(|(_, s)| s.floor.is_some() != own.floor.is_some())
            };
            let seam = [other(-1), other(1)].into_iter().flatten().min_by_key(|(k, _)| *k);
            let share = |k: usize| ((k as f64 - 0.5) * step / FLOOR_BLEND).min(0.5);
            match (own.floor, seam) {
                (Some(strip), None) => Some((strip, 1.)),
                (Some(strip), Some((k, _))) => Some((strip, 0.5 + share(k))),
                (None, Some((k, s))) => s.floor.map(|strip| (strip, 0.5 - share(k))),
                (None, None) => None,
            }
        })
        .collect()
}

/// A side's default kind where no crowns stand over its verge: mown by a building (a village's hedges have short grass to
/// their foot: Chevron s5114, Theux s2428, s5019), rank at a barrier or a scrub row ([`Map::new`] lays it as a band
/// against it, [`RANK_BAND`]), none under a closed wood's crowns ([`CLOSED`]: the video's wooded sides are leaf litter
/// and a brown bank to the asphalt, Chevron 9.0-10.0 km, where every one drew a green tufted band), the verge left since
/// summer by a wood standing back or by a row of understorey bushes (wood edges 0.1-0.2 m at the asphalt, 0.2-0.4 m
/// broken tufts at 1-2 m: Chevron s2191 left, s7062, Theux s5343), else grazed.
pub fn default_kind(a: &Around) -> Kind {
    match () {
        _ if a.built => Kind::Mown,
        _ if a.barrier || a.scrub_row => Kind::Rank,
        _ if a.crown_share >= CLOSED => Kind::None,
        _ if a.wooded || a.shrub_row => Kind::Verge,
        _ => Kind::Grazed,
    }
}

/// The share of a side's first `reach` m under crowns: `at(t)` is the point `t` m out from the paved edge, `covered(e, n)`
/// whether a crown is over it; sampled every half cell from a quarter cell out.
pub fn crown_share(at: &dyn Fn(f64) -> [f64; 2], covered: &dyn Fn(f64, f64) -> bool, reach: f64) -> f64 {
    let samples = (reach / (CELL / 2.)) as usize;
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

/// The sward along the road, by place, and the forest floor's strip and share of the ground there ([`blend`]).
#[derive(Default)]
pub struct Map {
    cells: HashMap<(i64, i64), (Side, Option<Floor>)>,
}

impl Map {
    /// Each station side's kind over the ground from its paved edge to [`REACH`]: the last of `stretches` that holds
    /// there, else the default from what stands there (`default(side, at)`, `at(t)` the side's point `t` m off the edge)
    /// [`smooth`]ed along the side. Where that default is grazed or verge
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
        let point = |st: &Station, side: usize, off: f64| {
            let t = if side == 0 { st.left + off } else { -(st.right + off) };
            [st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t]
        };
        let hand = |i: usize, side: usize| {
            stretches.iter().rfind(|s| s.sides[side] && (s.from..=s.to).contains(&(i as f64 * step)))
        };
        let defaults: [_; 2] = std::array::from_fn(|side| {
            let around: Vec<Option<Around>> = (stations.iter().enumerate())
                .map(|(i, st)| hand(i, side).is_none().then(|| default(side, &|off| point(st, side, off))))
                .collect();
            let sides = smooth(&around, step);
            let floors = blend(&sides, step);
            (sides, floors)
        });
        let mut cells = HashMap::new();
        for (i, st) in stations.iter().enumerate() {
            for (side, (sides, floors)) in defaults.iter().enumerate() {
                let at = |off: f64| point(st, side, off);
                let hand = hand(i, side);
                let sward = hand.map_or_else(
                    || sides[i].expect("a default where no hand stretch holds"),
                    |s| Side { kind: s.kind, hand: true, height: s.height, floor: None },
                );
                let kind = sward.kind;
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
                        cells.insert(cell(p[0], p[1]), (Side { kind, ..sward }, floors[i]));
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
        self.cells.get(&cell(e, n)).map(|c| c.0)
    }

    /// The forest floor's strip (m) and share of the ground at a place ([`blend`]), none off the floor and its ends.
    pub fn floor(&self, e: f64, n: f64) -> Option<Floor> {
        self.cells.get(&cell(e, n)).and_then(|c| c.1)
    }

    /// Every cell's south-west corner, size (m) and sward.
    pub fn cells(&self) -> impl Iterator<Item = ([f64; 2], f64, Side)> + '_ {
        self.cells.iter().map(|(&(x, y), &(k, _))| ([x as f64 * CELL, y as f64 * CELL], CELL, k))
    }

    /// How many stations' sides (of `stations`) hold each kind, in [`Kind`]'s order, and how many are the forest floor,
    /// for the build's log.
    pub fn tally(&self, stations: &[Station]) -> ([usize; 5], usize) {
        let (mut count, mut floor) = ([0; 5], 0);
        for st in stations {
            for (sign, extent) in [(1., st.left), (-1., st.right)] {
                let t = sign * (extent + 1.5);
                if let Some(s) = self.side(st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t) {
                    count[s.kind as usize] += 1;
                    floor += usize::from(s.floor.is_some());
                }
            }
        }
        (count, floor)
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
        let map = Map::new(&stations, 0.5, &[stretch], &|_, _| Around::default(), &fence, &none);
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
        let rank = |_: usize, _: &dyn Fn(f64) -> [f64; 2]| Around { barrier: true, ..Default::default() };
        let map = Map::new(&stations, 0.5, &[], &rank, &none, &hedge);
        assert_eq!(
            (map.at(2.2, 3.5), map.at(2.2, 5.5), map.at(2.2, 6.2), map.at(2.2, 8.5)),
            (Some(Kind::Grazed), Some(Kind::Rank), Some(Kind::Rank), None)
        );
        // A fence takes the hedge's place; with neither in reach the side is grazed.
        let map = Map::new(&stations, 0.5, &[], &rank, &fence, &none);
        assert_eq!((map.at(2.2, 3.5), map.at(2.2, 4.5), map.at(2.2, 7.)), (Some(Kind::Grazed), Some(Kind::Rank), None));
        let map = Map::new(&stations, 0.5, &[], &rank, &none, &none);
        assert_eq!(map.at(2.2, 4.5), Some(Kind::Grazed));
        // A hand rank stretch with a height holds its whole reach and carries the height.
        let stretch = Stretch { from: 0., to: 20., sides: [true, true], kind: Kind::Rank, height: Some(0.3) };
        let map = Map::new(&stations, 0.5, &[stretch], &|_, _| Around::default(), &fence, &hedge);
        assert_eq!(map.side(2.2, 7.5), Some(Side { kind: Kind::Rank, hand: true, height: Some(0.3), floor: None }));
    }

    #[test]
    fn a_hand_stretch_overrides_the_default_on_its_side_only() {
        // A road east along y = 0, 4 m wide.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Rank, height: None };
        let default = |side: usize, _: &dyn Fn(f64) -> [f64; 2]| Around { shrub_row: side == 1, ..Default::default() };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false, &|_, _| false);
        assert_eq!(
            (map.at(2.2, 4.), map.at(7.2, 4.), map.at(7.2, 9.7)),
            (Some(Kind::Grazed), Some(Kind::Rank), Some(Kind::Rank))
        );
        assert_eq!((map.at(7.2, -4.), map.at(7.2, 12.)), (Some(Kind::Verge), None));
        assert_eq!(Kind::parse("grazed"), Some(Kind::Grazed));
        assert!(Kind::parse("lawn").is_none() && Kind::Grazed.short() && !Kind::Verge.short());
        // (a cell is the last station's that reaches it, so the stretch's last station reads the next one's kind)
        let (tally, floor) = map.tally(&stations);
        assert_eq!((tally[Kind::Rank as usize], tally[Kind::Verge as usize], floor), (10, 41, 0));
    }

    #[test]
    fn under_the_woods_crowns_over_the_verge_a_side_is_their_floor_unless_a_hand_stretch_says_otherwise() {
        // A road east along y = 0, 4 m wide; crowns over the left side from y = 2 to 8 (6 of its first 8 m), none on the right.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let covered = |_: f64, n: f64| (2. ..8.).contains(&n);
        let default = |_: usize, at: &dyn Fn(f64) -> [f64; 2]| {
            let wooded = covered(at(1.5)[0], at(1.5)[1]);
            // The understorey makes a shrub row everywhere in the wood.
            Around {
                shrub_row: wooded,
                crown_share: crown_share(at, &covered, REACH),
                verge_share: crown_share(at, &covered, VERGE_CROWNS),
                wooded,
                ..Default::default()
            }
        };
        let stretch = Stretch { from: 5., to: 10., sides: [true, false], kind: Kind::Verge, height: None };
        let map = Map::new(&stations, 0.5, &[stretch], &default, &|_, _| false, &|_, _| false);
        assert_eq!(
            (map.at(2.2, 4.), map.at(7.2, 4.), map.at(2.2, -4.)),
            (Some(Kind::None), Some(Kind::Verge), Some(Kind::Grazed))
        );
        // A hand stretch is its own sward, never the floor, and owns its ground under the crowns; a default or a hand
        // `none` does not.
        assert!(map.side(7.2, 4.).is_some_and(|s| s.floor.is_none() && s.owns_ground()));
        assert!(!map.side(2.2, 4.).unwrap().owns_ground());
        assert!(!Side { hand: true, ..Side::of(Kind::None) }.owns_ground());
        // Crowns over the verge: the forest floor whatever stands there (a scrub row, a barrier, a building), its strip
        // continuous under lighter crowns, narrow under dense ones; a closed wood is bare.
        let light = Around { crown_share: 0.3, verge_share: 0.2, wooded: true, ..Default::default() };
        let floor = |strip: f64| Side { floor: Some(strip), ..Side::of(Kind::Verge) };
        for a in [light, Around { scrub_row: true, ..light }, Around { barrier: true, built: true, ..light }] {
            assert_eq!(default_side(&a), floor(FLOOR_STRIP.1), "{a:?}");
        }
        assert_eq!(default_side(&Around { crown_share: 0.65, ..light }), floor(FLOOR_STRIP.0));
        let closed = Around { crown_share: 0.75, verge_share: 1., wooded: true, ..Default::default() };
        assert_eq!(default_side(&Around { scrub_row: true, built: true, ..closed }), Side::of(Kind::None));
        // A wood standing back with open sky over the verge keeps the kind it had: the verge, mown by a building, rank
        // at a scrub row.
        let back = Around { verge_share: 0., ..light };
        assert_eq!(default_side(&back), Side::of(Kind::Verge));
        assert_eq!(default_side(&Around { built: true, ..back }), Side::of(Kind::Mown));
        assert_eq!(default_side(&Around { scrub_row: true, ..back }), Side::of(Kind::Rank));
        // Away from the woods: a village's hedge is mown to its foot, a scrub row rank, a row of understorey bushes the
        // verge left since summer, the open grazed (crowns over the verge alone are not the woods').
        let open = Around { verge_share: 1., ..Around::default() };
        assert_eq!(default_side(&Around { built: true, barrier: true, ..open }), Side::of(Kind::Mown));
        assert_eq!(default_side(&Around { scrub_row: true, shrub_row: true, ..open }), Side::of(Kind::Rank));
        assert_eq!(default_side(&Around { shrub_row: true, ..open }), Side::of(Kind::Verge));
        assert_eq!(default_side(&open), Side::of(Kind::Grazed));
        // The floor is laid over the side's reach and counted.
        let map = Map::new(&stations, 0.5, &[], &|_, _| light, &|_, _| false, &|_, _| false);
        assert!(map.side(2.2, 9.).is_some_and(|s| s.floor.is_some()));
        assert_eq!(map.tally(&stations).1, 82);
    }

    #[test]
    fn a_wooded_sides_floor_is_decided_by_most_of_its_stations_within_ten_metres() {
        let (lit, dark) = (
            Around { crown_share: 0.5, verge_share: 0.4, wooded: true, ..Default::default() },
            Around { crown_share: 0.65, verge_share: 0.4, wooded: true, ..Default::default() },
        );
        let (grass, closed) = (Around { verge_share: 0.1, ..lit }, Around { crown_share: 0.8, ..lit });
        let floor = |strip: f64| Some(Side { floor: Some(strip), ..Side::of(Kind::Verge) });
        // A wood edge 40 m long whose floor test flips every 3-7 m (under dense crowns two thirds of it), then 20 m of
        // pasture: one floor along the whole edge with the dense strip, one seam, where the counts turn.
        let edge: Vec<Option<Around>> = (0..120)
            .map(|i| match i {
                80.. => Some(Around::default()),
                _ if i % 20 >= 14 => Some(grass),
                _ if i % 3 == 0 => Some(lit),
                _ => Some(dark),
            })
            .collect();
        let sides = smooth(&edge, 0.5);
        assert!(sides[..60].iter().all(|&s| s == floor(FLOOR_STRIP.0)), "{sides:?}");
        assert!(sides[100..].iter().all(|&s| s == Some(Side::of(Kind::Grazed))));
        assert_eq!(
            sides.windows(2).filter(|w| w[0].unwrap().floor.is_some() != w[1].unwrap().floor.is_some()).count(),
            1
        );
        // A tie keeps the station's own; a closed wood keeps its none and counts as under the crowns for the others.
        assert_eq!(smooth(&[Some(lit), Some(grass)], 0.5), [floor(FLOOR_STRIP.1), Some(Side::of(Kind::Verge))]);
        assert_eq!(
            smooth(&[Some(grass), Some(closed), Some(closed)], 0.5)[..2],
            [floor(FLOOR_STRIP.0), Some(Side::of(Kind::None))]
        );
        // A hand stretch's station is left out and ends the count: the grass past it holds against the floor before it.
        let hand = smooth(&[Some(lit), Some(lit), Some(lit), Some(lit), None, Some(grass), Some(lit)], 0.5);
        assert_eq!((hand[4], hand[5]), (None, Some(Side::of(Kind::Verge))));
    }

    #[test]
    fn where_a_floor_meets_grass_the_ground_changes_over_six_metres() {
        let floor = Some(Side { floor: Some(FLOOR_STRIP.1), ..Side::of(Kind::Verge) });
        let grass = Some(Side::of(Kind::Verge));
        // 20 m of floor then 20 m of grass, stations 0.5 m apart: the share falls from 1 to 0 over the 6 m about the seam.
        let shares: Vec<f64> =
            blend(&[[floor; 40], [grass; 40]].concat(), 0.5).iter().map(|f| f.map_or(0., |f| f.1)).collect();
        assert!(shares.windows(2).all(|w| w[1] <= w[0]) && shares[33] == 1. && shares[46] == 0., "{shares:?}");
        assert!(shares[34] < 1. && shares[45] > 0. && (shares[39] + shares[40] - 1.).abs() < 1e-12);
        assert_eq!(blend(&[floor, grass], 0.5)[1].map(|f| f.0), Some(FLOOR_STRIP.1));
        // A closed wood or a hand stretch ends it: they own their ground.
        // (a hand stretch's station is none in `smooth`'s sides)
        for end in [Some(Side::of(Kind::None)), None] {
            let ended = blend(&[floor, end, grass], 0.5);
            assert_eq!((ended[0], ended[2]), (Some((FLOOR_STRIP.1, 1.)), None), "{end:?}");
        }
        // The map carries the share by place: a floor along x < 10 on the left, grass beyond.
        let stations: Vec<Station> = (0..41)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 2., right: 2., paint: [true; 2] })
            .collect();
        let default = |side: usize, at: &dyn Fn(f64) -> [f64; 2]| {
            let wood = Around { crown_share: 0.5, verge_share: 0.4, wooded: true, ..Default::default() };
            if side == 0 && at(1.5)[0] < 10. {
                wood
            } else {
                Around::default()
            }
        };
        let map = Map::new(&stations, 0.5, &[], &default, &|_, _| false, &|_, _| false);
        let share = |x: f64| map.floor(x, 4.).map_or(0., |f| f.1);
        assert_eq!((share(2.2), share(16.2), map.floor(5., -4.)), (1., 0., None));
        assert!(share(9.2) > 0.5 && share(9.2) < 1. && share(10.2) > 0. && share(10.2) < 0.5);
    }
}
