//! Writes a stage's `.fnc` fence lines (the layout `rbr_formats::fnc` reads), which the renderer draws as cloth: tape and
//! nets on posts that a drive tears.

use rbr_formats::fnc::MAGIC;
pub use rbr_formats::fnc::{FncFile, FncGroup, FncPost};

/// The retail texture names' width (NUL padded).
pub const NAME_WIDTH: usize = 32;
/// A post's top over its foot, m (the renderer's post), for the bounds.
pub const POST_HEIGHT: f32 = 1.1;
/// The retail posts' colour word, a light grey.
pub const POST_COLOR: u32 = 0xffd4_d4d4;

/// `file` as the game reads it. The texture names must have one width (retail: [`NAME_WIDTH`], see [`name`]).
pub fn write(file: &FncFile) -> Vec<u8> {
    let mut out = Vec::new();
    let u32s = |out: &mut Vec<u8>, words: &[u32]| words.iter().for_each(|w| out.extend(w.to_le_bytes()));
    let f32s = |out: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|f| out.extend(f.to_le_bytes()));
    u32s(&mut out, &[MAGIC, file.groups.len() as u32]);
    for g in &file.groups {
        u32s(&mut out, &[g.posts.len() as u32, g.fence_type, g.post_type, g.material, g.rail_material]);
        f32s(&mut out, &g.center);
        f32s(&mut out, &g.half_extent);
        for p in &g.posts {
            f32s(&mut out, &p.position);
            f32s(&mut out, &p.center);
            f32s(&mut out, &p.half_extent);
            u32s(&mut out, &[p.color]);
        }
    }
    if !file.groups.is_empty() {
        u32s(&mut out, &[file.textures.len() as u32]);
        if let Some(first) = file.textures.first() {
            assert!(file.textures.iter().all(|t| t.len() == first.len()), "fence texture names of one width");
            u32s(&mut out, &[first.len() as u32]);
            file.textures.iter().for_each(|t| out.extend(t));
        }
    }
    out.extend(&file.ignored_tail);
    out
}

/// `text` as a fixed-width, NUL-padded texture name.
pub fn name(text: &str) -> Vec<u8> {
    assert!(text.len() < NAME_WIDTH, "fence texture name {text} too long");
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(NAME_WIDTH, 0);
    bytes
}

/// A fence line on posts standing at `feet` (stage axes, y up), `[fence_type, post_type, material, rail_material]` as
/// the group words: each post's box reaches to the next post's top, the group's holds them all.
pub fn line(words: [u32; 4], feet: &[[f32; 3]]) -> FncGroup {
    let bounds = |pts: &[[f32; 3]]| {
        let lo: [f32; 3] = std::array::from_fn(|k| pts.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
        let hi: [f32; 3] = std::array::from_fn(|k| {
            pts.iter().map(|p| p[k] + if k == 1 { POST_HEIGHT } else { 0. }).fold(f32::MIN, f32::max)
        });
        (std::array::from_fn(|k| (lo[k] + hi[k]) / 2.), std::array::from_fn(|k| (hi[k] - lo[k]) / 2.))
    };
    let posts = feet
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            let (center, half_extent) = bounds(&feet[i..(i + 2).min(feet.len())]);
            FncPost { position, center, half_extent, color: POST_COLOR }
        })
        .collect();
    let (center, half_extent) = bounds(feet);
    let [fence_type, post_type, material, rail_material] = words;
    FncGroup { fence_type, post_type, material, rail_material, center, half_extent, posts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::fnc::parse;

    #[test]
    fn a_written_line_reads_back() {
        let file = FncFile {
            groups: vec![
                line([0, 4, 1, 0], &[[0., 10., 0.], [5., 10.5, 0.], [10., 10.2, 1.]]),
                line([2, 5, 2, 0], &[[0., 0., 5.], [0., 0., 7.5]]),
            ],
            textures: ["mb_fencestolpe", "fence_tile02", "fence_tile01"].map(name).to_vec(),
            ignored_tail: Vec::new(),
        };
        let read = parse(&write(&file)).unwrap();
        assert_eq!(read, file);
        // The first post's box spans its foot to the next post's top; the last post's is its own.
        let g = &read.groups[0];
        let close =
            |a: [f32; 3], b: [f32; 3]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} {b:?}");
        close(g.posts[0].center, [2.5, 10.8, 0.]);
        close(g.posts[0].half_extent, [2.5, 0.8, 0.]);
        close(g.posts[2].half_extent, [0., POST_HEIGHT / 2., 0.]);
        close(g.center, [5., 10.8, 0.5]);
    }

    #[test]
    fn no_groups_write_no_texture_table() {
        let file = FncFile { groups: Vec::new(), textures: Vec::new(), ignored_tail: Vec::new() };
        assert_eq!(write(&file), [2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(parse(&write(&file)).unwrap(), file);
    }

    /// Every retail `Maps/*.fnc` (`RBR_DATA`) written again is the same bytes.
    #[test]
    fn every_retail_fnc_writes_back_byte_for_byte() {
        let Some(maps) = std::env::var_os("RBR_DATA").map(|d| std::path::Path::new(&d).join("Maps")) else { return };
        let mut files = 0;
        for entry in std::fs::read_dir(&maps).unwrap() {
            let path = entry.unwrap().path();
            if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fnc")) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(write(&parse(&bytes).unwrap()), bytes, "{}", path.display());
            files += 1;
        }
        assert_eq!(files, 86, "retail ships 86 .fnc files");
    }
}
