//! HDR output (ours, `viewer --hdr`): the colour space a window shows the frame in, and the pass encoding it.
//!
//! On an HDR display the renderer draws the frame in extended-range sRGB, 1 the paper white and the highlights above
//! it up to the display's headroom (`post.wgsl` `HDR`). macOS's extended dynamic range shows that as it is, its
//! headroom following the display's brightness. Windows and Linux (Vulkan on a Wayland compositor with HDR, gamescope)
//! take HDR10 (BT.2100 PQ) or scRGB instead: the frame, the HUD and the menus are drawn into [`Encode`]'s texture as
//! on macOS, and its pass writes them into the window in absolute light, at the paper white and up to the peak of
//! [`Levels`].

use crate::gpu_util::{self, UNIFORM};
use crate::present::HDR_FORMAT;
use crate::renderer::TEXTURE;

const SHADER: &str = include_str!("hdr_output.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_hdr_output_shader_builds, SHADER, crate::shader_check::flags(&["PQ"]));

/// HDR10's reference paper white, cd/m2 (ITU-R BT.2408), where the display does not report the desktop's.
pub const PAPER_WHITE: f32 = 203.0;
/// The peak, cd/m2, where the display does not report its own: HDR10's common mastering peak.
pub const PEAK: f32 = 1000.0;

/// Whether HDR is offered at all: always on macOS (extended dynamic range); on Windows and Linux (HDR10, scRGB), still
/// experimental, only with `RERBR_HDR=1`.
pub fn offered() -> bool {
    cfg!(target_os = "macos") || std::env::var_os("RERBR_HDR").is_some_and(|v| v == "1")
}

/// How a window shows the frame ([`choose`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// As on an SDR display.
    Sdr,
    /// Extended-range sRGB, 1 the display's SDR white (macOS's extended dynamic range): drawn into as it is.
    Extended,
    /// HDR10: BT.2020 primaries, the PQ curve ([`Encode`]).
    Pq,
    /// scRGB: linear BT.709, 1 at 80 cd/m2 ([`Encode`]).
    ScRgb,
}

/// A window's format, colour space and [`Output`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub format: wgpu::TextureFormat,
    pub color_space: wgpu::SurfaceColorSpace,
    pub output: Output,
}

impl Choice {
    /// The format the frame, the HUD and the menus are drawn in: [`HDR_FORMAT`] for any HDR output, else the window's.
    pub fn drawn_format(&self) -> wgpu::TextureFormat {
        match self.output {
            Output::Sdr => self.format,
            Output::Extended | Output::Pq | Output::ScRgb => HDR_FORMAT,
        }
    }
}

/// The window's [`Choice`] (`hdr`: HDR asked for) on a surface with `capabilities` showing on `display`, and, when HDR
/// was asked for and the window draws SDR, why, in words the player can act on.
///
/// Extended-range sRGB first where the display reports its headroom (macOS), so that the paper white and the peak
/// follow its brightness; then HDR10, then scRGB, unless the display says it is not in HDR (Windows with HDR off, which
/// still offers both). Linux's Vulkan offers them only on a compositor with HDR on.
pub fn choose(
    capabilities: &wgpu::SurfaceCapabilities,
    hdr: bool,
    display: &wgpu::DisplayHdrInfo,
) -> (Choice, Option<&'static str>) {
    use wgpu::{SurfaceColorSpace as Space, SurfaceColorSpaces as Spaces, TextureFormat::*};
    let sdr = Choice {
        format: crate::present::surface_format(&capabilities.formats),
        color_space: Space::Auto,
        output: Output::Sdr,
    };
    if !hdr {
        return (sdr, None);
    }
    let offers = |format, space| capabilities.color_spaces(format).contains(space);
    if display.headroom.is_some() && offers(HDR_FORMAT, Spaces::EXTENDED_SRGB) {
        return (Choice { format: HDR_FORMAT, color_space: Space::ExtendedSrgb, output: Output::Extended }, None);
    }
    if display.coarse.and_then(|c| c.high_dynamic_range) == Some(false) {
        return (sdr, Some(unavailable(true)));
    }
    let pq = [Rgb10a2Unorm, HDR_FORMAT].into_iter().find(|&format| offers(format, Spaces::BT2100_PQ));
    if let Some(format) = pq {
        return (Choice { format, color_space: Space::Bt2100Pq, output: Output::Pq }, None);
    }
    if offers(HDR_FORMAT, Spaces::EXTENDED_SRGB_LINEAR) {
        return (Choice { format: HDR_FORMAT, color_space: Space::ExtendedSrgbLinear, output: Output::ScRgb }, None);
    }
    (sdr, Some(unavailable(false)))
}

/// Why the window draws SDR though HDR was asked for: the display is not in HDR (`off`), or the window offers none.
fn unavailable(off: bool) -> &'static str {
    if cfg!(target_os = "windows") {
        if off {
            "HDR is off: turn on Use HDR for this display in Windows' Settings, System, Display"
        } else {
            "HDR is off: this display or its driver offers no HDR"
        }
    } else if cfg!(target_os = "macos") {
        "HDR is off: this display has no extended dynamic range"
    } else if off {
        "HDR is off: the display is not in HDR. Turn HDR on in the desktop's display settings"
    } else {
        "HDR is off: it needs a Wayland desktop with HDR on in its display settings (KDE Plasma 6, GNOME 48 or \
         later) or gamescope, and a driver with HDR (a recent Mesa)"
    }
}

/// The light, cd/m2, the frame's paper white (its 1) and its brightest show at (HDR10 and scRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub paper_white: f32,
    pub peak: f32,
}

impl Levels {
    /// The player's `paper_white` and `peak`, else what `display` reports (Windows: the SDR content brightness and the
    /// display's peak), else [`PAPER_WHITE`] and [`PEAK`]. The peak is at least the paper white.
    pub fn of(display: &wgpu::DisplayHdrInfo, paper_white: Option<f32>, peak: Option<f32>) -> Levels {
        let usable = |nits: &f32| nits.is_finite() && *nits > 0.0;
        let reported = display.luminance.unwrap_or_default();
        let paper_white = paper_white.or(reported.sdr_white_nits).filter(usable).unwrap_or(PAPER_WHITE);
        let peak = peak.or(reported.max_nits).filter(usable).unwrap_or(PEAK);
        Levels { paper_white, peak: peak.max(paper_white) }
    }
}

/// The tone curve's headroom over the paper white for `output` on `display` with `levels` (1 for SDR).
pub fn headroom(output: Output, display: &wgpu::DisplayHdrInfo, levels: Levels) -> f32 {
    match output {
        Output::Sdr => 1.0,
        Output::Extended => display.tone_map_headroom().unwrap_or(1.0),
        Output::Pq | Output::ScRgb => levels.peak / levels.paper_white,
    }
}

/// The pass writing a frame drawn in extended-range sRGB into a window in HDR10 or scRGB.
pub struct Encode {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    /// The texture the window's frame is drawn into, and its size.
    target: Option<(wgpu::TextureView, (u32, u32))>,
}

impl Encode {
    /// The pass for `choice`'s window; `None` for a window drawn into as it is (SDR, extended-range sRGB).
    pub fn new(device: &wgpu::Device, choice: &Choice) -> Option<Encode> {
        let pq = match choice.output {
            Output::Pq => true,
            Output::ScRgb => false,
            Output::Sdr | Output::Extended => return None,
        };
        let layout = gpu_util::layout(device, "hdr output", &[TEXTURE, UNIFORM]);
        let shader = gpu_util::shader(device, "hdr output", SHADER);
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "hdr output",
            &shader,
            ("vs_encode", "fs_encode"),
            &[&layout],
            &[Some(choice.format.into())],
            &[("PQ", f64::from(u8::from(pq)))],
        );
        let uniform = gpu_util::uniform_buffer(device, "hdr output", 16);
        Some(Encode { layout, pipeline, uniform, target: None })
    }

    /// The texture of `size` the window's frame is drawn into ([`HDR_FORMAT`]), made again when the size changes.
    pub fn target(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if self.target.as_ref().is_none_or(|(_, made)| *made != size) {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            self.target = Some((gpu_util::target(device, "hdr output frame", size, HDR_FORMAT, usage), size));
        }
        self.target.as_ref().expect("made above").0.clone()
    }

    /// Writes [`Encode::target`]'s frame into `window`, its 1 at `levels`' paper white.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        window: &wgpu::TextureView,
        levels: Levels,
    ) {
        let Some((frame, _)) = &self.target else { return };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&[levels.paper_white, 0.0, 0.0, 0.0]));
        let group = gpu_util::bind_group(
            device,
            "hdr output",
            &self.layout,
            &[wgpu::BindingResource::TextureView(frame), self.uniform.as_entire_binding()],
        );
        gpu_util::full_screen_pass(encoder, "hdr output", window, gpu_util::CLEAR, &self.pipeline, &[&group]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::{SurfaceColorSpace as Space, SurfaceColorSpaces as Spaces, TextureFormat::*};

    fn surface(formats: &[(wgpu::TextureFormat, Spaces)]) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats: formats.iter().map(|&(format, _)| format).collect(),
            format_capabilities: formats
                .iter()
                .map(|&(format, color_spaces)| wgpu::SurfaceFormatCapabilities { format, color_spaces })
                .collect(),
            ..Default::default()
        }
    }

    fn display(hdr: Option<bool>, headroom: bool) -> wgpu::DisplayHdrInfo {
        wgpu::DisplayHdrInfo {
            headroom: headroom.then(|| wgpu::DisplayHeadroom { current: Some(4.0), ..Default::default() }),
            coarse: Some(wgpu::DisplayCoarseRange { high_dynamic_range: hdr, ..Default::default() }),
            ..Default::default()
        }
    }

    fn chosen(choice: (Choice, Option<&str>)) -> (wgpu::TextureFormat, Space, Output, bool) {
        let (c, why) = choice;
        (c.format, c.color_space, c.output, why.is_some())
    }

    #[test]
    fn macos_takes_extended_srgb_and_follows_its_headroom() {
        let metal = surface(&[
            (Bgra8Unorm, Spaces::SRGB),
            (Rgba16Float, Spaces::SRGB | Spaces::EXTENDED_SRGB_LINEAR | Spaces::EXTENDED_SRGB),
            (Rgb10a2Unorm, Spaces::SRGB | Spaces::BT2100_PQ),
        ]);
        // An EDR display not reported as HDR (a MacBook Air's) still takes it.
        assert_eq!(
            chosen(choose(&metal, true, &display(Some(false), true))),
            (Rgba16Float, Space::ExtendedSrgb, Output::Extended, false)
        );
        assert_eq!(
            chosen(choose(&metal, false, &display(Some(true), true))),
            (Bgra8Unorm, Space::Auto, Output::Sdr, false)
        );
        assert_eq!(headroom(Output::Extended, &display(None, true), Levels { paper_white: 1.0, peak: 1.0 }), 4.0);
    }

    #[test]
    fn windows_takes_hdr10_when_its_hdr_is_on_and_says_so_when_off() {
        let dx12 = surface(&[
            (Bgra8Unorm, Spaces::SRGB),
            (Rgb10a2Unorm, Spaces::SRGB | Spaces::BT2100_PQ),
            (Rgba16Float, Spaces::EXTENDED_SRGB_LINEAR),
        ]);
        assert_eq!(
            chosen(choose(&dx12, true, &display(Some(true), false))),
            (Rgb10a2Unorm, Space::Bt2100Pq, Output::Pq, false)
        );
        assert_eq!(
            chosen(choose(&dx12, true, &display(Some(false), false))),
            (Bgra8Unorm, Space::Auto, Output::Sdr, true)
        );
        assert_eq!(
            chosen(choose(&dx12, false, &display(Some(true), false))),
            (Bgra8Unorm, Space::Auto, Output::Sdr, false)
        );
        let scrgb = surface(&[(Bgra8Unorm, Spaces::SRGB), (Rgba16Float, Spaces::EXTENDED_SRGB_LINEAR)]);
        assert_eq!(
            chosen(choose(&scrgb, true, &display(None, false))),
            (Rgba16Float, Space::ExtendedSrgbLinear, Output::ScRgb, false)
        );
    }

    #[test]
    fn linux_takes_hdr10_where_the_compositor_offers_it() {
        let wayland_hdr = surface(&[(Bgra8Unorm, Spaces::SRGB), (Rgb10a2Unorm, Spaces::SRGB | Spaces::BT2100_PQ)]);
        assert_eq!(
            chosen(choose(&wayland_hdr, true, &Default::default())),
            (Rgb10a2Unorm, Space::Bt2100Pq, Output::Pq, false)
        );
        let x11 = surface(&[(Bgra8UnormSrgb, Spaces::SRGB), (Bgra8Unorm, Spaces::SRGB)]);
        assert_eq!(chosen(choose(&x11, true, &Default::default())), (Bgra8Unorm, Space::Auto, Output::Sdr, true));
        // Extended-range sRGB without a reported headroom would show no highlights: HDR10 instead.
        let both = surface(&[(Bgra8Unorm, Spaces::SRGB), (Rgba16Float, Spaces::EXTENDED_SRGB | Spaces::BT2100_PQ)]);
        assert_eq!(chosen(choose(&both, true, &Default::default())), (Rgba16Float, Space::Bt2100Pq, Output::Pq, false));
    }

    #[test]
    fn levels_take_the_players_then_the_displays_then_hdr10s() {
        let reported = wgpu::DisplayHdrInfo {
            luminance: Some(wgpu::DisplayLuminance {
                max_nits: Some(600.0),
                sdr_white_nits: Some(240.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(Levels::of(&reported, None, None), Levels { paper_white: 240.0, peak: 600.0 });
        assert_eq!(Levels::of(&reported, Some(160.0), Some(1000.0)), Levels { paper_white: 160.0, peak: 1000.0 });
        assert_eq!(Levels::of(&Default::default(), None, None), Levels { paper_white: PAPER_WHITE, peak: PEAK });
        // A peak under the paper white leaves no headroom rather than less than none.
        let levels = Levels::of(&Default::default(), Some(400.0), Some(300.0));
        assert_eq!(headroom(Output::Pq, &Default::default(), levels), 1.0);
        assert_eq!(headroom(Output::Pq, &Default::default(), Levels { paper_white: 200.0, peak: 1000.0 }), 5.0);
    }

    /// What the pass writes for `output` from a frame of the coded value `coded` (grey) at `paper_white`; `None`
    /// without a GPU.
    fn encoded(output: Output, coded: f32, paper_white: f32) -> Option<[f32; 4]> {
        let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None)
            .inspect_err(|e| eprintln!("skipped: {e}"))
            .ok()?;
        let (device, queue) = (&gpu.device, &gpu.queue);
        // A float target reads the encoded values back unquantised.
        let choice = Choice { format: Rgba32Float, color_space: Space::Auto, output };
        let mut encode = Encode::new(device, &choice).expect("an encoded output");
        let size = (64, 1);
        let frame = encode.target(device, size);
        let window = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Rgba32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let grey = f64::from(coded);
        let clear = wgpu::LoadOp::Clear(wgpu::Color { r: grey, g: grey, b: grey, a: 1.0 });
        drop(gpu_util::colour_pass(&mut encoder, "frame", &frame, clear));
        let levels = Levels { paper_white, peak: PEAK };
        encode.draw(device, queue, &mut encoder, &window.create_view(&Default::default()), levels);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 64 * 16,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            window.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64 * 16), rows_per_image: None },
            },
            window.size(),
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let texels: Vec<[f32; 4]> = bytemuck::cast_slice(&buffer.slice(..).get_mapped_range().unwrap()).to_vec();
        Some(texels[0])
    }

    /// SMPTE ST 2084's curve, for comparison.
    fn pq(nits: f32) -> f32 {
        let y = (nits / 10000.0).powf(0.159_301_76);
        ((0.835_937_5 + 18.851_563 * y) / (1.0 + 18.6875 * y)).powf(78.84375)
    }

    #[test]
    fn hdr10_shows_the_paper_white_and_the_highlights_at_their_light() {
        // BT.2408: the paper white at 203 cd/m2 is 58% of PQ's signal.
        let Some(white) = encoded(Output::Pq, 1.0, 203.0) else { return };
        assert!(white[..3].iter().all(|&c| (c - 0.5806).abs() < 0.001), "{white:?}");
        assert_eq!(white[3], 1.0);
        // Four times the paper white (extended sRGB's 1.8248) at 812 cd/m2; black at PQ's black.
        let Some(bright) = encoded(Output::Pq, 1.8248, 203.0) else { return };
        assert!(bright[..3].iter().all(|&c| (c - pq(812.0)).abs() < 0.001), "{bright:?}");
        let Some(black) = encoded(Output::Pq, 0.0, 203.0) else { return };
        assert!(black[..3].iter().all(|&c| c < 1e-5), "{black:?}");
    }

    #[test]
    fn scrgb_shows_the_paper_white_at_its_light() {
        // scRGB's 1 is 80 cd/m2.
        let Some(white) = encoded(Output::ScRgb, 1.0, 240.0) else { return };
        assert!(white[..3].iter().all(|&c| (c - 3.0).abs() < 1e-3), "{white:?}");
        let Some(mid) = encoded(Output::ScRgb, 0.5, 80.0) else { return };
        assert!(mid[..3].iter().all(|&c| (c - 0.2140).abs() < 1e-3), "{mid:?}");
    }
}
