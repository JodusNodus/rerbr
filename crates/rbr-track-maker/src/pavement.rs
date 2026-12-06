//! The asphalt's own surface: a raised edge and unevenness. The re-mesher's even columns (a metre apart) carry neither a
//! chamfer a hand wide nor a swell a few metres long, so the band takes this module's [`Layout`](remesh::Layout): its
//! columns lie on the paved edge (the strip's last column on the asphalt, the chamfer's foot a hand outside it) and a
//! relief is added to the smoothed heights.
//!
//! The edge: a chamfer of [`WIDTH`] metres dropping `drop` metres to the verge, the drop the LiDAR's verge returns
//! show where they are found, [`DROP`] elsewhere, clamped to [`DROP_MIN`]-[`DROP_MAX`]; no deeper than the verge
//! already lies (a ditch or the terrain's own fall is not dropped twice), none beside a gutter or a side road's
//! mouth, on a bridge. Its width and its lowest crumbles vary with the map position.
//!
//! The unevenness: a field over the map (octaves of value noise, amplitudes growing with the square root of their cell,
//! so the power falls as the square of the frequency as ISO 8608's roads do) scaled so that its index along a straight
//! path (`IRI`, `rbr_btb_writer::iri`) is the one asked for; on the strip, fading out over a metre past the chamfer;
//! plus a shallow sag in each lane (the ruts, carried by the interior columns).
//!
//! The wear's own relief (`relief`: potholes, repairs, trenches, short fields where the texture draws them) is added on
//! the strip, with the band's closer rows and moved columns there.
use rbr_btb_writer::remesh::{Layout, COLUMNS, SIDE};

/// The chamfer's width is `WIDTH.0 + WIDTH.1 * drop` plus up to `WIDTH_NOISE` either way and `CRUMBLE_WIDTH` where it
/// crumbles, metres, within these bounds.
const WIDTH: (f64, f64) = (0.08, 1.2);
const WIDTH_NOISE: f64 = 0.04;
const CRUMBLE_WIDTH: f64 = 0.05;
const WIDTH_BOUNDS: (f64, f64) = (0.08, 0.24);
/// The drop from the paved edge to the verge where the LiDAR shows none, and the bounds a measured one is held to: a
/// lip of about 3 cm (user, 2026-11-30: "the raise should be like 3 cm, not a lot"; the LiDAR's median at Chevron is
/// 6.5 cm, and 3-10 cm drew a slab that seemed to float on the verge).
pub const DROP: f64 = 0.03;
pub const DROP_MIN: f64 = 0.02;
pub const DROP_MAX: f64 = 0.04;
/// Where the edge crumbles the asphalt's top edge sinks by up to this, metres.
const CRUMBLE: f64 = 0.012;
/// The verge's relief fades out from this far past the edge over [`FADE`] metres, as the verge cut (`ditch`) comes in.
const FADE_FROM: f64 = 0.7;
const FADE: f64 = 0.5;
/// Ground this much higher than the edge, at the foot or just past it, is a bank: no chamfer (none at all above it,
/// fading in from level), metres.
const RISES: f64 = 0.03;
/// The chamfer lies at least this far from the driveline (the wheel tracks' 0.75 m and a tyre's half width), fading in
/// over [`WHEELS_FADE`] more, metres.
const WHEELS: f64 = 1.;
const WHEELS_FADE: f64 = 0.4;
/// The band follows ground rising up to 0.3 m a column within this far of the driveline, metres.
const NEAR_BAND: f64 = 1.8;
/// The roughness fades out over this far past the chamfer's foot, metres.
const ROUGH_FADE: f64 = 1.;
/// The lane's sag: the interior columns sink by up to this, metres, times the unevenness up to [`RUT_MAX`] (a rough
/// road's 9 would sink a column 7 cm against its neighbours 1.25 m away: a step, not a rut).
const RUT: f64 = 0.008;
const RUT_MAX: f64 = 2.5;
/// The unevenness's octaves: cell sizes in metres (the amplitude of each goes with its square root).
const CELLS: [f64; 4] = [1.6, 3.2, 6.4, 12.8];
/// Where the edge and the roughness fade out around a bridge, a side road's mouth or a gutter, metres.
const TAPER: f64 = 4.;
/// Chord tolerance of the written faces on this road, metres (the band's own is 2 mm everywhere).
const TOLERANCE: f64 = 0.0035;
/// Columns beyond the chamfer's foot, as shares of the way to the band's edge.
const OUTSIDE: [f64; 4] = [0.12, 0.28, 0.55, 1.];

/// The band's smoothing along each column (LiDAR noise of the lanes), the Gaussian's sigma, metres.
const ALONG: f64 = 4.;

/// The unevenness asked for by default, m/km: an old minor road's.
pub const ROUGH: f64 = 1.0;

/// What the build asks of the asphalt.
pub struct Spec {
    /// The raised edge (off: the verge as the terrain gives it).
    pub edge: bool,
    /// The index of the unevenness alone, m/km, or none.
    pub rough: Option<f64>,
    /// The measured drop at each point of the line, left then right, metres (NaN where none was found).
    pub drop: Option<[Vec<f64>; 2]>,
}

/// A hash of a lattice point, -1 to 1.
fn hash(ix: i64, iy: i64, seed: u64) -> f64 {
    let mut h =
        (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed;
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h >> 11) as f64 / (1u64 << 52) as f64 - 1.
}

/// Value noise of cell size `cell` at a map point, -1 to 1, the lattice turned by `turn` radians.
pub(crate) fn noise(x: f64, y: f64, cell: f64, seed: u64, turn: f64) -> f64 {
    let (s, c) = turn.sin_cos();
    let (u, v) = ((x * c - y * s) / cell, (x * s + y * c) / cell);
    let (iu, iv) = (u.floor(), v.floor());
    let (fu, fv) = (u - iu, v - iv);
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let (fu, fv) = (smooth(fu), smooth(fv));
    let at = |i: f64, j: f64| hash(iu as i64 + i as i64, iv as i64 + j as i64, seed);
    let top = at(0., 0.) * (1. - fu) + at(1., 0.) * fu;
    let bottom = at(0., 1.) * (1. - fu) + at(1., 1.) * fu;
    top * (1. - fv) + bottom * fv
}

/// The unevenness field: metres over a map point.
#[derive(Clone, Copy, Debug)]
pub struct Rough {
    amplitude: f64,
}

impl Rough {
    fn unit(x: f64, y: f64) -> f64 {
        CELLS
            .iter()
            .enumerate()
            .map(|(k, &cell)| {
                (cell / CELLS[0]).sqrt() * noise(x, y, cell, 0x51ED + k as u64 * 7919, 0.5 + k as f64 * 0.9)
            })
            .sum()
    }

    /// The field whose index along a 3 km straight path (`rbr_btb_writer::iri`) is `iri` m/km.
    pub fn new(iri: f64) -> Rough {
        let (step, count) = (0.05, 60_000);
        let heading = 0.65f64;
        let profile: Vec<f64> = (0..count)
            .map(|i| {
                let d = i as f64 * step;
                Self::unit(120_000. + d * heading.cos(), 80_000. + d * heading.sin())
            })
            .collect();
        let unit = rbr_btb_writer::iri::iri(&profile, step);
        Rough { amplitude: if unit > 0. { iri / unit } else { 0. } }
    }

    pub fn at(&self, x: f64, y: f64) -> f64 {
        self.amplitude * Self::unit(x, y)
    }
}

/// The asphalt along the course's line.
pub struct Pavement {
    at: Vec<f64>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    lo: Vec<f64>,
    hi: Vec<f64>,
    /// Drop to the verge at each point, left then right.
    drop: [Vec<f64>; 2],
    edge: bool,
    rough: Option<Rough>,
    /// The roughness' factor at each point (none: 1, the spec's).
    uneven: Vec<f64>,
    /// Arc length ranges where neither edge nor roughness lies (bridges, side-road mouths).
    quiet: Vec<[f64; 2]>,
    /// Arc length ranges per side (left, right) where the edge is flush (gutters).
    flush: [Vec<[f64; 2]>; 2],
    /// The relief tied to the drawn wear, if any.
    tied: Option<crate::relief::Tied>,
}

fn lerp(at: &[f64], v: &[f64], s: f64) -> f64 {
    let i = at.partition_point(|&a| a <= s).clamp(1, at.len().max(2) - 1);
    let t = ((s - at[i - 1]) / (at[i] - at[i - 1]).max(1e-9)).clamp(0., 1.);
    v[i - 1] * (1. - t) + v[i] * t
}

/// 1 away from the ranges, 0 inside them, rising over [`TAPER`] metres.
fn clear(ranges: &[[f64; 2]], s: f64) -> f64 {
    ranges.iter().map(|r| ((r[0] - s).max(s - r[1]).max(0.) / TAPER).min(1.)).fold(1., f64::min)
}

impl Pavement {
    /// The asphalt of `spec` on a course whose line has points `plan` at arc lengths `at`, the paved strip's width
    /// and middle offset (left positive) at them. `drop` are the spec's drops at the same points.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        spec: &Spec,
        at: &[f64],
        plan: Vec<[f64; 2]>,
        width: &[f64],
        shift: &[f64],
        drop: Option<[Vec<f64>; 2]>,
        quiet: Vec<[f64; 2]>,
        flush: [Vec<[f64; 2]>; 2],
    ) -> Self {
        // A running median over 7 points (the strips' edges are only known to a quarter metre), none found: the median.
        let held = |v: &[f64]| -> Vec<f64> {
            (0..v.len())
                .map(|i| {
                    let mut w: Vec<f64> = v[i.saturating_sub(3)..=(i + 3).min(v.len() - 1)]
                        .iter()
                        .copied()
                        .filter(|d| !d.is_nan())
                        .collect();
                    w.sort_by(f64::total_cmp);
                    w.get(w.len() / 2).map_or(DROP, |d| d.clamp(DROP_MIN, DROP_MAX))
                })
                .collect()
        };
        let drop = match drop {
            Some([l, r]) => [held(&l), held(&r)],
            None => [vec![DROP; at.len()], vec![DROP; at.len()]],
        };
        Pavement {
            at: at.to_vec(),
            xs: plan.iter().map(|p| p[0]).collect(),
            ys: plan.iter().map(|p| p[1]).collect(),
            lo: shift.iter().zip(width).map(|(s, w)| s - w / 2.).collect(),
            hi: shift.iter().zip(width).map(|(s, w)| s + w / 2.).collect(),
            drop,
            edge: spec.edge,
            rough: spec.rough.map(Rough::new),
            uneven: Vec::new(),
            quiet,
            flush,
            tied: None,
        }
    }

    /// The same asphalt with the relief of the wear drawn on it: each metre's wear variant and relief factor (none: no
    /// wear drawn), the long texture's period along, metres.
    pub fn tied(mut self, metres: Vec<Option<(usize, f64)>>, period: f64) -> Self {
        let length = self.at.last().copied().unwrap_or(0.);
        self.tied = crate::relief::Tied::new(metres, period, length, &|s| self.frame(s));
        self
    }

    /// The relief tied to the wear, if any.
    pub fn wear(&self) -> Option<&crate::relief::Tied> {
        self.tied.as_ref()
    }

    /// Where the road texture's u starts at `s` (the right chamfer's foot) and the width it spans to the left one.
    pub fn frame(&self, s: f64) -> crate::relief::Frame {
        let (lo, hi) = self.edges(s);
        let [wr, wl] = self.widths(s);
        [lo - wr, hi + wl - (lo - wr)]
    }

    /// The same asphalt, its roughness times `uneven` at each point of the line (a worn stretch, an unpaved one).
    pub fn uneven(mut self, uneven: Vec<f64>) -> Self {
        self.uneven = uneven;
        self
    }

    /// The chamfer's drop and width on a side (0 left, 1 right) at arc length `s`, and how much of the asphalt's top
    /// edge crumbles (0-1).
    fn chamfer(&self, side: usize, s: f64) -> (f64, f64, f64) {
        if !self.edge {
            return (0., WIDTH.0 + 0.07, 0.);
        }
        let p = [lerp(&self.at, &self.xs, s), lerp(&self.at, &self.ys, s)];
        let drop = lerp(&self.at, &self.drop[side], s) * clear(&self.quiet, s) * clear(&self.flush[side], s);
        let n = noise(p[0], p[1], 3.1, 0xC0FFEE + side as u64, 0.3);
        let crumble =
            ((noise(p[0], p[1], 2.4, 0xBADC0DE + side as u64, 1.1) - 0.3) / 0.7).clamp(0., 1.) * clear(&self.quiet, s);
        let width = (WIDTH.0 + WIDTH.1 * drop + WIDTH_NOISE * n + CRUMBLE_WIDTH * crumble)
            .clamp(WIDTH_BOUNDS.0, WIDTH_BOUNDS.1);
        (drop, width, crumble)
    }

    /// The paved strip's edges (right, left offsets) at `s`.
    pub fn edges(&self, s: f64) -> (f64, f64) {
        (lerp(&self.at, &self.lo, s), lerp(&self.at, &self.hi, s))
    }

    /// The same, the inside of a bend held back to where the band reaches.
    fn strip(&self, s: f64, left: f64, right: f64) -> (f64, f64) {
        let (lo, hi) = self.edges(s);
        (lo.max(-0.8 * right).min(-0.6), hi.min(0.8 * left).max(0.6))
    }

    /// The chamfer's width each side (right, left) at `s`: the ribbon's edge columns lie this far outside the strip.
    pub fn widths(&self, s: f64) -> [f64; 2] {
        [self.chamfer(1, s).1, self.chamfer(0, s).1]
    }

    /// Metres past the strip's edge that count as the road's (a face on the chamfer keeps the road's surface id).
    pub fn margin(&self) -> f64 {
        WIDTH_BOUNDS.1
    }
}

impl Layout for Pavement {
    fn sigma(&self) -> f64 {
        ALONG
    }
    fn offsets(&self, s: f64, left: f64, right: f64) -> [f64; COLUMNS] {
        let (lo, hi) = self.strip(s, left, right);
        let [wr, wl] = self.widths(s);
        let mut o = [0.; COLUMNS];
        for (side, (edge, wide, reach)) in [(hi, wl, left), (-lo, wr, right)].into_iter().enumerate() {
            let sign = if side == 0 { 1. } else { -1. };
            let foot = edge + wide;
            let span = (reach - foot).max(0.3);
            let mut put = |k: usize, v: f64| {
                o[(SIDE as i64 + sign as i64 * k as i64) as usize] = sign * v;
            };
            put(1, edge / 2.);
            put(2, edge);
            put(3, foot);
            for (k, f) in OUTSIDE.iter().enumerate() {
                put(4 + k, foot + span * f);
            }
        }
        o
    }

    fn relief(
        &self,
        s: f64,
        plan: &[[f64; 2]; COLUMNS],
        offsets: &[f64; COLUMNS],
        heights: &[Option<f64>; COLUMNS],
    ) -> [f64; COLUMNS] {
        let mut out = [0.; COLUMNS];
        let uneven = if self.uneven.is_empty() { 1. } else { lerp(&self.at, &self.uneven, s) };
        let quiet = clear(&self.quiet, s) * uneven;
        let sunk = clear(&self.quiet, s) * uneven.min(RUT_MAX);
        let rough = |j: usize, fade: f64| self.rough.map_or(0., |r| r.at(plan[j][0], plan[j][1]) * quiet * fade);
        // The lane's sag at the interior columns (and a share at the centre's neighbours is not needed: it is the interior's),
        // `j` the column at `k`'s side.
        let sag = |k: usize, j: usize| {
            if self.rough.is_none() {
                return 0.;
            }
            let n = noise(plan[k][0], plan[k][1], 9., 0x5A6 + j as u64, 0.7);
            -RUT * sunk * (0.5 + 0.5 * n).clamp(0., 1.)
        };
        for (j, o) in out.iter_mut().enumerate().take(SIDE + 4).skip(SIDE - 3) {
            *o = rough(j, 1.);
        }
        // Full half way to the edge, where the interior columns lie, none at the centre and the edge (a column moved onto a
        // feature of the wear keeps the sag of its place).
        for k in SIDE - 1..=SIDE + 1 {
            let j = if offsets[k] > 0. { SIDE + 1 } else { SIDE - 1 };
            let mid = offsets[if j > SIDE { SIDE + 2 } else { SIDE - 2 }] / 2.;
            let share = (1. - (offsets[k] - mid).abs() / mid.abs().max(1e-9)).clamp(0., 1.);
            if share > 0. {
                out[k] += share * sag(k, j);
            }
        }
        for side in 0..2 {
            let k = |n: usize| if side == 0 { SIDE + n } else { SIDE - n };
            let (edge, foot) = (k(2), k(3));
            let (drop, _, crumble) = self.chamfer(side, s);
            let (Some(he), Some(hf)) = (heights[edge], heights[foot]) else { continue };
            // Ground that rises past the edge (a bank, a hedge row) has no verge to fall to: no chamfer there.
            // The chamfer fades out as the ground past the edge climbs from level to [`RISES`] over it (a switch would
            // step the surface from one section to the next).
            let rise = [foot, k(4)].iter().filter_map(|&j| heights[j]).fold(f64::MIN, f64::max) - he;
            // ...and as the edge comes within reach of the wheel tracks (0.75 m out, a tyre's half width more): where the
            // band is narrow, on the inside of a tight bend, the chamfer would lie under a wheel.
            let apart = ((offsets[edge].abs() - WHEELS) / WHEELS_FADE).clamp(0., 1.);
            let keep = (1. - rise / RISES).clamp(0., 1.) * apart;
            let crumble = crumble * keep;
            let delta = keep * (he - drop - hf).min(0.);
            out[edge] -= CRUMBLE * crumble;
            out[foot] += delta;
            let reach = offsets[foot].abs();
            for n in 4..=7 {
                let j = k(n);
                let beyond = offsets[j].abs() - reach;
                let fade = (1. - (beyond + (reach - offsets[edge].abs() - FADE_FROM)) / FADE).clamp(0., 1.);
                out[j] = delta * fade + rough(j, (1. - beyond / ROUGH_FADE).clamp(0., 1.));
            }
        }
        if let Some(tied) = &self.tied {
            let (frame, quiet) = (self.frame(s), clear(&self.quiet, s));
            for j in SIDE - 2..=SIDE + 2 {
                out[j] += quiet * tied.height(s, offsets[j], plan[j], frame);
            }
        }
        out
    }

    fn feature(&self, s: f64, next: f64, offsets: &[f64; COLUMNS]) -> Option<(Vec<f64>, [f64; COLUMNS])> {
        self.tied.as_ref()?.feature(s, next, offsets, self.frame(s))
    }

    fn allowance(&self, width: f64, offset: f64) -> f64 {
        // The chamfer's two columns lie a hand apart and fall by more than the level's slope allows over so little; and
        // within reach of the wheel tracks the band keeps going up a bank (it would else end under a wheel).
        let level = 0.15 * width + 0.05;
        if width < 0.3 || offset < NEAR_BAND {
            level.max(0.3)
        } else {
            level
        }
    }

    fn tolerance(&self) -> f64 {
        TOLERANCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(edge: bool, rough: Option<f64>) -> Pavement {
        let at: Vec<f64> = (0..=100).map(|i| f64::from(i) * 2.).collect();
        let plan: Vec<[f64; 2]> = at.iter().map(|&s| [1000. + s, 500.]).collect();
        let spec = Spec { edge, rough, drop: None };
        Pavement::new(&spec, &at, plan, &vec![5.; 101], &vec![0.5; 101], None, Vec::new(), [Vec::new(), Vec::new()])
    }

    #[test]
    fn the_roughness_is_the_same_at_a_place_every_time_and_has_the_index_asked() {
        let (a, b) = (Rough::new(3.), Rough::new(3.));
        assert_eq!(a.at(1234.5, 678.9), b.at(1234.5, 678.9));
        assert_eq!(Rough::new(3.).at(1234.5, 678.9), a.at(1234.5, 678.9));
        // Another straight path over the same field reads about the same.
        let profile: Vec<f64> =
            (0..40_000).map(|i| a.at(5000. + f64::from(i) * 0.05 * 0.8, 9000. + f64::from(i) * 0.05 * 0.6)).collect();
        let iri = rbr_btb_writer::iri::iri(&profile, 0.05);
        assert!((iri / 3. - 1.).abs() < 0.3, "{iri}");
        let twice = Rough::new(6.);
        assert!((twice.at(77., 88.) / a.at(77., 88.) - 2.).abs() < 0.05);
    }

    #[test]
    fn an_uneven_stretch_is_that_much_rougher_and_the_rest_as_it_was() {
        let (plain, worn) = (straight(false, Some(1.)), straight(false, Some(1.)).uneven(vec![2.; 101]));
        let o = plain.offsets(100., 7., 7.);
        let plan = [[1100., 500.]; COLUMNS];
        let level = [Some(10.); COLUMNS];
        let (a, b) = (plain.relief(100., &plan, &o, &level), worn.relief(100., &plan, &o, &level));
        assert!(a[SIDE] != 0. && (b[SIDE] / a[SIDE] - 2.).abs() < 1e-9, "{a:?} {b:?}");
        assert!((b[SIDE + 1] / a[SIDE + 1] - 2.).abs() < 1e-9, "{a:?} {b:?}");
        let same = straight(false, Some(1.)).uneven(vec![1.; 101]);
        assert_eq!(same.relief(100., &plan, &o, &level), a);
    }

    /// The band this layout re-meshes over flat ground (z 100) on a 240 m straight along x from (1000, 500), a 5 m lane:
    /// with the edge and the field at `uneven` times [`ROUGH`] (none: neither), and the wear variant `tied` drawn on it
    /// with that relief factor (the texture's period 5 m).
    pub(crate) fn band(
        uneven: Option<f64>,
        tied: Option<(usize, f64)>,
    ) -> (Pavement, Vec<rbr_btb_writer::geometry::Triangle>) {
        use rbr_btb_writer::geometry::{Grid, Triangle};
        let at: Vec<f64> = (0..=120).map(|i| f64::from(i) * 2.).collect();
        let points: Vec<[f64; 3]> = at.iter().map(|&s| [1000. + s, 500., 100.]).collect();
        let line = rbr_btb_writer::road::Line::new(points.clone(), vec![5.; at.len()]);
        let spec = Spec { edge: uneven.is_some(), rough: uneven.map(|_| ROUGH), drop: None };
        let n = at.len();
        let mut pave = Pavement::new(
            &spec,
            &at,
            points.iter().map(|p| [p[0], p[1]]).collect(),
            &vec![5.; n],
            &vec![0.; n],
            None,
            Vec::new(),
            [Vec::new(), Vec::new()],
        )
        .uneven(vec![uneven.unwrap_or(1.); n]);
        if let Some(t) = tied {
            pave = pave.tied(vec![Some(t); 241], 5.);
        }
        let flat = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| Triangle {
            pos: [[a[0], a[1], 100.], [b[0], b[1], 100.], [c[0], c[1], 100.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: Some(37),
        };
        let mut ground = Vec::new();
        for i in 0..30 {
            let (x0, x1) = (990. + f64::from(i) * 9., 999. + f64::from(i) * 9.);
            ground.push(flat([x0, 490.], [x1, 490.], [x1, 510.]));
            ground.push(flat([x0, 490.], [x1, 510.], [x0, 510.]));
        }
        let surface = rbr_btb_writer::remesh::build_with(&line, &Grid::new(ground.iter().collect(), 4.), Some(&pave));
        (pave, surface.triangles)
    }

    /// What the collision mesh carries of a factor `uneven` on [`ROUGH`] and the wear variant `tied` drawn there (at
    /// relief 1): the [`band`], its two wheel paths (0.75 m either side of the driveline) read every 5 cm over the middle
    /// 200 m, each with the terrain's own [`TERRAIN`] m/km added (a far part of the same field). Returns per path the IRI
    /// and the RMS against a 10 m moving mean, then the largest height difference between neighbouring lane vertices
    /// along a column and across a section and the steepest lane edge (a slope), and the mesh's along and across
    /// spacing on the lane (mean, metres).
    pub(crate) fn measure(uneven: f64, tied: Option<usize>) -> ([[f64; 2]; 2], [f64; 3], [f64; 2]) {
        use rbr_btb_writer::geometry::{Grid, Triangle};
        const TERRAIN: f64 = 3.;
        let (length, step) = (240., 0.05);
        let (_, triangles) = band(Some(uneven), tied.map(|v| (v, 1.)));
        let band = Grid::new(triangles.iter().collect(), 4.);
        let terrain = Rough::new(TERRAIN);
        let paths = [0.75, -0.75].map(|y| {
            let profile: Vec<f64> = (0..(200. / step) as usize)
                .map(|i| {
                    let x = 1000. + (length - 200.) / 2. + i as f64 * step;
                    let h = band.hits(x, 500. + y).first().map_or(f64::NAN, |(h, _)| *h);
                    h - 100. + terrain.at(x + 40_000., 500. + y + 30_000.)
                })
                .collect();
            let w = (5. / step) as usize;
            let rms = (w..profile.len() - w)
                .map(|i| {
                    let mean = profile[i - w..=i + w].iter().sum::<f64>() / (2 * w + 1) as f64;
                    (profile[i] - mean).powi(2)
                })
                .sum::<f64>()
                / (profile.len() - 2 * w) as f64;
            [rbr_btb_writer::iri::iri(&profile, step), rms.sqrt()]
        });
        // Lane faces: every corner within the paved strip, over the measured 200 m.
        let lane: Vec<&Triangle> = triangles
            .iter()
            .filter(|t| t.pos.iter().all(|p| (p[1] - 500.).abs() < 2.55 && (p[0] - 1120.).abs() < 100.))
            .collect();
        // The largest height difference between neighbours along a column, across a section, and the steepest edge.
        let mut jump = [0f64; 3];
        for t in &lane {
            for k in 0..3 {
                let (a, b) = (t.pos[k], t.pos[(k + 1) % 3]);
                let (dx, dy, dz) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs(), (a[2] - b[2]).abs());
                if dy < 1e-3 {
                    jump[0] = jump[0].max(dz);
                } else if dx < 1e-3 {
                    jump[1] = jump[1].max(dz);
                }
                jump[2] = jump[2].max(dz / dx.hypot(dy));
            }
        }
        let mut xs: Vec<f64> = lane.iter().flat_map(|t| t.pos.iter().map(|p| (p[0] * 1000.).round() / 1000.)).collect();
        let mut ys: Vec<f64> = lane.iter().flat_map(|t| t.pos.iter().map(|p| (p[1] * 1000.).round() / 1000.)).collect();
        for v in [&mut xs, &mut ys] {
            v.sort_by(f64::total_cmp);
            v.dedup();
        }
        let spacing = |v: &[f64]| (v[v.len() - 1] - v[0]) / (v.len() - 1).max(1) as f64;
        (paths, jump, [spacing(&xs), spacing(&ys)])
    }

    /// A digest of the relief of every column over a 200 m straight at the fresh and the new road's unevenness.
    fn digest(uneven: f64) -> u64 {
        let p = straight(true, Some(ROUGH)).uneven(vec![uneven; 101]);
        let level = [Some(10.); COLUMNS];
        (0..800).fold(0u64, |h, i| {
            let s = f64::from(i) * 0.25;
            let plan = std::array::from_fn(|j| [1000. + s, 500. + j as f64 * 0.5 - 3.5]);
            p.relief(s, &plan, &p.offsets(s, 7., 7.), &level)
                .iter()
                .fold(h, |h, v| (h ^ v.to_bits()).wrapping_mul(0x100_0000_01B3))
        })
    }

    #[test]
    fn the_fresh_and_the_new_road_keep_their_heights() {
        // The digests of the heights before the conditions' unevenness was raised (5 Dec 2026).
        assert_eq!(digest(crate::roadwear::UNEVEN[0]), 0xbcb0c82f88c17f20);
        assert_eq!(digest(crate::roadwear::UNEVEN[crate::roadwear::NEW]), 0x7dcb969b324ee576);
    }

    /// The conditions' unevenness as the collision carries it (`cargo test roughness -- --nocapture` prints it): the
    /// wheel paths' IRI about the brief's targets, and no neighbouring lane vertices more than 45 mm or a grade of 5 % apart
    /// (the unpaved lane stops there, short of its 10 m/km); then the same with the relief tied to the drawn wear
    /// (`crate::relief`), reported, not held to the field's targets.
    #[test]
    fn roughness_per_condition() {
        let targets = [(3.2, "fresh"), (3.5, "worn"), (5., "patched"), (8., "rough"), (3.1, "new"), (8.2, "unpaved")];
        for (v, (target, name)) in targets.iter().enumerate() {
            let k = crate::roadwear::UNEVEN[v];
            let (paths, jump, spacing) = measure(k, None);
            let (tied, tied_jump, tied_spacing) = measure(k, Some(v));
            println!(
                "{name:8} x{k:5.2}: IRI {:5.2} {:5.2} m/km, RMS(10 m) {:5.1} {:5.1} mm, largest step {:4.1} along {:4.1} across mm, slope {:4.1} %, mesh {:.2} m along {:.2} m across",
                paths[0][0],
                paths[1][0],
                paths[0][1] * 1000.,
                paths[1][1] * 1000.,
                jump[0] * 1000.,
                jump[1] * 1000.,
                jump[2] * 100.,
                spacing[0],
                spacing[1]
            );
            println!(
                "{:8}   tied: IRI {:5.2} {:5.2} m/km, RMS(10 m) {:5.1} {:5.1} mm, largest step {:4.1} along {:4.1} across mm, slope {:4.1} %, mesh {:.2} m along {:.2} m across",
                "",
                tied[0][0],
                tied[1][0],
                tied[0][1] * 1000.,
                tied[1][1] * 1000.,
                tied_jump[0] * 1000.,
                tied_jump[1] * 1000.,
                tied_jump[2] * 100.,
                tied_spacing[0],
                tied_spacing[1]
            );
            let iri = (paths[0][0] + paths[1][0]) / 2.;
            assert!((iri / target - 1.).abs() < 0.08, "{name} {iri}");
            assert!(jump[0].max(jump[1]) <= 0.045 && jump[2] < 0.05, "{name} {jump:?}");
            // Fresh and new asphalt tie nothing.
            if v == 0 || v == crate::roadwear::NEW {
                assert_eq!(tied, paths, "{name}");
            }
        }
    }

    /// The lane's neighbouring vertices of the tied relief alone (no field, no edge, no sag): at most 30 mm and a grade
    /// of 20 % apart.
    #[test]
    fn the_tied_relief_keeps_to_its_limits() {
        for v in [1, 2, 3, crate::roadwear::UNPAVED] {
            let (_, triangles) = band(None, Some((v, 1.)));
            let (mut step, mut grade, mut deepest) = (0f64, 0f64, 0f64);
            for t in triangles.iter().filter(|t| t.pos.iter().all(|p| (p[1] - 500.).abs() < 2.5)) {
                for k in 0..3 {
                    let (a, b) = (t.pos[k], t.pos[(k + 1) % 3]);
                    let dz = (a[2] - b[2]).abs();
                    step = step.max(dz);
                    grade = grade.max(dz / (a[0] - b[0]).hypot(a[1] - b[1]));
                    deepest = deepest.max(100. - a[2]);
                }
            }
            println!(
                "variant {v}: largest step {:.1} mm, grade {:.1} %, deepest {:.1} mm",
                step * 1e3,
                grade * 1e2,
                deepest * 1e3
            );
            assert!(step <= 0.03 + 1e-9 && grade <= 0.2, "variant {v}: {step} {grade}");
        }
    }

    /// The band's height under plan point (x, y).
    fn height(triangles: &[rbr_btb_writer::geometry::Triangle], x: f64, y: f64) -> f64 {
        triangles.iter().find_map(|t| t.height_at(x, y)).expect("on the band")
    }

    #[test]
    fn a_drawn_pothole_is_a_dip_and_a_repair_a_step_where_the_texture_draws_them() {
        use crate::road::SIDE as TEXELS;
        // The rough road's open potholes: the texel at the placement's centre is a pit, the band a bowl there.
        let (pave, triangles) = band(None, Some((3, 1.)));
        let tied = pave.wear().unwrap();
        let wear = crate::roadwear::Wear::generate(3);
        let texel = |s: f64, o: f64| {
            let f = pave.frame(s);
            let (u, v) = ((o - f[0]) / f[1], (s / 5.).rem_euclid(crate::roadwear::LONGF));
            wear.at((u * f64::from(TEXELS)) as u32, (v * f64::from(TEXELS)) as u32)
        };
        let ring = |s: f64, o: f64| {
            (0..16)
                .map(|k| f64::from(k) * std::f64::consts::TAU / 16.)
                .map(|a| height(&triangles, 1000. + s + 0.5 * a.cos(), 500. + o + 0.5 * a.sin()))
                .sum::<f64>()
                / 16.
        };
        let mut pits = 0;
        for (s, o, _, kind, columns) in
            tied.centres(&|s| pave.frame(s)).into_iter().filter(|c| (20. ..220.).contains(&c.0))
        {
            // Those that share a deeper one's columns are carried as the mesh allows.
            if kind != "open" || columns != "*" {
                continue;
            }
            assert!(texel(s, o).pit > 0.5, "the texture draws no pit at {s} {o}");
            let depth = height(&triangles, 1000. + s, 500. + o) - ring(s, o);
            println!("open pothole at {s:.2} {o:+.2}: centre minus ring {:.1} mm", depth * 1e3);
            assert!(depth < -0.006, "{s} {o}: {depth}");
            pits += 1;
        }
        assert!(pits >= 3, "{pits}");
        // A patched road's repairs: the texture's fill at the centre; a cut's or a square's step at its end across the lane
        // the drawn one where it has rows; a trench's dip under its middle where the lane's columns lie on it.
        let (pave, triangles) = band(None, Some((2, 1.)));
        let (_, plain) = band(None, None);
        let tied = pave.wear().unwrap();
        let wear = crate::roadwear::Wear::generate(2);
        let (mut steps, mut trenches) = (0, 0);
        for (s, o, _, kind, columns) in
            tied.centres(&|s| pave.frame(s)).into_iter().filter(|c| (20. ..220.).contains(&c.0))
        {
            if kind == "open" || kind == "filled" || columns == "~" {
                continue;
            }
            let f = pave.frame(s);
            let (u, v) = ((o - f[0]) / f[1], (s / 5.).rem_euclid(crate::roadwear::LONGF));
            assert!(
                wear.at((u * f64::from(TEXELS)) as u32, (v * f64::from(TEXELS)) as u32).shade != 1.,
                "no fill drawn at {s}"
            );
            let fill = tied.height(s, o, [1000. + s, 500. + o], f);
            let at = |q: f64, r: f64| tied.height(q, r, [1000. + q, 500. + r], pave.frame(q));
            if kind == "trench" && columns == "*" {
                // Under its middle: the band against the band without the tied relief.
                let dip = height(&triangles, 1000. + s, 500. + o) - height(&plain, 1000. + s, 500. + o);
                println!(
                    "trench at {s:.2} {o:+.2}: fill {:+.1} mm, the band's dip under its middle {:+.1} mm",
                    fill * 1e3,
                    dip * 1e3
                );
                assert!((dip - fill).abs() < 0.2 * fill.abs(), "{s}: {dip} against {fill}");
                trenches += 1;
                continue;
            }
            if kind == "trench" {
                continue;
            }
            // Along the road from the centre to the cut across the lane (the tied height fallen to nothing).
            let Some(end) = (1..1000).map(|k| s + f64::from(k) * 0.01).find(|&q| at(q, o).abs() < 1e-5) else {
                continue;
            };
            // Overlapping another feature (the fill there not its own): the step is the other's too.
            if (at(end - 0.2, o) - fill).abs() > 1e-4 {
                continue;
            }
            // The step between the band's last row on the whole fill and its first one past the lip where the hand-cut side
            // wobbles (0.025 periods either way): the drawn one.
            let rows: std::collections::BTreeSet<i64> = triangles
                .iter()
                .flat_map(|t| t.pos)
                .filter(|p| (p[0] - 1000. - end).abs() < 3.5)
                .map(|p| ((p[0] - 1000.) * 1e4).round() as i64)
                .collect();
            let rows: Vec<f64> = rows.into_iter().map(|r| r as f64 * 1e-4).collect();
            let (Some(top), Some(next)) = (
                rows.iter().rev().find(|&&q| q < end && (at(q, o) - fill).abs() < 1e-4),
                rows.iter().find(|&&q| q >= end + 0.15),
            ) else {
                continue;
            };
            let step = height(&triangles, 1000. + top, 500. + o) - height(&triangles, 1000. + next, 500. + o);
            let drawn = at(*top, o) - at(*next, o);
            println!(
                "{kind}{columns} at {s:.2} {o:+.2}: fill {:+.1} mm, the band's step from row {top:.2} to {next:.2}: {:+.1} mm (drawn {:+.1})",
                fill * 1e3,
                step * 1e3,
                drawn * 1e3
            );
            // Across the lane a cut has the columns there; a square only where the lane's columns lie on it.
            if kind == "cut" || columns == "*" {
                assert!((step - drawn).abs() < 0.0015, "{s}: {step} against {drawn}");
                steps += 1;
            }
        }
        assert!(steps >= 3 && trenches >= 3, "{steps} {trenches}");
    }

    #[test]
    fn relief_nought_is_the_surface_as_before() {
        let bits = |t: Vec<rbr_btb_writer::geometry::Triangle>| -> Vec<u64> {
            t.iter().flat_map(|t| t.pos.into_iter().flatten().map(f64::to_bits)).collect()
        };
        for v in [1, 2, 3, crate::roadwear::UNPAVED] {
            let k = crate::roadwear::UNEVEN[v];
            assert!(bits(band(Some(k), Some((v, 0.))).1) == bits(band(Some(k), None).1), "variant {v}");
        }
    }

    #[test]
    fn the_columns_lie_on_the_edge_a_chamfer_outside_it_and_ascend() {
        let p = straight(true, None);
        let o = p.offsets(100., 7., 7.);
        assert_eq!(o[SIDE], 0.);
        assert!((o[SIDE + 2] - 3.).abs() < 1e-9 && (o[SIDE - 2] + 2.).abs() < 1e-9);
        let [wr, wl] = p.widths(100.);
        assert!((o[SIDE + 3] - 3. - wl).abs() < 1e-9 && (o[SIDE - 3] + 2. + wr).abs() < 1e-9);
        assert!(o.windows(2).all(|w| w[1] > w[0]), "{o:?}");
        assert_eq!(o[COLUMNS - 1], 7.);
    }

    #[test]
    fn the_chamfer_is_short_steep_and_never_a_wall_and_dropped_once() {
        let p = straight(true, None);
        for s in (0..200).map(f64::from) {
            let (drop, width, _) = p.chamfer(0, s);
            assert!((DROP_MIN..=DROP_MAX).contains(&drop), "{drop}");
            assert!((0.08..=0.24).contains(&width), "{width}");
            assert!(drop / width < 0.85, "{drop} over {width}: a step");
        }
        let o = p.offsets(100., 7., 7.);
        let plan = [[0.; 2]; COLUMNS];
        // The verge already 1.5 cm under the edge at the foot: only the rest of the drop more; 5 cm under: none.
        let mut h = [Some(100.); COLUMNS];
        h[SIDE + 3] = Some(99.985);
        let r = p.relief(100., &plan, &o, &h);
        let drop = p.chamfer(0, 100.).0;
        assert!((r[SIDE + 3] - (-(drop - 0.015))).abs() < 1e-9, "{}", r[SIDE + 3]);
        h[SIDE + 3] = Some(99.95);
        assert_eq!(p.relief(100., &plan, &o, &h)[SIDE + 3], 0.);
        // The verge keeps its fall to 0.7 m past the edge, where the verge cut takes over, and is the terrain's by 1.2 m.
        assert!(r[SIDE + 4].abs() <= r[SIDE + 3].abs() && r[SIDE + 4] != 0., "{r:?}");
        assert!(r[SIDE + 5].abs() < 1e-3 && r[SIDE + 6] == 0., "{r:?}");
    }

    #[test]
    fn no_chamfer_lies_under_a_wheel_track_and_a_bank_has_none() {
        let p = straight(true, None);
        let plan = [[1100., 500.]; COLUMNS];
        // The band only reaches 1.2 m left (inside a tight bend): the edge is 0.96 m out, within a tyre of the track.
        let o = p.offsets(100., 1.2, 7.);
        let r = p.relief(100., &plan, &o, &[Some(10.); COLUMNS]);
        assert_eq!(r[SIDE + 3], 0., "{r:?}");
        assert!(p.relief(100., &plan, &p.offsets(100., 7., 7.), &[Some(10.); COLUMNS])[SIDE + 3] < -0.02);
        // Ground 4 cm over the edge at the foot is a bank: nothing is dropped from it.
        let o = p.offsets(100., 7., 7.);
        let mut h = [Some(10.); COLUMNS];
        h[SIDE + 3] = Some(10.04);
        assert_eq!(p.relief(100., &plan, &o, &h)[SIDE + 3], 0.);
        // Half way up the fade the drop is half what it would be on level ground.
        h[SIDE + 3] = Some(10.015);
        let half = p.relief(100., &plan, &o, &h)[SIDE + 3];
        h[SIDE + 3] = Some(10.);
        let level = p.relief(100., &plan, &o, &h)[SIDE + 3];
        assert!(half < 0. && half > level, "{half} {level}");
    }

    #[test]
    fn a_flush_stretch_or_a_quiet_one_keeps_the_terrain() {
        let at: Vec<f64> = (0..=100).map(|i| f64::from(i) * 2.).collect();
        let plan: Vec<[f64; 2]> = at.iter().map(|&s| [1000. + s, 500.]).collect();
        let spec = Spec { edge: true, rough: Some(3.), drop: None };
        let p = Pavement::new(
            &spec,
            &at,
            plan,
            &vec![5.; 101],
            &vec![0.; 101],
            None,
            vec![[50., 70.]],
            [vec![[120., 140.]], Vec::new()],
        );
        assert_eq!(p.chamfer(0, 130.).0, 0.);
        assert!(p.chamfer(1, 130.).0 >= DROP_MIN, "the other side keeps its edge");
        assert_eq!(p.chamfer(0, 60.).0, 0.);
        let o = p.offsets(60., 7., 7.);
        let plan = [[1060., 500.]; COLUMNS];
        let r = p.relief(60., &plan, &o, &[Some(10.); COLUMNS]);
        assert!(r.iter().all(|v| *v == 0.), "{r:?}");
    }

    #[test]
    fn edge_off_keeps_the_heights_and_roughness_off_keeps_them_flat() {
        let p = straight(false, None);
        let o = p.offsets(100., 7., 7.);
        let plan = [[1100., 500.]; COLUMNS];
        let r = p.relief(100., &plan, &o, &[Some(10.); COLUMNS]);
        assert!(r.iter().all(|v| *v == 0.), "{r:?}");
        let rough = straight(false, Some(3.));
        let r = rough.relief(100., &plan, &o, &[Some(10.); COLUMNS]);
        assert!(r[SIDE] != 0. && r[SIDE + 7] == 0.);
    }
}
