// The props library's models drawn in the 3D view: placed `model` props and the Place prop tool's ghost, as
// their glTF files have them (the bake's frame and seating, so the preview is what the build draws).
// The overlay's wire boxes stay for missing ids and while a file fails to load.
//
// The GPU side is one small forward pass after the scene: one pipeline, per-primitive textures, per-draw uniforms,
// the renderer's depth for occlusion. Lighting is a fixed sun over sRGB albedo (a preview, not the stage pipeline).

use super::geo;
use super::{Editor, Item, Tool};
use glam::{Mat4, Vec3};
use rbr_stage_edits::Kind;
use std::collections::HashMap;
use std::path::Path;
use wgpu::util::DeviceExt;

/// A glTF file's frame in the prop frame (right, front, up): the bake's `frame` (`propmodel::frame`).
fn gltf_to_prop(v: [f32; 3]) -> [f32; 3] {
    [-v[0], v[2], v[1]]
}

/// The model matrix of a prop at `base` (viewer world) facing `yaw` at `scale`: the seating's `axes` (the front
/// clockwise from north) over [`gltf_to_prop`].
pub fn model_matrix(base: Vec3, yaw: f64, scale: f64) -> Mat4 {
    let a = yaw.to_radians();
    let (r, f) = ([a.cos(), -a.sin()], [a.sin(), a.cos()]);
    let rotation = Mat4::from_cols_array(&[
        r[0] as f32,
        0.0,
        r[1] as f32,
        0.0,
        f[0] as f32,
        0.0,
        f[1] as f32,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]);
    Mat4::from_translation(base) * rotation * Mat4::from_scale(Vec3::splat(scale as f32)) * frame_mat()
}

/// The glTF-to-prop frame as a matrix (its own inverse).
fn frame_mat() -> Mat4 {
    Mat4::from_cols_array(&[-1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0])
}

/// [`model_matrix`] with the model's foot centred: the bake draws the bounding box's middle over the position
/// (its minimum under the footing), so the preview recentres the same way (`shift` is that middle and minimum,
/// unit-scaled prop-frame metres, as the bake's `shift`).
pub fn model_matrix_shifted(base: Vec3, yaw: f64, scale: f64, shift: [f32; 3]) -> Mat4 {
    let f = frame_mat();
    model_matrix(base, yaw, scale) * f * Mat4::from_translation(-Vec3::from(shift)) * f
}

/// One instance to draw: the library id, where it stands, and whether it is the tool's ghost (translucent).
/// The matrix is made at draw time (the model's centring shift only loads with its file).
#[derive(Clone, Debug)]
pub struct Instance {
    pub id: String,
    pub base: Vec3,
    pub yaw: f64,
    pub scale: f64,
    pub ghost: bool,
}

/// A primitive ready to upload: interleaved position/normal/uv/colour (12 floats a vertex).
#[derive(Debug)]
pub struct Upload {
    pub verts: Vec<f32>,
    pub indices: Vec<u32>,
    pub albedo: Option<(u32, u32, Vec<u8>)>,
    pub masked: bool,
}

/// Too many vertices for a preview (a corrupt file's counts): the overlay's box draws instead.
const MAX_VERTS: usize = 2_000_000;

/// A texture side stays under this (the bake's cap): halved until it fits.
const TEXTURE_CAP: u32 = 1024;

/// The glTF file at `path` as primitives, `unit`-scaled, the vertex colours holding the material factor
/// (`baseColorFactor`; the colour map's own alpha is the cut-out where the material is masked).
pub fn load(path: &Path, unit: f64) -> Result<(Vec<Upload>, [f32; 3]), String> {
    let gltf = rbr_btb_writer::gltf::Gltf::open(path)?;
    let scene = gltf.scene()?;
    if scene.iter().map(|p| p.positions.len()).sum::<usize>() > MAX_VERTS {
        return Err(format!("{}: too many vertices for a preview", path.display()));
    }
    let unit = unit as f32;
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in &scene {
        for pos in &p.positions {
            let v = gltf_to_prop(pos.map(|c| c * unit));
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    let shift = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
    let uploads = scene
        .iter()
        .filter(|p| !p.indices.is_empty())
        .map(|p| {
            let material = p.material.and_then(|m| gltf.materials.get(m));
            let factor = material.map_or([1.0; 4], |m| m.factor);
            let mut verts = Vec::with_capacity(p.positions.len() * 12);
            for (k, pos) in p.positions.iter().enumerate() {
                verts.extend_from_slice(&gltf_to_prop(pos.map(|c| c * unit)));
                verts.extend_from_slice(&gltf_to_prop(p.normals.get(k).copied().unwrap_or([0.0, 1.0, 0.0])));
                verts.extend_from_slice(&p.uvs.get(k).copied().unwrap_or([0.0, 0.0]));
                let colour = p.colours.get(k).copied().unwrap_or([1.0; 4]);
                verts.extend(colour.iter().zip(&factor).map(|(c, f)| c.clamp(0.0, 1.0) * f));
            }
            let mut albedo = material.and_then(|m| m.albedo.clone());
            if let Some(image) = &mut albedo {
                while image.0.max(image.1) > TEXTURE_CAP {
                    let (w, h, rgba) = rbr_btb_writer::textures::half(image.0, image.1, &image.2);
                    *image = (w, h, rgba);
                }
            }
            Ok(Upload { verts, indices: p.indices.clone(), albedo, masked: material.is_some_and(|m| m.masked) })
        })
        .collect::<Result<Vec<Upload>, String>>()?;
    Ok((uploads, shift))
}

/// One uploaded primitive: its buffers, its bind group (the pass's shared uniforms, its own texture), and
/// whether its alpha cuts out.
#[derive(Clone)]
struct GpuPrim {
    verts: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    bind: wgpu::BindGroup,
    masked: bool,
}

/// The pass's GPU state for one target format (rebuilt when the format changes).
#[derive(Clone)]
struct Pass {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

/// The GPU the preview draws with in one frame.
#[derive(Clone, Copy)]
struct Gpu<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    format: wgpu::TextureFormat,
}

/// One preview draw: the frame's encoder, target and depth, and where the view goes.
#[allow(clippy::too_many_arguments)]
pub struct Draw<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub target: &'a wgpu::TextureView,
    pub depth: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub view_projection: Mat4,
    pub viewport: Option<(u32, u32, u32, u32)>,
}

/// A loaded model: its uploaded primitives and its centring shift (the bake's `shift`).
type Loaded = Result<(Vec<GpuPrim>, [f32; 3]), String>;

/// The loaded models by id (failed loads remember their error: the overlay's box draws instead), and the pass.
#[derive(Default)]
pub struct Preview {
    models: HashMap<String, Loaded>,
    pass: Option<Pass>,
}

/// Too many models in the cache (a stage collects them): cleared, and reloaded as drawn.
const MAX_MODELS: usize = 64;

impl Preview {
    /// The pass for `format`, made on first use.
    fn pass(&mut self, gpu: Gpu<'_>) -> Pass {
        if self.pass.as_ref().is_some_and(|pass| pass.format == gpu.format) {
            return self.pass.clone().expect("preview pass checked");
        }
        let pass = make_pass(gpu.device, gpu.queue, gpu.format);
        self.pass = Some(pass.clone());
        pass
    }

    /// The uploaded primitives of `id`, loading and uploading them first (missing files stay missing).
    /// The uploaded primitives of `id` and its centring shift, loading and uploading them first.
    fn prims(&mut self, gpu: Gpu<'_>, index_dir: &Path, id: &str, unit: f64, file: &str) -> (Vec<GpuPrim>, [f32; 3]) {
        if self.models.len() > MAX_MODELS {
            self.models.clear();
        }
        if !self.models.contains_key(id) {
            let pass = self.pass(gpu);
            let loaded = load(&index_dir.join(file), unit).map(|(uploads, shift)| {
                let prims =
                    uploads.into_iter().map(|upload| upload_prim(gpu.device, gpu.queue, &pass, &upload)).collect();
                (prims, shift)
            });
            if let Err(e) = &loaded {
                eprintln!("viewer: preview {id}: {e}");
            }
            self.models.insert(id.to_owned(), loaded);
        }
        self.models.get(id).and_then(|prims| prims.as_ref().ok()).cloned().unwrap_or_default()
    }
}

/// One RGBA texture on the GPU.
fn texture(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, rgba: &[u8]) -> wgpu::TextureView {
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("preview albedo"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // Raw sRGB bytes: the shader lights and writes them directly (the target holds the
                // tonemapped frame, so no linear round-trip).
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        )
        .create_view(&Default::default())
}

/// The pass's pipeline, uniforms, sampler and white texture for `format`.
fn make_pass(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Pass {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("preview"),
        source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
    });
    let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("preview uniforms"),
        size: 256,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("preview sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let white = texture(device, queue, 1, 1, &[255, 255, 255, 255]);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("preview bind"),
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
                    view_dimension: wgpu::TextureViewDimension::D2,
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
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("preview layout"),
        bind_group_layouts: &[Some(&layout)],
        ..Default::default()
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("preview"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 48,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
                ],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Cut-out cards are double-sided, and mirrored files flip the winding.
            cull_mode: None,
            ..Default::default()
        },
        // The scene's reversed depth (near is 1, far 0): drawn over it, occluded by it.
        depth_stencil: Some(wgpu::DepthStencilState {
            format: rbr_render::renderer::DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    Pass { pipeline, uniforms, sampler, white, layout, format }
}

/// One uploaded primitive (the pass's shared uniforms, its own texture).
fn upload_prim(device: &wgpu::Device, queue: &wgpu::Queue, pass: &Pass, upload: &Upload) -> GpuPrim {
    let verts = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("preview verts"),
        contents: bytemuck::cast_slice(&upload.verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("preview indices"),
        contents: bytemuck::cast_slice(&upload.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let view = upload
        .albedo
        .as_ref()
        .map(|(w, h, rgba)| texture(device, queue, *w, *h, rgba))
        .unwrap_or_else(|| pass.white.clone());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("preview prim"),
        layout: &pass.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: pass.uniforms.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&pass.sampler) },
        ],
    });
    GpuPrim { verts, indices, count: upload.indices.len() as u32, bind, masked: upload.masked }
}

impl Editor {
    /// The instances to preview: every placed library model (a missing id or a failed load keeps its overlay
    /// box), and the Place prop tool's ghost at the pointer.
    fn preview_instances(&mut self) -> Vec<Instance> {
        let mut instances = Vec::new();
        let eye = self.view.map(|v| v.eye);
        for index in 0..self.doc.edits.props.len() {
            let (id, yaw, scale) = match &self.doc.edits.props[index].kind {
                Kind::Model { id, scale } => (id.clone(), self.doc.edits.props[index].yaw, *scale),
                _ => continue,
            };
            if self.hidden.contains(&Item::Prop(index)) {
                continue;
            }
            let Some(base) = self.anchor(Item::Prop(index)) else { continue };
            if eye.is_some_and(|eye| base.distance(eye) > super::ui::FAR) {
                continue;
            }
            instances.push(Instance { id, base, yaw, scale, ghost: false });
        }
        if self.tool == Tool::Prop && self.pointer.is_some() {
            if let Kind::Model { .. } = &self.kind {
                if let (Some(id), Some(hit), Some(view)) = (self.library.chosen.clone(), self.hover, self.view) {
                    let yaw = (geo::heading(hit, view.eye) + self.yaw_offset).rem_euclid(360.0);
                    instances.push(Instance { id, base: hit, yaw, scale: self.library.scale, ghost: true });
                }
            }
        }
        instances
    }

    /// Draws the preview instances into `target` over the scene (`depth` occludes them): the models' files
    /// load on first sight. Nothing draws without the props index, in map mode, or past the overlay's reach.
    pub fn draw_preview(&mut self, draw: Draw<'_>) {
        if self.map.is_some() {
            return;
        }
        let Some(dir) = self.library.path.clone().and_then(|p| p.parent().map(Path::to_path_buf)) else {
            return;
        };
        let instances = self.preview_instances();
        if instances.is_empty() {
            return;
        }
        // The files each drawn id names (an id missing from the index keeps its overlay box).
        let mut files: HashMap<String, (String, f64)> = HashMap::new();
        for instance in &instances {
            if let Some(model) = self.library.index.get(&instance.id) {
                files.entry(instance.id.clone()).or_insert((model.path.clone(), model.unit));
            }
        }
        let gpu = Gpu { device: draw.device, queue: draw.queue, format: draw.format };
        let mut pass = draw.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("preview"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: draw.target,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: draw.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        if let Some((x, y, w, h)) = draw.viewport {
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
        }
        for instance in &instances {
            let Some((file, unit)) = files.get(&instance.id) else { continue };
            let (prims, shift) = self.preview.prims(gpu, &dir, &instance.id, *unit, file);
            let pass_state = self.preview.pass.clone().expect("preview pass made while uploading");
            pass.set_pipeline(&pass_state.pipeline);
            // The view-projection and the ghost's alpha hold for the instance; the cut-out flag per primitive.
            let matrix = model_matrix_shifted(instance.base, instance.yaw, instance.scale, shift);
            let mut words = [0.0f32; 36];
            words[0..16].copy_from_slice(&draw.view_projection.to_cols_array());
            words[16..32].copy_from_slice(&matrix.to_cols_array());
            words[32] = if instance.ghost { 0.55 } else { 1.0 };
            for prim in &prims {
                words[33] = if prim.masked { 1.0 } else { 0.0 };
                draw.queue.write_buffer(&pass_state.uniforms, 0, bytemuck::cast_slice(&words));
                pass.set_bind_group(0, &prim.bind, &[]);
                pass.set_vertex_buffer(0, prim.verts.slice(..));
                pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..prim.count, 0, 0..1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// A glTF point through the matrix (glTF: right-handed, front +z, up +y).
    fn placed(yaw: f64, point: [f32; 3]) -> [f32; 3] {
        model_matrix(Vec3::new(10.0, 20.0, 30.0), yaw, 1.0).project_point3(point.into()).into()
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn the_front_faces_the_yaw_and_the_right_is_its_right_hand() {
        // The bake's yaw test: at 0 the front looks north (+z) and the right is east (+x).
        // The prop's right is the glTF's -x (the frame mirrors x).
        assert!(near(placed(0.0, [0.0, 0.0, 1.0]), [10.0, 20.0, 31.0]));
        assert!(near(placed(0.0, [-1.0, 0.0, 0.0]), [11.0, 20.0, 30.0]));
        // At 90 the front looks east and the right south.
        assert!(near(placed(90.0, [0.0, 0.0, 1.0]), [11.0, 20.0, 30.0]));
        assert!(near(placed(90.0, [-1.0, 0.0, 0.0]), [10.0, 20.0, 29.0]));
        // At 180 and 270 the same, turned around.
        assert!(near(placed(180.0, [0.0, 0.0, 1.0]), [10.0, 20.0, 29.0]));
        assert!(near(placed(270.0, [-1.0, 0.0, 0.0]), [10.0, 20.0, 31.0]));
        // Up stays up, and the scale multiplies every axis.
        assert!(near(placed(0.0, [0.0, 1.0, 0.0]), [10.0, 21.0, 30.0]));
        let big = model_matrix(Vec3::ZERO, 0.0, 2.0).project_point3(Vec3::new(0.0, 1.0, 1.0));
        assert!(near(big.into(), [0.0, 2.0, 2.0]));
    }

    #[test]
    fn the_frame_matches_the_bake() {
        // `propmodel::frame`: the glTF front (+z, towards the viewer) is the prop's front (+y).
        assert_eq!(gltf_to_prop([1.0, 2.0, 3.0]), [-1.0, 3.0, 2.0]);
        // Through the matrix: a glTF +z point stands ahead of the base at yaw 0.
        let ahead = model_matrix(Vec3::ZERO, 0.0, 1.0).project_point3(Vec3::new(0.0, 0.0, 1.0));
        assert!(near(ahead.into(), [0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_panic() {
        assert!(load(Path::new("/nonexistent/model.glb"), 1.0).is_err());
    }

    #[test]
    fn the_shift_centres_the_foot() {
        // The glTF origin recentred by the shift lands on the base: a model whose middle is at prop +x
        // stands one scaled metre west of it.
        let at =
            model_matrix_shifted(Vec3::new(10.0, 20.0, 30.0), 0.0, 1.0, [1.0, 0.0, 0.0]).project_point3(Vec3::ZERO);
        assert!(near(at.into(), [9.0, 20.0, 30.0]));
    }
}
