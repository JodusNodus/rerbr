//! The near ground's land classes (`--ground-class DIR`): meadow, crop or stubble, ploughed soil, lawn and yard, one
//! byte a metre over the near tiles, from OSM land use (lawn, meadow, farmland, farmyard) where it speaks, else from the
//! orthophoto's colour averaged over a few metres (the picture is a classifier here, not the look). Each class is a
//! tiling photo of the pack (`detail`) the near ground blends per vertex; the orthophoto keeps its low-frequency
//! colour ([`soften`]). The woods' floor, banks and rock faces stay the slope and canopy weights `detail` has; the GPU
//! grass's cover map takes its grass from the classes (`meadow`).
use std::collections::HashMap;

/// Metres a class texel covers, the near tile's side in texels.
pub const TEXEL: f64 = 1.;
const SIDE: usize = 128;
/// The open ground's classes, in the order of [`Class`] as an index.
pub const OPEN: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Class {
    Meadow = 0,
    Crop = 1,
    Plough = 2,
    Lawn = 3,
    Yard = 4,
}

const CLASSES: [Class; OPEN] = [Class::Meadow, Class::Crop, Class::Plough, Class::Lawn, Class::Yard];
/// Texels with no class (under the paved strip and its margin): the verge classes' own, taken as meadow.
const NONE: u8 = 255;
/// Texels a yard grows over the road's shoulder and edge band to reach the asphalt ([`Map::settle`]).
const YARD_REACH: usize = 3;
/// A drive ([`Map::drives`]): bare ground of [`DRIVE_AREA`] texels, gone after [`DRIVE_WIDE`] rounds of taking its rim
/// off (no wider than twice that, metres); it is at a house when it comes within [`HOUSING`] m of a dwelling.
const HOUSING: f64 = 6.;
const DRIVE_AREA: std::ops::RangeInclusive<usize> = 6..=1500;
const DRIVE_WIDE: usize = 6;
/// A yard at a house that ends within this many texels of the road's shoulder is led to it ([`Map::leads`]).
const YARD_LEAD: usize = 6;
/// The colour the meadow and lawn tints keep (their luminance stays): at full colour the ground read B/R 0.52 against
/// Crequy's fields at about 0.7, chroma 53 against 36.
const OLIVE_KEEP: f32 = 0.35;

/// What the OSM zone under a texel says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Lawn = 1,
    Meadow = 2,
    Farm = 3,
    Yard = 4,
    /// A hand patch of bare soil.
    Soil = 5,
}

/// The class of ground this colour (raw orthophoto, summer, display RGB averaged over a few metres) is.
pub fn from_colour([r, g, b]: [f32; 3]) -> Class {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let sat = (most - least) / most.max(1.);
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if sat < 0.09 && (80. ..210.).contains(&luma) {
        Class::Yard
    } else if g >= r * 1.04 && g >= b * 1.12 {
        Class::Meadow
    } else if r >= g * 1.03 && luma < 140. {
        Class::Plough
    } else {
        Class::Crop
    }
}

/// A yard is level ground: on a face from [`YARD_LEVEL`].0 to .1 degrees its share turns to bare soil (plough). The
/// picture's pale bare ground on a cut is its earth or rock, and a yard there also took the woods' floor off: a grey gravel
/// slab on the cut at Chevron route 9715 m left (Street View: dark earth and mossy rock under brush).
pub const YARD_LEVEL: (f64, f64) = (15., 25.);

/// The corners' open shares (`[corner][class]`) on a face of `slope` degrees, its yard share turned to soil ([`YARD_LEVEL`]).
pub fn level_yards(open: [[f32; OPEN]; 3], slope: f64) -> [[f32; OPEN]; 3] {
    let t = ((slope - YARD_LEVEL.0) / (YARD_LEVEL.1 - YARD_LEVEL.0)).clamp(0., 1.) as f32;
    open.map(|mut o| {
        let moved = o[Class::Yard as usize] * t;
        o[Class::Yard as usize] -= moved;
        o[Class::Plough as usize] += moved;
        o
    })
}

/// Whether this colour (the orthophoto over 3 m) is bare ground: gravel, paving, dry soil. Not the grass's green, not
/// shade, not saturated. A gravel drive (Theux route 2441 m: 142 135 126) and a stubble field (1239 m: 145 136 123)
/// are one colour: what tells them apart is their shape and the house beside them ([`Map::drives`]).
fn bare([r, g, b]: [f32; 3]) -> bool {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    !(g >= r * 1.03 && g >= b * 1.10) && (115. ..215.).contains(&luma) && (most - least) / most.max(1.) < 0.14
}

/// The class a texel takes from its zone, its picture and whether its own 3 m of it is bare ([`bare`]). In a garden the
/// window's yard is paving only where the texel's own picture is: the 7 m window ran a drive's grey over the lawn about
/// it, a gravel yard over the whole plot (Theux route 4880 m left, a third of the plot's yard texels).
fn decide(zone: Option<Zone>, colour: Class, bare: bool) -> Class {
    match (zone, colour) {
        (Some(Zone::Yard), _) => Class::Yard,
        (Some(Zone::Soil), _) => Class::Plough,
        (Some(Zone::Lawn), Class::Yard) if bare => Class::Yard,
        (Some(Zone::Lawn), _) => Class::Lawn,
        (Some(Zone::Meadow), Class::Yard) => Class::Meadow,
        (Some(Zone::Meadow), _) => Class::Meadow,
        (Some(Zone::Farm), Class::Yard) => Class::Crop,
        _ => colour,
    }
}

struct Tile {
    colour: Vec<u8>,
    zone: Vec<u8>,
    class: Vec<u8>,
    /// The texel's own picture is bare ground ([`bare`]), and a dwelling stands within [`HOUSING`] m of it.
    bare: Vec<bool>,
    housing: Vec<bool>,
    /// The field (plough or crop, 1 + index into [`Map::fields`]) a texel belongs to, 0 for none.
    field: Vec<u32>,
    /// The open classes' shares on a coarse grid ([`SOFT_CELL`] m), blurred over [`SOFT_BLUR`] m across tiles
    /// (see [`Map::soften`]): the layers' far blend samples this instead of the crisp texels.
    soft: Vec<[f32; OPEN]>,
}

/// Metres a soft-grid cell covers (cells per tile side) and the blur radius over it, in cells: the layers' far blend
/// runs parcels together over twice this many metres (the height mix shows a sixth of the weights' span).
const SOFT_CELL: f64 = 2.;
const SOFT_SIDE: usize = SIDE / SOFT_CELL as usize;
const SOFT_BLUR: usize = 16;

/// A field of plough or crop: its long axis, how elongated it is and a seed from its centre, the same in any build.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// Direction of the long axis, radians from east.
    pub angle: f32,
    pub seed: u32,
}

/// The class map over the near tiles (cells of [`SIDE`] metres on world multiples).
pub struct Map {
    tiles: HashMap<(i64, i64), Tile>,
    fields: Vec<Field>,
    /// The drives found ([`Map::drives`]) and their texels.
    pub drives: (usize, usize),
}

impl Map {
    pub fn new() -> Map {
        Map { tiles: HashMap::new(), fields: Vec::new(), drives: (0, 0) }
    }

    /// Adds the near tile `cell` from its picture (`w` x `h` RGBA rows from the north over the `side` metres square at
    /// `corner`, the tile plus its margin). Pixels whose centre `blocked` says are the paved strip's are left out.
    pub fn add(
        &mut self,
        cell: (i64, i64),
        rgba: &[u8],
        w: u32,
        corner: [f64; 2],
        side: f64,
        blocked: &dyn Fn(f64, f64) -> bool,
    ) {
        let per_pixel = side / f64::from(w);
        let origin = [cell.0 as f64 * SIDE as f64, cell.1 as f64 * SIDE as f64];
        // The picture's mean colour per texel over the tile and a margin of 3 texels, excluding shade and the strip.
        let reach = 3i64;
        let n = SIDE as i64 + 2 * reach;
        let mut sum = vec![[0f32; 4]; (n * n) as usize];
        for py in 0..(rgba.len() / 4 / w as usize) {
            let north = corner[1] + side - (py as f64 + 0.5) * per_pixel;
            let ty = ((north - origin[1]) / TEXEL).floor() as i64 + reach;
            if !(0..n).contains(&ty) {
                continue;
            }
            for px in 0..w as usize {
                let east = corner[0] + (px as f64 + 0.5) * per_pixel;
                let tx = ((east - origin[0]) / TEXEL).floor() as i64 + reach;
                if !(0..n).contains(&tx) {
                    continue;
                }
                let i = (py * w as usize + px) * 4;
                let c = [f32::from(rgba[i]), f32::from(rgba[i + 1]), f32::from(rgba[i + 2])];
                let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                if luma < 45. || blocked(east, north) {
                    continue;
                }
                let s = &mut sum[(ty * n + tx) as usize];
                for k in 0..3 {
                    s[k] += c[k];
                }
                s[3] += 1.;
            }
        }
        let tile = self.tiles.entry(cell).or_insert_with(|| Tile {
            colour: vec![NONE; SIDE * SIDE],
            zone: vec![0; SIDE * SIDE],
            class: vec![NONE; SIDE * SIDE],
            bare: vec![false; SIDE * SIDE],
            housing: vec![false; SIDE * SIDE],
            field: vec![0; SIDE * SIDE],
            soft: Vec::new(),
        });
        for ty in 0..SIDE as i64 {
            for tx in 0..SIDE as i64 {
                // The texel's own colour, over 3 m: a drive is narrower than the class's window.
                let mut own = [0f32; 4];
                for (dy, dx) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dy, dx))) {
                    let s = sum[((ty + reach + dy) * n + tx + reach + dx) as usize];
                    for k in 0..4 {
                        own[k] += s[k];
                    }
                }
                tile.bare[(ty as usize) * SIDE + tx as usize] =
                    own[3] >= 4. && bare([own[0] / own[3], own[1] / own[3], own[2] / own[3]]);
                // Window of 7 x 7 texels, a few metres.
                let mut acc = [0f32; 4];
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let s = sum[((ty + reach + dy) * n + tx + reach + dx) as usize];
                        for k in 0..4 {
                            acc[k] += s[k];
                        }
                    }
                }
                if acc[3] >= 8. {
                    let colour = from_colour([acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3]]);
                    tile.colour[(ty as usize) * SIDE + tx as usize] = colour as u8;
                }
            }
        }
    }

    /// Paints OSM `zones` (biggest first, so the smallest wins) over the tiles they cross.
    pub fn zones<'a>(&mut self, rings: impl Iterator<Item = (&'a [[f64; 2]], u8)>) {
        for (ring, zone) in rings {
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in ring {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let (cx0, cx1) = ((lo[0] / SIDE as f64).floor() as i64, (hi[0] / SIDE as f64).floor() as i64);
            let (cy0, cy1) = ((lo[1] / SIDE as f64).floor() as i64, (hi[1] / SIDE as f64).floor() as i64);
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    let Some(tile) = self.tiles.get_mut(&(cx, cy)) else { continue };
                    let origin = [cx as f64 * SIDE as f64, cy as f64 * SIDE as f64];
                    for ty in 0..SIDE {
                        let y = origin[1] + (ty as f64 + 0.5) * TEXEL;
                        if y < lo[1] || y > hi[1] {
                            continue;
                        }
                        // Crossings of the ring with this row.
                        let mut xs: Vec<f64> = Vec::new();
                        let mut j = ring.len() - 1;
                        for i in 0..ring.len() {
                            let (a, b) = (ring[i], ring[j]);
                            if (a[1] > y) != (b[1] > y) {
                                xs.push((b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]);
                            }
                            j = i;
                        }
                        xs.sort_by(|a, b| a.total_cmp(b));
                        for pair in xs.chunks_exact(2) {
                            let t0 = ((pair[0] - origin[0]) / TEXEL - 0.5).ceil().max(0.) as usize;
                            let t1 =
                                (((pair[1] - origin[0]) / TEXEL - 0.5).floor() + 1.).clamp(0., SIDE as f64) as usize;
                            for tx in t0..t1 {
                                tile.zone[ty * SIDE + tx] = zone;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Marks the texels with one of `dwellings` (outlines) within [`HOUSING`] m; no texel in a building of `footprints`
    /// is bare ground (a roof is as grey as a yard).
    pub fn housing(&mut self, dwellings: &[Vec<[f64; 2]>], footprints: &[Vec<[f64; 2]>]) {
        let side = SIDE as i64;
        let mut over = |ring: &[[f64; 2]], reach: f64, set: &mut dyn FnMut(&mut Tile, usize, f64, f64)| {
            let b = crate::trees::bounds(ring);
            let texels =
                |lo: f64, hi: f64| ((lo - reach) / TEXEL).floor() as i64..=((hi + reach) / TEXEL).floor() as i64;
            for ty in texels(b[1], b[3]) {
                for tx in texels(b[0], b[2]) {
                    if let Some(tile) = self.tiles.get_mut(&(tx.div_euclid(side), ty.div_euclid(side))) {
                        let at = ty.rem_euclid(side) as usize * SIDE + tx.rem_euclid(side) as usize;
                        set(tile, at, (tx as f64 + 0.5) * TEXEL, (ty as f64 + 0.5) * TEXEL);
                    }
                }
            }
        };
        for ring in dwellings {
            over(ring, HOUSING, &mut |tile, at, x, y| {
                tile.housing[at] |= crate::trees::distance_to(ring, x, y) <= HOUSING;
            });
        }
        for ring in footprints {
            over(ring, 0., &mut |tile, at, x, y| {
                tile.bare[at] &= !crate::yards::inside(ring, [x, y]);
            });
        }
    }

    /// Drives, which the class's window of 7 m blurs into the lawn about them: a patch of bare ground ([`bare`]) no
    /// bigger or wider than a drive that runs from a house ([`Map::housing`]) to the road's shoulder, either end by way
    /// of a yard the picture found. A field of stubble is the same colour and too big; the pale blots of a dry meadow
    /// are drive-sized, and where the road or a track and a house 25 m off were enough, 527 of them drew as gravel along
    /// Theux, blots of it in the fields at 1215 m (a track is OSM's yard: it leads on nothing).
    fn drives(&mut self, level: &dyn Fn(f64, f64) -> u8) {
        use std::collections::HashSet;
        type Texel = (i64, i64);
        let side = SIDE as i64;
        let mut cells: Vec<Texel> = self.tiles.keys().copied().collect();
        cells.sort_unstable();
        let around = |(tx, ty): Texel| [(tx + 1, ty), (tx - 1, ty), (tx, ty + 1), (tx, ty - 1)];
        let shoulder = |q: Texel| level((q.0 as f64 + 0.5) * TEXEL, (q.1 as f64 + 0.5) * TEXEL) >= 1;
        let housed = |map: &Map, p: Texel| map.texel(p.0, p.1).is_some_and(|(t, i)| t.housing[i]);
        let open = |map: &Map, p: Texel| {
            map.texel(p.0, p.1).is_some_and(|(t, i)| t.bare[i] && t.class[i] != NONE && t.class[i] != Class::Yard as u8)
        };
        // A yard the picture found (not OSM's), and whether it comes to a house and to the shoulder.
        let found = |map: &Map, p: Texel| {
            map.texel(p.0, p.1).is_some_and(|(t, i)| t.class[i] == Class::Yard as u8 && t.zone[i] != Zone::Yard as u8)
        };
        let mut yards: HashMap<Texel, [bool; 2]> = HashMap::new();
        let mut seen: HashSet<Texel> = HashSet::new();
        for cell in cells {
            for at in 0..SIDE * SIDE {
                let start = (cell.0 * side + (at % SIDE) as i64, cell.1 * side + (at / SIDE) as i64);
                if !open(self, start) || !seen.insert(start) {
                    continue;
                }
                let (mut patch, mut stack) = (vec![start], vec![start]);
                // Whether it comes to a house and to the road's shoulder.
                let mut joins = [false; 2];
                while let Some(p) = stack.pop() {
                    joins[0] |= housed(self, p);
                    for q in around(p) {
                        joins[1] |= shoulder(q);
                        if open(self, q) && seen.insert(q) {
                            patch.push(q);
                            stack.push(q);
                        }
                        if !found(self, q) {
                            continue;
                        }
                        let yard = yards.get(&q).copied().unwrap_or_else(|| {
                            let (mut all, mut stack, mut joins) = (HashSet::from([q]), vec![q], [false; 2]);
                            while let Some(p) = stack.pop() {
                                joins[0] |= housed(self, p);
                                for r in around(p) {
                                    joins[1] |= shoulder(r);
                                    if all.len() < 5000 && found(self, r) && all.insert(r) {
                                        stack.push(r);
                                    }
                                }
                            }
                            yards.extend(all.into_iter().map(|p| (p, joins)));
                            joins
                        });
                        joins = [joins[0] || yard[0], joins[1] || yard[1]];
                    }
                }
                if joins != [true; 2] || !DRIVE_AREA.contains(&patch.len()) {
                    continue;
                }
                let mut left: HashSet<Texel> = patch.iter().copied().collect();
                for _ in 0..DRIVE_WIDE {
                    left = left.iter().copied().filter(|&p| around(p).iter().all(|q| left.contains(q))).collect();
                }
                if left.is_empty() {
                    self.drives = (self.drives.0 + 1, self.drives.1 + patch.len());
                    for (tx, ty) in patch {
                        let tile = self.tiles.get_mut(&(tx.div_euclid(side), ty.div_euclid(side))).expect("a tile");
                        tile.class[ty.rem_euclid(side) as usize * SIDE + tx.rem_euclid(side) as usize] =
                            Class::Yard as u8;
                    }
                }
            }
        }
    }

    /// A yard at a house is driven onto from the road: one that ends up to [`YARD_LEAD`] m short of the shoulder (the
    /// class's window blurs its last metres into the lawn, or the paving narrows to a drive there) gets a strip of yard
    /// 3 m wide along the shortest way over open ground. Theux route 4900 m: Street View's block paving and a concrete
    /// drive meet the asphalt, ours stopped at a band of lawn 2 m before it.
    fn leads(&mut self, level: &dyn Fn(f64, f64) -> u8) {
        use std::collections::{HashSet, VecDeque};
        type Texel = (i64, i64);
        let side = SIDE as i64;
        let mut cells: Vec<Texel> = self.tiles.keys().copied().collect();
        cells.sort_unstable();
        let around = |(tx, ty): Texel| [(tx + 1, ty), (tx - 1, ty), (tx, ty + 1), (tx, ty - 1)];
        let shoulder = |q: Texel| level((q.0 as f64 + 0.5) * TEXEL, (q.1 as f64 + 0.5) * TEXEL) >= 1;
        let class = |map: &Map, p: Texel| map.texel(p.0, p.1).map_or(NONE, |(t, i)| t.class[i]);
        let housed = |map: &Map, p: Texel| map.texel(p.0, p.1).is_some_and(|(t, i)| t.housing[i]);
        let mut seen: HashSet<Texel> = HashSet::new();
        let mut strips: Vec<Texel> = Vec::new();
        for cell in cells {
            for at in 0..SIDE * SIDE {
                let start = (cell.0 * side + (at % SIDE) as i64, cell.1 * side + (at / SIDE) as i64);
                if class(self, start) != Class::Yard as u8 || !seen.insert(start) {
                    continue;
                }
                let (mut yard, mut stack, mut joins) = (vec![start], vec![start], [false; 2]);
                while let Some(p) = stack.pop() {
                    joins[0] |= housed(self, p);
                    for q in around(p) {
                        joins[1] |= shoulder(q);
                        if class(self, q) == Class::Yard as u8 && seen.insert(q) {
                            yard.push(q);
                            stack.push(q);
                        }
                    }
                }
                if joins != [true, false] {
                    continue;
                }
                // Breadth first from the yard over open ground to the first texel beside the shoulder.
                let mut from: HashMap<Texel, Texel> = HashMap::new();
                let mut queue: VecDeque<(Texel, usize)> = yard.iter().map(|&p| (p, 0)).collect();
                let mut end = None;
                while let Some((p, depth)) = queue.pop_front() {
                    if depth > 0 && around(p).into_iter().any(shoulder) {
                        end = Some(p);
                        break;
                    }
                    for q in around(p).into_iter().filter(|_| depth < YARD_LEAD) {
                        let open = !matches!(class(self, q), c if c == NONE || c == Class::Yard as u8);
                        if open && !from.contains_key(&q) {
                            from.insert(q, p);
                            queue.push_back((q, depth + 1));
                        }
                    }
                }
                self.drives.0 += usize::from(end.is_some());
                while let Some(p) = end {
                    strips.push(p);
                    strips.extend(around(p));
                    end = from.get(&p).copied();
                }
            }
        }
        for p in strips {
            if !matches!(class(self, p), c if c == NONE || c == Class::Yard as u8) {
                let tile = self.tiles.get_mut(&(p.0.div_euclid(side), p.1.div_euclid(side))).expect("a tile");
                tile.class[p.1.rem_euclid(side) as usize * SIDE + p.0.rem_euclid(side) as usize] = Class::Yard as u8;
                self.drives.1 += 1;
            }
        }
    }

    /// Settles every texel's class from its zone and its picture. `level` says how near the paved strip a point is
    /// ([`Strip::level`]): within 0.6 m of its edge a texel has no class (the verge, which takes meadow's photo and
    /// grass), within 2 m a yard or plough the picture finds without OSM's say-so is the road's shoulder, so meadow.
    pub fn settle(&mut self, level: &dyn Fn(f64, f64) -> u8) {
        for (cell, tile) in &mut self.tiles {
            let origin = [cell.0 as f64 * SIDE as f64, cell.1 as f64 * SIDE as f64];
            for ty in 0..SIDE {
                for tx in 0..SIDE {
                    let at = ty * SIDE + tx;
                    let (x, y) = (origin[0] + (tx as f64 + 0.5) * TEXEL, origin[1] + (ty as f64 + 0.5) * TEXEL);
                    let zone = match tile.zone[at] {
                        1 => Some(Zone::Lawn),
                        2 => Some(Zone::Meadow),
                        3 => Some(Zone::Farm),
                        4 => Some(Zone::Yard),
                        5 => Some(Zone::Soil),
                        _ => None,
                    };
                    let colour = match tile.colour[at] {
                        NONE => Class::Meadow,
                        c => CLASSES[c as usize],
                    };
                    let near = level(x, y);
                    let mut class = decide(zone, colour, tile.bare[at]);
                    // The shoulder's pale soil and gravel read as plough or yard in the photo: grass verge, unless OSM says so.
                    let said = matches!(zone, Some(Zone::Yard | Zone::Soil));
                    if near >= 1 && matches!(class, Class::Yard | Class::Plough) && !said {
                        class = Class::Meadow;
                    }
                    tile.class[at] = if near >= 2 { NONE } else { class as u8 };
                }
            }
        }
        self.drives(level);
        self.leads(level);
        // A yard behind the shoulder reaches the road: a drive ends at the asphalt, not at a band of verge 2 m before it
        // (Theux route 2441 and 4874 m; the user, 8 Dec 2026: "driveways dont all connect well"). The shoulder's and
        // the edge band's texels beside a yard texel become yard, a texel a round.
        for _ in 0..YARD_REACH {
            let mut grown: Vec<((i64, i64), usize)> = Vec::new();
            for (cell, tile) in &self.tiles {
                let origin = [cell.0 * SIDE as i64, cell.1 * SIDE as i64];
                for at in (0..SIDE * SIDE).filter(|&at| tile.class[at] != Class::Yard as u8) {
                    let (tx, ty) = (origin[0] + (at % SIDE) as i64, origin[1] + (at / SIDE) as i64);
                    let near = level((tx as f64 + 0.5) * TEXEL, (ty as f64 + 0.5) * TEXEL);
                    let yard = |(dx, dy): (i64, i64)| {
                        self.texel(tx + dx, ty + dy).is_some_and(|(t, i)| t.class[i] == Class::Yard as u8)
                    };
                    if (1..3).contains(&near) && [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().any(yard) {
                        grown.push((*cell, at));
                    }
                }
            }
            for (cell, at) in grown {
                self.tiles.get_mut(&cell).expect("a tile of the map").class[at] = Class::Yard as u8;
            }
        }
        self.label();
    }

    fn texel(&self, tx: i64, ty: i64) -> Option<(&Tile, usize)> {
        let tile = self.tiles.get(&(tx.div_euclid(SIDE as i64), ty.div_euclid(SIDE as i64)))?;
        Some((tile, ty.rem_euclid(SIDE as i64) as usize * SIDE + tx.rem_euclid(SIDE as i64) as usize))
    }

    /// Labels the connected texels of plough and of crop (a flood fill across tiles) and fits each field's long axis from
    /// its second moments; a small or round one takes a direction from its seed.
    fn label(&mut self) {
        self.fields.clear();
        let mut cells: Vec<(i64, i64)> = self.tiles.keys().copied().collect();
        cells.sort_unstable();
        let side = SIDE as i64;
        for cell in cells {
            for at in 0..SIDE * SIDE {
                let tile = &self.tiles[&cell];
                let class = tile.class[at];
                if tile.field[at] != 0 || !(class == Class::Crop as u8 || class == Class::Plough as u8) {
                    continue;
                }
                let id = self.fields.len() as u32 + 1;
                let start = (cell.0 * side + (at % SIDE) as i64, cell.1 * side + (at / SIDE) as i64);
                let mut stack = vec![start];
                self.tiles.get_mut(&cell).expect("tile").field[at] = id;
                let (mut n, mut sx, mut sy, mut sxx, mut sxy, mut syy) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
                while let Some((tx, ty)) = stack.pop() {
                    let (x, y) = ((tx - start.0) as f64, (ty - start.1) as f64);
                    n += 1.;
                    sx += x;
                    sy += y;
                    sxx += x * x;
                    sxy += x * y;
                    syy += y * y;
                    for (nx, ny) in [(tx + 1, ty), (tx - 1, ty), (tx, ty + 1), (tx, ty - 1)] {
                        let Some((t, i)) = self.texel(nx, ny) else { continue };
                        if t.class[i] != class || t.field[i] != 0 {
                            continue;
                        }
                        let key = (nx.div_euclid(side), ny.div_euclid(side));
                        self.tiles.get_mut(&key).expect("tile").field[i] = id;
                        stack.push((nx, ny));
                    }
                }
                let (mx, my) = (sx / n, sy / n);
                let (cxx, cxy, cyy) = (sxx / n - mx * mx, sxy / n - mx * my, syy / n - my * my);
                let seed = crate::soil::hash(
                    (start.0 as f64 + mx).round() as i64,
                    (start.1 as f64 + my).round() as i64,
                    class as u32,
                );
                let spread = ((cxx - cyy) * 0.5).hypot(cxy);
                let (major, minor) = ((cxx + cyy) * 0.5 + spread, (cxx + cyy) * 0.5 - spread);
                let angle = if n >= 300. && major > 1.5 * minor.max(1.) {
                    (0.5 * (2. * cxy).atan2(cxx - cyy)) as f32
                } else {
                    seed as f32 / u32::MAX as f32 * std::f32::consts::PI
                };
                self.fields.push(Field { angle, seed });
            }
        }
    }

    /// Blurs every tile's classes onto its soft grid ([`SOFT_CELL`] m cells of open-class shares, box-blurred over
    /// [`SOFT_BLUR`] cells across tiles): the layers sample this past the roadside instead of the crisp texels, so
    /// neighbouring parcels blend over a wide band instead of flipping at their borders. Call after [`Map::settle`].
    pub fn soften(&mut self) {
        let per = SOFT_CELL as i64;
        let r = SOFT_BLUR as i64;
        // First the coarse means: each cell the mean one-hot of its texels (unclassed counts as meadow, as in shares).
        let mut cells: Vec<(i64, i64)> = self.tiles.keys().copied().collect();
        cells.sort_unstable();
        for cell in &cells {
            let mut soft = vec![[0f32; OPEN]; SOFT_SIDE * SOFT_SIDE];
            let tile = &self.tiles[cell];
            for (i, s) in soft.iter_mut().enumerate() {
                let (cx, cy) = (i % SOFT_SIDE, i / SOFT_SIDE);
                let mut n = 0.;
                for dy in 0..per {
                    for dx in 0..per {
                        let tx = (cx as i64 * per + dx) as usize;
                        let ty = (cy as i64 * per + dy) as usize;
                        if tx < SIDE && ty < SIDE {
                            s[match tile.class[ty * SIDE + tx] {
                                NONE => 0,
                                c => c as usize,
                            }] += 1.;
                            n += 1.;
                        }
                    }
                }
                if n > 0. {
                    s.iter_mut().for_each(|v| *v /= n);
                } else {
                    s[0] = 1.;
                }
            }
            self.tiles.get_mut(cell).expect("tile").soft = soft;
        }
        // Then a separable box blur across tiles (a point off the map reads as meadow, as in shares).
        let at = |grids: &HashMap<(i64, i64), Vec<[f32; OPEN]>>, gx: i64, gy: i64| -> [f32; OPEN] {
            grids
                .get(&(gx.div_euclid(SOFT_SIDE as i64), gy.div_euclid(SOFT_SIDE as i64)))
                .map(|t| {
                    t[gy.rem_euclid(SOFT_SIDE as i64) as usize * SOFT_SIDE + gx.rem_euclid(SOFT_SIDE as i64) as usize]
                })
                .unwrap_or([1., 0., 0., 0., 0.])
        };
        // The coarse grids first, so the blur reads across tiles.
        let mut coarse: HashMap<(i64, i64), Vec<[f32; OPEN]>> = HashMap::new();
        for cell in &cells {
            coarse.insert(*cell, self.tiles[cell].soft.clone());
        }
        let mut horiz: HashMap<(i64, i64), Vec<[f32; OPEN]>> = HashMap::new();
        for cell in &cells {
            let mut out = vec![[0f32; OPEN]; SOFT_SIDE * SOFT_SIDE];
            for (i, s) in out.iter_mut().enumerate() {
                let (gx, gy) = (
                    cell.0 * SOFT_SIDE as i64 + (i % SOFT_SIDE) as i64,
                    cell.1 * SOFT_SIDE as i64 + (i / SOFT_SIDE) as i64,
                );
                for d in -r..=r {
                    let v = at(&coarse, gx + d, gy);
                    for k in 0..OPEN {
                        s[k] += v[k];
                    }
                }
                s.iter_mut().for_each(|v| *v /= (2 * r + 1) as f32);
            }
            horiz.insert(*cell, out);
        }
        for cell in &cells {
            let mut out = vec![[0f32; OPEN]; SOFT_SIDE * SOFT_SIDE];
            for (i, s) in out.iter_mut().enumerate() {
                let (gx, gy) = (
                    cell.0 * SOFT_SIDE as i64 + (i % SOFT_SIDE) as i64,
                    cell.1 * SOFT_SIDE as i64 + (i / SOFT_SIDE) as i64,
                );
                for d in -r..=r {
                    let v = at(&horiz, gx, gy + d);
                    for k in 0..OPEN {
                        s[k] += v[k];
                    }
                }
                s.iter_mut().for_each(|v| *v /= (2 * r + 1) as f32);
            }
            self.tiles.get_mut(cell).expect("tile").soft = out;
        }
    }

    /// The blurred open-class shares at `(x, y)` (see [`Map::soften`]), meadow whole off the map. The far blend of the
    /// layers samples this; near the road the crisp [`Map::shares`] stands. Bilinear over the cells, so borders never
    /// follow the grid in steps.
    pub fn soft_open(&self, x: f64, y: f64) -> [f32; OPEN] {
        let cell = |gx: i64, gy: i64| {
            self.tiles
                .get(&(gx.div_euclid(SOFT_SIDE as i64), gy.div_euclid(SOFT_SIDE as i64)))
                .filter(|t| !t.soft.is_empty())
                .map(|t| {
                    t.soft[gy.rem_euclid(SOFT_SIDE as i64) as usize * SOFT_SIDE
                        + gx.rem_euclid(SOFT_SIDE as i64) as usize]
                })
                .unwrap_or([1., 0., 0., 0., 0.])
        };
        let (fx, fy) = (x / SOFT_CELL - 0.5, y / SOFT_CELL - 0.5);
        let (gx, gy) = (fx.floor() as i64, fy.floor() as i64);
        let (tx, ty) = ((fx - gx as f64) as f32, (fy - gy as f64) as f32);
        let (a, b, c, d) = (cell(gx, gy), cell(gx + 1, gy), cell(gx, gy + 1), cell(gx + 1, gy + 1));
        std::array::from_fn(|k| (a[k] * (1. - tx) + b[k] * tx) * (1. - ty) + (c[k] * (1. - tx) + d[k] * tx) * ty)
    }

    /// The field of plough or crop under `(x, y)`.
    pub fn field(&self, x: f64, y: f64) -> Option<Field> {
        let (t, i) = self.texel((x / TEXEL).floor() as i64, (y / TEXEL).floor() as i64)?;
        self.fields.get((t.field[i] as usize).checked_sub(1)?).copied()
    }

    /// Metres (to `reach`, in whole texels) from `(x, y)` to the nearest texel of another open class: a field's border,
    /// not the road's (unclassed texels do not count).
    pub fn border(&self, x: f64, y: f64, reach: i64) -> Option<f64> {
        let own = self.class(x, y)?;
        let mut best: Option<f64> = None;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let d = ((dx * dx + dy * dy) as f64).sqrt();
                if d > reach as f64 || best.is_some_and(|b| b <= d) {
                    continue;
                }
                if self.class(x + dx as f64 * TEXEL, y + dy as f64 * TEXEL).is_some_and(|c| c != own) {
                    best = Some(d);
                }
            }
        }
        best
    }

    /// The class at `(x, y)`, `None` where unclassed.
    pub fn class(&self, x: f64, y: f64) -> Option<Class> {
        let (tx, ty) = ((x / TEXEL).floor() as i64, (y / TEXEL).floor() as i64);
        let tile = self.tiles.get(&(tx.div_euclid(SIDE as i64), ty.div_euclid(SIDE as i64)))?;
        match tile.class[ty.rem_euclid(SIDE as i64) as usize * SIDE + tx.rem_euclid(SIDE as i64) as usize] {
            NONE => None,
            c => Some(CLASSES[c as usize]),
        }
    }

    /// The classes' shares around `(x, y)` over a tent of 2 m: unclassed texels count as meadow, a point off the map as
    /// meadow whole. Softens the borders to the width of the vertices' blend.
    pub fn shares(&self, x: f64, y: f64) -> [f32; OPEN] {
        let mut out = [0f32; OPEN];
        let mut total = 0.;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let w = (3 - dx.abs()) as f32 * (3 - dy.abs()) as f32;
                let (px, py) = (x + f64::from(dx) * TEXEL, y + f64::from(dy) * TEXEL);
                let tx = (px / TEXEL).floor() as i64;
                let ty = (py / TEXEL).floor() as i64;
                if !self.tiles.contains_key(&(tx.div_euclid(SIDE as i64), ty.div_euclid(SIDE as i64))) {
                    continue;
                }
                out[self.class(px, py).unwrap_or(Class::Meadow) as usize] += w;
                total += w;
            }
        }
        if total == 0. {
            out[0] = 1.;
        } else {
            out.iter_mut().for_each(|v| *v /= total);
        }
        out
    }

    /// Whether `class` is where GPU grass grows at `(x, y)`: meadow, lawn and crop, and the verge (unclassed) beside the
    /// strip.
    pub fn grows(&self, x: f64, y: f64) -> bool {
        match self.class(x, y) {
            None => true,
            Some(c) => matches!(c, Class::Meadow | Class::Lawn | Class::Crop),
        }
    }

    /// The colour factors (RGB) the picture takes at `(x, y)` from its class: the summer photograph's pale lime meadow
    /// goes to a November olive, the others a little less. Unclassed (the verge) is meadow.
    pub fn tint(&self, x: f64, y: f64) -> [f32; 3] {
        let olive = |c: [f32; 3]| {
            let grey = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            c.map(|v| grey + (v - grey) * OLIVE_KEEP)
        };
        match self.class(x, y).unwrap_or(Class::Meadow) {
            Class::Meadow => olive([0.36, 0.33, 0.24]),
            Class::Lawn => olive([0.38, 0.35, 0.25]),
            Class::Crop => [0.92, 0.9, 0.82],
            Class::Plough => [0.92, 0.87, 0.82],
            Class::Yard => [0.94, 0.93, 0.9],
        }
    }

    /// The map as an RGB picture of the tile `cell` for inspection (one pixel a texel, row 0 north).
    pub fn picture(&self, cell: (i64, i64)) -> Option<Vec<u8>> {
        let tile = self.tiles.get(&cell)?;
        let colours: [[u8; 3]; OPEN] = [[60, 160, 60], [220, 200, 90], [150, 90, 50], [130, 230, 130], [180, 180, 190]];
        let mut out = Vec::with_capacity(SIDE * SIDE * 3);
        for ty in (0..SIDE).rev() {
            for tx in 0..SIDE {
                match tile.class[ty * SIDE + tx] {
                    NONE => out.extend([0u8, 0, 0]),
                    c => out.extend(colours[c as usize]),
                }
            }
        }
        Some(out)
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

/// The ground within a margin of the paved strip, on a grid of 0.25 m: its edge band and its shoulder.
pub struct Strip {
    cells: HashMap<(i32, i32), u8>,
}

/// Grid of the strip's cells, metres.
const GRID: f64 = 0.25;
/// Metres from the strip's edge of its edge band and of its shoulder.
const EDGE: f64 = 0.6;
const SHOULDER: f64 = 2.;
/// Within this of the paved edge a point is on the strip: no grass.
const ON: f64 = 0.15;
/// Metres inside the paved edge where blades may root (the rim, level 4: the edge grass creeps over).
const RIM: f64 = 0.25;

impl Strip {
    /// The strip of `stations`; a side not painted (it meets another surface, `network`) has no band past its edge.
    pub fn new(stations: &[crate::verge::Station]) -> Strip {
        let mut cells = HashMap::new();
        for st in stations {
            let reach = |k: usize| if st.paint[k] { SHOULDER } else { ON };
            let mut t = -(st.right + reach(1));
            while t <= st.left + reach(0) {
                let out = if t < -st.right {
                    -st.right - t
                } else if t > st.left {
                    t - st.left
                } else {
                    0.
                };
                let depth = (t + st.right).min(st.left - t);
                let level = if out <= ON && (out > 0. || depth > RIM) {
                    3
                } else if out <= ON {
                    4
                } else if out <= EDGE {
                    2
                } else {
                    1
                };
                // Along the road too, over the half step to either neighbour, so no gap opens between stations.
                let mut a = -crate::verge::STEP / 2.;
                while a <= crate::verge::STEP / 2. {
                    let (e, n) = (
                        st.centre[0] + st.normal[0] * t - st.normal[1] * a,
                        st.centre[1] + st.normal[1] * t + st.normal[0] * a,
                    );
                    let key = ((e / GRID).floor() as i32, (n / GRID).floor() as i32);
                    let v = cells.entry(key).or_insert(0u8);
                    *v = (*v).max(level);
                    a += GRID * 0.5;
                }
                t += GRID * 0.5;
            }
        }
        Strip { cells }
    }

    /// 3 on the strip (to 0.15 m past its edge), 2 within 0.6 m of it, 1 within 2 m, else 0.
    pub fn level(&self, x: f64, y: f64) -> u8 {
        self.cells.get(&((x / GRID).floor() as i32, (y / GRID).floor() as i32)).map_or(0, |&v| v.min(3))
    }

    /// Whether `(x, y)` is on the strip itself, bar its rim ([`RIM`]) where blades may root.
    pub fn road(&self, x: f64, y: f64) -> bool {
        self.cells.get(&((x / GRID).floor() as i32, (y / GRID).floor() as i32)) == Some(&3)
    }
}

/// Metres a pixel of the broad colour picture covers, and its box radius in those pixels (a box of 22 m).
pub const BROAD_PIXEL: f64 = 2.;
const BROAD_RADIUS: usize = 5;
/// Metres the broad picture reaches beyond the tile's picture, so its low pass is not clipped at the tile's edge.
pub const BROAD_PAD: f64 = 16.;

/// Replaces the picture's colour over open ground with its broad colour: `coarse` (`cw` x `ch` RGBA rows from the north over
/// the `cside` metres square at `ccorner`, [`BROAD_PIXEL`] a pixel) low-passed over a box of 22 m, open pixels only (`level` 0,
/// not shade), bilinear at each pixel of the `w` x `h` picture over `side` metres at `corner`. No fine detail is kept: the
/// class photos and [`crate::soil`] carry it. The shoulder and the edge band (levels 1 and 2, where the photograph shows the
/// road's pale gravel) take the open ground's mean; the strip itself (3) stays.
#[allow(clippy::too_many_arguments)]
pub fn broad(
    rgba: &mut [u8],
    w: usize,
    corner: [f64; 2],
    side: f64,
    coarse: &[u8],
    cw: usize,
    ccorner: [f64; 2],
    cside: f64,
    level: &dyn Fn(f64, f64) -> u8,
) {
    let ch = coarse.len() / 4 / cw;
    let cpp = cside / cw as f64;
    let mut integral = vec![[0f32; 4]; (cw + 1) * (ch + 1)];
    for y in 0..ch {
        let mut row = [0f32; 4];
        for x in 0..cw {
            let i = (y * cw + x) * 4;
            let c = [f32::from(coarse[i]), f32::from(coarse[i + 1]), f32::from(coarse[i + 2])];
            let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let (e, n) = (ccorner[0] + (x as f64 + 0.5) * cpp, ccorner[1] + cside - (y as f64 + 0.5) * cpp);
            if luma >= 25. && level(e, n) == 0 {
                row[..3].iter_mut().zip(c).for_each(|(r, v)| *r += v);
                row[3] += 1.;
            }
            let above = integral[y * (cw + 1) + x + 1];
            integral[(y + 1) * (cw + 1) + x + 1] = [0, 1, 2, 3].map(|k| above[k] + row[k]);
        }
    }
    let r = BROAD_RADIUS;
    let mut low = vec![[f32::NAN; 3]; cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            let (x0, x1, y0, y1) = (x.saturating_sub(r), (x + r + 1).min(cw), y.saturating_sub(r), (y + r + 1).min(ch));
            let at = |yy: usize, xx: usize| integral[yy * (cw + 1) + xx];
            let s = [0, 1, 2, 3].map(|k| at(y1, x1)[k] - at(y0, x1)[k] - at(y1, x0)[k] + at(y0, x0)[k]);
            if s[3] >= 6. {
                low[y * cw + x] = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
            }
        }
    }
    let per_pixel = side / w as f64;
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let e = corner[0] + ((i % w) as f64 + 0.5) * per_pixel;
        let n = corner[1] + side - ((i / w) as f64 + 0.5) * per_pixel;
        if level(e, n) >= 3 {
            continue;
        }
        let (fx, fy) = ((e - ccorner[0]) / cpp - 0.5, (ccorner[1] + cside - n) / cpp - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = ((fx - x0) as f32, (fy - y0) as f32);
        let (mut acc, mut total) = ([0f32; 3], 0f32);
        for (dx, dy, wgt) in
            [(0, 0, (1. - tx) * (1. - ty)), (1, 0, tx * (1. - ty)), (0, 1, (1. - tx) * ty), (1, 1, tx * ty)]
        {
            let (x, y) = (x0 as i64 + dx, y0 as i64 + dy);
            if x < 0 || y < 0 || x >= cw as i64 || y >= ch as i64 {
                continue;
            }
            let v = low[y as usize * cw + x as usize];
            if v[0].is_nan() {
                continue;
            }
            acc.iter_mut().zip(v).for_each(|(a, c)| *a += c * wgt);
            total += wgt;
        }
        if total > 0. {
            for k in 0..3 {
                p[k] = (acc[k] / total).clamp(0., 255.).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yard_on_a_face_is_bare_soil_and_a_level_one_stays() {
        let (yard, plough) = (Class::Yard as usize, Class::Plough as usize);
        let mut o = [0f32; OPEN];
        (o[yard], o[Class::Meadow as usize]) = (0.75, 0.25);
        let level = level_yards([o; 3], 8.);
        assert_eq!(level, [o; 3]);
        let face = level_yards([o; 3], 40.)[0];
        assert_eq!((face[yard], face[plough], face[Class::Meadow as usize]), (0., 0.75, 0.25));
        let half = level_yards([o; 3], 20.)[0];
        assert!((half[yard] - 0.375).abs() < 1e-6 && (half.iter().sum::<f32>() - 1.).abs() < 1e-6, "{half:?}");
    }

    #[test]
    fn colours_name_their_class() {
        assert_eq!(from_colour([80., 110., 60.]), Class::Meadow);
        assert_eq!(from_colour([120., 90., 70.]), Class::Plough);
        assert_eq!(from_colour([170., 150., 100.]), Class::Crop);
        assert_eq!(from_colour([140., 140., 142.]), Class::Yard);
    }

    #[test]
    fn a_zone_decides_between_classes_the_picture_cannot() {
        assert_eq!(decide(Some(Zone::Lawn), Class::Plough, false), Class::Lawn);
        assert_eq!(decide(Some(Zone::Meadow), Class::Plough, false), Class::Meadow);
        assert_eq!(decide(Some(Zone::Farm), Class::Yard, true), Class::Crop);
        assert_eq!(decide(Some(Zone::Yard), Class::Meadow, false), Class::Yard);
        assert_eq!(decide(None, Class::Plough, false), Class::Plough);
        // A garden's paving is yard where its own picture is bare; the window's grey over the lawn beside it is lawn.
        assert_eq!(decide(Some(Zone::Lawn), Class::Yard, true), Class::Yard);
        assert_eq!(decide(Some(Zone::Lawn), Class::Yard, false), Class::Lawn);
    }

    #[test]
    fn the_soft_grid_blends_borders_but_stays_pure_deep_inside() {
        let mut map = Map::new();
        // Any picture over tile (0, 0) so the tile exists; the zones below decide the classes.
        let rgba = [[80u8, 110, 60, 255]; 4 * 4].concat();
        map.add((0, 0), &rgba, 4, [0., 0.], 128., &|_, _| false);
        map.add((1, 0), &rgba, 4, [128., 0.], 128., &|_, _| false);
        let west: &[[f64; 2]] = &[[0., 0.], [64., 0.], [64., 128.], [0., 128.]];
        let east: &[[f64; 2]] = &[[64., 0.], [192., 0.], [192., 128.], [64., 128.]];
        map.zones([(west, 2), (east, 4)].into_iter());
        map.settle(&|_, _| 0);
        assert_eq!(map.class(10., 64.), Some(Class::Meadow));
        assert_eq!(map.class(118., 64.), Some(Class::Yard));
        map.soften();
        let (w, e) = (map.soft_open(10., 64.), map.soft_open(118., 64.));
        assert!(w[0] > 0.99 && e[4] > 0.99, "{w:?} {e:?}");
        let mid = map.soft_open(64., 64.);
        assert!(mid[0] > 0.3 && mid[4] > 0.3 && (mid[0] - 0.5).abs() < 0.2, "{mid:?}");
        // Off the map reads as meadow.
        assert_eq!(map.soft_open(10_000., 64.), [1., 0., 0., 0., 0.]);
    }

    #[test]
    fn a_yard_behind_the_shoulder_reaches_the_road_and_a_meadow_does_not() {
        // The road along y = 0: on the strip under 1 m, its edge band to 2 m, its shoulder to 4 m. A grey picture
        // (yard) east of x = 64, a green one west of it.
        let level = |_: f64, y: f64| match y {
            y if y < 1. => 3,
            y if y < 2. => 2,
            y if y < 4. => 1,
            _ => 0,
        };
        let mut rgba = Vec::new();
        for _ in 0..128 {
            for x in 0..128 {
                rgba.extend(if x < 64 { [80u8, 110, 60, 255] } else { [140, 140, 142, 255] });
            }
        }
        let mut map = Map::new();
        map.add((0, 0), &rgba, 128, [0., 0.], 128., &|x, y| level(x, y) >= 1);
        map.settle(&level);
        assert_eq!(map.class(100.5, 10.5), Some(Class::Yard));
        assert_eq!(map.class(100.5, 3.5), Some(Class::Yard), "the shoulder");
        assert_eq!(map.class(100.5, 1.5), Some(Class::Yard), "the edge band");
        assert_eq!(map.class(100.5, 0.5), None, "the strip");
        assert_eq!(map.class(20.5, 3.5), Some(Class::Meadow));
        assert_eq!(map.class(20.5, 1.5), None);
    }

    #[test]
    fn a_bare_strip_from_a_house_to_the_road_is_a_drive_and_one_from_nowhere_is_not() {
        // The road along y = 0 (strip, edge band, shoulder to 4 m), lawn all about, a house at y = 32 to 40 and two
        // strips of gravel 3 m wide from the shoulder to y = 30: one to the house's door, one 40 m east of it.
        let level = |_: f64, y: f64| match y {
            y if y < 1. => 3,
            y if y < 2. => 2,
            y if y < 4. => 1,
            _ => 0,
        };
        let mut rgba = Vec::new();
        for py in 0..128 {
            for x in 0..128 {
                let gravel = (4..30).contains(&(127 - py)) && ((60..63).contains(&x) || (100..103).contains(&x));
                rgba.extend(if gravel { [142u8, 135, 126, 255] } else { [80, 110, 60, 255] });
            }
        }
        let house = vec![[55., 32.], [68., 32.], [68., 40.], [55., 40.]];
        let mut map = Map::new();
        map.add((0, 0), &rgba, 128, [0., 0.], 128., &|x, y| level(x, y) >= 1);
        map.housing(std::slice::from_ref(&house), std::slice::from_ref(&house));
        map.settle(&level);
        assert_eq!(map.class(61.5, 15.5), Some(Class::Yard), "the drive");
        assert_eq!(map.class(61.5, 2.5), Some(Class::Yard), "to the asphalt");
        assert_eq!(map.class(101.5, 15.5), Some(Class::Meadow), "the strip from nowhere");
        assert_eq!(map.class(80.5, 15.5), Some(Class::Meadow), "the lawn");
        assert_eq!(map.drives.0, 1);
    }

    #[test]
    fn a_yard_at_a_house_short_of_the_road_is_led_to_it_and_one_at_no_house_is_not() {
        // The road along y = 0 (shoulder to 4 m), lawn all about, two paved yards from y = 8 to 30: one before a house,
        // one 50 m east of it.
        let level = |_: f64, y: f64| match y {
            y if y < 1. => 3,
            y if y < 2. => 2,
            y if y < 4. => 1,
            _ => 0,
        };
        let mut rgba = Vec::new();
        for py in 0..128 {
            for x in 0..128 {
                let paved = (8..30).contains(&(127 - py)) && ((20..40).contains(&x) || (80..100).contains(&x));
                rgba.extend(if paved { [140u8, 140, 142, 255] } else { [80, 110, 60, 255] });
            }
        }
        let house = vec![[22., 32.], [38., 32.], [38., 40.], [22., 40.]];
        let mut map = Map::new();
        map.add((0, 0), &rgba, 128, [0., 0.], 128., &|x, y| level(x, y) >= 1);
        map.housing(std::slice::from_ref(&house), std::slice::from_ref(&house));
        map.settle(&level);
        assert_eq!(map.class(30.5, 15.5), Some(Class::Yard), "the yard");
        let row = |y: f64| (20..40).filter(|&x| map.class(f64::from(x) + 0.5, y) == Some(Class::Yard)).count();
        assert!((2..=6).contains(&row(6.5)) && (2..=6).contains(&row(2.5)), "{} {}", row(6.5), row(2.5));
        assert_eq!(map.class(90.5, 15.5), Some(Class::Yard), "the yard at no house");
        assert!((80..100).all(|x| map.class(f64::from(x) + 0.5, 4.5) == Some(Class::Meadow)));
    }

    #[test]
    fn the_broad_colour_keeps_the_mean_and_drops_the_detail() {
        let mut coarse = Vec::new();
        for i in 0..32 * 32 {
            let v = if i % 2 == 0 { 100u8 } else { 140 };
            coarse.extend([v, v, v, 255]);
        }
        let mut rgba = vec![[10u8, 200, 30, 255]; 16 * 16].concat();
        broad(&mut rgba, 16, [16., 16.], 32., &coarse, 32, [0., 0.], 64., &|_, _| 0);
        assert!(rgba.chunks(4).all(|p| (115..125).contains(&p[0]) && p[0] == p[1]));
    }
}
