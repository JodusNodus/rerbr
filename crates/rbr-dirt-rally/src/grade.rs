//! The area's colour grade: the day's palette (`postprocess/palettes.pssg`, the `Palette` of the day's post effect,
//! `dd_<area>_day`), a 3D look-up table of 32 x 16 x 16 `u8` BGRA texels (x green, y blue * 16 + red) that DiRT Rally
//! applies last, to the tone-mapped, display-coded frame. It is written as a 32 x 256 RGBA PNG of the same layout,
//! which the renderer reads as a 3D texture (`[ReRbrAir]` `grade`, `rbr_btb::track::Air`).
//!
//! That it works on the coded colour is measured on Germany's frames: there it gives the sunlit road the game's hue (red
//! over blue 1.60 against 1.56; ungraded 1.12), on linear light it blackens it (37/27/18 against 139/116/89).
use crate::install::Route;
use crate::pssg::Pssg;

/// The table's axes (green, red, blue) and its texels' bytes.
const AXES: [usize; 3] = [32, 16, 16];
const BYTES: usize = AXES[0] * AXES[1] * AXES[2] * 4;
/// The display grey a sunlit road sits at in the frames (150 to 200 of 255) at which the table's lift is read.
const ROAD: f32 = 0.6;
/// How much light one unit of display grey is (the display's own transfer).
const DISPLAY_GAMMA: f32 = 2.2;

/// One area's grade.
#[derive(Debug, Clone, PartialEq)]
pub struct Grade {
    /// The table as a 32 x 256 RGBA PNG.
    pub png: Vec<u8>,
    /// The linear light the table adds to a sunlit road's grey ([`ROAD`]), over the exposure's trim for the area
    /// ([`trim`]): the exposure is divided by it. Above 1 the table brightens.
    pub lift: f32,
}

/// How much of DiRT Rally 2.0's palette is kept (its effect's `Palette.weight` is 1): the tone curve whole, the
/// colour shifts half. `jhs_usa_2_palette`, which 40 of its 42 areas take, pulls dark tones purple (a brown shadow
/// 51/38/26 to 54/34/55); DiRT Rally 2.0's own ambient is warm and near-neutral, ours is the clear sky's blue with
/// `sky_tint` greyed only in part, so the purple at full weight doubles ours (Spain's road reads mauve) while the
/// palette's contrast curve is what our renderer's photo curve lacks against its frames (measured on Spain 01:
/// the luma range over a road view 169 at half weight, 181 at this, 182 at the palette whole).
const DR2_TONE: f32 = 1.0;
const DR2_CHROMA: f32 = 0.5;

/// The table's RGBA texels (R, G, B, 255; row y = blue * 16 + red) from the palette's bytes (B, G, R, A): each node
/// moved toward the palette's colour by `tone` of its luminance shift and `chroma` of the rest (both 1 the palette
/// as is, both equal a plain weight).
fn rgba(payload: &[u8], tone: f32, chroma: f32) -> Option<Vec<u8>> {
    let texels = payload.get(..BYTES)?;
    let node = |i: usize, n: usize| (i * 255 / (n - 1)) as f32;
    Some(
        texels
            .chunks_exact(4)
            .enumerate()
            .flat_map(|(i, t)| {
                let (g, r, b) = (i % AXES[0], i / AXES[0] % AXES[1], i / AXES[0] / AXES[1]);
                let own = [node(r, AXES[1]), node(g, AXES[0]), node(b, AXES[2])];
                let delta = [f32::from(t[2]) - own[0], f32::from(t[1]) - own[1], f32::from(t[0]) - own[2]];
                let shift = 0.2126 * delta[0] + 0.7152 * delta[1] + 0.0722 * delta[2];
                let mix =
                    |k: usize| (own[k] + shift * tone + (delta[k] - shift) * chroma).round().clamp(0., 255.) as u8;
                [mix(0), mix(1), mix(2), 255]
            })
            .collect(),
    )
}

/// The luminance a grey `value` leaves the table at, over `value`, to the power of the display's transfer: the light it adds.
fn lift(rgba: &[u8], value: f32) -> f32 {
    let at = |x: usize, c: usize| {
        let (r, b) = (value * 15.0, value * 15.0);
        let (r, b) = (r.round() as usize, b.round() as usize);
        f32::from(rgba[((b * AXES[1] + r) * AXES[0] + x) * 4 + c]) / 255.0
    };
    let g = value * 31.0;
    let (g0, f) = (g.floor() as usize, g.fract());
    let luma = |x| 0.2126 * at(x, 0) + 0.7152 * at(x, 1) + 0.0722 * at(x, 2);
    let out = luma(g0) * (1.0 - f) + luma((g0 + 1).min(AXES[0] - 1)) * f;
    (out / value).powf(DISPLAY_GAMMA)
}

fn png(rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, AXES[0] as u32, (AXES[1] * AXES[2]) as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Germany's day road reads 145/130/106 (with the compensation alone: 168/152/128) against the frames' 139/116/89 (sunlit gravel
/// 152/133/105): its exposure goes down a quarter more. The other areas' roads were level with the frames before the table.
fn trim(area: &str) -> f32 {
    if area.starts_with("panzerplatte") {
        0.76
    } else {
        1.0
    }
}

impl Grade {
    /// From a palette's bytes, its tone kept by `weights[0]` and its colour shifts by `weights[1]` (both 1 the
    /// palette as is); `None` when they are short.
    pub fn from_palette(payload: &[u8], area: &str, weights: [f32; 2]) -> Option<Grade> {
        let table = rgba(payload, weights[0], weights[1])?;
        Some(Grade { png: png(&table).ok()?, lift: lift(&table, ROAD) / trim(area) })
    }

    /// The day variant's palette of `route`'s area, named by its post effect; `None` where the files are missing.
    pub fn day(route: &Route) -> Option<Grade> {
        let effects = crate::binxml::parse(&route.read_data("postprocess/effects.xml")?).ok()?;
        // DiRT Rally's `t~greece~ghymno_rally_01~day`; DiRT Rally 2.0's `greece_greece_rally_01_midday_dry_00` (40 of its 42
        // areas take `jhs_usa_2_palette`, Sweden `jhs_sweden_palette`).
        let palette = |effect: String| crate::lighting::effect_param(&effects, &effect, "Palette", "paletteName");
        let (name, weights) = match palette(format!("t~{}~{}~day", route.location, route.area)) {
            Some(name) => (name, [1.0, 1.0]),
            None => (palette(format!("{}_{}_midday_dry_00", route.location, route.area))?, [DR2_TONE, DR2_CHROMA]),
        };
        let name = name.trim().to_owned();
        let palettes = Pssg::parse(route.read_data("postprocess/palettes.pssg")?).ok()?;
        let texture = palettes.find("TEXTURE").find(|t| t.id() == Some(name.as_str()))?;
        let block = texture.child("TEXTUREIMAGEBLOCK")?;
        Grade::from_palette(block.child_payload("TEXTUREIMAGEBLOCKDATA"), &route.area, weights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table that maps every colour to itself, in the palette's byte order.
    fn identity() -> Vec<u8> {
        let mut bytes = Vec::new();
        for b in 0..16 {
            for r in 0..16 {
                for g in 0..32 {
                    let v = |i: usize, n: usize| (i * 255 / (n - 1)) as u8;
                    bytes.extend([v(b, 16), v(g, 32), v(r, 16), 255]);
                }
            }
        }
        bytes
    }

    #[test]
    fn the_palette_is_read_as_rgb_by_green_then_blue_and_red() {
        let table = rgba(&identity(), 1.0, 1.0).unwrap();
        // Texel x = 31 (green full), y = 2 * 16 + 5: blue 2, red 5.
        let i = ((2 * 16 + 5) * 32 + 31) * 4;
        assert_eq!(&table[i..i + 4], &[(5 * 255 / 15) as u8, 255, (2 * 255 / 15) as u8, 255]);
        assert!(rgba(&identity()[..100], 1.0, 1.0).is_none());
        // Half of a black table (tone and chroma alike): every node halfway to black.
        let black: Vec<u8> = identity().chunks_exact(4).flat_map(|t| [0, 0, 0, t[3]]).collect();
        let half = rgba(&black, 0.5, 0.5).unwrap();
        assert_eq!(&half[i..i + 3], &[(5 * 255 / 15) as u8 / 2 + 1, 128, (2 * 255 / 15) as u8 / 2]);
        assert_eq!(rgba(&black, 0.0, 0.0).unwrap(), table);
        // Tone whole, chroma half (DiRT Rally 2.0's weights): the node's luminance shift is the palette's whole,
        // its colour only half-way there (black's luma over the node, computed by hand).
        let split = rgba(&black, 1.0, 0.5).unwrap();
        let own = [85.0f32, 255.0, 34.0];
        let delta: Vec<f32> = own.iter().map(|v| -v).collect();
        let shift = 0.2126 * delta[0] + 0.7152 * delta[1] + 0.0722 * delta[2];
        let want: Vec<u8> = own
            .iter()
            .zip(&delta)
            .map(|(o, d)| (o + shift + (d - shift) * 0.5).round().clamp(0., 255.) as u8)
            .collect();
        assert_eq!(&split[i..i + 3], &want[..]);
    }

    #[test]
    fn an_identity_table_adds_no_light_and_a_brighter_one_does() {
        let table = rgba(&identity(), 1.0, 1.0).unwrap();
        assert!((lift(&table, ROAD) - 1.0).abs() < 0.03);
        let bright: Vec<u8> =
            table.iter().enumerate().map(|(i, &v)| if i % 4 == 3 { v } else { v.saturating_add(20) }).collect();
        assert!(lift(&bright, ROAD) > 1.2);
        assert!(Grade::from_palette(&identity(), "x", [1.0, 1.0]).unwrap().png.starts_with(b"\x89PNG"));
    }

    /// Over the DiRT Rally 2.0 install (`RBR_DIRT_RALLY_2`; skipped when unset): every rally area's first route has a
    /// grade, from its midday effect's palette.
    #[test]
    fn dirt_rally_2_areas_have_a_grade() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let install = crate::install::Install::at(std::path::Path::new(&game)).unwrap();
        for route in install.routes().iter().filter(|r| r.is_rally() && r.index == 0) {
            let grade = Grade::day(route).unwrap_or_else(|| panic!("{}: no grade", route.id()));
            assert!((0.3..3.0).contains(&grade.lift), "{}: lift {}", route.id(), grade.lift);
        }
    }
}
