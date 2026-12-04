//! Terrarium WebP tiles assembled into a sampled elevation mosaic.

use crate::geo::{from_lambert, tile_xy, to_lambert};
use image_webp::WebPDecoder;
use std::fs;
use std::io::Cursor;
use std::path::Path;

const WEB_MERCATOR_MAX_LATITUDE: f64 = 85.051_128_779_806_6;
const WEB_MERCATOR_RADIUS: f64 = 6_378_137.0;

/// Decode Terrarium RGB or RGBA pixels to row-major elevations in metres.
pub fn decode_terrarium(webp: &[u8]) -> Result<(u32, u32, Vec<f32>), String> {
    let mut decoder = WebPDecoder::new(Cursor::new(webp)).map_err(|error| format!("decode Terrarium WebP: {error}"))?;
    let (width, height) = decoder.dimensions();
    let channels = if decoder.has_alpha() { 4 } else { 3 };
    let byte_count = usize::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(height).ok().and_then(|height| width.checked_mul(height)))
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or_else(|| "Terrarium WebP dimensions are too large".to_owned())?;
    let mut pixels = vec![0; byte_count];
    decoder.read_image(&mut pixels).map_err(|error| format!("read Terrarium WebP pixels: {error}"))?;
    let heights = pixels
        .chunks_exact(channels)
        .map(|pixel| f32::from(pixel[0]) * 256.0 + f32::from(pixel[1]) + f32::from(pixel[2]) / 256.0 - 32_768.0)
        .collect();
    Ok((width, height, heights))
}

/// A one-zoom mosaic of Terrarium elevations.
#[derive(Clone, Debug)]
pub struct Dem {
    pub zoom: u8,
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub tile_size: u32,
    pub heights: Vec<f32>,
}

impl Dem {
    /// Assemble all tiles covering a WGS84 bounding box.
    #[allow(clippy::type_complexity)]
    pub fn assemble(
        zoom: u8,
        min_lon: f64,
        min_lat: f64,
        max_lon: f64,
        max_lat: f64,
        cache: &Path,
        fetch: Option<&dyn Fn(u8, u32, u32) -> Result<Option<Vec<u8>>, String>>,
    ) -> Result<Self, String> {
        if ![min_lon, min_lat, max_lon, max_lat].iter().all(|value| value.is_finite()) {
            return Err("DEM bounds must be finite".to_owned());
        }
        if min_lon > max_lon || min_lat > max_lat {
            return Err("DEM bounds are reversed".to_owned());
        }
        if min_lon < -180.0 || max_lon > 180.0 {
            return Err("DEM longitude bounds must be in [-180, 180]".to_owned());
        }
        if zoom > 31 {
            return Err(format!("DEM zoom {zoom} exceeds supported zoom 31"));
        }
        let dimension = 1_u64 << zoom;
        let northwest = tile_xy(min_lon, max_lat, zoom);
        let southeast = tile_xy(max_lon, min_lat, zoom);
        let x0 = tile_index(northwest[0], dimension);
        let x1 = tile_index(southeast[0], dimension);
        let y0 = tile_index(northwest[1], dimension);
        let y1 = tile_index(southeast[1], dimension);
        if x1 < x0 || y1 < y0 {
            return Err("DEM bounds cross the Web Mercator dateline".to_owned());
        }
        let columns = x1 - x0 + 1;
        let rows = y1 - y0 + 1;
        let mut tile_size = None;
        let mut width = 0_u32;
        let mut height = 0_u32;
        let mut heights = Vec::new();

        for tile_y in y0..=y1 {
            for tile_x in x0..=x1 {
                let tile_x_u32 = u32::try_from(tile_x).map_err(|_| "DEM tile x exceeds u32".to_owned())?;
                let tile_y_u32 = u32::try_from(tile_y).map_err(|_| "DEM tile y exceeds u32".to_owned())?;
                let tile_path = cache.join(zoom.to_string()).join(tile_x.to_string()).join(format!("{tile_y}.webp"));
                let bytes = if tile_path.exists() {
                    fs::read(&tile_path)
                        .map_err(|error| format!("read cached DEM tile {zoom}/{tile_x}/{tile_y}: {error}"))?
                } else {
                    let fetch = fetch.ok_or_else(|| format!("missing DEM tile {zoom}/{tile_x}/{tile_y} in cache"))?;
                    let bytes = fetch(zoom, tile_x_u32, tile_y_u32)?
                        .ok_or_else(|| format!("archive has no DEM tile {zoom}/{tile_x}/{tile_y}"))?;
                    let parent = tile_path.parent().ok_or_else(|| "DEM cache path has no parent".to_owned())?;
                    fs::create_dir_all(parent).map_err(|error| format!("create DEM cache directory: {error}"))?;
                    let temporary_path = tile_path.with_file_name(format!("{tile_y}.webp.{}.tmp", std::process::id()));
                    fs::write(&temporary_path, &bytes).map_err(|error| format!("write temporary DEM tile: {error}"))?;
                    fs::rename(&temporary_path, &tile_path)
                        .map_err(|error| format!("cache DEM tile {zoom}/{tile_x}/{tile_y}: {error}"))?;
                    bytes
                };
                let (tile_width, tile_height, tile_heights) = decode_terrarium(&bytes)?;
                if tile_width == 0 || tile_width != tile_height {
                    return Err(format!("DEM tile {zoom}/{tile_x}/{tile_y} is not a non-empty square"));
                }
                match tile_size {
                    None => {
                        tile_size = Some(tile_width);
                        width = u32::try_from(
                            columns
                                .checked_mul(u64::from(tile_width))
                                .ok_or_else(|| "DEM mosaic width overflows".to_owned())?,
                        )
                        .map_err(|_| "DEM mosaic width exceeds u32".to_owned())?;
                        height = u32::try_from(
                            rows.checked_mul(u64::from(tile_height))
                                .ok_or_else(|| "DEM mosaic height overflows".to_owned())?,
                        )
                        .map_err(|_| "DEM mosaic height exceeds u32".to_owned())?;
                        let pixel_count = usize::try_from(width)
                            .ok()
                            .and_then(|width| usize::try_from(height).ok().and_then(|height| width.checked_mul(height)))
                            .ok_or_else(|| "DEM mosaic has too many pixels".to_owned())?;
                        heights.resize(pixel_count, 0.0);
                    }
                    Some(size) if size != tile_width => {
                        return Err("DEM tiles do not share one pixel size".to_owned());
                    }
                    Some(_) => {}
                }
                let size = tile_size.expect("set on first tile");
                let column_offset = usize::try_from(tile_x - x0)
                    .ok()
                    .and_then(|column| column.checked_mul(size as usize))
                    .ok_or_else(|| "DEM tile column offset overflows".to_owned())?;
                let row_offset = usize::try_from(tile_y - y0)
                    .ok()
                    .and_then(|row| row.checked_mul(size as usize))
                    .ok_or_else(|| "DEM tile row offset overflows".to_owned())?;
                let mosaic_width = width as usize;
                for row in 0..size as usize {
                    let source_start = row * size as usize;
                    let destination_start = (row_offset + row) * mosaic_width + column_offset;
                    heights[destination_start..destination_start + size as usize]
                        .copy_from_slice(&tile_heights[source_start..source_start + size as usize]);
                }
            }
        }
        Ok(Self {
            zoom,
            x0: u32::try_from(x0).map_err(|_| "DEM origin x exceeds u32".to_owned())?,
            y0: u32::try_from(y0).map_err(|_| "DEM origin y exceeds u32".to_owned())?,
            width,
            height,
            tile_size: tile_size.expect("the bounding box includes at least one tile"),
            heights,
        })
    }

    /// Sample the mosaic bilinearly at a WGS84 longitude and latitude.
    pub fn height_lonlat(&self, lon: f64, lat: f64) -> Option<f64> {
        if !lon.is_finite()
            || !lat.is_finite()
            || lat.abs() > WEB_MERCATOR_MAX_LATITUDE
            || self.tile_size == 0
            || self.width == 0
            || self.height == 0
        {
            return None;
        }
        let [local_x, local_y] = self.pixel(lon, lat);
        self.sample(local_x, local_y)
    }

    /// The mosaic's pixel coordinates of a WGS84 longitude and latitude.
    fn pixel(&self, lon: f64, lat: f64) -> [f64; 2] {
        let tile = tile_xy(lon, lat, self.zoom);
        let global_x = tile[0] * f64::from(self.tile_size);
        let global_y = tile[1] * f64::from(self.tile_size);
        let origin_x = f64::from(self.x0) * f64::from(self.tile_size);
        let origin_y = f64::from(self.y0) * f64::from(self.tile_size);
        [global_x - origin_x, global_y - origin_y]
    }

    /// Sample the mosaic bilinearly at its pixel coordinates.
    fn sample(&self, local_x: f64, local_y: f64) -> Option<f64> {
        if self.tile_size == 0 || self.width == 0 || self.height == 0 {
            return None;
        }
        if local_x < 0.0 || local_y < 0.0 || local_x >= f64::from(self.width) || local_y >= f64::from(self.height) {
            return None;
        }
        let pixel_x = (local_x - 0.5).clamp(0.0, f64::from(self.width - 1));
        let pixel_y = (local_y - 0.5).clamp(0.0, f64::from(self.height - 1));
        let x0 = pixel_x.floor() as usize;
        let y0 = pixel_y.floor() as usize;
        let x1 = (x0 + 1).min(self.width as usize - 1);
        let y1 = (y0 + 1).min(self.height as usize - 1);
        let x_fraction = pixel_x - x0 as f64;
        let y_fraction = pixel_y - y0 as f64;
        let at = |x: usize, y: usize| f64::from(self.heights[y * self.width as usize + x]);
        let top = at(x0, y0) * (1.0 - x_fraction) + at(x1, y0) * x_fraction;
        let bottom = at(x0, y1) * (1.0 - x_fraction) + at(x1, y1) * x_fraction;
        Some(top * (1.0 - y_fraction) + bottom * y_fraction)
    }

    /// Sample at an EPSG:3812 easting and northing in metres.
    pub fn height(&self, easting: f64, northing: f64) -> Option<f64> {
        let [longitude, latitude] = from_lambert(easting, northing);
        self.height_lonlat(longitude, latitude)
    }

    /// The mosaic's pixel coordinates by Lambert metres, for [`Chart::height`].
    pub fn chart(&self) -> Chart<'_> {
        // The mosaic's box in Lambert metres: its corners and the middles of its sides.
        let scale = 2.0_f64.powi(i32::from(self.zoom)) * f64::from(self.tile_size);
        let lon = |x: f64| (f64::from(self.x0) * f64::from(self.tile_size) + x) / scale * 360.0 - 180.0;
        let lat = |y: f64| {
            let y = (f64::from(self.y0) * f64::from(self.tile_size) + y) / scale;
            (std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees()
        };
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for x in [0.0, 0.5, 1.0] {
            for y in [0.0, 0.5, 1.0] {
                let p = to_lambert(lon(x * f64::from(self.width)), lat(y * f64::from(self.height)));
                (lo, hi) = ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]);
            }
        }
        let origin =
            [(lo[0] / Chart::STEP).floor() - 1.0, (lo[1] / Chart::STEP).floor() - 1.0].map(|v| v * Chart::STEP);
        let count = |k: usize| (((hi[k] - origin[k]) / Chart::STEP).ceil() as usize + 3).min(4096);
        let (columns, rows) = (count(0), count(1));
        let node = |k: usize| {
            let (e, n) =
                (origin[0] + (k % columns) as f64 * Chart::STEP, origin[1] + (k / columns) as f64 * Chart::STEP);
            let [longitude, latitude] = from_lambert(e, n);
            self.pixel(longitude, latitude)
        };
        Chart { dem: self, origin, columns, rows, nodes: (0..columns * rows).map(node).collect() }
    }

    /// Return the approximate ground resolution of one pixel at this latitude.
    pub fn pixel_metres(&self, lat: f64) -> f64 {
        let world_pixels = f64::from(self.tile_size) * 2.0_f64.powi(i32::from(self.zoom));
        (2.0 * std::f64::consts::PI * WEB_MERCATOR_RADIUS / world_pixels) * lat.to_radians().cos()
    }
}

/// A mosaic sampled at Lambert metres many times: a height by [`Dem::height`] is an inverse Lambert (an iteration) and
/// a Mercator, about fifteen `libm` calls, and the build asks hundreds of millions. The pixel coordinates are a smooth
/// function of the metres: kept exact on a lattice of [`Self::STEP`] m and read between its nodes by a cubic through the
/// four either way, they are the exact ones to about 1e-8 of a pixel (the rounding of the exact ones), the heights to
/// about 1e-8 m. Outside the lattice the height is [`Dem::height`]'s.
pub struct Chart<'a> {
    dem: &'a Dem,
    origin: [f64; 2],
    columns: usize,
    rows: usize,
    nodes: Vec<[f64; 2]>,
}

impl Chart<'_> {
    const STEP: f64 = 64.0;

    /// Sample at an EPSG:3812 easting and northing in metres.
    pub fn height(&self, easting: f64, northing: f64) -> Option<f64> {
        let (u, v) = ((easting - self.origin[0]) / Self::STEP, (northing - self.origin[1]) / Self::STEP);
        let (i, j) = (u.floor(), v.floor());
        if !(i >= 1.0 && j >= 1.0 && i + 2.0 < self.columns as f64 && j + 2.0 < self.rows as f64) {
            return self.dem.height(easting, northing);
        }
        // The cubic through the nodes at -1, 0, 1 and 2 of the cell.
        let weights = |t: f64| {
            [
                -t * (t - 1.0) * (t - 2.0) / 6.0,
                (t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0,
                -(t + 1.0) * t * (t - 2.0) / 2.0,
                (t + 1.0) * t * (t - 1.0) / 6.0,
            ]
        };
        let (across, up) = (weights(u - i), weights(v - j));
        let first = (j as usize - 1) * self.columns + i as usize - 1;
        let mut pixel = [0.0; 2];
        for (b, wv) in up.iter().enumerate() {
            let row = &self.nodes[first + b * self.columns..first + b * self.columns + 4];
            for (node, wu) in row.iter().zip(&across) {
                pixel[0] += node[0] * wu * wv;
                pixel[1] += node[1] * wu * wv;
            }
        }
        self.dem.sample(pixel[0], pixel[1])
    }
}

fn tile_index(coordinate: f64, dimension: u64) -> u64 {
    (coordinate.floor() as u64).min(dimension - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_sample_uses_pixel_centres_and_returns_none_outside() {
        let dem =
            Dem { zoom: 1, x0: 0, y0: 0, width: 2, height: 2, tile_size: 2, heights: vec![0.0, 10.0, 20.0, 30.0] };
        let centre_between = lon_lat_at_tile(0.5, 0.5, 1);
        assert!((dem.height_lonlat(centre_between[0], centre_between[1]).unwrap() - 15.0).abs() < 1.0e-12);
        let top_left_centre = lon_lat_at_tile(0.25, 0.25, 1);
        assert!(dem.height_lonlat(top_left_centre[0], top_left_centre[1]).unwrap().abs() < 1.0e-12);
        assert_eq!(dem.height_lonlat(0.0, 0.0), None);
    }

    #[test]
    fn the_chart_reads_the_exact_heights() {
        // A mosaic of 2 x 2 tiles about Chevron at zoom 14, its heights a wave of its pixels.
        let (width, height) = (1024_u32, 1024_u32);
        let heights = (0..width * height)
            .map(|k| 300.0 + 40.0 * ((k % width) as f32 * 0.05).sin() + 25.0 * ((k / width) as f32 * 0.07).cos())
            .collect();
        let dem = Dem { zoom: 14, x0: 8453, y0: 5527, width, height, tile_size: 512, heights };
        let chart = dem.chart();
        let [e0, n0] = to_lambert(5.753, 50.406);
        let (mut inside, mut worst) = (0, 0f64);
        for k in 0..20_000 {
            let (e, n) = (e0 + (f64::from(k) * 0.618).sin() * 380.0, n0 + (f64::from(k) * 0.377).cos() * 380.0);
            match (dem.height(e, n), chart.height(e, n)) {
                (Some(a), Some(b)) => {
                    inside += 1;
                    worst = worst.max((a - b).abs());
                }
                (a, b) => assert_eq!(a, b, "{e} {n}"),
            }
        }
        assert!(inside > 10_000 && worst < 1.0e-6, "{inside} inside, {worst} m");
        // Outside the mosaic and far off the lattice: as the exact one.
        assert_eq!(chart.height(e0 + 50_000.0, n0), None);
        assert_eq!(chart.height(f64::NAN, n0), None);
    }

    #[test]
    fn pixel_resolution_scales_with_latitude() {
        let dem = Dem { zoom: 17, x0: 0, y0: 0, width: 1, height: 1, tile_size: 512, heights: vec![0.0] };
        let equator = dem.pixel_metres(0.0);
        assert!(equator > 0.59 && equator < 0.60);
        assert!((dem.pixel_metres(60.0) / equator - 0.5).abs() < 1.0e-12);
    }

    #[test]
    #[ignore = "requires the remote Mapterhorn PMTiles archive"]
    fn real_mapterhorn_tiles_match_reference_heights() {
        use crate::pmtiles::{Archive, HttpSource};

        let zoom = 17;
        let x0 = 67_628;
        let y0 = 44_218;
        let cache = std::env::temp_dir().join("rbr-track-maker-mapterhorn-test-cache");
        let archive = Archive::open(HttpSource::new("https://download.mapterhorn.com/6-33-21.pmtiles")).unwrap();
        let fetch = |z, x, y| archive.tile(z, x, y);
        let bounds = [
            longitude_for_tile_x(f64::from(x0) + 0.1, zoom),
            latitude_for_tile_y(f64::from(y0) + 1.99, zoom),
            longitude_for_tile_x(f64::from(x0) + 1.99, zoom),
            latitude_for_tile_y(f64::from(y0) + 0.1, zoom),
        ];
        let dem = Dem::assemble(zoom, bounds[0], bounds[1], bounds[2], bounds[3], &cache, Some(&fetch)).unwrap();
        assert_eq!((dem.x0, dem.y0, dem.tile_size), (x0, y0, 512));
        let first_height = f64::from(dem.heights[480 * dem.width as usize + 990]);
        let second_height = f64::from(dem.heights[540 * dem.width as usize + 990]);
        println!("Mapterhorn reference pixels: {first_height:.2} m, {second_height:.2} m");
        assert!((first_height - 264.41).abs() <= 0.01);
        assert!((second_height - 270.94).abs() <= 0.01);

        let cached = Dem::assemble(zoom, bounds[0], bounds[1], bounds[2], bounds[3], &cache, None).unwrap();
        assert_eq!(cached.heights, dem.heights);
    }

    fn lon_lat_at_tile(x: f64, y: f64, zoom: u8) -> [f64; 2] {
        [longitude_for_tile_x(x, zoom), latitude_for_tile_y(y, zoom)]
    }

    fn longitude_for_tile_x(x: f64, zoom: u8) -> f64 {
        x / 2.0_f64.powi(i32::from(zoom)) * 360.0 - 180.0
    }

    fn latitude_for_tile_y(y: f64, zoom: u8) -> f64 {
        let dimension = 2.0_f64.powi(i32::from(zoom));
        ((std::f64::consts::PI * (1.0 - 2.0 * y / dimension)).sinh()).atan().to_degrees()
    }
}
