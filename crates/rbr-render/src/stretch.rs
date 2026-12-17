//! The frame at a resolution below the window's (`viewer --resolution`): drawn offscreen at [`fit`]'s size, then
//! stretched over the window with one bilinear pass (`blit.wgsl`), as a game's resolution under a borderless
//! fullscreen window. The scene, the temporal anti-aliasing and the post pass then cost the smaller frame's pixels
//! (5120x2880 against 1920x1080, scene 1920x1080 both: 28.5 against 14.5 ms a frame, M3 Pro); the HUD is drawn after,
//! at the window's.

use crate::gpu_util::{self, CLEAR, FILTERING};
use crate::renderer::{BLIT_SHADER, TEXTURE};

/// The frame's size for `resolution` in a `window`: the window's shape, at most `resolution` on each side and at most
/// the window. 1920x1080 in 5120x2880 is 1920x1080, in 2560x1600 1728x1080.
pub fn fit(resolution: (u32, u32), window: (u32, u32)) -> (u32, u32) {
    let share = |chosen: u32, side: u32| chosen as f64 / side.max(1) as f64;
    let scale = share(resolution.0, window.0).min(share(resolution.1, window.1)).min(1.0);
    let side = |side: u32| ((side as f64 * scale).round() as u32).max(1);
    (side(window.0), side(window.1))
}

/// The offscreen frame and the pass stretching it over the window.
pub struct Stretch {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    frame: wgpu::Texture,
    size: (u32, u32),
}

impl Stretch {
    /// A frame of `size`, the renderer's offscreen target, stretched into targets of the renderer's format.
    pub fn new(device: &wgpu::Device, renderer: &crate::renderer::Renderer, size: (u32, u32)) -> Stretch {
        let frame = renderer.offscreen_target(size);
        let layout = gpu_util::layout(device, "stretch", &[TEXTURE, FILTERING]);
        let sampler = gpu_util::linear_clamp(device, "stretch");
        let shader = gpu_util::shader(device, "stretch", BLIT_SHADER);
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "stretch",
            &shader,
            ("vs_blit", "fs_blit"),
            &[&layout],
            &[Some(frame.format().into())],
            &[],
        );
        Stretch { layout, sampler, pipeline, frame, size }
    }

    /// The frame's size.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The frame, drawn into before [`Stretch::draw`].
    pub fn view(&self) -> wgpu::TextureView {
        self.frame.create_view(&Default::default())
    }

    /// Stretches the frame over `target`.
    pub fn draw(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let frame = self.view();
        let group = gpu_util::bind_group(
            device,
            "stretch",
            &self.layout,
            &[wgpu::BindingResource::TextureView(&frame), wgpu::BindingResource::Sampler(&self.sampler)],
        );
        gpu_util::full_screen_pass(encoder, "stretch", target, CLEAR, &self.pipeline, &[&group]);
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn fits_the_window_shape_within_the_resolution() {
        assert_eq!(fit((1920, 1080), (5120, 2880)), (1920, 1080));
        assert_eq!(fit((1920, 1080), (2560, 1600)), (1728, 1080));
        assert_eq!(fit((2560, 1440), (3024, 1964)), (2217, 1440));
        // Never above the window.
        assert_eq!(fit((3840, 2160), (1920, 1080)), (1920, 1080));
        assert_eq!(fit((5120, 2880), (5120, 2880)), (5120, 2880));
    }
}
