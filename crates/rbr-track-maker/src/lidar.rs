//! SPW's LiDAR point cloud (LAZ, EPSG:3812): the points of a tile inside a box.
//!
//! SPW's classes are not ASPRS's: 0 unclassified (cars and the like), 1 off-ground (buildings, roofs), 2 ground,
//! 4 high vegetation, 9 water, 10 bridge, 15 power line (`notes/track-maker.md`).
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const UNCLASSIFIED: u8 = 0;
pub const OFF_GROUND: u8 = 1;
pub const GROUND: u8 = 2;
pub const WATER: u8 = 9;
pub const BRIDGE: u8 = 10;
pub const HIGH_VEGETATION: u8 = 4;
pub const POWER_LINE: u8 = 15;

/// One return: Belgian Lambert 2008 easting and northing, height in metres, SPW class, return intensity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub e: f64,
    pub n: f64,
    pub z: f32,
    pub class: u8,
    pub intensity: u16,
}

/// A tile's extent, `[e0, n0, e1, n1]`, from its header.
pub fn bounds(path: &Path) -> Result<[f64; 4], String> {
    let reader = las::Reader::from_path(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let b = reader.header().bounds();
    Ok([b.min.x, b.min.y, b.max.x, b.max.y])
}

/// Decoded tiles kept for the process (a build reads the same few tiles for the road, the verge, the bridges and the buildings):
/// each is decoded once. Oldest first, at most [`KEPT`] (about 120 MB each), so a build over a whole stage keeps only the last few.
type Slot = Arc<OnceLock<Result<Arc<Vec<Point>>, String>>>;
static KEPT_TILES: Mutex<Vec<(PathBuf, Slot)>> = Mutex::new(Vec::new());
const KEPT: usize = 10;

/// Points read at a time: the chunked read decompresses its LAZ chunks (50 000 points each) on every thread
/// (`laz-parallel`), where the point iterator decompresses one point at a time on one.
const AT_A_TIME: u64 = 500_000;

/// The threads the tiles are decompressed on. Not the global pool's: a tile is decoded inside its slot's lock, and a
/// global thread waiting there on its own parallel work would take up another task, one that may want the same tile
/// (the prefetch and a step, two steps) and so wait on itself. The caller only waits.
static DECODERS: OnceLock<rayon::ThreadPool> = OnceLock::new();

fn decode(path: &Path) -> Result<Vec<Point>, String> {
    let pool = DECODERS.get_or_init(|| rayon::ThreadPoolBuilder::new().build().expect("decoder threads"));
    let (send, receive) = std::sync::mpsc::channel();
    let tile = path.to_path_buf();
    pool.spawn(move || {
        let _ = send.send(decompress(&tile));
    });
    receive.recv().map_err(|_| format!("{}: its decoding stopped", path.display()))?
}

fn decompress(path: &Path) -> Result<Vec<Point>, String> {
    let fail = |e: las::Error| format!("{}: {e}", path.display());
    let mut reader = las::Reader::from_path(path).map_err(fail)?;
    let mut out = Vec::with_capacity(usize::try_from(reader.header().number_of_points()).unwrap_or(0));
    let mut read = Vec::new();
    while reader.read_points_into(AT_A_TIME, &mut read).map_err(fail)? > 0 {
        out.extend(read.drain(..).map(|p| Point {
            e: p.x,
            n: p.y,
            z: p.z as f32,
            class: u8::from(p.classification),
            intensity: p.intensity,
        }));
    }
    Ok(out)
}

/// All of the tile's points, in file order, decoded once per process.
fn tile(path: &Path) -> Result<Arc<Vec<Point>>, String> {
    let slot = {
        let mut kept = KEPT_TILES.lock().unwrap_or_else(|e| e.into_inner());
        match kept.iter().find(|(p, _)| p == path) {
            Some((_, slot)) => slot.clone(),
            None => {
                if kept.len() >= KEPT {
                    kept.remove(0);
                }
                let slot = Slot::default();
                kept.push((path.to_path_buf(), slot.clone()));
                slot
            }
        }
    };
    slot.get_or_init(|| decode(path).map(Arc::new)).clone()
}

/// Decodes the tile now (a build starts this for the tiles it will need, in the background), for [`read`] to find it.
pub fn preload(path: &Path) {
    let _ = tile(path);
}

/// The tile's points inside `area` (`[e0, n0, e1, n1]`) that `keep` accepts.
pub fn read(path: &Path, area: [f64; 4], keep: impl Fn(&Point) -> bool) -> Result<Vec<Point>, String> {
    let points = tile(path)?;
    Ok(points
        .iter()
        .filter(|p| !(p.e < area[0] || p.e >= area[2] || p.n < area[1] || p.n >= area[3]) && keep(p))
        .copied()
        .collect())
}

/// The ground within a reach of some lines, in [`NEAR_CELL`] squares. A stage's tiles hold some thirty times the returns
/// its road's steps look at: the rest is not kept, and a tile outside is not decoded.
pub struct Near(HashSet<(i64, i64)>);
const NEAR_CELL: f64 = 8.;

impl Near {
    /// Within `reach` of the `lines` (plan polylines), at least.
    pub fn new(lines: &[Vec<[f64; 2]>], reach: f64) -> Near {
        let cell = |v: f64| (v / NEAR_CELL).floor() as i64;
        // Samples stand at most a quarter cell from any point of a line.
        let reach = reach + NEAR_CELL / 4.;
        let mut cells = HashSet::new();
        for pair in lines.iter().flat_map(|line| line.windows(2)) {
            let (a, b) = (pair[0], pair[1]);
            let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / (NEAR_CELL / 2.)).ceil().max(1.) as usize;
            for k in 0..=steps {
                let f = k as f64 / steps as f64;
                let p = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                for i in cell(p[0] - reach)..=cell(p[0] + reach) {
                    for j in cell(p[1] - reach)..=cell(p[1] + reach) {
                        cells.insert((i, j));
                    }
                }
            }
        }
        Near(cells)
    }

    fn has(&self, e: f64, n: f64) -> bool {
        self.0.contains(&((e / NEAR_CELL).floor() as i64, (n / NEAR_CELL).floor() as i64))
    }

    /// Whether any of it lies in the box `[e0, n0, e1, n1]`.
    fn touches(&self, t: [f64; 4]) -> bool {
        let cell = |v: f64| (v / NEAR_CELL).floor() as i64;
        self.0.iter().any(|c| c.0 >= cell(t[0]) && c.0 <= cell(t[2]) && c.1 >= cell(t[1]) && c.1 <= cell(t[3]))
    }
}

/// The points of `tiles` inside `area` and `near` that `keep` accepts, by tile in the tiles' order (each tile's in
/// file order). The tiles are read in parallel.
pub fn read_near(
    tiles: &[PathBuf],
    area: [f64; 4],
    near: &Near,
    keep: impl Fn(&Point) -> bool + Sync,
) -> Result<Vec<Vec<Point>>, String> {
    use rayon::prelude::*;
    tiles
        .par_iter()
        .map(|tile| {
            let t = bounds(tile)?;
            if t[0] < area[2] && t[2] > area[0] && t[1] < area[3] && t[3] > area[1] && near.touches(t) {
                read(tile, area, |p| keep(p) && near.has(p.e, p.n))
            } else {
                Ok(Vec::new())
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_laz_file_reads_back_filtered_to_a_box() {
        let path = std::env::temp_dir().join(format!("tm-lidar-test-{}.laz", std::process::id()));
        let mut builder = las::Builder::from((1, 4));
        builder.point_format = las::point::Format::new(1).unwrap();
        builder.point_format.is_compressed = true;
        let header = builder.into_header().unwrap();
        let mut writer = las::Writer::from_path(&path, header).unwrap();
        for (x, class) in [(250_010., 4u8), (250_020., 2), (250_300., 2)] {
            let point = las::Point {
                x,
                y: 120_005.,
                z: 301.5,
                classification: las::point::Classification::new(class).unwrap(),
                return_number: 1,
                number_of_returns: 1,
                gps_time: Some(0.),
                ..Default::default()
            };
            writer.write_point(point).unwrap();
        }
        writer.close().unwrap();
        let points = read(&path, [250_000., 120_000., 250_100., 120_100.], |p| p.class != GROUND).unwrap();
        let extent = bounds(&path).unwrap();
        // Along a line past the first two points: the third, 280 m on, is outside its reach; a line far off reads no tile.
        let everywhere = [249_000., 119_000., 251_000., 121_000.];
        let line = |n: f64| Near::new(&[vec![[250_000., n], [250_030., n]]], 12.);
        let tiles = [path.clone()];
        let near = read_near(&tiles, everywhere, &line(120_000.), |_| true).unwrap();
        let far = read_near(&tiles, everywhere, &line(125_000.), |_| true).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(near[0].iter().map(|p| p.e.round()).collect::<Vec<_>>(), [250_010., 250_020.]);
        assert!(far[0].is_empty());
        assert_eq!(points.len(), 1);
        assert!((points[0].e - 250_010.).abs() < 0.01 && (points[0].z - 301.5).abs() < 0.01 && points[0].class == 4);
        assert!((extent[2] - 250_300.).abs() < 0.01);
    }
}
