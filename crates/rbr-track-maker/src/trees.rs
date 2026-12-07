//! Trees from the point cloud: a canopy height model, its tops, their crowns and kinds.
//!
//! - Ground: the block's own class-2 points, the mean of each 2 m cell, holes filled from their neighbours, sampled
//!   bilinearly. Where a block has none, the caller's fallback ground (the terrain model) is used.
//! - Canopy height model (CHM) on a 0.5 m grid: the highest class-4 point of a cell minus the ground, closed over
//!   1 m (leaf-off crowns are full of holes) and smoothed by two binomial passes.
//! - Tops: local maxima of the CHM at least [`MIN_HEIGHT`] high that are the highest within a window growing with their
//!   height, diameter 2.51503 + 0.00901 h² metres (variable window filter, Popescu & Wynne 2004, "Seeing the trees in
//!   the forest", Photogrammetric Engineering & Remote Sensing 70(5); their coefficients for pine).
//! - Crown: the pixels that climb (steepest ascent, a watershed of the inverted CHM) to the top, or to a local maximum
//!   the window rejected in its favour, at least [`CROWN_FRACTION`] of the top's height, within twice the window's
//!   radius; the radius is that of the disc of equal area.
//! - Not placed: crowns whose disc is over [`BUILT_SHARE`] building (class 1) or water (class 9) returns. No randomness
//!   anywhere: the same points give the same trees; any per-tree variation downstream should hash the position.
//! - Kind: the share of the returns within the crown's disc that are ground (class 2, against class 4). The flights are
//!   leaf-off: a deciduous crown lets pulses through, a conifer's returns come from the crown. Threshold
//!   [`BROADLEAF_GROUND_SHARE`].
use crate::lidar::{self, Point};
use crate::shrubs;
use std::path::PathBuf;

/// Trees under this height (m) are not placed.
pub const MIN_HEIGHT: f32 = 3.;
/// A crown pixel is at least this share of the top's height.
pub const CROWN_FRACTION: f32 = 0.3;
/// At or above this share of ground returns inside the crown the tree is a broadleaf.
pub const BROADLEAF_GROUND_SHARE: f32 = 0.25;
/// Trees whose crown disc has more than this share of its returns on buildings (class 1) or water (class 9) are dropped.
pub const BUILT_SHARE: f32 = 0.3;
/// A crown's drawn radius is that of the disc of equal area to its region times this: the regions tile the canopy, discs do not.
pub const CROWN_GROW: f64 = 1.15;
/// Fill trees (canopy no crown reaches): crown radius as a share of height for each kind, and the spacing in crown radii.
const FILL_CONIFER: f64 = 0.12;
const FILL_BROADLEAF: f64 = 0.2;
const FILL_SPACING: f64 = 1.9;
const FILL_FLANK: f32 = 0.4;
/// CHM cell (m).
pub const CELL: f64 = 0.5;
/// Ground cell (m).
const GROUND_CELL: f64 = 2.;
/// Size of the blocks a corridor is processed in (m) and the margin read around each.
const BLOCK: f64 = 250.;
pub const MARGIN: f64 = 15.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Conifer,
    Broadleaf,
    /// Low vegetation of 0.5-3 m (`shrubs`).
    Shrub,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Conifer => "conifer",
            Kind::Broadleaf => "broadleaf",
            Kind::Shrub => "shrub",
        }
    }
}

/// One tree: crown centre (EPSG:3812), ground height there, tree height above it, crown radius.
#[derive(Clone, Copy, Debug)]
pub struct TreePlacement {
    pub e: f64,
    pub n: f64,
    pub ground_z: f64,
    pub height: f64,
    pub crown_radius: f64,
    pub kind: Kind,
    /// A tree the fill added where the canopy had none ([`detect`]): drawn as a near model only close to the road.
    pub fill: bool,
    /// A hand-placed ground cover shrub (the edits' `cover`): drawn in the look of its kind, low and dense.
    pub cover: Cover,
    /// The species a hand entry names for the tree (the edits' `species`); [`Species::Any`] for every other plant.
    pub species: Species,
    /// Where the placement came from (the map's `objects.json` dump records it per plant).
    pub source: Source,
    /// A hand entry set the kind (a `tree_adds` entry, or a `tree_edits` entry's `kind`): the draw's re-kinding rules
    /// leave it.
    pub hand_kind: bool,
    /// A hand entry's leaf state (a `tree_adds` tree full, a `tree_edits` entry's `leaves`): the draw's roll leaves it.
    pub leaves: Option<rbr_stage_edits::Leaves>,
}

/// The species a hand entry names for a tree: the tree set's models of that name are taken for it
/// (`treeset`), where the manifest has any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Species {
    #[default]
    Any,
    Birch,
    Beech,
    Oak,
    Ash,
    Maple,
    Poplar,
}

impl Species {
    /// From an entry's free text: the first species word in it ("birch/willow sapling" is a birch, "oak / ash" an oak).
    /// Slim pioneers stand in as birch, a hornbeam as beech, hazel and sycamore as the small maple.
    pub fn parse(text: &str) -> Species {
        const WORDS: [(&str, Species); 12] = [
            ("birch", Species::Birch),
            ("willow", Species::Birch),
            ("alder", Species::Birch),
            ("beech", Species::Beech),
            ("hornbeam", Species::Beech),
            ("oak", Species::Oak),
            ("ash", Species::Ash),
            ("maple", Species::Maple),
            ("sycamore", Species::Maple),
            ("hazel", Species::Maple),
            ("poplar", Species::Poplar),
            ("aspen", Species::Poplar),
        ];
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).collect();
        words.iter().find_map(|w| WORDS.iter().find(|(name, _)| name == w).map(|(_, s)| *s)).unwrap_or_default()
    }

    /// The word a tree-set folder or node of the species carries; none for [`Species::Any`].
    pub fn word(self) -> Option<&'static str> {
        Some(match self {
            Species::Any => return None,
            Species::Birch => "birch",
            Species::Beech => "beech",
            Species::Oak => "oak",
            Species::Ash => "ash",
            Species::Maple => "maple",
            Species::Poplar => "poplar",
        })
    }
}

/// Where a [`TreePlacement`] came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The LiDAR's vegetation returns (`trees::place`, `shrubs::detect`).
    #[default]
    Lidar,
    /// Seeded under the woods' crowns (`understorey::fill`).
    Understorey,
    /// Stood along a hedge: an OSM hedge way (`barriers::fill_hedges`) or an edits `hedges` entry
    /// (`edits::apply_trees`; there the shrub stands on that entry's line, spaced by its `trimmed`).
    Hedge,
    /// An edits `tree_adds` entry (`edits::apply_trees`).
    Added,
    /// Seeded inside an edits `covers` entry (`cover::seed`; [`Cover`] names its kind).
    Cover,
    /// The yellow and green stands' mid layer (`stands::understorey`), drawn only.
    Scatter,
    /// A lone big crown with the canopy fill round it merged in (`solitary::merge`).
    Solitary,
}

/// The look of a ground cover shrub; `None` for every shrub that is not one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cover {
    #[default]
    None,
    Bracken,
    Bramble,
    Scrub,
}

/// Window radius (m) of a top of height `h` (Popescu & Wynne 2004).
fn window_radius(h: f32) -> f32 {
    (2.51503 + 0.00901 * h * h) / 2.
}

/// A grid of `nx` x `ny` cells of `cell` metres whose south-west corner is `(e0, n0)`; row 0 is the south.
pub struct Grid {
    pub e0: f64,
    pub n0: f64,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grid {
    pub fn new(area: [f64; 4], cell: f64) -> Grid {
        let nx = ((area[2] - area[0]) / cell).ceil() as usize;
        let ny = ((area[3] - area[1]) / cell).ceil() as usize;
        Grid { e0: area[0], n0: area[1], cell, nx, ny }
    }
    pub fn index(&self, e: f64, n: f64) -> Option<usize> {
        let (x, y) = ((e - self.e0) / self.cell, (n - self.n0) / self.cell);
        (x >= 0. && y >= 0. && (x as usize) < self.nx && (y as usize) < self.ny)
            .then(|| y as usize * self.nx + x as usize)
    }
    pub fn centre(&self, i: usize) -> (f64, f64) {
        (self.e0 + ((i % self.nx) as f64 + 0.5) * self.cell, self.n0 + ((i / self.nx) as f64 + 0.5) * self.cell)
    }
}

/// The ground from class-2 points: cell means, holes filled by averaging their neighbours, bilinear.
pub struct Ground {
    grid: Grid,
    z: Vec<f32>,
}

impl Ground {
    pub fn new(points: &[Point], area: [f64; 4]) -> Option<Ground> {
        let grid = Grid::new(area, GROUND_CELL);
        let mut sum = vec![0f32; grid.nx * grid.ny];
        let mut count = vec![0u32; grid.nx * grid.ny];
        for p in points.iter().filter(|p| p.class == lidar::GROUND) {
            if let Some(i) = grid.index(p.e, p.n) {
                sum[i] += p.z;
                count[i] += 1;
            }
        }
        if count.iter().all(|&c| c == 0) {
            return None;
        }
        let mut z: Vec<f32> =
            sum.iter().zip(&count).map(|(&s, &c)| if c > 0 { s / c as f32 } else { f32::NAN }).collect();
        while z.iter().any(|v| v.is_nan()) {
            let old = z.clone();
            for i in 0..z.len() {
                if !old[i].is_nan() {
                    continue;
                }
                let (x, y) = ((i % grid.nx) as isize, (i / grid.nx) as isize);
                let (mut s, mut c) = (0., 0);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (u, v) = (x + dx, y + dy);
                    if u >= 0 && v >= 0 && (u as usize) < grid.nx && (v as usize) < grid.ny {
                        let w = old[v as usize * grid.nx + u as usize];
                        if !w.is_nan() {
                            s += w;
                            c += 1;
                        }
                    }
                }
                if c > 0 {
                    z[i] = s / c as f32;
                }
            }
        }
        Some(Ground { grid, z })
    }

    pub fn height(&self, e: f64, n: f64) -> f64 {
        let g = &self.grid;
        let x = ((e - g.e0) / g.cell - 0.5).clamp(0., (g.nx - 1) as f64);
        let y = ((n - g.n0) / g.cell - 0.5).clamp(0., (g.ny - 1) as f64);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(g.nx - 1), (y0 + 1).min(g.ny - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let at = |x: usize, y: usize| f64::from(self.z[y * g.nx + x]);
        (at(x0, y0) * (1. - fx) + at(x1, y0) * fx) * (1. - fy) + (at(x0, y1) * (1. - fx) + at(x1, y1) * fx) * fy
    }
}

/// Separable running maximum (`max`) or minimum over `±r` cells.
fn filter(v: &[f32], nx: usize, ny: usize, r: usize, max: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| if max { a.max(b) } else { a.min(b) };
    let mut tmp = v.to_vec();
    for y in 0..ny {
        for x in 0..nx {
            let mut m = v[y * nx + x];
            for u in x.saturating_sub(r)..=(x + r).min(nx - 1) {
                m = pick(m, v[y * nx + u]);
            }
            tmp[y * nx + x] = m;
        }
    }
    let mut out = tmp.clone();
    for y in 0..ny {
        for x in 0..nx {
            let mut m = tmp[y * nx + x];
            for w in y.saturating_sub(r)..=(y + r).min(ny - 1) {
                m = pick(m, tmp[w * nx + x]);
            }
            out[y * nx + x] = m;
        }
    }
    out
}

/// One [1 2 1] pass along each axis.
fn binomial(v: &[f32], nx: usize, ny: usize) -> Vec<f32> {
    let pass = |src: &[f32], step: usize, len: usize, lines: usize, stride: usize| {
        let mut out = src.to_vec();
        for l in 0..lines {
            for k in 0..len {
                let at = |k: usize| src[l * stride + k.min(len - 1) * step];
                out[l * stride + k * step] = (at(k.saturating_sub(1)) + 2. * at(k) + at(k + 1)) / 4.;
            }
        }
        out
    };
    let rows = pass(v, 1, nx, ny, nx);
    pass(&rows, nx, ny, nx, 1)
}

/// The trees whose tops lie in `core` (`[e0, n0, e1, n1]`) from `points`, which should reach [`MARGIN`] metres
/// beyond it so that crowns at its edge are whole. `fallback` is the ground where the points have none.
pub fn detect(
    points: &[Point],
    core: [f64; 4],
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
) -> Vec<TreePlacement> {
    detect_with_canopy(points, core, fallback).0
}

/// The canopy height model of a block: its grid and heights (m above ground, 0 where no class-4 return).
pub struct Canopy {
    pub grid: Grid,
    pub chm: Vec<f32>,
}

impl Canopy {
    /// Share of the pixels in `core` that are at least [`MIN_HEIGHT`] high, and the share of those within one of
    /// `trees`' crown discs.
    pub fn cover(&self, core: [f64; 4], trees: &[TreePlacement]) -> (f64, f64) {
        let g = &self.grid;
        let mut covered = vec![false; self.chm.len()];
        for t in trees.iter().filter(|t| t.kind != Kind::Shrub) {
            let r = (t.crown_radius / g.cell).ceil() as isize + 1;
            let Some(c) = g.index(t.e, t.n) else { continue };
            let (cx, cy) = ((c % g.nx) as isize, (c / g.nx) as isize);
            for dy in -r..=r {
                for dx in -r..=r {
                    let (u, v) = (cx + dx, cy + dy);
                    if u < 0 || v < 0 || u as usize >= g.nx || v as usize >= g.ny {
                        continue;
                    }
                    let i = v as usize * g.nx + u as usize;
                    let (e, n) = g.centre(i);
                    if (e - t.e).hypot(n - t.n) <= t.crown_radius {
                        covered[i] = true;
                    }
                }
            }
        }
        let (mut inside, mut canopy, mut both) = (0usize, 0usize, 0usize);
        for (i, &height) in self.chm.iter().enumerate() {
            let (e, n) = g.centre(i);
            if e < core[0] || e >= core[2] || n < core[1] || n >= core[3] {
                continue;
            }
            inside += 1;
            if height >= MIN_HEIGHT {
                canopy += 1;
                both += usize::from(covered[i]);
            }
        }
        (canopy as f64 / inside.max(1) as f64, both as f64 / canopy.max(1) as f64)
    }
}

/// [`detect`] and the canopy height model it worked on.
pub fn detect_with_canopy(
    points: &[Point],
    core: [f64; 4],
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
) -> (Vec<TreePlacement>, Option<Canopy>) {
    let area = [core[0] - MARGIN, core[1] - MARGIN, core[2] + MARGIN, core[3] + MARGIN];
    let ground = Ground::new(points, area);
    let ground_at = |e: f64, n: f64| match &ground {
        Some(g) => Some(g.height(e, n)),
        None => fallback.and_then(|f| f(e, n)),
    };
    if ground.is_none() && fallback.is_none() {
        return (Vec::new(), None);
    }
    let grid = Grid::new(area, CELL);
    let (nx, ny) = (grid.nx, grid.ny);
    let mut top = vec![f32::NAN; nx * ny];
    let (mut ground_count, mut veg_count, mut built_count) =
        (vec![0u16; nx * ny], vec![0u16; nx * ny], vec![0u16; nx * ny]);
    for p in points {
        let Some(i) = grid.index(p.e, p.n) else { continue };
        match p.class {
            lidar::GROUND => ground_count[i] = ground_count[i].saturating_add(1),
            lidar::OFF_GROUND | lidar::WATER => built_count[i] = built_count[i].saturating_add(1),
            lidar::HIGH_VEGETATION => {
                veg_count[i] = veg_count[i].saturating_add(1);
                if top[i].is_nan() || p.z > top[i] {
                    top[i] = p.z;
                }
            }
            _ => {}
        }
    }
    let mut chm = vec![0f32; nx * ny];
    for i in 0..chm.len() {
        if !top[i].is_nan() {
            let (e, n) = grid.centre(i);
            chm[i] = ground_at(e, n).map_or(0., |g| (f64::from(top[i]) - g).max(0.) as f32);
        }
    }
    let closed = filter(&filter(&chm, nx, ny, 2, true), nx, ny, 2, false);
    let raw: Vec<f32> = closed.iter().zip(&chm).map(|(&c, &r)| c.max(r)).collect();
    let chm = binomial(&binomial(&raw, nx, ny), nx, ny);

    // Seeds: 3x3 maxima (ties to the lower index), then the variable window.
    let neighbours = |i: usize| {
        let (x, y) = ((i % nx) as isize, (i / nx) as isize);
        (-1..=1isize)
            .flat_map(move |dy| (-1..=1isize).map(move |dx| (x + dx, y + dy)))
            .filter(move |&(u, v)| (u, v) != (x, y) && u >= 0 && v >= 0 && (u as usize) < nx && (v as usize) < ny)
            .map(move |(u, v)| v as usize * nx + u as usize)
    };
    // Steepest ascent to a seed; `label[i]` is the seed index.
    let higher = |a: usize, b: usize| chm[a] > chm[b] || (chm[a] == chm[b] && a < b);
    let mut label = vec![usize::MAX; nx * ny];
    let mut seeds = Vec::new();
    for (i, &h) in chm.iter().enumerate() {
        if h >= MIN_HEIGHT && !neighbours(i).any(|j| higher(j, i)) {
            seeds.push(i);
        }
    }
    for i in 0..chm.len() {
        if chm[i] < MIN_HEIGHT * CROWN_FRACTION {
            continue;
        }
        let mut at = i;
        loop {
            if label[at] != usize::MAX {
                break;
            }
            match neighbours(at).filter(|&j| higher(j, at)).max_by(|&a, &b| chm[a].total_cmp(&chm[b])) {
                Some(j) => at = j,
                None => {
                    label[at] = at;
                    break;
                }
            }
        }
        label[i] = label[at];
    }
    // Window filter, tallest seed first, so a rejected seed's dominator is already resolved.
    seeds.sort_by(|&a, &b| chm[b].total_cmp(&chm[a]).then(a.cmp(&b)));
    let mut owner = std::collections::HashMap::new();
    let mut trees = Vec::new();
    for &s in &seeds {
        let h = chm[s];
        let r = (window_radius(h) as f64 / CELL).ceil() as isize;
        let (sx, sy) = ((s % nx) as isize, (s / nx) as isize);
        let mut dominator = None;
        'scan: for dy in -r..=r {
            for dx in -r..=r {
                let (u, v) = (sx + dx, sy + dy);
                if (dx * dx + dy * dy) as f64 > (r * r) as f64 || u < 0 || v < 0 || u as usize >= nx || v as usize >= ny
                {
                    continue;
                }
                let j = v as usize * nx + u as usize;
                if j != s && higher(j, s) {
                    dominator = Some(j);
                    break 'scan;
                }
            }
        }
        match dominator {
            Some(j) => {
                let parent = label[j];
                let root = owner.get(&parent).copied().unwrap_or(parent);
                owner.insert(s, root);
            }
            None => {
                owner.insert(s, s);
                trees.push(s);
            }
        }
    }
    // Crown pixels per tree.
    let mut area_px: std::collections::HashMap<usize, (usize, u32, u32)> =
        trees.iter().map(|&t| (t, (0, 0, 0))).collect();
    for i in 0..chm.len() {
        let l = label[i];
        if l == usize::MAX {
            continue;
        }
        let Some(&t) = owner.get(&l) else { continue };
        if chm[i] < CROWN_FRACTION * chm[t] {
            continue;
        }
        let (dx, dy) = ((i % nx) as f64 - (t % nx) as f64, (i / nx) as f64 - (t / nx) as f64);
        if (dx * dx + dy * dy).sqrt() * CELL > 2. * f64::from(window_radius(chm[t])) {
            continue;
        }
        area_px.get_mut(&t).expect("tree").0 += 1;
    }
    // The kind of what stands at pixel `t` within `radius`: by the ground share of its returns; `None` over a roof or water.
    let kind_at = |t: usize, radius: f64| -> Option<Kind> {
        let r = (radius / CELL).ceil() as isize;
        let (tx, ty) = ((t % nx) as isize, (t / nx) as isize);
        let (mut ground_n, mut veg_n, mut built_n) = (0u32, 0u32, 0u32);
        for dy in -r..=r {
            for dx in -r..=r {
                let (u, v) = (tx + dx, ty + dy);
                if ((dx * dx + dy * dy) as f64).sqrt() * CELL > radius
                    || u < 0
                    || v < 0
                    || u as usize >= nx
                    || v as usize >= ny
                {
                    continue;
                }
                let j = v as usize * nx + u as usize;
                ground_n += u32::from(ground_count[j]);
                veg_n += u32::from(veg_count[j]);
                built_n += u32::from(built_count[j]);
            }
        }
        // A crown over a roof or water is a misclassified building or a bank, not a tree to plant.
        if built_n as f32 > BUILT_SHARE * (ground_n + veg_n + built_n) as f32 {
            return None;
        }
        let share = ground_n as f32 / (ground_n + veg_n).max(1) as f32;
        Some(if share >= BROADLEAF_GROUND_SHARE { Kind::Broadleaf } else { Kind::Conifer })
    };
    let in_core = |e: f64, n: f64| e >= core[0] && e < core[2] && n >= core[1] && n < core[3];
    // `covered`: the pixels under a placed crown, trees of the margin included so that fills stop at the block's edge.
    let mut covered = vec![false; nx * ny];
    let cover = |covered: &mut [bool], e: f64, n: f64, radius: f64| {
        let Some(c) = grid.index(e, n) else { return };
        let r = (radius / CELL).ceil() as isize + 1;
        let (cx, cy) = ((c % nx) as isize, (c / nx) as isize);
        for dy in -r..=r {
            for dx in -r..=r {
                let (u, v) = (cx + dx, cy + dy);
                if u >= 0 && v >= 0 && (u as usize) < nx && (v as usize) < ny {
                    let i = v as usize * nx + u as usize;
                    let (pe, pn) = grid.centre(i);
                    if (pe - e).hypot(pn - n) <= radius {
                        covered[i] = true;
                    }
                }
            }
        }
    };
    let mut out = Vec::new();
    for &t in &trees {
        let (e, n) = grid.centre(t);
        let Some(g) = ground_at(e, n) else { continue };
        let radius = (area_px[&t].0 as f64 * CELL * CELL / std::f64::consts::PI).sqrt().max(CELL);
        let Some(kind) = kind_at(t, radius) else { continue };
        let radius = radius * CROWN_GROW;
        cover(&mut covered, e, n, radius);
        if !in_core(e, n) {
            continue;
        }
        let (tx, ty) = ((t % nx) as isize, (t / nx) as isize);
        // The smoothing rounds a cone's tip off: the height is the highest raw cell within a metre of the top.
        let peak = (-2..=2isize)
            .flat_map(|dy| (-2..=2isize).map(move |dx| (dx, dy)))
            .filter_map(|(dx, dy)| {
                let (u, v) = (tx + dx, ty + dy);
                (u >= 0 && v >= 0 && (u as usize) < nx && (v as usize) < ny).then(|| raw[v as usize * nx + u as usize])
            })
            .fold(chm[t], f32::max);
        out.push(TreePlacement {
            e,
            n,
            ground_z: g,
            height: f64::from(peak),
            crown_radius: radius,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
        });
    }
    // Fill: where the canopy is closed but no crown reaches (the crowns are discs, the regions are not, and a tree under
    // taller ones has no top of its own), a tree of the canopy's height there, tallest first, spaced by its crown.
    let mut gaps: Vec<usize> = (0..chm.len())
        .filter(|&i| chm[i] >= MIN_HEIGHT && !covered[i] && in_core(grid.centre(i).0, grid.centre(i).1))
        .collect();
    gaps.sort_by(|&a, &b| chm[b].total_cmp(&chm[a]).then(a.cmp(&b)));
    for i in gaps {
        // The lower flank of a crown (under [`FILL_FLANK`] of the tree it climbs to) is that tree, not another.
        let flank = owner.get(&label[i]).is_some_and(|&t| chm[i] < FILL_FLANK * chm[t]);
        if covered[i] || flank {
            continue;
        }
        let (e, n) = grid.centre(i);
        let h = f64::from(chm[i]);
        let Some(kind) = kind_at(i, 2.) else { continue };
        let Some(g) = ground_at(e, n) else { continue };
        let radius = match kind {
            Kind::Conifer => (FILL_CONIFER * h).clamp(1.5, 2.8),
            _ => (FILL_BROADLEAF * h).clamp(2., 4.),
        };
        cover(&mut covered, e, n, radius * FILL_SPACING);
        out.push(TreePlacement {
            e,
            n,
            ground_z: g,
            height: h,
            crown_radius: radius,
            kind,
            fill: true,
            cover: Default::default(),
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
        });
    }
    (out, Some(Canopy { grid, chm }))
}

/// Distance from `(e, n)` to the segment `a`-`b`.
fn segment(a: [f64; 2], b: [f64; 2], e: f64, n: f64) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0. { (((e - a[0]) * dx + (n - a[1]) * dy) / len2).clamp(0., 1.) } else { 0. };
    ((e - a[0] - t * dx).powi(2) + (n - a[1] - t * dy).powi(2)).sqrt()
}

/// Distance from `(e, n)` to the polyline `line`.
pub fn distance_to(line: &[[f64; 2]], e: f64, n: f64) -> f64 {
    match line {
        [] => f64::INFINITY,
        [p] => segment(*p, *p, e, n),
        _ => line.windows(2).map(|w| segment(w[0], w[1], e, n)).fold(f64::INFINITY, f64::min),
    }
}

/// A line's box, `[e0, n0, e1, n1]`.
pub fn bounds(line: &[[f64; 2]]) -> [f64; 4] {
    line.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    })
}

/// Whether `(e, n)` lies outside `bounds` by more than `reach`: [`distance_to`] the line is then over `reach`, without
/// the scan of its segments.
pub fn outside(bounds: [f64; 4], e: f64, n: f64, reach: f64) -> bool {
    let reach = reach + 1e-6;
    e < bounds[0] - reach || e > bounds[2] + reach || n < bounds[1] - reach || n > bounds[3] + reach
}

/// The least of many distances without asking them all: the items (points, a line's segments) in runs of [`RUN`], each
/// inside a circle; a run whose circle lies further than the least found is passed over. The least is the one a scan of
/// every item finds, to the bit.
pub(crate) struct Runs {
    circles: Vec<([f64; 2], f64)>,
}
const RUN: usize = 32;

impl Runs {
    /// `items` of which item `i` lies between the two points `ends(i)`.
    pub(crate) fn new(items: usize, ends: impl Fn(usize) -> [[f64; 2]; 2]) -> Runs {
        let circle = |from: usize| {
            let points: Vec<[f64; 2]> = (from..(from + RUN).min(items)).flat_map(&ends).collect();
            let mean = |k: usize| points.iter().map(|p| p[k]).sum::<f64>() / points.len() as f64;
            let centre = [mean(0), mean(1)];
            (centre, points.iter().map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1])).fold(0., f64::max))
        };
        Runs { circles: (0..items).step_by(RUN).map(circle).collect() }
    }

    /// The least of `distance(i)` over the items and `least`, the items of the nearest circle first.
    pub(crate) fn least(&self, [e, n]: [f64; 2], items: usize, mut least: f64, distance: impl Fn(usize) -> f64) -> f64 {
        // A millimetre under the circle's own distance: the rounding of the two never passes over a nearer item.
        let floor = |(c, r): &([f64; 2], f64)| (c[0] - e).hypot(c[1] - n) - r - 1e-3;
        let first =
            (0..self.circles.len()).min_by(|&a, &b| floor(&self.circles[a]).total_cmp(&floor(&self.circles[b])));
        for run in first.into_iter().chain((0..self.circles.len()).filter(|&k| Some(k) != first)) {
            if floor(&self.circles[run]) < least {
                least = (run * RUN..((run + 1) * RUN).min(items)).map(&distance).fold(least, f64::min);
            }
        }
        least
    }
}

/// [`distance_to`] a line asked many times.
pub struct Nearest<'a> {
    line: &'a [[f64; 2]],
    runs: Runs,
}

impl<'a> Nearest<'a> {
    pub fn new(line: &'a [[f64; 2]]) -> Self {
        Nearest { line, runs: Runs::new(line.len().saturating_sub(1), |i| [line[i], line[i + 1]]) }
    }

    pub fn distance(&self, e: f64, n: f64) -> f64 {
        if self.line.len() < 2 {
            return distance_to(self.line, e, n);
        }
        let line = self.line;
        self.runs.least([e, n], line.len() - 1, f64::INFINITY, |i| segment(line[i], line[i + 1], e, n))
    }
}

/// The cells of a grid within `reach` of a line, for a quick test of the points a corridor keeps. A cell is in when its
/// middle lies within `reach` plus half its diagonal of a point of the line sampled at the cell's size: it keeps every
/// point within `reach` and some a cell further.
pub struct Corridor {
    origin: [f64; 2],
    cell: f64,
    columns: usize,
    rows: usize,
    inside: Vec<bool>,
}

impl Corridor {
    pub fn new(line: &[[f64; 2]], reach: f64, cell: f64) -> Self {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in line {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - reach - cell);
                hi[k] = hi[k].max(p[k] + reach + cell);
            }
        }
        let size = |k: usize| (((hi[k] - lo[k]) / cell).ceil() as usize).max(1);
        let (columns, rows) = if line.is_empty() { (0, 0) } else { (size(0), size(1)) };
        let mut inside = vec![false; columns * rows];
        let radius = reach + cell * std::f64::consts::FRAC_1_SQRT_2 + cell / 2.;
        // The line sampled every half cell, each sample marking the cells about it.
        let mut samples = Vec::new();
        for w in line.windows(2) {
            let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / (cell / 2.)).ceil().max(1.) as usize;
            samples.extend((0..steps).map(|i| {
                let f = i as f64 / steps as f64;
                [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f]
            }));
        }
        samples.extend(line.last().copied());
        let span = (radius / cell).ceil() as isize;
        for p in samples {
            let (c, r) = (((p[0] - lo[0]) / cell) as isize, ((p[1] - lo[1]) / cell) as isize);
            for dr in -span..=span {
                for dc in -span..=span {
                    let (cc, rr) = (c + dc, r + dr);
                    if cc < 0 || rr < 0 || cc as usize >= columns || rr as usize >= rows {
                        continue;
                    }
                    let middle = [lo[0] + (cc as f64 + 0.5) * cell, lo[1] + (rr as f64 + 0.5) * cell];
                    if (middle[0] - p[0]).hypot(middle[1] - p[1]) <= radius {
                        inside[rr as usize * columns + cc as usize] = true;
                    }
                }
            }
        }
        Self { origin: lo, cell, columns, rows, inside }
    }

    pub fn contains(&self, e: f64, n: f64) -> bool {
        let (c, r) = ((e - self.origin[0]) / self.cell, (n - self.origin[1]) / self.cell);
        c >= 0.
            && r >= 0.
            && (c as usize) < self.columns
            && (r as usize) < self.rows
            && self.inside[r as usize * self.columns + c as usize]
    }
}

/// Drops the trees and shrubs whose centre lies within `road_half_width - `[`SHRUB_CLEARANCE`] m of the line: the build's
/// clearing (`clearing::clear`) holds them off the paved edge it knows. Trees went at `road_half_width + 1` (5.5 m), about
/// 2.5 m past the paved edge: Chevron 9.0-10.0 and 3.0-3.2 km lost 100 of the 355 LiDAR trees within 8 m of the edge, the
/// trunks 1-3 m from the asphalt the video has all along (/tmp/spa26/woods/MEASURE.md).
pub fn off_road(trees: Vec<TreePlacement>, line: &[[f64; 2]], road_half_width: f64) -> Vec<TreePlacement> {
    trees.into_iter().filter(|t| distance_to(line, t.e, t.n) > road_half_width - SHRUB_CLEARANCE).collect()
}

/// A plant's centre lies this many metres inside the road's half width at the least (3 m for 4.5).
pub const SHRUB_CLEARANCE: f64 = 1.5;

/// Calls `each(points, block)` for each 250 m block within `half_width` of `line` (EPSG:3812 points) with the LAZ
/// `tiles`' points within [`MARGIN`] of the block that lie near the line. A tile is read when a block first needs it and
/// dropped once none after does.
pub fn each_block(
    tiles: &[PathBuf],
    line: &[[f64; 2]],
    half_width: f64,
    log: &dyn Fn(&str),
    mut each: impl FnMut(&[Point], [f64; 4]),
) -> Result<(), String> {
    let extents: Vec<[f64; 4]> = tiles.iter().map(|t| lidar::bounds(t)).collect::<Result<_, _>>()?;
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in line {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - half_width);
            hi[k] = hi[k].max(p[k] + half_width);
        }
    }
    let reach = half_width + BLOCK * std::f64::consts::FRAC_1_SQRT_2;
    let mut blocks = Vec::new();
    let mut e = (lo[0] / BLOCK).floor() * BLOCK;
    while e < hi[0] {
        let mut n = (lo[1] / BLOCK).floor() * BLOCK;
        while n < hi[1] {
            if distance_to(line, e + BLOCK / 2., n + BLOCK / 2.) <= reach {
                blocks.push([e, n, e + BLOCK, n + BLOCK]);
            }
            n += BLOCK;
        }
        e += BLOCK;
    }
    let touches = |t: &[f64; 4], b: &[f64; 4]| {
        t[0] < b[2] + MARGIN && t[2] >= b[0] - MARGIN && t[1] < b[3] + MARGIN && t[3] >= b[1] - MARGIN
    };
    // Only points near the line are kept in memory.
    let corridor = Corridor::new(line, half_width + MARGIN + 5., 5.);
    let near = |p: &Point| corridor.contains(p.e, p.n);
    let mut loaded: Vec<Option<Vec<Point>>> = vec![None; tiles.len()];
    for (k, block) in blocks.iter().enumerate() {
        let mut points = Vec::new();
        for (t, extent) in extents.iter().enumerate() {
            if !touches(extent, block) {
                continue;
            }
            if loaded[t].is_none() {
                log(&format!("reading {}", tiles[t].display()));
                loaded[t] = Some(lidar::read(
                    &tiles[t],
                    [extent[0] - 1., extent[1] - 1., extent[2] + 1., extent[3] + 1.],
                    near,
                )?);
            }
            let tile = loaded[t].as_ref().expect("loaded");
            let area = [block[0] - MARGIN, block[1] - MARGIN, block[2] + MARGIN, block[3] + MARGIN];
            points.extend(tile.iter().filter(|p| p.e >= area[0] && p.e < area[2] && p.n >= area[1] && p.n < area[3]));
        }
        each(&points, *block);
        for (t, extent) in extents.iter().enumerate() {
            if !blocks[k + 1..].iter().any(|b| touches(extent, b)) {
                loaded[t] = None;
            }
        }
    }
    Ok(())
}

/// The trees within `half_width` of `line` (EPSG:3812 points) from the LAZ `tiles`, off the road (see [`off_road`]).
/// Shrubs (`shrubs`) are kept within `shrub_reach` of the line, none for 0. Heights are above the tiles' own ground; `fallback` is used in blocks without any.
pub fn place(
    tiles: &[PathBuf],
    line: &[[f64; 2]],
    half_width: f64,
    road_half_width: f64,
    shrub_reach: f64,
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
    log: &dyn Fn(&str),
) -> Result<Vec<TreePlacement>, String> {
    let mut all = Vec::new();
    each_block(tiles, line, half_width, log, |points, block| {
        let (found, canopy) = detect_with_canopy(points, block, fallback);
        if let Some(c) = canopy {
            let (canopy, covered) = c.cover(block, &found);
            log(&format!(
                "block {:.0} {:.0}: canopy {:.0} %, {:.0} % of it under placed crowns, {} trees",
                block[0],
                block[1],
                canopy * 100.,
                covered * 100.,
                found.len()
            ));
        }
        all.extend(found);
        if shrub_reach > 0. {
            all.extend(shrubs::detect(points, block, MARGIN, fallback));
        }
    })?;
    all.retain(|t| {
        let reach = match (t.kind, t.fill) {
            (Kind::Shrub, true) => shrub_reach.min(shrubs::UNDERSTOREY_REACH),
            (Kind::Shrub, false) => shrub_reach,
            _ => half_width,
        };
        distance_to(line, t.e, t.n) <= reach
    });
    Ok(off_road(all, line, road_half_width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_of_a_line_is_the_scans_to_the_bit() {
        // A winding line of 500 points and queries on it, beside it and far from it.
        let line: Vec<[f64; 2]> =
            (0..500).map(f64::from).map(|k| [k * 7.3 + 40. * (k * 0.21).sin(), 300. * (k * 0.05).cos()]).collect();
        let near = Nearest::new(&line);
        for k in 0..4000 {
            let k = f64::from(k);
            let (e, n) = (k * 1.37 - 800. + 900. * (k * 0.7).sin(), 2500. * (k * 0.013).sin() + (k * 3.1).cos());
            assert_eq!(near.distance(e, n).to_bits(), distance_to(&line, e, n).to_bits(), "{e} {n}");
        }
        assert_eq!(Nearest::new(&line[..1]).distance(3., 4.), distance_to(&line[..1], 3., 4.));
        assert_eq!(Nearest::new(&[]).distance(3., 4.), f64::INFINITY);
    }

    #[test]
    fn the_corridor_keeps_every_point_within_reach_and_none_far_off() {
        let line = [[0., 0.], [100., 0.], [100., 80.]];
        let corridor = Corridor::new(&line, 20., 5.);
        for i in 0..2000 {
            let (e, n) = (-60. + (i % 50) as f64 * 4.4, -60. + (i / 50) as f64 * 5.3);
            let d = distance_to(&line, e, n);
            if d <= 20. {
                assert!(corridor.contains(e, n), "({e}, {n}) at {d:.1} m");
            }
            if d > 20. + 5. * 2f64.sqrt() + 2.5 {
                assert!(!corridor.contains(e, n), "({e}, {n}) at {d:.1} m");
            }
        }
    }

    /// A tiny deterministic generator in [0, 1).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    const ORIGIN: [f64; 2] = [250_000., 120_000.];

    /// A 100 m square: sloping ground (class 2, 6.8 pts/m²) and trees (class 4) as cones/ellipsoids. A conifer's
    /// pulses stop in the crown (ground points only outside it); a broadleaf's mostly pass: only a fifth of the
    /// pulses inside its crown are returned from it.
    fn cloud(trees: &[(f64, f64, f64, f64, bool)]) -> Vec<Point> {
        let mut rng = Rng(7);
        let slope = |e: f64| 300. + (e - ORIGIN[0]) * 0.05;
        let mut points = Vec::new();
        for _ in 0..(100. * 100. * 6.8) as usize {
            let (e, n) = (ORIGIN[0] + rng.next() * 100., ORIGIN[1] + rng.next() * 100.);
            let mut top: Option<f64> = None;
            let mut see_through = false;
            for &(te, tn, h, r, broadleaf) in trees {
                let d = ((e - te).powi(2) + (n - tn).powi(2)).sqrt();
                if d < r {
                    let y =
                        if broadleaf { h * 0.55 + h * 0.45 * (1. - (d / r).powi(2)).sqrt() } else { h * (1. - d / r) };
                    if y > 1. && top.is_none_or(|t| y > t) {
                        top = Some(y);
                        see_through = broadleaf;
                    }
                }
            }
            let g = slope(e);
            match top {
                Some(y) if !(see_through && rng.next() < 0.8) => {
                    points.push(Point { e, n, z: (g + y) as f32, class: lidar::HIGH_VEGETATION, intensity: 0 })
                }
                Some(_) => points.push(Point { e, n, z: g as f32, class: lidar::GROUND, intensity: 0 }),
                None => points.push(Point { e, n, z: g as f32, class: lidar::GROUND, intensity: 0 }),
            }
        }
        points
    }

    fn core() -> [f64; 4] {
        [ORIGIN[0] + 10., ORIGIN[1] + 10., ORIGIN[0] + 90., ORIGIN[1] + 90.]
    }

    #[test]
    fn two_conifers_and_a_see_through_broadleaf_are_recovered() {
        let spec = [
            (ORIGIN[0] + 30., ORIGIN[1] + 30., 25., 3.5, false),
            (ORIGIN[0] + 70., ORIGIN[1] + 40., 18., 3., false),
            (ORIGIN[0] + 50., ORIGIN[1] + 70., 20., 6., true),
        ];
        let trees = detect(&cloud(&spec), core(), None);
        assert_eq!(trees.len(), 3, "{trees:?}");
        for &(e, n, h, _, broadleaf) in &spec {
            let t = trees
                .iter()
                .find(|t| (t.e - e).hypot(t.n - n) < 0.5)
                .unwrap_or_else(|| panic!("no tree at {e} {n}: {trees:?}"));
            assert!((t.height - h).abs() < 1., "height {} for {h}", t.height);
            assert_eq!(t.kind, if broadleaf { Kind::Broadleaf } else { Kind::Conifer }, "{t:?}");
            assert!((t.ground_z - (300. + (t.e - ORIGIN[0]) * 0.05)).abs() < 0.3, "ground {}", t.ground_z);
            assert!(t.crown_radius > 1. && t.crown_radius < 8., "{t:?}");
        }
    }

    #[test]
    fn bushes_under_the_minimum_height_are_not_trees() {
        let spec = [(ORIGIN[0] + 50., ORIGIN[1] + 50., 2.5, 2., false)];
        assert!(detect(&cloud(&spec), core(), None).is_empty());
    }

    /// A roof: the ground points inside the box become class 1, 6 m up (a see-through crown over it returns from the roof).
    fn roof(mut points: Vec<Point>, [e0, n0, e1, n1]: [f64; 4]) -> Vec<Point> {
        for p in &mut points {
            if p.class == lidar::GROUND && p.e >= e0 && p.e < e1 && p.n >= n0 && p.n < n1 {
                *p = Point { class: lidar::OFF_GROUND, z: p.z + 6., ..*p };
            }
        }
        points
    }

    #[test]
    fn a_crown_over_a_roof_is_not_planted_but_one_beside_it_is() {
        let spec =
            [(ORIGIN[0] + 30., ORIGIN[1] + 30., 20., 3.5, false), (ORIGIN[0] + 70., ORIGIN[1] + 70., 20., 5., true)];
        let building = [ORIGIN[0] + 60., ORIGIN[1] + 60., ORIGIN[0] + 80., ORIGIN[1] + 80.];
        let trees = detect(&roof(cloud(&spec), building), core(), None);
        assert_eq!(trees.len(), 1, "{trees:?}");
        assert!((trees[0].e - (ORIGIN[0] + 30.)).abs() < 0.5);
        let bare = detect(&roof(cloud(&spec[..0]), building), core(), None);
        assert!(bare.is_empty(), "a roof alone is no tree: {bare:?}");
    }

    #[test]
    fn plants_on_the_road_are_dropped_and_a_tree_at_the_edge_stays() {
        let tree = |e, n| TreePlacement {
            e,
            n,
            ground_z: 0.,
            height: 20.,
            crown_radius: 3.,
            kind: Kind::Conifer,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
        };
        let line = [[0., 0.], [100., 0.]];
        // A tree 3.5 m from the line (about 1 m past the edge of a 5 m road) stays: the build holds it off the edge.
        let kept = off_road(vec![tree(50., 0.), tree(50., 2.5), tree(50., 3.5), tree(150., 0.)], &line, 4.5);
        assert_eq!(kept.iter().map(|t| (t.e, t.n)).collect::<Vec<_>>(), vec![(50., 3.5), (150., 0.)]);
        // Shrubs the same: dropped within 3 m of the line.
        let shrub = |n| TreePlacement { kind: Kind::Shrub, ..tree(50., n) };
        let kept = off_road(vec![shrub(2.5), shrub(3.5), shrub(5.)], &line, 4.5);
        assert_eq!(kept.iter().map(|t| t.n).collect::<Vec<_>>(), vec![3.5, 5.]);
    }
}
