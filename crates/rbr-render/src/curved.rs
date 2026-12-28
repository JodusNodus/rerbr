//! The curved panel's warp (ours): one flat view remapped onto its cylinder.
//!
//! The renderer draws the whole panel as one symmetric flat view ([`crate::triple`]) into an offscreen texture, with
//! every post effect and the temporal anti-aliasing run once over it. This pass then maps each window pixel onto the
//! exact cylinder ([`crate::triple::curved_sample`]) and samples the flat view bilinearly into the window's view (or
//! the screenshot's target), so no per-view seam shows on a real curved panel.

use crate::gpu_util::{self, FILTERING, UNIFORM};
use crate::renderer::TEXTURE;
use crate::triple::{self, Curved};
use bytemuck::{Pod, Zeroable};

const SHADER: &str = include_str!("curved.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_curved_warp_shader_builds, SHADER);

/// What the warp pass reads: the cylinder (curve-centre depth `c`, `radius`, half-angle `alpha`), the panel height
/// `height` and the flat view's half-tangents (`tx`, `ty`), plus the eye-to-middle depth `middle`.
///
/// `middle` is `c + radius` worked out on the CPU in `f64`: in `f32` the two cancel for a nearly flat panel (at
/// R = 1e9 the `f32` centre depth has already rounded the seat's distance away), while the middle depth holds its
/// millimetres. The shader takes P.z as `middle - radius * (1 - cos φ)`, the stable form of `c + radius * cos φ`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Params {
    pub c: f32,
    pub radius: f32,
    pub alpha: f32,
    pub height: f32,
    pub tx: f32,
    pub ty: f32,
    pub middle: f32,
    pub _pad: f32,
}

impl Params {
    /// The warp of `panel`, of physical aspect `aspect` (its whole image's), at horizontal field of view `fov`
    /// (radians), the whole panel edge to edge.
    pub fn of(panel: &Curved, aspect: f32, fov: f32) -> Params {
        let width = panel.width(aspect);
        let alpha = triple::curved_alpha(width, panel.radius);
        let middle = triple::curved_middle_depth(panel.radius, alpha, fov);
        let edge = triple::curved_edge_depth(panel.radius, alpha, fov);
        let (tx, ty) = triple::curved_half_tangents(fov, width / aspect, edge);
        Params {
            c: triple::curved_centre_depth(panel.radius, alpha, fov),
            radius: panel.radius,
            alpha,
            height: width / aspect,
            tx,
            ty,
            middle,
            _pad: 0.0,
        }
    }
}

/// The flat texture's size for an output of `output` pixels at the panel's warp ([`Params::of`]), each side within 1
/// to `max` (the device's maximum texture dimension). The render scale keeps applying inside the render as usual.
pub fn flat_size(panel: &Curved, aspect: f32, fov: f32, output: (u32, u32), max: u32) -> (u32, u32) {
    let width = panel.width(aspect);
    let alpha = triple::curved_alpha(width, panel.radius);
    let middle = triple::curved_middle_depth(panel.radius, alpha, fov);
    let edge = triple::curved_edge_depth(panel.radius, alpha, fov);
    let (tx, _) = triple::curved_half_tangents(fov, width / aspect, edge);
    triple::curved_flat_size(output, middle, tx, width * 0.5, edge, max)
}

/// The warp pass: the flat view sampled onto the panel.
pub struct Warp {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
}

impl Warp {
    /// The pass mapping into targets of `format` (the window's or the screenshot target's).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Warp {
        let layout = gpu_util::layout(device, "curved warp", &[TEXTURE, FILTERING, UNIFORM]);
        let sampler = gpu_util::linear_clamp(device, "curved warp");
        let shader = gpu_util::shader(device, "curved warp", SHADER);
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "curved warp",
            &shader,
            ("vs_warp", "fs_warp"),
            &[&layout],
            &[Some(format.into())],
            &[],
        );
        let uniform = gpu_util::uniform_buffer(device, "curved warp", size_of::<Params>());
        Warp { layout, sampler, pipeline, uniform }
    }

    /// Maps `flat` (the size of [`flat_size`]) onto the panel in `target` with `params`, clearing it first.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        flat: &wgpu::TextureView,
        target: &wgpu::TextureView,
        params: &Params,
    ) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(params));
        let group = gpu_util::bind_group(
            device,
            "curved warp",
            &self.layout,
            &[
                wgpu::BindingResource::TextureView(flat),
                wgpu::BindingResource::Sampler(&self.sampler),
                self.uniform.as_entire_binding(),
            ],
        );
        gpu_util::full_screen_pass(
            encoder,
            "curved warp",
            target,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            &self.pipeline,
            &[&group],
        );
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    warp_uniform_layout,
    SHADER,
    "WarpUniform",
    Params { c, radius, alpha, height, tx, ty, middle, _pad }
);
