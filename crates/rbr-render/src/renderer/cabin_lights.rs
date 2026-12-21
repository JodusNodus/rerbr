//! The cabin's window light that is the same for every face (ours): the light overhead and the window light the cabin
//! sees out by (`cabin_window`), each a lookup of four probes or the sky, drawn once a view that draws the cabin
//! (`fs_cabin_lights` in `cabin.wgsl`) into two texels the cabin's faces read. Taken per pixel they were three of the
//! cabin light's four lookups: 0.95 of the cabin's 4.1 ms at Low in the cockpit on a low-end GPU (`notes/renderer.md`).
//! In overcast daylight the second texel's alpha carries the fraction of indirect light left after sampling
//! the surroundings above the horizon in eight directions.

use crate::gpu_util;

/// Full float: the texels stand for a sum the shader took in place, so they keep its precision.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// The texels' binding in the frame's group (`cabin_lights` in `shader.wgsl`): not filterable at full float.
pub(super) const BINDING: wgpu::BindingType = wgpu::BindingType::Texture {
    sample_type: wgpu::TextureSampleType::Float { filterable: false },
    view_dimension: wgpu::TextureViewDimension::D2,
    multisampled: false,
};

pub(super) struct CabinLights {
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

/// The texels' view, for the frame's bind groups (made before the stage's shader, [`CabinLights::new`]).
pub(super) fn target(device: &wgpu::Device) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    gpu_util::target(device, "cabin lights", (2, 1), FORMAT, usage)
}

/// What the pass reads, at the frame group's bindings: the `frame` uniform, the reflection sampler, the sky's cube,
/// the surroundings cube, the probes' cubes and their records.
pub(super) struct Inputs<'a> {
    pub frame: &'a wgpu::Buffer,
    pub sampler: &'a wgpu::Sampler,
    pub sky: &'a wgpu::TextureView,
    pub surroundings: &'a wgpu::TextureView,
    pub probe_cubes: &'a wgpu::TextureView,
    pub probes: &'a wgpu::Buffer,
}

impl CabinLights {
    /// The pass over `view` ([`target`]) with the stage's `shader` and its `CUBE_SHIFT`.
    pub(super) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        view: wgpu::TextureView,
        inputs: Inputs,
        cube_shift: f32,
    ) -> CabinLights {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let cube = |view_dimension| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cabin lights"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(9, cube(wgpu::TextureViewDimension::Cube)),
                entry(11, cube(wgpu::TextureViewDimension::Cube)),
                entry(16, cube(wgpu::TextureViewDimension::CubeArray)),
                entry(
                    17,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "cabin lights",
            shader,
            ("vs_car_ground", "fs_cabin_lights"),
            &[&layout],
            &[Some(FORMAT.into())],
            &[("CUBE_SHIFT", f64::from(cube_shift))],
        );
        let texture = |view| wgpu::BindingResource::TextureView(view);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cabin lights"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: inputs.frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(inputs.sampler) },
                wgpu::BindGroupEntry { binding: 9, resource: texture(inputs.sky) },
                wgpu::BindGroupEntry { binding: 11, resource: texture(inputs.surroundings) },
                wgpu::BindGroupEntry { binding: 16, resource: texture(inputs.probe_cubes) },
                wgpu::BindGroupEntry { binding: 17, resource: inputs.probes.as_entire_binding() },
            ],
        });
        CabinLights { view, pipeline, group }
    }

    /// Draws the texels from the frame uniform as the view about to be drawn wrote it.
    pub(super) fn draw(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass =
            gpu_util::colour_pass(encoder, "cabin lights", &self.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}
