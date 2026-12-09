//! The road's wear (`surface.wear` of the road look): repaired patches with a sealed seam, trenches, cracks and
//! crazing in the wheel tracks, a crumbling edge with gravel and soil. Everything is a function of the texel, over the
//! long texture's own grid ([`SIDE`] across, [`LONG`] widths along, about 1 cm a texel), so the diffuse and the normal
//! map read the same cracks.
use crate::road::{noise, rnd, smooth, LONG, SIDE};
use std::f64::consts::TAU;

/// What the wear does to one texel.
#[derive(Clone, Copy, Default)]
pub struct Texel {
    /// A crack or a seam, 0..1: darkens the diffuse and cuts the normal map.
    pub groove: f32,
    /// The brightness of a repair (1: the plain road).
    pub shade: f32,
    /// How much the photo's grain is smoothed over (a fresh patch is finer than the old road).
    pub smooth: f32,
    /// How deep an open pothole is here, 0..1 (the normal map sinks it).
    pub pit: f32,
}

pub struct Wear {
    texels: Vec<Texel>,
}

/// What a stretch of road carries per repeat of the long texture. Real lanes are mostly plain, then a patched stretch,
/// now and then a trench: the variants differ in seed and in how many repairs they hold.
pub(crate) struct Profile {
    trenches: usize,
    squares: usize,
    utility: bool,
    cracks: usize,
    /// Long sealed cracks (3 cm wide, tens of metres) that read from the driver's seat.
    sealed: usize,
    /// Old, nearly road-toned fills (no dark new asphalt).
    faded: bool,
    /// The one sealed crack runs down the middle (an old lane's centre seam).
    centre: bool,
    /// The share of fills paler than the road (Street View: often paler, Theux s 9025, Chevron s 14225).
    pale: f64,
    /// The bitumen seal along a fill's cut, a continuous dark band of this strength (0: the faint broken seam).
    seal: f32,
    /// Open potholes and patched ones per repeat of the long texture.
    potholes: usize,
    filled: usize,
    /// Alligator cracking (a net of small polygons) in stretches along the wheel paths and the edges, and loose
    /// chippings scattered over the lane.
    pub(crate) alligator: bool,
}

/// The number of wear variants ([`Wear::generate`] takes 0..VARIANTS).
pub const VARIANTS: usize = 7;
/// The new road's variant: no repairs, no cracks.
pub const NEW: usize = 4;
/// An unpaved lane's: loose stone, nothing of asphalt on it ([`crate::road::texture_long_pixels`] draws it apart). The
/// road look's unpaved stretches (grip gravel or dirt) take it.
pub const UNPAVED: usize = 5;
/// A lane falling apart (the road look's `broken`): more of everything a rough one has, the binder gone in whole patches
/// (mottled, the stone base showing), dark wet holes close together, the edges ravelled into a wide band of grit and soil
/// (Street View, Theux s 1700-1835: with `rough` the lane still read as smooth tarmac with a few cracks; the user, 8 Dec
/// 2026: "still too good asphalt").
pub const BROKEN: usize = 6;

/// Shares of the road (in 1/20) that take each variant when a stretch does not name one: plain A, plain B, patched,
/// trench; the new road (no repairs, no cracks: a resurfaced main road) only where a stretch names it, the unpaved
/// lane where the stretch is one.
const SHARES: [usize; VARIANTS] = [7, 6, 4, 3, 0, 0, 0];

/// How uneven each variant's asphalt is, a factor on the pavement's roughness (`--road-rough`): the road feels as it looks.
/// With the field at 1 m/km and the terrain's own 3, the collision's wheel paths read 3.2 (fresh, new 3.1), 3.5 (worn),
/// 5.0 (patched), 8.1 (rough) and 8.1 m/km (unpaved: held where neighbouring lane vertices reach 45 mm, short of 10)
/// (`pavement::tests::measure`; the mesh's 3.5 mm chords lose some of the field, so the factors exceed the targets).
pub const UNEVEN: [f64; VARIANTS] = [1., 2.5, 5.3, 9.3, 0.8, 9.45, 9.3];

/// How dark each variant's wheel paths are, a factor on the look's `tracks` (negative: paler). A worn lane's wheel
/// paths are the same tone or a little paler, polished (Chevron s 2525-2875); a broken chip-sealed lane has no dark
/// bands (Chevron s 3475, Theux s 3025-3290). The unpaved lane draws its own.
pub const TRACKS: [f64; VARIANTS] = [1., -0.6, 0.6, 0., 1., 1., 0.];
/// Each variant's brightness, and its aggregate's speckle (a factor on the look's `grain`): worn asphalt is paler with
/// its fine aggregate showing, a broken one ravelled.
pub const TONE: [f64; VARIANTS] = [1., 1.08, 1., 1.03, 1., 1., 1.];
pub const GRAIN: [f64; VARIANTS] = [1., 1.6, 1.1, 1.5, 1., 1., 1.9];
/// How far each variant's edge crumbles in, a factor on [`edge`]'s bites: a broken lane's edge is ravelled.
pub const BITES: [f64; VARIANTS] = [1., 1., 1., 3., 1., 1., 3.];

/// The variant for the stretch starting at route metre `from`: a fixed draw, so a rebuilt piece keeps its roads. A
/// drawn trench (the rough variant) is worn: potholes and broken edges lie only where a stretch names them.
pub fn variant_at(from: f64) -> usize {
    let mut k = (rnd(90, from.round() as i64, 0) * 20.) as usize;
    let drawn = SHARES
        .iter()
        .position(|n| {
            let hit = k < *n;
            k = k.saturating_sub(*n);
            hit
        })
        .unwrap_or(0);
    if drawn == 3 {
        1
    } else {
        drawn
    }
}

pub(crate) fn profile(variant: usize) -> Profile {
    // The road look's conditions name these (fresh, worn, patched, rough): each has to read as itself from the driver's
    // seat. Sound asphalt with a few hairline cracks; an old polished road with its centre seam and hardly a crack
    // (Chevron s 2525-2875, 9475); repair strips and squares with sealed cuts, darker or paler (Chevron s 14075-14225,
    // Theux s 9025); a broken lane with potholes, patched ones, alligator cracking and loose chippings (Chevron
    // s 6225, Theux s 7225).
    let plain = Profile {
        trenches: 0,
        squares: 0,
        utility: false,
        cracks: 0,
        sealed: 0,
        faded: true,
        centre: false,
        pale: 0.,
        seal: 0.,
        potholes: 0,
        filled: 0,
        alligator: false,
    };
    match variant {
        0 => Profile { squares: 1, cracks: 6, ..plain },
        1 => Profile { squares: 1, cracks: 3, sealed: 1, centre: true, ..plain },
        2 => Profile {
            trenches: 3,
            squares: 5,
            utility: true,
            cracks: 12,
            sealed: 4,
            faded: false,
            pale: 0.45,
            seal: 0.4,
            ..plain
        },
        3 => Profile {
            trenches: 1,
            squares: 2,
            cracks: 24,
            sealed: 2,
            faded: false,
            // No paler fills on a broken road: a pale fill read as a manhole cover from the driver's seat.
            pale: 0.,
            seal: 0.3,
            potholes: 3,
            filled: 4,
            alligator: true,
            ..plain
        },
        BROKEN => Profile {
            trenches: 1,
            squares: 2,
            cracks: 40,
            sealed: 1,
            faded: false,
            pale: 0.,
            seal: 0.3,
            potholes: 7,
            filled: 5,
            alligator: true,
            ..plain
        },
        _ => plain,
    }
}

pub(crate) const LONGF: f64 = LONG as f64;

/// A repair as the Belgian road crews cut it: a rectangle or a trench strip with straight saw-cut sides, a little
/// off the road's axis, filled with newer asphalt (darker, smoother) or, on old ones, nearly the road's own tone.
pub(crate) struct Patch {
    /// Which repair: 0-2 a trench along the road, 3-7 a cut square, 8 the utility cut across it.
    pub(crate) index: i64,
    /// Centre across (share of the width) and along (widths), half sizes the same.
    pub(crate) u: f64,
    pub(crate) v: f64,
    pub(crate) hu: f64,
    pub(crate) hv: f64,
    /// The rectangle's turn off the road's axis, radians.
    pub(crate) angle: f64,
    /// The fill's brightness (1: the plain road).
    shade: f64,
    /// How much of the road's grain the fill loses.
    smooth: f32,
    pub(crate) seed: u64,
}

/// Fresh asphalt fills among the repairs, and the clear space (in road widths) a lane repair keeps from the centre line.
const FRESH_SHARE: f64 = 0.5;
const CENTRE_CLEAR: f64 = 0.05;

pub(crate) fn patches(variant: usize) -> Vec<Patch> {
    let mut out = Vec::new();
    let pr = profile(variant);
    let base = 1000 * variant as u64;
    // 0-2 trenches along the road, 3-7 cut squares, 8 an across-the-road utility cut.
    for i in (0..pr.trenches as i64).chain(3..3 + pr.squares as i64).chain(pr.utility.then_some(8)) {
        let r = |j| rnd(61 + base, i, j);
        let (hu, hv, angle) = match i {
            0..=2 => (0.05 + 0.025 * r(2), 0.6 + 1.1 * r(3), (r(4) - 0.5) * 0.03),
            3..=7 => (0.09 + 0.14 * r(2), 0.12 + 0.3 * r(3), (r(4) - 0.5) * 0.12),
            _ => (0.42 + 0.06 * r(2), 0.035 + 0.01 * r(3), (r(4) - 0.5) * 0.06),
        };
        let fresh = r(5) < FRESH_SHARE && !pr.faded;
        // A paler fill (cold mix, a dressing gone pale) instead of a darker one.
        let pale = !pr.faded && rnd(64 + base, i, 0) < pr.pale;
        // Along-road repairs sit in one lane, off the centre line (the paint is drawn over the whole road): only the cut
        // across the road spans it.
        let lane = |r0: f64, r1: f64| {
            let side = if r1 < 0.5 { -1. } else { 1. };
            0.5 + side * (hu + CENTRE_CLEAR + r0 * (0.42 - hu - CENTRE_CLEAR).max(0.))
        };
        out.push(Patch {
            index: i,
            u: if i == 8 { 0.5 } else { lane(r(0), r(8)) },
            v: r(1) * LONGF,
            hu,
            hv,
            angle,
            // New asphalt is clearly darker than the road it mends (Street View, Chevron s 1050 and 1300: dark sealed
            // patches and repair strips on pale old asphalt); at 0.9-0.99 no repair read from the driver's seat.
            shade: if pale {
                1.14 + 0.1 * r(6)
            } else if fresh {
                0.7 + 0.08 * r(6)
            } else if pr.faded {
                // Old repairs: a shade off the road either way.
                if r(7) < 0.5 {
                    0.9 + 0.04 * r(6)
                } else {
                    1.05 + 0.05 * r(6)
                }
            } else {
                0.8 + 0.06 * r(6)
            },
            smooth: if fresh && !pale { 0.85 } else { 0.5 },
            seed: 100 + base + i as u64,
        });
    }
    out
}

impl Patch {
    /// How far `(u, v)` lies inside the straight saw cut (negative outside), in widths, the hand-cut sides a hair
    /// uneven; none farther than 0.05 outside its box.
    pub(crate) fn cut(&self, u: f64, v: f64) -> Option<f64> {
        let long = i64::from(LONG);
        let dv = (v - self.v + LONGF / 2.).rem_euclid(LONGF) - LONGF / 2.;
        let du = u - self.u;
        if du.abs() > self.hu + 0.05 || dv.abs() > self.hv + 0.05 {
            return None;
        }
        let (sin, cos) = self.angle.sin_cos();
        let (pu, pv) = (du * cos + dv * sin, dv * cos - du * sin);
        Some(
            (self.hu - pu.abs()).min(self.hv - pv.abs())
                + 0.0015 * (noise(self.seed, u * 60., v * 60., 60, long * 60) - 0.5)
                + 0.05 * (noise(self.seed + 5, u * 7., v * 7., 7, long * 7) - 0.5),
        )
    }
}

/// A crack's path, a random walk of texels with branches, drawn into `groove` (`depth` 0 a crack, 1 a branch, 2 a wide
/// sealed crack without branches).
fn walk(groove: &mut [f32], seed: u64, from: (f64, f64), angle: f64, len: usize, strength: f32, depth: u32) {
    let wide = depth == 2;
    let (w, h) = (SIDE as usize, (SIDE * LONG) as usize);
    let (mut x, mut y, mut a) = (from.0, from.1, angle);
    for step in 0..len {
        if step % 3 == 0 {
            a += (rnd(seed, step as i64, 1) - 0.5) * 0.45;
        }
        x += a.sin();
        y += a.cos();
        if !(1. ..(w - 1) as f64).contains(&x) {
            return;
        }
        let taper = ((len - step) as f32 / 12.).min(1.) * (step as f32 / 6.).min(1.);
        let (xi, yi) = (x as usize, (y.rem_euclid(h as f64)) as usize);
        let brush: &[(isize, isize, f32)] = if wide {
            &[(0, 0, 1.0), (1, 0, 0.8), (-1, 0, 0.6), (0, 1, 0.5)]
        } else {
            &[(0, 0, 1.0), (1, 0, 0.3), (0, 1, 0.3)]
        };
        for &(dx, dy, k) in brush {
            let o = ((yi + h).wrapping_add_signed(dy) % h) * w + (xi as isize + dx) as usize;
            groove[o] = groove[o].max(strength * taper * k);
        }
        if depth == 0 && rnd(seed, step as i64, 2) < 0.012 {
            let side = if rnd(seed, step as i64, 3) < 0.5 { 0.9 } else { -0.9 };
            walk(groove, seed.wrapping_add(step as u64 * 31 + 7), (x, y), a + side, len / 4 + 6, strength * 0.7, 1);
        }
    }
}

impl Wear {
    pub fn generate(variant: usize) -> Wear {
        let (pr, base) = (profile(variant), 1000 * variant as u64);
        let (w, h) = (SIDE as usize, (SIDE * LONG) as usize);
        let mut groove = vec![0f32; w * h];
        let wf = f64::from(SIDE);
        // Cracks: mostly along the road beside the wheel tracks and the edges, some across.
        for i in 0..pr.cracks as i64 {
            let r = |j| rnd(62 + base, i, j);
            let along = i * 5 < pr.cracks as i64 * 4;
            let near = [0.06, 0.12, 0.3, 0.7, 0.88, 0.94][(r(0) * 6.) as usize % 6];
            let u = if along { near + (r(1) - 0.5) * 0.14 } else { 0.1 + 0.8 * r(1) };
            let angle = if along { (r(2) - 0.5) * 0.5 } else { std::f64::consts::FRAC_PI_2 + (r(2) - 0.5) * 1.1 };
            let len = if along { 80 + (r(3) * 520.) as usize } else { 50 + (r(3) * 260.) as usize };
            walk(
                &mut groove,
                700 + base + i as u64,
                (u * wf, r(4) * h as f64),
                angle,
                len,
                (0.25 + 0.4 * r(5)) as f32,
                0,
            );
        }
        // Sealed cracks: long, nearly along the road, by the wheel tracks and the edges.
        for i in 0..pr.sealed as i64 {
            let r = |j| rnd(63 + base, i, j);
            let u = if pr.centre {
                0.5 + (r(1) - 0.5) * 0.02
            } else {
                [0.12, 0.2, 0.5, 0.8, 0.88][(r(0) * 5.) as usize % 5] + (r(1) - 0.5) * 0.08
            };
            walk(
                &mut groove,
                800 + base + i as u64,
                (u * wf, r(4) * h as f64),
                (r(2) - 0.5) * 0.12,
                1200 + (r(3) * 1400.) as usize,
                0.55,
                2,
            );
        }
        // The alligator net lies in its own patches, whole where it lies (not thinned by the cracks' calm stretches).
        let mut net = vec![0f32; w * h];
        if pr.alligator {
            alligator(&mut net, base);
        }
        let ps = patches(variant);
        let hs = holes(variant);
        let long = i64::from(LONG);
        let mut texels = vec![Texel { groove: 0., shade: 1., smooth: 0., pit: 0. }; w * h];
        for y in 0..h {
            let v = (y as f64 + 0.5) / wf;
            for x in 0..w {
                let u = (x as f64 + 0.5) / wf;
                let o = y * w + x;
                // Cracks come in stretches: the road is calm where this is low.
                let density = smooth(0.4, 0.7, noise(70 + base, v * 1.5, 0., long * 3 / 2, 1));
                let groove = (groove[o] * (0.4 + 0.6 * density as f32)).max(net[o]);
                let mut t = Texel { groove, shade: 1., smooth: 0., pit: 0. };
                for p in &ps {
                    let Some(d) = p.cut(u, v) else { continue };
                    // The fill's edge is soft (a few centimetres), so no outline reads at driving distance.
                    let w = smooth(-0.012, 0.016, d) as f32;
                    if w > 0. {
                        t.shade *= 1. + (p.shade as f32 - 1.) * w;
                        t.smooth = t.smooth.max(p.smooth * w);
                    }
                    if pr.seal > 0. {
                        // The cut sealed with bitumen: a dark band a few centimetres wide along it, whole.
                        if (-0.01..0.002).contains(&d) {
                            t.groove = t.groove.max(pr.seal * (0.8 + 0.2 * smooth(-0.01, -0.004, d) as f32));
                        }
                    } else {
                        // The bitumen seam: a faint dark line just outside the cut, in short broken runs.
                        let run = noise(p.seed + 9, u * 25., v * 25., 25, long * 25) > 0.35;
                        if (-0.006..0.0).contains(&d) && run {
                            t.groove = t.groove.max(0.2);
                        }
                    }
                }
                for hole in &hs {
                    hole.lay(&mut t, u, v);
                }
                if pr.alligator {
                    chippings(&mut t, x, y, u, v);
                    // The cracked patches hold dirt and water: a little darker than the sound road about them.
                    t.shade *= 1. - 0.1 * alligator_zone(base, u, v) as f32;
                }
                if variant == BROKEN {
                    // The binder gone in patches metres long: darker where fines and water sit, paler where the stone
                    // base lies bare and dry.
                    let wet = smooth(0.5, 0.62, noise(91, u * 2.5, v * 2.2, 3, long * 11 / 5));
                    let bare = smooth(0.55, 0.68, noise(92, u * 3.5, v * 3., 4, long * 3));
                    t.shade *= (1. - 0.2 * wet as f32) * (1. + 0.14 * bare as f32 * (1. - wet as f32));
                    t.smooth = t.smooth.max(0.5 * wet as f32);
                }
                // The edge's own crack, a few centimetres in, broken into runs.
                let side = usize::from(u > 0.5);
                let e = u.min(1. - u);
                let line = 0.07 + 0.035 * (noise(66 + side as u64, v * 14., 0., long * 14, 1) - 0.5) * 2.;
                let cracks = variant != UNPAVED && noise(67 + side as u64, v * 10., 0., long * 10, 1) > 0.72;
                if (e - line).abs() < 0.0022 && cracks {
                    t.groove = t.groove.max(0.5);
                }
                texels[o] = t;
            }
        }
        Wear { texels }
    }

    pub fn at(&self, x: u32, y: u32) -> Texel {
        self.texels[(y * SIDE + x) as usize]
    }
}

/// A pothole, open (a dark pit of wet fines and gravel in a ravelled rim, sunk in the normal map) or filled (a darker
/// bitumen patch with straight cut sides), 0.3-0.8 m across, near an edge or in a wheel path (Chevron s 6225, Theux
/// s 7225). Both are darker than the road: a pale round fill read as a manhole cover (Theux s 1781, s 7610), and in
/// Street View the open ones are shadowed pits (Theux s 7575-7625, s 1700-1750).
pub(crate) struct Hole {
    pub(crate) u: f64,
    pub(crate) v: f64,
    /// Half sizes across (share of the width) and along (widths).
    pub(crate) hu: f64,
    pub(crate) hv: f64,
    pub(crate) open: bool,
    shade: f32,
    pub(crate) seed: u64,
}

pub(crate) fn holes(variant: usize) -> Vec<Hole> {
    let pr = profile(variant);
    let base = 1000 * variant as u64;
    (0..(pr.potholes + pr.filled) as i64)
        .map(|i| {
            let r = |j| rnd(65 + base, i, j);
            let open = (i as usize) < pr.potholes;
            // Most lie at the edges and in the wheel paths.
            let u = [0.13, 0.3, 0.7, 0.87, 0.5][(r(0) * 4.6) as usize % 5] + (r(1) - 0.5) * 0.08;
            let size = 0.15 + 0.25 * r(2); // metres, half
            Hole {
                u,
                v: r(3) * LONGF,
                hu: size / 4.5,
                hv: size * (0.7 + 0.6 * r(4)) / 4.5,
                open,
                shade: if open { 0.5 + 0.1 * r(5) as f32 } else { 0.74 + 0.08 * r(5) as f32 },
                seed: 200 + base + i as u64,
            }
        })
        .collect()
}

impl Hole {
    /// How far inside the outline (`a`, `b`) lies, in radii (negative outside). An open pit's outline is lobed (a few
    /// low harmonics of the direction: never a circle or an ellipse), a filled one a polygon of five to seven cut sides.
    fn inside(&self, a: f64, b: f64) -> f64 {
        let r = |j| rnd(self.seed, 0, j);
        if self.open {
            let t = b.atan2(a);
            let lobes = 0.2 * (2. * t + TAU * r(1)).sin()
                + 0.14 * (3. * t + TAU * r(2)).sin()
                + 0.07 * (5. * t + TAU * r(3)).sin();
            1. + lobes - a.hypot(b)
        } else {
            let sides = 5 + (r(1) * 3.) as i64;
            let turn = TAU * r(2);
            (0..sides)
                .map(|k| {
                    let phi = turn + TAU * (k as f64 + 0.35 * (rnd(self.seed, k, 4) - 0.5)) / sides as f64;
                    0.8 + 0.3 * rnd(self.seed, k, 5) - (a * phi.cos() + b * phi.sin())
                })
                .fold(f64::MAX, f64::min)
        }
    }

    /// How far `(u, v)` lies inside the drawn outline, in radii (negative outside), its rim ragged at a few
    /// centimetres (an open pit's more, at a centimetre when `fine`); none outside 1.8 radii.
    pub(crate) fn depth(&self, u: f64, v: f64, fine: bool) -> Option<f64> {
        let long = i64::from(LONG);
        let dv = (v - self.v + LONGF / 2.).rem_euclid(LONGF) - LONGF / 2.;
        let (a, b) = ((u - self.u) / self.hu, dv / self.hv);
        if a.abs() > 1.8 || b.abs() > 1.8 {
            return None;
        }
        let ragged = 0.1 * (noise(self.seed, u * 30., v * 30., 30, long * 30) - 0.5)
            + if self.open && fine { 0.25 * (noise(self.seed + 3, u * 90., v * 90., 90, long * 90) - 0.5) } else { 0. };
        Some(self.inside(a, b) + ragged)
    }

    /// An open pit's drawn depth (the normal map's `pit`) at `d` radii inside its outline, 0..1.
    pub(crate) fn pit(d: f64) -> f64 {
        smooth(0., 0.35, d)
    }

    fn lay(&self, t: &mut Texel, u: f64, v: f64) {
        let long = i64::from(LONG);
        let Some(d) = self.depth(u, v, true) else { return };
        let inside = smooth(-0.04, 0.08, d) as f32;
        if self.open {
            // A shadowed pit of wet fines and gravel, mottled but never paler than the road; a ravelled rim of loose
            // dark stone.
            let bottom = 1. + 0.12 * (noise(self.seed + 5, u * 60., v * 60., 60, long * 60) as f32 - 0.5);
            t.shade *= 1. + (self.shade * bottom - 1.) * inside;
            t.smooth = t.smooth.max(0.5 * inside);
            t.pit = t.pit.max(Self::pit(d) as f32);
            if (-0.15..0.04).contains(&d) {
                let stone = rnd(self.seed + 7, (u * 1100.) as i64, (v * 1100.) as i64);
                t.groove = t.groove.max(0.55 * smooth(-0.15, 0.0, d) as f32 * f32::from(u8::from(stone < 0.6)));
            }
        } else {
            t.shade *= 1. + (self.shade - 1.) * inside;
            t.smooth = t.smooth.max(0.6 * inside);
            if (-0.05..0.0).contains(&d) {
                t.groove = t.groove.max(0.35);
            }
        }
    }
}

/// Alligator cracking: in irregular patches a metre or a few long along the wheel paths and the edges (at most about
/// 40 % of the road, [`ALLIGATOR_SHARE`]), a net of angular cells 0.1-0.3 m across: the borders of a Voronoi net over
/// sites jittered across a whole cell, some borders left out so cells merge. A jittered grid of 13 cm cells over the
/// lanes read as setts from the driver's seat (Theux s 7610).
fn alligator(groove: &mut [f32], base: u64) {
    const CELL: f64 = 24.; // texels, about 0.17 m on a 3.5 m lane
    let (w, h) = (SIDE as usize, (SIDE * LONG) as usize);
    let (nx, ny) = ((w as f64 / CELL).ceil() as i64, (h as f64 / CELL).round() as i64);
    let along = h as f64 / ny as f64;
    // A cell's site; the rows wrap, so the net tiles along the road.
    let site = |i: i64, j: i64| {
        let k = j.rem_euclid(ny);
        ((i as f64 + 0.05 + 0.9 * rnd(71 + base, i, k)) * CELL, (j as f64 + 0.05 + 0.9 * rnd(72 + base, i, k)) * along)
    };
    for y in 0..h {
        let v = (y as f64 + 0.5) / f64::from(SIDE);
        for x in 0..w {
            let u = (x as f64 + 0.5) / f64::from(SIDE);
            let zone = alligator_zone(base, u, v);
            if zone < 0.05 {
                continue;
            }
            let (ci, cj) = ((x as f64 / CELL) as i64, (y as f64 / along) as i64);
            let (mut f1, mut f2) = ((f64::MAX, 0), (f64::MAX, 0));
            for di in -1..=1 {
                for dj in -1..=1 {
                    let (i, j) = (ci + di, cj + dj);
                    if !(0..nx).contains(&i) {
                        continue;
                    }
                    let (sx, sy) = site(i, j);
                    let d = ((x as f64 - sx).hypot(y as f64 - sy), i + nx * j.rem_euclid(ny));
                    if d.0 < f1.0 {
                        f2 = f1;
                        f1 = d;
                    } else if d.0 < f2.0 {
                        f2 = d;
                    }
                }
            }
            // A quarter of the borders are not cracked: the cells merge into irregular polygons.
            if rnd(74 + base, f1.1.min(f2.1), f1.1.max(f2.1)) < 0.25 {
                continue;
            }
            let line = 1. - smooth(0.5, 2.2, f2.0 - f1.0);
            let o = y * w + x;
            groove[o] = groove[o].max((0.65 * zone * line) as f32);
        }
    }
}

/// The most of the road alligator cracking may cover.
pub const ALLIGATOR_SHARE: f64 = 0.4;

/// Where the alligator cracking lies, 0..1: wheel paths and edges, in irregular patches with a ragged border.
pub(crate) fn alligator_zone(base: u64, u: f64, v: f64) -> f64 {
    let long = i64::from(LONG);
    let lane = [0.11, 0.3, 0.7, 0.89].iter().map(|c| (-((u - c) / 0.075).powi(2)).exp()).fold(0f64, f64::max);
    let patch = 0.6 * noise(73 + base, u * 4., v * 1.6, 4, long * 8 / 5)
        + 0.3 * noise(76 + base, u * 11., v * 5., 11, long * 5)
        + 0.1 * noise(78 + base, u * 40., v * 40., 40, long * 40);
    // (a broken lane's net covers about twice the ground)
    let from = if base == 1000 * BROKEN as u64 { 0.4 } else { 0.5 };
    smooth(from, from + 0.06, patch * (0.55 + 0.45 * lane))
}

/// Loose chippings over a broken lane: single stones a centimetre or three, pale and dark, thickest at the edges and
/// over ravelled patches where the binder is gone and the aggregate lies bare (Chevron s 6175-6325).
fn chippings(t: &mut Texel, x: usize, y: usize, u: f64, v: f64) {
    let long = i64::from(LONG);
    let e = u.min(1. - u);
    let ravel =
        smooth(0.55, 0.7, noise(77, u * 2.5, v * 1.5, 3, long * 3 / 2)) * (1. - smooth(0.25, 0.4, (u - 0.5).abs()));
    // Sparse over the lane: at 3 % of the stones everywhere and 25 % over the ravelled patches, more than half of them
    // pale (x1.18), the lane read as a bed of gravel or setts from the driver's seat (Theux s 7610, s 7640).
    let density = 0.01 + 0.2 * (-e / 0.08).exp() + 0.12 * ravel;
    let (cx, cy) = ((x / 2) as i64, (y / 2) as i64);
    if rnd(75, cx, cy) < density {
        t.shade *= if rnd(76, cx, cy) < 0.4 { 1.1 } else { 0.8 };
    }
    // The bare aggregate itself is coarser and a little darker than the sealed road (the binder's film is gone).
    t.shade *= 1. - 0.04 * ravel as f32;
}

/// The edge of a worn road: `e` the plain distance from it as a share of the width, moved in by a crumbled fringe of
/// small bites (at most [`BITE`] of it) on a straight line and by the soil washed over it ([`WASH`]), and the loose
/// gravel and soil (0..1) lying there. With bites of 0.05 over metres the edge read as a scalloped wavy line (user:
/// "rough but straighter").
pub fn edge(side: usize, u: f64, v: f64, e: f64, long: i64, bite: f64) -> (f64, f64) {
    const BITE: f64 = 0.015;
    let s = side as u64 * 11;
    let big = smooth(0.5, 0.82, noise(80 + s, v * 4., side as f64 * 3.1, long * 4, 5));
    let mid = noise(81 + s, v * 24., u * 30., long * 24, 30) - 0.5;
    let fine = noise(82 + s, u * 140., v * 140., 140, long * 140) - 0.5;
    let shifted = e - BITE * bite * big - wash(side, u, v, long) - 0.012 * mid - 0.008 * fine;
    // (a broken lane's grit and soil reach twice as far in)
    let reach = if bite > 2. { 0.12 } else { 0.075 };
    // In stretches of a few widths hardly any lies there (the grass stands at the asphalt): a band all along the edge
    // drew an outline round the road.
    let present = 0.2 + 0.8 * smooth(0.35, 0.6, noise(91 + s, v * 0.5, side as f64 * 7.3, (long / 2).max(1), 5));
    let gravel =
        (1. - smooth(0.0, reach, shifted)) * (0.55 + 0.45 * noise(83 + s, v * 9., u * 9., long * 9, 9)) * present;
    (shifted, gravel.clamp(0., 1.))
}

/// The soil washed over the asphalt's edge, a share of the width: the least, and the most more where it lies thick.
/// Street View, Theux route 1920 and 2025 m: the verge's soil lies over the outer 0.1 to 0.5 m of the tarmac in
/// stretches a few metres long, in tongues, and the asphalt has no outline (user, 8 Dec 2026: "more natural verges,
/// sand covering the edges of the tarmac"). The ground's own soil shows there ([`crate::verge`]): one material across
/// the edge. At (0.012, 0.10) the asphalt still ended in a straight line from the seat (Theux route 2030 m, 9 Dec).
const WASH: (f64, f64) = (0.025, 0.16);

/// How far in the soil lies at a texel: stretches of one to eight widths along the road, tongues of decimetres in them.
fn wash(side: usize, u: f64, v: f64, long: i64) -> f64 {
    let s = side as u64 * 11;
    let slow = 0.6 * noise(88 + s, v * 0.5, side as f64 * 2.3, (long / 2).max(1), 5)
        + 0.4 * noise(89 + s, v * 2., side as f64 * 5.1, long * 2, 5);
    // A finer ragging on the tongues: alone at 14 a period they drew as round lobes bitten out of the edge.
    let tongue =
        0.65 * noise(90 + s, v * 14., u * 18., long * 14, 18) + 0.35 * noise(92 + s, v * 45., u * 60., long * 45, 60);
    (WASH.0 + WASH.1 * smooth(0.35, 0.8, slow)) * (0.3 + 0.7 * tongue)
}

/// The mud at the road's rim and the shoulder's (`road::shoulder_texture`), and how far the grit band darkens toward
/// the rim. With the darker mud (0.06, 0.047, 0.032) and 0.55 the chamfer and the shoulder's rim drew a near-black line
/// 0.3-0.5 m wide along the edge that read as a gap under a raised slab: the road seemed to float (s 5315 close view).
pub const MUD: [f64; 3] = [0.125, 0.10, 0.07];
/// The soil lying on the asphalt's edge, a film of earth and dust: the asphalt's own brightness under it, warmed to this
/// hue. As a colour of its own it outlined the road: (0.14, 0.115, 0.08) with the rim's mud and a tenth more dimming a
/// dark line round a clean road, (0.18, 0.15, 0.105) an orange one, lighter than the asphalt and the grass beside it
/// (Theux route 1927 and 1943 m beside Street View; the user, 7 Dec 2026: "those dirty road verges look bad").
const SOIL_HUE: [f64; 3] = [1.16, 1.0, 0.78];
const EDGE_DIM: f64 = 0.05;

/// The colour of the loose edge at a texel: soil, stones (road-toned, brown or dark) and mud flecks, mixed over `c` by
/// `gravel`. The last few centimetres (`shifted` under 0.03) are the darkest and earthiest, toward the verge's soil, so
/// the road reads as asphalt, a broken dark edge, then ground, with no light band between.
pub fn gravel_colour(c: [f64; 3], gravel: f64, x: u32, y: u32, shifted: f64) -> [f64; 3] {
    let (a, b) = (rnd(84, i64::from(x / 2), i64::from(y / 2)), rnd(85, i64::from(x), i64::from(y)));
    let (kind, fleck) = (rnd(86, i64::from(x / 3), i64::from(y / 3)), rnd(87, i64::from(x / 2), i64::from(y / 2)));
    let rim = 1. - smooth(0.0, 0.03, shifted);
    // The band darkens toward the edge, so the road ends in a darker broken line rather than a tan strip ([`EDGE_DIM`]).
    let dim = 1. - EDGE_DIM * (1. - smooth(0.0, 0.09, shifted));
    let band = 1. - smooth(0.03, 0.08, shifted);
    let luma = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let soil = SOIL_HUE.map(|h| h * luma(c) / luma(SOIL_HUE));
    let mud = MUD;
    let is_stone = a < 0.04 + 0.2 * gravel * gravel;
    let stone = 0.13 + 0.09 * b;
    let fleck_share = 0.08 * band + if rim > 0.3 { 0.05 + 0.1 * rim } else { 0. };
    let target = if fleck < fleck_share {
        mud.map(|m| m * (0.7 + 0.6 * b))
    } else if is_stone {
        match kind {
            k if k < 0.45 => [stone * 1.02, stone, stone * 0.9],
            k if k < 0.8 => [0.15, 0.115, 0.075].map(|s| s * (0.6 + 0.8 * b)),
            _ => [0.07, 0.06, 0.045].map(|s| s * (0.7 + 0.6 * b)),
        }
    } else {
        let k = 0.7 + 0.6 * b;
        let toward_mud = 0.15 * rim;
        std::array::from_fn(|i| (soil[i] * (1. - toward_mud) + mud[i] * toward_mud) * k)
    };
    // Soil right at the rim, stones scattered on the asphalt a little further in.
    let mix = (gravel * if is_stone { 0.9 } else { 1.0 } * (1. - 0.3 * smooth(0.04, 0.08, shifted)))
        .max(0.9 * rim)
        .clamp(0., 1.);
    std::array::from_fn(|i| c[i] * (1. - mix) + target[i] * dim * mix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wear_has_cracks_patches_and_stays_mostly_plain() {
        for variant in 0..NEW {
            let w = Wear::generate(variant);
            let n = w.texels.len() as f64;
            let cracked = w.texels.iter().filter(|t| t.groove > 0.3).count() as f64 / n;
            let patched = w.texels.iter().filter(|t| t.shade != 1.).count() as f64 / n;
            assert!((0.002..0.08).contains(&cracked), "cracks {variant} {cracked}");
            // A broken road's ravelled patches and loose chippings tone much of it.
            let most = if variant == 3 { 0.6 } else { 0.25 };
            assert!((0.003..most).contains(&patched), "patches {variant} {patched}");
        }
        // The new road keeps only the edge's own crack.
        let w = Wear::generate(NEW);
        let cracked = w.texels.iter().filter(|t| t.groove > 0.3).count() as f64 / w.texels.len() as f64;
        assert!(cracked < 0.004 && w.texels.iter().all(|t| t.shade == 1.), "new {cracked}");
        // An unpaved lane has nothing of asphalt.
        assert!(Wear::generate(UNPAVED).texels.iter().all(|t| t.groove == 0. && t.shade == 1. && t.smooth == 0.));
    }

    #[test]
    fn the_draw_gives_fresh_worn_and_patched_never_rough() {
        let draws: Vec<usize> = (0..400).map(|i| variant_at(f64::from(i) * 250.)).collect();
        for v in 0..3 {
            assert!(draws.contains(&v), "variant {v}");
        }
        assert!(!draws.contains(&3) && !draws.contains(&NEW) && !draws.contains(&UNPAVED));
    }

    #[test]
    fn only_a_rough_road_has_potholes_and_a_worn_one_hardly_a_crack() {
        let pits = |v: usize| Wear::generate(v).texels.iter().filter(|t| t.pit > 0.5).count();
        assert!(pits(3) > 0, "rough");
        assert!(pits(BROKEN) > pits(3), "broken");
        assert!((0..VARIANTS).filter(|v| *v != 3 && *v != BROKEN).all(|v| pits(v) == 0));
        let cracked = |v: usize| Wear::generate(v).texels.iter().filter(|t| t.groove > 0.3).count();
        let (worn, patched, rough) = (cracked(1), cracked(2), cracked(3));
        assert!(worn * 3 < patched && worn * 3 < rough, "{worn} {patched} {rough}");
        // Some of a patched road's fills are paler than the road, some darker.
        let w = Wear::generate(2);
        assert!(w.texels.iter().any(|t| t.shade > 1.08) && w.texels.iter().any(|t| t.shade < 0.85));
    }

    #[test]
    fn a_rough_road_is_broken_in_patches_with_dark_irregular_holes() {
        // Every hole and fill is darker than the road, every repair at most 15 % paler.
        assert!(holes(3).iter().all(|h| h.shade < 0.9) && patches(3).iter().all(|p| p.shade <= 1.15));
        let w = Wear::generate(3);
        assert!(w.texels.iter().filter(|t| t.pit > 0.2).all(|t| t.shade < 1.), "a pit paler than the road");
        // No outline is a circle or an ellipse: the radius changes with the direction by a fifth and more.
        for h in holes(3) {
            let radius = |t: f64| {
                let (c, s) = (t.cos(), t.sin());
                (1..400).map(|k| f64::from(k) * 0.005).find(|r| h.inside(r * c, r * s) <= 0.).unwrap_or(2.)
            };
            let rs: Vec<f64> = (0..36).map(|k| f64::from(k) * TAU / 36.).map(radius).collect();
            let (lo, hi) = rs.iter().fold((f64::MAX, 0f64), |(a, b), r| (a.min(*r), b.max(*r)));
            assert!(hi / lo > 1.2, "hole {} {lo} {hi}", h.seed);
        }
        // The alligator cracking in patches over at most 40 % of the road.
        let (wi, hi) = (SIDE as usize, (SIDE * LONG) as usize);
        let at = |x: usize, y: usize| {
            alligator_zone(3000, (x as f64 + 0.5) / f64::from(SIDE), (y as f64 + 0.5) / f64::from(SIDE))
        };
        let share = (0..hi)
            .step_by(4)
            .flat_map(|y| (0..wi).step_by(4).map(move |x| (x, y)))
            .filter(|&(x, y)| at(x, y) > 0.5)
            .count() as f64
            / ((wi / 4) * (hi / 4)) as f64;
        assert!((0.08..ALLIGATOR_SHARE).contains(&share), "alligator {share}");
    }

    #[test]
    fn the_edge_loses_ground_and_collects_gravel() {
        // (somewhere along the road: stretches of it are nearly clean)
        let most = (0..80)
            .map(|k| edge(0, 0.01, f64::from(k) * 0.1, 0.01, 8, 1.))
            .fold((1f64, 0f64), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let (e, gravel) = most;
        assert!(e < 0.01 && gravel > 0.3, "{e} {gravel}");
        assert!(edge(0, 0.3, 0.3, 0.3, 8, 1.).1 == 0.);
    }

    #[test]
    fn the_edge_grit_darkens_toward_the_rim_but_not_to_black() {
        let asphalt = [0.3, 0.3, 0.3];
        let mean = |shifted: f64| {
            let sum: f64 = (0..40u32)
                .flat_map(|x| (0..40u32).map(move |y| (x, y)))
                .map(|(x, y)| gravel_colour(asphalt, 0.8, x, y, shifted)[1])
                .sum();
            sum / 1600.
        };
        let (rim, mid, inner) = (mean(0.005), mean(0.05), mean(0.07));
        // A darker broken line, not a black one: a near-black rim read as a gap under a raised slab.
        assert!(rim < 0.9 * mid && rim > 0.06 && mid < inner && inner < asphalt[1], "{rim} {mid} {inner}");
    }
}
