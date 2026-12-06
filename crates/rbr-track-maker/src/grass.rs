//! Low vegetation on the verge: tufts of long grass, dead straw-coloured stalks and a few weed clumps (nettles, dock)
//! standing 0.6-3 m outside the paved edge, as the video's verges have them (the photo's verge is painted flat, see
//! [`crate::verge`]). Long [`strips`] of blades make the continuous band between them. Each tuft is the crossed cards of the tree writer (a crossed pair, 4 triangles, no collision) with a procedural
//! atlas drawn here: no game or third-party picture is used. A tuft is a hash of its grid cell, so a stage builds the
//! same twice. Denser and taller beside what the line says is rough (shrubs and hedges, fences, walls), sparse where
//! buildings stand near (mown), none on yards, drives, side-road stubs and buildings.
use crate::verge::Station;
use rbr_btb_writer::textures::Image;
use rbr_btb_writer::trees::{Placed, Prototype};
use std::collections::HashSet;
use std::path::Path;

/// Metres of paved edge to the nearest and the farthest a tuft stands.
const FROM: f64 = 0.6;
const TO: f64 = 3.;
/// Metres along the line between candidate tufts on a side (smaller tufts, so twice as many as at 0.9 m).
const STEP: f64 = 0.5;
/// A tuft's width over its height (low, high).
const ASPECT: (f64, f64) = (0.55, 0.9);
/// Share of the candidates kept on the verge and beside rough ground (none on grazed or mown ground).
const KEEP: f64 = 0.2;
const KEEP_ROUGH: f64 = 0.6;
/// The shares (verge, rough) without the strips.
const KEEP_DENSE: (f64, f64) = (0.4, 0.9);
/// The tufts' heights against the models' (0.25-0.75 m) on the verge and in a rank band: the video's wood edges and
/// left verges are 0.15-0.3 m of broken tufts, its rank bands against scrub, hedges and fences 0.4-0.6 m (40 spots on
/// Chevron and Theux, /tmp/spa26/verge/REPORT.md); at 1 and 1.35 they stood 0.5-0.8 m along nearly every edge.
const VERGE_HEIGHT: f64 = 0.55;
const RANK_HEIGHT: f64 = 1.15;
/// The short edge: within `SHORT_EDGE.0` m of the paved edge no tuft is over `SHORT_EDGE.2` m, from there it may rise to its
/// own height over `SHORT_EDGE.1` m. Real verges are driven over or mown for 0.2-0.5 m, the tall growth behind (both
/// stages' video and Street View; the clumps standing at the asphalt read as a wall).
pub const SHORT_EDGE: (f64, f64, f64) = (0.3, 0.5, 0.1);
/// Metres a tuft's or a strip's card keeps off the paved edge.
const CLEAR: f64 = 0.15;
/// The paved-edge fringe's heights (m, under [`SHORT_EDGE`]'s), how far its cards reach over the edge at most, and the
/// share of its patches kept in the open and under the woods.
const FRINGE_HEIGHT: (f64, f64) = (0.05, 0.1);
const FRINGE_LEAN: f64 = 0.12;
const FRINGE_OPEN: f64 = 0.95;
const FRINGE_WOODS: f64 = 0.5;
/// The share of the fringe kept on grazed ground (Theux 7.45 km left) and on the forest floor's short strip.
const FRINGE_GRAZED: f64 = 0.3;
/// The forest floor's tufts (`sward::Side::floor`): the share of the candidates kept and their heights (m). Under the
/// crowns the video and Street View have sparse, broken tufts of 0.15-0.3 m about 2-5 m apart over the litter (Chevron
/// s1450-1475, s14300; Theux s2150, s2725, s3150; /tmp/spa26/canopy/REPORT.md); the verge's 0.4 a station stood as a band.
const FLOOR_KEEP: f64 = 0.15;
const FLOOR_HEIGHT: (f64, f64) = (0.15, 0.3);
/// The far distance (m) the cards are drawn to: a tuft is a few cm of blade a texel.
pub const LOD: f64 = 80.;
/// The far distance (m) the strips are drawn to.
pub const STRIP_LOD: f64 = 100.;
/// Cards of a tuft (a crossed pair, 4 triangles) and the side of a card's picture, texels (the cards sit side by side).
const CARDS: usize = 2;
const VIEW: u32 = 256;
const SUPERSAMPLE: u32 = 4;
const BLADES: usize = 70;
/// The models' keys, in the order of [`models`].
pub const KEYS: [&str; 4] = ["grass", "straw", "weed", "shade"];

/// A splitmix64 step.
fn hash(a: i64, b: i64, salt: u64) -> u64 {
    let mut z = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ salt;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit(h: u64, shift: u32) -> f64 {
    ((h >> shift) & 0xFFFF) as f64 / 65535.
}

/// A blade or leaf colour (RGB) and its lighter tip's.
type Palette = &'static [([f32; 3], [f32; 3])];
type Colours = [([f32; 3], [f32; 3])];

/// November verge grass: dull olive with a brown cast (the video's is leaf-littered), not the lime of green blades.
const GREEN: Palette =
    &[([40., 46., 30.], [78., 88., 52.]), ([46., 50., 32.], [88., 90., 54.]), ([52., 52., 34.], [94., 88., 56.])];
const STRAW: Palette = &[
    ([48., 42., 28.], [84., 74., 50.]),
    ([52., 42., 30.], [78., 64., 46.]),
    ([44., 44., 28.], [70., 72., 46.]),
    ([44., 38., 28.], [70., 58., 42.]),
];
const WEED: Palette = &[([34., 46., 26.], [72., 92., 44.]), ([40., 50., 28.], [84., 98., 48.])];

/// The video's verge is dull and dark under cloud: the palettes' gain.
const GAIN: f32 = 0.58;
/// The strips' blades against [`GAIN`] (0.186 in all, as before: more or paler strips read as hard-edged boards).
const STRIP_GAIN: f32 = 0.443;

/// With the ground's materials (`greens`, the meadow material's colours sorted by luma, see
/// [`crate::detail::material_samples`]) the green blades are of its own colours, so the cards blend into the grass under
/// them: six from dark to light over `gain` (the atlas's gain gives the colour back) at [`MATERIAL_TIP`] (standing blades
/// catch more light than the ground), each blade's base at [`MATERIAL_BASE`] of its tip. `None` without materials or colours.
fn material_palette(greens: Option<&[[f32; 3]]>, gain: f32) -> Option<Vec<([f32; 3], [f32; 3])>> {
    let greens = greens.filter(|g| !g.is_empty())?;
    Some(
        (0..6)
            .map(|k| {
                let tip = greens[(2 * k + 1) * greens.len() / 12].map(|v| v * MATERIAL_TIP / gain);
                (tip.map(|v| v * MATERIAL_BASE), tip)
            })
            .collect(),
    )
}
const MATERIAL_TIP: f32 = 0.85;
const MATERIAL_BASE: f32 = 0.6;

/// A tiny xorshift for the blades' shapes.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) & 0xFFFFF) as f32 / 0xFFFFF as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// One view of `blades` blades (or, for `leaves`, broad toothed leaves on stalks) as premultiplied RGBA at the
/// supersampled size, drawn by stamping discs along each curve.
fn draw_view(rng: &mut Rng, palette: &Colours, blades: usize, leaves: bool) -> Vec<[f32; 4]> {
    let big = (VIEW * SUPERSAMPLE) as usize;
    let mut canvas = vec![[0f32; 4]; big * big];
    let side = big as f32;
    for _ in 0..blades {
        let (dark, light) = palette[(rng.next() * palette.len() as f32) as usize % palette.len()];
        let base = [rng.range(0.12, 0.88) * side + rng.range(-0.05, 0.05) * side, side * rng.range(0.99, 1.0)];
        let spread = if leaves { 0.35 } else { 0.28 };
        let lean = (base[0] / side - 0.5) * 2. * spread + rng.range(-0.1, 0.1);
        let length = side * rng.range(0.45, 0.97) * if leaves { 0.8 } else { 1. };
        let bend = rng.range(-0.25, 0.25) * length;
        let width = if leaves { rng.range(0.010, 0.016) } else { rng.range(0.003, 0.0055) } * side;
        let steps = (length / 1.5) as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let x = base[0] + lean * length * t + bend * t * t;
            let y = base[1] - length * t * (1. - 0.12 * t);
            // A blade tapers to a point; a leaf swells in the middle and has a pointed tip.
            let w = if leaves { width * (1. - (2. * t - 0.6).powi(2)).max(0.05) * 1.5 } else { width * (1. - t * 0.9) };
            let colour: Vec<f32> = (0..3).map(|i| (dark[i] + (light[i] - dark[i]) * t.sqrt()) * GAIN).collect();
            let r = w.max(1.2);
            for dy in -(r as i32)..=(r as i32) {
                for dx in -(r as i32)..=(r as i32) {
                    if (dx * dx + dy * dy) as f32 > r * r {
                        continue;
                    }
                    let (px, py) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                    if px < big && py < big {
                        // The later blade is on top.
                        canvas[py * big + px] = [colour[0], colour[1], colour[2], 1.];
                    }
                }
            }
        }
    }
    canvas
}

/// The model `key`'s atlas: [`CARDS`] views side by side, premultiplied colour averaged down and the empty texels the
/// mean colour (so that no dark fringe shows). `greens` as [`material_palette`].
fn atlas(key: &str, greens: Option<&[[f32; 3]]>) -> Image {
    let own = material_palette(greens, GAIN);
    let (palette, blades, leaves, seed): (&Colours, _, _, _) = match key {
        "grass" => (own.as_deref().unwrap_or(GREEN), BLADES, false, 0x51),
        "shade" => (GREEN, BLADES, false, 0x51),
        "straw" => (STRAW, BLADES * 3 / 4, false, 0x77),
        _ => (WEED, 26, true, 0x99),
    };
    let big = (VIEW * SUPERSAMPLE) as usize;
    let (w, h) = (VIEW as usize * CARDS, VIEW as usize);
    let mut rgba = vec![0u8; w * h * 4];
    let mut mean = ([0f32; 3], 0f32);
    for card in 0..CARDS {
        let mut rng = Rng(0x2545_F491_4F6C_DD1D ^ (seed << 8) ^ ((card as u64 + 1) * 0x9E37_79B9));
        let view = draw_view(&mut rng, palette, blades, leaves);
        for y in 0..VIEW as usize {
            for x in 0..VIEW as usize {
                let mut s = [0f32; 4];
                for sy in 0..SUPERSAMPLE as usize {
                    for sx in 0..SUPERSAMPLE as usize {
                        let p = view[(y * SUPERSAMPLE as usize + sy) * big + x * SUPERSAMPLE as usize + sx];
                        for i in 0..4 {
                            s[i] += p[i];
                        }
                    }
                }
                let a = s[3] / (SUPERSAMPLE * SUPERSAMPLE) as f32;
                if a > 0. {
                    let at = (y * w + card * VIEW as usize + x) * 4;
                    for i in 0..3 {
                        rgba[at + i] = (s[i] / s[3]).round().clamp(0., 255.) as u8;
                        mean.0[i] += s[i] / s[3];
                    }
                    mean.1 += 1.;
                    // Strengthen thin coverage a little: the mips would thin the blades out in the distance.
                    rgba[at + 3] = (a * 1.6).min(1.).mul_add(255., 0.).round() as u8;
                }
            }
        }
    }
    let fill = mean.0.map(|v| (v / mean.1.max(1.)).round() as u8);
    for p in rgba.chunks_exact_mut(4).filter(|p| p[3] == 0) {
        p[..3].copy_from_slice(&fill);
    }
    (w as u32, h as u32, rgba)
}

/// The prototype of `key` (cards only): a unit tall card of 1 m at a size of 1 and `radius` 1 across 0.5 m. `greens` as
/// [`material_palette`]; `cards` as [`photo_atlas`].
pub fn prototype(key: &str, greens: Option<&[[f32; 3]]>, cards: Option<&Path>) -> Result<Prototype, String> {
    let atlas = match cards {
        Some(dir) => photo_atlas(dir, key, greens)?,
        None => atlas(key, greens),
    };
    Ok(Prototype {
        atlas,
        radius: 1.,
        low: 0.,
        high: 1.,
        width: 0.5,
        height: 1.,
        span: 1.,
        parts: Vec::new(),
        lod: Default::default(),
    })
}

/// The model `key`'s atlas from photographed clumps (`--tuft-cards DIR`): `DIR/<key>-<card>.png`, one square 8-bit
/// RGBA side view per card ([`CARDS`], any even size of at least [`VIEW`], the clump standing on the bottom edge), box
/// filtered to [`VIEW`], graded channel by channel to [`photo_target`] and pulled toward it by [`CARD_CONTRAST`], so the
/// tufts take the photo's blades in the ground's colours. Alpha is strengthened as the drawn atlas's, the empty texels are
/// the mean colour.
fn photo_atlas(dir: &Path, key: &str, greens: Option<&[[f32; 3]]>) -> Result<Image, String> {
    let target = photo_target(key, greens);
    let (w, h) = (VIEW as usize * CARDS, VIEW as usize);
    let mut rgba = vec![0u8; w * h * 4];
    for card in 0..CARDS {
        let (side, _, pixels) = rbr_btb_writer::gltf::decode_rgba_png(&dir.join(format!("{key}-{card}.png")))?;
        let step = side as usize / VIEW as usize;
        if step == 0 || side as usize != step * VIEW as usize {
            return Err(format!("{}: {key}-{card}.png must be square and a multiple of {VIEW} wide", dir.display()));
        }
        for y in 0..h {
            for x in 0..VIEW as usize {
                let mut s = [0f32; 4];
                for sy in 0..step {
                    for sx in 0..step {
                        let p = &pixels[((y * step + sy) * side as usize + x * step + sx) * 4..][..4];
                        let a = p[3] as f32 / 255.;
                        for i in 0..3 {
                            s[i] += p[i] as f32 * a;
                        }
                        s[3] += a;
                    }
                }
                let at = (y * w + card * VIEW as usize + x) * 4;
                if s[3] > 0. {
                    for i in 0..3 {
                        rgba[at + i] = (s[i] / s[3]).round() as u8;
                    }
                    rgba[at + 3] = (s[3] / (step * step) as f32 * 1.6).min(1.).mul_add(255., 0.).round() as u8;
                }
            }
        }
    }
    let own = mean_colour(&(w as u32, h as u32, rgba.clone()));
    let gain: Vec<f32> = (0..3).map(|i| target[i] / own[i].max(1.)).collect();
    for p in rgba.chunks_exact_mut(4) {
        if p[3] == 0 {
            p[..3].copy_from_slice(&target.map(|v| v.round() as u8));
        } else {
            for i in 0..3 {
                let v = target[i] + CARD_CONTRAST * (p[i] as f32 * gain[i] - target[i]);
                p[i] = v.round().clamp(0., 255.) as u8;
            }
        }
    }
    Ok((w as u32, h as u32, rgba))
}

/// How much of a photo card's own light and dark (around its mean) is kept: the clumps' deep shadows read as dark spots
/// on the lit ground.
const CARD_CONTRAST: f32 = 0.7;
/// The nettles against the meadow's mean, and the straw's tint at the meadow's luma (a dull olive of the same brightness: a
/// pale tan read as cream plumes at the verges and hedge feet, the video's dead grass is low green-brown).
const WEED_OF_MEADOW: f32 = 0.9;
/// Tufts rolling under this are grass, to 0.9 dead straw (6 %: more read as cream plumes), the rest weeds.
const GRASS_SHARE: f64 = 0.84;
const STRAW_TINT: [f32; 3] = [1., 1.04, 0.8];

/// The mean colour a photo card is graded to. With the ground's materials (`greens`, see [`material_palette`]) the tufts
/// take the meadow material's own mean, so they blend into the ground they stand on (the drawn blades sit at about 0.7 of
/// it, their bases darker: the photo tufts read as dark spots on the lawn): the green blades at it, the nettles a little
/// darker, the straw a pale tan at its luma. The woods' `shade` model and every model without materials keep the drawn
/// atlas's mean.
fn photo_target(key: &str, greens: Option<&[[f32; 3]]>) -> [f32; 3] {
    let meadow = greens.filter(|g| !g.is_empty()).map(|g| {
        let sum = g.iter().fold([0f32; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]]);
        sum.map(|v| v / g.len() as f32)
    });
    match (key, meadow) {
        ("grass", Some(m)) => m,
        ("weed", Some(m)) => m.map(|v| v * WEED_OF_MEADOW),
        ("straw", Some(m)) => {
            let luma = 0.299 * m[0] + 0.587 * m[1] + 0.114 * m[2];
            STRAW_TINT.map(|t| t * luma)
        }
        _ => mean_colour(&atlas(key, greens)),
    }
}

/// The alpha-weighted mean colour of an atlas's covered texels.
fn mean_colour((_, _, rgba): &Image) -> [f32; 3] {
    let (mut sum, mut weight) = ([0f32; 3], 0f32);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 0) {
        let a = p[3] as f32;
        for i in 0..3 {
            sum[i] += p[i] as f32 * a;
        }
        weight += a;
    }
    sum.map(|v| v / weight.max(1.))
}

/// What the placement knows about the stage.
pub struct Context<'a> {
    /// The stage's ground height, `None` off the terrain.
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    /// Where nothing may stand: buildings, yards, drives and tracks, side-road stubs, walls.
    pub blocked: &'a dyn Fn(f64, f64) -> bool,
    /// Metres from the stage road's paved edge, negative on it (the nearest of the road anywhere, so the inside of a tight
    /// bend and the road's other leg count too).
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    /// The sward there (`crate::sward`): rank at a hedge's foot, short where mown or grazed, none on a bare edge; a hand
    /// stretch's tuft height.
    pub sward: &'a dyn Fn(f64, f64) -> crate::sward::Side,
    /// Under and beside the woods with the ground's materials: the green blades and broad-leaved weeds keep the dull
    /// olive (the `shade` models) there, where the meadow's green would stand out of the litter.
    pub shaded: &'a dyn Fn(f64, f64) -> bool,
    /// The tufts are photographed clumps ([`photo_atlas`]): square cards, the clump's own shape inside.
    pub photo: bool,
    /// No strips between the tufts (`--verge-grass tufts`): the tufts carry the rough band, kept at [`KEEP_DENSE`].
    pub dense: bool,
    /// A low fringe leans over the paved edge ([`FRINGE_LEAN`]); off, none.
    pub lean: bool,
    /// Where a bridge deck is (the ground under it is the valley): no fringe there.
    pub bridge: &'a dyn Fn(f64, f64) -> bool,
}

/// A tuft: its model (an index into [`KEYS`]), position, height and width in metres, and turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuft {
    pub model: usize,
    pub position: [f64; 3],
    pub height: f64,
    pub width: f64,
    pub angle: f64,
}

/// A tuft's height `d` m off the paved edge whose own is `height`: at most [`SHORT_EDGE`]'s in its first metres, rising to
/// its own behind them.
pub fn edge_height(height: f64, d: f64) -> f64 {
    let (short, rise, most) = SHORT_EDGE;
    height.min(most + (height - most).max(0.) * ((d - short) / rise).clamp(0., 1.))
}

/// The tufts along the stations' two edges.
pub fn place(stations: &[Station], cx: &Context) -> Vec<Tuft> {
    let mut out = Vec::new();
    let stride = ((STEP / 0.5).round() as usize).max(1);
    for (i, st) in stations.iter().enumerate().step_by(stride) {
        for (side, sign, extent) in [(0u64, 1., st.left), (1, -1., st.right)] {
            // Beside a village gutter the verge is kerb and pavement, no rough grass.
            if !st.paint[side as usize] {
                continue;
            }
            let h = hash(i as i64, side as i64, 0xA11CE);
            let t = extent + FROM + unit(h, 0) * (TO - FROM);
            let off = sign * t;
            let (e, n) = (st.centre[0] + st.normal[0] * off, st.centre[1] + st.normal[1] * off);
            // A bare edge has none, a lawn and a pasture are cut short to their edge.
            let sward = (cx.sward)(e, n);
            if sward.kind.short() {
                continue;
            }
            let rough = sward.kind == crate::sward::Kind::Rank;
            let (open, rough_keep) = if cx.dense { KEEP_DENSE } else { (KEEP, KEEP_ROUGH) };
            let keep = match () {
                _ if sward.floor.is_some() => FLOOR_KEEP,
                _ if rough => rough_keep,
                _ => open,
            };
            if unit(h, 16) >= keep {
                continue;
            }
            let roll = unit(h, 32);
            let (model, height) = match roll {
                r if r < GRASS_SHARE => (0, 0.25 + unit(h, 40) * 0.3),
                r if r < 0.9 => (1, 0.3 + unit(h, 40) * 0.35),
                _ => (2, 0.4 + unit(h, 40) * 0.35),
            };
            // A hand stretch's height holds to the edge; else the kind's, short at the edge.
            let height = match sward.height {
                Some(own) => own * (0.85 + 0.3 * unit(h, 24)),
                None if sward.floor.is_some() => FLOOR_HEIGHT.0 + unit(h, 40) * (FLOOR_HEIGHT.1 - FLOOR_HEIGHT.0),
                None => height * if rough { RANK_HEIGHT } else { VERGE_HEIGHT },
            };
            // A clump of tussock grass is about as wide as tall or narrower: wider cards stretch the blades into a fan.
            let aspect = if cx.photo { 1. } else { ASPECT.0 + unit(h, 48) * (ASPECT.1 - ASPECT.0) };
            // The crossed cards turn freely, so a tuft reaches half its width every way: one reaching the road moves out
            // until it clears it, and is dropped where it still does not (the inside of a tight bend).
            let reach = aspect * height / 2. + CLEAR;
            let out_by = (reach - (cx.clear)(e, n)).max(0.);
            let (e, n) = (e + st.normal[0] * sign * out_by, n + st.normal[1] * sign * out_by);
            if (cx.clear)(e, n) < reach - 1e-6 || (cx.blocked)(e, n) {
                continue;
            }
            let Some(z) = (cx.ground)(e, n) else { continue };
            let height = if sward.height.is_some() { height } else { edge_height(height, (cx.clear)(e, n)) };
            out.push(Tuft {
                model: if matches!(model, 0 | 2) && (cx.shaded)(e, n) { 3 } else { model },
                position: [e, n, z - 0.03],
                height,
                width: aspect * height,
                angle: unit(h, 8) * std::f64::consts::TAU,
            });
        }
    }
    if cx.lean {
        fringe(stations, cx, &mut out);
    }
    out
}

/// A low fringe of small tufts along the paved edge, irregular (patches of world noise leave gaps, more of them under
/// the woods where the litter reaches the edge), each leaning [`FRINGE_LEAN`] m over it. Drawn only; none beside a
/// gutter, on a bridge, where something is built, or where the edge bends in on itself.
fn fringe(stations: &[Station], cx: &Context, out: &mut Vec<Tuft>) {
    for (i, st) in stations.iter().enumerate() {
        for ((side, sign, extent), k) in
            [(0u64, 1., st.left), (1, -1., st.right)].into_iter().flat_map(|e| [(e, 0i64), (e, 1)])
        {
            if !st.paint[side as usize] {
                continue;
            }
            let h = hash(i as i64 * 2 + k, side as i64, 0xF21_46E);
            let along = (unit(h, 0) - 0.5) * 0.5;
            let tangent = [st.normal[1], -st.normal[0]];
            let at = |off: f64| {
                [
                    st.centre[0] + st.normal[0] * off + tangent[0] * along,
                    st.centre[1] + st.normal[1] * off + tangent[1] * along,
                ]
            };
            let probe = at(sign * (extent + 0.3));
            // None at a bare or a mown edge, sparse on grazed ground (a slightly ragged edge); a hand height holds here.
            let sward = (cx.sward)(probe[0], probe[1]);
            if matches!(sward.kind, crate::sward::Kind::None | crate::sward::Kind::Mown) {
                continue;
            }
            let grazed = sward.kind == crate::sward::Kind::Grazed;
            let woods = (cx.shaded)(probe[0], probe[1]);
            // Patches 1-3 m long with gaps between them (two stretched noises).
            let patch = 0.55 * crate::road::noise(41 + side, probe[0] / 1.3, probe[1] / 3.1, 1 << 24, 1 << 24)
                + 0.45 * crate::road::noise(43 + side, probe[0] / 2.9, probe[1] / 1.2, 1 << 24, 1 << 24);
            let share = if woods { FRINGE_WOODS } else { FRINGE_OPEN }
                * if grazed || sward.floor.is_some() { FRINGE_GRAZED } else { 1. };
            if patch < 0.3 || unit(h, 16) >= share * ((patch - 0.3) / 0.15).min(1.) {
                continue;
            }
            let height = match sward.height {
                Some(own) => own * (0.6 + 0.4 * unit(h, 32)),
                None => FRINGE_HEIGHT.0 + unit(h, 32) * (FRINGE_HEIGHT.1 - FRINGE_HEIGHT.0),
            };
            let width = if cx.photo { height } else { 0.8 * height };
            // (its root stays off the asphalt)
            let lean = (0.03 + unit(h, 40) * (FRINGE_LEAN - 0.03)).min(width / 2.);
            let [e, n] = at(sign * (extent + width / 2. - lean));
            let reach = width / 2. - lean;
            if (cx.clear)(e, n) < reach - 1e-6 || (cx.blocked)(e, n) || (cx.bridge)(e, n) {
                continue;
            }
            let Some(z) = (cx.ground)(e, n) else { continue };
            let model = match unit(h, 48) {
                r if r < 0.55 => {
                    if woods {
                        3
                    } else {
                        0
                    }
                }
                r if r < 0.9 => 1,
                _ => {
                    if woods {
                        3
                    } else {
                        2
                    }
                }
            };
            out.push(Tuft {
                model,
                position: [e, n, z - 0.03],
                height,
                width,
                angle: unit(h, 8) * std::f64::consts::TAU,
            });
        }
    }
}

/// A tuft as the tree writer's placement of its model.
pub fn placed(t: &Tuft) -> Placed<'static> {
    // Half a card is `radius * proto.width * size * width` = 0.5 * height * width: the card is `width * height` across.
    Placed { model: KEYS[t.model], position: t.position, size: t.height, width: t.width / t.height, angle: t.angle }
}

// ---- Strips: the continuous rough band ----

/// The strips' models' keys, in the order of [`strip_models`].
pub const STRIP_KEYS: [&str; 3] = ["sgreen", "sstraw", "sshade"];
/// The strips' atlas side (one square view stretched across a card about [`STRIP_STRETCH`] times as long as high).
const STRIP_VIEW: u32 = 512;
const STRIP_SS: u32 = 3;
const STRIP_STRETCH: f32 = 6.;
const STRIP_BLADES: usize = 800;
/// The rows of strips: metres outside the paved edge (from, to) and heights (low, high). Near rows are low.
const ROWS: [((f64, f64), (f64, f64)); 3] =
    [((0.8, 1.2), (0.22, 0.34)), ((1.4, 1.9), (0.26, 0.4)), ((2.1, 2.6), (0.3, 0.46))];
/// Strip lengths (m) and the gaps between them: mostly short, one in eight a long break.
const STRIP_LENGTH: (f64, f64) = (1.8, 4.);
const GAP: (f64, f64) = (-1., 0.);
const BREAK: (f64, f64) = (3., 8.);
const BREAK_SHARE: f64 = 0.1;
/// Share of the strips kept in the open and beside rough or mown ground.
/// In open pasture the video's verge is short grass: strips there read as scattered dark wedges (v3 at 1.24 km), so few are kept.
const STRIP_KEEP: f64 = 0.15;
const STRIP_KEEP_MOWN: f64 = 0.12;

/// One strip of blades: a card `length` metres along `angle` (the direction as the card writer turns, see
/// [`strip_placed`]) and `height` high, standing at `position`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub model: usize,
    pub position: [f64; 3],
    pub length: f64,
    pub height: f64,
    pub angle: f64,
}

/// A strip atlas: blades (and a share of dead stalks) across a square view that is stretched about five times
/// across, so that a blade is a few millimetres wide and leans little. `main` is the blades' palette and `other` the mix.
fn strip_atlas(main: &Colours, other: &Colours, share: f32, seed: u64) -> Image {
    let big = (STRIP_VIEW * STRIP_SS) as usize;
    let mut canvas = vec![[0f32; 4]; big * big];
    let side = big as f32;
    let mut rng = Rng(0x2545_F491_4F6C_DD1D ^ (seed << 8));
    // Clumps: a few random bumps across the strip raise and lower the blades; the outer quarter fades in.
    let bumps: Vec<(f32, f32, f32)> =
        (0..6).map(|_| (rng.range(0., 1.), rng.range(0.05, 0.15), rng.range(0.5, 1.))).collect();
    for _ in 0..STRIP_BLADES * 2 {
        let x = rng.range(0.02, 0.98);
        let edge = (x.min(1. - x) / 0.35).min(1.);
        let ramp = 0.08 + 0.92 * edge;
        if rng.next() > ramp.max(0.15) {
            continue;
        }
        let clump = 0.45 + bumps.iter().map(|&(c, w, h)| h * (-((x - c) / w).powi(2)).exp()).sum::<f32>().min(0.55);
        let palette = if rng.next() < share { main } else { other };
        let (dark, light) = palette[(rng.next() * palette.len() as f32) as usize % palette.len()];
        let base = [x * side, side * rng.range(0.99, 1.0)];
        // Dead stalks stand above the rest, blades are ragged against the top.
        let stalk = rng.next() < 0.08;
        let length = side * ramp * clump * if stalk { rng.range(0.9, 1.15) } else { rng.range(0.3, 1.0) };
        let length = length.min(side * 0.98);
        let lean = rng.range(-0.12, 0.12) * length / STRIP_STRETCH;
        let bend = rng.range(-0.2, 0.2) * length / STRIP_STRETCH;
        let half = rng.range(0.5, 1.0) * STRIP_SS as f32 * if stalk { 0.6 } else { 1. };
        let steps = (length / 1.5) as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let x = base[0] + lean * t + bend * t * t;
            let y = base[1] - length * t;
            let r = (half * (1. - t * 0.85)).max(1.);
            let colour: Vec<f32> =
                (0..3).map(|i| (dark[i] + (light[i] - dark[i]) * t.sqrt()) * GAIN * STRIP_GAIN).collect();
            for dy in -2i32..=2 {
                for dx in -(r as i32)..=(r as i32) {
                    let (px, py) = ((x as i32 + dx), (y as i32 + dy));
                    if (0..big as i32).contains(&px) && (0..big as i32).contains(&py) {
                        canvas[py as usize * big + px as usize] = [colour[0], colour[1], colour[2], 1.];
                    }
                }
            }
        }
    }
    let (w, ss) = (STRIP_VIEW as usize, STRIP_SS as usize);
    let mut rgba = vec![0u8; w * w * 4];
    let (mut mean, mut covered) = ([0f32; 3], 0f32);
    for y in 0..w {
        for x in 0..w {
            let mut s = [0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let p = canvas[(y * ss + sy) * big + x * ss + sx];
                    for i in 0..4 {
                        s[i] += p[i];
                    }
                }
            }
            let a = s[3] / (ss * ss) as f32;
            if a > 0. {
                let at = (y * w + x) * 4;
                for i in 0..3 {
                    rgba[at + i] = (s[i] / s[3]).round().clamp(0., 255.) as u8;
                    mean[i] += s[i] / s[3];
                }
                covered += 1.;
                rgba[at + 3] = (a * 1.6).min(1.).mul_add(255., 0.).round() as u8;
            }
        }
    }
    let fill = mean.map(|v| (v / covered.max(1.)).round() as u8);
    for p in rgba.chunks_exact_mut(4).filter(|p| p[3] == 0) {
        p[..3].copy_from_slice(&fill);
    }
    (w as u32, w as u32, rgba)
}

/// The prototype of strip model `key`: one card, a metre across and high at a size of 1 and `width` 0.5 (see [`strip_placed`]).
/// `greens` as [`material_palette`].
pub fn strip_prototype(key: &str, greens: Option<&[[f32; 3]]>) -> Prototype {
    let own = material_palette(greens, GAIN * STRIP_GAIN);
    let green = own.as_deref().unwrap_or(GREEN);
    // Beside the materials' green the strips' straw is as light as the tufts' (no [`STRIP_GAIN`]): dark, it reads as a board.
    let lift = |c: [f32; 3]| c.map(|v| v / STRIP_GAIN);
    let straw: Vec<_> = match own {
        Some(_) => STRAW.iter().map(|&(dark, light)| (lift(dark), lift(light))).collect(),
        None => STRAW.to_vec(),
    };
    let atlas = match key {
        "sgreen" => strip_atlas(green, &straw, 0.95, 0x31),
        "sshade" => strip_atlas(GREEN, STRAW, 0.95, 0x31),
        _ => strip_atlas(&straw, green, 0.5, 0x47),
    };
    Prototype {
        atlas,
        radius: 1.,
        low: 0.,
        high: 1.,
        width: 1.,
        height: 1.,
        span: 1.,
        parts: Vec::new(),
        lod: Default::default(),
    }
}

/// The strips along the stations' two edges: three staggered rows a side at their own offsets and heights, with breaks.
pub fn strips(stations: &[Station], cx: &Context) -> Vec<Strip> {
    let mut out = Vec::new();
    for (side, sign) in [(0usize, 1.), (1, -1.)] {
        for (row, &((near, far), (low, high))) in ROWS.iter().enumerate() {
            let salt = 0x5712_1000 + (side * 4 + row) as u64;
            let mut i = 0usize;
            while i < stations.len() {
                let h = hash(i as i64, salt as i64, salt);
                let length = STRIP_LENGTH.0 + unit(h, 0) * (STRIP_LENGTH.1 - STRIP_LENGTH.0);
                let span = ((length / 0.5).round() as usize).max(1);
                let gap = if unit(h, 16) < BREAK_SHARE { BREAK } else { GAP };
                let step =
                    (span as isize + ((gap.0 + unit(h, 24) * (gap.1 - gap.0)) / 0.5).round() as isize).max(1) as usize;
                let last = (i + span).min(stations.len() - 1);
                let run = &stations[i..=last];
                i += step;
                if run.len() < 2 || run.iter().any(|st| !st.paint[side]) {
                    continue;
                }
                let offset = near + unit(h, 32) * (far - near);
                // Each end has its own offset, so the strip stands a little oblique to the road (up to about 0.6 m across).
                let at = |st: &Station, offset: f64| {
                    let extent = if side == 0 { st.left } else { st.right };
                    let t = sign * (extent + offset);
                    [st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t]
                };
                let (oa, ob) = (offset + (unit(h, 4) - 0.5) * 0.6, offset + (unit(h, 12) - 0.5) * 0.6);
                let (a, b) = (at(&run[0], oa), at(&run[run.len() - 1], ob));
                let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
                let chord = (b[0] - a[0]).hypot(b[1] - a[1]);
                if chord < 0.8 {
                    continue;
                }
                let side = (cx.sward)(mid[0], mid[1]);
                let kind = side.kind;
                if matches!(kind, crate::sward::Kind::None | crate::sward::Kind::Mown) || side.floor.is_some() {
                    continue;
                }
                let (rough, mown) = (kind == crate::sward::Kind::Rank, kind.short());
                let keep = if mown {
                    STRIP_KEEP_MOWN
                } else if rough {
                    1.
                } else {
                    STRIP_KEEP
                };
                if unit(h, 40) >= keep
                    || [a, mid, b].iter().any(|p| (cx.blocked)(p[0], p[1]) || (cx.clear)(p[0], p[1]) < CLEAR)
                {
                    continue;
                }
                let Some(z) = (cx.ground)(mid[0], mid[1]) else { continue };
                if (cx.ground)(a[0], a[1]).is_none() || (cx.ground)(b[0], b[1]).is_none() {
                    continue;
                }
                let height = (low + unit(h, 48) * (high - low))
                    * if rough {
                        1.3
                    } else if mown {
                        0.5
                    } else {
                        1.
                    };
                out.push(Strip {
                    model: if (cx.shaded)(mid[0], mid[1]) { 2 } else { usize::from(unit(h, 8) >= 0.9) },
                    position: [mid[0], mid[1], z - 0.08],
                    length: chord,
                    height,
                    // The card writer's card runs along (cos, -sin) of its turn.
                    angle: -(b[1] - a[1]).atan2(b[0] - a[0]),
                });
            }
        }
    }
    out
}

/// A strip as the tree writer's placement of its model: half the card is `size * width`, and it is `size` high.
pub fn strip_placed(s: &Strip) -> Placed<'static> {
    Placed {
        model: STRIP_KEYS[s.model],
        position: s.position,
        size: s.height,
        width: s.length / 2. / s.height,
        angle: s.angle,
    }
}

/// The cells of 2 m holding any of `points`, for the test of whether a place is within about 2-3 m of one.
pub fn cells(points: impl Iterator<Item = [f64; 2]>, size: f64) -> HashSet<(i64, i64)> {
    points.map(|p| ((p[0] / size).floor() as i64, (p[1] / size).floor() as i64)).collect()
}

/// Whether the cell of `p` or a neighbour (`size` metres cells) holds a point of `set`.
pub fn near(set: &HashSet<(i64, i64)>, size: f64, p: [f64; 2], ring: i64) -> bool {
    let (x, y) = ((p[0] / size).floor() as i64, (p[1] / size).floor() as i64);
    (x - ring..=x + ring).any(|i| (y - ring..=y + ring).any(|j| set.contains(&(i, j))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atlas_has_blades_and_clear_corners() {
        for key in KEYS {
            let (w, h, rgba) = atlas(key, None);
            assert_eq!((w, h), (VIEW * CARDS as u32, VIEW));
            let covered = rgba.chunks_exact(4).filter(|p| p[3] > 128).count();
            assert!(covered > 3000 && covered < (w * h) as usize / 2, "{key}: {covered}");
            // The top corner of the first view is empty: blades do not fill the card.
            assert_eq!(rgba[3], 0);
        }
    }

    #[test]
    fn with_materials_the_green_blades_take_the_meadows_colours() {
        let greens: Vec<[f32; 3]> = (0..100).map(|i| [30. + i as f32 * 0.2, 60. + i as f32 * 0.3, 20.]).collect();
        let mean = |(_, _, rgba): Image| {
            let covered: Vec<_> = rgba.chunks_exact(4).filter(|p| p[3] == 255).collect();
            [0, 1, 2].map(|k| covered.iter().map(|p| f32::from(p[k])).sum::<f32>() / covered.len() as f32)
        };
        for (atlas, scale) in
            [(atlas("grass", Some(&greens)), GAIN), (strip_prototype("sgreen", Some(&greens)).atlas, GAIN * STRIP_GAIN)]
        {
            // Between a blade's base and its tip of the meadow's colours, and greener than red: none of the olive palette.
            let [r, g, b] = mean(atlas);
            assert!(
                g > 60. * MATERIAL_TIP * MATERIAL_BASE && g < 90. && g > r * 1.5 && b < 25.,
                "{scale}: {r} {g} {b}"
            );
        }
        assert_eq!(atlas("grass", Some(&[])), atlas("grass", None));
    }

    #[test]
    fn tufts_stand_outside_the_edge_and_not_where_blocked() {
        let stations: Vec<Station> = (0..400)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 3., right: 3., paint: [true; 2] })
            .collect();
        let ground = |_: f64, _: f64| Some(0.);
        let open = |_: f64, _: f64| false;
        let blocked = |_: f64, n: f64| n < 0.;
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let cx = Context {
            ground: &ground,
            blocked: &blocked,
            clear: &clear,
            sward: &|_, _| crate::sward::Side::of(crate::sward::Kind::Verge),
            shaded: &open,
            photo: false,
            dense: false,
            lean: true,
            bridge: &|_, _| false,
        };
        let tufts = place(&stations, &cx);
        assert!(tufts.len() > 20, "{}", tufts.len());
        for t in &tufts {
            let off = t.position[1].abs();
            assert!((2.9..=6. + 1e-9).contains(&off), "{off}");
            // No card reaches the road, however it turns, but the fringe's by its lean; within the short edge none is
            // over its height.
            assert!(off - 3. >= t.width / 2. - FRINGE_LEAN - 1e-9, "{off} {}", t.width);
            assert!(t.height <= edge_height(1., off - 3.) + 1e-9, "{off} {}", t.height);
        }
        // The fringe adds small tufts at the edge, none where it is off or a bridge is.
        let plain = place(&stations, &Context { lean: false, ..cx });
        assert!(tufts.len() > plain.len() + 10, "{} {}", tufts.len(), plain.len());
        let on_deck = |_: f64, _: f64| true;
        let no_fringe = place(&stations, &Context { bridge: &on_deck, ..cx });
        assert!(no_fringe.len() < tufts.len() && no_fringe.len() >= plain.len(), "{} {}", no_fringe.len(), plain.len());
        // A road everywhere (the inside of a hairpin) takes none.
        let paved = |_: f64, _: f64| -1.;
        assert!(place(&stations, &Context { clear: &paved, ..cx }).is_empty());
        let all = place(&stations, &Context { blocked: &open, ..cx });
        assert!(all.len() > tufts.len());
        assert_eq!(place(&stations, &cx), tufts);
    }

    #[test]
    fn tufts_are_narrow_square_on_photo_cards_and_denser_without_strips() {
        let stations: Vec<Station> = (0..400)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 3., right: 3., paint: [true; 2] })
            .collect();
        let ground = |_: f64, _: f64| Some(0.);
        let open = |_: f64, _: f64| false;
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let cx = Context {
            ground: &ground,
            blocked: &open,
            clear: &clear,
            sward: &|_, _| crate::sward::Side::of(crate::sward::Kind::Verge),
            shaded: &open,
            photo: false,
            dense: false,
            lean: false,
            bridge: &|_, _| false,
        };
        let drawn = place(&stations, &cx);
        assert!(drawn.iter().all(|t| t.width <= t.height * ASPECT.1 + 1e-9), "a tuft wider than tall");
        let photo = place(&stations, &Context { photo: true, ..cx });
        assert!(photo.iter().all(|t| t.width == t.height));
        let dense = place(&stations, &Context { dense: true, ..cx });
        assert!(dense.len() > drawn.len() * 3 / 2, "{} {}", dense.len(), drawn.len());
        // In the woods the green blades and broad-leaved weeds take the dull shade model; straw stays.
        let woods = |_: f64, _: f64| true;
        let shaded = place(&stations, &Context { shaded: &woods, ..cx });
        assert!(drawn.iter().any(|t| t.model == 0) && drawn.iter().any(|t| t.model == 2));
        assert!(shaded.iter().all(|t| matches!(t.model, 1 | 3)));
    }

    #[test]
    fn each_kind_draws_its_measured_height_and_a_hand_height_holds_to_the_edge() {
        use crate::sward::{Kind, Side};
        let stations: Vec<Station> = (0..400)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 3., right: 3., paint: [true; 2] })
            .collect();
        let ground = |_: f64, _: f64| Some(0.);
        let open = |_: f64, _: f64| false;
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let tufts = |side: Side| {
            let sward = move |_: f64, _: f64| side;
            let cx = Context {
                ground: &ground,
                blocked: &open,
                clear: &clear,
                sward: &sward,
                shaded: &open,
                photo: false,
                dense: true,
                lean: true,
                bridge: &|_, _| false,
            };
            place(&stations, &cx)
        };
        // The mean height of the tufts standing past the short edge.
        let mean = |t: &[Tuft]| {
            let behind: Vec<f64> = t.iter().filter(|t| t.position[1].abs() - 3. > 0.8).map(|t| t.height).collect();
            behind.iter().sum::<f64>() / behind.len() as f64
        };
        let (verge, rank) = (tufts(Side::of(Kind::Verge)), tufts(Side::of(Kind::Rank)));
        assert!((0.17..0.3).contains(&mean(&verge)), "{}", mean(&verge));
        // The forest floor: sparse tufts of 0.15-0.3 m, fewer than the verge's (the fringe's too), none under 0.1 m past the short edge.
        let floor = tufts(Side { floor: Some(0.4), ..Side::of(Kind::Verge) });
        let tall = |t: &[Tuft]| t.iter().filter(|t| t.height > FRINGE_HEIGHT.1 + 1e-9).count();
        assert!(floor.iter().all(|t| t.height <= FLOOR_HEIGHT.1 + 1e-9), "{floor:?}");
        assert!(floor.iter().filter(|t| t.position[1].abs() - 3. > 0.8).all(|t| t.height >= FLOOR_HEIGHT.0 - 1e-9));
        assert!(tall(&floor) * 2 < tall(&verge) && floor.len() * 2 < verge.len(), "{} {}", floor.len(), verge.len());
        assert!((0.2..0.25).contains(&mean(&floor)), "{}", mean(&floor));
        assert!((0.4..0.6).contains(&mean(&rank)), "{}", mean(&rank));
        // Grazed and mown: nothing over the short edge's height (the grazed fringe only).
        for kind in [Kind::Grazed, Kind::Mown] {
            assert!(tufts(Side::of(kind)).iter().all(|t| t.height <= SHORT_EDGE.2 + 1e-9), "{kind:?}");
        }
        // Every tuft within the first 0.3 m is short; a hand height stands there too.
        for t in verge.iter().chain(&rank) {
            assert!(t.position[1].abs() - 3. > SHORT_EDGE.0 || t.height <= SHORT_EDGE.2 + 1e-9, "{t:?}");
        }
        let hand = tufts(Side { kind: Kind::Verge, hand: true, height: Some(0.5), floor: None });
        assert!(hand.iter().all(|t| t.height <= 0.5 * 1.15 + 1e-9 && t.height >= 0.5 * 0.6 - 1e-9));
        assert!(hand.iter().any(|t| t.position[1].abs() - 3. < SHORT_EDGE.0 && t.height > 0.25));
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(
            near(edge_height(0.5, 0.2), 0.1) && near(edge_height(0.5, 0.55), 0.3) && near(edge_height(0.5, 1.), 0.5)
        );
    }

    #[test]
    fn a_photo_atlas_takes_the_drawn_or_the_meadows_colour_and_clear_corners() {
        let dir = std::env::temp_dir().join(format!("tuft-cards-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A bright green clump: a solid triangle standing on the bottom edge, 512 px.
        let side = 2 * VIEW as usize;
        let mut rgba = vec![0u8; side * side * 4];
        for y in side / 4..side {
            let half = (y - side / 4) / 3;
            for x in side / 2 - half..side / 2 + half {
                rgba[(y * side + x) * 4..][..4].copy_from_slice(&[60, 200, 40, 255]);
            }
        }
        for card in 0..CARDS {
            let file = std::fs::File::create(dir.join(format!("grass-{card}.png"))).unwrap();
            let mut encoder = png::Encoder::new(file, side as u32, side as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
        let atlas_ = photo_atlas(&dir, "grass", None).unwrap();
        assert_eq!((atlas_.0, atlas_.1), (VIEW * CARDS as u32, VIEW));
        assert_eq!(atlas_.2[3], 0, "the top corner is clear");
        let (got, want) = (mean_colour(&atlas_), mean_colour(&atlas("grass", None)));
        for i in 0..3 {
            assert!((got[i] - want[i]).abs() < 2., "{got:?} {want:?}");
        }
        // With the materials the green tufts take the meadow's mean colour.
        let greens = [[40., 60., 20.], [60., 80., 30.], [80., 100., 40.]];
        let got = mean_colour(&photo_atlas(&dir, "grass", Some(&greens)).unwrap());
        for (i, want) in [60., 80., 30.].into_iter().enumerate() {
            assert!((got[i] - want).abs() < 2., "{got:?}");
        }
        let straw = photo_target("straw", Some(&greens));
        let luma = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        assert!((luma(straw) - luma([60., 80., 30.])).abs() < 1. && straw[2] < straw[0] && straw[2] < straw[1]);
        assert!(photo_atlas(&dir, "straw", None).is_err(), "a missing card is an error");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strips_stand_in_rows_outside_the_edge_and_skip_gutters() {
        let mut stations: Vec<Station> = (0..800)
            .map(|i| Station { centre: [i as f64 * 0.5, 0.], normal: [0., 1.], left: 3., right: 3., paint: [true; 2] })
            .collect();
        for st in &mut stations[200..400] {
            st.paint[0] = false;
        }
        let ground = |_: f64, _: f64| Some(0.);
        let open = |_: f64, _: f64| false;
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let cx = Context {
            ground: &ground,
            blocked: &open,
            clear: &clear,
            sward: &|_, _| crate::sward::Side::of(crate::sward::Kind::Verge),
            shaded: &open,
            photo: false,
            dense: false,
            lean: true,
            bridge: &|_, _| false,
        };
        let strips = strips(&stations, &cx);
        assert!(strips.len() > 100, "{}", strips.len());
        for s in &strips {
            let off = s.position[1].abs();
            assert!((3.5 - 1e-9..=5.9 + 1e-9).contains(&off), "{off}");
            assert!(s.length > 0.8 && s.length < 4.2 && s.height >= 0.22);
            // The left side (positive normal) has none along the gutter's arc 100-200 m.
            assert!(!(s.position[1] > 0. && (101.0..199.0).contains(&s.position[0])), "{:?}", s.position);
        }
        // One card, two triangles, along the road.
        let placed = strip_placed(&strips[0]);
        let proto = strip_prototype(placed.model, None);
        let tris = rbr_btb_writer::trees::card_triangles(&placed, &proto);
        assert_eq!(tris.len(), 2);
    }
}
