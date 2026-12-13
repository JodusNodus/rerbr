//! Ground relief (ours, experimental; `relief_normal` in `terrain_detail.wgsl`, `RERBR_RELIEF`): the road surfaces'
//! material tiles, one per kind of collision surface, which the near road is lit and shifted by. Each is a 2 m tile of
//! a Poly Haven texture set's displacement (CC0, `assets/relief/CREDITS.md`, made by
//! `scripts/gen-relief-materials.py`): red and green its normal across x and z, blue its height.

/// The tiles in the texture array's order (`RELIEF_GRAVEL`, `RELIEF_TARMAC`, `RELIEF_SNOW` in the shader).
const TILES: [&[u8]; 3] = [
    include_bytes!("../assets/relief/gravel.jpg"),
    include_bytes!("../assets/relief/tarmac.jpg"),
    include_bytes!("../assets/relief/snow.jpg"),
];

/// The tiles as one texture array with their mips.
pub(crate) fn texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let tiles = TILES.map(|bytes| rbr_image::decode_image(bytes).expect("a relief tile decodes"));
    let (width, height) = (tiles[0].0, tiles[0].1);
    let levels = width.max(height).ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("relief"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: TILES.len() as u32 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, tile) in tiles.into_iter().enumerate() {
        let mut level = tile;
        for mip_level in 0..levels {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                &level.2,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * level.0),
                    rows_per_image: Some(level.1),
                },
                wgpu::Extent3d { width: level.0, height: level.1, depth_or_array_layers: 1 },
            );
            level = rbr_image::half(level.0, level.1, &level.2);
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
