//! Our tyre marks' draw pass: the [`Quad`]s of [`crate::tyre_marks`] as blended triangles on the ground, shaded in
//! `tyre_marks.wgsl` with no texture. The pass tests against the stage's depth without writing it, and biases the
//! depth towards the camera so the marks sit on the surface they were laid on. It is drawn inside the stage pass
//! (`renderer::Renderer::draw_scene`).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::gpu_util;
use crate::renderer::{LampUniform, DEPTH_FORMAT, MAX_LAMPS};
use crate::tyre_marks;
use crate::uploads::Uploads;

/// The shader of [`SkidPass::tyres`].
const TYRE_SHADER: &str = concat!(
    include_str!("skidmarks.wgsl"),
    include_str!("tyre_marks.wgsl"),
    include_str!("lamps.wgsl"),
    include_str!("colour.wgsl")
);
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_tyre_marks_shader_builds, TYRE_SHADER);

/// One triangle corner: its stage position, the coordinates across and along the mark, and its look in `cell` and
/// `rgba` ([`tyre_vertices`]).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    uv: [f32; 2],
    cell: [f32; 4],
    rgba: [f32; 4],
}

const VERTEX_FLOATS: u64 = 13;

/// The marks' view and light (`View` in `skidmarks.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ViewUniform {
    view_projection: [[f32; 4]; 4],
    light: [f32; 4],
    lamps: [LampUniform; MAX_LAMPS],
    eye: [f32; 4],
}

/// The draw state: the pipeline, the view-projection uniform and the vertex buffer for the marks.
pub struct SkidPass {
    pipeline: wgpu::RenderPipeline,
    view: wgpu::Buffer,
    frame: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    /// The vertex buffer's capacity, in vertices.
    capacity: u32,
    count: u32,
}

impl SkidPass {
    /// The pass for our tyre marks ([`crate::tyre_marks`]): each fragment darkens the stage under it by its alpha and
    /// adds its colour (`fs_tyre`), so the marks keep the ground's own colour and light.
    pub fn tyres(device: &wgpu::Device, format: wgpu::TextureFormat) -> SkidPass {
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::SrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let shader = gpu_util::shader(device, "skid marks", TYRE_SHADER);
        let view = gpu_util::uniform_buffer(device, "skid marks view", size_of::<ViewUniform>());
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skid marks frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skid marks"),
            bind_group_layouts: &[Some(&frame_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("skid marks"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_skid"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout())],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 8, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_tyre"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    // The frame's alpha is the glass mask (`renderer::pipelines::alpha_writes`): the marks lie on the
                    // stage, and write none.
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let frame = gpu_util::bind_group(device, "skid marks frame", &frame_layout, &[view.as_entire_binding()]);
        let capacity = 1024;
        let vertices = vertex_buffer(device, capacity);
        SkidPass { pipeline, view, frame, vertices, capacity, count: 0 }
    }

    /// Replaces the tyre marks drawn ([`SkidPass::tyres`]).
    pub(crate) fn set_tyre_quads(&mut self, device: &wgpu::Device, uploads: &mut Uploads, quads: &[tyre_marks::Quad]) {
        let vertices: Vec<Vertex> = quads.iter().flat_map(tyre_vertices).collect();
        self.set_vertices(device, uploads, &vertices);
    }

    fn set_vertices(&mut self, device: &wgpu::Device, uploads: &mut Uploads, vertices: &[Vertex]) {
        let count = vertices.len() as u32;
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.vertices = vertex_buffer(device, self.capacity);
        }
        uploads.write(&self.vertices, 0, bytemuck::cast_slice(vertices));
        self.count = count;
    }

    /// Draws the marks with `view_projection` (stage coordinates), lit by `light` and the `lamps`.
    pub(crate) fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        queue: &wgpu::Queue,
        view_projection: Mat4,
        light: Vec3,
        lamps: [LampUniform; MAX_LAMPS],
    ) {
        if self.count == 0 {
            return;
        }
        let view = ViewUniform {
            view_projection: view_projection.to_cols_array_2d(),
            light: light.extend(0.0).to_array(),
            lamps,
            eye: crate::camera::eye(view_projection).extend(1.0).to_array(),
        };
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.frame, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}

fn vertex_buffer(device: &wgpu::Device, capacity: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("skid marks"),
        size: capacity as u64 * VERTEX_FLOATS * 4,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
    ];
    wgpu::VertexBufferLayout {
        array_stride: VERTEX_FLOATS * 4,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

/// The stage position of a physics point: y and z swapped, as [`crate::coords::physics_pose_to_stage`] does.
fn stage(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], p[1]]
}

/// The two triangles of one tyre mark quad: `uv` across the quad in half tread widths ([`tyre_marks::Kind::spread`]
/// at the edges) and along it in metres, the cell the kind, wetness, slide and swept width, the colour the strength,
/// fade and looseness (`fs_tyre` in `tyre_marks.wgsl`).
fn tyre_vertices(q: &tyre_marks::Quad) -> [Vertex; 6] {
    let spread = q.look0.kind.spread();
    let corner = |p: [f32; 3], u: f32, v: f32, l: &tyre_marks::Look| Vertex {
        pos: stage(p),
        uv: [u * spread, v],
        cell: [l.kind.id(), l.wet, l.slide, l.width],
        rgba: [l.strength, l.fade, l.loose, 0.0],
    };
    let a0 = corner(q.a0, -1.0, q.v0, &q.look0);
    let b0 = corner(q.b0, 1.0, q.v0, &q.look0);
    let a1 = corner(q.a1, -1.0, q.v1, &q.look1);
    let b1 = corner(q.b1, 1.0, q.v1, &q.look1);
    [a0, b0, a1, b0, b1, a1]
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_skidmarks_view_keeps_the_shaders_layout,
    TYRE_SHADER,
    "View",
    ViewUniform { view_projection, light, lamps, eye }
);
