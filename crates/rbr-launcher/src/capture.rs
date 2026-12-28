//! `--screenshot DIR`: draws the pages offscreen and writes them to PNGs, for reports.

use std::path::{Path, PathBuf};

use futures_executor::block_on;

use crate::car_browser::Collection as CarCollection;
use crate::pages::Page;
use crate::stage_browser::Collection;
use crate::{preview, Form};

const DEFAULT_SIZE: (u32, u32) = (1280, 760);

/// `--screenshot-size WxH`: the captures' size in place of [`DEFAULT_SIZE`] (the whole-page captures keep their height).
static SIZE_OVERRIDE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();

/// Sets the captures' size (`--screenshot-size`).
pub fn set_size(size: (u32, u32)) {
    _ = SIZE_OVERRIDE.set(size);
}

/// `--screenshot-only TEXT`: only the captures whose file name has TEXT in it are drawn.
static ONLY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Sets the captures to draw (`--screenshot-only`).
pub fn set_only(text: String) {
    _ = ONLY.set(text);
}

fn size() -> (u32, u32) {
    SIZE_OVERRIDE.get().copied().unwrap_or(DEFAULT_SIZE)
}

/// Draws the pages to `dir`, and with `rally_damage` (`--screenshot-damage`) the service park on that car.
pub fn pages(form: &mut Form, dir: &Path, rally_damage: Option<PathBuf>) -> Result<(), String> {
    // The pages change the selection as they are drawn (the Championship page sets the team's car): the file is
    // kept (`read_only`).
    // The previews are made on their own threads: the Drive page waits for them.
    // With an empty catalog (no-install with no content yet) there is no map: the pages draw their empty states.
    let map_opt = form.catalog.maps.get(form.map).cloned();
    let car = form.car().cloned();
    if let (Some(map), Some(car)) = (map_opt.as_ref(), car.as_ref()) {
        form.previews.wait_for(map, car, form.skins.choice(car), &form.game_root());
    }
    let pages = [
        (Page::Drive, "drive"),
        (Page::Circuit, "circuit"),
        (Page::School, "school"),
        (Page::Replays, "replays"),
        (Page::Times, "times"),
        (Page::Controls, "controls"),
        (Page::Display, "display"),
        (Page::Graphics, "graphics"),
        (Page::Hud, "hud"),
        (Page::Sound, "sound"),
        (Page::Settings, "settings"),
        (Page::Cars, "cars"),
        (Page::Stages, "stages"),
        (Page::Codrivers, "codrivers"),
        (Page::Import, "import"),
    ];
    for (page, name) in pages {
        // The rally school is retail-only: no School shot disc-less.
        if form.no_install && page == Page::School {
            continue;
        }
        form.page = page;
        if page == Page::Circuit {
            form.wait_for_scan(&egui::Context::default());
            let circuit = form.circuit.map.and_then(|n| form.catalog.map_index(n)).or(form.circuits().first().copied());
            if let (Some(index), Some(car)) = (circuit, &car) {
                form.previews.wait_for(
                    &form.catalog.maps[index].clone(),
                    car,
                    form.skins.choice(car),
                    &form.game_root(),
                );
            }
        }
        if page == Page::Cars {
            // Drawn once for its list, then the highlighted car's turntable waited for.
            let home = form.here();
            if let Some(k) = form.catalog.cars.iter().position(|c| !crate::car_skins::installed(&home, c).is_empty()) {
                form.cars_page.browser.show(k);
            }
            draw(|ctx| form.ui(ctx))?;
            if let (Some(map), Some(car)) =
                (map_opt.as_ref(), form.cars_page.browser.highlighted().and_then(|k| form.catalog.cars.get(k)).cloned())
            {
                form.previews.wait_for(map, &car, form.skins.choice(&car), &form.game_root());
            }
        }
        shot(&dir.join(format!("{name}.png")), |ctx| form.ui(ctx))?;
    }
    // The Controls page whole, its force feedback per car included.
    form.page = Page::Controls;
    shot_sized(&dir.join("controls-whole.png"), (1280, 1650), |ctx| form.ui(ctx))?;
    form.controls.gamepad.open = true;
    shot(&dir.join("controls-gamepad.png"), |ctx| form.ui(ctx))?;
    form.controls.gamepad.advanced = true;
    shot_sized(&dir.join("controls-gamepad-advanced.png"), (1280, 1150), |ctx| form.ui(ctx))?;
    form.controls.gamepad = Default::default();
    // The Display and Graphics pages whole.
    form.page = Page::Display;
    shot_sized(&dir.join("display-whole.png"), (1280, 1100), |ctx| form.ui(ctx))?;
    form.page = Page::Graphics;
    shot_sized(&dir.join("graphics-whole.png"), (1280, 1000), |ctx| form.ui(ctx))?;
    // The Settings page whole, its physics and telemetry included.
    form.page = Page::Settings;
    shot_sized(&dir.join("settings-whole.png"), (1280, 1000), |ctx| form.ui(ctx))?;
    // The Drive page with the Custom weather, its controls closed and open.
    let saved =
        (form.clouds, form.precipitation, form.fog, form.wetness, form.options.weather, form.weather_row.clone());
    for (name, adjust) in [("drive-weather-custom", false), ("drive-weather-adjust", true)] {
        form.page = Page::Drive;
        form.screenshot_custom_weather(adjust);
        if let Some(map) = map_opt.as_ref() {
            fresh_previews(form, map, car.as_ref());
        }
        shot(&dir.join(format!("{name}.png")), |ctx| form.ui(ctx))?;
    }
    (form.clouds, form.precipitation, form.fog, form.wetness, form.options.weather, form.weather_row) = saved;
    form.weather_adjust = false;
    // Settings with the NGP download's confirmation, and Get more with gvrc.de's car list open (from a fixed list).
    form.page = Page::Settings;
    form.downloads.screenshot();
    crate::official::gallery::screenshot();
    shot(&dir.join("settings-downloads.png"), |ctx| form.ui(ctx))?;
    form.open_get_more(crate::get_page::GetMore::Cars);
    shot_sized(&dir.join("get-more-cars.png"), (1280, 1000), |ctx| form.ui(ctx))?;
    for (what, name) in [
        (crate::get_page::GetMore::Skins, "skins"),
        (crate::get_page::GetMore::Stages, "stages"),
        (crate::get_page::GetMore::Codrivers, "codrivers"),
    ] {
        form.open_get_more(what);
        shot(&dir.join(format!("get-more-{name}.png")), |ctx| form.ui(ctx))?;
    }
    form.get_more = None;
    form.downloads = Default::default();
    // The DiRT Rally picker, from a fixed listing, over Import.
    form.page = Page::Import;
    form.dirt.screenshot();
    shot_sized(&dir.join("import-dirt-picker.png"), (1280, 1000), |ctx| form.ui(ctx))?;
    form.dirt = Default::default();
    // Import with a last import, and the same result as a toast over Cars.
    {
        use crate::content::{Goto, Outcome};
        let ok = |what: &str, kind, place: &str, goto| Outcome::added("x", kind, what, place, goto);
        let outcomes = vec![
            ok("Autio I Gravel", "BTB stage", "it's in Stages", Goto::Stage("Autio I Gravel".into())),
            ok("Janne Laahanen V3", "co-driver", "pick it in Co-drivers", Goto::Codrivers),
            Outcome::failed("Setup.exe", "not supported", crate::content::source::refused::INSTALLER),
        ];
        form.content.notice = outcomes.clone();
        form.page = Page::Import;
        shot(&dir.join("import-last.png"), |ctx| form.ui(ctx))?;
        form.page = Page::Cars;
        form.content.toast =
            Some(crate::content::Toast { lines: outcomes.iter().map(|o| (o.ok(), o.line())).collect(), import: true });
        shot(&dir.join("import-toast.png"), |ctx| form.ui(ctx))?;
        form.content.toast = None;
        form.content.notice.clear();
    }
    // The newer release's popup.
    for (name, mut updater) in crate::update::Updater::screenshots() {
        shot(&dir.join(format!("{name}.png")), |ctx| {
            form.ui(ctx);
            updater.screenshot(ctx);
        })?;
    }
    // The Drive page with the car list open on the selection.
    form.page = Page::Drive;
    if let Some(map) = map_opt.as_ref() {
        fresh_previews(form, map, car.as_ref());
    }
    if form.favourite_cars.is_empty() {
        let startable = form.catalog.cars.iter().filter(|c| c.unavailable().is_none());
        form.favourite_cars = startable.map(|c| c.name.clone()).step_by(9).take(3).collect();
    }
    let classes = ["cars", "favourites"];
    for (name, collection) in classes.into_iter().zip([CarCollection::All, CarCollection::Favourites]) {
        if let Some(map) = map_opt.as_ref() {
            fresh_previews(form, map, car.as_ref());
        }
        form.car_browser.open = false;
        shot(&dir.join(format!("drive-{name}.png")), |ctx| form.screenshot_cars(ctx, collection.clone()))?;
    }
    form.car_browser.open = false;
    // The Drive page with some stars, then the stage browser on them and on the country of the selection.
    if form.favourite_maps.is_empty() {
        let startable = (form.catalog.maps.iter()).filter(|m| form.catalog.availability(&form.season, m).is_ok());
        let mut numbers: Vec<u32> = startable.map(|m| m.number).step_by(7).take(4).collect();
        if let Some(map) = map_opt.as_ref() {
            numbers.push(map.number);
        }
        form.favourite_maps = numbers;
    }
    if let Some(map) = map_opt.as_ref() {
        fresh_previews(form, map, car.as_ref());
    }
    shot(&dir.join("drive-stars.png"), |ctx| form.ui(ctx))?;
    let country = form.stage_browser.row(form.map).map(|r| r.country.clone());
    for (name, collection) in
        [("favourites", Collection::Favourites), ("country", Collection::Country(country.flatten()))]
    {
        if let Some(map) = map_opt.as_ref() {
            fresh_previews(form, map, car.as_ref());
        }
        form.stage_browser.open = false;
        shot(&dir.join(format!("drive-stages-{name}.png")), |ctx| form.screenshot_stages(ctx, collection.clone()))?;
    }
    form.stage_browser.open = false;
    // The circuit browser, when there are circuits.
    if let Some(&index) = form.circuits().first() {
        form.page = Page::Circuit;
        form.wait_for_scan(&egui::Context::default());
        fresh_previews(form, &form.catalog.maps[index].clone(), car.as_ref());
        let position = form.circuit_browser.position(form.catalog.maps[index].number).unwrap_or(0);
        form.circuit_browser.open_for(crate::car_browser::Target::Circuit, position, &form.favourite_maps);
        shot(&dir.join("circuit-browser.png"), |ctx| form.ui(ctx))?;
        form.circuit_browser.open = false;
    }
    form.page = Page::Setup;
    for (n, area) in rbr_gameplay::setup::Area::ALL.into_iter().enumerate() {
        form.setup.show_area(area);
        shot(&dir.join(format!("setup-{n}.png")), |ctx| form.ui(ctx))?;
    }
    // The areas again with some values stepped away from the comparison's.
    form.setup.screenshot_changes();
    for (n, area) in rbr_gameplay::setup::Area::ALL.into_iter().enumerate() {
        form.setup.show_area(area);
        shot(&dir.join(format!("setup-changed-{n}.png")), |ctx| form.ui(ctx))?;
    }
    // The Physical profile's setup page: the car's values by core path, then with some stepped.
    {
        let ngp = form.physics;
        form.physics = crate::physics::PhysicsProfile::Physical;
        form.page = Page::Setup;
        // Drawn once for the page to take the car, then its figures waited for.
        draw(|ctx| form.ui(ctx))?;
        form.setup.physical_wait_figures();
        shot(&dir.join("setup-physical.png"), |ctx| form.ui(ctx))?;
        for (path, direction) in [
            ("corners.LF.spring_rate", 1),
            ("corners.RF.spring_rate", 1),
            ("axles.front.anti_roll_bar", -1),
            ("corners.LF.spring_free_strut_length", 1),
            ("corners.RF.spring_free_strut_length", 1),
            ("driveline.final_drive", 1),
            ("axles.front.static_camber_deg", -1),
            ("axles.front.static_toe_deg", 1),
            ("suspension.LF.axle_inclination", -1),
            ("suspension.LF.tie_rod_length", 1),
        ] {
            for _ in 0..3 {
                form.setup.physical_step(path, direction).ok();
            }
        }
        form.setup.physical_wait_figures();
        shot(&dir.join("setup-physical-changed.png"), |ctx| form.ui(ctx))?;
        form.physics = ngp;
    }
    // The Championship tab: the presets, the builder and an event's turns (with the damage file's car in its service).
    crate::championship_page::shots(form, dir, rally_damage.as_deref())?;
    // The first start's last two steps, as they open after the first two.
    form.page = Page::Pick;
    shot(&dir.join("first-start-pick.png"), |ctx| form.ui(ctx))?;
    form.page = Page::News;
    shot(&dir.join("packs-news.png"), |ctx| form.ui(ctx))?;
    form.page = Page::Welcome;
    shot(&dir.join("first-start-ready.png"), |ctx| form.ui(ctx))?;
    crate::data_folder::screenshots(dir, &form.here())
}

/// New previews of `map` and `car`, waited for: each capture has its own textures.
fn fresh_previews(form: &mut Form, map: &crate::catalog::Map, car: Option<&crate::catalog::Car>) {
    form.previews = preview::Previews::new(form.data.clone());
    if let Some(car) = car {
        form.previews.wait_for(map, car, form.skins.choice(car), &form.game_root());
    }
}

/// Draws `ui` to the PNG `path`.
pub fn shot(path: &Path, ui: impl FnMut(&egui::Context)) -> Result<(), String> {
    shot_sized(path, size(), ui)
}

/// [`shot`] at `size` (a page taller than the capture's, whole), as wide as the capture.
pub(crate) fn shot_sized(path: &Path, size: (u32, u32), ui: impl FnMut(&egui::Context)) -> Result<(), String> {
    if ONLY.get().is_some_and(|only| !path.to_string_lossy().contains(only.as_str())) {
        return Ok(());
    }
    let size = (self::size().0, size.1);
    let (rgba, overflows) = render(size, ui, &[])?;
    write_png_sized(path, size, &rgba)?;
    // Content wider than its space (`responsive::check`): fix the page until none is reported at the sizes it
    // should work at (`responsive::MIN_WINDOW` up).
    for excess in overflows {
        eprintln!("launcher: OVERFLOW {excess:.0} px in {}", path.display());
    }
    eprintln!("launcher: wrote {}", path.display());
    Ok(())
}

/// Draws `ui` into an RGBA image of the capture's size: a few passes, so the layout settles, and the last one drawn.
pub fn draw(ui: impl FnMut(&egui::Context)) -> Result<Vec<u8>, String> {
    draw_sized(size(), ui, &[])
}

/// [`draw`] with `clicks` as a move, a press and a release on their own first passes (test screenshots of open
/// menus).
#[cfg(test)]
pub fn draw_clicking(ui: impl FnMut(&egui::Context), clicks: &[egui::Pos2]) -> Result<Vec<u8>, String> {
    draw_sized(size(), ui, clicks)
}

/// [`draw`] at `size`.
fn draw_sized(size: (u32, u32), ui: impl FnMut(&egui::Context), clicks: &[egui::Pos2]) -> Result<Vec<u8>, String> {
    render(size, ui, clicks).map(|(rgba, _)| rgba)
}

/// [`draw_sized`] and the overflows of its last pass (`responsive::take_overflows`).
fn render(
    (width, height): (u32, u32),
    mut ui: impl FnMut(&egui::Context),
    clicks: &[egui::Pos2],
) -> Result<(Vec<u8>, Vec<f32>), String> {
    let instance = rbr_render::renderer::instance();
    let adapter = block_on(instance.request_adapter(&Default::default())).map_err(|e| e.to_string())?;
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(|e| e.to_string())?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let context = egui::Context::default();
    let mut renderer = egui_wgpu::Renderer::new(&device, format, Default::default());
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point: 1.0 };
    // Time moves a second a pass, so fades (a modal's) are done in the last. A click is a move, a press and a
    // release on their own passes without a clock: with the clock running the menu under test stays shut.
    let input = |pass: f64| {
        let mut input = egui::RawInput {
            time: if clicks.is_empty() || pass >= 3.0 { Some(pass) } else { None },
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32))),
            ..Default::default()
        };
        if !clicks.is_empty() && pass < 3.0 {
            for at in clicks {
                input.events.push(egui::Event::PointerMoved(*at));
                if pass > 0.0 {
                    input.events.push(egui::Event::PointerButton {
                        pos: *at,
                        button: egui::PointerButton::Primary,
                        pressed: pass == 1.0,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
        }
        input
    };
    let mut output = context.run_pass(input(0.0), &mut ui);
    for pass in 1..=4 {
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(&device, &queue, *id, delta);
            }
        }
        // Applied (egui checks that none are dropped unapplied).
        output.textures_delta.clear();
        if pass < 4 {
            crate::responsive::take_overflows(&context);
            output = context.run_pass(input(f64::from(pass)), &mut ui);
        }
    }
    let primitives = context.tessellate(output.shapes, output.pixels_per_point);
    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut buffers = renderer.update_buffers(&device, &queue, &mut encoder, &primitives, &screen);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("egui"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        renderer.render(&mut pass.forget_lifetime(), &primitives, &screen);
    }
    let row = (4 * width).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot readback"),
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
        },
        extent,
    );
    buffers.push(encoder.finish());
    queue.submit(buffers);
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    let mapped = readback.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
    let rgba = mapped.chunks(row as usize).flat_map(|r| &r[..4 * width as usize]).copied().collect();
    let mut overflows = crate::responsive::take_overflows(&context);
    overflows.extend(crate::responsive::scan(&context));
    Ok((rgba, overflows))
}

/// Writes `rgba` (the capture's size) to `path`, making its folder first.
#[cfg(test)]
pub fn write_png(path: &Path, rgba: &[u8]) -> Result<(), String> {
    write_png_sized(path, size(), rgba)
}

fn write_png_sized(path: &Path, (width, height): (u32, u32), rgba: &[u8]) -> Result<(), String> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| format!("{}: {e}", path.display()))?;
    rbr_render::upscale::write_png(path, width, height, rgba).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_makes_its_folder() {
        let root = crate::test_dir("capture-folder");
        let path = root.join("new").join("page.png");
        write_png(&path, &vec![0; (4 * size().0 * size().1) as usize]).unwrap();
        assert!(path.is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
