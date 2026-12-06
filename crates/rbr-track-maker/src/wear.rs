//! Natural imperfections for the drawn look ("nothing perfect"): deterministic hashes of an object's id or place, and
//! the tone swatches (`Tones`) that house walls, roofs and paint take their drift and wear from. Nothing here
//! touches a collision mesh.
//!
//! A tone is one colour in a swatch of its own in the buildings' palette, 8 texels wide and 16 tall, with a short
//! vertical ramp at each end: a damp, dark foot (row 0) and a brown-grey stain (row 15) round the plain colour, so a
//! base course, a rain streak or a grimy door foot is a quad whose UVs run along the ramp. The plain colour sits in
//! rows 4 to 12, which keeps a distant wall (the swatch's mean at the coarsest mip) within a few per cent of it.

use rbr_btb_writer::geometry::Triangle;

/// First palette swatch holding tones; the 74 swatches from here to 249 hold two tones each.
pub const BASE: usize = 176;
/// Tones the palette holds.
pub const CAPACITY: usize = 148;

/// A number in [0, 1) from `seed` and a counter `k` (splitmix64), the same on every build.
pub fn hash(seed: u64, k: u64) -> f64 {
    let mut z = seed.wrapping_add(k.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// A seed from an OSM id.
pub fn id_seed(id: i64) -> u64 {
    id.unsigned_abs().wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0xA5A5_5A5A
}

/// A seed from a place (metres), at a decimetre.
pub fn place_seed(e: f64, n: f64) -> u64 {
    ((e * 10.).round() as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((n * 10.).round() as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
}

/// Smooth value noise in [0, 1) along `x` (a lattice every unit).
pub fn noise(seed: u64, x: f64) -> f64 {
    let (i, f) = (x.floor(), x - x.floor());
    let f = f * f * (3. - 2. * f);
    let a = hash(seed, i as i64 as u64);
    let b = hash(seed, (i as i64 + 1) as u64);
    a + (b - a) * f
}

/// `c` with its lightness scaled by `luma` (0.05 is 5 per cent lighter) and warmed by `warm` (positive: more red,
/// less blue; negative: cooler).
pub fn drift(c: [u8; 3], luma: f64, warm: f64) -> [u8; 3] {
    let k = [1. + luma + warm * 0.5, 1. + luma, 1. + luma - warm];
    [0, 1, 2].map(|i| (f64::from(c[i]) * k[i]).round().clamp(0., 255.) as u8)
}

/// The tones a build uses, in the order they were first asked for.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Tones {
    pub colours: Vec<[u8; 3]>,
}

impl Tones {
    /// The tone of colour `c`: its index, a new one when there is room, else the nearest there is.
    pub fn index(&mut self, c: [u8; 3]) -> usize {
        if let Some(i) = self.colours.iter().position(|&x| x == c) {
            return i;
        }
        if self.colours.len() < CAPACITY {
            self.colours.push(c);
            return self.colours.len() - 1;
        }
        let d = |x: &[u8; 3]| (0..3).map(|k| (i32::from(x[k]) - i32::from(c[k])).pow(2)).sum::<i32>();
        (0..self.colours.len()).min_by_key(|&i| d(&self.colours[i])).unwrap_or(0)
    }

    /// The tone of `c` drifted by `luma` and `warm` ([`drift`]).
    pub fn drifted(&mut self, c: [u8; 3], luma: f64, warm: f64) -> usize {
        self.index(drift(c, luma, warm))
    }
}

/// The texture coordinate of tone `i` at `row` texels from the top of its swatch (8.0 is the plain colour, 0.5 the damp
/// foot, 15.5 the stain).
pub fn uv(i: usize, row: f32) -> [f32; 2] {
    let cell = BASE + i / 2;
    [((cell % 16) as f32 * 16. + (i % 2) as f32 * 8. + 4.) / 256., ((cell / 16) as f32 * 16. + row) / 256.]
}

/// Paints the tones into an RGBA palette picture `side` texels wide.
pub fn paint(tones: &Tones, rgba: &mut [u8], side: usize) {
    for (i, &t) in tones.colours.iter().enumerate() {
        let cell = BASE + i / 2;
        let (x0, y0) = ((cell % 16) * 16 + (i % 2) * 8, (cell / 16) * 16);
        for r in 0..16usize {
            // Damp foot: darker and cooler; stain: browner and darker; the plain colour in between.
            let (dark, stain) = ([0.6, 0.58, 0.52], [0.74, 0.7, 0.62]);
            let (mix, to) = if r < 4 {
                ((4 - r) as f32 / 4., dark)
            } else if r > 12 {
                ((r - 12) as f32 / 3., stain)
            } else {
                (0., [1.; 3])
            };
            let c = [0, 1, 2].map(|k| (f32::from(t[k]) * (1. + mix * (to[k] - 1.))).round().clamp(0., 255.) as u8);
            for x in x0..x0 + 8 {
                let o = ((y0 + r) * side + x) * 4;
                rgba[o..o + 3].copy_from_slice(&c);
            }
        }
    }
}

/// Tones of a flat piece: a row of 4 x 4 texel cells, one colour each (`k` of `n` is [`strip_uv`]).
pub fn strip(colours: &[[f32; 3]]) -> (u32, u32, Vec<u8>) {
    let w = 4 * colours.len();
    let mut rgba = vec![255u8; w * 4 * 4];
    for (k, c) in colours.iter().enumerate() {
        let texel = c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        for y in 0..4 {
            for x in 0..4 {
                let o = (y * w + k * 4 + x) * 4;
                rgba[o..o + 3].copy_from_slice(&texel);
            }
        }
    }
    (w as u32, 4, rgba)
}

/// The texture coordinate of tone `k` of `n` in a [`strip`].
pub fn strip_uv(k: usize, n: usize) -> [f32; 2] {
    [(4 * k + 2) as f32 / (4 * n) as f32, 0.5]
}

/// Gives `tris` tone `k` of `n`.
pub fn retone(tris: &mut [Triangle], k: usize, n: usize) {
    for t in tris {
        t.uv = [strip_uv(k, n); 3];
    }
}

/// Weathered grey-brown and darker wooden fence posts, and one concrete grey (the last).
pub const POST_TONES: [[f32; 3]; 8] = [
    [0.15, 0.135, 0.12],
    [0.21, 0.19, 0.17],
    [0.26, 0.25, 0.23],
    [0.31, 0.30, 0.28],
    [0.11, 0.10, 0.085],
    [0.23, 0.19, 0.14],
    [0.19, 0.19, 0.19],
    [0.45, 0.45, 0.43],
];
/// A tone for a wooden post from a hash `h` in [0, 1): mostly weathered browns and greys.
pub fn post_tone(h: f64) -> usize {
    [0.3, 0.5, 0.68, 0.78, 0.88, 0.95, 1.01].iter().position(|&w| h < w).unwrap_or(0)
}

/// Wooden utility poles: the base dark creosote, an older darker one, silvered and pale weathered ones.
pub const POLE_TONES: [[f32; 3]; 6] = [
    [0.20, 0.18, 0.16],
    [0.13, 0.115, 0.10],
    [0.27, 0.25, 0.23],
    [0.33, 0.31, 0.28],
    [0.17, 0.15, 0.12],
    [0.24, 0.20, 0.16],
];
/// Concrete poles: the base grey, a lighter, a darker and a stained one (the video's weathered poles read pale against the
/// overcast sky; 0.22 drew them as dark sticks).
pub const CONCRETE_TONES: [[f32; 3]; 4] =
    [[0.34, 0.34, 0.32], [0.40, 0.40, 0.38], [0.28, 0.28, 0.27], [0.35, 0.34, 0.30]];
/// Stone walls: the base, darker, lighter, greenish, ochre, dark and pale tones; the last is moss.
pub const STONE_TONES: [[f32; 3]; 8] = [
    [0.20, 0.195, 0.18],
    [0.17, 0.17, 0.16],
    [0.235, 0.22, 0.195],
    [0.185, 0.195, 0.16],
    [0.215, 0.20, 0.17],
    [0.15, 0.145, 0.135],
    [0.26, 0.25, 0.23],
    [0.10, 0.125, 0.075],
];
/// The moss tone of [`STONE_TONES`].
pub const MOSS: usize = 7;

/// The tones a flat-coloured prop (a sign plate, a post, a bale's wrap) is drawn in: its colour at these lightnesses,
/// a little warmer or cooler.
pub const JITTER_TONES: usize = 8;
const JITTER: [([f32; 3], f32); JITTER_TONES] = [
    ([1., 1., 1.], 1.),
    ([1.02, 1., 0.97], 0.92),
    ([0.98, 1., 1.03], 1.06),
    ([1.03, 1., 0.95], 0.84),
    ([0.97, 1., 1.02], 1.12),
    ([1., 1., 1.], 0.96),
    ([1.04, 1., 0.94], 0.78),
    ([1., 1., 1.], 1.02),
];

/// The tones of a flat piece of the stage's build by name and colour, `None` for a plain flat colour.
pub fn tones_of(name: &str, colour: [f32; 4]) -> Option<Vec<[f32; 3]>> {
    match name {
        "bpost" | "fwood" | "hwood" => Some(POST_TONES.to_vec()),
        "pole" => Some(POLE_TONES.to_vec()),
        "cpole" => Some(CONCRETE_TONES.to_vec()),
        "rpeople" => Some(crate::rally::PALETTE.to_vec()),
        "pwhite" | "pred" | "pblack" | "psteel" | "pwood" | "pblue" | "pyellow" | "plog" | "pend" | "bwhite"
        | "bgreen" | "bblack" | "bstraw" | "bwhiteend" | "bgreenend" | "bblackend" | "bstrawend" | "porange" => {
            Some(JITTER.iter().map(|(warm, l)| [0, 1, 2].map(|k| colour[k] * warm[k] * l)).collect())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable_and_spread() {
        assert_eq!(hash(7, 3), hash(7, 3));
        assert_ne!(hash(7, 3), hash(7, 4));
        let mean = (0..2000).map(|k| hash(11, k)).sum::<f64>() / 2000.;
        assert!((mean - 0.5).abs() < 0.03, "{mean}");
        assert!((0..100).all(|k| (0. ..1.).contains(&noise(5, k as f64 * 0.37))));
    }

    #[test]
    fn tones_dedupe_and_fall_back_to_the_nearest_when_full() {
        let mut t = Tones::default();
        assert_eq!(t.index([10, 20, 30]), 0);
        assert_eq!(t.index([10, 20, 30]), 0);
        assert_eq!(t.index([11, 20, 30]), 1);
        for k in 0..CAPACITY as u32 {
            t.index([100, (k % 200) as u8, (k / 200) as u8]);
        }
        assert_eq!(t.colours.len(), CAPACITY);
        assert_eq!(t.index([10, 21, 30]), 0);
    }

    #[test]
    fn a_tone_swatch_keeps_the_plain_colour_where_the_walls_read_it() {
        let mut t = Tones::default();
        let i = t.index([100, 90, 80]);
        let mut rgba = vec![0u8; 256 * 256 * 4];
        paint(&t, &mut rgba, 256);
        let [u, v] = uv(i, 8.);
        let (x, y) = ((u * 256.) as usize, (v * 256.) as usize);
        let o = (y * 256 + x) * 4;
        assert_eq!(rgba[o..o + 3], [100, 90, 80]);
        let o = ((y - 8) * 256 + x) * 4;
        assert!(rgba[o] < 70, "the foot is damp: {}", rgba[o]);
    }
}
