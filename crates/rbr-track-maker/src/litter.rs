//! Leaf litter painted into the near ground's photo under the trees' crowns. From above, the summer photo shows the
//! canopy, not the floor under it, so a wood's floor came out as green as a pasture; the video's floors are brown litter
//! (November). Each pixel within [`INNER`] of a crown's radius goes towards [`LITTER`] times its own (clamped)
//! luminance, fading out to [`OUTER`] of it. Shrubs are left alone (hedges stand on the verge).
use crate::rock::noise;
use crate::trees::{Kind, TreePlacement};
use std::collections::HashMap;

/// Fractions of the crown radius: full litter within the first, none past the second.
const INNER: f64 = 0.7;
const OUTER: f64 = 1.15;
/// The litter's colour as multiples of the pixel's luminance, which is held within [`LUMA`] (of 255).
/// The floor is brown beech and oak litter ([`LITTER`]) with orange drifts ([`ORANGE`]) and patches of moss and green
/// ([`MOSS`]) over metres (world noise, so tiles agree), as the video's November floors are; the photos of the detail layers
/// (`leaf_litter`) carry the leaves themselves. Street View's wet litter is a dull olive-brown (Chevron 8.05 km bank
/// 130, 125, 89): [1.18, 0.88, 0.52] and orange [1.38, 0.9, 0.38] drew it bright orange-tan.
const LITTER: [f32; 3] = [1.12, 0.95, 0.7];
const ORANGE: [f32; 3] = [1.22, 0.92, 0.6];
const MOSS: [f32; 3] = [0.82, 1.0, 0.5];
const LUMA: (f32, f32) = (56., 90.);
/// How much of the way to the litter a pixel goes under a crown.
const STRENGTH: f32 = 0.85;
/// Bucket size (m) of the crowns' index.
const CELL: f64 = 32.;
/// A tree is in a wood (gets litter) with this many other trees within [`STAND`] metres; a lone tree or a row in a
/// pasture keeps its grass, as the video's do.
const NEIGHBOURS: usize = 3;
const STAND: f64 = 12.;

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// The litter's colour (multiples of luminance) at world metres `(e, n)`: brown, orange drifts of 4-9 m, moss patches of 3-6 m.
pub(crate) fn floor_hue(e: f64, n: f64) -> [f32; 3] {
    let orange = smooth(f64::from(0.65 * noise(e, n, 8., 21) + 0.35 * noise(e, n, 3., 22) - 0.42) / 0.3);
    let moss = 0.8 * smooth(f64::from(0.6 * noise(e, n, 6., 23) + 0.4 * noise(e, n, 2.5, 24) - 0.6) / 0.15);
    std::array::from_fn(|c| {
        let leaf = LITTER[c] + (ORANGE[c] - LITTER[c]) * orange;
        leaf + (MOSS[c] - leaf) * moss
    })
}

/// A crown: its centre and radius.
type Crown = ([f64; 2], f64);

/// The crowns of the trees in woods, bucketed by [`CELL`].
pub struct Crowns {
    cells: HashMap<(i64, i64), Vec<Crown>>,
    /// Every tree's trunk (not only in woods): its centre and the radius of its dark contact patch, bucketed by [`CELL`].
    bases: HashMap<(i64, i64), Vec<Crown>>,
}

/// The ground at a trunk's foot is dark (roots, litter, shade): within [`BASE_INNER`] of the patch radius the pixel goes
/// [`BASE_DARK`] of the way to [`BASE_HUE`] times its luminance, fading out at [`BASE_OUTER`] times it; the radius is
/// [`BASE_RADIUS`] m plus [`BASE_SHARE`] of the tree's height.
const BASE_RADIUS: f64 = 1.0;
const BASE_SHARE: f64 = 0.03;
const BASE_INNER: f64 = 0.7;
const BASE_OUTER: f64 = 2.2;
const BASE_DARK: f32 = 0.7;
const BASE_HUE: [f32; 3] = [0.5, 0.4, 0.3];

/// The trees in woods: those with more than [`NEIGHBOURS`] others within [`STAND`] metres (shrubs are not trees here).
pub fn wood_trees(trees: &[TreePlacement]) -> Vec<&TreePlacement> {
    let key = |e: f64, n: f64| ((e / CELL).floor() as i64, (n / CELL).floor() as i64);
    let mut all = HashMap::<(i64, i64), Vec<&TreePlacement>>::new();
    for t in trees.iter().filter(|t| t.kind != Kind::Shrub && t.crown_radius > 0.) {
        all.entry(key(t.e, t.n)).or_default().push(t);
    }
    let mut wood = Vec::new();
    for (&(cx, cy), cell) in &all {
        for &t in cell {
            let near = (cx - 1..=cx + 1)
                .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
                .flat_map(|k| all.get(&k).into_iter().flatten())
                .filter(|o| (o.e - t.e).hypot(o.n - t.n) <= STAND)
                .count();
            // `near` counts the tree itself.
            if near > NEIGHBOURS {
                wood.push(t);
            }
        }
    }
    wood
}

impl Crowns {
    pub fn new(trees: &[TreePlacement]) -> Crowns {
        let mut cells = HashMap::<(i64, i64), Vec<Crown>>::new();
        for t in wood_trees(trees) {
            cells
                .entry(((t.e / CELL).floor() as i64, (t.n / CELL).floor() as i64))
                .or_default()
                .push(([t.e, t.n], t.crown_radius));
        }
        let mut bases = HashMap::<(i64, i64), Vec<Crown>>::new();
        for t in trees.iter().filter(|t| t.kind != Kind::Shrub && t.height >= 4.) {
            bases
                .entry(((t.e / CELL).floor() as i64, (t.n / CELL).floor() as i64))
                .or_default()
                .push(([t.e, t.n], BASE_RADIUS + BASE_SHARE * t.height));
        }
        Crowns { cells, bases }
    }

    /// Darkens the `w` x `h` picture of the square `side` metres from `corner` (rows from the north) at the trunks' feet.
    fn paint_bases(&self, rgba: &mut [u8], w: u32, h: u32, corner: [f64; 2], side: f64) {
        let per_pixel = side / f64::from(w);
        let top = corner[1] + side;
        let (x0, y0) = (((corner[0] - 4.) / CELL).floor() as i64, ((corner[1] - 4.) / CELL).floor() as i64);
        let (x1, y1) = (((corner[0] + side + 4.) / CELL).floor() as i64, ((top + 4.) / CELL).floor() as i64);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                for &(c, r) in self.bases.get(&(cx, cy)).into_iter().flatten() {
                    let out = r * BASE_OUTER;
                    let (px0, px1) =
                        (((c[0] - out - corner[0]) / per_pixel).floor(), ((c[0] + out - corner[0]) / per_pixel).ceil());
                    let (py0, py1) =
                        (((top - c[1] - out) / per_pixel).floor(), ((top - c[1] + out) / per_pixel).ceil());
                    for py in (py0.max(0.) as u32)..(py1.min(f64::from(h)).max(0.) as u32) {
                        for px in (px0.max(0.) as u32)..(px1.min(f64::from(w)).max(0.) as u32) {
                            let (e, n) = (
                                corner[0] + (f64::from(px) + 0.5) * per_pixel,
                                top - (f64::from(py) + 0.5) * per_pixel,
                            );
                            // An uneven edge: roots and litter do not make a disc.
                            let wobble = 0.8 + 0.4 * f64::from(noise(e, n, 0.7, 31));
                            let d = (e - c[0]).hypot(n - c[1]) / (r * wobble);
                            if d >= BASE_OUTER {
                                continue;
                            }
                            let t = ((d - BASE_INNER) / (BASE_OUTER - BASE_INNER)).clamp(0., 1.) as f32;
                            let k = (1. - t * t * (3. - 2. * t)) * BASE_DARK;
                            let at = ((py * w + px) * 4) as usize;
                            let p = &mut rgba[at..at + 3];
                            let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
                            let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                            for i in 0..3 {
                                p[i] = (c[i] + (BASE_HUE[i] * luma - c[i]) * k).round().clamp(0., 255.) as u8;
                            }
                        }
                    }
                }
            }
        }
    }

    /// The crowns' coverage of the `w` x `h` picture of the square `side` metres from `corner` (rows from the north), 1
    /// under a crown and 0 beyond it, each crown taken `grow` metres wider; `None` when no crown reaches it.
    pub fn weights(&self, w: u32, h: u32, corner: [f64; 2], side: f64, grow: f64) -> Option<Vec<f32>> {
        let per_pixel = side / f64::from(w);
        let top = corner[1] + side;
        let reach = 12. + grow;
        let (x0, y0) = (((corner[0] - reach) / CELL).floor() as i64, ((corner[1] - reach) / CELL).floor() as i64);
        let (x1, y1) = (((corner[0] + side + reach) / CELL).floor() as i64, ((top + reach) / CELL).floor() as i64);
        let mut weight = vec![0f32; (w * h) as usize];
        let mut any = false;
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                for &(c, r) in self.cells.get(&(cx, cy)).into_iter().flatten() {
                    let r = r + grow;
                    let out = r * OUTER;
                    let (px0, px1) =
                        (((c[0] - out - corner[0]) / per_pixel).floor(), ((c[0] + out - corner[0]) / per_pixel).ceil());
                    let (py0, py1) =
                        (((top - c[1] - out) / per_pixel).floor(), ((top - c[1] + out) / per_pixel).ceil());
                    for py in (py0.max(0.) as u32)..(py1.min(f64::from(h)) as u32) {
                        for px in (px0.max(0.) as u32)..(px1.min(f64::from(w)) as u32) {
                            let (e, n) = (
                                corner[0] + (f64::from(px) + 0.5) * per_pixel,
                                top - (f64::from(py) + 0.5) * per_pixel,
                            );
                            let d = (e - c[0]).hypot(n - c[1]) / r;
                            if d >= OUTER {
                                continue;
                            }
                            let t = ((d - INNER) / (OUTER - INNER)).clamp(0., 1.) as f32;
                            let k = 1. - t * t * (3. - 2. * t);
                            let at = (py * w + px) as usize;
                            weight[at] = weight[at].max(k);
                            any = true;
                        }
                    }
                }
            }
        }
        any.then_some(weight)
    }

    /// How wooded a point is by its trees (any size, not only the woods' crowns): the number of trunks within `reach`
    /// metres over `full`, at most 1. A clearing among scattered trees counts, as a lone tree does not.
    pub fn stand(&self, e: f64, n: f64, reach: f64, full: f64) -> f32 {
        let (x0, y0) = (((e - reach) / CELL).floor() as i64, ((n - reach) / CELL).floor() as i64);
        let (x1, y1) = (((e + reach) / CELL).floor() as i64, ((n + reach) / CELL).floor() as i64);
        let count = (x0..=x1)
            .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
            .flat_map(|k| self.bases.get(&k).into_iter().flatten())
            .filter(|(c, _)| (c[0] - e).hypot(c[1] - n) <= reach)
            .count();
        (count as f64 / full).min(1.) as f32
    }

    /// Crown cover averaged over about 20 m, for the litter's distance fade: 4 m cells of [`Crowns::coverage`]
    /// (crown discs, no widening) blurred over [`COVER_BLUR`] cells, over the crowns' bounds and `0` outside. Closed
    /// woods read near 1, a lone tree near 0. Build once per stage; sample per corner.
    pub fn cover_grid(&self) -> CoverGrid {
        CoverGrid::new(self)
    }

    /// The crowns' coverage at a point (1 under a crown, 0 beyond), each crown taken `grow` metres wider.
    pub fn coverage(&self, e: f64, n: f64, grow: f64) -> f32 {
        let reach = 12. + grow;
        let (x0, y0) = (((e - reach) / CELL).floor() as i64, ((n - reach) / CELL).floor() as i64);
        let (x1, y1) = (((e + reach) / CELL).floor() as i64, ((n + reach) / CELL).floor() as i64);
        let mut best = 0f32;
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                for &(c, r) in self.cells.get(&(cx, cy)).into_iter().flatten() {
                    let d = (e - c[0]).hypot(n - c[1]) / (r + grow);
                    if d < OUTER {
                        let t = ((d - INNER) / (OUTER - INNER)).clamp(0., 1.) as f32;
                        best = best.max(1. - t * t * (3. - 2. * t));
                    }
                }
            }
        }
        best
    }

    /// Paints the litter into the `w` x `h` picture of the square `side` metres from `corner` (rows from the north).
    pub fn paint(&self, rgba: &mut [u8], w: u32, h: u32, corner: [f64; 2], side: f64) {
        let Some(weight) = self.weights(w, h, corner, side, 0.) else {
            self.paint_bases(rgba, w, h, corner, side);
            return;
        };
        let per_pixel = side / f64::from(w);
        for (idx, (p, &k)) in rgba.chunks_exact_mut(4).zip(&weight).enumerate() {
            if k <= 0. {
                continue;
            }
            let (e, n) = (
                corner[0] + ((idx as u32 % w) as f64 + 0.5) * per_pixel,
                corner[1] + side - ((idx as u32 / w) as f64 + 0.5) * per_pixel,
            );
            let hue = floor_hue(e, n);
            let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
            let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(LUMA.0, LUMA.1);
            for i in 0..3 {
                p[i] = (c[i] + (hue[i] * luma - c[i]) * k * STRENGTH).round().clamp(0., 255.) as u8;
            }
        }
        self.paint_bases(rgba, w, h, corner, side);
    }
}

/// Metres of a [`CoverGrid`] cell, and the blur radius over it in cells (about 20 m across).
const COVER_CELL: f64 = 4.;
const COVER_BLUR: i64 = 2;
/// Metres past the crowns' bounds the grid reaches (the blur's span and a cell).
const COVER_MARGIN: f64 = 12.;

/// Crown cover averaged over about 20 m (see [`Crowns::cover_grid`]): bilinear over 4 m cells, `0` outside.
/// Closed woods read near 1, scattered trees near 0.
pub struct CoverGrid {
    origin: [f64; 2],
    side: [usize; 2],
    cells: Vec<f32>,
}

impl CoverGrid {
    fn new(crowns: &Crowns) -> CoverGrid {
        let mut bounds: Option<[f64; 4]> = None;
        for crowns in crowns.cells.values().flatten() {
            let (c, r) = (crowns.0, crowns.1);
            bounds = Some(match bounds {
                None => [c[0] - r, c[1] - r, c[0] + r, c[1] + r],
                Some([x0, y0, x1, y1]) => [x0.min(c[0] - r), y0.min(c[1] - r), x1.max(c[0] + r), y1.max(c[1] + r)],
            });
        }
        let Some([x0, y0, x1, y1]) = bounds else {
            return CoverGrid { origin: [0., 0.], side: [0, 0], cells: Vec::new() };
        };
        let side = [
            ((x1 - x0 + 2. * COVER_MARGIN) / COVER_CELL).ceil().max(1.) as usize,
            ((y1 - y0 + 2. * COVER_MARGIN) / COVER_CELL).ceil().max(1.) as usize,
        ];
        let (x0, y0) = (x0 - COVER_MARGIN, y0 - COVER_MARGIN);
        let centre = |i: usize, j: usize| [x0 + (i as f64 + 0.5) * COVER_CELL, y0 + (j as f64 + 0.5) * COVER_CELL];
        let mut coarse = vec![0f32; side[0] * side[1]];
        for (k, v) in coarse.iter_mut().enumerate() {
            let p = centre(k % side[0], k / side[0]);
            *v = crowns.coverage(p[0], p[1], 0.);
        }
        let mut cells = vec![0f32; side[0] * side[1]];
        for (k, v) in cells.iter_mut().enumerate() {
            let (i, j) = (k % side[0], k / side[0]);
            let (mut total, mut n) = (0f32, 0f32);
            for dj in -COVER_BLUR..=COVER_BLUR {
                for di in -COVER_BLUR..=COVER_BLUR {
                    let (a, b) = (i as i64 + di, j as i64 + dj);
                    if a >= 0 && b >= 0 && (a as usize) < side[0] && (b as usize) < side[1] {
                        total += coarse[(b as usize) * side[0] + a as usize];
                        n += 1.;
                    }
                }
            }
            *v = if n > 0. { total / n } else { 0. };
        }
        CoverGrid { origin: [x0, y0], side, cells }
    }

    /// The averaged cover at `(e, n)`, `0` outside the grid.
    pub fn at(&self, e: f64, n: f64) -> f32 {
        if self.cells.is_empty() {
            return 0.;
        }
        let (fx, fy) = ((e - self.origin[0]) / COVER_CELL - 0.5, (n - self.origin[1]) / COVER_CELL - 0.5);
        let (i, j) = (fx.floor() as i64, fy.floor() as i64);
        let (tx, ty) = ((fx - i as f64) as f32, (fy - j as f64) as f32);
        let cell = |a: i64, b: i64| {
            if a >= 0 && b >= 0 && (a as usize) < self.side[0] && (b as usize) < self.side[1] {
                self.cells[(b as usize) * self.side[0] + a as usize]
            } else {
                0.
            }
        };
        let (a, b, c, d) = (cell(i, j), cell(i + 1, j), cell(i, j + 1), cell(i + 1, j + 1));
        (a * (1. - tx) + b * tx) * (1. - ty) + (c * (1. - tx) + d * tx) * ty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(e: f64, n: f64, kind: Kind) -> TreePlacement {
        TreePlacement {
            e,
            n,
            ground_z: 0.,
            height: 15.,
            crown_radius: 4.,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
            leaves: None,
        }
    }

    #[test]
    fn under_a_crown_goes_brown_beyond_it_and_under_shrubs_stays() {
        let wood = [
            tree(20., 80., Kind::Broadleaf),
            tree(26., 80., Kind::Broadleaf),
            tree(14., 80., Kind::Conifer),
            tree(20., 86., Kind::Broadleaf),
        ];
        let mut all = wood.to_vec();
        all.extend([tree(70., 30., Kind::Shrub), tree(80., 60., Kind::Broadleaf)]);
        let crowns = Crowns::new(&all);
        let (w, h) = (100, 100);
        let mut rgba = [90u8, 120, 70, 255].repeat((w * h) as usize);
        crowns.paint(&mut rgba, w, h, [0., 0.], 100.);
        let px = |e: usize, n: usize| {
            let at = (((100 - n - 1) * w as usize) + e) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        let under = px(20, 80);
        assert!(under[0] > under[1] && under[1] > under[2], "{under:?}");
        assert_eq!(px(20, 70), [90, 120, 70]);
        // A lone tree keeps its grass but for the dark patch at its foot.
        assert_eq!(px(80, 55), [90, 120, 70]);
        let foot = px(80, 60);
        assert!(foot[1] < 90, "{foot:?}");
        assert_eq!(px(70, 30), [90, 120, 70]);
    }

    #[test]
    fn the_cover_grid_reads_high_in_a_stand_and_low_at_a_lone_tree() {
        let trees: Vec<_> = (0..3)
            .flat_map(|i| (0..3).map(move |j| tree(10. + 6. * i as f64, 10. + 6. * j as f64, Kind::Broadleaf)))
            .chain([tree(200., 200., Kind::Broadleaf)])
            .collect();
        let grid = Crowns::new(&trees).cover_grid();
        assert!(grid.at(16., 16.) > 0.6, "{}", grid.at(16., 16.));
        assert!(grid.at(34., 16.) < 0.3, "{}", grid.at(34., 16.));
        assert!(grid.at(200., 200.) < 0.3, "{}", grid.at(200., 200.));
        assert_eq!(grid.at(2000., 2000.), 0.);
        assert_eq!(Crowns::new(&[]).cover_grid().at(0., 0.), 0.);
    }

    #[test]
    fn a_clearing_among_trunks_counts_as_wooded_and_a_lone_tree_does_not() {
        let trees: Vec<_> = [(10., 10.), (20., 14.), (30., 8.), (14., 30.)]
            .iter()
            .map(|&(e, n)| tree(e, n, Kind::Broadleaf))
            .chain([tree(200., 200., Kind::Broadleaf)])
            .collect();
        let crowns = Crowns::new(&trees);
        assert_eq!(crowns.stand(20., 20., 25., 4.), 1.);
        assert_eq!(crowns.stand(20., 20., 25., 8.), 0.5);
        assert_eq!(crowns.stand(200., 200., 25., 4.), 0.25);
        assert_eq!(crowns.stand(120., 120., 25., 4.), 0.);
    }
}
