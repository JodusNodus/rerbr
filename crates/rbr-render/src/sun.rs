//! Real-time sun shadows on the stage (`sun.wgsl`, sampled by `sun_light` in `shader.wgsl`): a renderer addition,
//! not the game's look. The stages' baked light maps (no longer read) held the sun's shadows on
//! the ground chunks only, at one atlas per stage, for the bake's sun; these cascades cover the near [`SPLITS`] metres
//! at full resolution, cast by every opaque and alpha-tested stage draw (so foliage dapples the light) and received by
//! every stage draw. A fourth layer ([`far`]) holds the stage about the eye out to [`FAR_RADIUS`] at about a metre a
//! texel (0.3 ms a frame at 1080p on Semetin's 3.4 million vertices): with it the baked map is not used at all, so the
//! shadows follow any sun.

use crate::gpu_util;
use crate::renderer::{Detail, Enhance};
use crate::stage::{Mesh, Vertex};
use bytemuck::{bytes_of, Pod, Zeroable};
use glam::camera::lh::{proj::directx, view};
use glam::{Mat4, Vec3};

pub(crate) const SHADER: &str = include_str!("sun.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_sun_shader_builds, SHADER);

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Texels across each cascade.
pub(crate) const SIZE: u32 = 2048;
/// The far distance of each cascade from the eye, metres (the first starts at the eye).
pub(crate) const SPLITS: [f32; 3] = [14.0, 45.0, 150.0];
/// How far toward the sun each cascade reaches past its slice, metres, for casters outside the view (trees and
/// banks between the sun and the road).
const BACK: f32 = 250.0;
/// The far layer's half width about the eye, metres (a texel about a metre), and how far toward the sun it reaches
/// for casters (ridges) outside it.
pub(crate) const FAR_RADIUS: f32 = 1000.0;
const FAR_BACK: f32 = 1500.0;
/// How far from the eye the far layer's shadows reach, fading out over the last fifth (`sun_reach`).
pub(crate) const FAR_REACH: f32 = 0.9 * FAR_RADIUS;
/// How far the eye goes, metres, before the far layer is drawn again ([`FarDrawn::kept`]): the sun stands still over a
/// drive, and the layer reaches past the shadows it gives ([`FAR_REACH`]) by twice that.
pub(crate) const FAR_MOVE: f32 = 50.0;
/// The far layer's index in the array, the car's headlights' (`Renderer::lamp_shadow_matrix`) and the world's
/// ([`world`]).
pub(crate) const FAR: usize = 3;
pub(crate) const LAMP: usize = 4;
pub(crate) const WORLD: usize = 5;
const LAYERS: usize = 6;
/// The cascade drawn at [`SIZE`] texels on [`Detail::Ultra`] too ([`Quality::drawn`]), and copied up into its layer:
/// the third, 45 to 150 m out, whose foliage made it the costliest pass at 4096 (10 ms of an AC conversion's frame,
/// 3.4 ms at 2048), and whose shadows are as far.
const COARSE: usize = 2;

/// What the sun's maps are drawn at: the texels across each layer, and the soft shadows' search and filter in texels
/// at most (`sun_mask.wgsl`). [`Detail::Ultra`] doubles the texels (the soft shadows' reach in metres the same), but
/// for [`COARSE`]'s ([`Quality::drawn`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Quality {
    pub(crate) size: u32,
    pub(crate) search_texels: f32,
    pub(crate) soft_texels: f32,
}

impl Quality {
    /// The maps' quality for `enhance`'s detail: [`Detail::Low`] at half the texels (the soft shadows' reach in
    /// metres the same).
    pub(crate) fn of(enhance: &Enhance) -> Quality {
        match enhance.detail {
            Detail::Ultra => Quality { size: 2 * SIZE, search_texels: 32.0, soft_texels: 8.0 },
            Detail::Low => Quality { size: SIZE / 2, search_texels: 8.0, soft_texels: 2.0 },
            Detail::High => Quality { size: SIZE, search_texels: 16.0, soft_texels: 4.0 },
        }
    }

    /// The texels across cascade `index` as drawn: [`SIZE`] at most for [`COARSE`].
    pub(crate) fn drawn(self, index: usize) -> u32 {
        if index == COARSE {
            self.size.min(SIZE)
        } else {
            self.size
        }
    }
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniform {
    matrix: [[f32; 4]; 4],
    drop: [f32; 4],
}

/// How much lower the backdrop's casters sit in the sun's maps and the sky's occlusion for the stage, metres: where
/// the data lays the backdrop over the stage's ground (a sea sheet 120 to 200 m over the stage's tiles at Capo di Feno
/// 369, which it shaded black), it casts nothing on it.
pub(crate) const BACKDROP_DROP: f32 = 200.0;

/// Where the backdrop's casters move in a map of sunlight travelling along `sun`: [`BACKDROP_DROP`] metres lower along
/// the ray, at most [`BACKDROP_DROP`] times 2 along it under a low sun.
pub(crate) fn backdrop_drop(sun: Vec3) -> Vec3 {
    let sun = sun.normalize();
    sun * (BACKDROP_DROP / (-sun.y).max(0.01)).min(2.0 * BACKDROP_DROP)
}

/// The cascades' clip matrices for one view, and the world size of a texel in each; and the far layer's ([`far`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cascades {
    pub(crate) matrices: [Mat4; 3],
    pub(crate) texels: [f32; 3],
    pub(crate) far: Mat4,
    pub(crate) far_texel: f32,
}

pub(crate) struct SunShadow {
    /// The three cascades, the far layer and the headlights' map as an array, for the stage draws to sample.
    pub(crate) view: wgpu::TextureView,
    layers: Vec<wgpu::TextureView>,
    uniforms: Vec<wgpu::Buffer>,
    groups: Vec<wgpu::BindGroup>,
    /// For the draws without a cut-out: no fragment stage. Then for those with one: `fs_sun` drops the cut texels.
    pipelines: [wgpu::RenderPipeline; 2],
    /// The same for the instanced meshes (`vs_sun_placed`).
    placed: [wgpu::RenderPipeline; 2],
    /// Where [`COARSE`] is drawn when it has fewer texels than its layer, and the copy into the layer.
    coarse: Option<Copied>,
    /// Each cascade's still casters alone, once something moved in one ([`SunShadow::keep_still`]): laid back where the
    /// moving ones were drawn, so that a person or a tape that moves costs its own draws and not the wood's behind it.
    still: Option<[Copied; 3]>,
}

/// What a cascade is drawn into ([`SunShadow::draw_cascade`]).
#[derive(Clone, Copy)]
pub(crate) enum Onto<'a> {
    /// Its map, cleared.
    Map,
    /// Its still casters' own map, cleared ([`SunShadow::keep_still`]).
    Still,
    /// Its map as it is, but for these rectangles, which get the still casters' back first.
    Over(&'a [Texels]),
}

/// A rectangle of a map: x, y, width, height.
pub(crate) type Texels = [u32; 4];

/// The rectangle of a map `size` texels across, seen through `matrix`, that holds the box `centre`, `half` and a texel
/// or two about it; `None` for one beside the map.
pub(crate) fn texels(matrix: Mat4, centre: Vec3, half: Vec3, size: u32) -> Option<Texels> {
    let at = matrix.transform_point3(centre);
    let reach = |row: glam::Vec4| row.truncate().abs().dot(half);
    let (x, y) = (reach(matrix.row(0)), reach(matrix.row(1)));
    let texel = |clip: f32| (clip * 0.5 + 0.5) * size as f32;
    let span = |low: f32, high: f32| {
        let (low, high) = ((low - 2.0).max(0.0) as u32, (high + 3.0).clamp(0.0, size as f32) as u32);
        (low < high).then(|| (low, high - low))
    };
    let (left, width) = span(texel(at.x - x), texel(at.x + x))?;
    let (top, height) = span(texel(-at.y - y), texel(-at.y + y))?;
    Some([left, top, width, height])
}

/// A map drawn apart and copied into another (`fs_coarse`, `fs_still`).
struct Copied {
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl Copied {
    /// `size` texels across, copied by the fragment stage `entry`.
    fn new(device: &wgpu::Device, size: u32, entry: &str) -> Copied {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let view = gpu_util::target(device, "sun shadow (coarse)", (size, size), DEPTH_FORMAT, usage);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun shadow (coarse)"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun shadow (coarse)"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        let shader = gpu_util::shader(device, "sun shadow (coarse)", SHADER);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun shadow (coarse)"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sun shadow (coarse)"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_coarse"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        Copied { view, group, pipeline }
    }
}

impl SunShadow {
    /// The cascades and the pipeline that draws stage draws (bound with `texture_layout`, the stage's) into them.
    pub(crate) fn new(device: &wgpu::Device, texture_layout: &wgpu::BindGroupLayout, quality: Quality) -> SunShadow {
        let coarse =
            (quality.drawn(COARSE) < quality.size).then(|| Copied::new(device, quality.drawn(COARSE), "fs_coarse"));
        SunShadow { coarse, ..SunShadow::with_layers(device, texture_layout, quality.size, LAYERS) }
    }

    /// `layers` depth layers of `size` texels across, drawn as the cascades are (the sky's occlusion,
    /// [`crate::sky_occlusion`]).
    pub(crate) fn with_layers(
        device: &wgpu::Device,
        texture_layout: &wgpu::BindGroupLayout,
        size: u32,
        layers: usize,
    ) -> SunShadow {
        let count = layers;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sun shadow"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: count as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layers = (0..count as u32)
            .map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun cascade"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniforms: Vec<wgpu::Buffer> =
            (0..count).map(|_| gpu_util::uniform_buffer(device, "sun cascade", size_of::<Uniform>())).collect();
        let groups = uniforms
            .iter()
            .map(|uniform| gpu_util::bind_group(device, "sun cascade", &layout, &[uniform.as_entire_binding()]))
            .collect();
        let shader = gpu_util::shader(device, "sun shadow", SHADER);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun shadow"),
            bind_group_layouts: &[Some(&layout), Some(texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |fragment: Option<&str>, placed: bool| {
            let buffers = [Some(crate::renderer::vertex_layout()), Some(crate::renderer::placed_layout())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sun shadow"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if placed { "vs_sun_placed" } else { "vs_sun" }),
                    compilation_options: Default::default(),
                    buffers: &buffers[..if placed { 2 } else { 1 }],
                },
                // Foliage cards and terrain seen from below both cast.
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.5, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = [pipeline(None, false), pipeline(Some("fs_sun"), false)];
        let placed = [pipeline(None, true), pipeline(Some("fs_sun"), true)];
        SunShadow { view, layers, uniforms, groups, pipelines, placed, coarse: None, still: None }
    }

    /// Makes the maps of the cascades' still casters ([`Onto::Still`]) if there are none yet: as much memory again as the
    /// cascades have, so only for a stage where something moves.
    pub(crate) fn keep_still(&mut self, device: &wgpu::Device, quality: Quality) {
        self.still.get_or_insert_with(|| std::array::from_fn(|i| Copied::new(device, quality.drawn(i), "fs_still")));
    }

    /// Draws into cascade `index`, `onto` what, through `matrix`, the backdrop's draws (instance 1) moved by `drop`:
    /// `draw` gets the pass with the cascade bound and the pipelines (without and with the cut-out, then the same for the
    /// instanced meshes), and sets the
    /// pipeline, the vertex buffers and the stage bind group.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_cascade(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        index: usize,
        matrix: Mat4,
        drop: Vec3,
        onto: Onto,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>, [&wgpu::RenderPipeline; 4]),
    ) {
        let uniform = Uniform { matrix: matrix.to_cols_array_2d(), drop: drop.extend(0.0).to_array() };
        queue.write_buffer(&self.uniforms[index], 0, bytes_of(&uniform));
        let coarse = self.coarse.as_ref().filter(|_| index == COARSE);
        fn begin<'a>(
            encoder: &'a mut wgpu::CommandEncoder,
            view: &wgpu::TextureView,
            load: wgpu::LoadOp<f32>,
        ) -> wgpu::RenderPass<'a> {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sun shadow"),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations { load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            })
        }
        {
            let still = || &self.still.as_ref().expect("the still casters' maps are made (`keep_still`)")[index];
            let map = coarse.map_or(&self.layers[index], |coarse| &coarse.view);
            let mut pass = match onto {
                Onto::Map => begin(encoder, map, wgpu::LoadOp::Clear(1.0)),
                Onto::Still => begin(encoder, &still().view, wgpu::LoadOp::Clear(1.0)),
                Onto::Over(rectangles) => {
                    let mut pass = begin(encoder, map, wgpu::LoadOp::Load);
                    pass.set_pipeline(&still().pipeline);
                    pass.set_bind_group(0, &still().group, &[]);
                    for &[x, y, width, height] in rectangles {
                        pass.set_scissor_rect(x, y, width, height);
                        pass.draw(0..3, 0..1);
                    }
                    let size = still().view.texture().width();
                    pass.set_scissor_rect(0, 0, size, size);
                    pass
                }
            };
            pass.set_bind_group(0, &self.groups[index], &[]);
            let [uncut, cut] = self.pipelines.each_ref();
            let [uncut_placed, cut_placed] = self.placed.each_ref();
            draw(&mut pass, [uncut, cut, uncut_placed, cut_placed]);
        }
        if let Some(coarse) = coarse.filter(|_| !matches!(onto, Onto::Still)) {
            let mut pass = begin(encoder, &self.layers[index], wgpu::LoadOp::Clear(1.0));
            pass.set_pipeline(&coarse.pipeline);
            pass.set_bind_group(0, &coarse.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// The points that bound what each cascade holds for the views ([`cascades`]): each view's slice's corners, the near
/// ones both at the slice's depth and at its distance (`sun_point` picks the cascade by the distance).
pub(crate) type Slices = [Vec<Vec3>; 3];

/// The cascades for the views `views` (one eye: a single view, or a triple screen's three, `crate::triple`) and
/// The cascades for the views `views` (one eye: a single view, or a triple screen's three, `crate::triple`) and
/// sunlight travelling along `sun`, and the points their slices of the views span. Each covers the bounding sphere of
/// its slices of the views, so its size does not change as the view turns, and its centre moves in whole texels, so
/// shadow edges do not crawl as the eye moves. `eye` overrides the views' perspective camera (an orthographic
/// shot's); `None` reads it from the first view.
pub(crate) fn cascades(views: &[Mat4], sun: Vec3, quality: Quality, eye: Option<Vec3>) -> (Cascades, Slices) {
    let eye = eye.unwrap_or_else(|| crate::camera::eye(views[0]));
    // Each view's four corner rays and its forward axis.
    let axes: Vec<([Vec3; 4], Vec3)> = views
        .iter()
        .map(|view_projection| {
            let inverse = view_projection.inverse();
            let corner = |x: f32, y: f32| crate::camera::ray(inverse, x, y);
            let rays = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)];
            (rays, (rays[0] + rays[1] + rays[2] + rays[3]).normalize())
        })
        .collect();
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let light = view::look_to_mat4(Vec3::ZERO, sun, up);
    let mut near = 0.0;
    let mut matrices = [Mat4::IDENTITY; 3];
    let mut texels = [0.0; 3];
    let mut slices: Slices = Default::default();
    for (i, &far) in SPLITS.iter().enumerate() {
        let mut points = Vec::with_capacity(8 * axes.len());
        for (rays, forward) in &axes {
            let corners = rays.iter().flat_map(|&ray| [near, far].map(|d| eye + ray * (d / ray.dot(*forward))));
            points.extend(corners);
            slices[i].extend(points[points.len() - 8..].iter().copied().chain(rays.map(|ray| eye + ray * near)));
        }
        let centre = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let radius = points.iter().map(|p| p.distance(centre)).fold(0.0, f32::max).ceil();
        let texel = 2.0 * radius / quality.drawn(i) as f32;
        let snapped = light.transform_point3(centre);
        let snapped = Vec3::new((snapped.x / texel).floor() * texel, (snapped.y / texel).floor() * texel, snapped.z);
        let centre = light.inverse().transform_point3(snapped);
        matrices[i] = directx::orthographic(-radius, radius, -radius, radius, 0.0, 2.0 * radius + BACK)
            * view::look_to_mat4(centre - sun * (radius + BACK), sun, up);
        texels[i] = texel;
        near = far;
    }
    let (far, far_texel) = self::far(eye, sun, quality.size);
    (Cascades { matrices, texels, far, far_texel }, slices)
}

/// Texels each side of a held cascade's edge that a slice must keep clear of ([`CascadesDrawn::due`]): the filter's
/// reach (`texel_filter`, 2.5) and the lookup's offset along the normal (1.5).
const HELD_MARGIN: f32 = 4.0;

/// A cascade a moving caster touched is drawn again on the frames whose number is the second modulo the first
/// ([`CascadesDrawn`]): the first (the car's surroundings, the characters near it) every frame, the second every other
/// frame, the third every fourth between the second's.
const TURNS: [(u64, u64); 3] = [(1, 0), (2, 0), (4, 1)];

/// How a cascade is drawn in a frame ([`CascadesDrawn::due`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Due {
    /// Not at all: it serves as last drawn.
    Held,
    /// Every caster, anew.
    Whole,
    /// The moving casters, over the still ones' own map, which is drawn first where `still` says so.
    Moving { still: bool },
}

/// What the cascades were last drawn with (ours): the frame reads each through the matrix it was drawn with while that
/// still holds the view's slice, under the same light and size; then it is drawn again. A moving caster that touched it
/// has the moving ones alone drawn again, on its turn ([`TURNS`]). Only the stage casts into them (the car has its own map), so a held cascade is the one
/// drawn now. A cascade's sphere (`cascades`) holds its slice with metres to spare: at 0.3 m a frame the near one is
/// drawn every 20 to 50 frames, straight or through a bend (2026-12-17, 1.4 to 1.9 ms of 9 at 1440p before).
#[derive(Debug, Default)]
pub(crate) struct CascadesDrawn {
    held: [Option<HeldCascade>; 3],
    /// Where each has its moving casters drawn.
    painted: [Vec<Texels>; 3],
    frame: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldCascade {
    matrix: Mat4,
    texel: f32,
    light: Vec3,
    size: u32,
    /// Whether the still casters' own map holds them through this matrix.
    still: bool,
}

impl CascadesDrawn {
    /// How each of `cascades` (made with [`cascades`] for the slices `slices`, light travelling along `light` and
    /// `quality`) is drawn this frame; those kept take the matrix and texel they were drawn with. `touched` tells
    /// whether a caster that moved since the last frame was or is in the map of a matrix; `began`, whether one that had
    /// stood still did for the first time, which the still casters' maps hold where it was.
    pub(crate) fn due(
        &mut self,
        cascades: &mut Cascades,
        slices: &Slices,
        light: Vec3,
        quality: Quality,
        touched: impl Fn(Mat4) -> bool,
        began: bool,
    ) -> [Due; 3] {
        let frame = self.frame;
        self.frame = frame.wrapping_add(1);
        std::array::from_fn(|i| {
            let inside = 1.0 - 2.0 * HELD_MARGIN / quality.drawn(i) as f32;
            let (every, phase) = TURNS[i];
            let turn = frame % every == phase;
            let kept = self.held[i].filter(|held| {
                held.light == light
                    && held.size == quality.size
                    && slices[i].iter().all(|&point| {
                        let p = held.matrix.project_point3(point);
                        p.x.abs() <= inside && p.y.abs() <= inside && (0.0..=1.0).contains(&p.z)
                    })
            });
            let (matrix, texel) = (cascades.matrices[i], cascades.texels[i]);
            let mut now = kept.unwrap_or(HeldCascade { matrix, texel, light, size: quality.size, still: false });
            now.still &= !began;
            let due = match (kept, touched(now.matrix)) {
                (Some(_), moved) if !(turn && moved) => Due::Held,
                (None, false) => Due::Whole,
                _ => Due::Moving { still: !std::mem::replace(&mut now.still, true) },
            };
            (cascades.matrices[i], cascades.texels[i]) = (now.matrix, now.texel);
            self.held[i] = Some(now);
            due
        })
    }

    /// The rectangles of cascade `index`, `size` texels across, that get the still casters' map back before its moving
    /// casters, with the boxes `moving`, are drawn into it: all of it where the still ones were drawn again (`still`),
    /// else where the moving ones were drawn last.
    pub(crate) fn repaint(
        &mut self,
        index: usize,
        still: bool,
        size: u32,
        moving: impl Iterator<Item = (Vec3, Vec3)>,
    ) -> Vec<Texels> {
        let Some(held) = self.held[index] else {
            return Vec::new();
        };
        let now = moving.filter_map(|(centre, half)| texels(held.matrix, centre, half, size)).collect();
        let last = std::mem::replace(&mut self.painted[index], now);
        match still {
            true => vec![[0, 0, size, size]],
            false => last,
        }
    }
}

/// What the far layer was last drawn with: its clip matrix and texel, the eye, the light's direction and the maps' size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FarDrawn {
    pub(crate) matrix: Mat4,
    pub(crate) texel: f32,
    eye: Vec3,
    light: Vec3,
    size: u32,
}

impl FarDrawn {
    /// The far layer of `cascades`, made for the eye at `eye`, light travelling along `sun` and `quality`.
    pub(crate) fn new(cascades: &Cascades, eye: Vec3, sun: Vec3, quality: Quality) -> FarDrawn {
        FarDrawn { matrix: cascades.far, texel: cascades.far_texel, eye, light: sun, size: quality.size }
    }

    /// Whether the layer drawn so still serves the eye at `eye` under the same light and `quality`: within
    /// [`FAR_MOVE`] of where it was drawn.
    pub(crate) fn kept(&self, eye: Vec3, sun: Vec3, quality: Quality) -> bool {
        self.light == sun && self.size == quality.size && self.eye.distance(eye) <= FAR_MOVE
    }
}

/// The far layer's clip matrix and texel (metres) for the eye at `eye` and light travelling along `sun`: a square
/// [`FAR_RADIUS`] about the eye, its centre in whole texels.
fn far(eye: Vec3, sun: Vec3, size: u32) -> (Mat4, f32) {
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let light = view::look_to_mat4(Vec3::ZERO, sun, up);
    let texel = 2.0 * FAR_RADIUS / size as f32;
    let snapped = light.transform_point3(eye);
    let snapped = Vec3::new((snapped.x / texel).floor() * texel, (snapped.y / texel).floor() * texel, snapped.z);
    let centre = light.inverse().transform_point3(snapped);
    let matrix =
        directx::orthographic(-FAR_RADIUS, FAR_RADIUS, -FAR_RADIUS, FAR_RADIUS, 0.0, 2.0 * FAR_RADIUS + FAR_BACK)
            * view::look_to_mat4(centre - sun * (FAR_RADIUS + FAR_BACK), sun, up);
    (matrix, texel)
}

/// The world layer's clip matrix and texel (metres, the wider side's) for light travelling along `sun` over the box
/// `low` to `high`, the stage and its backdrop: the box's outline seen from the sun. It holds the shade of what is far
/// off (ridges, the backdrop's mountains), drawn once for each light (`world_lit` in `shader.wgsl`).
pub(crate) fn world((low, high): (Vec3, Vec3), sun: Vec3, size: u32) -> (Mat4, f32) {
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let light = view::look_to_mat4(Vec3::ZERO, sun, up);
    let (mut near, mut far) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for corner in 0..8 {
        let pick = |bit: u32, low: f32, high: f32| if corner & bit == 0 { low } else { high };
        let point =
            light.transform_point3(Vec3::new(pick(1, low.x, high.x), pick(2, low.y, high.y), pick(4, low.z, high.z)));
        (near, far) = (near.min(point), far.max(point));
    }
    let matrix = directx::orthographic(near.x, far.x, near.y, far.y, 0.0, far.z - near.z)
        * Mat4::from_translation(Vec3::Z * -near.z)
        * light;
    (matrix, (far.x - near.x).max(far.y - near.y) / size as f32)
}

/// `mesh`'s vertices with smooth normals (area-weighted over the triangles that share each vertex) wherever the
/// stored normal is zero (the stage draws whose light is baked), for the sun's light and shadow offsets.
pub(crate) fn with_normals(mesh: &Mesh) -> Vec<Vertex> {
    let mut vertices = mesh.vertices.clone();
    let missing: Vec<bool> = vertices.iter().map(|v| v.normal == [0.0; 3]).collect();
    if !missing.contains(&true) {
        return vertices;
    }
    // The opaque draws' vertices at one position share a normal (the meshes split them at texture seams), so the
    // light does not break along the seams. Not the alpha-tested ones: a two-sided card's normals would cancel.
    let mut solid = vec![false; vertices.len()];
    for draw in mesh.draws.iter().filter(|d| d.state.alpha_ref.is_none()) {
        for &i in &mesh.indices[draw.indices.clone()] {
            solid[i as usize] = true;
        }
    }
    let mut welded = std::collections::HashMap::new();
    let slot: Vec<usize> = vertices
        .iter()
        .zip(&solid)
        .enumerate()
        .map(|(i, (v, &solid))| {
            let key = if solid { (v.position.map(|c| (c * 100.0).round() as i32), 0) } else { ([0; 3], i + 1) };
            let next = welded.len();
            *welded.entry(key).or_insert(next)
        })
        .collect();
    let mut sums = vec![Vec3::ZERO; welded.len()];
    for triangle in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| triangle[k] as usize);
        let (Some(pa), Some(pb), Some(pc)) = (vertices.get(a), vertices.get(b), vertices.get(c)) else {
            continue;
        };
        let [pa, pb, pc] = [pa, pb, pc].map(|v| Vec3::from(v.position));
        // Twice the area along the face normal.
        let normal = (pb - pa).cross(pc - pa);
        for k in [a, b, c] {
            sums[slot[k]] += normal;
        }
    }
    for ((vertex, slot), missing) in vertices.iter_mut().zip(slot).zip(missing) {
        let sum = sums[slot];
        if missing {
            // Left-handed with clockwise front faces (`coords::FRONT_FACE`): the cross product points out of the front.
            vertex.normal = sum.normalize_or_zero().to_array();
        }
    }
    vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backdrop_drops_along_the_ray_to_its_drop_in_height() {
        let drop = backdrop_drop(Vec3::new(0.3, -0.8, 0.2));
        assert!((-drop.y - BACKDROP_DROP).abs() < 1e-3);
        // A low sun's reach stops short of the drop.
        assert!((backdrop_drop(Vec3::new(1.0, -0.05, 0.0)).length() - 2.0 * BACKDROP_DROP).abs() < 1e-3);
    }

    #[test]
    fn the_cascades_of_the_view_are_finite() {
        // The view's projection has no far plane (`coords::reversed`): its corner rays still are.
        let quality = Quality { size: 4096, search_texels: 32.0, soft_texels: 8.0 };
        let view = crate::coords::projection(1.0, 16.0 / 9.0)
            * crate::coords::view_matrix(Vec3::new(4000.0, 300.0, -2500.0), Vec3::new(0.6, -0.1, 0.8));
        let (cascades, _) = cascades(&[view], Vec3::new(0.4, -0.7, 0.3).normalize(), quality, None);
        assert!(cascades.matrices.iter().chain([&cascades.far]).all(|m| m.is_finite()), "{cascades:?}");
    }

    #[test]
    fn a_cascade_is_held_while_it_holds_the_view_and_no_caster_moved_in_it() {
        let quality = Quality { size: 4096, search_texels: 32.0, soft_texels: 8.0 };
        let sun = Vec3::new(0.4, -0.7, 0.3).normalize();
        // The eye going forward.
        let view = |z: f32| {
            let eye = Vec3::new(0.0, 2.0, z);
            directx::perspective(1.0, 16.0 / 9.0, 0.1, 1000.0) * view::look_to_mat4(eye, Vec3::Z, Vec3::Y)
        };
        let mut drawn = CascadesDrawn::default();
        let mut due = |x: f32, moved: bool, began: bool| {
            let (mut made, slices) = cascades(&[view(x)], sun, quality, None);
            drawn.due(&mut made, &slices, sun, quality, |_| moved, began)
        };
        const FIRST: Due = Due::Moving { still: true };
        const AGAIN: Due = Due::Moving { still: false };
        assert_eq!(due(0.0, false, false), [Due::Whole; 3]);
        // Steps of 20 cm with nothing moving: all of them kept.
        assert_eq!(due(0.2, false, false), [Due::Held; 3]);
        assert_eq!(due(0.4, false, false), [Due::Held; 3]);
        // A caster moving in them: each on its turn, the still ones once.
        assert_eq!(due(0.6, true, true), [FIRST, Due::Held, Due::Held]);
        assert_eq!(due(0.8, true, false), [AGAIN, FIRST, Due::Held]);
        assert_eq!(due(1.0, true, false), [AGAIN, Due::Held, FIRST]);
        assert_eq!(due(1.0, true, false), [AGAIN, AGAIN, Due::Held]);
        // Another begins to move: it is among the still ones no longer.
        assert_eq!(due(1.0, true, true), [FIRST, Due::Held, Due::Held]);
        assert_eq!(due(1.0, true, false), [AGAIN, FIRST, Due::Held]);
        // At 30 cm a frame the near one is drawn again now and then, as its slice leaves it.
        let drawn = (1..=200).filter(|&step| due(1.0 + 0.3 * step as f32, false, false)[0] != Due::Held).count();
        assert!((2..=40).contains(&drawn), "{drawn}");
        // A cut to another place: all of them again.
        assert_eq!(due(300.0, false, false), [Due::Whole; 3]);
        assert_eq!(due(600.0, true, false), [FIRST; 3]);
    }

    #[test]
    fn the_still_map_comes_back_where_the_moving_casters_were() {
        let quality = Quality { size: 4096, search_texels: 32.0, soft_texels: 8.0 };
        let sun = Vec3::new(0.4, -0.7, 0.3).normalize();
        let view = directx::perspective(1.0, 16.0 / 9.0, 0.1, 1000.0)
            * view::look_to_mat4(Vec3::new(0.0, 2.0, 0.0), Vec3::Z, Vec3::Y);
        let (mut made, slices) = cascades(&[view], sun, quality, None);
        let mut drawn = CascadesDrawn::default();
        drawn.due(&mut made, &slices, sun, quality, |_| true, true);
        let person = |x: f32| [(Vec3::new(x, 1.0, 8.0), Vec3::new(0.4, 0.9, 0.4))].into_iter();
        assert_eq!(drawn.repaint(0, true, 4096, person(0.0)), [[0, 0, 4096, 4096]]);
        let [last] = drawn.repaint(0, false, 4096, person(0.1))[..] else { panic!("one person, one rectangle") };
        // It holds every corner of the box where it was, and little more.
        for corner in 0..8 {
            let sign = |bit: u32| if corner & bit == 0 { -1.0 } else { 1.0 };
            let at = Vec3::new(0.0, 1.0, 8.0) + Vec3::new(0.4 * sign(1), 0.9 * sign(2), 0.4 * sign(4));
            let clip = made.matrices[0].project_point3(at);
            let texel = [clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5].map(|v| v * 4096.0);
            for (k, texel) in texel.into_iter().enumerate() {
                assert!(
                    texel > last[k] as f32 + 1.0 && texel < (last[k] + last[k + 2]) as f32 - 1.0,
                    "{texel} {last:?}"
                );
            }
        }
        assert!(last[2] < 700 && last[3] < 700, "{last:?}");
        // One that has left the map leaves nothing to lay back.
        drawn.repaint(0, false, 4096, person(500.0));
        assert!(drawn.repaint(0, false, 4096, person(0.0)).is_empty());
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_sun_cascade_keeps_the_shaders_layout,
    SHADER,
    "Cascade",
    Uniform { matrix, drop }
);
