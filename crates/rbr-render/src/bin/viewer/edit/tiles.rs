//! The map's imagery backdrops: georeferenced PNG tiles stitched under the vector layers. The orthophoto's
//! cache (`<stage>/cache/ortho/<m per px>/<E0>_<N0>_<side>.png`, `rbr_track_maker::ortho`) and the LiDAR backdrop's
//! (`<stage>/cache/lidar-map/...`, `rbr_track_maker::lidar_map`) share the layout: rows run north first, names hold
//! the south-west corner and the side in metres. Tiles the cache lacks stay blank, with a note; nothing is fetched.
//!
//! The resolution follows the zoom: the finest cached one at or past the view's metres per pixel (a coarser one when
//! the finer would need hundreds of tiles).

use super::map::MapView;
use std::path::{Path, PathBuf};

/// The share of a view's pixels past which the blank is called out.
pub const BLANK_SHARE: f64 = 0.02;
/// Past this many intersecting tiles the next coarser resolution is used.
pub const MAX_TILES: usize = 200;

/// The cached resolutions under `root` (`<root>/<m per px>/...`), finest first. Empty when there is no cache.
pub fn resolutions(root: &Path) -> Vec<f64> {
    let mut out: Vec<f64> = std::fs::read_dir(root)
        .map(|d| {
            d.filter_map(|f| f.ok())
                .filter(|f| f.path().is_dir())
                .filter_map(|f| f.file_name().to_str().and_then(|n| n.parse().ok()))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(f64::total_cmp);
    out
}

/// A tile file's rectangle: `(e0, n0, side)` in metres, or `None` for anything else in the folder.
pub fn parse_name(name: &str) -> Option<(f64, f64, f64)> {
    let bare = name.strip_suffix(".png")?;
    let mut parts = bare.split('_');
    let (e0, n0, side) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some((e0, n0, side))
}

/// The tile files at `res` metres per pixel intersecting the view's bounds: `(e0, n0, side, path)` and the count of
/// all files at that resolution (for the coarser fallback).
pub fn intersecting(root: &Path, res: f64, view: &MapView) -> (Vec<(f64, f64, f64, PathBuf)>, usize) {
    let dir = root.join(format!("{res}"));
    let [e0, n0, e1, n1] = view.bounds();
    let mut hit = Vec::new();
    let mut count = 0;
    if let Ok(files) = std::fs::read_dir(&dir) {
        for file in files.filter_map(|f| f.ok()) {
            let name = file.file_name();
            let Some((t0, s0, side)) = name.to_str().and_then(parse_name) else { continue };
            count += 1;
            if t0 < e1 && t0 + side > e0 && s0 < n1 && s0 + side > n0 {
                hit.push((t0, s0, side, file.path()));
            }
        }
    }
    (hit, count)
}

/// The resolution to stitch: the finest cached one at or past the view's metres per pixel, or the finest there is;
/// then coarser while over [`MAX_TILES`] tiles intersect. `None` with no cache at all.
pub fn choose_res(root: &Path, view: &MapView) -> Option<f64> {
    let all = resolutions(root);
    if all.is_empty() {
        return None;
    }
    let mpp = view.metres_per_pixel();
    let mut res = all.iter().copied().find(|&r| r >= mpp * 0.75).unwrap_or(all[0]);
    while all.iter().any(|&r| r > res) && intersecting(root, res, view).0.len() > MAX_TILES {
        res = all.iter().copied().find(|&r| r > res).unwrap_or(res);
    }
    Some(res)
}

/// A decoded tile: RGB rows from the north-west corner.
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

/// PNG bytes (RGB, RGBA or grey, 8 bit) as RGB rows.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().map_err(|e| format!("png: {e}"))?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("png: too large")?];
    let info = reader.next_frame(&mut data).map_err(|e| format!("png: {e}"))?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err("png: not 8 bit".into());
    }
    let bytes = &data[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => bytes.to_vec(),
        png::ColorType::Rgba => bytes.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        png::ColorType::Grayscale => bytes.iter().flat_map(|&v| [v, v, v]).collect(),
        other => return Err(format!("png: unexpected colour type {other:?}")),
    };
    Ok(Image { w: info.width, h: info.height, rgb })
}

/// What stitching painted: the RGB rows (`size` pixels) over the view, how many tiles went in and the share of
/// pixels no tile covered.
pub struct Painted {
    pub rgb: Vec<u8>,
    pub tiles: usize,
    pub blank_share: f64,
}

/// The flat colour of pixels no tile covers (and of the None backdrop).
pub const BLANK: [u8; 3] = [24, 26, 30];

/// Stitches the tiles at the chosen resolution over `view` (nearest neighbour). `Err` when there is no cache.
pub fn paint(view: &MapView, root: &Path) -> Result<Painted, String> {
    let res = choose_res(root, view).ok_or_else(|| format!("no tiles under {}", root.display()))?;
    let (tiles, _) = intersecting(root, res, view);
    let (w, h) = (view.size[0] as usize, view.size[1] as usize);
    let mut rgb = vec![0u8; w * h * 3];
    for px in rgb.chunks_exact_mut(3) {
        px.copy_from_slice(&BLANK);
    }
    let mut decoded = Vec::new();
    for (e0, n0, side, path) in &tiles {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        match decode(&bytes) {
            Ok(image) => decoded.push((*e0, *n0, *side, image)),
            Err(e) => eprintln!("map backdrop: {}: {e}", path.display()),
        }
    }
    // One pass over the view's pixels: the tile holding each, or blank.
    let [ve0, vn0, _, _] = view.bounds();
    let mpp = view.metres_per_pixel();
    let mut blank = 0usize;
    for y in 0..h {
        for x in 0..w {
            let (e, n) = (ve0 + (x as f64 + 0.5) * mpp, vn0 + (h as f64 - y as f64 - 0.5) * mpp);
            let mut done = false;
            for (t0, s0, side, image) in &decoded {
                if e >= *t0 && e < t0 + side && n >= *s0 && n < s0 + side {
                    let tile_mpp = side / f64::from(image.w.max(1));
                    let (sx, sy) = (((e - t0) / tile_mpp) as u32, (((s0 + side) - n) / tile_mpp) as u32);
                    let (sx, sy) = (sx.min(image.w - 1), sy.min(image.h - 1));
                    let i = (sy * image.w + sx) as usize * 3;
                    rgb[(y * w + x) * 3..][..3].copy_from_slice(&image.rgb[i..i + 3]);
                    done = true;
                    break;
                }
            }
            blank += (!done) as usize;
        }
    }
    Ok(Painted { rgb, tiles: decoded.len(), blank_share: blank as f64 / (w * h).max(1) as f64 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> MapView {
        MapView { centre: [1000.0, 2000.0], span_m: 200.0, size: [200, 100] }
    }

    fn write_tile(dir: &Path, res: &str, name: &str, colour: [u8; 3]) {
        let dir = dir.join(res);
        std::fs::create_dir_all(&dir).unwrap();
        let rgb = colour.repeat(4 * 4);
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, 4, 4);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&rgb).unwrap();
    }

    #[test]
    fn tile_names_parse_and_strays_do_not() {
        assert_eq!(parse_name("750200_622100_128.png"), Some((750_200.0, 622_100.0, 128.0)));
        assert_eq!(parse_name("750200.5_622100_128.png"), Some((750_200.5, 622_100.0, 128.0)));
        assert!(parse_name("750200_622100.png").is_none());
        assert!(parse_name("thumb.png").is_none());
    }

    #[test]
    fn the_zoom_picks_the_finest_resolution_at_or_past_the_pixel() {
        let dir = std::env::temp_dir().join(format!("rbr-tiles-{}", std::process::id()));
        for res in ["0.25", "0.5", "2"] {
            write_tile(&dir, res, "900_1900_128.png", [10, 20, 30]);
        }
        // 200 m over 200 px is 1 m/px: 2 is the finest at or past it.
        assert_eq!(choose_res(&dir, &view()), Some(2.0));
        // 40 m over 200 px is 0.2 m/px: 0.25 is past it.
        let close = MapView { span_m: 40.0, ..view() };
        assert_eq!(choose_res(&dir, &close), Some(0.25));
        // A view over no tiles still resolves (blank, with the note).
        let far = MapView { centre: [0.0, 0.0], ..view() };
        assert_eq!(choose_res(&dir, &far), Some(2.0));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(choose_res(&std::path::PathBuf::from("/nothing-there"), &view()), None);
    }

    #[test]
    fn adjacent_tiles_stitch_with_their_colours_and_gaps_stay_blank() {
        let dir = std::env::temp_dir().join(format!("rbr-stitch-{}", std::process::id()));
        // Two 4 px tiles of 8 m at 2 m/px, side by side; row 0 north.
        write_tile(&dir, "2", "992_1992_8.png", [200, 30, 30]);
        write_tile(&dir, "2", "1000_1992_8.png", [30, 200, 30]);
        assert!(paint(&view(), &dir.join("missing")).is_err());
        let painted = paint(&view(), &dir).unwrap();
        assert_eq!(painted.tiles, 2);
        // The view is 200 m wide over [900, 1100]: mostly gap.
        assert!(painted.blank_share > 0.5, "{}", painted.blank_share);
        let at = |e: f64, n: f64| {
            let (w, h) = (view().size[0] as usize, view().size[1] as usize);
            let mpp = view().metres_per_pixel();
            let (x, y) = (((e - 900.0) / mpp) as usize, ((2050.0 - n) / mpp) as usize);
            let i = (y.min(h - 1) * w + x.min(w - 1)) * 3;
            [painted.rgb[i], painted.rgb[i + 1], painted.rgb[i + 2]]
        };
        // Centres of the two tiles (tile m/px is 2, the view's is 1: nearest holds).
        assert_eq!(at(996.0, 1996.0), [200, 30, 30]);
        assert_eq!(at(1004.0, 1996.0), [30, 200, 30]);
        assert_eq!(at(950.0, 1996.0), BLANK);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_png_decodes_rgb_rgba_and_grey() {
        let enc = |ct: png::ColorType, data: &[u8]| {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 2, 1);
            encoder.set_color(ct);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(data).unwrap();
            out
        };
        assert_eq!(decode(&enc(png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6])).unwrap().rgb, [1, 2, 3, 4, 5, 6]);
        assert_eq!(decode(&enc(png::ColorType::Rgba, &[1, 2, 3, 9, 4, 5, 6, 9])).unwrap().rgb, [1, 2, 3, 4, 5, 6]);
        assert_eq!(decode(&enc(png::ColorType::Grayscale, &[7, 8])).unwrap().rgb, [7, 7, 7, 8, 8, 8]);
        assert!(decode(b"nope").is_err());
    }
}
