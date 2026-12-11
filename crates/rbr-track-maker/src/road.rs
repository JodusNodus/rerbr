//! The road's surface texture: a CC0 asphalt photo (`--road-texture DIR`) tinted to the road's colour in the orthophoto,
//! its two edges ragged and fading into the verge.
use std::f64::consts::TAU;
use std::path::Path;

/// What the orthophoto's road colour is scaled by: the photos are summer and sunlit, the stage runs on a damp November
/// day, when asphalt is a good third darker.
pub const DAMP: f32 = 0.65;

/// How much brighter the worn road's diffuse is stored than it is lit (the material's `ReRbrLight` divides it out by
/// [`STORE_GAMMA`]): DXT's 5:6:5 endpoints are a coarse grid against a dark grey, so the hue error shrinks with it.
pub const STORE: f32 = 2.0;
/// The light is linear, the stored colour sRGB-like.
pub const STORE_GAMMA: f32 = 2.2;

/// The median of `values`, per channel, `None` for none.
pub fn median(values: &[[f32; 3]]) -> Option<[f32; 3]> {
    if values.is_empty() {
        return None;
    }
    Some([0, 1, 2].map(|k| {
        let mut v: Vec<f32> = values.iter().map(|c| c[k]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }))
}

/// The texture's source file in `dir`: the first `.jpg` or `.png` with `diff` in its name.
pub(crate) fn find_diffuse(dir: &Path) -> Result<std::path::PathBuf, String> {
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.contains("diff") && (name.ends_with(".jpg") || name.ends_with(".png"))
        })
        .collect();
    found.sort();
    found.into_iter().next().ok_or_else(|| format!("{}: no *diff*.jpg or .png", dir.display()))
}

pub(crate) use crate::maths::smoothstep as smooth;

/// The share of [`wander`] a worn road's edge keeps (`roadwear::edge` roughens it): the whole read as a wavy edge.
const WORN_WANDER: f64 = 0.35;

/// How far in `u`, per side, the road's edge wanders along the road: sines of whole turns over the texture's height, so
/// it tiles.
fn wander(side: usize, v: f64) -> f64 {
    const TERMS: [(f64, f64); 5] = [(1., 0.012), (2., 0.010), (3., 0.008), (5., 0.006), (9., 0.004)];
    TERMS.iter().enumerate().map(|(i, (k, a))| a * (TAU * k * v + (i + 2 * side * 3 + 1) as f64 * 1.7).sin()).sum()
}

/// The edge of a road that has a raised edge (`pavement`): the distance from it moves in and out by bites a few
/// decimetres long up to [`BITE`] of the width, speckled finer, and `chips` (0-1) is how much loose pale chippings show
/// there. `u` and `v` are the texture's (periods along), `e` the plain distance from the edge, `long` the periods the
/// texture runs over (the noise tiles over it).
fn broken_edge(side: usize, u: f64, v: f64, e: f64, long: i64) -> (f64, f64) {
    const BITE: f64 = 0.03;
    let s = side as u64 * 7;
    let bite = BITE * smooth(0.55, 0.9, noise(21 + s, v * 7., side as f64 * 3.7, long * 7, 5));
    let speckle = noise(23 + s, u * 70., v * 70., 70, long * 70) - 0.5;
    let shifted = e - bite + 0.012 * speckle;
    let chips = (1. - smooth(0.0, 0.07, shifted)) * smooth(0.45, 0.75, noise(24 + s, u * 90., v * 90., 90, long * 90));
    (shifted, chips)
}

/// Texels darker than [`CRACK_FLOOR`] of the mean brightness keep a quarter of the difference: the photo's long
/// crack runs along v, so tiled along the road it would be one endless line in a wheel track.
const CRACK_FLOOR: f64 = 0.75;

fn soften_cracks(rgba: &mut [u8]) {
    let luma = |t: &[u8]| (0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2])) / 255.;
    let mean = rgba.chunks_exact(4).map(luma).sum::<f64>() / (rgba.len() / 4).max(1) as f64;
    let floor = CRACK_FLOOR * mean;
    for t in rgba.chunks_exact_mut(4) {
        let l = luma(t);
        if l < floor {
            let gain = (floor - (floor - l) * 0.25) / l.max(1e-3);
            for c in &mut t[..3] {
                *c = (f64::from(*c) * gain).round().min(255.) as u8;
            }
        }
    }
}

/// The road's texture from the photo in `dir`, its mean colour moved to `target` (sRGB 0..1), the texture's width the
/// road's: each edge (the outer 15 %) darkens and breaks up into the verge, as alpha. A DXT5 `.dds`.
pub fn texture(dir: &Path, target: [f32; 3], edged: bool) -> Result<Vec<u8>, String> {
    let file = find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) = rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    soften_cracks(&mut rgba);
    let texels = (w * h) as f64;
    let mean = [0, 1, 2].map(|k| rgba.chunks_exact(4).map(|t| f64::from(t[k])).sum::<f64>() / texels / 255.);
    let gain = [0, 1, 2].map(|k| (f64::from(target[k]) / mean[k].max(1e-3)).clamp(0.25, 3.));
    for (i, t) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w) as f64, (i as u32 / w) as f64);
        let (u, v) = ((x + 0.5) / f64::from(w), (y + 0.5) / f64::from(h));
        let side = usize::from(u > 0.5);
        let e = u.min(1. - u) + wander(side, v);
        let (e, chips) = if edged { broken_edge(side, u, v, e, 1) } else { (e, 0.) };
        let worn = 1. - smooth(0.02, 0.15, e);
        let alpha = smooth(0.0, if edged { 0.02 } else { 0.05 }, e);
        for k in 0..3 {
            // Darker towards the verge, and a little warmer: dirt and moss over the tar.
            let c = f64::from(t[k]) / 255. * gain[k];
            let c = c * (1. - 0.45 * worn) + [0.10, 0.09, 0.05][k] * 0.5 * worn;
            let c = c * (1. + 0.4 * chips);
            t[k] = (c.clamp(0., 1.) * 255.).round() as u8;
        }
        t[3] = (alpha * 255.).round() as u8;
    }
    Ok(rbr_image::encode(true, w, h, rgba))
}

/// Periods of the road's width one long texture runs over, along the road: the photo's shifts and the overlays below
/// repeat only after this many (about 40 m of a 5 m road).
pub const LONG: u32 = 8;
/// Texels across the long texture, and per period along it.
pub const SIDE: u32 = 512;

/// splitmix64, the overlays' only source of randomness: a texture is a function of its inputs.
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A hash in 0..1 of a seed and a lattice point.
pub(crate) fn rnd(seed: u64, a: i64, b: i64) -> f64 {
    (hash(seed ^ hash(a as u64) ^ hash((b as u64).wrapping_mul(0x1234_5679))) >> 11) as f64 / (1u64 << 53) as f64
}

/// Value noise in 0..1, periodic over `pu` cells in x and `pv` in y.
pub(crate) fn noise(seed: u64, x: f64, y: f64, pu: i64, pv: i64) -> f64 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(0., 1., x - x0), smooth(0., 1., y - y0));
    let at = |i: i64, j: i64| rnd(seed, i.rem_euclid(pu), j.rem_euclid(pv));
    let (i, j) = (x0 as i64, y0 as i64);
    let top = at(i, j) * (1. - fx) + at(i + 1, j) * fx;
    let bottom = at(i, j + 1) * (1. - fx) + at(i + 1, j + 1) * fx;
    top * (1. - fy) + bottom * fy
}

/// The photo at `SIDE` squared (box filter of the 1k source, as is when smaller).
fn base(rgba: &[u8], w: u32, h: u32) -> Vec<[f64; 3]> {
    let (fx, fy) = ((w / SIDE).max(1), (h / SIDE).max(1));
    let mut out = Vec::with_capacity((SIDE * SIDE) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut c = [0.; 3];
            for (dx, dy) in (0..fx).flat_map(|dx| (0..fy).map(move |dy| (dx, dy))) {
                let (sx, sy) = (((x * fx + dx) % w) as usize, ((y * fy + dy) % h) as usize);
                (0..3).for_each(|k| c[k] += f64::from(rgba[(sy * w as usize + sx) * 4 + k]) / 255.);
            }
            out.push(c.map(|v| v / f64::from(fx * fy)));
        }
    }
    out
}

/// The photo as chip-seal: its blotches a few centimetres across and larger lose most of their contrast (the road's
/// larger tonal variation comes from the mottling and wheel paths instead), and its colour speckle goes grey.
fn fine_chip(photo: &mut [[f64; 3]]) {
    const R: i64 = 10;
    let n = SIDE as i64;
    let at = |x: i64, y: i64| (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize;
    let mut tmp = vec![[0.; 3]; photo.len()];
    for y in 0..n {
        for x in 0..n {
            let mut c = [0.; 3];
            (-R..=R).for_each(|d| (0..3).for_each(|k| c[k] += photo[at(x + d, y)][k]));
            tmp[at(x, y)] = c.map(|v| v / (2 * R + 1) as f64);
        }
    }
    let src = photo.to_vec();
    let gm: [f64; 3] = [0, 1, 2].map(|k| src.iter().map(|c| c[k]).sum::<f64>() / src.len() as f64);
    for y in 0..n {
        for x in 0..n {
            let mut low = [0.; 3];
            (-R..=R).for_each(|d| (0..3).for_each(|k| low[k] += tmp[at(x, y + d)][k]));
            let low = low.map(|v| v / (2 * R + 1) as f64);
            let hi: [f64; 3] = std::array::from_fn(|k| src[at(x, y)][k] - low[k]);
            // The photo's dark pores and pale chips are the tails: squeezed, they read as a few millimetres of
            // aggregate instead of flecks.
            let grey = (hi[0] + hi[1] + hi[2]) / 3.;
            let reach = if grey < 0. { 0.045 } else { 0.07 };
            let squeezed = reach * (grey / reach).tanh();
            photo[at(x, y)] = {
                let lg = (low[0] + low[1] + low[2]) / 3. - (gm[0] + gm[1] + gm[2]) / 3.;
                std::array::from_fn(|k| gm[k] + lg * 0.25 + squeezed * 0.6 + (hi[k] - grey) * 0.05)
            };
        }
    }
}

/// A leaf-litter colour (dull, damp): the brown, ochre and rust of beech and oak on a wet road.
fn leaf(r: f64) -> [f64; 3] {
    const PALETTE: [[f64; 3]; 5] =
        [[0.15, 0.11, 0.07], [0.20, 0.15, 0.08], [0.25, 0.19, 0.09], [0.12, 0.09, 0.06], [0.27, 0.17, 0.08]];
    PALETTE[((r * 5.) as usize).min(4)]
}

/// How the long asphalt texture renders beyond its photo: wheel tracks, leaves and fine grain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// The wheel tracks' darkness (1: as before, 0: none).
    pub tracks: f64,
    /// The leaves' density (1: as before, 0: none).
    pub leaves: f64,
    /// Fine short-wave grain in the diffuse (0: none).
    pub grain: f64,
    /// How much of the photo's own texture (its light and dark stones) is kept (1: all, as before).
    pub contrast: f64,
    /// Repairs, cracks, damp blotches and the worn gravel edge ([`crate::roadwear`]; 0: none).
    pub wear: f64,
    /// Which repairs and cracks the wear holds ([`crate::roadwear::VARIANTS`] of them).
    pub variant: usize,
    /// How much brighter than lit the diffuse is stored ([`STORE`]; 1: as lit): the constant colours (leaves, soil,
    /// gravel) follow it.
    pub store: f64,
    /// The grass crown down the middle, the share of the width it takes at its widest ([`crown`]; 0: none).
    pub crown: f64,
    /// Whether the wear's repairs, potholes and cracks are drawn (false: the worn asphalt alone, for a junction's paved
    /// ground, which folds the texture's middle there and back: each one became rows of mirrored ovals there).
    pub repairs: bool,
}

impl Default for Tune {
    fn default() -> Self {
        Tune {
            tracks: 1.,
            leaves: 1.,
            grain: 0.,
            contrast: 1.,
            wear: 0.,
            variant: 0,
            store: 1.,
            crown: 0.,
            repairs: true,
        }
    }
}

/// The road's long texture: the photo in `dir` in [`LONG`] periods, each blended from two shifted copies of it (no
/// seam, no repeat within the texture), `target` the mean colour, then along the road darker wheel tracks that wander,
/// tar patches and joints, mottling, and at the edges `litter` (0..1) of leaves and dirt; the edges ragged and
/// transparent as in [`texture`]. Its height is [`LONG`] times its width and the road's width runs once across.
/// The wheel tracks, leaves and grain are those of `tune`. A DXT5 `.dds`.
pub fn texture_long_tuned(
    dir: &Path,
    target: [f32; 3],
    litter: f32,
    edged: bool,
    tune: &Tune,
) -> Result<Vec<u8>, String> {
    // The slowest step of a piece (a cluster-fit encode of 512 x 4096 with mips): kept on disk by its inputs.
    let diffuse = crate::memo::file_key(&find_diffuse(dir)?);
    let inputs = format!("{diffuse} {:?} {litter:?} {edged} {tune:?}", target.map(f32::to_bits));
    crate::memo::bytes(
        "road-long",
        &[inputs.as_bytes()],
        &[include_str!("road.rs"), include_str!("roadwear.rs"), include_str!("../../rbr-btb-writer/src/textures.rs")],
        || texture_long_tuned_made(dir, target, litter, edged, tune),
    )
}

fn texture_long_tuned_made(
    dir: &Path,
    target: [f32; 3],
    litter: f32,
    edged: bool,
    tune: &Tune,
) -> Result<Vec<u8>, String> {
    let out = texture_long_pixels(dir, target, litter, edged, tune)?;
    // Range-fit DXT tints this dark near-grey texture magenta and green in blocks once the light gain lifts it (BC7
    // would not, but the renderer reads its alpha as opaque and the road's ragged edge needs the alpha): cluster fit.
    Ok(if tune.wear > 0. {
        rbr_image::encode_fine(true, SIDE, SIDE * LONG, out)
    } else {
        rbr_image::encode(true, SIDE, SIDE * LONG, out)
    })
}

/// The pixels (`SIDE` wide, `SIDE * LONG` high, RGBA) of [`texture_long_tuned`] before the DXT encode.
pub fn texture_long_pixels(
    dir: &Path,
    target: [f32; 3],
    litter: f32,
    edged: bool,
    tune: &Tune,
) -> Result<Vec<u8>, String> {
    let file = find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) = rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    // An unpaved lane ([`crate::roadwear::UNPAVED`], `dir` a gravel photo): the photo's own stones at full contrast,
    // the wheel paths pressed pale and fine, loose stone and leaves down the middle and along the ragged edges.
    let loose = tune.wear > 0. && tune.variant == crate::roadwear::UNPAVED;
    if !loose {
        soften_cracks(&mut rgba);
    }
    let mut photo = base(&rgba, w, h);
    if tune.wear > 0. && !loose {
        fine_chip(&mut photo);
    }
    let contrast = if loose { 1. } else { tune.contrast };
    let mean: [f64; 3] = [0, 1, 2].map(|k| photo.iter().map(|c| c[k]).sum::<f64>() / photo.len() as f64);
    let gain: [f64; 3] = [0, 1, 2].map(|k| (f64::from(target[k]) / mean[k].max(1e-3)).clamp(0.25, 3.));
    let long = i64::from(LONG);
    let shifts: Vec<(u32, u32)> = (0..LONG)
        .map(|k| {
            ((rnd(1, i64::from(k), 0) * f64::from(SIDE)) as u32, (rnd(2, i64::from(k), 0) * f64::from(SIDE)) as u32)
        })
        .collect();
    let sample =
        |k: usize, x: u32, y: u32| photo[(((y + shifts[k].1) % SIDE) * SIDE + (x + shifts[k].0) % SIDE) as usize];
    // Tar patches: centre (u, v in periods), half sizes, a seed for the ragged outline; joints: v, slant, length.
    let patches: Vec<[f64; 5]> = (0..6)
        .map(|i| {
            let r = |j| rnd(3, i, j);
            [0.15 + 0.7 * r(0), r(1) * long as f64, 0.06 + 0.12 * r(2), 0.08 + 0.3 * r(3), r(4) * 100.]
        })
        .collect();
    let joints: Vec<[f64; 3]> =
        (0..7).map(|i| [rnd(4, i, 0) * long as f64, (rnd(4, i, 1) - 0.5) * 0.05, 0.3 + 0.6 * rnd(4, i, 2)]).collect();
    let litter = f64::from(litter.clamp(0., 1.));
    let wear = (tune.wear > 0.).then(|| crate::roadwear::Wear::generate(tune.variant));
    let mut out = vec![0u8; (SIDE * SIDE * LONG * 4) as usize];
    // The road's mean luminance: the grass crown's is a share of it.
    let luma = [0.2126, 0.7152, 0.0722].iter().enumerate().map(|(i, w)| w * mean[i] * gain[i]).sum::<f64>();
    for y in 0..SIDE * LONG {
        let (k, row) = ((y / SIDE) as usize, y % SIDE);
        let wb = smooth(0., 1., f64::from(row) / f64::from(SIDE));
        let norm = 1. / (wb * wb + (1. - wb) * (1. - wb)).sqrt();
        let v = (f64::from(y) + 0.5) / f64::from(SIDE); // periods along the road
        let t = v / f64::from(LONG);
        for x in 0..SIDE {
            let u = (f64::from(x) + 0.5) / f64::from(SIDE);
            let (a, b) = (sample(k, x, row), sample((k + 1) % LONG as usize, x, row));
            let mut c: [f64; 3] = std::array::from_fn(|i| {
                mean[i] + ((1. - wb) * (a[i] - mean[i]) + wb * (b[i] - mean[i])) * norm * contrast
            });
            // An unpaved lane's middle strip, in runs along it.
            let middle = if loose {
                (-((u - 0.5) / 0.1).powi(2)).exp() * (0.4 + 0.6 * noise(98, u * 2., v * 1.5, 2, long * 3 / 2))
            } else {
                0.
            };
            // Mottling, in light and dark runs along the road.
            let mottle =
                noise(5, u * 3., v * 1.5, 3, long * 3 / 2) * 0.6 + noise(6, u * 9., v * 5., 9, long * 5) * 0.4 - 0.5;
            // Worn road at driving distance: broad soft drifts, 2-3 m across and 4-8 m along, instead of small blotches.
            let drift_wide = noise(96, u * 2.5, v * 0.75, 3, long * 3 / 4) * 0.6
                + noise(97, u * 4., v * 1.5, 4, long * 3 / 2) * 0.4
                - 0.5;
            let mut shade = 1. + if wear.is_some() { 0.05 * mottle + 0.14 * drift_wide } else { 0.14 * mottle };
            let mut track = 0f64;
            let mut smoothing = 0.;
            // Wheel tracks, wandering a little; the middle strip between them a little lighter.
            for (side, centre) in [0.30, 0.70].into_iter().enumerate() {
                let phase = side as f64 * 1.9;
                let c0 = centre
                    + 0.022 * (TAU * 3. * t + phase).sin()
                    + 0.014 * (TAU * 8. * t + 2. * phase + 1.).sin()
                    + 0.02 * (noise(7 + side as u64, v * 2., 0., long * 2, 1) - 0.5);
                let d = (u - c0) / 0.085;
                let w = (-d * d).exp();
                track = track.max(w);
                // An unpaved lane's wheel tracks are pressed pale and fine; beside a grass crown they are the ruts,
                // a little darker than the bed (Theux s 868, s 1133).
                shade *= 1.
                    - if loose && tune.crown > 0. {
                        0.06
                    } else if loose {
                        -0.1
                    } else if wear.is_some() {
                        0.11 * crate::roadwear::TRACKS[tune.variant]
                    } else {
                        0.24
                    } * tune.tracks
                        * w
                        * if wear.is_some() {
                            0.7 + 0.6 * noise(9, u * 2., v * 0.75, 2, long * 3 / 4)
                        } else {
                            0.75 + 0.5 * noise(9, u * 6., v * 6., 6, long * 6)
                        };
            }
            if wear.is_none() {
                shade *= 1. + 0.05 * (-((u - 0.5) / 0.1).powi(2)).exp();
            } else {
                // The wheel paths are a touch darker and smoother (tyres wear the aggregate's tips down) than the
                // middle and the edges, where dirt and fines darken the verge side; the tone drifts slowly along
                // the road (its own phase per wear variant).
                smoothing = if loose { 0.6 } else { 0.4 } * track * tune.tracks;
                shade *= 1. - 0.07 * smooth(0.2, 0., u.min(1. - u)) - 0.18 * middle;
                let drift = noise(95 + tune.variant as u64, u * 1.5, v * 0.5, 2, long / 2) - 0.5;
                shade *= (1. + 0.09 * drift) * crate::roadwear::TONE[tune.variant];
            }
            // Tar patches and joints: smoother, darker, with a crisp ragged outline.
            for p in patches.iter().filter(|_| wear.is_none()) {
                let du = (u - p[0]) / p[2];
                let dv = (v - p[1] + long as f64 / 2.).rem_euclid(long as f64) - long as f64 / 2.;
                let r = du * du + (dv / p[3]).powi(2);
                let r = r * (1. + 0.5 * (noise(p[4] as u64, u * 14., v * 14., 14, long * 14) - 0.5));
                if r < 1. {
                    shade *= if r > 0.82 { 0.88 } else { 0.94 };
                    smoothing = 0.55;
                }
            }
            for j in &joints {
                let dv =
                    (v - j[0] - j[1] * (u - 0.5) * 10. + long as f64 / 2.).rem_euclid(long as f64) - long as f64 / 2.;
                if (u - 0.5).abs() < j[2] * 0.5 && dv.abs() < 0.006 {
                    shade *= 0.9;
                }
            }
            let mut groove = 0.;
            if let Some(w) = wear.as_ref().filter(|_| tune.repairs) {
                let t = w.at(x, y);
                shade *= 1. + (f64::from(t.shade) - 1.) * tune.wear;
                smoothing = f64::max(smoothing, f64::from(t.smooth) * tune.wear);
                groove = f64::from(t.groove) * tune.wear;
            }
            for i in 0..3 {
                c[i] = (mean[i] + (c[i] - mean[i]) * (1. - smoothing)) * shade * gain[i];
            }
            // Fine short-wave grain: the aggregate's speckle over a few texels (nothing at `grain` 0).
            if tune.grain > 0. {
                let fine = if wear.is_some() { 1.5 } else { 1. };
                let g1 = noise(31, u * 128. * fine, v * 128. * fine, (128. * fine) as i64, long * (128. * fine) as i64)
                    - 0.5;
                let g2 = noise(32, u * 340., v * 340., 340, long * 340) - 0.5;
                let agg = rnd(33, x as i64, y as i64);
                let fresh = wear.as_ref().filter(|_| tune.repairs).map_or(0., |w| f64::from(w.at(x, y).smooth)) * 0.6;
                let g = if wear.is_some() && !loose {
                    // Chip seal seen from a car: a fine, even speckle (one texel, about a centimetre) over a
                    // soft one, a few pale and dark aggregate tips, less where the tyres have polished it.
                    let white = rnd(34, x as i64, y as i64) - 0.5;
                    let tips = if agg > 0.992 {
                        0.05
                    } else if agg < 0.008 {
                        -0.05
                    } else {
                        0.
                    };
                    let grain = tune.grain * crate::roadwear::GRAIN[tune.variant];
                    1. + grain * (1. - fresh) * (1. - 0.5 * smoothing) * (0.22 * g1 + 0.3 * white + tips)
                } else {
                    let stones = if agg > 0.986 {
                        0.11
                    } else if agg < 0.014 {
                        -0.09
                    } else {
                        0.
                    };
                    1. + tune.grain * (1. - fresh) * (0.45 * g1 + 0.3 * g2 + stones)
                };
                for v in c.iter_mut() {
                    *v *= g;
                }
            }
            // One hue over the asphalt (the road's own colour, only the light varies): DXT stores a block's texels on a
            // line between two endpoints, so any left-over colour speckle would come back as tinted blocks.
            if wear.is_some() {
                let l = |c: &[f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let tint: [f64; 3] = std::array::from_fn(|i| mean[i] * gain[i]);
                let k = l(&c) / l(&tint).max(1e-6);
                c = tint.map(|t| t * k);
            }
            if tune.crown > 0. {
                c = crown_colour(c, crown(tune.crown, u, v, x, y), luma, x, y, u, v);
            }
            // The edges: darker, warmer, ragged and transparent.
            let side = usize::from(u > 0.5);
            // A worn road's edge keeps [`WORN_WANDER`] of the wander: its crumbled fringe is the roughness.
            let e = u.min(1. - u) + wander(side, v) * if wear.is_some() && !loose { WORN_WANDER } else { 1. };
            let (e, chips) = if edged { broken_edge(side, u, v, e, long) } else { (e, 0.) };
            // Beside a chamfer (`edged`) the alpha edge stays the broken one, but the grit still lies on it.
            let (e, gravel) = match (wear.is_some(), edged) {
                (true, false) => crate::roadwear::edge(side, u, v, e, long, crate::roadwear::BITES[tune.variant]),
                (true, true) => (e, crate::roadwear::edge(side, u, v, e, long, crate::roadwear::BITES[tune.variant]).1),
                _ => (e, 0.),
            };
            // The chips are pale stones: on a worn road the edge is dark grit, not a bright rim.
            let chips = if wear.is_some() { 0. } else { chips };
            let worn = 1. - smooth(0.02, 0.15, e);
            let alpha = if wear.is_some() && !edged {
                // Crumbling into the verge: the cut-off differs from texel to texel, so the last 0.2-0.4 m is grit
                // over the ground, not a line.
                smooth(-0.03, 0.075, e + 0.02 * (rnd(41, x as i64, y as i64) - 0.5))
            } else {
                smooth(0.0, if edged { 0.02 } else { 0.05 }, e)
            };
            let darker = if wear.is_some() { 0.15 } else { 0.45 };
            for i in 0..3 {
                c[i] = c[i] * (1. - darker * worn) + [0.10, 0.09, 0.05][i] * 0.5 * worn * tune.store;
                c[i] *= 1. + 0.4 * chips;
                // Cracks and seams: dark lines.
                c[i] *= 1. - 0.42 * groove;
            }
            if gravel > 0. {
                c = crate::roadwear::gravel_colour(
                    c.map(|v| v / tune.store),
                    gravel * tune.wear.clamp(0.5, 1.),
                    x,
                    y,
                    e,
                )
                .map(|v| v * tune.store);
            }
            // Leaves, in 16-texel cells, thick at the edges and scattered over the road.
            if litter > 0. && tune.leaves > 0. {
                let (cx, cy) = (i64::from(x / 16), i64::from(y / 16));
                let lx = f64::from(x % 16) - 7.5 + 6. * (rnd(10, cx, cy) - 0.5);
                let ly = f64::from(y % 16) - 7.5 + 6. * (rnd(11, cx, cy) - 0.5);
                let near = 0.12 * (-e / 0.3).exp() * noise(12, u * 4., v * 3., 4, long * 3);
                let density = litter * tune.leaves * (1.2 * (-e / 0.10).exp() + 0.015 + near + 0.3 * middle);
                let size = 3.5 + 4. * rnd(13, cx, cy);
                let tilt = rnd(14, cx, cy) * TAU;
                let (ax, ay) = (lx * tilt.cos() + ly * tilt.sin(), -lx * tilt.sin() + ly * tilt.cos());
                if rnd(15, cx, cy) < density && (ax / size).powi(2) + (ay / (size * 0.55)).powi(2) < 1. {
                    let l = leaf(rnd(16, cx, cy));
                    let shade = 0.8 + 0.4 * rnd(17, cx + 7, cy);
                    for i in 0..3 {
                        c[i] = c[i] * 0.2 + l[i] * shade * 0.8 * tune.store;
                    }
                }
            }
            let o = ((y * SIDE + x) * 4) as usize;
            (0..3).for_each(|i| out[o + i] = (c[i].clamp(0., 1.) * 255.).round() as u8);
            out[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    Ok(out)
}

/// How much of a lane's grass crown covers a texel, 0..1: a ragged band about the middle, as wide as `share` of the
/// width at its widest and half that at its narrowest, wandering a little off the middle and breaking off for a few metres
/// now and then (the onboard's farm and forest tracks: two wheel tracks of stone and earth, grass and moss between,
/// Theux s 868, s 1133).
pub(crate) fn crown(share: f64, u: f64, v: f64, x: u32, y: u32) -> f64 {
    let long = i64::from(LONG);
    let half = 0.5 * share * (0.5 + 0.5 * noise(140, v * 1.5, 0., long * 3 / 2, 1));
    let centre = 0.5 + 0.05 * (noise(141, v * 1.25, 0.5, long * 5 / 4, 1) - 0.5);
    // A ragged edge: tufts over centimetres, clumps over a decimetre or so.
    let ragged = half * 0.5 * (noise(142, u * 40., v * 40., 40, long * 40) - 0.5)
        + 0.008 * (rnd(143, i64::from(x / 2), i64::from(y / 2)) - 0.5);
    let on = smooth(0.24, 0.32, noise(144, v * 1.25, 0., long * 5 / 4, 1));
    smooth(-0.01, 0.01, half - (u - centre).abs() + ragged) * on
}

/// A texel's colour `c` with the grass crown's `cover` of low grass and moss over it: the verge's November hue
/// ([`crate::verge::MUD`]: olive straw, not lawn green) at 0.7 of the road's luminance `luma`, darker moss in
/// patches, paler dry blades in streaks along the lane, the bed showing through by 25-70 %.
fn crown_colour(c: [f64; 3], cover: f64, luma: f64, x: u32, y: u32, u: f64, v: f64) -> [f64; 3] {
    if cover <= 0. {
        return c;
    }
    let long = i64::from(LONG);
    let hue = crate::verge::MUD.map(f64::from);
    let hue_luma = 0.2126 * hue[0] + 0.7152 * hue[1] + 0.0722 * hue[2];
    let moss = smooth(0.45, 0.65, noise(145, u * 30., v * 12., 30, long * 12));
    let blades = noise(146, u * 160., v * 25., 160, long * 25);
    let speck = rnd(147, i64::from(x), i64::from(y)) - 0.5;
    let level = 0.7 * (1. - 0.22 * moss) * (1. + 0.25 * smooth(0.6, 0.8, blades)) * (1. + 0.2 * speck);
    // A thin, patchy sward: the bed shows through it everywhere (the onboard's crowns are dull olive over earth; drawn
    // whole the band read as a green carpet, Theux s 600-950).
    let tufts = smooth(0.3, 0.7, noise(148, u * 25., v * 8., 25, long * 8));
    let k = cover * (0.3 + 0.45 * tufts);
    std::array::from_fn(|i| c[i] * (1. - k) + hue[i] / hue_luma * luma * level * k)
}

/// The road's shoulder texture ([`crate::shoulder`]): `W` texels from the asphalt's rim (u 0) outwards over the strip's
/// width, `H` along [`crate::shoulder::PERIOD`] metres. From the dark soil of the road's edge (`roadwear::gravel_colour`'s
/// mud) into soil with stones, a few dry blades and, with `litter`, leaves; alpha 1 at the rim, fading out ragged and
/// dithered. Colours times `store`. A DXT5 `.dds`.
pub fn shoulder_texture(litter: f32, store: f64) -> Vec<u8> {
    const W: u32 = 128;
    const H: u32 = 1024;
    let (mud, soil) = (crate::roadwear::MUD, [0.10, 0.088, 0.062]);
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let u = f64::from(x) / f64::from(W - 1);
            let (a, b) = (rnd(71, i64::from(x / 2), i64::from(y / 2)), rnd(72, i64::from(x), i64::from(y)));
            // Slow patches along the strip: soil lighter in some, darker in others.
            let patch = noise(73, u * 3., f64::from(y) / 64., 1 << 20, i64::from(H / 64));
            let toward = smooth(0.0, 0.3, u);
            let moss = smooth(0.35, 0.85, u) * (0.4 + 0.6 * patch);
            // Under crowns the carpet beside the road is lit leaves: the shoulder is lighter and leafier there. At 1.4
            // times the litter it drew twice as light as its soil, a pale kerb along a dark lane in a thin wood (Theux
            // route 1345-1390 m beside the video's earth track with grass to its edge).
            let wooded = f64::from(litter.min(1.));
            let lit = 1. + 0.4 * wooded;
            let mut on_leaf = false;
            let k = (0.7 + 0.6 * b) * lit;
            // Soil, going olive outward where the verge's grass roots show through.
            let olive = [0.075, 0.085, 0.04];
            let mut c: [f64; 3] = std::array::from_fn(|i| {
                ((mud[i] * (1. - toward) + soil[i] * toward) * (1. - 0.6 * moss) + olive[i] * 0.6 * moss)
                    * k
                    * (0.8 + 0.5 * patch)
            });
            // Stones: road-toned, brown or dark, more of them outward.
            if a < 0.03 + 0.07 * u {
                let kind = rnd(74, i64::from(x / 3), i64::from(y / 3));
                let stone = 0.12 + 0.09 * b;
                c = if kind < 0.45 {
                    [stone * 1.02, stone, stone * 0.9]
                } else if kind < 0.8 {
                    [0.15, 0.115, 0.075].map(|v| v * (0.6 + 0.8 * b))
                } else {
                    [0.07, 0.06, 0.045].map(|v| v * (0.7 + 0.6 * b))
                };
            }
            // Dry blades: thin streaks along the road, from a third of the way out.
            let blade = rnd(75, i64::from(x), i64::from(y / 7));
            if u > 0.3 && blade < 0.3 * smooth(0.25, 0.7, u) && (y % 7) < 5 {
                let g = 0.6 + 0.8 * rnd(76, i64::from(x), i64::from(y / 7) + 3);
                c = [0.11 * g, 0.12 * g, 0.045 * g];
            }
            // Leaves under crowns, in 16-texel cells.
            if litter > 0. {
                let (cx, cy) = (i64::from(x / 16), i64::from(y / 16));
                let lx = f64::from(x % 16) - 7.5 + 4. * (rnd(77, cx, cy) - 0.5);
                let ly = f64::from(y % 16) - 7.5 + 6. * (rnd(78, cx, cy) - 0.5);
                let size = 3.5 + 3. * rnd(79, cx, cy);
                let tilt = rnd(80, cx, cy) * TAU;
                let (ax, ay) = (lx * tilt.cos() + ly * tilt.sin(), -lx * tilt.sin() + ly * tilt.cos());
                if rnd(81, cx, cy) < f64::from(litter.min(1.)) * (0.2 + 0.9 * smooth(0.05, 0.6, u))
                    && (ax / size).powi(2) + (ay / (size * 0.55)).powi(2) < 1.
                {
                    let l = leaf(rnd(82, cx, cy));
                    let shade = 0.8 + 0.4 * rnd(83, cx + 7, cy);
                    c = l.map(|v| v * shade * lit);
                    on_leaf = true;
                }
            }
            // Ragged, dithered cut-off; a floor keeps partial texels in the majority (see `dirt_texture`).
            let t = u
                + 0.4 * (noise(84, u * 2., f64::from(y) / 32., 1 << 20, i64::from(H / 32)) - 0.5)
                + 0.3 * (rnd(85, i64::from(x), i64::from(y)) - 0.5);
            // Under crowns the soil goes sooner and leaves stay on to the outer edge.
            let soil_alpha = 1. - smooth(0.2 - 0.1 * wooded, 0.8 - 0.25 * wooded, t);
            let alpha =
                0.05 + 0.95 * if on_leaf { soil_alpha.max(0.9 * (1. - smooth(0.6, 1.05, t))) } else { soil_alpha };
            let o = ((y * W + x) * 4) as usize;
            (0..3).for_each(|i| rgba[o + i] = ((c[i] * store).clamp(0., 1.) * 255.).round() as u8);
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_image::encode_fine(true, W, H, rgba)
}

/// A mouth's dirt apron: gravel (pale warm grey stones) or mud where a side road or an unpaved track meets the road, `W` texels across the
/// road and `H` along [`crate::look::MOUTH_LENGTH`] metres. `side` +1 dries from the left, -1 from the right; the fan
/// spreads from that edge over the middle and the wheel-carried streaks run on in the wheel tracks; `strength`
/// (0..1) is the coverage, `seed` the mouth's own. Mud is the same family as [`crate::roaddirt`]'s hand-set cover
/// (warm, about 0.75x the road's luma, bands over the wheel tracks and the strip between) so the two never clash.
/// A DXT5 `.dds`, cluster-fit with its hue refit.
pub fn dirt_texture(gravel: bool, side: f64, strength: f64, seed: u64) -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 256;
    let (mud, stone): ([f64; 3], f64) =
        // Same 0.75x-luma family as the hand-set cover (see roaddirt): the dirt layer takes the full gain.
        if gravel { ([0.33, 0.305, 0.26], 0.10) } else { ([0.27, 0.21, 0.14], 0.06) };
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            let d = if side > 0. { u } else { 1. - u };
            let t = (v - 0.5) * 2.;
            // The fan from the mouth's edge, the wheel-carried streaks running on in the wheel tracks, and the
            // strip between them; patchy stretches thin into clean tarmac. Broad noise shapes the alpha, fine
            // grain only tones the colour (no flat patch with an outline).
            let fan = (-d / 0.35).exp() * (-t * t / 0.6).exp();
            let tread = 0.82 + 0.18 * (u * 260. + 3. * noise(seed + 9, u * 30., v * 12., 30, 12)).sin();
            let streaks =
                [0.30, 0.70].map(|c| (-((u - c) / 0.10).powi(2)).exp() * (-t * t / 1.4).exp()).iter().sum::<f64>()
                    * 0.55
                    * tread;
            let middle = (-((u - 0.5) / 0.20).powi(2)).exp() * (-t * t / 1.2).exp() * 0.35;
            let broad = noise(seed, u * 5., v * 9., 5, 9) * 0.6 + noise(seed + 1, u * 11., v * 21., 11, 21) * 0.4;
            let patch = smooth(0.30, 0.62, broad);
            let fine = noise(seed + 4, u * 48., v * 96., 48, 96);
            let cover = strength * patch * (fan * (0.35 + 0.65 * broad) + streaks * (0.4 + 0.6 * broad) + middle);
            // A floor under the wash: fully-clear texels would tip the material into an alpha-tested cutout
            // (`scene::alpha`: partials must outnumber clears), whose dark texels would render opaque.
            let alpha = (0.04 + 0.96 * (cover * 1.15).clamp(0., 1.)).clamp(0., 1.);
            // Stones: pale and dark speckle over the wash.
            let agg = rnd(seed + 2, x as i64, y as i64);
            let lift = if agg > 0.972 {
                stone
            } else if agg < 0.028 {
                -stone * 0.8
            } else {
                0.
            };
            let tone = 0.92 + 0.16 * fine;
            let o = ((y * W + x) * 4) as usize;
            for (dst, m) in rgba[o..o + 3].iter_mut().zip(&mud) {
                *dst = ((m * tone + lift).clamp(0., 1.) * 255.).round() as u8;
            }
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_image::encode_fine(true, W, H, rgba)
}

/// Damp patches darkening the road: a 64 x 512 strip, 4 m along it, tiling along; `level` 0..2 (light, medium,
/// strong). Mottled blotches a metre or three long, heavier in the wheel tracks where standing water darkens them.
/// A DXT5 `.dds`.
pub fn damp_texture(level: usize) -> Vec<u8> {
    const W: u32 = 64;
    const H: u32 = 512;
    const COVER: [f64; 3] = [0.38, 0.62, 0.85];
    let cover = COVER[level.min(2)];
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            let blotch = noise(41, u * 3., v * 2., 3, 2) * 0.55 + noise(42, u * 9., v * 7., 9, 7) * 0.45;
            let tracks = [0.30, 0.70].map(|c| (-((u - c) / 0.13).powi(2)).exp()).iter().fold(0f64, |a, &b| a.max(b));
            let weight = 0.45 + 0.55 * tracks;
            // A floor of a few percent: the whole patch reads damp, and fully-clear texels would tip the material
            // into an alpha-tested cutout whose dark texels render opaque black (see `dirt_texture`).
            let alpha = (0.03 + 0.97 * cover * weight * smooth(0.38, 0.62, blotch)).clamp(0., 1.);
            let o = ((y * W + x) * 4) as usize;
            rgba[o..o + 3].copy_from_slice(&[12, 12, 14]);
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_image::encode(true, W, H, rgba)
}

/// The road's normal map: procedural aggregate relief at the long texture's own size ([`SIDE`] x [`SIDE`] * [`LONG`],
/// read 1:1 over it), `strength` scaling the slopes. Red and green are x and y (z rebuilt by the shader); shared by
/// every road variant. A DXT1 `.dds` (no alpha).
pub fn normal_texture(strength: f64, wear: f64, variant: usize) -> Vec<u8> {
    let inputs = format!("{strength:?} {wear:?} {variant}");
    crate::memo::bytes(
        "road-normal",
        &[inputs.as_bytes()],
        &[include_str!("road.rs"), include_str!("roadwear.rs"), include_str!("../../rbr-btb-writer/src/textures.rs")],
        || Ok(normal_texture_made(strength, wear, variant)),
    )
    .unwrap_or_default()
}

fn normal_texture_made(strength: f64, wear: f64, variant: usize) -> Vec<u8> {
    let (w, h) = (SIDE, SIDE * LONG);
    let worn = (wear > 0.).then(|| crate::roadwear::Wear::generate(variant));
    let height = |x: i64, y: i64| {
        let (u, v) = (x as f64 / f64::from(w), y as f64 / f64::from(w));
        // Aggregate grain a few texels long, the same world scale both ways (v spans LONG widths).
        let grain = noise(51, u * 170., v * 170., 170, 170 * i64::from(LONG)) * 0.65
            + noise(52, u * 420., v * 420., 420, 420 * i64::from(LONG)) * 0.35;
        // Cracks and seams cut in, a repair's smooth top.
        worn.as_ref().map_or(grain, |wr| {
            let t = wr.at(x.clamp(0, i64::from(w) - 1) as u32, y.rem_euclid(i64::from(h)) as u32);
            grain * (1. - 0.6 * f64::from(t.smooth)) - 0.9 * wear * f64::from(t.groove) - 0.8 * wear * f64::from(t.pit)
        })
    };
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (
                height(x as i64 + 1, y as i64) - height(x as i64 - 1, y as i64),
                height(x as i64, y as i64 + 1) - height(x as i64, y as i64 - 1),
            );
            // Texels per metre across: the map spans the road's width once, about 5 m.
            let slope = strength * 2.2;
            let (nx, ny) = (-dx * slope, -dy * slope);
            let o = ((y * w + x) * 4) as usize;
            rgba[o] = ((nx * 0.5 + 0.5).clamp(0., 1.) * 255.).round() as u8;
            rgba[o + 1] = ((ny * 0.5 + 0.5).clamp(0., 1.) * 255.).round() as u8;
            rgba[o + 2] = 128;
            rgba[o + 3] = 255;
        }
    }
    rbr_image::encode(false, w, h, rgba)
}

/// The paint's texture, for road markings: a 64 x 512 strip, the line across, 4 m along it, worn and speckled to bare
/// tarmac, less so by `fresh` (0: old lines; 1: new, whole and whiter), soft at its sides; tiles along. A DXT5 `.dds`.
pub fn paint(fresh: f64) -> Vec<u8> {
    const W: u32 = 64;
    const H: u32 = 512;
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            let across = smooth(0., 0.14, u.min(1. - u));
            let blot = noise(21, u * 3., v * 10., 3, 10) * 0.6 + noise(22, u * 12., v * 40., 12, 40) * 0.4;
            let speck = noise(23, u * 24., v * 128., 24, 128);
            let worn = smooth(0.22, 0.45, blot) * (1. - 0.5 * smooth(0.65, 0.85, speck)) * 0.9;
            let alpha = across * (worn + (0.97 - worn) * fresh);
            let tone = (0.62 + 0.14 * noise(24, u * 6., v * 20., 6, 20)) * (1. - fresh) + 0.86 * fresh;
            let o = ((y * W + x) * 4) as usize;
            rgba[o..o + 3].copy_from_slice(&[(tone * 255.) as u8, (tone * 252.) as u8, (tone * 238.) as u8]);
            rgba[o + 3] = (alpha.clamp(0., 1.) * 255.).round().min(PAINT_ALPHA) as u8;
        }
    }
    rbr_image::encode(true, W, H, rgba)
}

/// The paint's most alpha: under the transparent technique's alpha test (`alpha >= 200`, `rbr_btb::scene::Technique`),
/// so the paint draws in the blended pass only and lays no depth. Its alpha-tested pass laid the paint's top, 2 cm over
/// the drawn road, in the depth the contact shading reads, which ringed each dash with a dark halo 20 cm wide
/// (finding 191; Chevron s8523: the asphalt's 108 fell to 73 beside a dash, and stayed flat with `lighting` off).
/// 192, not 199: the DXT5 encoder's endpoints rounded a block of 199 up to 200.
const PAINT_ALPHA: f64 = 192.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_never_reaches_the_alpha_test() {
        for fresh in [0., 1.] {
            let bytes = paint(fresh);
            let dds = rbr_formats::dds::parse(&bytes).unwrap();
            assert_eq!(dds.format, rbr_formats::dds::Format::Dxt5);
            // Every texel of every level, by its block's DXT5 alpha palette (a level under 4 texels wide pads its
            // blocks: those texels are not drawn).
            for level in dds.levels() {
                let (w, h) = (level.width as usize, level.height as usize);
                for (n, block) in level.data.chunks_exact(16).enumerate() {
                    let (a0, a1) = (u32::from(block[0]), u32::from(block[1]));
                    let palette: [u32; 8] = std::array::from_fn(|i| match i as u32 {
                        0 => a0,
                        1 => a1,
                        i if a0 > a1 => ((8 - i) * a0 + (i - 1) * a1) / 7,
                        6 => 0,
                        7 => 255,
                        i => ((6 - i) * a0 + (i - 1) * a1) / 5,
                    });
                    let bits = block[2..8].iter().rev().fold(0u64, |b, &x| b << 8 | u64::from(x));
                    let (bx, by) = (n % w.div_ceil(4) * 4, n / w.div_ceil(4) * 4);
                    let most = (0..16)
                        .filter(|k| bx + k % 4 < w && by + k / 4 < h)
                        .map(|k| palette[(bits >> (3 * k) & 7) as usize])
                        .max()
                        .unwrap();
                    assert!(most < 200, "{most} at level {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn median_is_per_channel() {
        assert_eq!(median(&[[1., 5., 3.], [2., 1., 3.], [9., 2., 3.]]), Some([2., 2., 3.]));
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn a_crack_is_lifted_towards_the_mean() {
        let mut rgba = [[100u8, 100, 100, 255]; 9].concat();
        rgba[..3].copy_from_slice(&[20, 20, 20]);
        soften_cracks(&mut rgba);
        assert!((50..62).contains(&rgba[0]), "{}", rgba[0]);
        assert_eq!(&rgba[4..8], &[100, 100, 100, 255]);
    }

    #[test]
    fn a_crown_is_greener_than_its_wheel_tracks_and_breaks_off_now_and_then() {
        let dir = std::env::temp_dir().join(format!("rbr-crown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A grey gravel photo with some grain.
        let rgba: Vec<u8> =
            (0..64 * 64).flat_map(|i| [(100 + (i * 7) % 30) as u8; 3].into_iter().chain([255])).collect();
        let mut enc = png::Encoder::new(std::fs::File::create(dir.join("g_diff.png")).unwrap(), 64, 64);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        let tune = Tune { wear: 1., grain: 0.5, variant: crate::roadwear::UNPAVED, crown: 0.25, ..Tune::default() };
        let out = texture_long_pixels(&dir, [0.3, 0.28, 0.25], 0., false, &tune).unwrap();
        // Green over red and blue, summed over a column band down the whole texture.
        let green = |u0: f64, u1: f64| {
            let (mut g, mut n) = (0., 0.);
            for y in 0..SIDE * LONG {
                for x in (u0 * f64::from(SIDE)) as u32..(u1 * f64::from(SIDE)) as u32 {
                    let o = ((y * SIDE + x) * 4) as usize;
                    g += f64::from(out[o + 1]) - 0.5 * (f64::from(out[o]) + f64::from(out[o + 2]));
                    n += 1.;
                }
            }
            g / n
        };
        let (middle, tracks) = (green(0.48, 0.52), green(0.27, 0.33));
        assert!(middle > tracks + 2.5, "middle {middle} tracks {tracks}");
        // The band covers the middle most of the way, breaks off for some of it, and never reaches the wheel tracks.
        let along: Vec<f64> = (0..SIDE * LONG)
            .step_by(8)
            .map(|y| crown(0.25, 0.5, (f64::from(y) + 0.5) / f64::from(SIDE), 256, y))
            .collect();
        let on = along.iter().filter(|c| **c > 0.5).count() as f64 / along.len() as f64;
        assert!((0.55..0.95).contains(&on), "on {on}");
        assert!((0..SIDE * LONG).all(|y| crown(0.25, 0.3, (f64::from(y) + 0.5) / f64::from(SIDE), 154, y) == 0.));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_edge_wander_tiles() {
        for side in 0..2 {
            assert!((wander(side, 0.) - wander(side, 1.)).abs() < 1e-9);
        }
    }

    #[test]
    fn the_tune_defaults_reproduce_the_plain_texture() {
        assert_eq!(
            Tune::default(),
            Tune {
                tracks: 1.,
                leaves: 1.,
                grain: 0.,
                contrast: 1.,
                wear: 0.,
                variant: 0,
                store: 1.,
                crown: 0.,
                repairs: true
            }
        );
    }

    #[test]
    fn dirt_damp_and_normal_textures_have_the_sizes_and_alpha_claimed() {
        for gravel in [false, true] {
            let file = dirt_texture(gravel, 1., 0.8, 7);
            let (w, h, rgba) = rbr_image::decode(&file).unwrap();
            assert_eq!((w, h), (96, 256));
            // Strongest at the mouth's own edge and middle, fading out.
            let at = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
            assert!(at(4, 128) > at(91, 128) && at(4, 128) > at(4, 8));
            assert!(at(91, 128) > 0, "wheel-carried streaks reach across");
            let (mut clear, mut part) = (0, 0);
            for t in rgba.chunks_exact(4) {
                match t[3] {
                    0..=5 => clear += 1,
                    250..=255 => {}
                    _ => part += 1,
                }
            }
            assert!(part > clear, "{part} partial against {clear} clear");
        }
        for level in 0..3 {
            let file = damp_texture(level);
            let (w, h, rgba) = rbr_image::decode(&file).unwrap();
            assert_eq!((w, h), (64, 512));
            let mean: f64 = rgba.chunks_exact(4).map(|t| f64::from(t[3])).sum::<f64>() / (rgba.len() / 4) as f64 / 255.;
            assert!(mean > 0.05 && mean < 0.6, "level {level}: {mean}");
            // Partial texels must outnumber fully-clear ones, else the material becomes an alpha-tested cutout.
            let (mut clear, mut part) = (0, 0);
            for t in rgba.chunks_exact(4) {
                match t[3] {
                    0..=5 => clear += 1,
                    250..=255 => {}
                    _ => part += 1,
                }
            }
            assert!(part > clear, "level {level}: {part} partial against {clear} clear");
        }
        let file = normal_texture(1., 1., 0);
        let (w, h, rgba) = rbr_image::decode(&file).unwrap();
        assert_eq!((w, h), (SIDE, SIDE * LONG));
        // Nearly flat on average (128, 128), with relief either way.
        let (mut lo, mut hi) = (255u8, 0u8);
        for t in rgba.chunks_exact(4) {
            lo = lo.min(t[0].min(t[1]));
            hi = hi.max(t[0].max(t[1]));
        }
        assert!(lo < 110 && hi > 145, "{lo} {hi}");
    }

    #[test]
    fn the_shoulder_texture_starts_dark_and_opaque_and_fades_with_partials_in_the_majority() {
        let (w, h, rgba) = rbr_image::decode(&shoulder_texture(0.1, 2.)).unwrap();
        let (w, h) = (w as usize, h as usize);
        let col = |x: usize| (0..h).map(|y| &rgba[(y * w + x) * 4..][..4]).collect::<Vec<_>>();
        let rim = col(1);
        assert!(rim.iter().all(|t| t[3] > 200), "opaque at the rim");
        let light = |t: &[u8]| (u32::from(t[0]) + u32::from(t[1]) + u32::from(t[2])) / 3;
        assert!(rim.iter().map(|t| light(t)).sum::<u32>() / (h as u32) < 75, "dark rim (stored x2)");
        let partial = rgba.chunks_exact(4).filter(|t| t[3] > 10 && t[3] < 245).count();
        let clear = rgba.chunks_exact(4).filter(|t| t[3] <= 10).count();
        assert!(partial > clear, "{partial} {clear}");
        assert!(col(w - 2).iter().map(|t| u32::from(t[3])).sum::<u32>() / (h as u32) < 40, "faded out at the end");
    }

    #[test]
    fn the_noise_tiles_in_both_directions() {
        for (x, y) in [(0.3, 0.7), (2.5, 4.1)] {
            let a = noise(7, x, y, 3, 5);
            assert!((a - noise(7, x + 3., y, 3, 5)).abs() < 1e-12);
            assert!((a - noise(7, x, y + 5., 3, 5)).abs() < 1e-12);
            assert!((0. ..=1.).contains(&a));
        }
    }
}
