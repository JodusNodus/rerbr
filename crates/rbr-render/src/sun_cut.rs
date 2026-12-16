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
