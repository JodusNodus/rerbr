//! The soft particles at half the frame's size (renderer addition): on a frame of
//! [`REDUCE_FROM`] lines or more, the lit soft billboards (`fs_soft`) are drawn into a target of half its width and
//! height and laid over the frame (`particle_target.wgsl`). They are fill-bound: a puff of spray or dust near the eye
//! covers much of a 4K frame, many deep. Their light and the frame's transmittance through them add up as drawing them
//! over the frame does, so the order of the draws before and after them holds. In rain the mist's layer is drawn before
//! the temporal resolve, which lays it over the frame it writes (`fs_taa_mist`): laid after it, it cost a pass over the
//! whole frame (0.45 ms at 4K).

use crate::effects::Effects;
use crate::gpu_util;
use crate::particles::gpu::Pass;
use crate::post::SCENE_FORMAT;
use crate::renderer::{depth_binding, DEPTH_FORMAT};

/// The frame's height from which the particles are drawn at half its size: 4K and up, where the half is still about
/// 1080 lines. A smaller frame draws them at its own size, as before.
pub(crate) const REDUCE_FROM: u32 = 1800;

const SHADER: &str = concat!(include_str!("particle_target.wgsl"), include_str!("particle_layer.wgsl"));
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_particle_target_shader_builds, SHADER);

/// What the frame's transmittance through the particles starts as: no particle, the frame unchanged.
const CLEAR: wgpu::Color = wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// The reduced target, its depth, and the passes that fill and lay them.
pub(crate) struct ParticleTarget {
    size: (u32, u32),
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// The effects' bind group over the reduced depth (`Effects::reduced_group`).
    effects: [wgpu::BindGroup; 2],
    group: wgpu::BindGroup,
    /// The full-size depth alone, for the pass that writes the reduced one.
    full: wgpu::BindGroup,
    reduce: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}

/// The size of the particles' target for a frame of `size`, `None` when they are drawn at the frame's own.
pub(crate) fn reduced(size: (u32, u32)) -> Option<(u32, u32)> {
    (size.1 >= REDUCE_FROM).then(|| (size.0.div_ceil(2), size.1.div_ceil(2)))
}

/// A pass over `scene` that reads the frame's `depth`, as the rain and the particles draw in.
pub(crate) fn effects_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    scene: &wgpu::TextureView,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("effects over the resolve"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: scene,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: None,
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl ParticleTarget {
    /// For the frame's `depth` of `size` (one [`reduced`] takes); `effects` makes the effects' bind group over the
    /// reduced depth.
    pub(crate) fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        depth: &wgpu::TextureView,
        effects: impl FnOnce(&wgpu::TextureView) -> [wgpu::BindGroup; 2],
    ) -> Option<ParticleTarget> {
        let half = reduced(size)?;
        let texture = |label, format, usage| {
            gpu_util::target(device, label, half, format, usage | wgpu::TextureUsages::TEXTURE_BINDING)
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let colour = texture("particles' target", SCENE_FORMAT, attachment);
        let reduced_depth = texture("particles' depth", DEPTH_FORMAT, attachment);
        let float = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = gpu_util::layout(device, "particles' target", &[depth_binding(), depth_binding(), float]);
        let views = [depth, &reduced_depth, &colour].map(wgpu::BindingResource::TextureView);
        let group = gpu_util::bind_group(device, "particles' target", &layout, &views);
        let full_layout = gpu_util::layout(device, "particles' depth", &[depth_binding()]);
        let full = gpu_util::bind_group(device, "particles' depth", &full_layout, &[views[0].clone()]);
        let shader = gpu_util::shader(device, "particles' target", SHADER);
        let pipeline = |label, layout, fragment, target: Option<Option<wgpu::ColorTargetState>>, depth| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: target.as_slice(),
                }),
                primitive: Default::default(),
                depth_stencil: depth,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let reduce = pipeline(
            "particles' depth",
            &full_layout,
            "fs_depth",
            None,
            Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
        );
        // The frame times the transmittance plus the particles' light, the coverage added to its alpha (the glass
        // mask, which keeps the composite's fog off them) as the particles drawn at the frame's size do.
        let over = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let composite = pipeline(
            "particles' composite",
            &layout,
            "fs_composite",
            Some(Some(wgpu::ColorTargetState {
                format: SCENE_FORMAT,
                blend: Some(wgpu::BlendState { color: over, alpha: over }),
                write_mask: wgpu::ColorWrites::ALL,
            })),
            None,
        );
        Some(ParticleTarget {
            size,
            effects: effects(&reduced_depth),
            colour,
            depth: reduced_depth,
            group,
            full,
            reduce,
            composite,
        })
    }

    /// Its own size.
    fn half(&self) -> (u32, u32) {
        reduced(self.size).unwrap_or(self.size)
    }

    /// Draws the rain and the particles over `scene` (with the frame's `depth`): the mist
    /// and the soft billboards (with the lamps' code when `lamps`) here, each laid over in its turn, the streaks and
    /// the waves at the frame's size between them. `false` when there is neither (nothing drawn: the caller draws
    /// the rest as before).
    pub(crate) fn draw(
        &self,
        (queue, encoder): (&wgpu::Queue, &mut wgpu::CommandEncoder),
        [scene, depth]: [&wgpu::TextureView; 2],
        (effects, volume_slot): (&Effects, usize),
        particles: Option<&Pass>,
        lamps: bool,
        mist_laid: bool,
    ) -> bool {
        let mist = effects.rain() > 0.0;
        let billboards = particles.filter(|p| p.soft_billboards());
        if !mist && billboards.is_none() {
            return false;
        }
        // Over the whole frame: the billboards are the GPU's, so the CPU does not know the pixels they cover (only
        // those were reduced, drawn and laid before; the whole frame cost no measurable time more at 4K, 2026-12-02).
        if !mist_laid {
            effects.write_reduced(queue, self.half());
            self.reduce_depth(encoder);
            if mist {
                self.fill(encoder, |pass| effects.draw_mist(pass, true, &self.effects[0]));
                self.lay(encoder, scene);
            }
        }
        let mut pass = effects_pass(encoder, scene, depth);
        effects.draw_drops(&mut pass);
        drop(pass);
        if let Some(particles) = billboards {
            self.fill(encoder, |pass| particles.draw_soft_reduced(pass, &self.effects[volume_slot], lamps));
            self.lay(encoder, scene);
        }
        true
    }

    /// Before the temporal resolve, in rain: the depth reduced and the mist's layer drawn, which the resolve lays over
    /// the frame ([`ParticleTarget::layer_views`]); then [`ParticleTarget::draw`] with `mist_laid`.
    pub(crate) fn draw_mist(&self, (queue, encoder): (&wgpu::Queue, &mut wgpu::CommandEncoder), effects: &Effects) {
        effects.write_reduced(queue, self.half());
        self.reduce_depth(encoder);
        self.fill(encoder, |pass| effects.draw_mist(pass, true, &self.effects[0]));
    }

    /// The reduced depth and the layer's colour, for the resolve's bind group (`fs_taa_mist`).
    pub(crate) fn layer_views(&self) -> [&wgpu::TextureView; 2] {
        [&self.depth, &self.colour]
    }

    /// Reduces the frame's depth into the target's, for the [`ParticleTarget::fill`]s after it.
    fn reduce_depth(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles' depth"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.reduce);
        pass.set_bind_group(0, &self.full, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Opens the reduced pass for `draw` (with [`ParticleTarget::effects`] and pipelines that keep the transmittance
    /// in alpha).
    fn fill(&self, encoder: &mut wgpu::CommandEncoder, draw: impl FnOnce(&mut wgpu::RenderPass<'_>)) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles at half size"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.colour,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(CLEAR), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        draw(&mut pass);
    }

    /// Lays the layer [`ParticleTarget::fill`] drew over `scene`, as drawing it there would.
    fn lay(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles' composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: scene,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tall_frames_are_reduced() {
        assert_eq!(reduced((1920, 1080)), None);
        assert_eq!(reduced((2560, 1440)), None);
        assert_eq!(reduced((3840, 2160)), Some((1920, 1080)));
        assert_eq!(reduced((3841, 2161)), Some((1921, 1081)));
    }
}
