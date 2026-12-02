//! A stage's picture, as the game's quick-race menus show it: the launcher's stage preview and the viewer's loading
//! screen.
//!
//! The game draws the picture with `CScreenshotUI::Vf0C` (0x53f7d0): sprite 0x520 + n of the menu bank
//! (`rbr_formats::bnk`, `CPC_GraphicsDaemon::LoadMenuBank` 0x4c1100) for the map's base map (`E52ModeHost::Mode`
//! 0x4a1560, the II stages share their base's picture). We read the 1280 bank, the largest pictures, all 384 × 184. A
//! RallySimFans stage shows the picture RSF's menus show, `rsfdata/images/stage_images/<id>.png`, else the first
//! `<id>-*.dds` of its folder (its loading poster) when it is readable, the middle of either in the retail pictures'
//! shape, so both kinds show alike. Its files are never decrypted. A BTB stage ([`btb_picture`]) shows RSF's picture for
//! its id too, else the pictures of its folder.

use std::collections::HashMap;
use std::path::Path;

use rbr_formats::data::Data;
use rbr_formats::dds::{self, Format};
use rbr_formats::{bnk, stage_files};

/// The menu bank read for the stage pictures.
const BANK: &str = "Generic\\PC_Generic_1280.bnk";
/// The largest picture width decoded from an RSF stage's `.dds` (a smaller mip level is taken).
const RSF_PICTURE_WIDTH: u32 = 512;
/// The retail pictures' shape: every menu bank picture is 384 × 184.
const ASPECT: f32 = 384.0 / 184.0;

/// A picture's width, height and RGBA texels.
pub type Pixels = (usize, usize, Vec<u8>);

/// The base map whose picture and 3D map a map shows: `E52ModeHost::Mode` (0x4a1560).
pub fn base_map(map: u32) -> u32 {
    match map {
        0x0e => 10,
        0x0f => 0x0b,
        0x18 => 0x14,
        0x19 => 0x16,
        0x23 => 0x1f,
        0x24 => 0x22,
        0x2d => 0x2a,
        0x2e => 0x29,
        0x37 => 0x33,
        0x38 => 0x36,
        0x41 => 0x3e,
        0x42 => 0x3f,
        _ => map,
    }
}

/// The menu bank sprite of the map's picture (`CScreenshotUI::Vf0C`, 0x53f7d0), or `None` where the game shows its
/// warning sprite (0x4df).
pub fn picture_sprite(map: u32) -> Option<usize> {
    let base = base_map(map);
    let first =
        |rally: u32, sprite: usize| (rally..rally + 4).contains(&base).then(|| sprite + (base - rally) as usize);
    first(10, 0x520)
        .or_else(|| first(20, 0x524))
        .or_else(|| first(31, 0x528))
        .or_else(|| first(41, 0x52c))
        .or_else(|| first(51, 0x530))
        .or_else(|| first(61, 0x534))
        .or((base == 0x47).then_some(0x538))
}

/// The picture of `stage` (a retail stage name or a community stage's path, as the viewer takes it), if it has one.
pub fn of_stage(data: &Data, stage: &str) -> Option<Pixels> {
    let (map, _) = stage_files::parts(stage)?;
    match stage_files::folder(stage) {
        Some(folder) => match rbr_btb::stage::source(folder) {
            Some(track) => btb_picture(&track, None),
            None => rsf_picture(folder, map),
        },
        None => Pictures::new(data.clone()).sprite(picture_sprite(map)?),
    }
}

/// A BTB track folder's picture in the retail pictures' shape: RSF's for its `id` (else the leading digits of a
/// `<id>_*` picture in the folder; `rsfdata/images/stage_images/<id>.png` of the install whose
/// `RX_CONTENT/Tracks/` holds it), else its `track.ini` `splashscreen`, else the folder's first `.jpg` or `.png`.
pub fn btb_picture(folder: &Path, id: Option<u32>) -> Option<Pixels> {
    let names = own_pictures(folder);
    let leading = |n: &String| n.split_once('_').and_then(|(digits, _)| digits.parse().ok());
    let rsf = id.or_else(|| names.iter().find_map(leading)).and_then(|id| rsf_screenshot(folder.parent()?, id));
    let splash = rbr_btb::track::Track::open(folder).ok().and_then(|t| t.info.splashscreen);
    let file = |name: &str| {
        let (width, height, rgba) =
            rbr_btb::scene::decode_image(&std::fs::read(stage_files::in_dir(folder, name)?).ok()?)?;
        Some((width as usize, height as usize, rgba))
    };
    rsf.or_else(|| splash.iter().chain(&names).find_map(|name| file(name))).map(|picture| retail_shape(&picture))
}

/// The `.jpg` and `.png` names of a BTB track folder, sorted.
fn own_pictures(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| [".jpg", ".png"].iter().any(|ext| n.to_ascii_lowercase().ends_with(ext)))
        .collect();
    names.sort();
    names
}

/// The menu bank's stage pictures, the bank and its decoded pages read once.
pub struct Pictures {
    data: Data,
    bank: Option<Result<bnk::Bank, String>>,
    /// The bank's decoded pages.
    pages: HashMap<u32, Option<Pixels>>,
}

impl Pictures {
    pub fn new(data: Data) -> Pictures {
        Pictures { data, bank: None, pages: HashMap::new() }
    }

    /// The menu bank sprite's pixels.
    pub fn sprite(&mut self, sprite: usize) -> Option<Pixels> {
        let data = &self.data;
        let bank = self.bank.get_or_insert_with(|| {
            let bank: Result<bnk::Bank, String> = (|| {
                let path = data.resolve(BANK).ok_or(format!("{BANK}: not found"))?;
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                bnk::parse(&bytes).map_err(|e| e.to_string())
            })();
            if let Err(e) = &bank {
                eprintln!("stage pictures: {e}");
            }
            bank
        });
        let bank = bank.as_ref().ok()?;
        let sprite = *bank.sprites.get(sprite)?;
        let page = self
            .pages
            .entry(sprite.page)
            .or_insert_with(|| {
                let name = bank.pages.get(sprite.page as usize)?;
                let path = data.resolve(&format!("Generic\\{name}"))?;
                let bytes = std::fs::read(&path).ok()?;
                decode(&dds::parse(&bytes).ok()?, u32::MAX)
            })
            .as_ref()?;
        Some(crop(page, sprite.rect()))
    }
}

/// An RSF stage's picture in the retail pictures' shape: RSF's own ([`rsf_screenshot`]), else its loading poster
/// ([`rsf_poster`]).
pub fn rsf_picture(folder: &Path, id: u32) -> Option<Pixels> {
    rsf_screenshot(folder, id).or_else(|| rsf_poster(folder, id)).map(|picture| retail_shape(&picture))
}

/// `rsfdata/images/stage_images/<id>.png` of the install whose `Maps/` (or `RX_CONTENT/Tracks/`) holds the stage
/// `folder`: the picture RSF's menus show.
fn rsf_screenshot(folder: &Path, id: u32) -> Option<Pixels> {
    let root = folder.parent()?.parent()?;
    let (width, height, rgba) =
        crate::upscale::read_png(&root.join(format!("rsfdata/images/stage_images/{id}.png"))).ok()?;
    Some((width as usize, height as usize, rgba))
}

/// The middle of `picture` in the retail pictures' shape ([`ASPECT`]).
fn retail_shape(picture: &Pixels) -> Pixels {
    let aspect = picture.0 as f32 / picture.1 as f32;
    let (width, height) = if aspect > ASPECT { (ASPECT / aspect, 1.0) } else { (1.0, aspect / ASPECT) };
    crop(picture, [(1.0 - width) / 2.0, (1.0 - height) / 2.0, (1.0 + width) / 2.0, (1.0 + height) / 2.0])
}

/// The first `<id>-*.dds` of an RSF stage folder, decoded, unless it is encrypted or does not read.
fn rsf_poster(folder: &Path, id: u32) -> Option<Pixels> {
    let prefix = format!("{id}-");
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with(&prefix) && n.to_ascii_lowercase().ends_with(".dds"))
        .collect();
    names.sort();
    names.iter().find_map(|name| {
        let bytes = std::fs::read(folder.join(name)).ok()?;
        if stage_files::encrypted(&bytes) {
            return None;
        }
        decode(&dds::parse(&bytes).ok()?, RSF_PICTURE_WIDTH)
    })
}

/// The first mip level at most `widest` texels wide, decoded to RGBA.
pub fn decode(dds: &dds::Dds, widest: u32) -> Option<Pixels> {
    let levels = dds.levels();
    let level = levels.iter().find(|l| l.width <= widest).or(levels.last())?;
    let (width, height) = (level.width as usize, level.height as usize);
    let bc = match dds.format {
        Format::Dxt1 => texpresso::Format::Bc1,
        Format::Dxt3 => texpresso::Format::Bc2,
        Format::Dxt5 => texpresso::Format::Bc3,
        Format::Rgba8 => return Some((width, height, level.data.get(..width * height * 4)?.to_vec())),
        Format::Bc7 => return None,
    };
    let mut rgba = vec![0u8; width * height * 4];
    bc.decompress(level.data, width, height, &mut rgba);
    Some((width, height, rgba))
}

/// The part of the page inside `rect` (left, top, right, bottom in 0..1).
fn crop((width, height, rgba): &Pixels, rect: [f32; 4]) -> Pixels {
    let px = |f: f32, size: usize| ((f * size as f32).round() as usize).min(size);
    let (left, top, right, bottom) =
        (px(rect[0], *width), px(rect[1], *height), px(rect[2], *width), px(rect[3], *height));
    let (w, h) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let pixels =
        (top..top + h).flat_map(|y| &rgba[4 * (y * width + left)..4 * (y * width + left + w)]).copied().collect();
    (w, h, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ii_stages_show_their_base_maps_picture() {
        assert_eq!(picture_sprite(10), Some(0x520));
        assert_eq!(picture_sprite(14), Some(0x520));
        assert_eq!(picture_sprite(54), Some(0x533));
        assert_eq!(picture_sprite(56), Some(0x533));
        assert_eq!(picture_sprite(64), Some(0x537));
        assert_eq!(picture_sprite(71), Some(0x538));
        assert_eq!(picture_sprite(5), None);
    }

    #[test]
    fn an_rsf_picture_takes_the_retail_shape() {
        let picture = (1024, 768, vec![0; 1024 * 768 * 4]);
        let (width, height, rgba) = retail_shape(&picture);
        assert_eq!((width, height, rgba.len()), (1024, 490, 1024 * 490 * 4));
        let (width, height, _) = retail_shape(&(1000, 100, vec![0; 1000 * 100 * 4]));
        assert_eq!((width, height), (208, 100));
    }

    /// The BTB folders of `RBR_RSF` under the ids the launcher lists them by: one holding a picture shows a picture
    /// (RSF's, its splash screen or another of its own); one without shows RSF's or none (the launcher draws its
    /// driveline).
    #[test]
    fn btb_stages_show_their_pictures() {
        let Some(root) = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from) else {
            eprintln!("skipping: RBR_RSF not set");
            return;
        };
        let ids: HashMap<_, _> = rbr_btb::ids::match_ids(&root).0.into_iter().map(|(f, id, _)| (f, id)).collect();
        let tracks = rbr_btb::track::scan(&root);
        let (mut shown, mut bare) = (0, 0);
        for track in tracks.iter().flatten() {
            match btb_picture(&track.folder, ids.get(&track.folder).copied()) {
                Some((width, height, rgba)) => {
                    assert!(width > 0 && rgba.len() == width * height * 4, "{}", track.name);
                    assert!((width as f32 / height as f32 - ASPECT).abs() < 0.02, "{}: {width} × {height}", track.name);
                    shown += 1;
                }
                None => {
                    assert!(own_pictures(&track.folder).is_empty(), "{}", track.name);
                    bare += 1;
                }
            }
        }
        eprintln!("{shown} BTB folders show a picture, {bare} have none");
        assert!(shown > 0 || tracks.is_empty());
    }

    /// RSF's stage pictures (`RBR_RSF`): every PNG reads, in the retail shape (a few are JPEGs named `.png`; those
    /// stages show their poster).
    #[test]
    fn rsf_stages_show_rsfs_pictures() {
        let Some(root) = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from) else {
            eprintln!("skipping: RBR_RSF not set");
            return;
        };
        let Ok(names) = std::fs::read_dir(root.join("rsfdata/images/stage_images")) else {
            eprintln!("skipping: RBR_RSF has no stage pictures");
            return;
        };
        let mut read = 0;
        for name in names.filter_map(|e| e.ok()?.file_name().into_string().ok()) {
            let id: u32 = name.strip_suffix(".png").and_then(|n| n.parse().ok()).expect("<id>.png");
            let path = root.join("rsfdata/images/stage_images").join(&name);
            if !std::fs::read(&path).unwrap().starts_with(b"\x89PNG") {
                continue;
            }
            let (width, height, rgba) = rsf_picture(&root.join("Maps/any"), id).unwrap_or_else(|| panic!("{name}"));
            assert!(width > 0 && rgba.len() == width * height * 4, "{name}");
            assert!((width as f32 / height as f32 - ASPECT).abs() < 0.02, "{name}: {width} × {height}");
            read += 1;
        }
        assert!(read > 0);
    }

    /// The retail stages' pictures read from the menu bank (`RBR_DATA`).
    #[test]
    fn a_retail_stage_has_its_picture() {
        let Some(data) = Data::from_env() else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        let (width, height, rgba) = of_stage(&data, "track-54_E").expect("Tanner's picture");
        assert!(width > 0 && height > 0 && rgba.len() == width * height * 4);
        assert!(of_stage(&data, "track-5_O").is_none());
    }
}
