//! SPW's LiDAR point cloud (LAZ, EPSG:3812): the points of a tile inside a box.
//!
//! SPW's classes are not ASPRS's: 0 unclassified (cars and the like), 1 off-ground (buildings, roofs), 2 ground,
//! 4 high vegetation, 9 water, 10 bridge, 15 power line (`notes/track-maker.md`).
use std::path::Path;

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

/// The tile's points inside `area` (`[e0, n0, e1, n1]`) that `keep` accepts.
pub fn read(path: &Path, area: [f64; 4], keep: impl Fn(&Point) -> bool) -> Result<Vec<Point>, String> {
    let mut reader = las::Reader::from_path(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for point in reader.points() {
        let p = point.map_err(|e| format!("{}: {e}", path.display()))?;
        if p.x < area[0] || p.x >= area[2] || p.y < area[1] || p.y >= area[3] {
            continue;
        }
        let p = Point { e: p.x, n: p.y, z: p.z as f32, class: u8::from(p.classification), intensity: p.intensity };
        if keep(&p) {
            out.push(p);
        }
    }
    Ok(out)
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
        std::fs::remove_file(&path).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].e - 250_010.).abs() < 0.01 && (points[0].z - 301.5).abs() < 0.01 && points[0].class == 4);
        assert!((extent[2] - 250_300.).abs() < 0.01);
    }
}
