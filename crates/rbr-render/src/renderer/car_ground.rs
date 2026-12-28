//! The car's shadow and contact on the ground about it, for the ground's bounce (ours): `car_shadow` and
//! `car_contact` at the ground's height under the car, over a [`SPAN`] metre square about the car, drawn once a frame
//! (`fs_car_ground` in `shader.wgsl`) after the car's shadow map and its ranges. `ground_bounce` reads it with one
//! tap per ground point in place of both filters (up to 200 compares a point, twice a pixel of the car: 0.9 of the
//! car's 1.7 ms in a 4K chase view, `notes/renderer.md` "GPU survey").

use super::pipelines::texture_entry;
use crate::gpu_util::{self, COMPARISON, DEPTH_ARRAY, UNIFORM};

/// The square's side, metres (`CAR_GROUND_SPAN` in `shader.wgsl`): the car's half length and the bounce's 4 m reach.
#[cfg(test)]
const SPAN: f32 = 16.0;
/// Texels a side: 6 cm each, finer than both filters' reach.
const SIZE: u32 = 256;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

pub(super) struct CarGround {
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

/// The map's view, for the frame's bind groups (made before the stage's shader, [`CarGround::new`]).
pub(super) fn target(device: &wgpu::Device) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    gpu_util::target(device, "car ground", (SIZE, SIZE), FORMAT, usage)
}

impl CarGround {
    /// The pass over `view` ([`target`]) with the stage's `shader`: the `frame` uniform, the car's shadow map with
    /// its sampler and its ranges, at the frame group's bindings.
    pub(super) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        view: wgpu::TextureView,
        frame: &wgpu::Buffer,
        (shadow, sampler, ranges): (&wgpu::TextureView, &wgpu::Sampler, &wgpu::TextureView),
    ) -> CarGround {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("car ground"),
            entries: &[
                texture_entry(0, UNIFORM),
                texture_entry(1, DEPTH_ARRAY),
                texture_entry(2, COMPARISON),
                texture_entry(18, gpu_util::unfiltered(wgpu::TextureViewDimension::D2Array)),
            ],
        });
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "car ground",
            shader,
            ("vs_car_ground", "fs_car_ground"),
            &[&layout],
            &[Some(FORMAT.into())],
            &[],
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("car ground"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(shadow) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 18, resource: wgpu::BindingResource::TextureView(ranges) },
            ],
        });
        CarGround { view, pipeline, group }
    }

    /// Draws the map from the car's shadow map and ranges as they now are.
    pub(super) fn draw(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass =
            gpu_util::colour_pass(encoder, "car ground", &self.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
#[test]
fn the_span_is_the_shaders() {
    use crate::shader_check::wgsl_const;
    assert_eq!(wgsl_const(crate::renderer::SHADER, "CAR_GROUND_SPAN"), f64::from(SPAN));
}
