//! Far woods and tree lines (draw only): the LiDAR trees cover the road's corridor, so beyond it the woods were colour
//! on the terrain. Here the orthophoto of the vista and far ring (summer, 4 m a pixel to 3 km, 16 m beyond) says where
//! the woods are ([`crate::ortho::forest_weights`]) and where a thin dark line of trees runs between fields; trees are
//! scattered over that as [`TreePlacement`]s in three bands (individual trees, then larger and sparser ones standing
//! for clumps), which the build draws as crossed cards of the existing models, out to the far ring.
use crate::trees::{Kind, TreePlacement};
use rbr_btb_writer::assembly::{self, Builder};
use rbr_btb_writer::{materials, trees as shared};

/// One band of far trees: plan distance from the road's line, metres between trees, and the trees' size gain (a far
/// tree stands for its neighbours: bigger and sparser, so the wood keeps its volume and the card count falls).
#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub from: f64,
    pub to: f64,
    pub spacing: f64,
    pub gain: f64,
    /// The distance (m) the band's cards are drawn to.
    pub reach: f64,
}

/// The bands, near to far. The first starts where the vista does; its cards reach 1.8 km, the next 3.4 km, the last the
/// far plane.
pub const BANDS: [Band; 3] = [
    Band { from: 200., to: 1100., spacing: 6., gain: 1.25, reach: 1800. },
    Band { from: 1100., to: 2600., spacing: 11., gain: 1.9, reach: 3400. },
    Band { from: 2600., to: 6000., spacing: 22., gain: 2.8, reach: 7000. },
];

/// Tree lines are drawn in the first two bands only (the far photo is too coarse to see them).
pub const LINE_BANDS: usize = 2;
/// Metres between the trees of a line.
const LINE_SPACING: f64 = 5.;

/// A photo tile read as masks: wood, conifer share, and thin dark lines (rows from the north).
pub struct Mask {
    corner: [f64; 2],
    side: f64,
    w: usize,
    h: usize,
    wood: Vec<f32>,
    conifer: Vec<f32>,
    line: Vec<f32>,
}

fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0.; src.len()];
    let mut out = vec![0.; src.len()];
    for y in 0..h {
        for x in 0..w {
            let taps = x.saturating_sub(r)..=(x + r).min(w - 1);
            tmp[y * w + x] = taps.clone().map(|k| src[y * w + k]).sum::<f32>() / taps.count() as f32;
        }
    }
    for x in 0..w {
        for y in 0..h {
            let taps = y.saturating_sub(r)..=(y + r).min(h - 1);
            out[y * w + x] = taps.clone().map(|k| tmp[k * w + x]).sum::<f32>() / taps.count() as f32;
        }
    }
    out
}

impl Mask {
    /// The masks of the picture `(w, h, rgba)` whose south-west corner is `corner` and side `side` metres.
    pub fn new(corner: [f64; 2], side: f64, (w, h, rgba): (u32, u32, &[u8])) -> Self {
        let (w, h) = (w as usize, h as usize);
        let weights: Vec<(f32, f32)> = rgba.chunks_exact(4).map(crate::ortho::forest_weights).collect();
        let wood: Vec<f32> = weights.iter().map(|p| p.0).collect();
        let dark: Vec<f32> = weights.iter().map(|p| p.0 * p.1).collect();
        // A line is a wood pixel that stands out from its surroundings (a hedge between fields, not the edge of a wood):
        // the wood weight over its neighbourhood's, where that is small.
        let around = blur(&wood, w, h, 4);
        let near = blur(&wood, w, h, 1);
        let line: Vec<f32> = (0..wood.len())
            .map(|i| {
                let lone = 1. - ((around[i] - 0.22) / 0.2).clamp(0., 1.);
                (((near[i] - around[i]) - 0.04) / 0.2).clamp(0., 1.) * lone
            })
            .collect();
        let (dark, wood) = (blur(&dark, w, h, 1), near);
        let conifer = dark.iter().zip(&wood).map(|(d, w)| if *w > 0.05 { (d / w).clamp(0., 1.) } else { 0. }).collect();
        Self { corner, side, w, h, wood, conifer, line }
    }

    fn at(&self, plane: &[f32], e: f64, n: f64) -> f32 {
        let per = self.side / self.w as f64;
        let x = ((e - self.corner[0]) / per - 0.5).clamp(0., self.w as f64 - 1.001);
        let y = ((self.corner[1] + self.side - n) / per - 0.5).clamp(0., self.h as f64 - 1.001);
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let p = |dx: usize, dy: usize| plane[(y0 + dy) * self.w + x0 + dx];
        (p(0, 0) * (1. - fx) + p(1, 0) * fx) * (1. - fy) + (p(0, 1) * (1. - fx) + p(1, 1) * fx) * fy
    }

    /// Wood weight at the point (0 to 1).
    pub fn wood(&self, e: f64, n: f64) -> f32 {
        self.at(&self.wood, e, n)
    }

    pub fn conifer(&self, e: f64, n: f64) -> f32 {
        self.at(&self.conifer, e, n)
    }

    pub fn line(&self, e: f64, n: f64) -> f32 {
        self.at(&self.line, e, n)
    }
}

/// A well-mixed hash of a point and a salt, 0 to 1.
fn unit(e: f64, n: f64, salt: u64) -> f64 {
    let mut x = (e.to_bits() ^ n.to_bits().rotate_left(29)).wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth noise of one cell size (0 to 1): corner hashes blended.
fn noise(e: f64, n: f64, cell: f64, salt: u64) -> f64 {
    let (x, y) = (e / cell, n / cell);
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (fx, fy) = (fx * fx * (3. - 2. * fx), fy * fy * (3. - 2. * fy));
    let c = |a: f64, b: f64| unit(i + a, j + b, salt);
    (c(0., 0.) * (1. - fx) + c(1., 0.) * fx) * (1. - fy) + (c(0., 1.) * (1. - fx) + c(1., 1.) * fx) * fy
}

fn smooth(x: f64, a: f64, b: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// What the placement asks of the build.
pub struct Site<'a> {
    /// Plan distance from the road's line.
    pub distance: &'a dyn Fn(f64, f64) -> f64,
    /// The drawn ground's height there (the vista's or far ring's, with the earth's curve), `None` outside.
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    /// Whether a LiDAR tree already stands there (within a few metres).
    pub taken: &'a dyn Fn(f64, f64) -> bool,
    /// The farthest plan distance from the line to place trees at.
    pub reach: f64,
}

/// A tree at `(e, n)` of the band's size: conifer or broadleaf, 20-30 m or 14-22 m before the band's gain.
fn tree(e: f64, n: f64, z: f64, kind: Kind, band: Band, seed: f64, low: f64) -> TreePlacement {
    let (lo, hi, radius) = match kind {
        Kind::Conifer => (18., 29., 0.16),
        _ => (13., 21., 0.3),
    };
    // Trees on a wood's slow swell grow a little taller or shorter together.
    let height = (lo + (hi - lo) * (0.6 * seed + 0.4 * low)) * band.gain;
    TreePlacement {
        e,
        n,
        ground_z: z,
        height,
        crown_radius: height * radius,
        kind,
        fill: true,
        cover: crate::trees::Cover::None,
        species: Default::default(),
        source: crate::trees::Source::Lidar,
        hand_kind: false,
        leaves: None,
    }
}

/// The far trees over the masked square `own` (`e0, n0, e1, n1`), one list for each of [`BANDS`].
pub fn place(mask: &Mask, own: [f64; 4], site: &Site) -> [Vec<TreePlacement>; BANDS.len()] {
    let mut out: [Vec<TreePlacement>; BANDS.len()] = Default::default();
    for (b, band) in BANDS.iter().enumerate() {
        let step = band.spacing;
        let (i0, i1) = ((own[0] / step).floor() as i64, (own[2] / step).ceil() as i64);
        let (j0, j1) = ((own[1] / step).floor() as i64, (own[3] / step).ceil() as i64);
        for i in i0..i1 {
            for j in j0..j1 {
                let salt = b as u64 * 7 + 1;
                let e = (i as f64 + 0.15 + 0.7 * unit(i as f64, j as f64, salt)) * step;
                let n = (j as f64 + 0.15 + 0.7 * unit(i as f64, j as f64, salt + 1)) * step;
                if e < own[0] || e >= own[2] || n < own[1] || n >= own[3] {
                    continue;
                }
                let d = (site.distance)(e, n);
                if d < band.from || d >= band.to || d > site.reach || (site.taken)(e, n) {
                    continue;
                }
                let wood = f64::from(mask.wood(e, n));
                // Woods are not even: clearings and denser stands at 40 and 150 m.
                let patchy = 0.55 * noise(e, n, 40., 11) + 0.45 * noise(e, n, 150., 12);
                let density = smooth(wood, 0.3, 0.75) * smooth(patchy, 0.12, 0.35);
                if unit(e, n, salt + 2) >= density {
                    continue;
                }
                let Some(z) = (site.ground)(e, n) else { continue };
                let conifer = f64::from(mask.conifer(e, n));
                let kind =
                    if unit(e, n, salt + 3) < (conifer * 1.25).min(0.95) { Kind::Conifer } else { Kind::Broadleaf };
                out[b].push(tree(e, n, z, kind, *band, unit(e, n, salt + 4), noise(e, n, 70., 13)));
            }
        }
    }
    out
}

/// Tree lines over the square `own`: broadleaf trees every [`LINE_SPACING`] metres where the photo shows a thin dark line.
pub fn lines(mask: &Mask, own: [f64; 4], site: &Site) -> [Vec<TreePlacement>; LINE_BANDS] {
    let mut out: [Vec<TreePlacement>; LINE_BANDS] = Default::default();
    let step = LINE_SPACING;
    let (i0, i1) = ((own[0] / step).floor() as i64, (own[2] / step).ceil() as i64);
    let (j0, j1) = ((own[1] / step).floor() as i64, (own[3] / step).ceil() as i64);
    for i in i0..i1 {
        for j in j0..j1 {
            let e = (i as f64 + 0.15 + 0.7 * unit(i as f64, j as f64, 31)) * step;
            let n = (j as f64 + 0.15 + 0.7 * unit(i as f64, j as f64, 32)) * step;
            if e < own[0] || e >= own[2] || n < own[1] || n >= own[3] {
                continue;
            }
            let d = (site.distance)(e, n);
            let Some(b) = BANDS[..LINE_BANDS].iter().position(|b| d >= b.from && d < b.to) else { continue };
            if d > site.reach || (site.taken)(e, n) || mask.wood(e, n) > 0.55 {
                continue;
            }
            let line = f64::from(mask.line(e, n));
            if unit(e, n, 33) >= smooth(line, 0.15, 0.6) * 0.7 {
                continue;
            }
            let Some(z) = (site.ground)(e, n) else { continue };
            let band = Band { gain: 1., ..BANDS[b] };
            let mut t = tree(e, n, z, Kind::Broadleaf, band, unit(e, n, 34), 0.5);
            t.height = (8. + 7. * unit(e, n, 35)) * BANDS[b].gain.min(1.4);
            t.crown_radius = t.height * 0.28;
            out[b].push(t);
        }
    }
    out
}

/// Everything [`write`] needs of the build.
pub struct Scene<'a> {
    pub line: &'a rbr_btb_writer::road::Line,
    pub origin: [f64; 2],
    /// The LiDAR trees (their places stay free), and the models drawing every tree.
    pub placements: &'a [TreePlacement],
    pub models: &'a crate::treeset::Models,
    /// The vista's and far ring's terrain, and the earth's drop at a distance from the line.
    pub far: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    pub curve: fn(f64) -> f64,
    /// The photo of a ground tile of a ring (corner, side, pixels), as the ground tiles read it.
    pub image: crate::build::GroundImage<'a>,
    pub near_per_pixel: f64,
    /// Plan reach from the line, metres.
    pub reach: f64,
}

/// Metres a far tree's trunk stands under the terrain (the vista's cells are coarser than the DEM).
const SINK: f64 = 0.8;
/// The cards' colour gain: far woods go dark under the renderer's haze (0.62 left them frosty and lighter than the fields).
const DARKEN: f32 = 0.5;
/// Opacity gain: the scans' crowns are porous, and far away the gaps read as pale speckle (sky and fields through them).
const SOLID: f32 = 1.8;
/// Metres of a LiDAR tree's neighbourhood in which no far tree is placed.
const TAKEN: f64 = 9.;
/// Distances (m) at which the vista's tiles give way to the far ring's.
const RING_SPLIT: f64 = crate::build::VISTA_REACH;

/// Per-channel gain of a model's colour: broadleaf crowns (red not far under green) go brown-russet as in November, conifers
/// (clearly green) stay as they are.
const RUSSET: [f32; 3] = [1.15, 1.0, 0.8];

fn russet(rgba: &[u8]) -> [f32; 3] {
    let (mut sum, mut n) = ([0f64; 3], 0f64);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 128) {
        for k in 0..3 {
            sum[k] += f64::from(p[k]);
        }
        n += 1.;
    }
    if n > 0. && sum[0] > 0.85 * sum[1] {
        RUSSET
    } else {
        [1.; 3]
    }
}

/// `(w, h, rgba)` at half its size, the colour weighted by alpha (a card's edge keeps the tree's colour, not the clear's) and
/// times `gain` (distance's haze lifts the far woods: dark cards keep them November).
fn halved((w, h, rgba): (u32, u32, Vec<u8>), gain: f32) -> (u32, u32, Vec<u8>) {
    let tint = russet(&rgba);
    let (nw, nh) = ((w / 2) as usize, (h / 2) as usize);
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut alpha) = ([0f32; 3], 0f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((2 * y + dy) * w + 2 * x + dx) * 4;
                let a = f32::from(rgba[i + 3]);
                for k in 0..3 {
                    sum[k] += f32::from(rgba[i + k]) * a;
                }
                alpha += a;
            }
            let o = (y * nw + x) * 4;
            for k in 0..3 {
                out[o + k] = if alpha > 0. { (gain * tint[k] * sum[k] / alpha).round().min(255.) as u8 } else { 0 };
            }
            out[o + 3] = (SOLID * alpha / 4.).round().min(255.) as u8;
        }
    }
    let _ = h;
    (nw as u32, nh as u32, out)
}

/// Draws the far woods and tree lines of `scene` (draw only, cards from 0 to each band's reach, one set of objects for each
/// band): returns the trees placed and the card triangles written.
pub fn write(
    scene: &Scene,
    control: &rbr_btb_writer::control::Control,
    output: &mut (
        &mut rbr_btb_writer::objects::Objects,
        &mut rbr_btb_writer::bank::TextureZip,
        &mut String,
        &mut Vec<String>,
    ),
) -> Result<(usize, usize), String> {
    let samples = crate::build::Samples::new(scene.line);
    let distance = |e: f64, n: f64| samples.distance(e, n);
    let (far, curve) = (scene.far, scene.curve);
    let ground = |e: f64, n: f64| far(e, n).map(|z| z - curve(distance(e, n)) - SINK);
    let mut taken_cells = std::collections::HashSet::new();
    for t in scene.placements.iter().filter(|t| t.kind != Kind::Shrub) {
        taken_cells.insert(((t.e / TAKEN).floor() as i64, (t.n / TAKEN).floor() as i64));
    }
    let taken = |e: f64, n: f64| {
        let (i, j) = ((e / TAKEN).floor() as i64, (n / TAKEN).floor() as i64);
        (-1..=1).any(|a| (-1..=1).any(|b| taken_cells.contains(&(i + a, j + b))))
    };
    // The tiles of each ring within reach of the line, by the build's own grid.
    let (mut wood, mut rows) =
        (<[Vec<TreePlacement>; BANDS.len()]>::default(), <[Vec<TreePlacement>; LINE_BANDS]>::default());
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in samples.points() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - scene.reach);
            hi[k] = hi[k].max(p[k] + scene.reach);
        }
    }
    // The tiles within reach, by ring and cell, in order; each tile's masks and trees are a function of it alone, so they are made in
    // parallel and taken in the same order.
    let mut tiles = Vec::new();
    for ring in [1usize, 2] {
        let (size, _) = crate::build::rings(scene.near_per_pixel)[ring];
        let (range_lo, range_hi) = if ring == 1 { (0., RING_SPLIT) } else { (RING_SPLIT, scene.reach) };
        for ci in (lo[0] / size).floor() as i64..=(hi[0] / size).ceil() as i64 {
            for cj in (lo[1] / size).floor() as i64..=(hi[1] / size).ceil() as i64 {
                control.check()?;
                let own = [ci as f64 * size, cj as f64 * size, (ci + 1) as f64 * size, (cj + 1) as f64 * size];
                let centre = [(own[0] + own[2]) / 2., (own[1] + own[3]) / 2.];
                let d = distance(centre[0], centre[1]);
                let half = size * std::f64::consts::FRAC_1_SQRT_2;
                if d - half > range_hi.min(scene.reach) || d + half < range_lo.max(BANDS[0].from) {
                    continue;
                }
                tiles.push((ring, own));
            }
        }
    }
    type Lists = ([Vec<TreePlacement>; BANDS.len()], [Vec<TreePlacement>; LINE_BANDS]);
    let (per_pixel, reach, image) = (scene.near_per_pixel, scene.reach, scene.image);
    let made: Vec<Option<Lists>> = {
        use rayon::prelude::*;
        tiles
            .par_iter()
            .map(|&(ring, own)| {
                let (side, margin) = crate::build::image_rect(ring, per_pixel);
                let pixels = (side / crate::build::rings(per_pixel)[ring].1) as u32;
                let (range_lo, range_hi) = if ring == 1 { (0., RING_SPLIT) } else { (RING_SPLIT, reach) };
                let corner = [own[0] - margin, own[1] - margin];
                let (w, h, rgba) = image(corner, side, pixels)?;
                let mask = Mask::new(corner, side, (w, h, &rgba));
                let in_ring = |e: f64, n: f64| {
                    let d = distance(e, n);
                    d >= range_lo && d < range_hi
                };
                let site = Site {
                    distance: &|e, n| if in_ring(e, n) { distance(e, n) } else { -1. },
                    ground: &ground,
                    taken: &taken,
                    reach,
                };
                let trees = place(&mask, own, &site);
                let rows = if ring == 1 { lines(&mask, own, &site) } else { Default::default() };
                Some((trees, rows))
            })
            .collect()
    };
    for (trees, rows_of_tile) in made.into_iter().flatten() {
        for (b, list) in trees.into_iter().enumerate() {
            wood[b].extend(list);
        }
        for (b, list) in rows_of_tile.into_iter().enumerate() {
            rows[b].extend(list);
        }
    }
    // One atlas holds every far model's two views, one material for all: a far tile is one object, not one for each model.
    let mut bands: Vec<Vec<shared::Placed>> = Vec::new();
    for (b, band) in BANDS.iter().enumerate() {
        let mut list = std::mem::take(&mut wood[b]);
        if let Some(extra) = rows.get_mut(b) {
            list.append(extra);
        }
        let placed = scene
            .models
            .place_rows(&list, &ground, &|_, _| false, &|_| false, &|_| false, &[], &|_| crate::treeset::Reach::Far);
        control.say(&format!(
            "far trees band {b} ({}-{} m, every {} m, x{}): {} placed",
            band.from,
            band.to,
            band.spacing,
            band.gain,
            placed.len()
        ));
        bands.push(placed);
    }
    let mut keys: Vec<&str> = bands.iter().flatten().map(|p| p.model).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut protos = Vec::new();
    for key in keys {
        let mut p = scene.models.banded_prototype(key).ok_or_else(|| format!("no model {key}"))?;
        p.atlas = halved(p.atlas, DARKEN);
        protos.push((key, p));
    }
    let atlas = Atlas::pack(&protos);
    let texture = output.1.put(rbr_image::encode(true, atlas.w, atlas.h, atlas.rgba.clone()), "dds")?;
    let material = "tmf\\trees".to_owned();
    materials::section(output.2, &material, &texture, true);
    output.3.push(material.clone());
    let (mut count, mut triangles) = (0, 0);
    let mut batch = Vec::new();
    for (b, (band, placed)) in BANDS.iter().zip(&bands).enumerate() {
        let tile = TILES[b];
        let mut groups = std::collections::BTreeMap::<(i64, i64, usize), Builder>::new();
        let mut filled = std::collections::HashMap::<(i64, i64), usize>::new();
        for tree in placed {
            let Some((proto, rect)) =
                protos.iter().zip(&atlas.rects).find(|(p, _)| p.0 == tree.model).map(|(p, r)| (&p.1, r))
            else {
                continue;
            };
            let (i, j) = ((tree.position[0] / tile).floor() as i64, (tree.position[1] / tile).floor() as i64);
            let n = filled.entry((i, j)).or_default();
            let group = groups.entry((i, j, *n / TREES_PER_OBJECT)).or_default();
            *n += 1;
            for mut t in shared::card_triangles(tree, proto) {
                for uv in &mut t.uv {
                    *uv = [rect[0] + uv[0] * rect[2], rect[1] + uv[1] * rect[3]];
                }
                group.add(&t, None, scene.origin, true);
            }
            count += 1;
        }
        let entries = format!(
            "LODIn=0\nLODOut={}\nVisible=1\nShadowCaster=0\nCollisionModel=-1\n",
            band.reach + tile * std::f64::consts::FRAC_1_SQRT_2
        );
        for (_, builder) in groups {
            triangles += builder.triangles.len();
            batch.push((builder, material.clone(), entries.clone()));
        }
    }
    control.say(&format!(
        "far trees: {} objects, atlas {} x {} for {} models",
        batch.len(),
        atlas.w,
        atlas.h,
        protos.len()
    ));
    assembly::meshes(output.0, batch, "identity")?;
    Ok((count, triangles))
}

/// Metres a band's tiles are on a side: each tile is one object.
const TILES: [f64; BANDS.len()] = [256., 512., 1024.];
/// Trees an object holds at most (8 vertices each: the mesh's vertices stay under the 16-bit limit).
const TREES_PER_OBJECT: usize = 6000;
/// Pixels of clear gutter around a model in the atlas.
const GUTTER: usize = 3;

/// The far models' views side by side in one picture; `rects[i]` is `[u0, v0, du, dv]` of model `i`.
struct Atlas {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    rects: Vec<[f32; 4]>,
}

impl Atlas {
    fn pack(protos: &[(&str, shared::Prototype)]) -> Self {
        let cell = protos
            .iter()
            .fold((0usize, 0usize), |c, (_, p)| (c.0.max(p.atlas.0 as usize), c.1.max(p.atlas.1 as usize)));
        let (cw, ch) = (cell.0 + 2 * GUTTER, cell.1 + 2 * GUTTER);
        let columns = (4096 / cw.max(1)).clamp(1, 3);
        let rows = protos.len().div_ceil(columns).max(1);
        let (w, h) = ((columns * cw).next_power_of_two(), (rows * ch).next_power_of_two());
        let mut rgba = vec![0u8; w * h * 4];
        let mut rects = Vec::new();
        for (i, (_, p)) in protos.iter().enumerate() {
            let (pw, ph) = (p.atlas.0 as usize, p.atlas.1 as usize);
            let (ox, oy) = ((i % columns) * cw + GUTTER, (i / columns) * ch + GUTTER);
            for y in 0..ph {
                rgba[((oy + y) * w + ox) * 4..][..pw * 4].copy_from_slice(&p.atlas.2[y * pw * 4..][..pw * 4]);
            }
            rects.push([ox as f32 / w as f32, oy as f32 / h as f32, pw as f32 / w as f32, ph as f32 / h as f32]);
        }
        Self { w: w as u32, h: h as u32, rgba, rects }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64 x 64 picture of 4 m pixels: dark teal wood on the left half, pasture on the right, a hedge column at x = 48.
    fn picture() -> Vec<u8> {
        let mut rgba = Vec::new();
        for _ in 0..64 {
            for x in 0..64 {
                let p: [u8; 4] = match x {
                    0..=29 => [30, 48, 44, 255],
                    48 => [30, 48, 44, 255],
                    _ => [110, 140, 70, 255],
                };
                rgba.extend(p);
            }
        }
        rgba
    }

    fn site<'a>(distance: &'a dyn Fn(f64, f64) -> f64, taken: &'a dyn Fn(f64, f64) -> bool) -> Site<'a> {
        Site { distance, ground: &|_, _| Some(100.), taken, reach: 10_000. }
    }

    #[test]
    fn trees_stand_on_the_wood_and_not_on_the_pasture() {
        let mask = Mask::new([0., 0.], 256., (64, 64, &picture()));
        let distance = |_: f64, _: f64| 200.;
        let none = |_: f64, _: f64| false;
        let bands = place(&mask, [0., 0., 256., 256.], &site(&distance, &none));
        let trees = &bands[0];
        assert!(trees.len() > 100, "{}", trees.len());
        // The wood (to 120 m) and, at most, a few trees on the hedge column (194 m).
        assert!(trees.iter().all(|t| t.e < 128. || (t.e - 194.).abs() < 12.), "a tree on the pasture");
        assert!(trees.iter().filter(|t| t.e > 128.).count() * 10 < trees.len());
        assert!(trees.iter().all(|t| t.height > 10. && t.ground_z == 100.));
        assert!(bands[1].is_empty() && bands[2].is_empty());
    }

    #[test]
    fn a_taken_place_and_the_corridor_stay_free() {
        let mask = Mask::new([0., 0.], 256., (64, 64, &picture()));
        let near = |_: f64, _: f64| 100.;
        let none = |_: f64, _: f64| false;
        assert!(place(&mask, [0., 0., 256., 256.], &site(&near, &none)).iter().all(Vec::is_empty));
        let distance = |_: f64, _: f64| 200.;
        let all = |_: f64, _: f64| true;
        assert!(place(&mask, [0., 0., 256., 256.], &site(&distance, &all)).iter().all(Vec::is_empty));
    }

    #[test]
    fn a_thin_dark_line_between_fields_gets_a_row_of_trees() {
        let mask = Mask::new([0., 0.], 256., (64, 64, &picture()));
        let distance = |_: f64, _: f64| 200.;
        let none = |_: f64, _: f64| false;
        let rows = lines(&mask, [0., 0., 256., 256.], &site(&distance, &none));
        assert!(rows[0].len() > 8, "{}", rows[0].len());
        assert!(
            rows[0].iter().all(|t| (t.e - 194.).abs() < 12.),
            "{:?}",
            rows[0].iter().map(|t| t.e).collect::<Vec<_>>()
        );
    }
}
