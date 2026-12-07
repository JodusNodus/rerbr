//! Wear for the `--building-detail` houses and sheds (`notes/track-maker.md`, "Imperfections"): a tone drift per house
//! and per facade, an uneven damp foot, rain streaks, worn paint, patchy and mossy roofs and a sagging ridge. All of it
//! is drawn only: collision copies of the walls and roof are taken before [`Sag`] moves anything, and the tones are
//! palette swatches ([`crate::wear`]).
use super::*;
use crate::wear::{hash, noise};

/// The wear of one building: the tones its facades, roof and paint take, from a hash of its OSM id.
pub(super) struct Wear<'a> {
    pub tones: &'a mut Tones,
    pub seed: u64,
    /// Tone of each of the ring's walls.
    pub walls: Vec<usize>,
    /// Tone of the roof's two slopes (`d` > 0, `d` < 0).
    pub roofs: [usize; 2],
    pub roof_colour: [u8; 3],
    /// Whether each slope faces away from the sun (north) and so grows moss.
    pub shaded: [bool; 2],
    /// The detail palette (RGBA), to read a swatch's colour.
    pub palette: &'a [u8],
}

/// The palette colour (RGBA picture, 256 texels square) at a swatch's texture coordinate.
fn colour_at(palette: &[u8], uv: [f32; 2]) -> [u8; 3] {
    let (x, y) = ((uv[0] * 256.) as usize, (uv[1] * 256.) as usize);
    let o = (y * 256 + x) * 4;
    [palette[o], palette[o + 1], palette[o + 2]]
}

/// A level -2 to 2 from a hash.
fn level(h: f64) -> i32 {
    (h * 5.).floor() as i32 - 2
}

/// `c` times `mult` plus `add` on each channel.
pub(super) fn shade(c: [u8; 3], mult: f64, add: f64) -> [u8; 3] {
    c.map(|v| (f64::from(v) * mult + add).round().clamp(0., 255.) as u8)
}

/// A non-warm (slate, not terracotta) roof colour held to neutral-to-cool grey: red no higher than green, blue at most
/// 8 above it, so no slope reads lilac or navy.
pub(super) fn slate_grey(c: [u8; 3]) -> [u8; 3] {
    if i32::from(c[0]) > i32::from(c[2]) + 25 {
        return c;
    }
    [c[0].min(c[1]), c[1], c[2].clamp(c[1], c[1].saturating_add(8))]
}

/// `c` with moss (`amount` 0 to 2): greener, a little lighter.
fn moss(c: [u8; 3], amount: f64) -> [u8; 3] {
    let k = [1. - 0.02 * amount, 1. + 0.03 * amount, 1. - 0.04 * amount];
    [0, 1, 2].map(|i| (f64::from(c[i]) * k[i] + if i == 1 { 0.8 * amount } else { 0. }).round().clamp(0., 255.) as u8)
}

impl<'a> Wear<'a> {
    /// `hand`: the wall colour is a hand edit's, drawn as its one tone (no drift): see [`super::make`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tones: &'a mut Tones,
        palette: &'a [u8],
        id: i64,
        ring_len: usize,
        uv_wall: [f32; 2],
        uv_roof: [f32; 2],
        shape: &Shape,
        hand: bool,
    ) -> Wear<'a> {
        let seed = wear::id_seed(id);
        let colour = |uv: [f32; 2]| colour_at(palette, uv);
        // The house's drift (up to 9 per cent in value, a little warmer or cooler), and each facade's own (4.5).
        let base = colour(uv_wall);
        let (house, warm) = (level(hash(seed, 1)), (hash(seed, 2) * 3.).floor() - 1.);
        let walls = (0..ring_len)
            .map(|i| {
                let h = hash(seed, 100 + i as u64);
                let facade = if h < 0.25 {
                    -1
                } else if h > 0.75 {
                    1
                } else {
                    0
                };
                if hand {
                    tones.index(base)
                } else {
                    tones.drifted(base, 0.045 * f64::from((house + facade).clamp(-3, 3)), 0.03 * warm)
                }
            })
            .collect();
        // The roof: a tone per slope (additive too, slates are dark), moss on those facing north.
        let roof_colour = slate_grey(colour(uv_roof));
        let amount = [0., 0., 1., 1., 2.][(hash(seed, 5) * 5.).floor() as usize % 5] * 0.8;
        let mut roofs = [0; 2];
        let mut shaded = [false; 2];
        for (k, s) in [1., -1.].into_iter().enumerate() {
            let l = f64::from(level(hash(seed, 10 + k as u64)));
            let mut c = shade(roof_colour, 1. + 0.06 * l, 3. * l);
            shaded[k] = s * shape.n[1] > 0.25;
            if shaded[k] && amount > 0. {
                c = moss(c, amount);
            }
            roofs[k] = tones.index(c);
        }
        Wear { tones, seed, walls, roofs, roof_colour, shaded, palette }
    }

    fn colour(&self, i: usize) -> [u8; 3] {
        colour_at(self.palette, swatch(i))
    }

    /// The tone of paint `leaf` (a frame or door swatch) as worn on the window or door `key`: yellowed or greyed, faded or darkened.
    pub fn paint(&mut self, leaf: usize, key: u64) -> usize {
        let (a, b) = (hash(self.seed, 1000 + key), hash(self.seed, 2000 + key));
        let (l, w) = if leaf == SWATCH_FRAME { (-0.1 * a, 0.06 * b) } else { ((a - 0.5) * 0.24, (b - 0.5) * 0.06) };
        let c = self.colour(leaf);
        self.tones.drifted(c, (l / 0.04).round() * 0.04, (w / 0.02).round() * 0.02)
    }
}

/// Both triangles of the quad `q` with per-corner texture coordinates, as window-list faces over the stone layer at the
/// photo coordinates `layer_uv`.
pub(super) fn strip(
    (windows, layers): (&mut Vec<Triangle>, &mut Vec<Corners>),
    q: [P; 4],
    uv: [[f32; 2]; 4],
    layer_uv: [[f32; 2]; 4],
    out: P,
) {
    windows.extend(quad(q, uv, out, None));
    layers.extend(quad_layers(q, layer_uv, out, Surface::Stone));
}

/// A rain streak on a wall: from `top` (z) down `len` m at `s` metres along it, `w` wide at the top and tapering, in the
/// wall's tone `tone`, darkest at the top. `at(s, offset, z)` places a point on the wall and `photo(s, z)` is the wall
/// photo's coordinate there, so the stain carries the wall's texture.
pub(super) fn streak(
    out: (&mut Vec<Triangle>, &mut Vec<Corners>),
    at: &dyn Fn(f64, f64, f64) -> P,
    photo: &dyn Fn(f64, f64) -> [f32; 2],
    wall_out: P,
    tone: usize,
    (s, top, len, w): (f64, f64, f64, f64),
    strength: f64,
) {
    let off = 0.02;
    let corners = [(s - w / 2., top), (s + w / 2., top), (s + w * 0.12, top - len), (s - w * 0.12, top - len)];
    let q = corners.map(|(s, z)| at(s, off, z));
    let (hi, lo) = (wear::uv(tone, (12.5 + 3. * strength) as f32), wear::uv(tone, 8.));
    strip(out, q, [hi, hi, lo, lo], corners.map(|(s, z)| photo(s, z)), wall_out);
}

/// Patches of replaced or mossy tiles lying on the roof's slopes, drawn 2 cm off the roof (inside the eave ring).
pub(super) fn roof_patches(
    ring: &[V],
    eave: &[V],
    shape: &Shape,
    wear: &mut Wear,
    out: (&mut Vec<Triangle>, &mut Vec<Corners>),
) {
    let along = [shape.n[1], -shape.n[0]];
    let t_of = |p: V| (p[0] - shape.centre[0]) * along[0] + (p[1] - shape.centre[1]) * along[1];
    let (t_lo, t_hi) = ring.iter().map(|&p| t_of(p)).fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
    let reach = [1., -1.].map(|s| ring.iter().map(|&p| s * shape.d(p)).fold(0., f64::max));
    if t_hi - t_lo < 4. || reach[0].min(reach[1]) < 1.5 {
        return;
    }
    let slope = (1. + shape.k * shape.k).sqrt();
    let plan = |t: f64, dd: f64| {
        [
            shape.centre[0] + along[0] * t + shape.n[0] * (dd + shape.c),
            shape.centre[1] + along[1] * t + shape.n[1] * (dd + shape.c),
        ]
    };
    let count = 2 + (hash(wear.seed, 40) * 3.) as u64;
    for j in 0..count {
        let h = |k: u64| hash(wear.seed, 50 + j * 8 + k);
        let k = usize::from(h(0) < 0.5);
        let s = if k == 0 { 1. } else { -1. };
        let moss_patch = wear.shaded[k] && h(1) < 0.7;
        let (wt, wd) = (0.7 + 0.9 * h(2), 0.5 + 0.6 * h(3));
        let t = t_lo + 0.5 + wt / 2. + (t_hi - t_lo - 1. - wt) * h(4);
        let d = s * (reach[k] * (0.15 + 0.6 * h(5)) + wd / 2.);
        let corners =
            [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)].map(|(a, b)| plan(t + a * wt / 2., d + b * s * wd / 2.));
        if !corners.iter().all(|&p| inside(eave, p) && shape.d(p).abs() <= reach[k]) {
            continue;
        }
        let colour = if moss_patch {
            moss(wear.roof_colour, 2.)
        } else {
            let sign = if h(6) < 0.5 { -1. } else { 1. };
            shade(wear.roof_colour, 1. + 0.12 * sign, 7. * sign)
        };
        let tone = wear.tones.index(colour);
        let uv = wear::uv(tone, 8.);
        let q = corners.map(|p| [p[0], p[1], shape.z(p) + 0.02]);
        let outward = [s * shape.k * shape.n[0], s * shape.k * shape.n[1], 1.];
        out.0.extend(quad(q, [uv; 4], outward, None));
        out.1.extend(quad(q, [uv; 4], outward, None).map(|tri| {
            let at = |p: P| {
                let (x, y) = (p[0] - shape.centre[0], p[1] - shape.centre[1]);
                [(x * along[0] + y * along[1]) as f32, (shape.d([p[0], p[1]]) * slope) as f32]
            };
            Corners { uv: tri.pos.map(at), weights: [Surface::Slate.weights(); 3] }
        }));
    }
}

/// A ridge that dips between its ends, drawn only: the vertical drop at a point is `amp` m at the middle of the ridge
/// and nothing at the eaves or the gables.
pub(super) struct Sag {
    shape: Shape,
    t_lo: f64,
    t_hi: f64,
    reach: f64,
    amp: f64,
    phase: f64,
}

impl Sag {
    /// The sag of an old gabled roof over `ring`, `None` for most houses and for flat roofs (a hash of `seed`).
    pub fn new(ring: &[V], shape: &Shape, seed: u64, barn: bool) -> Option<Sag> {
        if shape.k <= 0. || hash(seed, 60) > if barn { 0.7 } else { 0.45 } {
            return None;
        }
        let along = [shape.n[1], -shape.n[0]];
        let t_of = |p: V| (p[0] - shape.centre[0]) * along[0] + (p[1] - shape.centre[1]) * along[1];
        let (t_lo, t_hi) = ring.iter().map(|&p| t_of(p)).fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
        let reach = ring.iter().map(|&p| shape.d(p).abs()).fold(0., f64::max);
        (t_hi - t_lo > 5. && reach > 1.).then(|| Sag {
            shape: *shape,
            t_lo,
            t_hi,
            reach,
            amp: 0.03 + 0.05 * hash(seed, 61),
            phase: hash(seed, 62) * std::f64::consts::TAU,
        })
    }

    fn drop(&self, p: V) -> f64 {
        let along = [self.shape.n[1], -self.shape.n[0]];
        let t = (p[0] - self.shape.centre[0]) * along[0] + (p[1] - self.shape.centre[1]) * along[1];
        let u = ((t - self.t_lo) / (self.t_hi - self.t_lo)).clamp(0., 1.);
        let across = (1. - self.shape.d(p).abs() / self.reach).max(0.);
        let tau = std::f64::consts::PI;
        -self.amp * across * ((tau * u).sin() + 0.25 * (3. * tau * u + self.phase).sin() * (tau * u).sin())
    }

    pub fn apply(&self, tris: &mut [Triangle]) {
        for t in tris {
            for p in &mut t.pos {
                p[2] += self.drop([p[0], p[1]]);
            }
        }
    }
}

/// The uneven top of a damp foot: height factors 0.8 to 1.7 (of [`BASE_COURSE`]`.0`) along wall `i` at metre `s`.
pub(super) fn foot(seed: u64, i: usize, s: f64) -> f64 {
    BASE_COURSE.0 * (0.8 + 0.9 * noise(seed ^ (i as u64 + 1).wrapping_mul(0x9E37_79B9), s / 1.1))
}

#[cfg(test)]
mod tests {
    use super::slate_grey;

    #[test]
    fn slate_stays_grey_and_terracotta_is_left() {
        assert_eq!(slate_grey([70, 60, 90]), [60, 60, 68]);
        assert_eq!(slate_grey([50, 62, 100]), [50, 62, 70]);
        assert_eq!(slate_grey([120, 60, 50]), [120, 60, 50]);
    }
}
