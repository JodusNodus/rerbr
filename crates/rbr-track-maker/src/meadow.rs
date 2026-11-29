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
}

impl Cover {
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
        keep: &dyn Fn(f64, f64) -> f32,
    ) {
        let per_pixel = side / f64::from(w);
        let top = corner[1] + side;
        for py in 0..h {
            let n = top - (f64::from(py) + 0.5) * per_pixel;
            if n < own[1] || n >= own[3] {
                continue;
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
                // Steep ground, rock and stubble thin out: a texel keeps its grass with the probability `keep` says.
                let thin = keep(e, n);
                let grass = wood.is_none_or(|wood| wood[i] < WOODS) && (thin >= 1. || hash(tx, ty) < thin);
                let grass = match classes {
                    // From the land classes: meadow, lawn, crop and the verge grow grass. A pixel on the strip is not
                    // counted, so a texel the strip half covers is judged on its verge half.
                    Some((map, strip)) => {
                        if strip.road(e, n) {
                            continue;
                        }
                        grass && map.grows(e, n) && !self.blocked[at]
                    }
                    None => {
                        grass && grassy([rgba[4 * i], rgba[4 * i + 1], rgba[4 * i + 2]]) && !self.blocked[at]
                    }
                };
                self.seen[at] = self.seen[at].saturating_add(1);
                self.grass[at] = self.grass[at].saturating_add(u8::from(grass));
            }
        }
    }

    /// The map as an 8-bit greyscale PNG (255 where most of a texel's pixels were grass), row 0 at the south edge.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let texels: Vec<u8> =
            self.grass.iter().zip(&self.seen).map(|(&g, &s)| if s >= self.least && 2 * g >= s { 255 } else { 0 }).collect();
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

/// A texel's hash as a number in `0..1`.
fn hash(x: usize, y: usize) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFF_FFFF) as f32 / (1u64 << 24) as f32
}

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
}

/// November blade colours (display RGB) and their weights: dull olive and green, straw, pale straw, dead brown.
const BLADES: [([f32; 3], f32); 5] = [
    ([80., 98., 50.], 0.38),
    ([70., 94., 54.], 0.38),
    ([140., 126., 80.], 0.10),
    ([168., 150., 100.], 0.04),
    ([100., 82., 54.], 0.10),
];

/// The atlas's brightness against the table above: the renderer lights the atlas's own colours as albedo (the ground it
/// stands on is stored dark and lit up), so blades read as the measured 0.05 to 0.1 linear, not as a photo.
const TONE: f32 = 0.7;

/// Supersampling of the cell's picture.
const SUPER: usize = 3;

/// The atlas's rows: tufts of the meadow (long blades, some seed stems, drier) and fine short grass of the verge and
/// lawn (many thin blades, green), a row of `COLUMNS` clumps each.
const ROWS: usize = 2;

/// One clump of cell (`column`, `row`), drawn into a `CELL` x `CELL` RGBA picture of the atlas: blades fanning from the
/// bottom, tapering, bent, dark at the root and paler at the tip. Each clump has its own lean, spread, tone and bias of
/// colour, so neighbours do not repeat.
fn clump(column: usize, row: usize, out: &mut [u8], stride: usize) {
    let n = CELL * SUPER;
    let mut colour = vec![[0f32; 3]; n * n];
    let mut alpha = vec![0f32; n * n];
    let id = (row * COLUMNS + column) as u64;
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (id + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    for _ in 0..4 {
        random.next();
    }
    let fine = row == 1;
    // The clump's own colour bias (greener .. drier), tone, lean and spread.
    let dry = if fine { random.between(0., 0.35) } else { random.between(0., 1.) };
    let tone_clump = random.between(0.8, 1.2);
    let clump_lean = random.between(-0.35, 0.35);
    let spread = if fine { random.between(0.3, 0.45) } else { random.between(0.12, 0.3) };
    let blades = if fine { 170 + (random.next() * 70.) as usize } else { 70 + (random.next() * 50.) as usize };
    for k in 0..blades {
        let mut pick = random.next() * BLADES.iter().map(|b| b.1).sum::<f32>();
        pick = (pick + dry * if fine { 0.1 } else { 0.22 }).min(0.999);
        let base = BLADES
            .iter()
            .find(|b| {
                pick -= b.1;
                pick < 0.
            })
            .map_or(BLADES[0].0, |b| b.0);
        let shade = random.between(0.78, 1.15) * tone_clump;
        let root = [n as f32 * (0.5 + random.between(-spread, spread)), n as f32 * 0.98];
        let lean = random.between(-0.5, 0.5) + clump_lean + (root[0] / n as f32 - 0.5) * -0.9;
        // A few long stems with a seed head in the tufts.
        let stem = !fine && k % 9 == 0;
        let length = if fine {
            n as f32 * random.between(0.2, 0.55)
        } else if stem {
            n as f32 * random.between(0.8, 1.0)
        } else {
            n as f32 * random.between(0.3, 0.85)
        };
        let bend = random.between(-0.4, 0.4);
        let width = n as f32 * if fine { random.between(0.005, 0.01) } else { random.between(0.005, 0.011) };
        let steps = (length / 1.5) as usize;
        for j in 0..=steps {
            let t = j as f32 / steps as f32;
            let x = root[0] + length * (t * lean.sin() + bend * t * t * 0.5);
            let y = root[1] - length * (t * lean.cos() - 0.15 * bend.abs() * t * t);
            let thick = if stem && t > 0.85 { 2.4 } else { 1. };
            let radius = (width * (1. - t).powf(0.75) * thick).max(0.9) * 0.5;
            // Dark root, mid body, pale tip (the tip drifts to straw).
            let tone = shade * TONE * (0.5 + 0.55 * t.sqrt());
            let tip = (t - 0.6).max(0.) / 0.4 * 0.12;
            let rgb = [0, 1, 2].map(|c| (base[c] * tone + (BLADES[3].0[c] * TONE - base[c] * tone) * tip).clamp(0., 255.));
            let (x0, x1) = (((x - radius).floor() as i64).max(0), ((x + radius).ceil() as i64).min(n as i64 - 1));
            let (y0, y1) = (((y - radius).floor() as i64).max(0), ((y + radius).ceil() as i64).min(n as i64 - 1));
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                    if d <= radius {
                        let i = py as usize * n + px as usize;
                        colour[i] = rgb;
                        alpha[i] = 1.;
                    }
                }
            }
        }
    }
    // Down to the cell: the mean colour of the covered samples, the coverage as alpha; the empty pixels take the clump's
    // mean colour so the filter finds no dark halo.
    let (mut sum, mut weight) = ([0f32; 3], 0f32);
    for (c, a) in colour.iter().zip(&alpha) {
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
                    for k in 0..3 {
                        c[k] += colour[i][k] * alpha[i];
                    }
                    a += alpha[i];
                }
            }
            let rgb = if a > 0. { c.map(|v| v / a) } else { mean };
            let at = ((row * CELL + y) * stride + column * CELL + x) * 4;
            out[at..at + 3].copy_from_slice(&rgb.map(|v| v.round() as u8));
            out[at + 3] = (a / (SUPER * SUPER) as f32 * 255.).round() as u8;
        }
    }
}

/// The atlas: `ROWS` rows of `COLUMNS` clumps, as a DXT5 `.dds`.
pub fn atlas() -> Vec<u8> {
    let (w, h) = (CELL * COLUMNS, CELL * ROWS);
    let mut rgba = vec![0u8; w * h * 4];
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            clump(column, row, &mut rgba, w);
        }
    }
    rbr_btb_writer::textures::encode(true, w as u32, h as u32, rgba)
}

/// Metres a clump is tall at `size = 1`'s renderer cell scale: the renderer's cell is `0.09 * sqrt(size)` metres
/// (`CELL_PER_SIZE`), a base clump 0.8 to 1.2 of it times the piece's height multiple.
const CELL_METRES: f32 = 0.17;
/// The renderer widens its cards by this much against their cell (`FX_WIDEN`): the atlas's cells are square, so a piece's
/// width multiple takes it back.
const WIDEN: f32 = 1.8;

/// The `[ReRbrGrass]` keys (`key`, `value`) for the atlas `texture` and the cover map `cover` over the
/// stage rectangle `rect` (`xmin, ymin, xmax, ymax`, metres in the stage's frame): every clump a piece of one group, no
/// base grass, no luminance or colour test (the cover decides where). Meadow tufts stand 1 to 1.6 of a cell, the fine
/// short grass 0.8 to 1.15, and each has its own width.
pub fn section(texture: &str, cover: &str, rect: [f64; 4]) -> Vec<(String, String)> {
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
            let (height, chance) =
                if row == 1 { (random.between(0.7, 1.0), 1.0) } else { (random.between(0.9, 1.4), 0.8) };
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
    fn the_atlas_has_a_clump_in_every_cell() {
        let dds = atlas();
        assert!(dds.starts_with(b"DDS "));
        let keys = section("a.dds", "c.png", [0., 0., 10., 10.]);
        assert_eq!(keys.iter().filter(|(k, _)| k.starts_with("group0_piece")).count(), COLUMNS * ROWS);
    }
}
