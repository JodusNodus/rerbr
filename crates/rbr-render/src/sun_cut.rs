//! The cut-out casters' alpha for the sun's cascades (ours, `fs_sun`): each large cut-out texture's alpha again, one
//! channel, every level holding one texel in [`FINER`] levels' worth of the level that many finer. `fs_sun` reads
//! the alpha that many levels finer than the map texel's footprint, so that the reference cuts the leaves and not
//! their average (the crowns' sun-dapple); read from the texture itself, neighbouring fragments read texels 8 apart
//! and each missed the cache (DiRT Ouninpohja's cascades 8.35 ms at 4096). Here those texels lie side by side.

use crate::parallel::in_parallel;
use crate::stage::{Image, Stage, TextureRef};
use rbr_formats::dds;
use std::collections::BTreeMap;

/// Levels finer than the footprint the alpha is read at (`SUN_ALPHA_FINER` in `sun.wgsl`).
const FINER: usize = 3;
/// A mask's first level is the texture's first no wider than this; nearer casters, whose map texels are finer, read
/// the texture itself (few texels apart there). A texture no wider has no mask.
const WIDEST: u32 = 1024;

/// A texture's alpha by level, from the texture's first level no wider than [`WIDEST`]: `width` by `height`.
pub(crate) struct Mask {
    width: u32,
    height: u32,
    levels: Vec<Vec<u8>>,
}

/// The masks of the cut-out textures of `stage`.
pub(crate) fn masks(stage: &Stage) -> BTreeMap<TextureRef, Mask> {
    let mut wanted: Vec<TextureRef> = stage
        .states()
        .filter(|state| !state.blend && state.alpha_ref.is_some())
        .filter_map(|state| state.textures[0])
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let found = in_parallel(&wanted, |&texture| {
        let Some(Some(Image::Dds(bytes))) = stage.textures.get(&texture).map(|t| &t.image) else { return None };
        Some((texture, of(&dds::parse(bytes).ok()?)?))
    });
    found.into_iter().flatten().collect()
}

fn of(dds: &dds::Dds) -> Option<Mask> {
    let levels = dds.levels();
    let edge = dds.format.block_edge();
    let first = levels.iter().position(|level| level.width.max(level.height) <= WIDEST).filter(|&first| first > 0)?;
    let mut mask = Mask { width: levels[first].width, height: levels[first].height, levels: Vec::new() };
    // The level last decoded: the first levels all read level 0.
    let mut decoded: Option<(usize, Vec<u8>)> = None;
    for (index, level) in levels.iter().enumerate().skip(first) {
        let from = index.saturating_sub(FINER);
        let source = &levels[from];
        if !source.width.is_multiple_of(edge) || !source.height.is_multiple_of(edge) {
            break;
        }
        if decoded.as_ref().is_none_or(|(at, _)| *at != from) {
            decoded = Some((from, rbr_image::dds_level_rgba(dds.format, source.data, source.width, source.height)));
        }
        let rgba = &decoded.as_ref()?.1;
        let (width, height) = (level.width as usize, level.height as usize);
        let (step_x, step_y) = (source.width as usize / width, source.height as usize / height);
        let alpha = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width * step_x + step_x / 2, i / width * step_y + step_y / 2);
                rgba[(y * source.width as usize + x) * 4 + 3]
            })
            .collect();
        mask.levels.push(alpha);
    }
    (!mask.levels.is_empty()).then_some(mask)
}

impl Mask {
    pub(crate) fn texture(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sun cut-out mask"),
            size: wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
            mip_level_count: self.levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, alpha) in self.levels.iter().enumerate() {
            let (width, height) = ((self.width >> level).max(1), (self.height >> level).max(1));
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                alpha,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width), rows_per_image: Some(height) },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
        texture
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shader_check::wgsl_const;

    fn rgba8_dds_bytes(width: u32, height: u32, mip_count: u32, alpha: impl Fn(u32, u32, u32) -> u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[0..4].copy_from_slice(b"DDS ");
        bytes[4..8].copy_from_slice(&124u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&0x0002_1007u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&height.to_le_bytes());
        bytes[16..20].copy_from_slice(&width.to_le_bytes());
        bytes[28..32].copy_from_slice(&mip_count.to_le_bytes());
        bytes[76..80].copy_from_slice(&32u32.to_le_bytes());
        bytes[80..84].copy_from_slice(&0x41u32.to_le_bytes()); // DDPF_RGB | DDPF_ALPHAPIXELS
        bytes[88..92].copy_from_slice(&32u32.to_le_bytes());
        bytes[92..96].copy_from_slice(&0x0000_00ffu32.to_le_bytes());
        bytes[96..100].copy_from_slice(&0x0000_ff00u32.to_le_bytes());
        bytes[100..104].copy_from_slice(&0x00ff_0000u32.to_le_bytes());
        bytes[104..108].copy_from_slice(&0xff00_0000u32.to_le_bytes());
        let (mut w, mut h) = (width, height);
        for level in 0..mip_count {
            for y in 0..h {
                for x in 0..w {
                    bytes.extend_from_slice(&[0, 0, 0, alpha(level, x, y)]);
                }
            }
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        bytes
    }

    #[test]
    fn finer_matches_the_sun_shader() {
        assert_eq!(wgsl_const(crate::sun::SHADER, "SUN_ALPHA_FINER"), FINER as f64);
    }

    #[test]
    fn textures_at_or_below_widest_get_no_mask() {
        let bytes = rgba8_dds_bytes(WIDEST, WIDEST, 3, |_, _, _| 200);
        let small = dds::parse(&bytes).expect("synthetic rgba8 dds");
        assert!(of(&small).is_none());
    }

    #[test]
    fn mask_starts_at_first_level_within_widest_and_samples_finer_level() {
        // 2048x2048 -> level 0 is 2048, level 1 is 1024 (first <= WIDEST), level 2 is 512, level 3 is 256, level 4 is 128.
        // Level 4 reads from index - FINER = 4 - 3 = level 1; levels 1..=3 read from level 0.
        let pattern = |lvl: u32, x: u32, y: u32| ((lvl * 40 + (x & 3) * 7 + (y & 3)) & 0xff) as u8;
        let bytes = rgba8_dds_bytes(2048, 2048, 5, pattern);
        let tex = dds::parse(&bytes).expect("synthetic rgba8 dds");
        let mask = of(&tex).expect("mask for 2048 texture");
        assert_eq!((mask.width, mask.height), (1024, 1024));
        assert_eq!(mask.levels.len(), 4);
        assert_eq!(mask.levels[0].len(), 1024 * 1024);
        assert_eq!(mask.levels[3].len(), 128 * 128);
        // Level 1 of the texture (mask.levels[0]) samples level 0 at step=2, offset +1.
        assert_eq!(mask.levels[0][0], pattern(0, 1, 1));
        // Level 4 of the texture (mask.levels[3], 128x128) samples level 1 (1024x1024) at step=8, offset +4.
        assert_eq!(mask.levels[3][0], pattern(1, 4, 4));
    }
}
