//! Trees for any front end: a tree is a mesh in the unit space `x, z` in -1..1 and `y` up, given as parts
//! ([`SourcePart`]), placed by position, size, width and turn ([`Placed`]). Each tree within the draw corridor is drawn as
//! [`CARDS`] crossed vertical cards, each the tree rendered from one side ([`bake`]), and out to [`model_range`] as the
//! mesh itself, instanced: one `.xform` of placements for each model and one object for each of its parts ([`write`]).
use crate::assembly::{self, Builder};
use crate::bank::TextureZip;
use crate::control::Control;
use crate::corridor::Corridor;
use crate::geometry::{bounds, lod_padding, scenery_tile, Triangle};
use crate::materials;
use crate::objects::Objects;
use rbr_image::Image;
use std::collections::BTreeMap;

/// Vertical cards drawn for each tree, at equal angles about its axis.
pub const CARDS: usize = 4;
/// Side of a card's picture, texels; the cards sit side by side in one texture.
pub const VIEW: u32 = 256;
/// How a tree's cards are baked: the side of a view and whether [`relief`] shades it. [`CardStyle::DEFAULT`] is what
/// [`prototype`] makes; a caller that wants finer cards asks with [`prototype_styled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardStyle {
    pub view: u32,
    pub relief: bool,
    /// Texels a view is high where a tree is taller than wide: its width follows the card's shape (at most `view`), so a
    /// spruce gets as many texels a metre up as across; 0 keeps the view square.
    pub tall: u32,
}
impl CardStyle {
    pub const DEFAULT: Self = Self { view: VIEW, relief: false, tall: 0 };
}

/// The picture is rendered this many times as large across and averaged down.
pub const SUPERSAMPLE: u32 = 2;

/// The least and most metres from a tree within which it is drawn as its whole mesh, the cards beyond: the range at
/// which its card is as fine as the screen ([`card_range`]) within these. Full models are 3 to 10 k triangles a tree.
pub const TREE_MODEL_RANGE: (f64, f64) = (40., 100.);

/// The distance from which a tree's card, `view` texels across its width, is no coarser than the screen: 1080 pixels over
/// a 60 degree view are 935 pixels a metre at 1 m, and a card has `view / span` texels a metre.
pub fn card_range(span: f64, view: u32) -> f64 {
    935. * span / f64::from(view)
}

/// The metres from `proto` within which it is drawn as its mesh ([`card_range`] within `range`); 0 for a cards-only
/// tree ([`Prototype::cards_only`]), whose cards are drawn from the start.
pub fn model_range_in(proto: &Prototype, range: (f64, f64)) -> f64 {
    if proto.cards_only() {
        return 0.;
    }
    card_range(proto.span, proto.atlas.0 / card_count(proto) as u32).clamp(range.0, range.1).round()
}

/// The metres from `proto` within which it is drawn as its mesh ([`card_range`] within [`TREE_MODEL_RANGE`]); 0 for a
/// cards-only tree ([`Prototype::cards_only`]), whose cards are drawn from the start.
pub fn model_range(proto: &Prototype) -> f64 {
    model_range_in(proto, TREE_MODEL_RANGE)
}

/// One draw of a tree's mesh, in the unit space (`x, z` in -1..1, `y` up), with its textures.
#[derive(Debug, Clone)]
pub struct SourcePart {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u16>,
    /// The colour; a part without one is drawn a leaf green.
    pub albedo: Option<Image>,
    /// A map whose alpha is the cut-out where the albedo has none (Roure's pines keep theirs in the normal map).
    pub cut: Option<Image>,
}

/// A tree's cards: the picture, the box of its geometry and its size.
#[derive(Debug, Clone)]
pub struct Prototype {
    /// [`CARDS`] views side by side, each [`VIEW`] square.
    pub atlas: Image,
    /// Half width of the card in the unit mesh, and its lowest and highest points.
    pub radius: f32,
    pub low: f32,
    pub high: f32,
    /// Metres of a unit of the mesh across and up, at a `size` of 1.
    pub width: f64,
    pub height: f64,
    /// The tree's width in metres at a `size` of 1.
    pub span: f64,
    /// The mesh itself, one model for each of its parts; none for a cards-only tree.
    pub parts: Vec<ModelPart>,
    /// What only a banded tree ([`write_banded`]) carries; [`Lod::default`] for the rest.
    pub lod: Lod,
}

/// The extras of a tree drawn in distance bands ([`write_banded`]): the track-maker's opt-in, never set by the converters.
#[derive(Debug, Clone, Default)]
pub struct Lod {
    /// Views in the atlas, side by side; 0 reads it off the atlas's shape ([`card_count`]).
    pub cards: usize,
    /// A reduced mesh drawn between [`Bands::full`] and [`Bands::reduced`]; none draws the cards from `full`.
    pub reduced: Vec<ModelPart>,
    /// The metres the whole mesh is drawn to, its cards beyond (a shrub's own range): 0 takes [`Bands::full`].
    pub mesh_range: f64,
}

/// Where a banded tree changes its drawing, metres from the tree: the whole mesh to `full`, its reduced mesh to
/// `reduced`, the cards beyond (a tree with no mesh, [`Prototype::cards_only`], has its cards from 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bands {
    pub full: f64,
    pub reduced: f64,
    /// From this many metres the cards of every model are drawn from one atlas of them all at half size ([`packed`]), one
    /// object for each tile; 0 draws each model's own to the far distance. A material for each model and tile made the far
    /// cards most of a frame's draws (TM_chevron at 1 km: 3200 of 4800, 4.5 of the CPU's 9.6 ms a frame).
    pub packed: f64,
}

impl Prototype {
    /// Whether the tree is drawn as its cards alone ([`prototype_cards`]: no mesh to instance, as for meshes of millions
    /// of triangles).
    pub fn cards_only(&self) -> bool {
        self.parts.is_empty()
    }
}

/// One part of a tree's mesh, in the unit mesh's space (`x, z` in -1..1, `y` up), with its own texture.
#[derive(Debug, Clone)]
pub struct ModelPart {
    /// The albedo with the lighting's gain on it and the cut-out's alpha ([`Sampler::image`]).
    pub texture: Image,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u16>,
}

/// One placed tree, in the stage's frame: `x` east, `y` north, `z` up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed<'a> {
    /// Which model: the key [`write`]'s loader is asked for.
    pub model: &'a str,
    pub position: [f64; 3],
    /// Multiplies the tree's metres.
    pub size: f64,
    /// Multiplies its width only.
    pub width: f64,
    /// Turn about the vertical, radians: the first card lies along `(cos, -sin)` of it in `x, y`.
    pub angle: f64,
}

/// A part's texture lookup: its colour, with the alpha of the albedo or, where that has none, of the cut-out map.
pub struct Sampler {
    albedo: Image,
    cut: Option<Image>,
}
impl Sampler {
    pub fn new(part: &SourcePart) -> Self {
        let albedo = part.albedo.clone().unwrap_or((1, 1, vec![90, 110, 60, 255]));
        let opaque = albedo.2.chunks_exact(4).all(|t| t[3] == 255);
        let cut = part.cut.clone().filter(|n| opaque && n.2.chunks_exact(4).any(|t| t[3] < 128));
        Self { albedo, cut }
    }
    fn texel(image: &Image, uv: [f32; 2]) -> [u8; 4] {
        let wrap = |v: f32| v - v.floor();
        let x = ((wrap(uv[0]) * image.0 as f32) as usize).min(image.0 as usize - 1);
        let y = ((wrap(uv[1]) * image.1 as f32) as usize).min(image.1 as usize - 1);
        let at = (y * image.0 as usize + x) * 4;
        [image.2[at], image.2[at + 1], image.2[at + 2], image.2[at + 3]]
    }
    /// Whether the part has a cut-out (alpha in its albedo or in its cut-out map).
    pub fn cut_out(&self) -> bool {
        self.cut.is_some() || self.albedo.2.chunks_exact(4).any(|t| t[3] != 255)
    }
    /// The albedo as [`render`] draws it: `brightness` on the colour, the cut-out in the alpha.
    fn image(&self, brightness: f32) -> Image {
        let (width, height, texels) = &self.albedo;
        let mut rgba = texels.clone();
        for (at, t) in rgba.chunks_exact_mut(4).enumerate() {
            if let Some(cut) = &self.cut {
                let (x, y) = ((at % *width as usize) as f32, (at / *width as usize) as f32);
                t[3] = Self::texel(cut, [(x + 0.5) / *width as f32, (y + 0.5) / *height as f32])[3];
            }
            (0..3).for_each(|k| t[k] = (f32::from(t[k]) * brightness).min(255.) as u8);
        }
        (*width, *height, rgba)
    }
    fn sample(&self, uv: [f32; 2]) -> [u8; 4] {
        let mut t = Self::texel(&self.albedo, uv);
        if let Some(cut) = &self.cut {
            t[3] = Self::texel(cut, uv)[3];
        }
        t
    }
}

/// Renders `parts` from the side `azimuth` radians about the vertical: orthographic, over `-radius..radius` across and
/// `low..high` up, the nearest texel at or over half alpha. `size` square, RGBA with coverage in alpha.
pub fn render(
    parts: &[(&SourcePart, &Sampler)],
    azimuth: f32,
    extent: (f32, f32, f32),
    brightness: f32,
    size: u32,
) -> Vec<[u8; 4]> {
    render_depth(parts, azimuth, extent, brightness, size).0
}

/// [`render`] with the depth of each texel too, towards the viewer in the unit mesh (negative infinity where empty).
pub fn render_depth(
    parts: &[(&SourcePart, &Sampler)],
    azimuth: f32,
    extent: (f32, f32, f32),
    brightness: f32,
    size: u32,
) -> (Vec<[u8; 4]>, Vec<f32>) {
    render_depth_rect(parts, azimuth, extent, brightness, (size, size))
}

/// [`render_depth`] into a picture `width` by `height` texels.
pub fn render_depth_rect(
    parts: &[(&SourcePart, &Sampler)],
    azimuth: f32,
    (radius, low, high): (f32, f32, f32),
    brightness: f32,
    (width, height): (u32, u32),
) -> (Vec<[u8; 4]>, Vec<f32>) {
    let (n, m) = (width as usize, height as usize);
    let (c, s) = (azimuth.cos(), azimuth.sin());
    let mut depth = vec![f32::NEG_INFINITY; n * m];
    let mut colour = vec![[0u8; 4]; n * m];
    for (part, sampler) in parts {
        // Pixel position, depth towards the viewer and UV of each vertex.
        let project: Vec<_> = part
            .positions
            .iter()
            .zip(&part.uvs)
            .map(|(p, uv)| {
                let x = (p[0] * c + p[2] * s + radius) / (2. * radius) * n as f32;
                let y = (high - p[1]) / (high - low) * m as f32;
                (x, y, -p[0] * s + p[2] * c, *uv)
            })
            .collect();
        for tri in part.indices.chunks_exact(3) {
            let [a, b, d] = [tri[0], tri[1], tri[2]].map(|i| project[i as usize]);
            let area = (b.0 - a.0) * (d.1 - a.1) - (b.1 - a.1) * (d.0 - a.0);
            if area.abs() < 1e-9 {
                continue;
            }
            let lo = |f: fn(f32, f32) -> f32, k: usize| {
                let v = |p: &(f32, f32, f32, [f32; 2])| if k == 0 { p.0 } else { p.1 };
                f(f(v(&a), v(&b)), v(&d))
            };
            let (x0, x1) =
                ((lo(f32::min, 0).floor().max(0.)) as usize, (lo(f32::max, 0).ceil().max(0.) as usize).min(n));
            let (y0, y1) =
                ((lo(f32::min, 1).floor().max(0.)) as usize, (lo(f32::max, 1).ceil().max(0.) as usize).min(m));
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.0 - px) * (d.1 - py) - (b.1 - py) * (d.0 - px)) / area;
                    let w1 = ((d.0 - px) * (a.1 - py) - (d.1 - py) * (a.0 - px)) / area;
                    let w2 = 1. - w0 - w1;
                    if w0 < 0. || w1 < 0. || w2 < 0. {
                        continue;
                    }
                    let z = w0 * a.2 + w1 * b.2 + w2 * d.2;
                    if z <= depth[y * n + x] {
                        continue;
                    }
                    let uv = [0, 1].map(|k| w0 * a.3[k] + w1 * b.3[k] + w2 * d.3[k]);
                    let texel = sampler.sample(uv);
                    if texel[3] >= 128 {
                        depth[y * n + x] = z;
                        let [r, g, b] = [0, 1, 2].map(|k| (f32::from(texel[k]) * brightness).min(255.) as u8);
                        colour[y * n + x] = [r, g, b, 255];
                    }
                }
            }
        }
    }
    (colour, depth)
}

/// Mean of `v` over the covered texels (`cover` 1) within `r` texels either way, the sums of `v` and of `cover` taken
/// along rows then columns with running totals.
fn box_mean(v: &[f32], cover: &[f32], (w, h): (usize, usize), r: usize) -> Vec<f32> {
    let pass = |a: &[f32], b: &[f32], across: bool| {
        let (mut oa, mut ob) = (vec![0f32; w * h], vec![0f32; w * h]);
        let (lines, n) = if across { (h, w) } else { (w, h) };
        for line in 0..lines {
            let at = |i: usize| if across { line * w + i } else { i * w + line };
            let (mut sa, mut sb) = (0f32, 0f32);
            for i in 0..n + r {
                if i < n {
                    sa += a[at(i)];
                    sb += b[at(i)];
                }
                if i > 2 * r {
                    sa -= a[at(i - 2 * r - 1)];
                    sb -= b[at(i - 2 * r - 1)];
                }
                if i >= r {
                    oa[at(i - r)] = sa;
                    ob[at(i - r)] = sb;
                }
            }
        }
        (oa, ob)
    };
    let weighted: Vec<f32> = v.iter().zip(cover).map(|(v, c)| v * c).collect();
    let (a, b) = pass(&weighted, cover, true);
    let (a, b) = pass(&a, &b, false);
    a.iter().zip(&b).map(|(a, b)| if *b > 0. { a / b } else { 0. }).collect()
}

/// Light and shade inside the crown for a view of `size` texels across `2 * radius` of the unit mesh: a texel is darker
/// the further it sits behind the foliage around it (the inside of the crown, the gaps between clusters) and lighter at
/// the rim and on what stands out, at two scales (clusters, leaves). The shading is scaled so the view's mean colour is
/// what it was: the colour grade does not move.
pub fn relief(colour: &mut [[u8; 4]], depth: &[f32], size: u32, radius: f32) {
    relief_rect(colour, depth, (size, size), radius);
}

/// [`relief`] for a picture `width` by `height` texels, `2 * radius` of the unit mesh across: the scales follow the width.
pub fn relief_rect(colour: &mut [[u8; 4]], depth: &[f32], (width, height): (u32, u32), radius: f32) {
    let (n, dims) = (width as usize, (width as usize, height as usize));
    let cover: Vec<f32> = colour.iter().map(|t| f32::from(t[3] != 0)).collect();
    let z: Vec<f32> = depth.iter().map(|d| if d.is_finite() { *d } else { 0. }).collect();
    // Texels across the radius: how deep a hollow is, at most, in the picture's units.
    let reach = n as f32 / 2.;
    let scales = [(n / 40, 0.4), (n / 128, 0.25)];
    let mut shade = vec![1f32; colour.len()];
    for (r, weight) in scales {
        let around = box_mean(&z, &cover, dims, r.max(1));
        let covered_share = box_mean(&cover, &vec![1.; colour.len()], dims, r.max(1));
        for i in 0..colour.len() {
            if cover[i] > 0. {
                let hollow = ((around[i] - z[i]) * reach / radius / r.max(1) as f32).clamp(-1., 1.);
                // Edge texels, with empty sky around, are lit.
                shade[i] += weight * (-hollow.max(0.) + 0.5 * (1. - covered_share[i]).powi(2));
            }
        }
    }
    let (mut sum, mut count) = (0f64, 0f64);
    for (s, c) in shade.iter().zip(&cover) {
        sum += f64::from(*s * c);
        count += f64::from(*c);
    }
    let norm = (count / sum.max(1e-9)) as f32;
    for (t, s) in colour.iter_mut().zip(&shade) {
        if t[3] != 0 {
            (0..3).for_each(|k| t[k] = (f32::from(t[k]) * s * norm).min(255.) as u8);
        }
    }
}

/// The atlas of [`CARDS`] views of `parts`, [`VIEW`] square each, with the colour of empty texels the tree's mean so a
/// mipmapped edge does not darken. `extent` is the box's `(radius, low, high)`.
pub fn bake(parts: &[SourcePart], extent: (f32, f32, f32), brightness: f32) -> Image {
    bake_styled(parts, extent, brightness, CardStyle::DEFAULT)
}

/// [`bake`] at `style`'s view size, shaded by [`relief`] when it asks.
pub fn bake_styled(parts: &[SourcePart], extent: (f32, f32, f32), brightness: f32, style: CardStyle) -> Image {
    bake_rect(parts, extent, brightness, style, (style.view, style.view))
}

/// [`bake_styled`] with views `side.0` by `side.1` texels.
fn bake_rect(
    parts: &[SourcePart],
    extent: (f32, f32, f32),
    brightness: f32,
    style: CardStyle,
    (side, rows): (u32, u32),
) -> Image {
    let samplers: Vec<_> = parts.iter().map(|p| (p, Sampler::new(p))).collect();
    let samplers: Vec<_> = samplers.iter().map(|(p, s)| (*p, s)).collect();
    let (width, size) = (side * CARDS as u32, (side * SUPERSAMPLE, rows * SUPERSAMPLE));
    let mut rgba = vec![0u8; (width * rows * 4) as usize];
    let (mut sum, mut covered) = ([0u64; 3], 0u64);
    for view in 0..CARDS {
        let azimuth = std::f32::consts::PI * view as f32 / CARDS as f32;
        let (mut big, depth) = render_depth_rect(&samplers, azimuth, extent, brightness, size);
        if style.relief {
            relief_rect(&mut big, &depth, size, extent.0);
        }
        for y in 0..rows {
            for x in 0..side {
                let (mut rgb, mut count) = ([0u32; 3], 0u32);
                for (dy, dx) in (0..SUPERSAMPLE).flat_map(|dy| (0..SUPERSAMPLE).map(move |dx| (dy, dx))) {
                    let t = big[((y * SUPERSAMPLE + dy) * size.0 + x * SUPERSAMPLE + dx) as usize];
                    if t[3] != 0 {
                        count += 1;
                        (0..3).for_each(|k| rgb[k] += u32::from(t[k]));
                    }
                }
                if count == 0 {
                    continue;
                }
                let at = ((y * width + view as u32 * side + x) * 4) as usize;
                (0..3).for_each(|k| {
                    rgba[at + k] = (rgb[k] / count) as u8;
                    sum[k] += u64::from(rgba[at + k]);
                });
                rgba[at + 3] = (count * 255 / (SUPERSAMPLE * SUPERSAMPLE)) as u8;
                covered += 1;
            }
        }
    }
    let mean = sum.map(|s| (s / covered.max(1)) as u8);
    for t in rgba.chunks_exact_mut(4).filter(|t| t[3] == 0) {
        t[..3].copy_from_slice(&mean);
    }
    (width, rows, rgba)
}

/// The cards and models of a tree of `parts`, `width` by `height` metres at a `size` of 1, its textures lit by
/// `brightness` (relative to a gain of 0.3). `None` where the mesh has no extent.
pub fn prototype(parts: &[SourcePart], width: f64, height: f64, brightness: f32) -> Option<Prototype> {
    make(parts, width, height, brightness, true, CardStyle::DEFAULT)
}

/// [`prototype`] without the mesh: the tree is drawn as its cards at every distance ([`Prototype::cards_only`]).
pub fn prototype_cards(parts: &[SourcePart], width: f64, height: f64, brightness: f32) -> Option<Prototype> {
    make(parts, width, height, brightness, false, CardStyle::DEFAULT)
}

/// [`prototype`] (`with_model`) or [`prototype_cards`] baked at `style`.
pub fn prototype_styled(
    parts: &[SourcePart],
    width: f64,
    height: f64,
    brightness: f32,
    with_model: bool,
    style: CardStyle,
) -> Option<Prototype> {
    make(parts, width, height, brightness, with_model, style)
}

fn make(
    parts: &[SourcePart],
    width: f64,
    height: f64,
    brightness: f32,
    with_model: bool,
    style: CardStyle,
) -> Option<Prototype> {
    let points = parts.iter().flat_map(|p| p.positions.iter());
    let (mut radius, mut low, mut high, mut x, mut z) =
        (0f32, f32::MAX, f32::MIN, [f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in points {
        radius = radius.max(p[0].abs()).max(p[2].abs());
        (low, high) = (low.min(p[1]), high.max(p[1]));
        (x, z) = ([x[0].min(p[0]), x[1].max(p[0])], [z[0].min(p[2]), z[1].max(p[2])]);
    }
    if !(radius > 0. && high > low) {
        return None;
    }
    // The card is `2 * radius` unit-mesh widths across and the whole height up.
    let across = f64::from((x[1] - x[0]).max(z[1] - z[0]));
    let card = (2. * f64::from(radius) * width / across, height);
    let views = if style.tall > 0 && card.1 > card.0 {
        let mut wide = ((f64::from(style.tall) * card.0 / card.1 / 8.).round() as u32 * 8).clamp(8, style.view);
        // An atlas one or two views wide and square reads as a single card or a pair ([`card_count`]).
        let atlas = wide * CARDS as u32;
        if atlas.is_multiple_of(style.tall) && [1, 2].contains(&(atlas / style.tall)) {
            wide += 8;
        }
        (wide, style.tall)
    } else {
        (style.view, style.view)
    };
    let atlas = bake_rect(parts, (radius, low, high), brightness, style, views);
    let model = parts
        .iter()
        .filter(|_| with_model)
        .map(|p| ModelPart {
            texture: Sampler::new(p).image(brightness),
            positions: p.positions.clone(),
            normals: p.normals.clone(),
            uvs: p.uvs.clone(),
            indices: p.indices.clone(),
        })
        .collect();
    // `width` and `height` are the tree's box: the mesh's is the box of its points.
    Some(Prototype {
        atlas,
        radius,
        low,
        high,
        width: width / across,
        height: height / f64::from(high - low),
        span: width,
        parts: model,
        lod: Lod::default(),
    })
}

/// The cards a prototype is drawn with: [`CARDS`], a crossed pair where its atlas is two square views side by side
/// (small plants, drawn cheaper), or one card (2 triangles) where the atlas is a single square view (a strip of low
/// growth along a verge, stretched across a long card).
pub fn card_count(proto: &Prototype) -> usize {
    if proto.lod.cards > 0 {
        proto.lod.cards
    } else if proto.atlas.1 > 0 && proto.atlas.0 == proto.atlas.1 {
        1
    } else if proto.atlas.1 > 0 && proto.atlas.0 == 2 * proto.atlas.1 {
        2
    } else {
        CARDS
    }
}

/// The crossed cards of `tree` ([`CARDS`] of them, or a pair, two triangles each) as triangles in the world frame.
/// Vertices an object of packed cards holds at most (under the 16-bit index limit).
const PACKED_VERTICES: usize = 60_000;
/// Width of the packed atlas, texels, and the clear gutter about each picture in it.
const PACKED_WIDTH: usize = 4096;
const PACKED_GUTTER: usize = 4;

/// `atlases` at half their size side by side in rows of one picture ([`Bands::packed`]); each one's `[u0, v0, du, dv]`.
fn packed(atlases: &[&Image]) -> (Image, Vec<[f32; 4]>) {
    let halves: Vec<Image> = atlases.iter().map(|a| halved(a)).collect();
    // Rows of the pictures in their order, each as high as its highest.
    let (mut at, mut rows, mut x, mut row_top, mut row_h) = (Vec::new(), 0usize, 0usize, 0usize, 0usize);
    for (w, h, _) in &halves {
        let (cw, ch) = (*w as usize + 2 * PACKED_GUTTER, *h as usize + 2 * PACKED_GUTTER);
        if x + cw > PACKED_WIDTH && x > 0 {
            (row_top, x, row_h) = (row_top + row_h, 0, 0);
        }
        at.push((x + PACKED_GUTTER, row_top + PACKED_GUTTER));
        (x, row_h) = (x + cw, row_h.max(ch));
        rows = row_top + row_h;
    }
    let (w, h) = (PACKED_WIDTH, rows.max(1).next_power_of_two());
    let mut rgba = vec![0u8; w * h * 4];
    let mut rects = Vec::new();
    for ((pw, ph, src), &(ox, oy)) in halves.iter().zip(&at) {
        let (pw, ph) = (*pw as usize, *ph as usize);
        // The gutter repeats the edge texels' colour, clear: the mip levels blend no other picture's colour in.
        for y in 0..ph + 2 * PACKED_GUTTER {
            for x in 0..pw + 2 * PACKED_GUTTER {
                let (sx, sy) =
                    (x.saturating_sub(PACKED_GUTTER).min(pw - 1), y.saturating_sub(PACKED_GUTTER).min(ph - 1));
                let inside = (PACKED_GUTTER..PACKED_GUTTER + pw).contains(&x)
                    && (PACKED_GUTTER..PACKED_GUTTER + ph).contains(&y);
                let (s, d) = ((sy * pw + sx) * 4, ((oy - PACKED_GUTTER + y) * w + ox - PACKED_GUTTER + x) * 4);
                rgba[d..d + 3].copy_from_slice(&src[s..s + 3]);
                rgba[d + 3] = if inside { src[s + 3] } else { 0 };
            }
        }
        rects.push([ox as f32 / w as f32, oy as f32 / h as f32, pw as f32 / w as f32, ph as f32 / h as f32]);
    }
    ((w as u32, h as u32, rgba), rects)
}

/// `(w, h, rgba)` at half its size: the colour weighted by alpha (a clear block keeps its plain mean, the colour the
/// picture spreads into its clear texels), the alpha the mean.
fn halved((w, h, rgba): &Image) -> Image {
    let (w, h) = (*w as usize, *h as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let (mut weighted, mut plain, mut alpha) = ([0f32; 3], [0f32; 3], 0f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((2 * y + dy).min(h - 1) * w + (2 * x + dx).min(w - 1)) * 4;
                let a = f32::from(rgba[i + 3]);
                for k in 0..3 {
                    weighted[k] += f32::from(rgba[i + k]) * a;
                    plain[k] += f32::from(rgba[i + k]);
                }
                alpha += a;
            }
            let o = (y * nw + x) * 4;
            for k in 0..3 {
                out[o + k] = if alpha > 0. { weighted[k] / alpha } else { plain[k] / 4. }.round() as u8;
            }
            out[o + 3] = (alpha / 4.).round() as u8;
        }
    }
    (nw as u32, nh as u32, out)
}

pub fn card_triangles(tree: &Placed, proto: &Prototype) -> Vec<Triangle> {
    let [x, y, height] = tree.position;
    let metres = tree.size * proto.height;
    let half = f64::from(proto.radius) * proto.width * tree.size * tree.width;
    let (low, high) = (height + f64::from(proto.low) * metres, height + f64::from(proto.high) * metres);
    let mut out = Vec::new();
    let cards = card_count(proto);
    for card in 0..cards {
        let turn = tree.angle + std::f64::consts::PI * card as f64 / cards as f64;
        let (dx, dy) = (turn.cos() * half, turn.sin() * half);
        let (u0, u1) = (card as f32 / cards as f32, (card + 1) as f32 / cards as f32);
        let corner = |side: f64, z: f64, u: f32, v: f32| ([x + side * dx, y - side * dy, z], [u, v]);
        let [a, b, c, d] =
            [corner(-1., low, u0, 1.), corner(1., low, u1, 1.), corner(1., high, u1, 0.), corner(-1., high, u0, 0.)];
        for [p, q, r] in [[a, b, c], [a, c, d]] {
            let up = [0., 0., 1.];
            out.push(Triangle { pos: [p.0, q.0, r.0], uv: [p.1, q.1, r.1], normal: [up; 3], material: None });
        }
    }
    out
}

/// The part's mesh in metres at a `size` of 1, in the frame of the stage's meshes: the card's `x, z` across and `y` up
/// are `proto.width` and `proto.height` metres to the unit mesh (see [`tree_placement`]).
pub fn model_part(proto: &Prototype, part: &ModelPart) -> Builder {
    let mut builder = Builder::default();
    let world =
        |p: [f32; 3]| [f64::from(p[0]) * proto.width, -f64::from(p[2]) * proto.width, f64::from(p[1]) * proto.height];
    for face in part.indices.chunks_exact(3) {
        // The winding is reversed as the KN5 meshes' is.
        let at = [face[0], face[2], face[1]].map(|i| i as usize);
        let t = Triangle {
            pos: at.map(|i| world(part.positions[i])),
            uv: at.map(|i| part.uvs[i]),
            normal: at.map(|i| {
                let n = part.normals[i];
                [n[0], -n[2], n[1]]
            }),
            material: None,
        };
        builder.add(&t, None, [0.; 2], true);
    }
    builder
}

/// `tree`'s `.xform` matrix for [`model_part`]'s meshes: size, width and turn about the vertical, and its position
/// less the stage's `origin`, as the cards of [`card_triangles`] are placed.
pub fn tree_placement(tree: &Placed, origin: [f64; 2]) -> [f32; 16] {
    let (across, up) = (tree.size * tree.width, tree.size);
    let (sin, cos) = tree.angle.sin_cos();
    let [x, y, height] = tree.position;
    [
        across * cos,
        0.,
        -across * sin,
        0.,
        0.,
        up,
        0.,
        0.,
        across * sin,
        0.,
        across * cos,
        0.,
        x - origin[0],
        height,
        y - origin[1],
        1.,
    ]
    .map(|v| v as f32)
}

/// Where [`write`] puts what it makes.
pub struct Output<'a> {
    pub objects: &'a mut Objects,
    pub textures: &'a mut TextureZip,
    /// The `materials.ini` text, and the section names for `materials.ini`'s list.
    pub materials: &'a mut String,
    pub names: &'a mut Vec<String>,
}

/// What [`write`] drew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// Trees placed, within the corridor and with a model that loaded.
    pub placed: usize,
    /// Card triangles written.
    pub card_triangles: usize,
    /// Model triangles written (once for each model).
    pub model_triangles: usize,
    /// Reduced-mesh triangles written (once for each model; only [`write_banded`] makes them).
    pub reduced_triangles: usize,
}

/// The trees of `trees` inside the draw corridor `draw`: each is the crossed cards of its model's [`Prototype`] (from
/// the range out) and its whole mesh drawn instanced, one `.xform` of placements for each model and one object for each
/// of its parts, out to that range. `load` makes a model's prototype from its key, once; a model it fails for is
/// reported to `control` and its trees are left out. Materials are named `<prefix>\tree_<n>` (cards) and
/// `<prefix>\tree_<n>_<part>`. `lod` is the far distance of the cards. `range` overrides [`TREE_MODEL_RANGE`]
/// (a track-maker opt-in for denser near models; the Assetto and DiRT converters keep [`write`]).
#[allow(clippy::too_many_arguments)]
pub fn write_with_range(
    trees: &[Placed],
    draw: &Corridor,
    origin: [f64; 2],
    lod: f64,
    prefix: &str,
    control: &Control,
    load: impl FnMut(&str) -> Result<Prototype, String>,
    out: Output,
    range: (f64, f64),
) -> Result<Written, String> {
    write_in(trees, draw, origin, lod, prefix, control, load, out, Distances::Range(range), &|_| true)
}

/// [`write_with_range`] with every tree that has a mesh drawn in [`Bands`]: the whole mesh, then its [`Lod::reduced`]
/// mesh, then its cards (the track-maker's opt-in). The cards drawn from 0 of a tree at a place `shades` says no to cast
/// into the sun's far layer only (`SunCascades=0`).
#[allow(clippy::too_many_arguments)]
pub fn write_banded(
    trees: &[Placed],
    draw: &Corridor,
    origin: [f64; 2],
    lod: f64,
    prefix: &str,
    control: &Control,
    load: impl FnMut(&str) -> Result<Prototype, String>,
    out: Output,
    bands: Bands,
    shades: &dyn Fn([f64; 3]) -> bool,
) -> Result<Written, String> {
    write_in(trees, draw, origin, lod, prefix, control, load, out, Distances::Banded(bands), shades)
}

/// How far each drawing of a tree reaches.
#[derive(Clone, Copy)]
enum Distances {
    /// The mesh to [`model_range_in`] within the range, its cards beyond.
    Range((f64, f64)),
    Banded(Bands),
}
impl Distances {
    /// The metres the whole mesh is drawn to.
    fn full(self, proto: &Prototype) -> f64 {
        match self {
            Self::Range(range) => model_range_in(proto, range),
            Self::Banded(_) if proto.cards_only() => 0.,
            Self::Banded(_) if proto.lod.mesh_range > 0. => proto.lod.mesh_range,
            Self::Banded(b) => b.full,
        }
    }
    /// The metres the cards start at.
    fn cards(self, proto: &Prototype) -> f64 {
        match self {
            Self::Banded(b) if !proto.cards_only() && !proto.lod.reduced.is_empty() => b.reduced,
            _ => self.full(proto),
        }
    }
    /// The metres the packed cards start at; none without [`Bands::packed`].
    fn packed(self) -> Option<f64> {
        match self {
            Self::Banded(b) if b.packed > 0. => Some(b.packed),
            _ => None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_in(
    trees: &[Placed],
    draw: &Corridor,
    origin: [f64; 2],
    lod: f64,
    prefix: &str,
    control: &Control,
    mut load: impl FnMut(&str) -> Result<Prototype, String>,
    out: Output,
    distances: Distances,
    shades: &dyn Fn([f64; 3]) -> bool,
) -> Result<Written, String> {
    let Output { objects, textures: bank, materials, names } = out;
    // Each model's cards and the material drawn with them, and its parts' materials; `None` for a model that cannot be
    // made.
    type Made = Option<(Prototype, String, Vec<String>, Vec<String>)>;
    let mut prototypes = BTreeMap::<&str, Made>::new();
    let mut builders = BTreeMap::<((i64, i64), String, bool), Builder>::new();
    let mut placements = BTreeMap::<&str, Vec<[f32; 16]>>::new();
    let mut far = Vec::new();
    let mut placed = 0;
    for tree in trees {
        if !draw.contains(&[tree.position]) {
            continue;
        }
        if !prototypes.contains_key(tree.model) {
            // The parts' textures move into their encoding: the copy kept here holds the geometry and the card atlas
            // only (the textures are not read again), so the whole set's textures are not held twice while writing.
            let made = load(tree.model).and_then(|mut p| {
                let (w, h, rgba) = p.atlas.clone();
                let texture = bank.put(rbr_image::encode(true, w, h, rgba), "dds")?;
                let name = format!("{prefix}\\tree_{}", prototypes.len());
                materials::section(materials, &name, &texture, true);
                names.push(name.clone());
                let mut parts = Vec::new();
                for (i, part) in p.parts.iter_mut().enumerate() {
                    let (w, h, rgba) = std::mem::take(&mut part.texture);
                    let texture = bank.put(rbr_image::encode(true, w, h, rgba), "dds")?;
                    let name = format!("{prefix}\\tree_{}_{i}", prototypes.len());
                    materials::section(materials, &name, &texture, true);
                    names.push(name.clone());
                    parts.push(name);
                }
                // The reduced mesh's textures are its own (its atlas tiles are fewer).
                let mut reduced = Vec::new();
                for (i, part) in p.lod.reduced.iter_mut().enumerate() {
                    let (w, h, rgba) = std::mem::take(&mut part.texture);
                    let texture = bank.put(rbr_image::encode(true, w, h, rgba), "dds")?;
                    let name = format!("{prefix}\\tree_{}_r{i}", prototypes.len());
                    materials::section(materials, &name, &texture, true);
                    names.push(name.clone());
                    reduced.push(name);
                }
                Ok((p, name, parts, reduced))
            });
            if let Err(e) = &made {
                control.say(&format!("tree {} is not drawn: {e}", tree.model));
            }
            prototypes.insert(tree.model, made.ok());
        }
        let Some((proto, material, ..)) = &prototypes[tree.model] else { continue };
        if distances.packed().is_none_or(|from| distances.cards(proto) < from) {
            let centre = Triangle { pos: [tree.position; 3], uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
            let key = (scenery_tile(&centre, origin), material.clone(), shades(tree.position));
            let builder = builders.entry(key).or_default();
            for t in card_triangles(tree, proto) {
                builder.add(&t, None, origin, true);
            }
        }
        if distances.packed().is_some() {
            far.push(tree);
        }
        placements.entry(tree.model).or_default().push(tree_placement(tree, origin));
        placed += 1;
    }
    // Banded, what a tree draws past its whole mesh (the reduced mesh, the cards) casts no sun shadow: at that distance the
    // cascades' texels are metres wide, and the woods' mid-distance foliage cost 0.7 of the shadows' 5.1 ms (s 7100-7300).
    let far_sun = if matches!(distances, Distances::Banded(_)) { "SunCascades=0\n" } else { "" };
    // The models: one object for each part of each tree file, all placed by the file's `.xform`.
    let (mut model_triangles, mut reduced_triangles) = (0, 0);
    for (n, (model, matrices)) in placements.iter().enumerate() {
        let Some((proto, _, parts, reduced_materials)) = &prototypes[model] else { continue };
        if proto.cards_only() {
            continue;
        }
        let xform = format!("tree_{n}");
        objects.put(
            &format!("Objects/{xform}.xform"),
            &matrices.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>(),
        )?;
        let entries = format!(
            "ReRbrInstanced=1\nLODIn=0\nLODOut={}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n",
            distances.full(proto)
        );
        let batch: Vec<_> = proto
            .parts
            .iter()
            .zip(parts)
            .map(|(part, material)| (model_part(proto, part), material.clone(), entries.clone()))
            .collect();
        model_triangles += batch.iter().map(|(b, ..)| b.triangles.len()).sum::<usize>();
        assembly::meshes(objects, batch, &xform)?;
        // The reduced mesh, from where the whole one ends to where the cards start, on the same placements, with its own
        // materials (its atlas tiles are fewer).
        if let Distances::Banded(b) = distances {
            let entries = format!(
                "ReRbrInstanced=1\nLODIn={}\nLODOut={}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n{far_sun}",
                b.full, b.reduced
            );
            let batch: Vec<_> = proto
                .lod
                .reduced
                .iter()
                .zip(reduced_materials)
                .map(|(part, material)| (model_part(proto, part), material.clone(), entries.clone()))
                .collect();
            reduced_triangles += batch.iter().map(|(b, ..)| b.triangles.len()).sum::<usize>();
            assembly::meshes(objects, batch, &xform)?;
        }
    }
    // Each model's cards start where its meshes end.
    let range_of: BTreeMap<&str, f64> = prototypes
        .values()
        .flatten()
        .map(|(proto, material, ..)| (material.as_str(), distances.cards(proto)))
        .collect();
    let builders: Vec<_> = builders
        .into_iter()
        .map(|((_, material, shade), b)| (range_of[material.as_str()] as f32, material, shade, b))
        .collect();
    // Each model's own cards end where the packed ones start.
    let own_to = distances.packed().unwrap_or(lod) as f32;
    let boxes: Vec<_> =
        builders.iter().map(|(range, _, _, b)| (bounds(b.positions()), (range.to_bits(), own_to.to_bits()))).collect();
    let mut cards = 0;
    let mut batch = Vec::new();
    for ((range, material, shade, b), pad) in builders.into_iter().zip(lod_padding(&boxes)) {
        cards += b.triangles.len();
        // A cards-only tree's cards start at 0 and stand for its mesh: they keep their shadow where they shade.
        let sun = if range > 0. || !shade { far_sun } else { "" };
        let entries = format!(
            "LODIn={}\nLODOut={}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n{sun}",
            (range - pad).max(0.),
            f64::from(own_to) + f64::from(pad)
        );
        batch.push((b, material, entries));
    }
    if let Some(from) = distances.packed().filter(|_| !far.is_empty()) {
        let made: Vec<(&str, &Prototype)> =
            prototypes.iter().filter_map(|(key, made)| made.as_ref().map(|(p, ..)| (*key, p))).collect();
        let (atlas, rects) = packed(&made.iter().map(|(_, p)| &p.atlas).collect::<Vec<_>>());
        let texture = bank.put(rbr_image::encode(true, atlas.0, atlas.1, atlas.2), "dds")?;
        let material = format!("{prefix}\\trees_packed");
        materials::section(materials, &material, &texture, true);
        names.push(material.clone());
        let rect_of: BTreeMap<&str, ([f32; 4], &Prototype)> =
            made.iter().zip(&rects).map(|((key, p), r)| (*key, (*r, *p))).collect();
        // A tile's trees from the same distance in objects under the 16-bit vertex limit.
        let mut tiles = BTreeMap::<((i64, i64), u64), Vec<Builder>>::new();
        for tree in far {
            let (rect, proto) = rect_of[tree.model];
            let start = distances.cards(proto).max(from);
            let centre = Triangle { pos: [tree.position; 3], uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
            let list = tiles.entry((scenery_tile(&centre, origin), start.to_bits())).or_default();
            if list.last().is_none_or(|b| b.positions().len() > PACKED_VERTICES) {
                list.push(Builder::default());
            }
            let builder = list.last_mut().expect("pushed");
            for mut t in card_triangles(tree, proto) {
                for uv in &mut t.uv {
                    *uv = [rect[0] + uv[0] * rect[2], rect[1] + uv[1] * rect[3]];
                }
                builder.add(&t, None, origin, true);
            }
        }
        let tiles: Vec<(f32, Builder)> = tiles
            .into_iter()
            .flat_map(|((_, start), list)| list.into_iter().map(move |b| (f64::from_bits(start) as f32, b)))
            .collect();
        let lod = lod as f32;
        let boxes: Vec<_> =
            tiles.iter().map(|(start, b)| (bounds(b.positions()), (start.to_bits(), lod.to_bits()))).collect();
        for ((start, b), pad) in tiles.into_iter().zip(lod_padding(&boxes)) {
            cards += b.triangles.len();
            let entries = format!(
                "LODIn={}\nLODOut={}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n{far_sun}",
                (start - pad).max(0.),
                f64::from(lod) + f64::from(pad)
            );
            batch.push((b, material.clone(), entries));
        }
    }
    assembly::meshes(objects, batch, "identity")?;
    Ok(Written { placed, card_triangles: cards, model_triangles, reduced_triangles })
}

/// [`write_with_range`] within [`TREE_MODEL_RANGE`]: the shared default, unchanged for the Assetto and DiRT converters.
#[allow(clippy::too_many_arguments)]
pub fn write(
    trees: &[Placed],
    draw: &Corridor,
    origin: [f64; 2],
    lod: f64,
    prefix: &str,
    control: &Control,
    load: impl FnMut(&str) -> Result<Prototype, String>,
    out: Output,
) -> Result<Written, String> {
    write_with_range(trees, draw, origin, lod, prefix, control, load, out, TREE_MODEL_RANGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meshs_card_is_drawn_where_the_geometry_is() {
        // A quad in the x-y plane over the left half of the box, opaque red.
        let part = SourcePart {
            positions: vec![[-1., 0., 0.], [0., 0., 0.], [0., 1., 0.], [-1., 1., 0.]],
            normals: vec![[0., 1., 0.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            albedo: Some((1, 1, vec![200, 10, 10, 255])),
            cut: None,
        };
        let (width, height, rgba) = bake(&[part], (1., 0., 1.), 1.);
        assert_eq!((width, height), (VIEW * CARDS as u32, VIEW));
        let at = |x: u32, y: u32| &rgba[((y * width + x) * 4) as usize..][..4];
        // The front view (azimuth 0) sees the quad on the left; the right is empty.
        assert_eq!(at(VIEW / 4, VIEW / 2), [200, 10, 10, 255]);
        assert_eq!(at(VIEW * 3 / 4, VIEW / 2)[3], 0);
    }

    #[test]
    fn a_finer_style_bakes_finer_cards_with_a_nearer_model_range() {
        let part = SourcePart {
            positions: vec![[-1., 0., 0.], [1., 0., 0.], [1., 1., 0.], [-1., 1., 0.]],
            normals: vec![[0., 1., 0.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            albedo: Some((1, 1, vec![200, 10, 10, 255])),
            cut: None,
        };
        let style = CardStyle { view: 2 * VIEW, relief: true, tall: 0 };
        let (default, fine) = (
            prototype(std::slice::from_ref(&part), 40., 20., 1.).unwrap(),
            prototype_styled(&[part], 40., 20., 1., true, style).unwrap(),
        );
        assert_eq!((default.atlas.0, default.atlas.1), (VIEW * CARDS as u32, VIEW));
        assert_eq!((fine.atlas.0, fine.atlas.1), (2 * VIEW * CARDS as u32, 2 * VIEW));
        assert_eq!((model_range(&default), model_range(&fine)), (100., 73.));
    }

    #[test]
    fn a_tall_style_bakes_a_tall_tree_into_views_of_its_own_shape() {
        // A 4 by 16 m box: views 72 texels wide (a quarter of the height, nudged off a square atlas); a wide box stays square.
        let part = |half: f32| SourcePart {
            positions: vec![[-half, 0., 0.], [half, 0., 0.], [half, 1., 0.], [-half, 1., 0.]],
            normals: vec![[0., 1., 0.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            albedo: Some((1, 1, vec![200, 10, 10, 255])),
            cut: None,
        };
        let style = CardStyle { view: 512, relief: true, tall: 256 };
        let slim = prototype_styled(&[part(1.)], 4., 16., 1., false, style).unwrap();
        assert_eq!((slim.atlas.0, slim.atlas.1), (72 * CARDS as u32, 256));
        let wide = prototype_styled(&[part(1.)], 16., 4., 1., false, style).unwrap();
        assert_eq!((wide.atlas.0, wide.atlas.1), (512 * CARDS as u32, 512));
        assert_eq!(slim.atlas.2.len(), (slim.atlas.0 * slim.atlas.1 * 4) as usize);
        assert_eq!(
            card_triangles(&Placed { model: "t", position: [0.; 3], size: 1., width: 1., angle: 0. }, &slim).len(),
            8
        );
    }

    #[test]
    fn an_atlas_of_two_square_views_is_a_crossed_pair() {
        let proto = |w| Prototype {
            atlas: (w, 256, Vec::new()),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: Vec::new(),
            lod: Lod::default(),
        };
        let tree = Placed { model: "t", position: [0.; 3], size: 1., width: 1., angle: 0. };
        assert_eq!(card_triangles(&tree, &proto(512)).len(), 4);
        assert_eq!(card_triangles(&tree, &proto(1024)).len(), 8);
    }

    #[test]
    fn a_cards_only_prototype_keeps_no_mesh_and_its_cards_start_at_zero() {
        let part = SourcePart {
            positions: vec![[-1., 0., 0.], [1., 0., 0.], [1., 1., 0.], [-1., 1., 0.]],
            normals: vec![[0., 0., 1.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            albedo: Some((1, 1, vec![10, 200, 10, 255])),
            cut: None,
        };
        let full = prototype(std::slice::from_ref(&part), 6., 9., 1.).unwrap();
        let cards = prototype_cards(&[part], 6., 9., 1.).unwrap();
        assert!(!full.cards_only() && model_range(&full) >= TREE_MODEL_RANGE.0);
        assert!(cards.cards_only() && model_range(&cards) == 0.);
        assert_eq!(
            (cards.width, cards.height, cards.span, cards.atlas.2),
            (full.width, full.height, full.span, full.atlas.2)
        );
    }

    #[test]
    fn a_placed_tree_model_is_the_model_where_its_cards_stand() {
        // A quad across the unit mesh's x-y plane, as wide as the card (`radius` 1) and as high.
        let part = ModelPart {
            texture: (1, 1, vec![255; 4]),
            positions: vec![[-1., 0., 0.], [1., 0., 0.], [1., 1., 0.], [-1., 1., 0.]],
            normals: vec![[0., 0., 1.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let proto = Prototype {
            atlas: (1, 1, vec![255; 4]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 2.5,
            height: 7.,
            span: 5.,
            parts: vec![part],
            lod: Lod::default(),
        };
        let tree = Placed { model: "a", position: [30., 41., 12.], size: 1.4, width: 0.8, angle: 0.7 };
        let origin = [-100., 50.];
        let m = tree_placement(&tree, origin);
        let model = model_part(&proto, &proto.parts[0]);
        assert_eq!(model.triangles.len(), 2);
        // The cards' first card is the quad: its corners, in the stage's frame, are the model's placed.
        let mut card = Builder::default();
        for t in card_triangles(&tree, &proto).iter().take(2) {
            card.add(t, None, origin, true);
        }
        let placed: Vec<[f32; 3]> = model.positions().iter().map(|&p| rbr_btb::scene::place_point(&m, p)).collect();
        assert_eq!(card.positions().len(), placed.len());
        for p in card.positions() {
            assert!(placed.iter().any(|q| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-3)), "{p:?} in {placed:?}");
        }
        // The model's height is the tree's: `height` metres a unit of the mesh, times `size`.
        let top = placed.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!((f64::from(top) - (12. + 7. * 1.4)).abs() < 1e-3);
    }

    /// A one-quad tree of 6 by 9 m with a mesh (`mesh`) and, where `reduced`, a reduced mesh of its own texture.
    fn quad_tree(mesh: bool, reduced: bool, cards: usize) -> Prototype {
        let part = |colour: u8| ModelPart {
            texture: (2, 2, vec![colour; 16]),
            positions: vec![[-1., 0., 0.], [1., 0., 0.], [1., 1., 0.], [-1., 1., 0.]],
            normals: vec![[0., 0., 1.]; 4],
            uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        Prototype {
            atlas: (cards as u32 * 24, 32, vec![200; cards * 24 * 32 * 4]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 3.,
            height: 9.,
            span: 6.,
            parts: if mesh { vec![part(90)] } else { Vec::new() },
            lod: Lod {
                cards: if cards == 2 { 2 } else { 0 },
                reduced: if reduced { vec![part(60)] } else { Vec::new() },
                ..Lod::default()
            },
        }
    }

    /// Writes three trees of two models (`a` with a mesh, `b` cards only) with `go`; the `objectlist.ini`, the materials and
    /// an FNV-1a of both archives' entries.
    fn written(name: &str, go: impl FnOnce(&[Placed], &Corridor, Output) -> Written) -> (String, String, u64, Written) {
        let dir = std::env::temp_dir().join(format!("rbr-trees-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let line = crate::road::Line::new(vec![[0., 0., 0.], [0., 100., 0.]], vec![4., 4.]);
        let draw = Corridor::new(&line, 150., 10.);
        let tree = |model, y| Placed { model, position: [10., y, 0.], size: 1., width: 1., angle: 0.3 };
        let trees = [tree("a", 10.), tree("b", 30.), tree("a", 60.)];
        let mut objects = Objects::new(&dir.join("Objects.zip"), "t").unwrap();
        let mut bank = TextureZip::new(&dir.join("Textures.zip")).unwrap();
        let (mut sections, mut names) = (String::new(), Vec::new());
        let result = go(
            &trees,
            &draw,
            Output { objects: &mut objects, textures: &mut bank, materials: &mut sections, names: &mut names },
        );
        let ini = objects.finish().unwrap();
        bank.finish().unwrap();
        // The entries' names and bytes, whatever the archives' compression.
        let mut bytes = Vec::new();
        for f in ["Objects.zip", "Textures.zip"] {
            let mut archive = zip::ZipArchive::new(std::fs::File::open(dir.join(f)).unwrap()).unwrap();
            for k in 0..archive.len() {
                let mut entry = archive.by_index(k).unwrap();
                bytes.extend(entry.name().unwrap().as_bytes());
                std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
            }
        }
        let hash =
            bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        std::fs::remove_dir_all(&dir).ok();
        (ini, sections, hash, result)
    }

    fn load(banded: bool) -> impl FnMut(&str) -> Result<Prototype, String> {
        move |key| match key {
            "a" => Ok(quad_tree(true, banded, if banded { 2 } else { 4 })),
            "b" => Ok(quad_tree(false, false, if banded { 2 } else { 4 })),
            _ => Err("none".into()),
        }
    }

    #[test]
    fn the_converters_path_is_the_ranged_path_and_its_output_is_pinned() {
        let go = |range: Option<(f64, f64)>| {
            written("plain", |trees, draw, out| {
                let control = Control::default();
                match range {
                    None => write(trees, draw, [0.; 2], 400., "tm", &control, load(false), out),
                    Some(r) => write_with_range(trees, draw, [0.; 2], 400., "tm", &control, load(false), out, r),
                }
                .unwrap()
            })
        };
        let (plain, ranged) = (go(None), go(Some(TREE_MODEL_RANGE)));
        assert_eq!((&plain.0, &plain.1, plain.2), (&ranged.0, &ranged.1, ranged.2));
        // Four cards (8 triangles) each; the meshes of `a` once, nothing reduced. The hash was taken on the code before
        // the banded path existed (the Assetto and DiRT converters call `write`).
        assert_eq!((plain.3.card_triangles, plain.3.model_triangles, plain.3.reduced_triangles), (24, 2, 0));
        assert!(plain.0.contains("LODIn=0\nLODOut=100\n"), "{}", plain.0);
        assert_eq!(plain.2, PINNED_PLAIN_HASH);
    }

    /// The hash of [`the_converters_path_is_the_ranged_path_and_its_output_is_pinned`], over the archives' entries: taken
    /// when the archives became deflated (2026-12-15), whose stored archives still hashed as the base commit's.
    const PINNED_PLAIN_HASH: u64 = 13_510_218_678_959_960_629;

    #[test]
    fn a_banded_tree_is_mesh_reduced_mesh_then_two_cards_and_a_cards_only_tree_is_cards_throughout() {
        let (ini, _, _, w) = written("banded", |trees, draw, out| {
            let bands = Bands { full: 100., reduced: 300., packed: 0. };
            write_banded(trees, draw, [0.; 2], 800., "tm", &Control::default(), load(true), out, bands, &|_| true)
                .unwrap()
        });
        // Three trees of two cards (4 triangles); the mesh and the reduced mesh of `a` once each.
        assert_eq!((w.card_triangles, w.model_triangles, w.reduced_triangles), (12, 2, 2));
        assert!(ini.contains("ReRbrInstanced=1\nLODIn=0\nLODOut=100\n"), "{ini}");
        assert!(ini.contains("ReRbrInstanced=1\nLODIn=100\nLODOut=300\n"), "{ini}");
        // The cards of the tree with a mesh begin where the reduced mesh ends (less the merged cells' padding), the cards-only
        // tree's at 0.
        let starts: Vec<f64> =
            ini.lines().filter_map(|l| l.strip_prefix("LODIn=")).map(|v| v.parse().unwrap()).collect();
        assert_eq!(starts.len(), 4);
        assert!(starts[2] > 250. && starts[2] < 300. && starts[3] == 0., "{starts:?}");
        // What draws past the whole mesh casts no sun shadow; the mesh and the cards-only tree's cards from 0 do.
        for object in ini.split("\n\n").filter(|o| o.contains("LODIn=")) {
            let far = !object.contains("LODIn=0\n");
            assert_eq!(object.contains("SunCascades=0"), far, "{object}");
        }
    }

    #[test]
    fn cards_from_0_where_they_shade_nothing_cast_into_the_far_layer_alone() {
        let (ini, ..) = written("shadeless", |trees, draw, out| {
            let bands = Bands { full: 100., reduced: 300., packed: 0. };
            write_banded(trees, draw, [0.; 2], 800., "tm", &Control::default(), load(true), out, bands, &|_| false)
                .unwrap()
        });
        let cards = ini.split("\n\n").filter(|o| o.contains("LODIn=") && !o.contains("ReRbrInstanced=1"));
        assert!(cards.clone().count() > 0 && cards.into_iter().all(|o| o.contains("SunCascades=0")), "{ini}");
        // The whole mesh keeps its shadow.
        let mesh = ini.split("\n\n").find(|o| o.contains("ReRbrInstanced=1\nLODIn=0\n")).unwrap();
        assert!(!mesh.contains("SunCascades=0"), "{mesh}");
    }

    #[test]
    fn packed_cards_take_over_every_model_from_their_distance_in_one_material() {
        let (ini, sections, _, w) = written("packed", |trees, draw, out| {
            let bands = Bands { full: 100., reduced: 300., packed: 300. };
            write_banded(trees, draw, [0.; 2], 800., "tm", &Control::default(), load(true), out, bands, &|_| true)
                .unwrap()
        });
        // The cards-only tree `b` keeps its own to 300 m (4 triangles); all three trees' cards in the packed material (12).
        assert_eq!(w.card_triangles, 16);
        assert!(sections.contains("tm\\trees_packed"), "{sections}");
        let ranges: Vec<(f64, f64)> = ini
            .split("\n\n")
            .filter(|o| !o.contains("ReRbrInstanced=1"))
            .filter_map(|o| {
                let v = |k: &str| o.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.parse().ok());
                Some((v("LODIn=")?, v("LODOut=")?))
            })
            .collect();
        // `b`'s own from 0 to 300 (and its cell's padding), the packed from 300 less it to 800 and it.
        assert_eq!(ranges.len(), 2, "{ranges:?}");
        assert!(ranges[0].0 == 0. && ranges[0].1 > 300. && ranges[0].1 < 350., "{ranges:?}");
        assert!(ranges[1].0 > 250. && ranges[1].0 < 300. && ranges[1].1 > 800., "{ranges:?}");
        let packed = ini.split("\n\n").filter(|o| o.contains("LODIn=") && !o.contains("LODIn=0\n"));
        assert!(packed.clone().count() > 0 && packed.into_iter().all(|o| o.contains("SunCascades=0")), "{ini}");
    }

    #[test]
    fn halved_pictures_keep_their_colour_at_clear_edges_and_pack_apart() {
        // A 4 x 2 picture: opaque red on the left half, clear green on the right.
        let mut rgba = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                rgba.extend(if x < 2 { [200, 0, 0, 255] } else { [0, 200, 0, 0] });
            }
        }
        let (w, h, half) = halved(&(4, 2, rgba));
        assert_eq!((w, h), (2, 1));
        assert_eq!(&half[..4], &[200, 0, 0, 255]);
        assert_eq!(&half[4..], &[0, 200, 0, 0]);
        let a = (8, 4, vec![255; 8 * 4 * 4]);
        let b = (16, 8, vec![128; 16 * 8 * 4]);
        let ((pw, ph, _), rects) = packed(&[&a, &b]);
        // One row: the higher picture (4 texels halved) and its gutters, to a power of two.
        assert_eq!((pw as usize, ph), (PACKED_WIDTH, 16));
        let (ra, rb) = (rects[0], rects[1]);
        assert!(ra[0] + ra[2] < rb[0], "{rects:?}");
        assert!((ra[2] * pw as f32 - 4.).abs() < 1e-3 && (rb[3] * ph as f32 - 4.).abs() < 1e-3, "{rects:?}");
    }

    #[test]
    fn a_banded_tree_without_a_reduced_mesh_draws_its_cards_from_the_whole_mesh_s_end() {
        let near = quad_tree(true, false, 2);
        let bands = Bands { full: 100., reduced: 300., packed: 0. };
        let distances = Distances::Banded(bands);
        assert_eq!((distances.full(&near), distances.cards(&near)), (100., 100.));
        let reduced = quad_tree(true, true, 2);
        assert_eq!((distances.full(&reduced), distances.cards(&reduced)), (100., 300.));
        let cards = quad_tree(false, false, 2);
        assert_eq!((distances.full(&cards), distances.cards(&cards)), (0., 0.));
        // A model with its own range (a shrub's) is its mesh to it and its cards beyond.
        let mut shrub = quad_tree(true, false, 4);
        shrub.lod.mesh_range = 60.;
        assert_eq!((distances.full(&shrub), distances.cards(&shrub)), (60., 60.));
        assert_eq!(
            card_triangles(&Placed { model: "t", position: [0.; 3], size: 1., width: 1., angle: 0. }, &reduced).len(),
            4
        );
    }
}
