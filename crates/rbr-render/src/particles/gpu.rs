//! The particle pass: the sprites in one texture array and the billboards as instanced quads, drawn after the stage
//! and the car, depth tested against them without writing depth, in the order given (back to front, sorted by [`super::sim::Simulation::billboards`]). Blending
//! is premultiplied: alpha-blended sprites cover what is behind, additive ones (`BLEND_ADD`) add to it. Lit by the
//! stage's ambient and diffuse light and hazed by its fog (ours).

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use rbr_formats::dds;
use wgpu::util::DeviceExt;

use super::sim::Billboard;
use crate::atmosphere::Atmosphere;
use crate::gpu_util;
use crate::uploads::Uploads;

/// Every sprite is resampled to this square, the size most of them have.
pub const SPRITE_SIZE: u32 = 64;
/// The particles' shader.
pub(crate) fn source() -> String {
    format!("{}\n{}", include_str!("particles.wgsl"), crate::effects::HEADER)
}

const MIPS: u32 = 7;

/// Decoded sprites: RGBA layers of [`SPRITE_SIZE`] and the layer of each sprite id.
#[derive(Default)]
pub struct Sprites {
    layers: Vec<Vec<u8>>,
    of_sprite: HashMap<u32, u32>,
}

impl Sprites {
    /// Adds a layer for sprite `id` of `rgba`, [`SPRITE_SIZE`] square (ours, drawn in code).
    pub fn insert(&mut self, id: u32, rgba: Vec<u8>) {
        self.of_sprite.insert(id, self.layers.len() as u32);
        self.layers.push(rgba);
    }

    /// The texture layer of sprite `id`.
    pub fn layer(&self, id: u32) -> Option<u32> {
        self.of_sprite.get(&id).copied()
    }

    /// Layer `i`'s RGBA texels, [`SPRITE_SIZE`] square.
    pub fn rgba(&self, i: usize) -> Option<&[u8]> {
        self.layers.get(i).map(Vec::as_slice)
    }

    pub fn len(&self) -> usize {
        self.layers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

/// Decodes BC1 or BC2 blocks into RGBA rows (BC3 through `texpresso`; plain RGBA as it is).
pub(crate) fn decode_blocks(width: u32, height: u32, format: dds::Format, data: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if format == dds::Format::Rgba8 {
        return Some(data.to_vec());
    }
    if format == dds::Format::Bc7 {
        return None;
    }
    if format == dds::Format::Dxt5 {
        let mut rgba = vec![0u8; w * h * 4];
        texpresso::Format::Bc3.decompress(data, w, h, &mut rgba);
        return Some(rgba);
    }
    let blocks_x = w.div_ceil(4).max(1);
    let block_len = format.block_len();
    let mut out = vec![0u8; w * h * 4];
    for (b, block) in data.chunks_exact(block_len).enumerate() {
        let (bx, by) = (b % blocks_x, b / blocks_x);
        if by * 4 >= h.max(1) {
            break;
        }
        let (alpha, colour) = match format {
            dds::Format::Dxt3 => (Some(&block[..8]), &block[8..]),
            dds::Format::Dxt1 | dds::Format::Dxt5 | dds::Format::Rgba8 | dds::Format::Bc7 => (None, block),
        };
        let c0 = u16::from_le_bytes([colour[0], colour[1]]);
        let c1 = u16::from_le_bytes([colour[2], colour[3]]);
        let rgb = |c: u16| {
            let r = ((c >> 11) & 31) as f32 * 255.0 / 31.0;
            let g = ((c >> 5) & 63) as f32 * 255.0 / 63.0;
            let b = (c & 31) as f32 * 255.0 / 31.0;
            [r, g, b]
        };
        let (a, z) = (rgb(c0), rgb(c1));
        let mix = |p: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (z[i] - a[i]) * p) };
        let four = c0 > c1 || alpha.is_some();
        let palette: [[f32; 4]; 4] = if four {
            let [m, n] = [mix(1.0 / 3.0), mix(2.0 / 3.0)];
            [[a[0], a[1], a[2], 255.0], [z[0], z[1], z[2], 255.0], [m[0], m[1], m[2], 255.0], [n[0], n[1], n[2], 255.0]]
        } else {
            let m = mix(0.5);
            [[a[0], a[1], a[2], 255.0], [z[0], z[1], z[2], 255.0], [m[0], m[1], m[2], 255.0], [0.0; 4]]
        };
        let bits = u32::from_le_bytes([colour[4], colour[5], colour[6], colour[7]]);
        for py in 0..4 {
            for px in 0..4 {
                let (x, y) = (bx * 4 + px, by * 4 + py);
                if x >= w || y >= h {
                    continue;
                }
                let i = py * 4 + px;
                let mut texel = palette[((bits >> (2 * i)) & 3) as usize];
                if let Some(alpha) = alpha {
                    let nibble = (alpha[i / 2] >> (4 * (i % 2))) & 0xf;
                    texel[3] = f32::from(nibble) * 17.0;
                }
                let at = (y * w + x) * 4;
                for k in 0..4 {
                    out[at + k] = texel[k].round() as u8;
                }
            }
        }
    }
    Some(out)
}

/// The next mip level of a square RGBA layer (2x2 box, alpha-weighted colour).
fn halve(rgba: &[u8], size: usize) -> Vec<u8> {
    let half = (size / 2).max(1);
    let mut out = vec![0u8; half * half * 4];
    for y in 0..half {
        for x in 0..half {
            let mut sum = [0.0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = (((2 * y + dy).min(size - 1)) * size + (2 * x + dx).min(size - 1)) * 4;
                let a = f32::from(rgba[at + 3]);
                for k in 0..3 {
                    sum[k] += f32::from(rgba[at + k]) * a;
                }
                sum[3] += a;
            }
            let at = (y * half + x) * 4;
            for k in 0..3 {
                out[at + k] = if sum[3] > 0.0 { (sum[k] / sum[3]).round() as u8 } else { 0 };
            }
            out[at + 3] = (sum[3] / 4.0).round() as u8;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct FrameUniform {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    fog_color: [f32; 4],
    fog_range: [f32; 4],
    light: [f32; 4],
}

/// The [`Billboard`] fields, by offset.
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 6] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 16, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 3 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 32, shader_location: 4 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 44, shader_location: 5 },
];

/// Ours: a particle takes the stage's ambient light and this much of its diffuse (sprites have no normal).
const DIFFUSE_SHARE: f32 = 0.2;
/// Instances the buffer starts with; it grows to the largest frame.
const FIRST_CAPACITY: usize = 4096;

/// Writes `items` into `buffer`, which is replaced by a larger one (of `capacity` items) when they do not fit.
fn upload<T: bytemuck::Pod>(
    device: &wgpu::Device,
    uploads: &mut Uploads,
    buffer: &mut wgpu::Buffer,
    capacity: &mut usize,
    items: &[T],
) {
    if items.len() > *capacity {
        *capacity = items.len().next_power_of_two();
        let mut all = items.to_vec();
        all.resize(*capacity, T::zeroed());
        *buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle buffer"),
            contents: bytemuck::cast_slice(&all),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
    } else if !items.is_empty() {
        uploads.write(buffer, 0, bytemuck::cast_slice(items));
    }
}

/// The particle pipelines, their sprites and the frame's billboards.
pub struct Pass {
    pipeline: wgpu::RenderPipeline,
    /// Lit and soft (`fs_soft`), with the effects at group 1 (`Enhance::particles`); `None` without them. The first
    /// is without the lamps' code (by day), the second with it.
    soft: Option<[wgpu::RenderPipeline; 2]>,
    /// The same into the particles' reduced target (`crate::particle_target`), whose alpha keeps the frame's
    /// transmittance through them.
    soft_reduced: Option<[wgpu::RenderPipeline; 2]>,
    group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
    count: u32,
    /// The billboards' corners, stage space, for the screen they cover (`crate::particle_target::cover`).
    corners: Vec<Vec3>,
}

impl Pass {
    /// The pass for colour targets of `format` and a `depth` attachment, and with
    /// `effects` (their bind group layout) the lit and soft pipeline too; `volumetrics` when the soft pipelines
    /// sample the froxel volume at the billboards' depth ([`crate::volumetrics`], `VOLUMETRICS` in `particles.wgsl`).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        depth: wgpu::TextureFormat,
        sprites: &Sprites,
        effects: Option<&wgpu::BindGroupLayout>,
        volumetrics: bool,
    ) -> Pass {
        let layers = sprites.layers.len().max(1) as u32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("particle sprites"),
            size: wgpu::Extent3d { width: SPRITE_SIZE, height: SPRITE_SIZE, depth_or_array_layers: layers },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let blank = vec![0u8; (SPRITE_SIZE * SPRITE_SIZE * 4) as usize];
        for layer in 0..layers {
            let mut rgba = sprites.layers.get(layer as usize).unwrap_or(&blank).clone();
            let mut size = SPRITE_SIZE as usize;
            for mip in 0..MIPS {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: mip,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size as u32 * 4),
                        rows_per_image: Some(size as u32),
                    },
                    wgpu::Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
                );
                rgba = halve(&rgba, size);
                size = (size / 2).max(1);
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("particle sprites"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let uniform = gpu_util::uniform_buffer(device, "particle frame", size_of::<FrameUniform>());
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particles"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let resources = [
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(&view),
            wgpu::BindingResource::Sampler(&sampler),
        ];
        let group = gpu_util::bind_group(device, "particles", &layout, &resources);
        let shader = gpu_util::shader(device, "particles", &source());
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let build = |layouts: &[&wgpu::BindGroupLayout],
                     vertex: (&str, wgpu::VertexBufferLayout),
                     fragment: &str,
                     topology: wgpu::PrimitiveTopology,
                     lamps: Option<bool>,
                     alpha: wgpu::BlendComponent| {
            let mut constants = match lamps {
                Some(lamps) => vec![("LAMPS", f64::from(u8::from(lamps)))],
                None => vec![],
            };
            // Only the soft pipelines sample the volume (the flat draws keep the analytic fog).
            if fragment == "fs_soft" {
                constants.push(("VOLUMETRICS", f64::from(u8::from(volumetrics))));
            }
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("particles"),
                layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("particles"),
                    bind_group_layouts: &layouts.iter().copied().map(Some).collect::<Vec<_>>(),
                    immediate_size: 0,
                })),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex.0),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex.1)],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState { color: premultiplied, alpha }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let instance_layout = || wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Billboard>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        };
        // The reduced target's alpha is the transmittance: each particle takes its share away.
        let transmitted = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let soft_with = |alpha| {
            effects.map(|effects| {
                [false, true].map(|lamps| {
                    build(
                        &[&layout, effects],
                        ("vs_main", instance_layout()),
                        "fs_soft",
                        wgpu::PrimitiveTopology::TriangleStrip,
                        Some(lamps),
                        alpha,
                    )
                })
            })
        };
        let (soft, soft_reduced) = (soft_with(premultiplied), soft_with(transmitted));
        let pipeline = build(
            &[&layout],
            ("vs_main", instance_layout()),
            "fs_main",
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            premultiplied,
        );
        let buffer = |label: &str, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let instances = buffer("particle instances", FIRST_CAPACITY * std::mem::size_of::<Billboard>());
        Pass {
            pipeline,
            soft,
            soft_reduced,
            group,
            uniform,
            instances,
            capacity: FIRST_CAPACITY,
            count: 0,
            corners: Vec::new(),
        }
    }

    /// Whether there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The billboards to draw, back to front.
    pub(crate) fn set(&mut self, device: &wgpu::Device, uploads: &mut Uploads, billboards: &[Billboard]) {
        upload(device, uploads, &mut self.instances, &mut self.capacity, billboards);
        self.count = billboards.len() as u32;
        self.corners.clear();
        for b in billboards {
            let (centre, u, v) = (Vec3::from(b.centre), Vec3::from(b.axis_u), Vec3::from(b.axis_v));
            self.corners.extend([centre - u - v, centre + u - v, centre - u + v, centre + u + v]);
        }
    }

    /// The billboards' corners, stage space.
    pub(crate) fn corners(&self) -> &[Vec3] {
        &self.corners
    }

    /// The frame's camera and light.
    pub fn prepare(&self, queue: &wgpu::Queue, view_projection: Mat4, atmosphere: &Atmosphere) {
        let light = (atmosphere.ambient + atmosphere.diffuse * DIFFUSE_SHARE).min(Vec3::splat(1.2));
        let uniform = FrameUniform {
            view_projection: view_projection.to_cols_array_2d(),
            eye: crate::camera::eye(view_projection).extend(1.0).to_array(),
            fog_color: atmosphere.fog_color.extend(atmosphere.haze()).to_array(),
            fog_range: [atmosphere.fog_start, atmosphere.fog_end, 0.0, 0.0],
            light: light.extend(1.0).to_array(),
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    /// Draws the billboards into `pass`, whose targets match the ones [`Pass::new`] was made for.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
    }

    /// Draws the billboards lit and soft with the effects' bind group `effects`, in a pass that reads
    /// the depth (as [`Pass::draw`] without the soft pipeline), with the lamps' light when `lamps` are lit.
    pub fn draw_soft(&self, pass: &mut wgpu::RenderPass<'_>, effects: &wgpu::BindGroup, lamps: bool) {
        let Some(soft) = &self.soft else { return self.draw(pass) };
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&soft[usize::from(lamps)]);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_bind_group(1, effects, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
    }

    /// Whether [`Pass::draw_soft`] draws billboards: the lit soft ones, and any.
    pub(crate) fn soft_billboards(&self) -> bool {
        self.soft.is_some() && self.count > 0
    }

    /// The soft billboards alone into the reduced target's `pass` (`crate::particle_target`), with its effects' bind
    /// group `effects`.
    pub(crate) fn draw_soft_reduced(&self, pass: &mut wgpu::RenderPass<'_>, effects: &wgpu::BindGroup, lamps: bool) {
        let Some(soft) = &self.soft_reduced else { return };
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&soft[usize::from(lamps)]);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_bind_group(1, effects, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxt3_blocks_decode_alpha_and_endpoints() {
        // One 4x4 block: alpha nibbles 0..15, colour 0 white, colour 1 black, every index 0 (white).
        let mut block = Vec::new();
        block.extend((0..8u8).map(|i| (2 * i) | ((2 * i + 1) << 4)));
        block.extend([0xff, 0xff, 0x00, 0x00, 0, 0, 0, 0]);
        let rgba = decode_blocks(4, 4, dds::Format::Dxt3, &block).unwrap();
        assert_eq!(&rgba[..4], &[255, 255, 255, 0]);
        assert_eq!(&rgba[60..], &[255, 255, 255, 255]);
    }

    #[test]
    fn halving_keeps_a_flat_sprite_flat() {
        let out: Vec<u8> = (0..64 * 64).flat_map(|_| [200, 100, 50, 128]).collect();
        let small = halve(&out, 64);
        assert_eq!(small.len(), 32 * 32 * 4);
        assert!(small.chunks_exact(4).all(|p| p == [200, 100, 50, 128]));
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_particles_frame_keeps_the_shaders_layout,
    source(),
    "Frame",
    FrameUniform { view_projection, eye, fog_color, fog_range, light }
);
