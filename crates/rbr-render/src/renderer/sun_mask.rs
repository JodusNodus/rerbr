//! The sun's shadow and the occlusion over the main view (ours),
//! worked out from the depth and the normals every opaque stage draw laid first (`fs_prepass`) and read back by those
//! draws' shading (`SUN_MASK`): the sun's share per pixel (`fs_sun_mask`; the soft shadows' search and taps run once
//! per pixel there, out of the stage's shader), and the ground-truth occlusion per 2x2 pixels ([`Gtao`]).

use super::gtao::{self, Gtao, GtaoHistory};
use super::pipelines::{texture_entry, TEXTURE};
use super::{depth_binding, Context};
use crate::gpu_util;
use crate::sun::Quality;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The prepass's normals (`fs_prepass`): 10 bits a channel, half the bytes of the frame's colour.
pub(super) const NORMALS: wgpu::TextureFormat = wgpu::TextureFormat::Rgb10a2Unorm;
/// The normals' clear colour: up, where nothing was drawn.
const UP: wgpu::Color = wgpu::Color { r: 0.5, g: 1.0, b: 0.5, a: 1.0 };

pub(super) struct SunMask {
    /// The stage draws' group 2: the mask and the screen's occlusion.
    layout: wgpu::BindGroupLayout,
    /// The passes' group 2: the normals and the depth, at `scene_colour`'s and `scene_depth`'s bindings.
    depth_layout: wgpu::BindGroupLayout,
    /// The passes' pipelines; `None` without the mask.
    passes: Option<Passes>,
    targets: Targets,
    /// The sun's first cascade's depth range (`sun_ranges`), a texel standing in without the cascades.
    ranges: wgpu::TextureView,
    /// The screen's occlusion, with the passes.
    gtao: Option<Gtao>,
}

struct Passes {
    mask: wgpu::RenderPipeline,
    /// Their empty group 1.
    empty: wgpu::BindGroup,
}

/// What [`SunMask`] draws into at the frame's size, and the groups reading them.
struct Targets {
    mask: wgpu::TextureView,
    /// The prepass's normals (the prepass's pipelines draw in [`NORMALS`]).
    normals: wgpu::TextureView,
    /// The screen's occlusion (a texel standing in without it), in `group` at `sun_contact`'s binding.
    contact: wgpu::TextureView,
    /// The mask and the occlusion for the stage draws, and the normals and the depth for the passes.
    group: wgpu::BindGroup,
    depth: wgpu::BindGroup,
}

impl SunMask {
    /// The stage draws' group 2 layout.
    pub(super) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun mask"),
            entries: &[texture_entry(3, TEXTURE), texture_entry(4, TEXTURE)],
        })
    }

    /// The mask over a `depth` of `size` pixels, with the occlusion; its passes only with the context's
    /// [`Context::lighting`] (else texels the draws never read).
    pub(super) fn new(
        context: &Context,
        (layout, frame_layout): (wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
        depth: &wgpu::TextureView,
        ranges: Option<&wgpu::TextureView>,
        size: (u32, u32),
        quality: Quality,
    ) -> SunMask {
        let device = &context.device;
        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun mask depth"),
            entries: &[
                texture_entry(0, TEXTURE),
                texture_entry(1, depth_binding()),
                texture_entry(
                    5,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
            ],
        });
        let passes = Some({
            let empty = gpu_util::layout(device, "sun mask", &[]);
            let layouts = [frame_layout, &empty, &depth_layout];
            let constants =
                [("SEARCH_TEXELS", f64::from(quality.search_texels)), ("SOFT_TEXELS", f64::from(quality.soft_texels))];
            let targets = [Some(FORMAT.into())];
            let pipeline = |entry: &str| {
                gpu_util::full_screen_pipeline(
                    device,
                    entry,
                    &context.shader,
                    ("vs_sky", entry),
                    &layouts,
                    &targets,
                    &constants,
                )
            };
            let empty = gpu_util::bind_group(device, "sun mask", &empty, &[]);
            Passes { mask: pipeline("fs_sun_mask"), empty }
        });
        let size = if passes.is_some() { size } else { (1, 1) };
        let ranges = ranges.cloned().unwrap_or_else(|| no_ranges(device));
        let gtao = passes.is_some().then(|| Gtao::new(device, context, [frame_layout, &depth_layout], size));
        let targets = Targets::new(device, (&layout, &depth_layout), (depth, &ranges), size, gtao.as_ref());
        SunMask { layout, depth_layout, passes, targets, ranges, gtao }
    }

    pub(super) fn on(&self) -> bool {
        self.passes.is_some()
    }

    /// Puts `history` in place of the drawn view's screen occlusion history and gives the drawn view's back (a fresh
    /// one when `None`); `None` without the passes.
    pub(super) fn exchange(&mut self, device: &wgpu::Device, history: Option<GtaoHistory>) -> Option<GtaoHistory> {
        Some(self.gtao.as_mut()?.exchange(device, history))
    }

    /// [`SunMask::reset_history`] with the occlusion's noise from its first frame again.
    pub(super) fn restart(&self) {
        if let Some(gtao) = &self.gtao {
            gtao.restart();
        }
    }

    /// Starts the screen occlusion's history again with the next frame.
    pub(super) fn reset_history(&self) {
        if let Some(gtao) = &self.gtao {
            gtao.reset();
        }
    }

    /// The stage draws' group 2.
    pub(super) fn group(&self) -> &wgpu::BindGroup {
        &self.targets.group
    }

    /// The screen's occlusion the stage draws read (`sun_contact`), for the paint's screen-space reflections.
    pub(super) fn contact(&self) -> &wgpu::TextureView {
        &self.targets.contact
    }

    pub(super) fn resize(&mut self, device: &wgpu::Device, depth: &wgpu::TextureView, size: (u32, u32)) {
        if self.on() {
            if let Some(gtao) = &mut self.gtao {
                gtao.resize(device, size);
            }
            self.targets = Targets::new(
                device,
                (&self.layout, &self.depth_layout),
                (depth, &self.ranges),
                size,
                self.gtao.as_ref(),
            );
        }
    }

    /// The prepass's colour attachment: the normals.
    pub(super) fn normals(&self) -> wgpu::RenderPassColorAttachment<'_> {
        let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(UP), store: wgpu::StoreOp::Store };
        wgpu::RenderPassColorAttachment { view: &self.targets.normals, depth_slice: None, resolve_target: None, ops }
    }

    /// Works the mask and the occlusion out from the depth and normals the main view's prepass stored, with the
    /// `frame`; `occlusion_drawn` is called between the two (the profiler's mark).
    pub(super) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        frame: &wgpu::BindGroup,
        view_projection: glam::Mat4,
        occlusion_drawn: impl FnOnce(&mut wgpu::CommandEncoder),
    ) {
        let (Some(passes), Some(gtao)) = (&self.passes, &self.gtao) else { return };
        gtao.draw(encoder, queue, [frame, &self.targets.depth], view_projection);
        occlusion_drawn(encoder);
        let groups = [frame, &passes.empty, &self.targets.depth];
        gpu_util::full_screen_pass(
            encoder,
            "sun mask",
            &self.targets.mask,
            wgpu::LoadOp::Clear(wgpu::Color::WHITE),
            &passes.mask,
            &groups,
        );
    }
}

impl Targets {
    /// The targets for `size`, the passes reading the normals and `depth`.
    fn new(
        device: &wgpu::Device,
        (layout, depth_layout): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
        (depth, ranges): (&wgpu::TextureView, &wgpu::TextureView),
        (width, height): (u32, u32),
        gtao: Option<&Gtao>,
    ) -> Targets {
        let mask = texture(device, FORMAT, (width, height));
        let contact = match gtao {
            Some(gtao) => gtao.contact().clone(),
            None => texture(device, gtao::FORMAT, (1, 1)),
        };
        let normals = texture(device, NORMALS, (width, height));
        let view = wgpu::BindingResource::TextureView;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun mask"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 3, resource: view(&mask) },
                wgpu::BindGroupEntry { binding: 4, resource: view(&contact) },
            ],
        });
        let depth = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun mask depth"),
            layout: depth_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view(&normals) },
                wgpu::BindGroupEntry { binding: 1, resource: view(depth) },
                wgpu::BindGroupEntry { binding: 5, resource: view(ranges) },
            ],
        });
        Targets { mask, normals, contact, group, depth }
    }
}

fn texture(device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    gpu_util::target(device, "sun mask", size, format, usage)
}

/// A texel standing in for the cascade's depth range.
fn no_ranges(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("sun range (off)"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
}
