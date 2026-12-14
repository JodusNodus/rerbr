//! The GPU grass of the renderer (`viewer --enhance grass`) on a track-maker stage (drawn only, `--grass-fx`): a cover map
//! saying where grass grows (from the ground picture the near ring is painted with) and a November atlas of clumps to
//! draw there.
//!
//! The renderer's own blades take their colour from the ground under them, which on this stage's brown-olive ortho reads
//! as pale straw. With a cover map it draws the atlas's own colours instead (as for DiRT Rally's tufts), so the look is
//! set here: dull olive and green blades with straw among them, dark at the root.
//!
//! The cover map is one byte a metre over the near tiles' rectangle, 0 where no grass grows: ground that is not green,
//! olive or straw in the picture (road, gravel, yards, roofs, ploughed soil, rock, bare banks) and ground under the
//! crowns of woods (leaf litter) get none.

/// Metres a cover texel covers.
pub const TEXEL: f64 = 0.5;
/// Pixels of an atlas cell's side, and the cells (columns) in the atlas.
const CELL: usize = 256;
const COLUMNS: usize = 8;
/// A crown's weight (`litter::Crowns::weights`) from which the ground under it takes no grass.
const WOODS: f32 = 0.5;

/// Whether ground of this colour (display RGB) is grass, olive meadow or straw: some colour, green or yellowish rather
/// than red (ploughed soil, brick, rock), not blue-grey (tarmac, slate), not black. The pictures are stored dark (the
/// materials' light brings them up), so the tests are ratios.
pub fn grassy([r, g, b]: [u8; 3]) -> bool {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let most = r.max(g).max(b);
    let least = r.min(g).min(b);
    most >= 14. && (most - least) / most >= 0.12 && g >= 0.9 * r.max(b) && r <= 1.1 * g && b <= 0.9 * g
}

/// One pixel [`Cover::count`] counted: its texel, whether it is grass, lawn or crop, and its colour.
pub struct Counted {
    at: usize,
    grass: bool,
    lawn: bool,
    crop: bool,
    rgb: [u8; 3],
}

/// The cover map under construction: votes of the ground pictures' pixels over a rectangle of world metres.
pub struct Cover {
    /// `xmin, ymin` (south-west corner, world metres) and the size in texels.
    corner: [f64; 2],
    size: [usize; 2],
    grass: Vec<u8>,
    seen: Vec<u8>,
    /// Texels under or beside the paved strip, which take no grass whatever their picture shows.
    blocked: Vec<bool>,
    /// Pixels a texel needs counted (the rest are the strip's).
    least: u8,
    /// Whether `png` opens gaps in the sward (tussocks) and thins the first metre off the strip.
    clumped: bool,
    /// Pixels of the lawn class a texel counted, for [`fine_share`].
    lawn: Vec<u8>,
    /// Pixels of the crop class a texel counted: its grass stays the meadow's, not the pasture's.
    crop: Vec<u8>,
    /// The sum of the display colours of the grass pixels a texel counted (for [`Cover::tint_png`]).
    colour: Vec<[u32; 3]>,
    /// Whether `png` writes each grass texel's class ([`fine_share`]) in place of 255 (the renderer's default).
    classed: bool,
    /// Texels beside a fence, hedge or wall ([`Cover::rank_along`]): rank grass, as the verge.
    rank: Vec<bool>,
    /// The roadside's sward where it is set ([`Cover::sward_cells`]).
    sides: Vec<Option<crate::sward::Side>>,
    /// The woods' crown cover over the roadside's texels, 0 to 1 ([`Cover::shade_roadside`]).
    shade: Vec<f32>,
}

impl Cover {
    /// Closes the sward: no gaps between tussocks and no thinner first metre off the strip, so the grass covers every
    /// grass texel (with the ground's materials, where the verge tufts give the variation and a gap shows the bare
    /// material as a bright island).
    pub fn close_sward(&mut self) {
        self.clumped = false;
    }

    /// A map over the world rectangle `[xmin, ymin, xmax, ymax]`.
    pub fn new(rect: [f64; 4]) -> Cover {
        let size = [
            ((rect[2] - rect[0]) / TEXEL).ceil().max(1.) as usize,
            ((rect[3] - rect[1]) / TEXEL).ceil().max(1.) as usize,
        ];
        Cover {
            corner: [rect[0], rect[1]],
            size,
            grass: vec![0; size[0] * size[1]],
            seen: vec![0; size[0] * size[1]],
            blocked: vec![false; size[0] * size[1]],
            least: 1,
            clumped: true,
            lawn: vec![0; size[0] * size[1]],
            crop: vec![0; size[0] * size[1]],
            colour: vec![[0; 3]; size[0] * size[1]],
            classed: true,
            rank: vec![false; size[0] * size[1]],
            sides: vec![None; size[0] * size[1]],
            shade: vec![0.; size[0] * size[1]],
        }
    }

    /// The rectangle it covers, world metres.
    pub fn rect(&self) -> [f64; 4] {
        let [x, y] = self.corner;
        [x, y, x + self.size[0] as f64 * TEXEL, y + self.size[1] as f64 * TEXEL]
    }

    /// Blocks the paved strips of `stations` and `margin` metres beyond their edges: the picture there is the road's.
    pub fn block(&mut self, stations: &[crate::verge::Station], margin: f64) {
        for st in stations {
            let mut t = -(st.right + margin);
            while t <= st.left + margin {
                let (e, n) = (st.centre[0] + st.normal[0] * t, st.centre[1] + st.normal[1] * t);
                let (tx, ty) = ((e - self.corner[0]) / TEXEL, (n - self.corner[1]) / TEXEL);
                if tx >= 0. && ty >= 0. && (tx as usize) < self.size[0] && (ty as usize) < self.size[1] {
                    self.blocked[ty as usize * self.size[0] + tx as usize] = true;
                }
                t += TEXEL * 0.5;
            }
        }
    }

    /// Blocks the ground under `faces` (in plan) and `margin` metres about them, as [`Self::block`] the stage road's: the
    /// side roads' ribbons with their flared mouths. Left open, the sward grew on a junction's fork (Theux route 1850 m).
    pub fn block_faces(&mut self, faces: &[rbr_btb_writer::geometry::Triangle], margin: f64) {
        for face in faces {
            let p = face.pos.map(|v| [v[0], v[1]]);
            let texel = |v: f64, k: usize| (((v - self.corner[k]) / TEXEL).floor().max(0.) as usize).min(self.size[k]);
            let low = |k: usize| texel(p.iter().map(|v| v[k]).fold(f64::MAX, f64::min) - margin, k);
            let high =
                |k: usize| (texel(p.iter().map(|v| v[k]).fold(f64::MIN, f64::max) + margin, k) + 1).min(self.size[k]);
            for ty in low(1)..high(1) {
                for tx in low(0)..high(0) {
                    let c = [self.corner[0] + (tx as f64 + 0.5) * TEXEL, self.corner[1] + (ty as f64 + 0.5) * TEXEL];
                    let side = |k: usize| {
                        let (a, b) = (p[k], p[(k + 1) % 3]);
                        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
                    };
                    let sides = [side(0), side(1), side(2)];
                    let inside = sides.iter().all(|s| *s >= 0.) || sides.iter().all(|s| *s <= 0.);
                    let ring = [p[0], p[1], p[2], p[0]];
                    if inside || crate::trees::distance_to(&ring, c[0], c[1]) <= margin {
                        self.blocked[ty * self.size[0] + tx] = true;
                    }
                }
            }
        }
    }

    /// Blocks the texels in `rect` (`[west, south, east, north]`) whose middle `inside` holds: a crowd's trodden ground.
    pub fn block_where(&mut self, rect: [f64; 4], inside: &dyn Fn(f64, f64) -> bool) {
        let texel = |v: f64, k: usize| (((v - self.corner[k]) / TEXEL).floor().max(0.) as usize).min(self.size[k]);
        for ty in texel(rect[1], 1)..(texel(rect[3], 1) + 1).min(self.size[1]) {
            for tx in texel(rect[0], 0)..(texel(rect[2], 0) + 1).min(self.size[0]) {
                let c = [self.corner[0] + (tx as f64 + 0.5) * TEXEL, self.corner[1] + (ty as f64 + 0.5) * TEXEL];
                if inside(c[0], c[1]) {
                    self.blocked[ty * self.size[0] + tx] = true;
                }
            }
        }
    }

    /// Sets the roadside's sward from `cells` (south-west corner, size in metres, sward), as `crate::sward::Map::cells`
    /// gives them: [`Cover::png`] classes the grass there by the kind in place of the distance off the strip.
    pub fn sward_cells(&mut self, cells: impl Iterator<Item = ([f64; 2], f64, crate::sward::Side)>) {
        let (origin, [w, h]) = (self.corner, self.size);
        let texel = |v: f64, k: usize| ((v - origin[k]) / TEXEL).round().max(0.) as usize;
        for (corner, size, kind) in cells {
            for y in texel(corner[1], 1)..texel(corner[1] + size, 1).min(h) {
                for x in texel(corner[0], 0)..texel(corner[0] + size, 0).min(w) {
                    self.sides[y * w + x] = Some(kind);
                }
            }
        }
    }

    /// Takes the woods' crown cover (`cover(e, n)`, 0 to 1) over the texels within `crate::sward::REACH` of the paved
    /// strip (after [`Cover::block`]): [`Cover::png`] grows no fine sward there under or beside the crowns ([`SHADED`]).
    /// Under crowns the renderer's fine sward read 25-30 % brighter and bluer than in the open (Chevron s1460, s14190,
    /// s14300: [140, 159, 109] against the open pasture's [108, 124, 86]); that mint strip stays with an all-zero cover
    /// map (Chevron 13.9-14.45 km, 6 Dec), so it is the renderer's, not this cover's.
    pub fn shade_roadside(&mut self, cover: &dyn Fn(f64, f64) -> f32) {
        let (w, strip) = (self.size[0], self.strip_distance());
        for (i, &d) in strip.iter().enumerate() {
            if d > 0. && f64::from(d) <= HERB_REACH {
                let at =
                    [self.corner[0] + ((i % w) as f64 + 0.5) * TEXEL, self.corner[1] + ((i / w) as f64 + 0.5) * TEXEL];
                self.shade[i] = cover(at[0], at[1]);
            }
        }
    }

    /// Marks the ground within `margin` metres of each line as rank ([`MARGIN`] by a hedge or a wall, [`WIRE_MARGIN`]
    /// under a fence): the mower and the stock miss it, so the grass there is tall and partly dead, as on the verge.
    /// Where the roadside's sward on the line is cut to it (`Side::spares_lines`: mown, or grazed by hand;
    /// [`Cover::sward_cells`], set before) no band is laid: Theux route 7575-7820 left, finding 211, the band stood as
    /// tall tufts 1.5-2 m out over a hand-mown verge, and 7600-7830 right at a hedge's foot.
    pub fn rank_along<'a>(&mut self, lines: impl IntoIterator<Item = &'a [[f64; 2]]>, margin: f64) {
        let step = TEXEL * 0.5;
        for line in lines {
            for seg in line.windows(2) {
                let (dx, dy) = (seg[1][0] - seg[0][0], seg[1][1] - seg[0][1]);
                let length = dx.hypot(dy);
                if length < 1e-6 {
                    continue;
                }
                let (nx, ny) = (-dy / length, dx / length);
                for k in 0..=(length / step).ceil() as usize {
                    let t = (k as f64 * step).min(length) / length;
                    let on = self.texel([seg[0][0] + dx * t, seg[0][1] + dy * t]);
                    if on.is_some_and(|i| self.sides[i].is_some_and(crate::sward::Side::spares_lines)) {
                        continue;
                    }
                    for j in 0..=(2. * margin / step).round() as usize {
                        let off = j as f64 * step - margin;
                        if let Some(i) = self.texel([seg[0][0] + dx * t + nx * off, seg[0][1] + dy * t + ny * off]) {
                            self.rank[i] = true;
                        }
                    }
                }
            }
        }
    }

    /// The index of the texel at a world point, none outside the map.
    fn texel(&self, [e, n]: [f64; 2]) -> Option<usize> {
        let (tx, ty) = ((e - self.corner[0]) / TEXEL, (n - self.corner[1]) / TEXEL);
        (tx >= 0. && ty >= 0. && (tx as usize) < self.size[0] && (ty as usize) < self.size[1])
            .then(|| ty as usize * self.size[0] + tx as usize)
    }

    /// Takes the `w` x `h` RGBA picture (rows from the north) of the `side` metre square from `corner`, of which only the
    /// pixels whose centre lies in `own` (`xmin, ymin, xmax, ymax`: the tile without its margin) count; `wood`, where
    /// given, is the crowns' weight per pixel.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        rgba: &[u8],
        w: u32,
        h: u32,
        corner: [f64; 2],
        side: f64,
        own: [f64; 4],
        wood: Option<&[f32]>,
        classes: Option<(&crate::landclass::Map, &crate::landclass::Strip)>,
        keep: &(dyn Fn(f64, f64) -> f32 + Sync),
    ) {
        let counts = self.count(rgba, w, h, corner, side, own, wood, classes, keep);
        self.add(&counts);
    }

    /// What [`Cover::paint`] adds for one picture, one entry per pixel counted: a pure function of the picture and the map as
    /// it stands, so pictures can be counted in parallel and added in turn ([`Cover::add`]).
    #[allow(clippy::too_many_arguments)]
    pub fn count(
        &self,
        rgba: &[u8],
        w: u32,
        h: u32,
        corner: [f64; 2],
        side: f64,
        own: [f64; 4],
        wood: Option<&[f32]>,
        classes: Option<(&crate::landclass::Map, &crate::landclass::Strip)>,
        keep: &(dyn Fn(f64, f64) -> f32 + Sync),
    ) -> Vec<Counted> {
        use rayon::prelude::*;
        let per_pixel = side / f64::from(w);
        let top = corner[1] + side;
        // A row's pixels are its own: the rows on every thread (a picture's threads idle when the others are done),
        // taken in order.
        let row = |py: u32| {
            let mut out = Vec::new();
            let n = top - (f64::from(py) + 0.5) * per_pixel;
            if n < own[1] || n >= own[3] {
                return out;
            }
            for px in 0..w {
                let e = corner[0] + (f64::from(px) + 0.5) * per_pixel;
                if e < own[0] || e >= own[2] {
                    continue;
                }
                let (tx, ty) = (((e - self.corner[0]) / TEXEL) as usize, ((n - self.corner[1]) / TEXEL) as usize);
                if tx >= self.size[0] || ty >= self.size[1] {
                    continue;
                }
                let i = (py * w + px) as usize;
                let at = ty * self.size[0] + tx;
                let grows = match classes {
                    // From the land classes: meadow, lawn, crop and the verge grow grass. A pixel on the strip is not
                    // counted, so a texel the strip half covers is judged on its verge half.
                    Some((map, strip)) => {
                        if strip.road(e, n) {
                            continue;
                        }
                        map.grows(e, n) && !self.blocked[at]
                    }
                    None => grassy([rgba[4 * i], rgba[4 * i + 1], rgba[4 * i + 2]]) && !self.blocked[at],
                };
                // Steep ground, rock and stubble thin out: a texel keeps its grass with the probability `keep` says
                // (four terrain heights a pixel: asked only where grass can grow).
                let grass = grows && wood.is_none_or(|wood| wood[i] < WOODS) && {
                    let thin = keep(e, n);
                    thin >= 1. || hash(tx, ty) < thin
                };
                let class = classes.and_then(|(map, _)| map.class(e, n)).filter(|_| grass);
                let (lawn, crop) =
                    (class == Some(crate::landclass::Class::Lawn), class == Some(crate::landclass::Class::Crop));
                out.push(Counted { at, grass, lawn, crop, rgb: [rgba[4 * i], rgba[4 * i + 1], rgba[4 * i + 2]] });
            }
            out
        };
        (0..h).into_par_iter().flat_map_iter(row).collect()
    }

    /// Adds what [`Cover::count`] counted.
    pub fn add(&mut self, counted: &[Counted]) {
        for c in counted {
            self.seen[c.at] = self.seen[c.at].saturating_add(1);
            self.grass[c.at] = self.grass[c.at].saturating_add(u8::from(c.grass));
            if c.grass {
                for k in 0..3 {
                    self.colour[c.at][k] += u32::from(c.rgb[k]);
                }
            }
            self.lawn[c.at] = self.lawn[c.at].saturating_add(u8::from(c.lawn));
            self.crop[c.at] = self.crop[c.at].saturating_add(u8::from(c.crop));
        }
    }

    /// Whether the sward closes over texel `at` (world metres, `index`): tussocks of 1 to 4 m with the ground showing
    /// between them, ragged at their edges, a thinner and patchier sward in the first metre off the paved strip (`edge`:
    /// worn by wheels, salted, mown short).
    fn sward(&self, at: [f64; 2], index: [usize; 2], edge: bool) -> bool {
        let g = 0.5 * noise(at[0] / 3.6, at[1] / 3.6, 11)
            + 0.35 * noise(at[0] / 1.3, at[1] / 1.3, 12)
            + 0.15 * noise(at[0] / 0.5, at[1] / 0.5, 13);
        let floor = GAP + if edge { EDGE_GAP } else { 0. };
        g >= floor + RAGGED || (g >= floor && hash(index[0], index[1]) < (g - floor) / RAGGED)
    }

    /// Metres from each texel to the nearest blocked one (the paved strip), by two chamfer passes.
    fn strip_distance(&self) -> Vec<f32> {
        let [w, h] = self.size;
        let mut d: Vec<f32> = self.blocked.iter().map(|&b| if b { 0. } else { f32::MAX }).collect();
        let (step, diagonal) = (TEXEL as f32, TEXEL as f32 * std::f32::consts::SQRT_2);
        let pass = |d: &mut Vec<f32>, order: &mut dyn Iterator<Item = (usize, usize)>, back: bool| {
            for (x, y) in order {
                let near = |dx: i64, dy: i64, cost: f32| {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        f32::MAX
                    } else {
                        d[ny as usize * w + nx as usize] + cost
                    }
                };
                let s = if back { -1 } else { 1 };
                let best =
                    near(-s, 0, step).min(near(0, -s, step)).min(near(-s, -s, diagonal)).min(near(s, -s, diagonal));
                d[y * w + x] = d[y * w + x].min(best);
            }
        };
        pass(&mut d, &mut (0..h).flat_map(|y| (0..w).map(move |x| (x, y))), false);
        pass(&mut d, &mut (0..h).rev().flat_map(|y| (0..w).rev().map(move |x| (x, y))), true);
        d
    }

    /// The grass's colour map as an RGB PNG, [`TINT_BIN`] cover texels a texel over the cover's rectangle: the mean
    /// display colour of the grass pixels over each bin, smoothed twice by a box of [`TINT_RADIUS`] bins weighted by the
    /// pixels counted (so bare ground does not pull it), as a hue (the brightest channel 255); white where none is near.
    pub fn tint_png(&self) -> Result<Vec<u8>, String> {
        let [w, h] = self.size;
        let (tw, th) = (w.div_ceil(TINT_BIN), h.div_ceil(TINT_BIN));
        // Per bin: the colour sum and the count of the pixels, as floats.
        let mut sum = vec![[0f32; 4]; tw * th];
        for (i, c) in self.colour.iter().enumerate() {
            let n = f32::from(self.grass[i]);
            let b = &mut sum[(i / w / TINT_BIN) * tw + (i % w) / TINT_BIN];
            if n > 0. {
                *b = [b[0] + c[0] as f32, b[1] + c[1] as f32, b[2] + c[2] as f32, b[3] + n];
            } else if self.shade[i] >= WOOD_HERBS.0 {
                // The woods' herb layer beside the road: its own green, as much as a texel of grass pixels.
                let k = self.least.max(1) as f32;
                let g = WOOD_HERB_COLOUR;
                *b = [b[0] + g[0] * k, b[1] + g[1] * k, b[2] + g[2] * k, b[3] + k];
            }
        }
        for _ in 0..2 {
            // A box blur of the sums and counts, along x then y (prefix sums).
            for along_x in [true, false] {
                let (len, lines) = if along_x { (tw, th) } else { (th, tw) };
                for line in 0..lines {
                    let at = |k: usize| if along_x { line * tw + k } else { k * tw + line };
                    let mut prefix = vec![[0f32; 4]; len + 1];
                    for k in 0..len {
                        prefix[k + 1] = std::array::from_fn(|c| prefix[k][c] + sum[at(k)][c]);
                    }
                    for k in 0..len {
                        let (a, b) = (k.saturating_sub(TINT_RADIUS), (k + TINT_RADIUS + 1).min(len));
                        sum[at(k)] = std::array::from_fn(|c| prefix[b][c] - prefix[a][c]);
                    }
                }
            }
        }
        let rgb: Vec<u8> = sum
            .iter()
            .flat_map(|s| {
                if s[3] < 1. {
                    return [255; 3];
                }
                let c = [s[0], s[1], s[2]];
                let most = c[0].max(c[1]).max(c[2]).max(1e-3);
                c.map(|v| (v / most * 255.).round() as u8)
            })
            .collect();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, tw as u32, th as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// The map as an 8-bit greyscale PNG (where most of a texel's pixels were grass: its class, [`fine_share`], else 255;
    /// 0 elsewhere), row 0 at the south edge.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let [w, h] = self.size;
        let mut texels: Vec<u8> = self
            .grass
            .iter()
            .zip(&self.seen)
            .map(|(&g, &s)| if s >= self.least && 2 * g >= s { 255 } else { 0 })
            .collect();
        // Texels within a metre of the paved strip (a box max over `blocked`, two passes).
        let reach = (1. / TEXEL) as usize;
        let mut across = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                across[y * w + x] = (x.saturating_sub(reach)..(x + reach + 1).min(w)).any(|i| self.blocked[y * w + i]);
            }
        }
        for y in 0..h {
            for x in 0..w {
                let edge = (y.saturating_sub(reach)..(y + reach + 1).min(h)).any(|j| across[j * w + x]);
                let at = [self.corner[0] + (x as f64 + 0.5) * TEXEL, self.corner[1] + (y as f64 + 0.5) * TEXEL];
                if self.clumped && texels[y * w + x] != 0 && !self.sward(at, [x, y], edge) {
                    texels[y * w + x] = 0;
                }
            }
        }
        if self.classed {
            let strip = self.strip_distance();
            use crate::sward::Kind;
            // Whether a four-way neighbour of texel (x, y) is one `of`.
            let beside = |x: usize, y: usize, of: &dyn Fn(usize) -> bool| {
                (x > 0 && of(y * w + x - 1))
                    || (x + 1 < w && of(y * w + x + 1))
                    || (y > 0 && of((y - 1) * w + x))
                    || (y + 1 < h && of((y + 1) * w + x))
            };
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    // A bare edge and the forest floor take no grass (the floor's short strip is the ground's).
                    let side = self.sides[i];
                    let kind = side.map(|s| s.kind);
                    if kind == Some(Kind::None) || side.is_some_and(|s| s.floor.is_some()) {
                        texels[i] = 0;
                    }
                    if texels[i] != 0 {
                        let at = [self.corner[0] + (x as f64 + 0.5) * TEXEL, self.corner[1] + (y as f64 + 0.5) * TEXEL];
                        // The sward's kind beside the road, where one is set: mown is the lawn's fine sward, grazed and
                        // the verge the pasture's whatever the distance (the verge's tufts are the cards', `grass`),
                        // rank the tall band against a hedge, wall or scrub. A hand stretch's height decides: tall from
                        // [`TALL_FROM`]. Past the roadside a field of grass is pasture (grazed or cut by November), a
                        // crop keeps the meadow's tussocks.
                        let height = side.and_then(|s| s.height);
                        let rough = height.map_or(self.rank[i] || kind == Some(Kind::Rank), |h| h >= TALL_FROM);
                        let short = kind.is_some_and(|k| k != Kind::Rank) && !rough;
                        let sward = if (kind == Some(Kind::Mown) || 2 * self.lawn[i] >= self.grass[i].max(1)) && !rough
                        {
                            Sward::Lawn
                        } else if short || (kind.is_none() && !rough && 2 * self.crop[i] < self.grass[i].max(1)) {
                            Sward::Pasture
                        } else {
                            Sward::Rough
                        };
                        let from = if rough { 0. } else { strip[i] };
                        // Tussock patches of two sizes: a field's broad drift and clumps a few metres across. The
                        // roadside's short sward has none.
                        let wander =
                            0.6 * noise(at[0] / 11., at[1] / 11., 21) + 0.4 * noise(at[0] / 4., at[1] / 4., 22);
                        let sward = if short && sward == Sward::Pasture { Sward::Lawn } else { sward };
                        texels[i] = fine_share(from, sward, wander);
                        // The renderer grows the grass a texel onto the strip with the class of the grass beside it.
                        // The first texels off the strip are short whatever the kind (real verges are driven over
                        // or mown for 0.2-0.5 m, the tall growth behind: /tmp/spa26/verge/REPORT.md); a hand height
                        // keeps its tall edge.
                        let edge = height.is_none() && strip[i] < EDGE_SHORT;
                        if height.is_some() && rough && beside(x, y, &|j| self.blocked[j]) {
                            texels[i] = texels[i].min(RANK_EDGE);
                        } else if edge && kind != Some(Kind::Mown) && crate::verge::soil_reach(at[0], at[1]) > SOIL_BARE
                        {
                            // The edge's soil band where it lies wide: bare, the verge's tufts through it.
                            texels[i] = 0;
                        } else if edge {
                            texels[i] = fine_share(from, Sward::Lawn, wander);
                        }
                        // No fine sward under or beside the woods' crowns, thinning out over the cover's ramp (a single
                        // roadside tree leaves no hard disc): the ground's verge and the cards carry it there.
                        // (the edge's lawn earlier: bright blots on the litter beside a lane in a wood)
                        let (a, b) = if edge { EDGE_SHADED } else { SHADED };
                        if (!rough || edge)
                            && kind.is_some()
                            && hash(x, y) < ((self.shade[i] - a) / (b - a)).clamp(0., 1.)
                        {
                            texels[i] = 0;
                        }
                    }
                    // The woods' herb layer: under the crowns beside the road (but on a hand stretch's short sward) patches of tall
                    // growth stand from the lane's edge, where the onboard has ferns, bramble and grass between the
                    // trunks (Theux 0.86-1.4 km; bare litter to the asphalt read as an open, swept wood).
                    let hand = side.is_some_and(|s| s.hand && s.kind.short());
                    if !hand && !self.blocked[i] && strip[i] >= EDGE_SHORT && self.shade[i] >= WOOD_HERBS.0 {
                        let at = [self.corner[0] + (x as f64 + 0.5) * TEXEL, self.corner[1] + (y as f64 + 0.5) * TEXEL];
                        let patch = 0.6 * noise(at[0] / 5., at[1] / 5., 31) + 0.4 * noise(at[0] / 1.7, at[1] / 1.7, 32);
                        if patch >= WOOD_HERBS.1 {
                            texels[i] = WOOD_HERBS.2;
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.size[0] as u32, self.size[1] as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&texels).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }
}

/// Metres a tint texel covers (2 x 2 cover texels), and the radius of the box it is smoothed over, in tint texels (about 4 m
/// each way, twice).
const TINT_BIN: usize = 2;
const TINT_RADIUS: usize = 4;
/// How much of the ground's hue the grass takes (the renderer's `tint_mix`).
const TINT_MIX: f32 = 0.2;

/// What a grass texel's sward is, for [`fine_share`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sward {
    /// Mown: fine throughout.
    Lawn,
    /// Grazed or cut: short and even, with tussock patches in the field ([`PASTURE`]).
    Pasture,
    /// A hedge's, wall's or scrub's foot and a crop's edge: rank near the strip, the meadow's tussocks further out.
    Rough,
}

/// The cover class byte of a grass texel `from` metres off the paved strip (`wander`, 0 to 1, a slow noise): the share
/// of fine short sward, of 254, against meadow tufts (the renderer's atlas rows). Rank ground is tall and partly dead
/// for [`RANK`] metres off the road, a crop's field has patches of tussocks ([`TUSSOCKS`]); November's
/// pastures and hay meadows are short even turf to the asphalt with a tussock patch now and then (Wanne 0.3 and
/// 0.73-0.88 km, Theux 7.45 and 7.63 km left); mown lawn is fine. Never 255 (the default).
fn fine_share(from: f32, sward: Sward, wander: f32) -> u8 {
    let share = match sward {
        Sward::Lawn => 1.,
        Sward::Pasture => {
            let patch = ((wander - PASTURE.2) / PASTURE_DRIFT).clamp(0., 1.);
            PASTURE.0 + (PASTURE.1 - PASTURE.0) * patch
        }
        Sward::Rough => {
            let share = 0.3 + 0.5 * ((from - RANK.0) / (RANK.1 - RANK.0)).clamp(0., 1.);
            (share + (wander - 0.5) * TUSSOCKS).clamp(0.04, 0.96)
        }
    };
    (share * 254.).round() as u8
}

/// The woods' crown cover ([`Cover::shade_roadside`]) over which the roadside's fine sward thins out from all to none:
/// with the crowns grown by the litter's reach (6.5 m) the ramp is about 2-3 m wide.
const SHADED: (f32, f32) = (0.25, 0.75);
/// The woods' herb layer beside the road: the crown cover from which it grows, the patch noise it grows over (about
/// two thirds of the floor) and its class (two thirds fine sward: the tall tufts' straw seed heads read as a hay meadow under the trees).
///
/// The user, 7 and 8 Dec 2026 (Theux 1.36, 2.02, 3.05, 3.85 km): "more ground cover": with the patches over two thirds of
/// the floor (0.42) to 8 m of the lane the wood beside it still read as bare litter (Street View, route 2045 m: green to
/// the trunks and beyond). Now over nine tenths of it, to [`HERB_REACH`], and from a crown cover of 0.2: under thin
/// conifers (0.2 to 0.5) neither the sward nor the herbs grew and the litter lay bare.
const WOOD_HERBS: (f32, f32, u8) = (0.2, 0.3, 170);
/// Metres from the paved strip the woods' crown cover is taken over, and so the herb layer grows.
const HERB_REACH: f64 = 20.;
/// The herb layer's own green for the tint map (display colour): the picture has litter there, no grass to take it from.
const WOOD_HERB_COLOUR: [f32; 3] = [52., 84., 30.];
/// The class of a hand stretch's tall texel beside the paved strip, which the renderer's grass on the strip's edge takes:
/// all but tall tufts.
const RANK_EDGE: u8 = 10;
/// Metres off the strip (its texels' distance: the four and the diagonal neighbours) within which every texel is fine
/// sward; with the strip's 0.3 m margin that is about the first 0.3-0.8 m from the asphalt.
const EDGE_SHORT: f32 = 0.75;
/// The soil band's reach ([`crate::verge::soil_reach`]) over which the texels beside the strip grow no sward (but a mown
/// one's): about half of an edge's length, in stretches of some metres. With sward on all of it the roadside was an even
/// lawn to the asphalt (the user, 8 Dec 2026, Theux 1.93 and 2.02 km: "should be like dirty verges", "more natural verges").
const SOIL_BARE: f64 = 0.4;
/// The crown cover over which the edge's fine sward thins out from all to none (the field's: [`SHADED`]).
const EDGE_SHADED: (f32, f32) = (0.1, 0.3);
/// A hand stretch's height (m) from which its texels are the tall row (0.25-0.57 m, [`section`]), under it the fine.
const TALL_FROM: f64 = 0.25;
/// Pasture's fine share, its tussock patches' and the slow noise over which they lie (about a tenth of the field). At
/// 0.97 a tall tuft stood every metre or so (the renderer keeps a tall pick at twice its row's share, six tries) and the
/// field read as rough (Theux 7.63 km left): the roadside's low tufts are the verge tufts' (`grass::place`).
///
/// The user, 8 Dec 2026 (Theux 1.12 km): "there are some patches of placed grass, they should be more spread throughout
/// fields": with all fine sward but a tenth of the field at 0.45 behind a hard edge the tufts stood in blots on a bare
/// lawn. Now a few tufts everywhere and the patches drifting in over [`PASTURE_DRIFT`] of the noise, over half the field.
const PASTURE: (f32, f32, f32) = (0.93, 0.72, 0.4);
const PASTURE_DRIFT: f32 = 0.3;

/// The rank verge: tall tufts to the first metres off the paved strip, short sward from the second.
const RANK: (f32, f32) = (3., 8.);
/// How far the noise moves the fine share either way (whole): tussock patches in the short field.
const TUSSOCKS: f32 = 0.8;
/// Metres either side of a hedge or wall left rank ([`Cover::rank_along`]), and either side of a fence's wire: the
/// video's pastures are grazed to the posts, the grass a little longer under the wire only (Theux 7.6-7.9 km).
pub const MARGIN: f64 = 1.5;
pub const WIRE_MARGIN: f64 = 0.5;

/// The sward noise (0 to 1, mean about a half) under which no grass grows, the extra under it in the first metre off the
/// paved strip, and the band over which the edge of a gap is ragged.
const GAP: f32 = 0.33;
const EDGE_GAP: f32 = 0.08;
const RAGGED: f32 = 0.06;

/// Smooth value noise in `0..1` of lattice `seed` at `(x, y)` lattice units.
fn noise(x: f64, y: f64, seed: usize) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i64 as usize, fy as i64 as usize);
    let (u, v) = ((x - fx) as f32, (y - fy) as f32);
    let (u, v) = (u * u * (3. - 2. * u), v * v * (3. - 2. * v));
    let at = |dx: usize, dy: usize| hash(ix.wrapping_add(dx).wrapping_add(seed << 40), iy.wrapping_add(dy));
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    top + (bottom - top) * v
}

/// A texel's hash as a number in `0..1`.
fn hash(x: usize, y: usize) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFF_FFFF) as f32 / (1u64 << 24) as f32
}

/// November blade colours (display RGB), by index: fresh green, olive, yellow-green, straw, pale straw, dead brown, grey-green.
const PALETTE: [[f32; 3]; 7] = [
    [84., 110., 46.],
    [92., 100., 50.],
    [112., 118., 54.],
    [150., 132., 82.],
    [172., 156., 106.],
    [108., 92., 52.],
    [78., 92., 66.],
];

/// The colour the blades keep of the table above (luminance unchanged): the tufts read 50 % more saturated than Crequy's grass.
const KEEP: f32 = 0.5;
/// The colour the blades keep with the meadow material (`greens`; luminance unchanged), in the tall tufts and in the fine
/// sward: at all of it the verges read 1.4 times as saturated as the onboard video's (Spa Rally 2026 run 42, 57 pairs of
/// shot and frame), lime against its olive. The tall tufts keep more: their straw is the uncut verge's colour.
const MATERIAL_KEEP: (f32, f32) = (0.8, 0.65);

/// The palette's green entries (fresh, olive, yellow-green, grey-green): with the ground's grass material
/// (`--ground-material`) their blades take its own colours instead ([`atlas_with`]).
const GREENS: [usize; 4] = [0, 1, 2, 6];
/// How far a dry blade leans from the material's colour to its palette straw or brown with the ground's grass material,
/// in the tall tufts (the rank verge and the field's tussocks: the video's dead stalks) and in the fine sward (0.3 there
/// drew pale blotches: piece 5.35-5.65 p90 luma 98 against the lawn's 88).
const DRY_SHARE: (f32, f32) = (0.75, 0.12);
/// How far a green blade of the tall tufts leans from the material's colour to its palette's olive: the uncut verge
/// between the asphalt and the fence is straw to olive in the video (Chevron s 5900-6425), the pasture behind it green.
const TALL_GREEN: f32 = 0.3;
/// How far a green blade of the fine sward leans from the material's colour to the palette's fresh green: the pasture and
/// mown lawn read grey-olive at R = G (Spa Rally 2026 run 48), where November's grass is still clearly, if dully, green.
const SWARD_GREEN: f32 = 0.6;
/// A blade's brightness with the ground's grass material: (back blades' share, its rise to the front) x (the base's,
/// its rise to the tip by the root of the height), about 0.96 of the material on the whole (the drawn ramp 0.8-1.1 x
/// 0.5-1.05 made the sward 16 % darker than the bare lawn beside it).
const MATERIAL_RAMP: [f32; 4] = [0.9, 0.2, 0.75, 0.3];

/// The atlas's brightness against the table above: the renderer lights the atlas's own colours as albedo (the ground it
/// stands on is stored dark and lit up), so blades read as the measured 0.05 to 0.1 linear, not as a photo.
const TONE: f32 = 0.74;

/// Supersampling of the cell's picture.
const SUPER: usize = 3;

/// The atlas's rows: tufts of the meadow (long blades, seed heads, drier) and fine short grass of the verge and lawn (many
/// thin blades, greener, and low things: clover, fallen leaves, rosettes), a row of `COLUMNS` clumps each.
const ROWS: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Seed {
    None,
    /// A loose head of spikelets (oat, fescue, cocksfoot).
    Panicle,
    /// A dense cylinder (timothy, foxtail).
    Spike,
}

#[derive(Clone, Copy, PartialEq)]
enum Extra {
    None,
    /// Broad dock leaves, red-brown in November.
    Dock,
    /// Trifoliate clover leaves low in the sward.
    Clover,
    /// Fallen leaves among the blades.
    Leaves,
}

/// What a cell holds: blades (count, length as a share of the cell, width as a share), the sub-tufts it is made of, the
/// palette weights, the share of long blades that carry a seed head, and extras.
struct Cell {
    blades: (usize, usize),
    length: (f32, f32),
    width: (f32, f32),
    tufts: (usize, usize),
    palette: [f32; 7],
    seeds: Seed,
    seed_share: f32,
    extra: Extra,
}

#[allow(clippy::too_many_arguments)]
const fn cell(
    blades: (usize, usize),
    length: (f32, f32),
    width: (f32, f32),
    tufts: (usize, usize),
    palette: [f32; 7],
    seeds: Seed,
    seed_share: f32,
    extra: Extra,
) -> Cell {
    Cell { blades, length, width, tufts, palette, seeds, seed_share, extra }
}

/// The 16 cells: row 0 the tall tufts of meadows and verges (green, olive with seed heads, dry straw, brown, dock), row 1
/// the fine short sward and the low things in it.
const CELLS: [Cell; COLUMNS * ROWS] = [
    // Row 0: tall.
    cell((90, 150), (0.35, 0.9), (0.004, 0.008), (2, 4), [3., 3., 1., 0.5, 0., 0.2, 1.], Seed::None, 0., Extra::None),
    cell(
        (70, 120),
        (0.4, 0.95),
        (0.004, 0.007),
        (2, 4),
        [1., 2., 1., 2., 0.5, 0.4, 0.5],
        Seed::Panicle,
        0.16,
        Extra::None,
    ),
    cell((60, 110), (0.4, 0.95), (0.004, 0.007), (2, 3), [0., 1., 1., 3., 1., 1., 0.], Seed::Spike, 0.14, Extra::None),
    cell((100, 160), (0.3, 0.8), (0.005, 0.009), (3, 5), [4., 2., 1., 0.2, 0., 0., 1.], Seed::None, 0., Extra::None),
    cell(
        (60, 100),
        (0.35, 0.9),
        (0.005, 0.009),
        (2, 3),
        [0., 0.3, 0.3, 1., 0.5, 3., 0.],
        Seed::Panicle,
        0.1,
        Extra::None,
    ),
    cell((60, 100), (0.3, 0.8), (0.004, 0.008), (2, 3), [2., 2., 1., 0.5, 0., 0.3, 1.], Seed::None, 0., Extra::Dock),
    cell(
        (40, 70),
        (0.4, 0.95),
        (0.003, 0.006),
        (2, 3),
        [1., 3., 1., 1., 0.3, 0.3, 1.],
        Seed::Panicle,
        0.2,
        Extra::None,
    ),
    cell(
        (70, 120),
        (0.45, 1.0),
        (0.004, 0.007),
        (2, 4),
        [0., 1., 1., 3., 2., 0.5, 0.],
        Seed::Panicle,
        0.2,
        Extra::None,
    ),
    // Row 1: fine and low.
    cell((170, 260), (0.18, 0.5), (0.004, 0.007), (2, 3), [4., 2., 2., 0., 0., 0., 1.], Seed::None, 0., Extra::None),
    cell((170, 250), (0.2, 0.5), (0.004, 0.007), (2, 3), [1., 4., 1., 1., 0., 0.2, 1.], Seed::None, 0., Extra::None),
    cell((160, 240), (0.2, 0.55), (0.004, 0.007), (2, 3), [3., 2., 2., 1., 0.3, 0.2, 0.5], Seed::None, 0., Extra::None),
    cell((60, 110), (0.15, 0.4), (0.004, 0.007), (2, 3), [3., 2., 1., 0.2, 0., 0., 1.], Seed::None, 0., Extra::Clover),
    cell((150, 230), (0.2, 0.5), (0.004, 0.007), (2, 3), [0., 1., 1., 3., 1., 1., 0.], Seed::None, 0., Extra::None),
    cell((70, 120), (0.15, 0.45), (0.004, 0.007), (2, 3), [1., 2., 1., 1., 0.3, 1., 1.], Seed::None, 0., Extra::Leaves),
    cell(
        (110, 170),
        (0.12, 0.35),
        (0.004, 0.007),
        (2, 3),
        [2., 2., 1., 0.5, 0., 1., 2.],
        Seed::None,
        0.,
        Extra::Clover,
    ),
    cell((180, 260), (0.18, 0.5), (0.004, 0.007), (2, 3), [3., 1., 4., 0.5, 0., 0., 0.], Seed::None, 0., Extra::None),
];

/// A small deterministic generator (xorshift) for the blades.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }

    /// One of `weights`, by their shares.
    fn pick(&mut self, weights: &[f32]) -> usize {
        let mut at = self.next() * weights.iter().sum::<f32>();
        weights
            .iter()
            .position(|w| {
                at -= w;
                at < 0.
            })
            .unwrap_or(0)
    }
}

/// The supersampled picture of a cell: colour and coverage per sample.
struct Canvas {
    n: usize,
    colour: Vec<[f32; 3]>,
    alpha: Vec<f32>,
}

impl Canvas {
    fn disc(&mut self, x: f32, y: f32, radius: f32, rgb: [f32; 3]) {
        let n = self.n as i64;
        let (x0, x1) = (((x - radius).floor() as i64).max(0), ((x + radius).ceil() as i64).min(n - 1));
        let (y0, y1) = (((y - radius).floor() as i64).max(0), ((y + radius).ceil() as i64).min(n - 1));
        for py in y0..=y1 {
            for px in x0..=x1 {
                if (px as f32 + 0.5 - x).hypot(py as f32 + 0.5 - y) <= radius {
                    let i = py as usize * self.n + px as usize;
                    self.colour[i] = rgb;
                    self.alpha[i] = 1.;
                }
            }
        }
    }

    /// A stroke along `at(t)`, t in 0..1, of `radius(t)` and `colour(t)`.
    fn stroke(
        &mut self,
        length: f32,
        at: &dyn Fn(f32) -> [f32; 2],
        radius: &dyn Fn(f32) -> f32,
        colour: &dyn Fn(f32) -> [f32; 3],
    ) {
        let steps = ((length / 1.2) as usize).max(2);
        for j in 0..=steps {
            let t = j as f32 / steps as f32;
            let [x, y] = at(t);
            self.disc(x, y, radius(t).max(0.8) * 0.5, colour(t));
        }
    }
}

struct Blade {
    root: [f32; 2],
    lean: f32,
    bend: f32,
    length: f32,
    width: f32,
    base: [f32; 3],
    depth: f32,
    seed: bool,
}

/// One clump of cell (`column`, `row`), drawn into a `CELL` x `CELL` RGBA picture of the atlas: blades fanning from the
/// bottom of two to five sub-tufts of different heights, tapering, bent, dark at the root and paler at the tip, back ones
/// darker, with seed heads, dock or clover leaves or fallen leaves as the cell says. Each clump has its own lean, spread,
/// tone and colour, so neighbours do not repeat.
fn clump(column: usize, row: usize, out: &mut [u8], stride: usize, greens: Option<&[[f32; 3]]>) {
    let n = CELL * SUPER;
    let nf = n as f32;
    let mut canvas = Canvas { n, colour: vec![[0f32; 3]; n * n], alpha: vec![0f32; n * n] };
    let id = (row * COLUMNS + column) as u64;
    let spec = &CELLS[id as usize];
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (id + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    for _ in 0..4 {
        random.next();
    }
    let tone_clump = random.between(0.85, 1.15);
    let clump_lean = random.between(-0.3, 0.3);
    let tufts = spec.tufts.0 + (random.next() * (spec.tufts.1 - spec.tufts.0 + 1) as f32) as usize;
    // The sub-tufts: where they root, how tall (the tallest 1), how they lean.
    let centres: Vec<(f32, f32, f32, f32)> = (0..tufts)
        .map(|k| {
            let spot =
                if tufts == 1 { 0.5 } else { 0.5 + (k as f32 / (tufts - 1) as f32 - 0.5) * random.between(0.35, 0.6) };
            (
                spot + random.between(-0.04, 0.04),
                if k == 0 { 1. } else { random.between(0.5, 0.95) },
                random.between(0.12, 0.26),
                random.between(-0.3, 0.3),
            )
        })
        .collect();
    let count = (spec.blades.0 + (random.next() * (spec.blades.1 - spec.blades.0) as f32) as usize) * 8 / 5;
    let mut blades = Vec::with_capacity(count);
    for _ in 0..count {
        let (spot, height, spread, tuft_lean) = centres[random.pick(&vec![1.; tufts])];
        let root = [nf * (spot + random.between(-spread, spread)), nf * (0.985 + random.between(-0.01, 0.0))];
        let lean = random.between(-0.5, 0.5) + clump_lean + tuft_lean + (root[0] / nf - 0.5) * -0.9;
        let tall = random.next();
        let length = nf * height * random.between(spec.length.0, spec.length.1) * if tall > 0.85 { 1.1 } else { 1. };
        let seed = spec.seeds != Seed::None && length > nf * 0.6 && random.next() < spec.seed_share * 1.2;
        let index = random.pick(&spec.palette);
        let pale = match greens {
            // The material's colours are albedo as the ground draws them: the blade's tone takes them back to it. The dry
            // blades lean only [`DRY_SHARE`] of the way to their straw or brown, so they read as dry tips in the sward,
            // not as pale tufts on it.
            Some(g) if !g.is_empty() => {
                let own = g[(random.next() * g.len() as f32) as usize % g.len()].map(|v| v / TONE);
                let share = match (GREENS.contains(&index), row) {
                    (true, 0) => TALL_GREEN,
                    (true, _) => SWARD_GREEN,
                    (false, 0) => DRY_SHARE.0,
                    _ => DRY_SHARE.1,
                };
                // A green blade leans to the olive in the tall tufts and to the fresh green in the sward, a dry one to its
                // own straw or brown.
                let to = match (GREENS.contains(&index), row) {
                    (true, 0) => PALETTE[1],
                    (true, _) => PALETTE[0],
                    _ => PALETTE[index],
                };
                [0, 1, 2].map(|k| own[k] + (to[k] - own[k]) * share)
            }
            _ => PALETTE[index],
        };
        let jitter = random.between(0.88, 1.12);
        blades.push(Blade {
            root,
            lean: if seed { lean * 0.5 } else { lean },
            bend: random.between(-0.5, 0.5),
            length: if seed { (length * 1.15).min(nf * 0.97) } else { length },
            width: nf * random.between(spec.width.0, spec.width.1) * 1.35,
            base: pale.map(|v| v * jitter * tone_clump),
            depth: random.next(),
            seed,
        });
    }
    // The blades behind first, and darker.
    blades.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    // With the ground's materials the blades stay near the material's own colour ([`MATERIAL_RAMP`]): the drawn ramp's
    // dark bases put the sward at 0.84 of the bare lawn beside it.
    let [depth_lo, depth_span, base, rise] =
        if greens.is_some_and(|g| !g.is_empty()) { MATERIAL_RAMP } else { [0.8, 0.3, 0.5, 0.55] };
    let fresh = |rgb: [f32; 3], depth: f32, t: f32| {
        let tone = TONE * (depth_lo + depth_span * depth) * (base + rise * t.sqrt());
        rgb.map(|v| (v * tone).clamp(0., 255.))
    };
    let straw = PALETTE[3].map(|v| v * TONE);
    for b in &blades {
        let at = |t: f32| {
            [
                b.root[0] + b.length * (t * b.lean.sin() + b.bend * t * t * 0.5),
                b.root[1] - b.length * (t * b.lean.cos() - 0.15 * b.bend.abs() * t * t),
            ]
        };
        let radius = |t: f32| b.width * (1. - t).powf(0.8) * if b.seed { 0.6 } else { 1. };
        let colour = |t: f32| {
            let c = fresh(b.base, b.depth, t);
            let tip = ((t - 0.6).max(0.) / 0.4 * 0.06).min(0.06);
            [0, 1, 2].map(|k| c[k] + (straw[k] - c[k]) * tip)
        };
        canvas.stroke(b.length, &at, &radius, &colour);
        if b.seed {
            seed_head(&mut canvas, &mut random, spec.seeds, b.length, &at, b.width);
        }
    }
    match spec.extra {
        Extra::None => {}
        Extra::Dock => dock(&mut canvas, &mut random, tone_clump),
        Extra::Clover => clover(&mut canvas, &mut random, tone_clump),
        Extra::Leaves => leaves(&mut canvas, &mut random),
    }
    // Down to the cell: the mean colour of the covered samples, the coverage as alpha; the empty pixels take the clump's
    // mean colour so the filter finds no dark halo.
    let (mut sum, mut weight) = ([0f32; 3], 0f32);
    for (c, a) in canvas.colour.iter().zip(&canvas.alpha) {
        for k in 0..3 {
            sum[k] += c[k] * a;
        }
        weight += a;
    }
    let mean = sum.map(|s| s / weight.max(1.));
    for y in 0..CELL {
        for x in 0..CELL {
            let (mut c, mut a) = ([0f32; 3], 0f32);
            for sy in 0..SUPER {
                for sx in 0..SUPER {
                    let i = (y * SUPER + sy) * n + x * SUPER + sx;
                    for (c, v) in c.iter_mut().zip(canvas.colour[i]) {
                        *c += v * canvas.alpha[i];
                    }
                    a += canvas.alpha[i];
                }
            }
            let rgb = if a > 0. { c.map(|v| v / a) } else { mean };
            let grey = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            let rgb = rgb.map(|v| {
                grey + (v - grey)
                    * match (greens.is_some(), row) {
                        (true, 0) => MATERIAL_KEEP.0,
                        (true, _) => MATERIAL_KEEP.1,
                        _ => KEEP,
                    }
            });
            let at = ((row * CELL + y) * stride + column * CELL + x) * 4;
            out[at..at + 3].copy_from_slice(&rgb.map(|v| v.round() as u8));
            out[at + 3] = (a / (SUPER * SUPER) as f32 * 255.).round() as u8;
        }
    }
}

/// A seed head on the top fifth of a long blade: spikelets off the stem (panicle) or a thick dense spike.
fn seed_head(
    canvas: &mut Canvas,
    random: &mut Random,
    kind: Seed,
    length: f32,
    at: &dyn Fn(f32) -> [f32; 2],
    width: f32,
) {
    let nf = canvas.n as f32;
    // November: the heads are dead, grey-brown and thin (pale tan ones read as orange flowers at 10-30 m).
    let tan = [random.between(132., 146.), random.between(120., 130.), random.between(62., 72.)];
    let head = tan.map(|v| v * TONE * 0.5);
    let [x, y] = at(0.8);
    let [tx, ty] = at(1.);
    let (dx, dy) = (tx - x, ty - y);
    let span = dx.hypot(dy).max(1.);
    match kind {
        Seed::Spike => {
            canvas.stroke(
                span,
                &|t| [x + dx * t, y + dy * t],
                &|t| nf * 0.012 * (1. - (t - 0.5).abs() * 1.4).max(0.3),
                &|t| head.map(|v| v * (0.85 + 0.2 * t)),
            );
        }
        Seed::Panicle => {
            for k in 0..16 {
                let t = 0.82 + 0.18 * k as f32 / 16.;
                let [px, py] = at(t);
                let side = if k % 2 == 0 { 1. } else { -1. };
                let reach = nf * random.between(0.012, 0.028) * (1.15 - (t - 0.82) / 0.18 * 0.7);
                let (ux, uy) = (dx / span, dy / span);
                let end = [px + side * reach * uy.abs().max(0.4) + ux * reach * 0.6, py - (-uy).max(0.3) * reach];
                canvas.stroke(
                    reach,
                    &|s| [px + (end[0] - px) * s, py + (end[1] - py) * s],
                    &|s| width * (0.45 + s * 0.4),
                    &|s| head.map(|v| v * (0.9 + 0.2 * s)),
                );
            }
        }
        Seed::None => {}
    }
    let _ = length;
}

/// Broad dock leaves: a pointed oval with a pale midrib, olive to red-brown.
fn dock(canvas: &mut Canvas, random: &mut Random, tone: f32) {
    let nf = canvas.n as f32;
    for _ in 0..2 + (random.next() * 2.) as usize {
        let (x, y) = (nf * random.between(0.25, 0.75), nf * random.between(0.8, 0.96));
        let angle = random.between(-1.2, 1.2);
        let length = nf * random.between(0.22, 0.4);
        let red = random.next();
        let base = [74. + 40. * red, 88. - 20. * red, 42. + 4. * red].map(|v| v * tone * TONE);
        let (s, c) = angle.sin_cos();
        let at = |t: f32| [x + s * length * t, y - c * length * t * (1. - 0.2 * t)];
        let width = nf * random.between(0.05, 0.08);
        canvas.stroke(length, &at, &|t| width * 2. * (t * std::f32::consts::PI).sin().powf(0.7), &|t| {
            base.map(|v| v * (0.7 + 0.4 * t))
        });
        canvas.stroke(length, &at, &|_| nf * 0.004, &|_| base.map(|v| v * 1.35));
    }
}

/// Trifoliate clover leaves on short stems.
fn clover(canvas: &mut Canvas, random: &mut Random, tone: f32) {
    let nf = canvas.n as f32;
    for _ in 0..9 + (random.next() * 5.) as usize {
        let (x, y) = (nf * random.between(0.2, 0.8), nf * 0.985);
        let (top, lean) = (nf * random.between(0.1, 0.38), random.between(-0.5, 0.5));
        let (ex, ey) = (x + top * lean.sin(), y - top * lean.cos());
        let green = [60., 88., 42.].map(|v| v * tone * TONE * random.between(0.85, 1.2));
        canvas.stroke(top, &|t| [x + (ex - x) * t, y + (ey - y) * t], &|_| nf * 0.004, &|t| {
            green.map(|v| v * (0.6 + 0.4 * t))
        });
        let r = nf * random.between(0.018, 0.03);
        for k in 0..3 {
            let a = k as f32 * 2.094 + lean + 0.5;
            canvas.disc(
                ex + a.cos() * r,
                ey - a.sin().abs() * r * 0.8 - r * 0.3,
                r,
                green.map(|v| v * (1. + 0.05 * k as f32)),
            );
        }
    }
}

/// Fallen leaves, brown, orange and dull yellow, lying in the foot of the sward.
fn leaves(canvas: &mut Canvas, random: &mut Random) {
    let nf = canvas.n as f32;
    let colours: [[f32; 3]; 4] = [[104., 70., 34.], [122., 90., 42.], [82., 56., 30.], [128., 106., 54.]];
    for _ in 0..4 + (random.next() * 3.) as usize {
        let (x, y) = (nf * random.between(0.15, 0.85), nf * random.between(0.7, 0.95));
        let angle = random.between(-1.3, 1.3);
        let length = nf * random.between(0.09, 0.15);
        let base = colours[random.pick(&[1., 1., 1., 1.])].map(|v| v * TONE * random.between(0.85, 1.1));
        let (s, c) = angle.sin_cos();
        let at = |t: f32| [x + s * length * (t - 0.5), y - c * length * (t - 0.5) * 0.5];
        let width = length * random.between(0.5, 0.75);
        canvas.stroke(
            length,
            &at,
            &|t| width * (t * std::f32::consts::PI).sin().powf(0.8) * (1. + 0.15 * (t * 18.).sin()),
            &|t| base.map(|v| v * (0.85 + 0.2 * t)),
        );
        canvas.stroke(length, &at, &|_| nf * 0.003, &|_| base.map(|v| v * 0.7));
    }
}

/// The atlas's size in pixels, `(width, height)`.
pub fn atlas_size() -> (usize, usize) {
    (CELL * COLUMNS, CELL * ROWS)
}

/// The atlas as RGBA, `COLUMNS * CELL` wide and `ROWS * CELL` high.
pub fn atlas_rgba() -> Vec<u8> {
    atlas_rgba_with(None)
}

/// [`atlas_rgba`] whose green blades take colours from `greens` (display RGB, the ground's grass material) at their
/// full saturation, so the tufts are of the ground's own grass.
fn atlas_rgba_with(greens: Option<&[[f32; 3]]>) -> Vec<u8> {
    let (w, h) = (CELL * COLUMNS, CELL * ROWS);
    let mut rgba = vec![0u8; w * h * 4];
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            clump(column, row, &mut rgba, w, greens);
        }
    }
    rgba
}

/// The atlas: `ROWS` rows of `COLUMNS` clumps, as a DXT5 `.dds`.
pub fn atlas() -> Vec<u8> {
    atlas_with(None)
}

/// [`atlas`] with the green blades in `greens` ([`atlas_rgba_with`]).
pub fn atlas_with(greens: Option<&[[f32; 3]]>) -> Vec<u8> {
    rbr_image::encode(true, (CELL * COLUMNS) as u32, (CELL * ROWS) as u32, atlas_rgba_with(greens))
}

/// Metres a clump is tall at `size = 1`'s renderer cell scale: the renderer's cell is `0.09 * sqrt(size)` metres
/// (`CELL_PER_SIZE`), a base clump 0.8 to 1.2 of it times the piece's height multiple.
const CELL_METRES: f32 = 0.17;
/// The tall and the fine rows' clumps against [`CELL_METRES`]: the renderer's clump count is set by the cell (at most 48 a
/// square metre), so bigger clumps are what closes the sward over the ground's material (at 1, 0.2 m tufts left the
/// lime ground showing between them; P10 4811, /tmp/grass/fx). The fine row's are smaller than the cell: grazed and cut
/// grass 0.08 to 0.12 m high with the ground's own grass between the clumps (at 1.2 the 0.14 to 0.2 m sward stood as a
/// rough meadow on every pasture and lawn, where the video's are cropped: Theux 7.6-7.9 km,
/// /tmp/spa26/sward/sward3-theux14.jpg).
const FULLER: (f32, f32) = (2.0, 0.95);
/// The renderer widens its cards by this much against their cell (`FX_WIDEN`): the atlas's cells are square, so a piece's
/// width multiple takes it back.
const WIDEN: f32 = 1.8;

/// The `[ReRbrGrass]` keys (`key`, `value`) for the atlas `texture` and the cover map `cover` over the
/// stage rectangle `rect` (`xmin, ymin, xmax, ymax`, metres in the stage's frame): every clump a piece of one group, no
/// base grass, no luminance or colour test (the cover decides where). Meadow tufts stand 1.8 to 2.8 of a cell, the fine
/// short grass 0.5 to 0.7 ([`FULLER`]), and each has its own width.
pub fn section(texture: &str, cover: &str, tint: Option<&str>, rect: [f64; 4]) -> Vec<(String, String)> {
    let mut keys: Vec<(String, String)> = vec![
        ("texture".into(), texture.into()),
        ("grid".into(), format!("{COLUMNS},{ROWS}")),
        ("base".into(), "0".into()),
        ("size".into(), format!("{:.2}", (CELL_METRES / 0.09).powi(2))),
        ("luminance".into(), "0,1".into()),
        ("group0".into(), "1".into()),
    ];
    let mut random = Random(77);
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let (height, chance) = if row == 1 {
                // The low things (clover, fallen leaves) are rarer than the sward.
                (random.between(0.7, 1.0) * FULLER.1, [1.0, 1.0, 0.6, 0.25, 0.3, 0.15, 0.25, 1.0][column])
            } else {
                // Tall tufts, mostly dry ones (straw, brown, pale: the rank grass's dead stalks); the dock rare.
                (random.between(0.9, 1.4) * FULLER.0, [0.15, 0.25, 0.45, 0.15, 0.2, 0.05, 0.25, 0.45][column])
            };
            keys.push((
                format!("group0_piece{}", row * COLUMNS + column),
                format!(
                    "{},{row},1,1,{chance:.2},{:.3},{:.3}",
                    column + 1,
                    height / WIDEN * random.between(0.9, 1.4),
                    height
                ),
            ));
        }
    }
    keys.push(("cover".into(), cover.into()));
    if let Some(tint) = tint {
        keys.push(("tint".into(), tint.into()));
        keys.push(("tint_mix".into(), format!("{TINT_MIX}")));
    }
    keys.push(("cover_rect".into(), format!("{:.1},{:.1},{:.1},{:.1}", rect[0], rect[1], rect[2], rect[3])));
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grass_is_green_olive_or_straw_but_not_road_soil_or_shade() {
        assert!(grassy([92, 104, 64]), "olive meadow");
        assert!(grassy([36, 40, 22]), "the same, stored dark");
        assert!(grassy([70, 100, 50]), "green");
        assert!(grassy([150, 138, 96]), "straw");
        assert!(!grassy([100, 100, 104]), "tarmac");
        assert!(!grassy([130, 100, 70]), "ploughed soil");
        assert!(!grassy([8, 10, 6]), "shade");
    }

    #[test]
    fn a_picture_votes_its_own_square_only_and_woods_take_none() {
        let mut cover = Cover::new([0., 0., 4., 4.]);
        cover.clumped = false;
        cover.classed = false;
        let green = [90u8, 104, 60, 255].repeat(64);
        // An 8 x 8 picture (a pixel a texel) of the 4 m square: all grass, but a wood over the right half.
        let wood: Vec<f32> = (0..64).map(|i| if i % 8 >= 4 { 1. } else { 0. }).collect();
        cover.paint(&green, 8, 8, [0., 0.], 4., [0., 0., 4., 4.], Some(&wood), None, &|_, _| 1.);
        let png = cover.png().unwrap();
        let decoded = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        assert_eq!((decoded.info().width, decoded.info().height), (8, 8));
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        let mut texels = vec![0; 64];
        reader.next_frame(&mut texels).unwrap();
        assert_eq!(texels, [255, 255, 255, 255, 0, 0, 0, 0].repeat(8));
        assert_eq!(cover.rect(), [0., 0., 4., 4.]);
    }

    #[test]
    fn a_crowds_trodden_ground_is_blocked_inside_its_rectangle_only() {
        let mut cover = Cover::new([0., 0., 20., 20.]);
        // A disc of 2 m about (10, 10), asked over a rectangle reaching past the cover's corner.
        cover.block_where([7., 7., 30., 13.], &|e, n| (e - 10.).hypot(n - 10.) < 2.);
        let at = |c: &Cover, e: f64, n: f64| c.blocked[(n / TEXEL) as usize * c.size[0] + (e / TEXEL) as usize];
        assert!(at(&cover, 10., 10.) && at(&cover, 11.4, 10.) && !at(&cover, 12.3, 10.) && !at(&cover, 5., 10.));
        // Outside the rectangle nothing, whatever `inside` says.
        cover.block_where([0., 0., 1., 1.], &|_, _| true);
        assert!(at(&cover, 0.2, 0.2) && !at(&cover, 1.8, 1.8));
    }

    #[test]
    fn a_side_roads_faces_block_the_ground_under_and_just_about_them() {
        let mut cover = Cover::new([0., 0., 20., 20.]);
        let face = rbr_btb_writer::geometry::Triangle {
            pos: [[2., 2., 0.], [10., 2., 0.], [2., 10., 0.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        cover.block_faces(&[face], 0.3);
        let blocked = |e: f64, n: f64| cover.blocked[(n / TEXEL) as usize * cover.size[0] + (e / TEXEL) as usize];
        assert!(blocked(3.25, 3.25) && blocked(4.25, 1.75) && blocked(5.75, 5.75));
        assert!(!blocked(4.25, 1.25) && !blocked(9.25, 9.25) && !blocked(6.75, 6.75));
    }

    #[test]
    fn the_sward_has_gaps_and_is_thinner_beside_the_strip() {
        let mut cover = Cover::new([0., 0., 100., 100.]);
        let green = [90u8, 104, 60, 255].repeat(200 * 200);
        cover.paint(&green, 200, 200, [0., 0.], 100., [0., 0., 100., 100.], None, None, &|_, _| 1.);
        let share = |cover: &Cover| {
            let png = cover.png().unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
            let mut texels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut texels).unwrap();
            texels.iter().filter(|&&t| t != 0).count() as f32 / texels.len() as f32
        };
        let open = share(&cover);
        assert!((0.75..0.97).contains(&open), "{open}");
        // The same field with a strip across its middle: the metre beside it thins out.
        let stations: Vec<_> = (0..200)
            .map(|i| crate::verge::Station {
                centre: [i as f64 * 0.5, 50.],
                normal: [0., 1.],
                left: 0.5,
                right: 0.5,
                paint: [true; 2],
            })
            .collect();
        cover.block(&stations, 0.);
        let edge = |cover: &Cover| {
            let png = cover.png().unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
            let mut texels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut texels).unwrap();
            // Rows 102..104 and 97..99 (a metre either side), against rows 2..6 and 194..198.
            let rows = |r: std::ops::Range<usize>| {
                r.map(|y| texels[y * 200..(y + 1) * 200].iter().filter(|&&t| t != 0).count()).sum::<usize>() as f32
            };
            (rows(102..104) + rows(97..99)) / (rows(2..6) + rows(194..198))
        };
        assert!(edge(&cover) < 0.95, "{}", edge(&cover));
    }

    #[test]
    fn grass_along_a_fence_is_rank_for_its_margin_only() {
        let mut cover = Cover::new([0., 0., 20., 20.]);
        cover.rank_along([[[0., 10.], [20., 10.]].as_slice()], MARGIN);
        let rank = |e: f64, n: f64| cover.rank[(n / TEXEL) as usize * cover.size[0] + (e / TEXEL) as usize];
        assert!(rank(5., 10.2) && rank(15., 8.8) && rank(15., 11.3));
        assert!(!rank(5., 12.) && !rank(5., 7.9));
    }

    #[test]
    fn a_mown_or_hand_grazed_side_gets_no_rank_band_along_its_hedge_and_a_default_grazed_one_keeps_it() {
        // A hedge along y = 10: mown sward over x 0-7, grazed by hand over 7-14, grazed by default over 14-20.
        use crate::sward::{Kind, Side};
        let mut cover = Cover::new([0., 0., 20., 20.]);
        let cells = (0..20).flat_map(|x| {
            let side = match x {
                0..7 => Side::of(Kind::Mown),
                7..14 => Side { hand: true, ..Side::of(Kind::Grazed) },
                _ => Side::of(Kind::Grazed),
            };
            (8..13).map(move |y| ([x as f64, y as f64], 1., side))
        });
        cover.sward_cells(cells);
        cover.rank_along([[[0., 10.], [20., 10.]].as_slice()], MARGIN);
        let rank = |e: f64, n: f64| cover.rank[(n / TEXEL) as usize * cover.size[0] + (e / TEXEL) as usize];
        assert!((0..27).all(|k| !rank(0.25 + k as f64 * 0.5, 10.2) && !rank(0.25 + k as f64 * 0.5, 9.)));
        assert!(rank(15., 10.2) && rank(18., 9.));
    }

    #[test]
    fn the_roadsides_sward_sets_its_cells_texels() {
        let mut cover = Cover::new([0., 0., 20., 20.]);
        cover.sward_cells([([4., 6.], 1., crate::sward::Side::of(crate::sward::Kind::Grazed))].into_iter());
        let kind =
            |e: f64, n: f64| cover.sides[(n / TEXEL) as usize * cover.size[0] + (e / TEXEL) as usize].map(|s| s.kind);
        assert_eq!(
            (kind(4.2, 6.2), kind(4.8, 6.8)),
            (Some(crate::sward::Kind::Grazed), Some(crate::sward::Kind::Grazed))
        );
        assert_eq!((kind(3.8, 6.2), kind(5.2, 6.2), kind(4.2, 7.2)), (None, None, None));
    }

    #[test]
    fn every_side_is_short_beside_the_strip_a_rank_one_tall_behind_and_a_hand_height_decides() {
        // A strip along y = 10, rank to its north, grazed to its south; then the north a hand verge 0.6 m high.
        use crate::sward::{Kind, Side};
        let column = |north: Side| {
            let mut cover = Cover::new([0., 0., 20., 20.]);
            cover.close_sward();
            let stations: Vec<_> = (0..40)
                .map(|i| crate::verge::Station {
                    centre: [i as f64 * 0.5, 10.],
                    normal: [0., 1.],
                    left: 0.5,
                    right: 0.5,
                    paint: [true; 2],
                })
                .collect();
            cover.block(&stations, 0.);
            let green = [90u8, 104, 60, 255].repeat(40 * 40);
            cover.paint(&green, 40, 40, [0., 0.], 20., [0., 0., 20., 20.], None, None, &|_, _| 1.);
            let cells = (0..20).flat_map(move |x| {
                (0..20).map(move |y| ([x as f64, y as f64], 1., if y >= 10 { north } else { Side::of(Kind::Grazed) }))
            });
            cover.sward_cells(cells);
            let png = cover.png().unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
            let mut texels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut texels).unwrap();
            (0..40).map(|row| texels[row * 40 + 20]).collect::<Vec<u8>>()
        };
        // (rows from the south: the strip's are 19 and 20)
        let rank = column(Side::of(Kind::Rank));
        let first = 20 + rank[20..].iter().position(|&t| t != 0).unwrap();
        // The texel beside the strip fine on both sides, the rank's next ones mostly tall, the grazed all fine.
        assert!(rank[first] == 254 && rank[first + 2] < 128, "{rank:?}");
        assert!(rank[..20].iter().all(|&t| t == 0 || t == 254), "{rank:?}");
        let hand = column(Side { kind: Kind::Verge, hand: true, height: Some(0.6), floor: None });
        let first = 20 + hand[20..].iter().position(|&t| t != 0).unwrap();
        assert!(hand[first] <= RANK_EDGE, "{hand:?}");
        // A verge without a hand height is the fine sward: its tufts are the cards'.
        let verge = column(Side::of(Kind::Verge));
        assert!(verge[20..].iter().all(|&t| t == 0 || t == 254), "{verge:?}");
        assert!(verge[20..].contains(&254));
        // The forest floor has none, its short strip beside the asphalt too (that is the ground's); the open side keeps its own.
        let floor = column(Side { floor: Some(0.4), ..Side::of(Kind::Verge) });
        assert!(floor[20..].iter().all(|&t| t == 0) && floor[..20] == verge[..20], "{floor:?}");
    }

    #[test]
    fn no_fine_sward_grows_under_the_woods_crowns_by_the_road_but_a_rank_band_does() {
        use crate::sward::{Kind, Side};
        // A strip along y = 10, grazed to its south, rank to its north; crowns over x 0-10, open over x 10-20.
        let mut cover = Cover::new([0., 0., 20., 20.]);
        cover.close_sward();
        let stations: Vec<_> = (0..40)
            .map(|i| crate::verge::Station {
                centre: [i as f64 * 0.5, 10.],
                normal: [0., 1.],
                left: 0.5,
                right: 0.5,
                paint: [true; 2],
            })
            .collect();
        cover.block(&stations, 0.);
        let green = [90u8, 104, 60, 255].repeat(40 * 40);
        cover.paint(&green, 40, 40, [0., 0.], 20., [0., 0., 20., 20.], None, None, &|_, _| 1.);
        let cells = (0..20).flat_map(|x| {
            (0..20).map(move |y| ([x as f64, y as f64], 1., Side::of(if y < 10 { Kind::Grazed } else { Kind::Rank })))
        });
        cover.sward_cells(cells);
        cover.shade_roadside(&|e, _| if e < 10. { 1. } else { 0. });
        let png = cover.png().unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        let mut texels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut texels).unwrap();
        let at = |x: usize, y: usize| texels[y * 40 + x];
        // (rows from the south; the strip's are 19 and 20, row 21 the north's short edge)
        // ...but for the woods' herb patches, which grow off the short edge.
        let herbs = |v: u8| v == 0 || v == WOOD_HERBS.2;
        assert!((0..20).all(|x| (4..19).all(|y| herbs(at(x, y))) && at(x, 21) == 0), "fine sward under the crowns");
        let grown = (0..20).flat_map(|x| (4..19).map(move |y| (x, y))).filter(|&(x, y)| at(x, y) != 0).count();
        assert!((60..295).contains(&grown), "herb patches over most of the floor: {grown} of 300");
        assert!((20..40).all(|x| (4..19).all(|y| at(x, y) >= 180)), "the open pasture keeps its sward");
        assert!((0..20).all(|x| (23..36).all(|y| at(x, y) != 0)), "the rank band keeps its grass");
    }

    #[test]
    fn the_verge_is_rank_the_field_short_and_lawns_fine() {
        let (verge, crop, pasture, tussock, lawn) = (
            fine_share(1.5, Sward::Rough, 0.5),
            fine_share(40., Sward::Rough, 0.5),
            fine_share(1.5, Sward::Pasture, 0.5),
            fine_share(40., Sward::Pasture, 0.8),
            fine_share(40., Sward::Lawn, 0.9),
        );
        assert!(
            verge < 90 && crop > 190 && pasture > 215 && tussock < 200 && tussock < pasture && lawn == 254,
            "{verge} {crop} {pasture} {tussock} {lawn}"
        );
        let all = [Sward::Lawn, Sward::Pasture, Sward::Rough];
        assert!((0..=20).all(|k| fine_share(k as f32 * 3., all[k % 3], k as f32 / 20.) < 255));
    }

    #[test]
    fn the_tint_follows_the_grass_colour_and_is_white_where_none_grows() {
        let mut cover = Cover::new([0., 0., 64., 8.]);
        // The west half olive, the east none.
        let mut rgba = Vec::new();
        for _ in 0..8 * 8 {
            rgba.extend([80u8, 120, 40, 255]);
        }
        cover.paint(&rgba, 8, 8, [0., 0.], 8., [0., 0., 8., 8.], None, None, &|_, _| 1.);
        let png = cover.tint_png().unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        let mut texels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut texels).unwrap();
        assert_eq!(reader.info().width, 64);
        assert_eq!(&texels[..3], &[170, 255, 85]);
        assert_eq!(&texels[63 * 3..64 * 3], &[255, 255, 255]);
    }

    #[test]
    fn the_atlas_has_a_clump_in_every_cell() {
        let dds = atlas();
        assert!(dds.starts_with(b"DDS "));
        let keys = section("a.dds", "c.png", Some("t.png"), [0., 0., 10., 10.]);
        assert_eq!(keys.iter().filter(|(k, _)| k.starts_with("group0_piece")).count(), COLUMNS * ROWS);
        assert!(keys.contains(&("tint".into(), "t.png".into())));
    }
}
