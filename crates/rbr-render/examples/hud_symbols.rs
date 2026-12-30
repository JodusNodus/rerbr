//! Draws HUD states that a live drive does not reach: `hud_symbols <out-dir>` writes `symbols.png`, every pace-note
//! symbol (`rbr_render::hud::pace`) with its label and tag, `custom-symbols.png`, the custom co-driver's plugin-only
//! symbols, and `countdown-<n>.png`, the countdown calls for typed race clocks (a live boot starts the car running,
//! without the countdown). `launch-{off,armed,active}.png` shows the dial during the countdown, at the shift light.
//! Drawn over the stage with an identity camera (`RBR_DATA`).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use egui::{Align2, Color32, FontId, Pos2, Rect, Vec2};
use glam::Mat4;
use rbr_formats::data::Data;
use rbr_recording::car::Launch;
use rbr_render::hud::model::HudView;
use rbr_render::hud::{pace, stock, Overlay, Readout};
use rbr_render::live::RaceHud;
use rbr_render::renderer::{self, Renderer};
use rbr_render::stage::{self, Selection};

const SIZE: (u32, u32) = (1280, 720);

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("output directory required")?);
    fs::create_dir_all(&out)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = renderer::request_gpu(&instance, None)?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut overlay = Overlay::new(&gpu.device, format);
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let stage = stage::load(&data.install().join("Maps"), "track-54_E", Selection::default())?;
    let mut renderer = Renderer::new(&gpu, format, &stage, Default::default());

    let tags: Vec<u32> = (0..33).filter(|&t| pace::symbol(t).is_some()).collect();
    let pixels = render(&mut renderer, |encoder, view| {
        overlay.draw_with(&gpu.device, &gpu.queue, encoder, view, SIZE, |ctx, _| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for (k, &tag) in tags.iter().enumerate() {
                let symbol = pace::symbol(tag).unwrap();
                let cell = Pos2::new(20.0 + 140.0 * (k % 9) as f32, 20.0 + 150.0 * (k / 9) as f32);
                let panel = Rect::from_min_size(cell, Vec2::new(120.0, 124.0));
                painter.rect_filled(panel, 8.0, Color32::from_black_alpha(150));
                let rect = Rect::from_center_size(Pos2::new(panel.center().x, cell.y + 44.0), stock::pace::SIZE);
                stock::pace::paint(&painter, rect, &symbol, 1.0);
                let label = format!("{} ({tag})", pace::label(&symbol));
                let at = Pos2::new(panel.center().x, rect.max.y + 4.0);
                painter.text(at, Align2::CENTER_TOP, label, FontId::proportional(13.0), Color32::from_gray(235));
            }
        })
    })?;
    write(&out.join("symbols.png"), &pixels)?;

    // The custom co-driver's plugin-only symbols (`pace::custom_symbol`): the water and the game's
    // crest for an extended id's stand-in (OVERCREST_NOLINK, 2269).
    use rbr_formats::pacenote::notes::{id, Note};
    let custom: Vec<Note> = [id::CAUTION_WATER]
        .map(|kind| Note { kind, flags: 0, distance: 0.0 })
        .into_iter()
        .chain([Note { kind: 16, flags: 2269 << 19 | 0x4000, distance: 0.0 }])
        .collect();
    let pixels = render(&mut renderer, |encoder, view| {
        overlay.draw_with(&gpu.device, &gpu.queue, encoder, view, SIZE, |ctx, _| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for (k, note) in custom.iter().enumerate() {
                let symbol = pace::custom_symbol(note).unwrap();
                let cell = Pos2::new(20.0 + 140.0 * (k % 9) as f32, 20.0 + 150.0 * (k / 9) as f32);
                let panel = Rect::from_min_size(cell, Vec2::new(120.0, 124.0));
                painter.rect_filled(panel, 8.0, Color32::from_black_alpha(150));
                let rect = Rect::from_center_size(Pos2::new(panel.center().x, cell.y + 44.0), stock::pace::SIZE);
                stock::pace::paint(&painter, rect, &symbol, 1.0);
                let label = format!("{} ({:#x})", pace::label(&symbol), note.id());
                let at = Pos2::new(panel.center().x, rect.max.y + 4.0);
                painter.text(at, Align2::CENTER_TOP, label, FontId::proportional(13.0), Color32::from_gray(235));
            }
        })
    })?;
    write(&out.join("custom-symbols.png"), &pixels)?;

    let mut capture = |name: &str, readout: Readout| -> Result<(), Box<dyn Error>> {
        let pixels = render(&mut renderer, |encoder, view| {
            overlay.draw(&gpu.device, &gpu.queue, encoder, view, SIZE, &readout)
        })?;
        write(&out.join(format!("{name}.png")), &pixels)
    };
    // Before the calls, each digit, and GO (the game's countdown starts at 7 s; the clock starts at GO).
    let clocks = [
        ("ready", RaceHud { countdown: 5.0, ..Default::default() }),
        ("3", RaceHud { countdown: 2.5, ..Default::default() }),
        ("2", RaceHud { countdown: 1.5, ..Default::default() }),
        ("1", RaceHud { countdown: 0.5, ..Default::default() }),
        ("go", RaceHud { time: 0.5, countdown: -0.5, running: true, ..Default::default() }),
    ];
    for (name, race) in clocks {
        let readout = Readout {
            time: 0.0,
            speed: 0.0,
            mph: false,
            fps: None,
            gear: Some("1".into()),
            rpm: Some(1000.0),
            throttle: 0.0,
            brake: 0.0,
            handbrake: 1.0,
            clutch: 0.0,
            steering: 0.0,
            race: Some(race),
            splits: None,
            state: HudView::default(),
            ..Default::default()
        };
        capture(&format!("countdown-{name}"), readout)?;
    }
    for (name, launch) in [("off", Launch::Off), ("armed", Launch::Armed), ("active", Launch::Active)] {
        let readout = Readout {
            gear: Some("1".into()),
            rpm: Some(6100.0),
            throttle: 1.0,
            clutch: 1.0,
            handbrake: 1.0,
            race: Some(RaceHud { countdown: 1.5, ..Default::default() }),
            state: HudView { launch, boost: Some(125_000.0), water: Some(92.0), ..Default::default() },
            ..Default::default()
        };
        capture(&format!("launch-{name}"), readout)?;
    }
    Ok(())
}

fn render(
    renderer: &mut Renderer,
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(renderer.render_offscreen_with(SIZE, Mat4::IDENTITY, Mat4::IDENTITY, draw)?.1)
}

fn write(path: &Path, pixels: &[u8]) -> Result<(), Box<dyn Error>> {
    rbr_render::upscale::write_png(path, SIZE.0, SIZE.1, pixels)
}
