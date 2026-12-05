//! The road's relief where its wear is drawn: the repairs, trenches and potholes `roadwear` places in the long texture
//! are heights of the driven surface at the same place, a pure function of that placement (`roadwear::patches`,
//! `holes`, `alligator_zone` at the texel a vertex shows), so picture and bump coincide. On top of the pavement's own
//! field (`pavement`), on the paved strip, times the road look's `relief` (0..2, default 1).
//!
//! - Open pothole: a bowl [`PIT`] deep at the drawn pit 1 (never deeper than the drawn pit), its flank run over
//!   [`FLANK`] (a pothole narrower than twice that is shallower: never a wall), its outline the drawn one less the
//!   centimetre ragging of its rim.
//! - Filled pothole: a dome or a dish of up to [`FILLED`]; repair square and utility cut: the fill up to [`FILL`]
//!   against the old road (two in three settled, one proud); trench: settled [`TRENCH`]; each lip run over [`LIP`].
//! - Alligator stretches: a short field ([`SHORT_CELLS`], [`ALLIGATOR_RMS`]) fading in over [`RIM`] inside their rim;
//!   an unpaved lane: the same field over the whole lane at [`UNPAVED_RMS`].
//! - Cracks and seams: nothing (narrower than a tyre's contact); fresh and new asphalt: nothing.
//!
//! The band takes rows [`ROW`] apart over a feature and its lips, and the lane's three inner columns onto it (an open
//! or filled pothole: its centre and both rims at its middle row; a repair or trench: its cuts along the lane), easing
//! back over [`EASE`] either side ([`Tied::feature`], `remesh::Layout::feature`). One feature has the columns at a
//! time: the deepest first, the rest carried at the rows and columns they find ([`Tied::shared`] counts them).
use crate::road::{rnd, smooth};
use crate::roadwear::{self, Hole, Patch, LONGF, UNPAVED, VARIANTS};
use rbr_btb_writer::remesh::{COLUMNS, SIDE};

/// An open pothole's depth at the drawn pit 1, and the least run of its flank, metres.
pub const PIT: f64 = 0.03;
/// The flank: at least 0.12 m asked, and a grade of at most 20 % between neighbouring vertices: a smoothstep's
/// steepest is 1.5 times its mean, so 30 mm take 0.225 m.
pub const FLANK: f64 = 0.225;
/// A filled pothole's dome or dish at most, metres.
pub const FILLED: f64 = 0.006;
/// A repair's fill against the old road at most, a trench's settling, and the run of their lips, metres.
pub const FILL: f64 = 0.008;
pub const TRENCH: (f64, f64) = (0.005, 0.012);
pub const LIP: f64 = 0.1;
/// The short fields' cells (0.4 and 0.8 m asked; the lane's columns 0.7 m apart carry no less across), metres.
pub const SHORT_CELLS: [f64; 2] = [0.5, 1.];
/// The short fields' RMS on an alligator stretch and on an unpaved lane, and the alligator's fade inside its rim, metres.
pub const ALLIGATOR_RMS: f64 = 0.003;
pub const UNPAVED_RMS: f64 = 0.004;
pub const RIM: f64 = 0.3;
/// Rows over a feature at most this far apart, columns easing over this along, neighbouring columns at least this apart,
/// and the band's own fine step (rows held there on the short fields), metres.
pub const ROW: f64 = 0.125;
pub const EASE: f64 = 1.;
pub const GAP: f64 = 0.08;
const FINE: f64 = 0.25;

/// The paved strip at an arc length: where the texture's u starts (the right chamfer's foot, an offset) and its width
/// to the left foot, metres (`build::ribbon_rows` draws u over it).
pub type Frame = [f64; 2];

/// A feature placed along the line.
struct Placed {
    /// The arc lengths its rows lie [`ROW`] apart over.
    rows: [f64; 2],
    /// Its depth (the deepest takes the columns).
    depth: f64,
    /// The columns' places: none (a utility cut across the road).
    kind: Option<Columns>,
    /// Arc lengths of its columns' full places, the easing outside them.
    core: [f64; 2],
    variant: usize,
    index: usize,
}

#[derive(Clone, Copy)]
enum Columns {
    /// A pothole's centre and rims, as shares of the strip's width.
    Hole([f64; 3]),
    /// A repair's two cuts along the lane, at the row's v.
    Cuts,
}

/// The relief tied to the wear along one line.
pub struct Tied {
    /// The wear variant and the relief factor of each metre of the line (the ribbon's sections), none where no wear
    /// with a relief is drawn.
    metres: Vec<Option<(usize, f64)>>,
    /// The texture's period along (a width of the long texture), metres.
    period: f64,
    holes: Vec<Vec<Hole>>,
    patches: Vec<Vec<Patch>>,
    placed: Vec<Placed>,
    /// Which placed features take the columns.
    columns: Vec<usize>,
    /// The unit short field's RMS.
    short: f64,
}

/// Value noise of the short fields (`pavement`'s, other seeds).
fn short_unit(x: f64, y: f64) -> f64 {
    SHORT_CELLS
        .iter()
        .enumerate()
        .map(|(k, &cell)| {
            (cell / SHORT_CELLS[0]).sqrt() * crate::pavement::noise(x, y, cell, 0x5407 + k as u64, 0.3 + k as f64)
        })
        .sum()
}

impl Tied {
    /// The relief over a line `length` metres long whose metres carry `metres` (variant, factor), the texture's period
    /// `period`, the strip's frame at each arc length `frame`. None where nothing is tied.
    pub fn new(
        metres: Vec<Option<(usize, f64)>>,
        period: f64,
        length: f64,
        frame: &dyn Fn(f64) -> Frame,
    ) -> Option<Self> {
        let metres: Vec<Option<(usize, f64)>> =
            metres.into_iter().map(|m| m.filter(|(v, k)| *k > 0. && (matches!(v, 1..=3) || *v == UNPAVED))).collect();
        if metres.iter().all(Option::is_none) {
            return None;
        }
        let holes: Vec<Vec<Hole>> = (0..VARIANTS).map(roadwear::holes).collect();
        let patches: Vec<Vec<Patch>> = (0..VARIANTS).map(roadwear::patches).collect();
        let at = |s: f64| metres.get(s.max(0.).floor() as usize).copied().flatten().map(|m| m.0);
        let repeat = LONGF * period;
        let mut placed = Vec::new();
        for k in 0..=(length / repeat).ceil() as i64 {
            for variant in 1..=3 {
                for (index, h) in holes[variant].iter().enumerate() {
                    let s = (k as f64 * LONGF + h.v) * period;
                    if !(0. ..length).contains(&s) || at(s) != Some(variant) {
                        continue;
                    }
                    let f = frame(s);
                    // The rims at the middle row: the outline's widest across there.
                    let inside: Vec<f64> = (0..=96)
                        .map(|i| h.u + h.hu * (i as f64 / 48. - 1.) * 1.8)
                        .filter(|&u| h.depth(u, h.v, false).is_some_and(|d| d > 0.))
                        .collect();
                    let (Some(lo), Some(hi)) = (inside.first(), inside.last()) else { continue };
                    let along = 1.8 * h.hv * period;
                    placed.push(Placed {
                        rows: [s - along - FLANK, s + along + FLANK],
                        depth: if h.open { PIT } else { FILLED },
                        kind: Some(Columns::Hole([*lo, h.u, *hi].map(|u| f[0] + u * f[1]))),
                        core: [s - along, s + along],
                        variant,
                        index,
                    });
                }
                for (index, p) in patches[variant].iter().enumerate() {
                    let s = (k as f64 * LONGF + p.v) * period;
                    if !(0. ..length).contains(&s) || at(s) != Some(variant) {
                        continue;
                    }
                    let slant = p.hu * p.angle.sin().abs();
                    let end = (p.hv + slant + 0.05) * period + LIP;
                    placed.push(Placed {
                        rows: [s - end, s + end],
                        depth: if p.index <= 2 { TRENCH.1 } else { FILL },
                        kind: (p.index < 8).then_some(Columns::Cuts),
                        core: [s - end, s + end],
                        variant,
                        index: index + 100,
                    });
                }
            }
        }
        // The deepest feature takes the columns where windows would overlap.
        let mut order: Vec<usize> = (0..placed.len()).filter(|&i| placed[i].kind.is_some()).collect();
        order.sort_by(|&a, &b| {
            placed[b].depth.total_cmp(&placed[a].depth).then(placed[a].core[0].total_cmp(&placed[b].core[0]))
        });
        let mut columns: Vec<usize> = Vec::new();
        for i in order {
            let w = [placed[i].core[0] - EASE, placed[i].core[1] + EASE];
            if columns.iter().all(|&j| placed[j].core[1] + EASE <= w[0] || placed[j].core[0] - EASE >= w[1]) {
                columns.push(i);
            }
        }
        let samples: Vec<f64> =
            (0..20_000).map(|i| short_unit(7000. + i as f64 * 0.37, 3000. + i as f64 * 0.29)).collect();
        let short = (samples.iter().map(|v| v * v).sum::<f64>() / samples.len() as f64).sqrt();
        Some(Tied { metres, period, holes, patches, placed, columns, short })
    }

    /// The tied features: how many, and how many share the columns of a deeper one (carried at the band's rows and the
    /// columns they find).
    pub fn shared(&self) -> (usize, usize) {
        let with = self.placed.iter().filter(|p| p.kind.is_some()).count();
        (self.placed.len(), with - self.columns.len())
    }

    /// The tied heights at arc length `s`, `offset` from the line (plan point `plan`) on a strip `frame`, metres.
    pub fn height(&self, s: f64, offset: f64, plan: [f64; 2], frame: Frame) -> f64 {
        let Some((variant, factor)) = self.metres.get(s.max(0.).floor() as usize).copied().flatten() else { return 0. };
        let (u, v) = ((offset - frame[0]) / frame[1], (s / self.period).rem_euclid(LONGF));
        // Metres per texture unit (u over the strip's width, v over the period: about the same).
        let scale = (frame[1] + self.period) / 2.;
        let mut h = 0.;
        for hole in &self.holes[variant] {
            let Some(d) = hole.depth(u, v, false).filter(|d| *d > 0.) else { continue };
            let radius = (hole.hu * frame[1]).min(hole.hv * self.period);
            let x = d * radius;
            if hole.open {
                // As deep as the drawn pit, its flank over FLANK.
                h -= PIT * Hole::pit(d).min(smooth(0., FLANK, x));
            } else {
                let r = |j| rnd(hole.seed + 11, 0, j);
                let sign = if r(0) < 0.5 { 1. } else { -1. };
                h += sign * FILLED * (0.5 + 0.5 * r(1)) * smooth(0., LIP, x);
            }
        }
        for p in &self.patches[variant] {
            let Some(d) = p.cut(u, v) else { continue };
            let lip = smooth(-LIP / 2., LIP / 2., d * scale);
            if lip <= 0. {
                continue;
            }
            let r = |j| rnd(p.seed + 13, 0, j);
            let fill = if p.index <= 2 {
                -(TRENCH.0 + (TRENCH.1 - TRENCH.0) * r(0))
            } else {
                // Two in three settled, one proud.
                (0.25 + 0.75 * r(1)) * FILL * if r(0) < 2. / 3. { -1. } else { 1. }
            };
            h += fill * lip;
        }
        if roadwear::profile(variant).alligator {
            // Inside the drawn stretches only, fading in over RIM from their rim.
            let base = 1000 * variant as u64;
            let (du, dv) = (RIM / frame[1], RIM / self.period);
            let mean = (-1..=1)
                .flat_map(|a| (-1..=1).map(move |b| (a, b)))
                .map(|(a, b)| roadwear::alligator_zone(base, u + f64::from(a) * du, v + f64::from(b) * dv))
                .sum::<f64>()
                / 9.;
            h += ALLIGATOR_RMS * smooth(0.5, 1., mean) * short_unit(plan[0], plan[1]) / self.short;
        }
        if variant == UNPAVED {
            h += UNPAVED_RMS * short_unit(plan[0], plan[1]) / self.short;
        }
        h * factor
    }

    /// Whether a short field lies at arc length `s` across the lane columns `offsets`.
    fn short_at(&self, s: f64, offsets: &[f64; COLUMNS], frame: Frame) -> bool {
        let Some((variant, _)) = self.metres.get(s.max(0.).floor() as usize).copied().flatten() else { return false };
        if variant == UNPAVED {
            return true;
        }
        let v = (s / self.period).rem_euclid(LONGF);
        roadwear::profile(variant).alligator
            && (SIDE - 2..=SIDE + 2)
                .any(|j| roadwear::alligator_zone(1000 * variant as u64, (offsets[j] - frame[0]) / frame[1], v) > 0.05)
    }

    /// The band's say at arc length `s` over the section's columns `offsets` (`remesh::Layout::feature`): the most its
    /// written rows may lie apart and the columns' places.
    pub fn feature(&self, s: f64, offsets: &[f64; COLUMNS], frame: Frame) -> Option<(f64, [f64; COLUMNS])> {
        let mut step = f64::INFINITY;
        if self.placed.iter().any(|p| (p.rows[0]..=p.rows[1]).contains(&s)) {
            step = ROW;
        } else if self.short_at(s, offsets, frame) {
            step = FINE;
        }
        let places = self
            .columns
            .iter()
            .map(|&i| &self.placed[i])
            .find(|p| s > p.core[0] - EASE && s < p.core[1] + EASE)
            .and_then(|p| self.places(p, s, offsets, frame));
        if step.is_infinite() && places.is_none() {
            return None;
        }
        Some((step, places.unwrap_or(*offsets)))
    }

    /// The lane's inner columns moved onto feature `p` at `s`, eased from their usual places outside its core.
    fn places(&self, p: &Placed, s: f64, offsets: &[f64; COLUMNS], frame: Frame) -> Option<[f64; COLUMNS]> {
        let edges = [offsets[SIDE - 2], offsets[SIDE + 2]];
        let mut targets: Vec<f64> = match p.kind? {
            Columns::Hole(t) => t.to_vec(),
            Columns::Cuts => {
                let patch = &self.patches[p.variant][p.index - 100];
                let v = (s.clamp(p.core[0], p.core[1]) / self.period).rem_euclid(LONGF);
                let dv = (v - patch.v + LONGF / 2.).rem_euclid(LONGF) - LONGF / 2.;
                let (sin, cos) = patch.angle.sin_cos();
                // At the lip's inner end: the fill whole up to the column, the lip run out to the next one.
                let inner = LIP / 2. / frame[1];
                [-patch.hu + inner, patch.hu - inner]
                    .map(|side| frame[0] + (patch.u + (side - dv * sin) / cos) * frame[1])
                    .to_vec()
            }
        };
        targets.retain(|t| *t > edges[0] + GAP && *t < edges[1] - GAP);
        targets.sort_by(f64::total_cmp);
        targets.dedup_by(|b, a| *b - *a < GAP);
        if targets.is_empty() {
            return None;
        }
        let usual = [offsets[SIDE - 1], offsets[SIDE], offsets[SIDE + 1]];
        // Each order-keeping assignment of the targets to the three columns, an unassigned column kept or put between its
        // neighbours; the one moving the columns least.
        let mut best: Option<([f64; 3], f64)> = None;
        for mask in 0u8..8 {
            if mask.count_ones() as usize != targets.len() {
                continue;
            }
            let mut place = usual;
            let mut next = targets.iter();
            for (k, c) in place.iter_mut().enumerate() {
                if mask & (1 << k) != 0 {
                    *c = *next.next()?;
                }
            }
            let mut all = [edges[0], place[0], place[1], place[2], edges[1]];
            for k in 1..=3 {
                if mask & (1 << (k - 1)) == 0 && (all[k] - all[k - 1] < GAP || all[k + 1] - all[k] < GAP) {
                    all[k] = (all[k - 1] + all[k + 1]) / 2.;
                }
            }
            if all.windows(2).any(|w| w[1] - w[0] < GAP - 1e-9) {
                continue;
            }
            let cost = (1..=3).map(|k| (all[k] - usual[k - 1]).abs()).sum::<f64>();
            if best.is_none_or(|b| cost < b.1) {
                best = Some(([all[1], all[2], all[3]], cost));
            }
        }
        let (place, _) = best?;
        let ease = smooth(0., 1., 1. - (p.core[0] - s).max(s - p.core[1]).max(0.) / EASE);
        let mut out = *offsets;
        for k in 0..3 {
            out[SIDE - 1 + k] = usual[k] + (place[k] - usual[k]) * ease;
        }
        Some(out)
    }

    /// The stretches where the drawn ribbon takes the band's rows and columns, with its rows' step there: [`ROW`] over
    /// a feature's rows, [`FINE`] where columns ease.
    pub fn windows(&self) -> Vec<([f64; 2], f64)> {
        let rows = self.placed.iter().map(|p| (p.rows, ROW));
        let ease = self.columns.iter().map(|&i| ([self.placed[i].core[0] - EASE, self.placed[i].core[1] + EASE], FINE));
        rows.chain(ease).collect()
    }

    /// The tied features' middles, from the placement (for the proof and the tests): arc length, offset, the wear
    /// variant, what it is (`open`, `filled`, `trench`, `square`, `cut`) and whether the lane's columns are moved onto it.
    pub fn centres(&self, frame: &dyn Fn(f64) -> Frame) -> Vec<(f64, f64, usize, &'static str, bool)> {
        self.placed
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let s = (p.rows[0] + p.rows[1]) / 2.;
                let f = frame(s);
                let (u, kind) = match p.index.checked_sub(100) {
                    Some(i) => {
                        let patch = &self.patches[p.variant][i];
                        (
                            patch.u,
                            ["trench", "trench", "trench", "square", "square", "square", "square", "square", "cut"]
                                [patch.index as usize],
                        )
                    }
                    None => {
                        let h = &self.holes[p.variant][p.index];
                        (h.u, if h.open { "open" } else { "filled" })
                    }
                };
                (s, f[0] + u * f[1], p.variant, kind, self.columns.contains(&i))
            })
            .collect()
    }
}
