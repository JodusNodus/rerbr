//! A LiDAR backdrop for the editor's top-down map: georeferenced PNG tiles baked once per stage from SPW's
//! point cloud, which the viewer reads like the orthophoto's (no LAZ in the viewer).
//!
//! Each tile is one class-coloured picture of the highest returns over a hillshade of the ground: ground by height
//! shade, vegetation green by its height over the ground, buildings red, water blue, power-line wires yellow,
//! bridges orange, unclassified returns grey. Rows run north first, like the orthophoto's. Tiles live inside the
//! stage's cache under [`SUBDIR`] (`<cache>/lidar-map/<m per px>/<E0>_<N0>_<side>.png`), aligned to multiples of
//! their side, and are never rewritten once baked.
//!
//! `rbr-track-maker lidar-map --route R --from KM --to KM --lidar DIR --cache DIR [--res M] [--tile M]`
//! bakes the corridor along the route (see `cli::HELP`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The tiles' folder inside a stage's cache.
pub const SUBDIR: &str = "lidar-map";
/// The default picture's metres per pixel.
pub const DEFAULT_RES: f64 = 0.5;
/// The default tile's side, metres (256 px at the default resolution).
pub const DEFAULT_TILE: f64 = 128.0;
/// How far either side of the route the tiles reach, metres.
pub const DEFAULT_HALF_WIDTH: f64 = 200.0;
/// SPW classes the picture draws (the rest is noise or never stands over the corridor).
const KEPT: [u8; 7] = [0, 1, 2, 4, 9, 10, 15];

/// Where the tile of `side` metres at `res` metres per pixel with south-west corner `(e0, n0)` is cached.
pub fn cache_path(cache: &Path, res: f64, e0: f64, n0: f64, side: f64) -> PathBuf {
    cache.join(SUBDIR).join(format!("{res}")).join(format!("{e0}_{n0}_{side}.png"))
}

/// Parses a tile file's name back to `(res, e0, n0, side)`; `None` for anything else in the folder.
pub fn parse_name(dir_res: &str, name: &str) -> Option<(f64, f64, f64, f64)> {
    let res: f64 = dir_res.parse().ok()?;
    let bare = name.strip_suffix(".png")?;
    let mut parts = bare.split('_');
    let (e0, n0, side) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some((res, e0, n0, side))
}

/// The tile (its south-west corner) holding the map position `(e, n)` at tiles of `side` metres.
pub fn tile_for(e: f64, n: f64, side: f64) -> (f64, f64) {
    ((e / side).floor() * side, (n / side).floor() * side)
}

/// The pixel column and row (fractions, row 0 north) of the map position `(e, n)` in the tile with south-west
/// corner `(e0, n0)` and north edge `n1` at `res` metres per pixel.
pub fn pixel_of(e: f64, n: f64, e0: f64, n1: f64, res: f64) -> (f64, f64) {
    ((e - e0) / res, (n1 - n) / res)
}

/// The map position (e, n) under the pixel `(x, y)` (fractions, row 0 north) of that tile.
pub fn map_of(x: f64, y: f64, e0: f64, n1: f64, res: f64) -> (f64, f64) {
    (e0 + x * res, n1 - y * res)
}

/// The hillshade (0 dark, 1 lit) of a ground grid (`z` rows north first, `w` by `h` cells of `res` metres):
/// a north-west sun 45 degrees up, borders replicated.
pub fn hillshade(z: &[f32], w: usize, h: usize, res: f64) -> Vec<f32> {
    const ZENITH: f64 = 45.0_f64.to_radians();
    const AZIMUTH: f64 = 315.0_f64.to_radians();
    let at = |x: usize, y: usize| z[y.min(h - 1) * w + x.min(w - 1)];
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (
                (at(x + 1, y) - at(x.saturating_sub(1), y)) as f64 / (2.0 * res),
                f64::from(at(x, y.saturating_sub(1)) - at(x, y + 1)) / (2.0 * res),
            );
            let slope = (dx * dx + dy * dy).sqrt().atan();
            // Downhill, clockwise from north: the sun lights slopes facing north-west.
            let aspect = (-dx).atan2(-dy);
            out[y * w + x] =
                (ZENITH.cos() * slope.cos() + ZENITH.sin() * slope.sin() * (AZIMUTH - aspect).cos()) as f32;
        }
    }
    out
}

/// Fills the ground-less cells of `z` (with `has` saying which cells hold ground) from their neighbours, for the
/// hillshade under canopy: each pass an empty cell takes its valid neighbours' mean, until none is left or `passes`
/// run out. Returns how many cells stayed empty.
pub fn fill_ground(z: &mut [f32], has: &mut [bool], w: usize, h: usize, passes: usize) -> usize {
    for _ in 0..passes {
        let mut done = true;
        let (before, filled) = (z.to_vec(), has.to_vec());
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if filled[i] {
                    continue;
                }
                let (mut sum, mut n) = (0.0f64, 0u32);
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if (dx, dy) != (0, 0)
                            && (0..w as i64).contains(&nx)
                            && (0..h as i64).contains(&ny)
                            && filled[ny as usize * w + nx as usize]
                        {
                            sum += f64::from(before[ny as usize * w + nx as usize]);
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    z[i] = (sum / f64::from(n)) as f32;
                    has[i] = true;
                } else {
                    done = false;
                }
            }
        }
        if done {
            break;
        }
    }
    has.iter().filter(|&&h| !h).count()
}

/// The picture's colour of one cell: `class` the highest return's SPW class, `above` its height over the ground,
/// `shade` the hillshade (0 dark, 1 lit), `height` the ground's height within the tile (0 low, 1 high).
pub fn colour(class: u8, above: f32, shade: f32, height: f32) -> [u8; 3] {
    let lit = |v: [f32; 3], dim: f32, lit: f32| {
        let k = (dim + (lit - dim) * shade).clamp(0.0, 1.5);
        v.map(|c| (c * k).round().clamp(0.0, 255.0) as u8)
    };
    match class {
        9 => [70, 130, 225],
        1 => lit([215.0, 70.0, 55.0], 0.65, 1.0),
        15 => [245, 235, 90],
        10 => lit([225.0, 140.0, 45.0], 0.65, 1.0),
        4 => {
            let t = (above / 12.0).clamp(0.0, 1.0);
            lit([135.0 + (25.0 - 135.0) * t, 190.0 + (95.0 - 190.0) * t, 110.0 + (45.0 - 110.0) * t], 0.45, 1.0)
        }
        0 => lit([140.0, 140.0, 135.0], 0.55, 1.0),
        _ => {
            let base = 95.0 + 70.0 * height;
            lit([base * 1.03, base * 0.99, base * 0.90], 0.0, 1.0)
        }
    }
}

/// One tile's accumulators: the ground's summed heights and counts, and the highest return's height and class.
struct Tile {
    ground_sum: Vec<f64>,
    ground_n: Vec<u32>,
    top_z: Vec<f32>,
    top_class: Vec<u8>,
}

impl Tile {
    fn new(px: usize) -> Tile {
        Tile {
            ground_sum: vec![0.0; px * px],
            ground_n: vec![0; px * px],
            top_z: vec![f32::NEG_INFINITY; px * px],
            top_class: vec![u8::MAX; px * px],
        }
    }

    fn is_empty(&self) -> bool {
        self.top_class.iter().all(|&c| c == u8::MAX)
    }

    fn add(&mut self, i: usize, p: &crate::lidar::Point) {
        if p.class == crate::lidar::GROUND {
            self.ground_sum[i] += f64::from(p.z);
            self.ground_n[i] += 1;
        }
        if p.z > self.top_z[i] {
            self.top_z[i] = p.z;
            self.top_class[i] = p.class;
        }
    }

    /// The tile's RGB rows, north first (`res` the metres per pixel, for the hillshade's gradients; `glo` and
    /// `ghi` the bake's ground range, so neighbouring tiles shade alike).
    fn picture(&self, px: usize, res: f64, glo: f32, ghi: f32) -> Vec<u8> {
        let mut z: Vec<f32> = Vec::with_capacity(px * px);
        let mut has: Vec<bool> = Vec::with_capacity(px * px);
        for i in 0..px * px {
            let n = self.ground_n[i];
            z.push(if n > 0 { (self.ground_sum[i] / f64::from(n)) as f32 } else { 0.0 });
            has.push(n > 0);
        }
        fill_ground(&mut z, &mut has, px, px, 64);
        let shade = hillshade(&z, px, px, res);
        let (lo, hi) = if ghi > glo { (glo, ghi) } else { (0.0, 1.0) };
        let mut rgb = vec![0u8; px * px * 3];
        for i in 0..px * px {
            let pixel = if !has[i] && self.top_class[i] == u8::MAX {
                [25, 25, 30]
            } else {
                let ground = if has[i] { z[i] } else { lo };
                let (class, above) = if self.top_class[i] == u8::MAX {
                    (crate::lidar::GROUND, 0.0)
                } else {
                    let above = self.top_z[i] - ground;
                    // Specks of unclassified noise hug the ground; water, wires, bridges and roofs stand
                    // even where the filled ground reads over them.
                    let class = if self.top_class[i] == crate::lidar::UNCLASSIFIED && above < 0.15 {
                        crate::lidar::GROUND
                    } else {
                        self.top_class[i]
                    };
                    (class, above.max(0.0))
                };
                colour(
                    class,
                    above,
                    shade[i].clamp(0.0, 1.0) * 0.75 + 0.25,
                    ((ground - lo) / (hi - lo)).clamp(0.0, 1.0),
                )
            };
            rgb[i * 3..i * 3 + 3].copy_from_slice(&pixel);
        }
        rgb
    }
}

fn write_png(path: &Path, px: u32, rgb: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension(format!("png.{}.tmp", std::process::id()));
    let file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), px, px);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(rgb)).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a bake wrote.
pub struct Baked {
    pub tiles: usize,
    pub written: usize,
    pub kept: usize,
    pub empty: usize,
}

/// Bakes the corridor `half` metres either side of `line` (map metres) at `res` metres per pixel in tiles of
/// `side` metres, from the LAZ tiles in `lidar`, into `cache` ([`SUBDIR`]). Tiles already there are kept.
pub fn bake(
    line: &[[f64; 2]],
    lidar: &Path,
    cache: &Path,
    res: f64,
    side: f64,
    half: f64,
    log: &dyn Fn(&str),
) -> Result<Baked, String> {
    if res <= 0.0 || side <= 0.0 || half <= 0.0 {
        return Err("lidar-map: res, tile and half-width are over 0".into());
    }
    let px = side / res;
    if (px - px.round()).abs() > 1e-9 || !(16.0..=1024.0).contains(&px) {
        return Err(format!("lidar-map: tile {side} m at {res} m/px is {px:.1} px (16 to 1024, whole)"));
    }
    let px = px.round() as usize;
    if line.len() < 2 {
        return Err("lidar-map: the route is empty".into());
    }
    // The corridor's tiles: every tile whose rect comes within `half` of the line.
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in line {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (tx0, ty0) = tile_for(lo[0] - half, lo[1] - half, side);
    let (tx1, ty1) = tile_for(hi[0] + half, hi[1] + half, side);
    let reach = half + side * std::f64::consts::SQRT_2;
    let mut wanted: Vec<(f64, f64)> = Vec::new();
    let mut ty = ty0;
    while ty <= ty1 {
        let mut tx = tx0;
        while tx <= tx1 {
            let near = line.iter().any(|p| {
                let (dx, dy) =
                    ((p[0] - (tx + side / 2.0)).abs() - side / 2.0, (p[1] - (ty + side / 2.0)).abs() - side / 2.0);
                dx.max(dy) <= reach
            });
            if near {
                wanted.push((tx, ty));
            }
            tx += side;
        }
        ty += side;
    }
    if wanted.is_empty() {
        return Err("lidar-map: no tiles cover the route".into());
    }
    log(&format!(
        "lidar-map: {} tiles of {side} m at {res} m/px along {:.1} km",
        wanted.len(),
        line.len() as f64 / 1000.0
    ));
    // Splat every LAZ tile's kept points into the tiles it overlaps (decoded once per process).
    let mut tiles: HashMap<(i64, i64), Tile> = HashMap::new();
    let mut laz: Vec<PathBuf> = std::fs::read_dir(lidar)
        .map_err(|e| format!("{}: {e}", lidar.display()))?
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("laz") || e.eq_ignore_ascii_case("las")))
        .collect();
    laz.sort();
    if laz.is_empty() {
        return Err(format!("no .laz tiles in {}", lidar.display()));
    }
    let key = |(tx, ty): (f64, f64)| ((tx / side).round() as i64, (ty / side).round() as i64);
    for path in &laz {
        let bounds = crate::lidar::bounds(path)?;
        let hit: Vec<(f64, f64)> = wanted
            .iter()
            .copied()
            .filter(|&(tx, ty)| tx < bounds[2] && tx + side > bounds[0] && ty < bounds[3] && ty + side > bounds[1])
            .collect();
        if hit.is_empty() {
            continue;
        }
        let points = crate::lidar::read(path, bounds, |p| KEPT.contains(&p.class))?;
        for p in &points {
            for &(tx, ty) in &hit {
                if p.e >= tx && p.e < tx + side && p.n >= ty && p.n < ty + side {
                    let i = (((p.e - tx) / res) as usize).min(px - 1);
                    let j = (((ty + side - p.n) / res) as usize).min(px - 1);
                    tiles.entry(key((tx, ty))).or_insert_with(|| Tile::new(px)).add(j * px + i, p);
                    break;
                }
            }
        }
    }
    // The bake's ground range, so neighbouring tiles shade alike.
    let (mut glo, mut ghi) = (f32::MAX, f32::MIN);
    for tile in tiles.values() {
        for i in 0..px * px {
            if tile.ground_n[i] > 0 {
                let z = (tile.ground_sum[i] / f64::from(tile.ground_n[i])) as f32;
                glo = glo.min(z);
                ghi = ghi.max(z);
            }
        }
    }
    // Render the touched tiles, keeping what is already baked.
    let (mut written, mut kept, mut empty) = (0, 0, 0);
    for &(tx, ty) in &wanted {
        let path = cache_path(cache, res, tx, ty, side);
        if path.is_file() {
            kept += 1;
            continue;
        }
        match tiles.remove(&key((tx, ty))) {
            Some(tile) if !tile.is_empty() => {
                write_png(&path, px as u32, &tile.picture(px, res, glo, ghi))?;
                written += 1;
            }
            _ => empty += 1,
        }
    }
    log(&format!("lidar-map: {written} written, {kept} kept, {empty} without points ({} tiles)", wanted.len()));
    Ok(Baked { tiles: wanted.len(), written, kept, empty })
}

/// `rbr-track-maker lidar-map --route R --from KM --to KM --lidar DIR --cache DIR [--res M] [--tile M]
/// [--half-width M]`: the corridor's LiDAR backdrop tiles (see the module docs).
pub fn command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let (mut route, mut lidar, mut cache): (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) = (None, None, None);
    let (mut from, mut to): (Option<f64>, Option<f64>) = (None, None);
    let (mut res, mut tile, mut half) = (DEFAULT_RES, DEFAULT_TILE, DEFAULT_HALF_WIDTH);
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--route" => route = Some(PathBuf::from(value)),
            "--from" => from = Some(value.parse().map_err(|_| format!("--from: not a number: {value}"))?),
            "--to" => to = Some(value.parse().map_err(|_| format!("--to: not a number: {value}"))?),
            "--lidar" => lidar = Some(PathBuf::from(value)),
            "--cache" => cache = Some(PathBuf::from(value)),
            "--res" => res = value.parse().map_err(|_| format!("--res: not a number: {value}"))?,
            "--tile" => tile = value.parse().map_err(|_| format!("--tile: not a number: {value}"))?,
            "--half-width" => half = value.parse().map_err(|_| format!("--half-width: not a number: {value}"))?,
            _ => return Err(format!("unknown option {flag}; see --help")),
        }
    }
    let (route, from, to, lidar, cache) = (
        route.ok_or("--route required")?,
        from.ok_or("--from required")?,
        to.ok_or("--to required")?,
        lidar.ok_or("--lidar required")?,
        cache.ok_or("--cache required")?,
    );
    let text = std::fs::read_to_string(&route).map_err(|e| format!("{}: {e}", route.display()))?;
    let wgs = crate::cli::route_points(&text)?;
    let projected: Vec<[f64; 2]> = wgs.iter().map(|&[lon, lat]| crate::geo::to_lambert(lon, lat)).collect();
    let plan = crate::route::smooth(&crate::route::clean(&projected), 1.0, 2.0);
    let (lo, hi) = (from * 1000.0, to * 1000.0);
    if !(hi > lo && lo >= 0.0) {
        return Err("--from must be at least 0 and before --to".into());
    }
    let mut at = 0.0;
    let mut line: Vec<[f64; 2]> = Vec::new();
    for w in plan.windows(2) {
        let step = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if at + step >= lo && at <= hi {
            if line.is_empty() {
                line.push(w[0]);
            }
            line.push(w[1]);
        }
        at += step;
    }
    if line.len() < 2 {
        return Err("--from/--to cover no route".into());
    }
    let log = |m: &str| crate::timing::say(m);
    bake(&line, &lidar, &cache, res, tile, half, &log)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_names_round_trip_and_reject_strays() {
        let path = cache_path(Path::new("/c"), 0.5, 750_200.0, 622_100.0, 128.0);
        assert_eq!(path, Path::new("/c/lidar-map/0.5/750200_622100_128.png"));
        assert_eq!(parse_name("0.5", "750200_622100_128.png"), Some((0.5, 750_200.0, 622_100.0, 128.0)));
        assert_eq!(parse_name("0.5", "750200_622100.png"), None);
        assert_eq!(parse_name("wide", "750200_622100_128.png"), None);
    }

    #[test]
    fn tiles_hold_their_points_and_pixels_round_trip() {
        assert_eq!(tile_for(750_200.0, 622_100.0, 128.0), (750_208.0 - 128.0, 622_080.0));
        // A point on the tile's north edge is the row above the one below it.
        let (e0, n1, res) = (750_080.0, 622_208.0, 0.5);
        let (x, y) = pixel_of(750_080.25, 622_207.75, e0, n1, res);
        assert!((x - 0.5).abs() + (y - 0.5).abs() < 1e-9, "{x} {y}");
        for (e, n) in [(750_080.0, 622_100.5), (750_150.75, 622_207.9), (750_207.9, 622_080.1)] {
            let (x, y) = pixel_of(e, n, e0, n1, res);
            let (e2, n2) = map_of(x, y, e0, n1, res);
            assert!((e - e2).abs() + (n - n2).abs() < 1e-9, "{e} {n}");
        }
    }

    #[test]
    fn a_flat_ground_shades_evenly_and_a_south_face_is_darker() {
        let w = 8;
        let flat = vec![100.0f32; w * w];
        let shade = hillshade(&flat, w, w, 0.5);
        assert!(shade.iter().all(|&s| (s - 0.7071).abs() < 1e-4), "{shade:?}");
        // Ground rising to the north faces south, away from the north-west sun.
        let tilted: Vec<f32> = (0..w * w).map(|i| 100.0 + (w - 1 - i / w) as f32 * 0.5).collect();
        let shade = hillshade(&tilted, w, w, 0.5);
        assert!(shade[w * 3 + 3] < 0.7071, "{:?}", &shade[w * 2..w * 4]);
        // And a west-facing slope (rising east) catches it.
        let tilted: Vec<f32> = (0..w * w).map(|i| 100.0 + (i % w) as f32 * 0.5).collect();
        let shade = hillshade(&tilted, w, w, 0.5);
        assert!(shade[w * 3 + 3] > 0.7071, "{:?}", &shade[w * 2..w * 4]);
    }

    #[test]
    fn ground_fills_under_canopy_from_its_neighbours() {
        let (w, h) = (5, 5);
        let mut z = vec![10.0f32; w * h];
        let mut has = vec![true; w * h];
        // A 3x3 hole of canopy in the middle.
        for y in 1..4 {
            for x in 1..4 {
                has[y * w + x] = false;
            }
        }
        assert_eq!(fill_ground(&mut z, &mut has, w, h, 8), 0);
        assert!(has.iter().all(|&h| h) && z.iter().all(|&v| (v - 10.0).abs() < 1e-6));
        // With no ground at all nothing fills.
        let mut z = vec![0.0f32; 4];
        let mut has = vec![false; 4];
        assert_eq!(fill_ground(&mut z, &mut has, 2, 2, 8), 4);
    }

    #[test]
    fn each_class_has_its_colour_and_low_noise_stays_ground() {
        assert_eq!(colour(9, 0.0, 1.0, 0.0), [70, 130, 225]);
        assert_eq!(colour(1, 5.0, 1.0, 0.0), [215, 70, 55]);
        assert_eq!(colour(15, 8.0, 1.0, 0.0), [245, 235, 90]);
        // Vegetation greens darken with height; ground browns rise with it.
        let (low, high) = (colour(4, 1.0, 1.0, 0.0), colour(4, 12.0, 1.0, 0.0));
        assert!(low[1] > high[1] && high[1] > high[0] && high[1] > high[2], "{low:?} {high:?}");
        let (g0, g1) = (colour(2, 0.0, 1.0, 0.0), colour(2, 0.0, 1.0, 1.0));
        assert!(g1[0] > g0[0] && g1[0] > g1[2], "{g0:?} {g1:?}");
        // Shade darkens but never below zero.
        assert_eq!(colour(4, 6.0, 0.0, 0.0)[1], ((190.0f64 + (95.0 - 190.0) * 0.5) * 0.45).round() as u8);
    }

    fn point(e: f64, n: f64, z: f32, class: u8) -> crate::lidar::Point {
        crate::lidar::Point { e, n, z, class, intensity: 100 }
    }

    #[test]
    fn a_tile_pictures_its_points_and_skips_what_it_has_not() {
        let dir = std::env::temp_dir().join(format!("rbr-lidarmap-{}", std::process::id()));
        let cache = dir.join("cache");
        let lidar = dir.join("lidar");
        std::fs::create_dir_all(&lidar).unwrap();
        // One LAZ tile with ground, a tree, a house and water.
        let path = lidar.join("tile.laz");
        let mut builder = las::Builder::from((1, 4));
        builder.point_format = las::point::Format::new(1).unwrap();
        builder.point_format.is_compressed = true;
        let header = builder.into_header().unwrap();
        let mut writer = las::Writer::from_path(&path, header).unwrap();
        let mut k = 0;
        for e in [10, 30, 50, 70, 90] {
            for n in [10, 30, 50, 70, 90] {
                // No ground return where the water is (water absorbs the beam).
                if (e, n) == (70, 70) {
                    continue;
                }
                k += 1;
                for (dz, class) in [(0.0, 2u8)] {
                    writer
                        .write_point(las::Point {
                            x: 750_000.0 + f64::from(e),
                            y: 622_000.0 + f64::from(n),
                            z: 300.0 + dz,
                            classification: las::point::Classification::new(class).unwrap(),
                            return_number: 1,
                            number_of_returns: 1,
                            gps_time: Some(f64::from(k)),
                            ..Default::default()
                        })
                        .unwrap();
                }
            }
        }
        for (e, n, z, class) in [(30.2, 30.2, 312.0, 4u8), (50.2, 50.2, 306.0, 1u8), (70.2, 70.2, 299.5, 9u8)] {
            writer
                .write_point(las::Point {
                    x: 750_000.0 + e,
                    y: 622_000.0 + n,
                    z,
                    classification: las::point::Classification::new(class).unwrap(),
                    return_number: 1,
                    number_of_returns: 1,
                    gps_time: Some(99.0),
                    ..Default::default()
                })
                .unwrap();
        }
        writer.close().unwrap();
        let line: Vec<[f64; 2]> = vec![[750_000.0, 622_000.0], [750_100.0, 622_100.0]];
        let log = |_: &str| {};
        let baked = bake(&line, &lidar, &cache, 1.0, 128.0, 200.0, &log).unwrap();
        assert_eq!(baked.written, 1);
        assert_eq!(baked.tiles, baked.written + baked.kept + baked.empty);
        // The written tile holds the tree's green, the house's red and the water's blue over shaded ground.
        let tile = cache_path(&cache, 1.0, 749_952.0, 621_952.0, 128.0);
        let bytes = std::fs::read(&tile).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut data).unwrap();
        assert_eq!((info.width, info.height), (128, 128));
        let px = |e: f64, n: f64| {
            let (x, y) = pixel_of(e, n, 749_952.0, 622_080.0, 1.0);
            let i = (y as usize * 128 + x as usize) * 3;
            [data[i], data[i + 1], data[i + 2]]
        };
        let (tree, house, water, ground) =
            (px(750_030.5, 622_030.5), px(750_050.5, 622_050.5), px(750_070.5, 622_070.5), px(750_010.5, 622_010.5));
        assert!(tree[1] > tree[0] && tree[1] > tree[2], "{tree:?}");
        assert!(house[0] > house[1] && house[0] > 150, "{house:?}");
        assert_eq!(water, [70, 130, 225]);
        assert!(ground[0] >= ground[2], "{ground:?}");
        // A second run keeps the baked tile.
        let again = bake(&line, &lidar, &cache, 1.0, 128.0, 200.0, &log).unwrap();
        assert_eq!((again.written, again.kept), (0, 1));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = point(0.0, 0.0, 0.0, 0);
    }
}
