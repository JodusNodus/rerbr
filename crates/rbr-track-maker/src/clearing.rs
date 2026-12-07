//! A clear verge: nothing of a shrub, hedge, understorey bush or tree crown low enough to hide the road lies over the asphalt.
//!
//! The paved edge is the line's half width plus the paved strip's offset ([`crate::build`]'s `clearance`). Shrubs keep their
//! card [`SHRUB_GAP`] m off it: the crown is cut back, and where it cannot be, the shrub moves out (a row of hedge shrubs lines
//! up into a face parallel to the road); one that would move more than [`SHRUB_MOVE`] m goes. On the inside of a bend
//! ([`BEND_RADIUS`]) the first [`SIGHT_ZONE`] m carry only cover under [`LOW_HEIGHT`]: a taller shrub moves back, or is cut low.
//! Trees keep the trunk [`TRUNK_GAP`] m off the edge and a crown that starts under [`HIGH_CROWN`] m keeps [`GAP`] m too (cut
//! or moved back); a broadleaf whose crown starts higher may overhang. A tree whose trunk stands within [`BLOCK_SIDE`] m of the
//! asphalt goes. Within [`EDGE_REACH`] m of the edge a `fill` shrub of the LiDAR's under a crown of [`CANOPY`] m or more goes: the
//! tree stands there, not a 2-3 m bush. The seeded understorey stays (taken out too, 4900 of Theux's 5247 seeds went and the
//! woods' first 8 m were bare floor, where the onboard has growth to the lane's edge).
use crate::trees::{Kind, TreePlacement};
use rbr_btb_writer::road::Line;
use std::collections::HashMap;

/// Metres between the paved edge and the nearest card or low crown.
pub const GAP: f64 = 0.5;
/// A shrub's card keeps this far (m): the video's verge strip, 0.5-2 m of grass, before the hedge's face.
pub const SHRUB_GAP: f64 = 1.;
/// A trunk stands at least this far (m) off the paved edge.
pub const TRUNK_GAP: f64 = 1.;
/// A shrub's card is at least 2 x this wide whatever the crown ([`crate::treeset::SHRUB_WIDTH_RANGE`] of the model).
const SHRUB_MIN_RADIUS: f64 = 0.65;
/// Radius (m) of a shrub that had to move out: its row stays a thin hedge.
const SHRUB_MOVED_RADIUS: f64 = 0.8;
/// Most a shrub moves (m) before it is dropped; a tree's.
const SHRUB_MOVE: f64 = 2.5;
const TREE_MOVE: f64 = 3.;
/// The card is a little wider than its crown (jitter, turn).
const CARD_SLACK: f64 = 1.05;
/// Crowns this high (m) over the road may overhang.
pub const HIGH_CROWN: f64 = 4.;
/// A bend whose line's radius is under this (m) is a bend for sightlines; its inside carries only low cover in the first
/// [`SIGHT_ZONE`] m from the edge.
pub const BEND_RADIUS: f64 = 60.;
pub const SIGHT_ZONE: f64 = 2.;
/// Shrubs' highest return (m) there: grown by the build's gains it stays under about 1.2 m drawn.
pub const LOW_HEIGHT: f64 = 0.9;
/// Arc (m) over which the line's turn is measured.
const BEND_ARC: f64 = 30.;

/// A near tree model keeps nothing of itself between these heights (m) over the road's surface, over the asphalt or within
/// [`BLOCK_SIDE`] m of its edge: eye height and the first reach of a bough, where the driver's view is. At 4 m and 1 m a
/// verge tree's boughs over the lane, which the video has all along, counted as in the way: Chevron 12.45-13.15 km had 94
/// trees over the road, 67 moved back and 27 left out, now 61, 51 and 10; Theux 7.95-8.65 km 93, 79, 14, now 74, 69, 5.
pub const BLOCK_LOW: f64 = 0.3;
pub const BLOCK_HIGH: f64 = 3.;
pub const BLOCK_SIDE: f64 = 0.3;

/// Whether any of `vertices` (a near model in the stage's frame, `x, y, z` with `z` up) is in the zone [`BLOCK_LOW`] to
/// [`BLOCK_HIGH`] over the road and over the asphalt or within [`BLOCK_SIDE`] of it. `probe(x, y)` is the point's clearance
/// beyond the paved edge and the road's height there, as `build`'s `Roadside::probe`. The height is the road's, so a tree on
/// a bank above or below it is measured against the road, not its own ground.
pub fn blocks(vertices: &[[f64; 3]], probe: impl Fn([f64; 2]) -> Option<(f64, f64)>) -> bool {
    vertices.iter().any(|v| {
        probe([v[0], v[1]])
            .is_some_and(|(beyond, z)| beyond < BLOCK_SIDE && (BLOCK_LOW..=BLOCK_HIGH).contains(&(v[2] - z)))
    })
}

/// Whether a near model (`vertices`, as [`blocks`] takes them) is a tree a hand `overhang` entry lets stand with its
/// boughs over the road: the middle of its plan lies within the entry's radius.
pub fn overhangs(vertices: &[[f64; 3]], entries: &[rbr_stage_edits::Overhang]) -> bool {
    if entries.is_empty() || vertices.is_empty() {
        return false;
    }
    let span = |i: usize| vertices.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v[i]), hi.max(v[i])));
    let ((w, e), (s, n)) = (span(0), span(1));
    entries.iter().any(|o| o.contains((w + e) / 2., (s + n) / 2.))
}

/// What [`clear`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub shrubs_trimmed: usize,
    pub shrubs_moved: usize,
    pub shrubs_lowered: usize,
    pub shrubs_dropped: usize,
    pub trees_trimmed: usize,
    pub trees_moved: usize,
    pub trees_dropped: usize,
    /// `fill` shrubs under a LiDAR crown within [`EDGE_REACH`] m of the edge, left out.
    pub fill_dropped: usize,
}

/// Metres from the paved edge over which a `fill` shrub under a LiDAR crown of [`CANOPY`] m or more is left out.
pub const EDGE_REACH: f64 = 8.;
/// The height (m) from which the LiDAR's canopy is a tree's: under it the `fill` shrubs are the roadside's own growth.
pub const CANOPY: f64 = 4.;

/// Signed turn of the line (radians, left positive) over [`BEND_ARC`] m about each point, as a radius (m, infinite when straight).
fn bend_radii(line: &Line) -> Vec<(f64, f64)> {
    let n = line.points.len();
    (0..n)
        .map(|i| {
            let a = line.at.partition_point(|&s| s < line.at[i] - BEND_ARC / 2.).min(i);
            let b = (line.at.partition_point(|&s| s <= line.at[i] + BEND_ARC / 2.).saturating_sub(1)).max(i);
            if a == i || b == i {
                return (f64::INFINITY, 1.);
            }
            let heading = |p: [f64; 3], q: [f64; 3]| (q[1] - p[1]).atan2(q[0] - p[0]);
            let mut turn = heading(line.points[i], line.points[b]) - heading(line.points[a], line.points[i]);
            turn = (turn + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            let arc = line.at[b] - line.at[a];
            (if turn.abs() < 1e-9 { f64::INFINITY } else { arc / turn.abs() }, turn.signum())
        })
        .collect()
}

/// A road whose paved strip is narrower than this (m) is a lane: its woods close over it ([`clear_lanes`], the near
/// models' turn in `treeset::Models::unblock`). The centre-lined roads are 4.25 m and more (Chevron p5 4.25, Theux 4.75),
/// the lanes 3.3-4.0 at Chevron s600-1400 and s5500-6000.
pub const LANE: f64 = 4.5;
/// On a lane a trunk stands this far (m) off the asphalt at least: the trunk's own radius (0.2-0.3 m) clear of
/// [`BLOCK_SIDE`]. The video's lanes (Chevron s730, s1217, s5601) have trunks and banks at the asphalt's edge.
pub const LANE_TRUNK_GAP: f64 = 0.6;

/// Cuts every shrub and tree of `placements` back from the paved edge as the module says: `half[i]` is the paved edge's
/// distance (m) from `line`'s point `i`.
pub fn clear(placements: Vec<TreePlacement>, line: &Line, half: &[f64]) -> (Vec<TreePlacement>, Counts) {
    clear_lanes(placements, line, half, &[])
}

/// [`clear`], where `lane[i]` says `line`'s point `i` is on a lane ([`LANE`]; none where `lane` is empty). There a tree
/// (not a shrub) keeps its trunk [`LANE_TRUNK_GAP`] off the asphalt, a crown over the asphalt (the LiDAR's crown of a
/// verge tree leaning over the lane) stands its trunk at that gap rather than going, and a broadleaf's crown is not cut:
/// the near model's own test cuts only what reaches 0.3-3 m over the asphalt ([`blocks`]). At Chevron s600-1400 the
/// clearing cut 57 crowns and moved 33 trees to keep low crowns 0.5 m off the edge and trunks 1 m.
pub fn clear_lanes(
    placements: Vec<TreePlacement>,
    line: &Line,
    half: &[f64],
    lane: &[bool],
) -> (Vec<TreePlacement>, Counts) {
    const CELL_SIZE: f64 = 8.;
    let cell = |v: f64| (v / CELL_SIZE).floor() as i64;
    let mut segments = HashMap::<(i64, i64), Vec<usize>>::new();
    for (i, w) in line.points.windows(2).enumerate() {
        for x in cell(w[0][0].min(w[1][0]))..=cell(w[0][0].max(w[1][0])) {
            for y in cell(w[0][1].min(w[1][1]))..=cell(w[0][1].max(w[1][1])) {
                segments.entry((x, y)).or_default().push(i);
            }
        }
    }
    let bends = bend_radii(line);
    // The LiDAR's crowns of [`CANOPY`] m or more, by cell (a crown is under 2 cells across).
    let mut crowns = HashMap::<(i64, i64), Vec<([f64; 2], f64)>>::new();
    for t in placements.iter().filter(|t| {
        t.kind != Kind::Shrub
            && t.height >= CANOPY
            && matches!(t.source, crate::trees::Source::Lidar | crate::trees::Source::Solitary)
    }) {
        crowns.entry((cell(t.e), cell(t.n))).or_default().push(([t.e, t.n], t.crown_radius));
    }
    let under_crown = |e: f64, n: f64| {
        (cell(e) - 2..=cell(e) + 2)
            .flat_map(|i| (cell(n) - 2..=cell(n) + 2).map(move |j| (i, j)))
            .filter_map(|c| crowns.get(&c))
            .flatten()
            .any(|(c, r)| (e - c[0]).hypot(n - c[1]) < *r)
    };
    let mut counts = Counts::default();
    let kept = placements
        .into_iter()
        .filter_map(|mut t| {
            let (x, y) = (cell(t.e), cell(t.n));
            // The nearest segment within the cells around (a tree further than one cell is clear of any road).
            let nearest = (x - 1..=x + 1)
                .flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)))
                .filter_map(|c| segments.get(&c))
                .flatten()
                .map(|&i| {
                    let (a, b) = (line.points[i], line.points[i + 1]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let len2 = dx * dx + dy * dy;
                    let u = if len2 > 0. { (((t.e - a[0]) * dx + (t.n - a[1]) * dy) / len2).clamp(0., 1.) } else { 0. };
                    let (ox, oy) = (t.e - a[0] - u * dx, t.n - a[1] - u * dy);
                    let edge = half[i] + u * (half[i + 1] - half[i]);
                    let left = if dx * oy - dy * ox >= 0. { 1. } else { -1. };
                    (ox.hypot(oy), edge, [ox, oy], left, if u < 0.5 { i } else { i + 1 })
                })
                .min_by(|p, q| p.0.total_cmp(&q.0));
            let Some((d, edge, [ox, oy], left, at)) = nearest else { return Some(t) };
            let c = d - edge;
            // Moves the placement out so that its clearance is `to`.
            let out = |t: &mut TreePlacement, to: f64| {
                let by = to - c;
                let unit = if d > 1e-6 { [ox / d, oy / d] } else { [0., 1.] };
                t.e += unit[0] * by;
                t.n += unit[1] * by;
            };
            if t.kind == Kind::Shrub {
                // (the seeded understorey stays: it is the wood's floor beside the road, not a misread crown)
                if t.fill && t.source != crate::trees::Source::Understorey && c <= EDGE_REACH && under_crown(t.e, t.n) {
                    counts.fill_dropped += 1;
                    return None;
                }
                let mut to = c;
                if c - SHRUB_GAP < SHRUB_MIN_RADIUS * CARD_SLACK {
                    to = SHRUB_MOVED_RADIUS * CARD_SLACK + SHRUB_GAP;
                    if to - c > SHRUB_MOVE {
                        counts.shrubs_dropped += 1;
                        return None;
                    }
                    t.crown_radius = t.crown_radius.min(SHRUB_MOVED_RADIUS);
                    counts.shrubs_moved += 1;
                } else if t.crown_radius.max(SHRUB_MIN_RADIUS) * CARD_SLACK > c - SHRUB_GAP {
                    t.crown_radius = (c - SHRUB_GAP) / CARD_SLACK;
                    counts.shrubs_trimmed += 1;
                }
                let (radius, turn) = bends[at];
                let inside = radius < BEND_RADIUS && turn * left > 0.;
                if inside && t.height > LOW_HEIGHT {
                    let near = to - t.crown_radius.max(SHRUB_MIN_RADIUS) * CARD_SLACK;
                    if near < SIGHT_ZONE {
                        let back = SIGHT_ZONE - near;
                        if back <= 1.5 {
                            to += back;
                            counts.shrubs_moved += 1;
                        } else {
                            t.height = LOW_HEIGHT;
                            counts.shrubs_lowered += 1;
                        }
                    }
                }
                if to != c {
                    out(&mut t, to);
                }
                return Some(t);
            }
            if lane.get(at).copied().unwrap_or(false) {
                if c < LANE_TRUNK_GAP {
                    if LANE_TRUNK_GAP - c > TREE_MOVE {
                        counts.trees_dropped += 1;
                        return None;
                    }
                    out(&mut t, LANE_TRUNK_GAP);
                    counts.trees_moved += 1;
                }
                if t.kind == Kind::Broadleaf {
                    return Some(t);
                }
            } else if c < BLOCK_SIDE {
                counts.trees_dropped += 1;
                return None;
            }
            let gain = if t.kind == Kind::Broadleaf && !t.fill { crate::treeset::FIELD_CROWN_GAIN } else { 1. };
            let start =
                if t.kind == Kind::Broadleaf { crate::treeset::CROWN_START.1 } else { crate::treeset::CROWN_START.0 };
            if t.kind == Kind::Broadleaf && t.height * start >= HIGH_CROWN {
                if c < TRUNK_GAP {
                    if TRUNK_GAP - c > TREE_MOVE {
                        counts.trees_dropped += 1;
                        return None;
                    }
                    out(&mut t, TRUNK_GAP);
                    counts.trees_moved += 1;
                }
                return Some(t);
            }
            // The narrowest the model draws the crown: half its natural span at the tree's height.
            let floor = t.height * if t.kind == Kind::Broadleaf { 0.2 } else { 0.1 };
            let drawn = (t.crown_radius * gain).max(floor) * CARD_SLACK;
            if c - GAP >= drawn && c >= TRUNK_GAP {
                return Some(t);
            }
            let narrowest = floor.max(0.7) * CARD_SLACK;
            if c - GAP >= narrowest && c >= TRUNK_GAP {
                t.crown_radius = (c - GAP) / CARD_SLACK / gain;
                counts.trees_trimmed += 1;
                return Some(t);
            }
            let to = (narrowest + GAP).max(TRUNK_GAP);
            if to - c > TREE_MOVE {
                counts.trees_dropped += 1;
                return None;
            }
            out(&mut t, to);
            t.crown_radius = t.crown_radius.min(narrowest / CARD_SLACK / gain);
            counts.trees_moved += 1;
            Some(t)
        })
        .collect();
    (kept, counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(n: f64, kind: Kind, height: f64, radius: f64) -> TreePlacement {
        TreePlacement {
            e: 50.,
            n,
            ground_z: 0.,
            height,
            crown_radius: radius,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
            leaves: None,
        }
    }
    fn straight() -> (Line, Vec<f64>) {
        (Line::new((0..=10).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![5.; 11]), vec![2.5; 11])
    }

    #[test]
    fn a_model_vertex_in_the_zone_over_the_road_blocks_the_tree() {
        // A road along x with its edge at y = 2.5 on both sides, 100 m up a bank to the left (y > 0 rises).
        let probe = |p: [f64; 2]| Some((p[1].abs() - 2.5, 100.));
        assert!(blocks(&[[0., 0., 101.5]], probe), "over the asphalt at 1.5 m");
        assert!(blocks(&[[0., 2.7, 101.5]], probe), "0.2 m off the edge");
        assert!(!blocks(&[[0., 3., 101.5]], probe), "0.5 m off the edge");
        assert!(!blocks(&[[0., 0., 100.2]], probe), "under 0.3 m");
        assert!(!blocks(&[[0., 0., 103.5]], probe), "over 3 m");
        assert!(!blocks(&[[0., 0., 98.]], probe), "below the road");
        assert!(!blocks(&[[0., 0., 101.5]], |_| None), "no road near");
        // A hand entry by the middle of the model's plan lets it stand over the road.
        let crown = [[-2., -1., 101.], [4., 3., 108.]];
        let at = |e, n| [rbr_stage_edits::Overhang { e, n, radius: 3. }];
        assert!(overhangs(&crown, &at(1., 1.)) && overhangs(&crown, &at(3.5, 1.)) && !overhangs(&crown, &at(5., 1.)));
        assert!(!overhangs(&crown, &[]));
    }

    #[test]
    fn a_shrub_is_cut_back_moved_or_dropped_by_its_room() {
        let (line, half) = straight();
        let input = vec![
            placed(8., Kind::Shrub, 2., 1.5),
            placed(5., Kind::Shrub, 2., 1.5),
            placed(3., Kind::Shrub, 2., 1.5),
            placed(-2., Kind::Shrub, 2., 1.5),
            placed(-0.5, Kind::Shrub, 2., 1.5),
        ];
        let (kept, c) = clear(input, &line, &half);
        assert_eq!((c.shrubs_trimmed, c.shrubs_moved, c.shrubs_dropped), (1, 2, 1), "{kept:?}");
        assert_eq!(kept.len(), 4);
        for t in &kept {
            let edge = t.n.abs() - 2.5;
            assert!(edge - t.crown_radius.max(SHRUB_MIN_RADIUS) * CARD_SLACK >= SHRUB_GAP - 1e-9, "{t:?}");
        }
    }

    #[test]
    fn a_low_crown_leaves_the_road_and_a_high_one_may_overhang() {
        let (line, half) = straight();
        let input = vec![
            placed(5., Kind::Conifer, 10., 2.5),
            placed(5., Kind::Broadleaf, 20., 4.),
            placed(4., Kind::Broadleaf, 8., 3.),
        ];
        let (kept, c) = clear(input, &line, &half);
        assert_eq!(kept.len(), 3);
        assert_eq!((c.trees_trimmed, c.trees_moved, c.trees_dropped), (1, 1, 0), "{c:?} {kept:?}");
        assert!(kept[1].n == 5. && kept[1].crown_radius == 4.);
        assert!(kept[0].n - 2.5 >= TRUNK_GAP);
    }

    #[test]
    fn a_tree_at_the_edge_keeps_its_height_and_the_fill_under_it_goes() {
        let (line, half) = straight();
        // A 16 m LiDAR beech 1.2 m past the edge (y 3.7), fill shrubs under its crown and beyond it, one on the asphalt's lip.
        let fill = |n: f64, e: f64| TreePlacement { fill: true, e, ..placed(n, Kind::Shrub, 2.5, 0.8) };
        let input = vec![
            placed(3.7, Kind::Broadleaf, 16., 4.),
            fill(5., 50.),
            fill(-6., 50.),
            fill(13., 50.),
            placed(2.6, Kind::Broadleaf, 16., 4.),
        ];
        let (kept, c) = clear(input, &line, &half);
        assert_eq!(kept[0].height, 16., "{kept:?}");
        assert!(kept[0].n - 2.5 >= TRUNK_GAP - 1e-9, "the trunk keeps its gap: {kept:?}");
        // The shrub under the crown goes; the one across the road and the one past 8 m stay; the trunk 0.1 m off the asphalt goes.
        assert_eq!((c.fill_dropped, c.trees_dropped, kept.len()), (1, 1, 3), "{c:?} {kept:?}");
        assert!(kept[1..].iter().all(|t| t.kind == Kind::Shrub && t.n != 5.));
    }

    #[test]
    fn tall_cover_is_set_back_on_the_inside_of_a_bend_only() {
        // A left bend of radius 30 m (a circle about (0, 30) from (0, 0)).
        let points: Vec<[f64; 3]> = (0..=40)
            .map(|i| {
                let a = f64::from(i) * 2.5 / 30.;
                [30. * a.sin(), 30. * (1. - a.cos()), 0.]
            })
            .collect();
        let line = Line::new(points, vec![5.; 41]);
        let half = vec![2.5; 41];
        let at = |r: f64| {
            let a = 1.5;
            let p = [r * f64::sin(a), 30. - r * f64::cos(a)];
            TreePlacement {
                e: p[0],
                n: p[1],
                ground_z: 0.,
                height: 2.,
                crown_radius: 0.7,
                kind: Kind::Shrub,
                fill: false,
                cover: Default::default(),
                species: Default::default(),
                source: crate::trees::Source::Lidar,
                hand_kind: false,
                leaves: None,
            }
        };
        let (kept, c) = clear(vec![at(30. - 5.), at(30. + 5.)], &line, &half);
        assert_eq!(c.shrubs_moved + c.shrubs_lowered, 1, "{c:?}");
        let outer = at(30. + 5.);
        assert!((kept[1].e, kept[1].n, kept[1].height) == (outer.e, outer.n, 2.), "{kept:?}");
        assert!(kept[0].n != at(30. - 5.).n, "{kept:?}");
    }

    #[test]
    fn on_a_lane_a_trunk_stands_at_the_edge_and_a_broadleaf_keeps_its_crown() {
        let (line, half) = straight();
        let input = vec![
            placed(1., Kind::Broadleaf, 12., 4.),
            placed(3.5, Kind::Broadleaf, 8., 3.),
            placed(3.5, Kind::Conifer, 10., 2.5),
            placed(-4.5, Kind::Shrub, 2., 1.5),
        ];
        let (kept, c) = clear_lanes(input.clone(), &line, &half, &[true; 11]);
        let keys = |v: &[TreePlacement]| v.iter().map(|t| (t.e, t.n, t.crown_radius, t.height)).collect::<Vec<_>>();
        assert_eq!(kept.len(), 4, "{kept:?}");
        // The crown over the asphalt stands at the edge, whole; 1 m off, the low crown is kept whole too.
        assert!((kept[0].n - 2.5 - LANE_TRUNK_GAP).abs() < 1e-9 && kept[0].crown_radius == 4.);
        assert!(kept[1].n == 3.5 && kept[1].crown_radius == 3.);
        // A conifer's crown and a shrub keep the rules of every road.
        let key = |t: &TreePlacement| (t.e, t.n, t.crown_radius, t.height);
        assert_eq!(key(&kept[2]), key(&clear(vec![input[2]], &line, &half).0[0]));
        assert_eq!(key(&kept[3]), key(&clear(vec![input[3]], &line, &half).0[0]));
        assert_eq!(c.trees_dropped, 0);
        // Off a lane the crown over the asphalt goes and the low crown is cut, as before.
        let (kept, c) = clear_lanes(input.clone(), &line, &half, &[false; 11]);
        assert_eq!((kept.len(), c.trees_dropped), (3, 1));
        assert_eq!(keys(&clear(input, &line, &half).0), keys(&kept));
    }
}
