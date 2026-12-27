//! Terrain detail (ours, renderer choice; `terrain_detail.wgsl`): each stage texture's most detailed window, which the
//! near ground tiles as its own fine structure. An RSF stage's ground atlases (Luceram's 4096 `z*`) hold leaf litter
//! and stones next to flat padding and road strips; tiled whole, the flat parts left the detail patchy. A retail
//! stage's atlas also holds signs, houses and crossed-out leftovers, sharper than any ground: only what the near ground
//! shows counts (`ground_use`).

use crate::parallel::in_parallel;
use crate::particles::wheel_spray::ground::smoothstep;
use crate::stage::{Image, Mesh, Stage, TextureRef};
use glam::{Vec2, Vec3};
use rbr_formats::dds::{self, Format};
use std::collections::BTreeMap;
use std::ops::Range;

/// The cells a side a texture's use is counted on (`ground_use`): a window's quarter is at least 4 of them across.
const USE_CELLS: usize = 64;

/// The share of the mean shown cell's area from which a cell counts in full: a painted box or a patch the stage lays
/// down once is no ground to tile over the rest.
const USE_LEAST: f32 = 0.1;

/// The share of a quarter from which it counts as wholly shown.
const WHOLE: f32 = 0.9;

/// The detail window of each texture the near ground shows as its texture 0 (the one `terrain_detail` samples), found
/// over the machine's threads: one after another they took 0.5 s of the load on 580.
pub(crate) fn windows(stage: &Stage) -> BTreeMap<TextureRef, [f32; 4]> {
    let mut ground: BTreeMap<TextureRef, Vec<(&Mesh, Range<usize>)>> = BTreeMap::new();
    for mesh in &stage.meshes {
        for draw in mesh.draws.iter().filter(|d| d.state.ground) {
            if let Some(texture) = draw.state.textures[0] {
                ground.entry(texture).or_default().push((mesh, draw.indices.clone()));
            }
        }
    }
    let ground: Vec<_> = ground.into_iter().collect();
    let windows = in_parallel(&ground, |(key, draws)| match stage.textures.get(key)?.image.as_ref()? {
        Image::Dds(bytes) => Some((*key, window(&dds::parse(bytes).ok()?, &ground_use(draws))?)),
        _ => None,
    });
    windows.into_iter().flatten().collect()
}

/// How far the ground shows each of a texture's `USE_CELLS` x `USE_CELLS` cells (rows of v), 0 to 1: the area of the
/// near ground's faces it lies on in `draws`, against `USE_LEAST` of the mean cell shown. Not on an upright face (within
/// about 12 degrees of vertical), which is a sign's, a wall's or a house's.
fn ground_use(draws: &[(&Mesh, Range<usize>)]) -> Vec<f32> {
    const SIDE: f32 = USE_CELLS as f32;
    // A face long in one direction repeats there: four times round has shown it all.
    const LONGEST: i32 = 4 * USE_CELLS as i32;
    // The first cell whose middle is past `at`.
    let past = |at: f32| (at - 0.5).ceil() as i32;
    let mut areas = vec![0f32; USE_CELLS * USE_CELLS];
    let mut everywhere = 0.0;
    let mut rows: Vec<(i32, Range<i32>)> = Vec::new();
    for (mesh, indices) in draws {
        for t in mesh.indices[indices.clone()].chunks_exact(3) {
            let corners = [t[0], t[1], t[2]].map(|i| &mesh.vertices[i as usize]);
            let [a, b, c] = corners.map(|v| Vec3::from(v.position));
            let face = (b - a).cross(c - a);
            let area = face.length();
            let [a, b, c] = corners.map(|v| Vec2::from(v.uv0) * SIDE);
            let (low, high) = (a.min(b).min(c), a.max(b).max(c));
            if face.y.abs() <= 0.2 * area || !(low.is_finite() && high.is_finite()) {
                continue;
            }
            // Tiled over the face, all of the texture shows.
            if (high - low).min_element() >= SIDE - 1.0 {
                everywhere += area / areas.len() as f32;
                continue;
            }
            // The cells whose middle the face covers, row by row; under a face smaller than a cell the one at its middle.
            rows.clear();
            for y in past(low.y)..past(high.y).min(past(low.y).saturating_add(LONGEST)) {
                let at = y as f32 + 0.5;
                let crossed = [(a, b), (b, c), (c, a)].into_iter().filter(|(s, e)| (s.y <= at) != (e.y <= at));
                let (from, to) = crossed
                    .map(|(s, e)| s.x + (at - s.y) / (e.y - s.y) * (e.x - s.x))
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(from, to), x| (from.min(x), to.max(x)));
                if past(from) < past(to) {
                    rows.push((y, past(from)..past(to).min(past(from).saturating_add(LONGEST))));
                }
            }
            if rows.is_empty() {
                let middle = ((a + b + c) / 3.0).floor();
                rows.push((middle.y as i32, middle.x as i32..(middle.x as i32).saturating_add(1)));
            }
            let each = area / rows.iter().map(|(_, cells)| cells.len()).sum::<usize>() as f32;
            let wrapped = |cell: i32| cell.rem_euclid(USE_CELLS as i32) as usize;
            for (y, cells) in &rows {
                let row = wrapped(*y) * USE_CELLS;
                cells.clone().for_each(|x| areas[row + wrapped(x)] += each);
            }
        }
    }
    areas.iter_mut().for_each(|area| *area += everywhere);
    let cells = areas.iter().filter(|&&area| area > 0.0).count().max(1);
    let least = USE_LEAST * areas.iter().sum::<f32>() / cells as f32;
    areas.iter().map(|area| if *area > 0.0 { (area / least).min(1.0) } else { 0.0 }).collect()
}

/// The window's side in the texture's own texels: an eighth of the texture, at least 256 (or all of it).
fn window_texels(width: u32) -> u32 {
    (width / 8).max(256).min(width)
}

/// The uv rectangle (low u and v, width and height) of `dds`'s window whose least detailed quarter is the most
/// detailed: the fine structure (luma against its 3x3 mean) summed over a quarter, by the share of the quarter the
/// ground shows (`used`, `ground_use`), read at a level no wider than 512. None where the ground shows nothing of it.
fn window(dds: &dds::Dds, used: &[f32]) -> Option<[f32; 4]> {
    let levels = dds.levels();
    let level = levels.iter().find(|l| l.width <= 512 && l.height <= 512)?;
    let (w, h) = (level.width as usize, level.height as usize);
    if w < 16 || h < 16 {
        return None;
    }
    if dds.format == Format::Bc7 {
        return None;
    }
    let rgba = rbr_image::dds_level_rgba(dds.format, level.data, level.width, level.height);
    let luma: Vec<f32> = rgba
        .chunks_exact(4)
        .map(|t| 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]))
        .collect();
    let at = |x: usize, y: usize| luma[y.min(h - 1) * w + x.min(w - 1)];
    // The window and its quarters at this level.
    let side = ((window_texels(dds.width) * level.width / dds.width) as usize).clamp(8, w.min(h));
    let cell = side / 2;
    let (cw, ch) = (w / cell, h / cell);
    // Each cell's fine structure, then the windows of 2x2 cells.
    let mut energy = vec![0f32; cw * ch];
    for y in 0..ch * cell {
        for x in 0..cw * cell {
            let mut mean = 0.0;
            for (dx, dy) in [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1), (0, 2), (1, 2), (2, 2), (1, 1)] {
                mean += at((x + dx).saturating_sub(1), (y + dy).saturating_sub(1));
            }
            energy[(y / cell) * cw + x / cell] += (at(x, y) - mean / 9.0).abs();
        }
    }
    // The share of each quarter the ground shows, and its fine structure by it.
    let span = |i: usize, of: usize| i * cell * USE_CELLS / of..((i + 1) * cell * USE_CELLS).div_ceil(of);
    let shown = |x: usize, y: usize| {
        let (rows, columns) = (span(y, h), span(x, w));
        let cells = rows.len() * columns.len();
        rows.flat_map(|y| columns.clone().map(move |x| used[y * USE_CELLS + x])).sum::<f32>() / cells as f32
    };
    let shares: Vec<f32> = (0..ch).flat_map(|y| (0..cw).map(move |x| (x, y))).map(|(x, y)| shown(x, y)).collect();
    energy.iter_mut().zip(&shares).for_each(|(energy, share)| *energy *= share);
    let (_, _, sum, x, y) = (0..ch.saturating_sub(1))
        .flat_map(|y| (0..cw.saturating_sub(1)).map(move |x| (x, y)))
        .map(|(x, y)| {
            let quarters = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (y + dy) * cw + x + dx);
            let least = |of: &[f32]| quarters.iter().fold(f32::INFINITY, |least, &i| least.min(of[i]));
            (least(&shares) >= WHOLE, least(&energy), quarters.iter().map(|&i| energy[i]).sum::<f32>(), x, y)
        })
        // One wholly on shown ground first (an atlas's bare edge would tile as a line), else the one with the most.
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)))?;
    if sum <= 0.0 {
        return None;
    }
    Some([(x * cell) as f32 / w as f32, (y * cell) as f32 / h as f32, side as f32 / w as f32, side as f32 / h as f32])
}

/// Each texture's bank share, 0 to 1 (`terrain_bank` and `terrain_keep` in `terrain_detail.wgsl` weigh by it): how far its steep faces
/// in the near ground (`DrawState::ground`, as texture 0 or 1; past about 32 degrees) lean back rather than stand. A
/// ground atlas's steep faces are banks, under 1 % of them within about 12 degrees of vertical (135, Luceram, Sturec);
/// a facade's, a wall's or a fence's are all that (Sardian's buildings 99 to 100 %); rock between (Sturec 18 to 92 %).
/// None for a texture on no steep face.
pub(crate) fn bank_shares(meshes: &[Mesh]) -> BTreeMap<TextureRef, f32> {
    let mut areas: BTreeMap<TextureRef, [f32; 2]> = BTreeMap::new();
    for mesh in meshes {
        let at = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
        for draw in mesh.draws.iter().filter(|d| d.state.ground) {
            let (mut steep, mut standing) = (0.0, 0.0);
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let face = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]));
                let (up, area) = (face.y.abs(), face.length());
                if up < 0.85 * area {
                    steep += area;
                }
                if up < 0.2 * area {
                    standing += area;
                }
            }
            for texture in draw.state.textures.into_iter().flatten() {
                let sums = areas.entry(texture).or_default();
                sums[0] += steep;
                sums[1] += standing;
            }
        }
    }
    (areas.into_iter())
        .filter(|(_, [steep, _])| *steep > 0.0)
        .map(|(key, [steep, standing])| (key, 1.0 - smoothstep([0.1, 0.3], standing / steep)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{self, Selection, Vertex};

    /// A face of `area` square metres, lying or `standing`, showing its texture from `low` to `high`.
    fn face(area: f32, standing: bool, low: [f32; 2], high: [f32; 2]) -> Mesh {
        let side = area.sqrt();
        let corner = |u: f32, v: f32| Vertex {
            position: if standing { [u * side, v * side, 0.0] } else { [u * side, 0.0, v * side] },
            uv0: [low[0] + u * (high[0] - low[0]), low[1] + v * (high[1] - low[1])],
            ..bytemuck::Zeroable::zeroed()
        };
        Mesh {
            layer: stage::Layer::Solid,
            bounds: None,
            cell: None,
            vertices: vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)],
            indices: vec![0, 1, 2, 0, 2, 3],
            draws: vec![],
            sun_cascades: false,
        }
    }

    fn use_of(faces: &[Mesh]) -> Vec<f32> {
        ground_use(&faces.iter().map(|mesh| (mesh, 0..mesh.indices.len())).collect::<Vec<_>>())
    }

    /// The cell at `u`, `v`.
    fn at(used: &[f32], u: f32, v: f32) -> f32 {
        used[(v * USE_CELLS as f32) as usize * USE_CELLS + (u * USE_CELLS as f32) as usize]
    }

    #[test]
    fn the_ground_shows_what_lies_on_it() {
        let used = use_of(&[
            face(1000.0, false, [0.0, 0.0], [0.5, 0.5]),
            face(1000.0, true, [0.5, 0.0], [1.0, 0.5]),
            face(1.0, false, [0.0, 0.5], [0.5, 1.0]),
        ]);
        assert_eq!(at(&used, 0.25, 0.25), 1.0, "the road");
        assert_eq!(at(&used, 0.75, 0.25), 0.0, "a sign standing by it");
        assert!((0.001..0.1).contains(&at(&used, 0.25, 0.75)), "a painted box: {}", at(&used, 0.25, 0.75));
        assert_eq!(at(&used, 0.75, 0.75), 0.0, "on nothing");
    }

    #[test]
    fn a_texture_repeated_over_a_face_shows_where_it_wraps() {
        assert!(use_of(&[face(100.0, false, [-3.0, -3.0], [3.0, 3.0])]).iter().all(|&cell| cell == 1.0));
        let strip = use_of(&[face(100.0, false, [1.0, -7.0], [1.25, 5.0])]);
        assert!((0..64).all(|v| at(&strip, 0.1, v as f32 / 64.0) > 0.9));
        assert!((0..64).all(|v| at(&strip, 0.3, v as f32 / 64.0) == 0.0));
        // A face smaller than a cell.
        assert_eq!(at(&use_of(&[face(1.0, false, [0.501, 0.501], [0.503, 0.503])]), 0.502, 0.502), 1.0);
    }

    #[test]
    fn the_window_is_the_sharpest_the_ground_shows() {
        // Four tiles: a sign's hard edges top left, the ground's faint ones bottom right, nothing on the others.
        let texel = |x: usize, y: usize| match (x < 256, y < 256) {
            (true, true) => 255 * ((x / 4 + y / 4) % 2) as u8,
            (false, false) => 100 + 20 * ((x + y) % 2) as u8,
            _ => 100,
        };
        let data: Vec<u8> =
            (0..512 * 512).flat_map(|i| [[texel(i % 512, i / 512); 3].as_slice(), &[255]].concat()).collect();
        let dds = dds::Dds { width: 512, height: 512, format: Format::Rgba8, mip_count: 1, data: &data };
        assert_eq!(window(&dds, &use_of(&[face(1.0, false, [0.0, 0.0], [1.0, 1.0])])), Some([0.0, 0.0, 0.5, 0.5]));
        assert_eq!(window(&dds, &use_of(&[face(1.0, false, [0.5, 0.5], [1.0, 1.0])])), Some([0.5, 0.5, 0.5, 0.5]));
        assert_eq!(window(&dds, &use_of(&[face(1.0, true, [0.0, 0.0], [1.0, 1.0])])), None);
    }

    /// The atlases of retail stages whose sharpest part is no ground (`RBR_DATA`): the start and finish signs (63), crossed-out
    /// leftovers (10, 21), a house (73) and, on the ground but once, a painted box (72).
    #[test]
    fn a_retail_atlas_s_window_lies_on_its_ground() {
        let Some(data) = rbr_formats::data::Data::from_env() else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        let maps = data.install().join("Maps");
        for (name, junk) in [
            ("track-63_N", [0.0, 0.0, 0.5, 0.25]),
            ("track-10_O", [0.0, 0.5, 0.5, 0.25]),
            ("track-21_O", [0.125, 0.3125, 0.125, 0.125]),
            ("track-73_M", [0.0, 0.75, 0.25, 0.25]),
            ("track-72_M", [0.0, 0.5, 0.25, 0.25]),
        ] {
            let mut stage = stage::load(&maps, name, Selection::default()).expect("loads");
            stage.load_textures(&maps).expect("textures");
            let windows = windows(&stage);
            let atlas = |key: &TextureRef| stage.texture_names[key].file_name == "TrackTexturePlateOpaque.dds";
            let window = windows.iter().find(|(key, _)| atlas(key)).expect("the atlas has a window").1;
            let apart = (0..2).any(|i| window[i] >= junk[i] + junk[i + 2] || junk[i] >= window[i] + window[i + 2]);
            assert!(apart, "{name}: {window:?} on {junk:?}");
        }
    }
}
