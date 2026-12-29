//! `--screenshot`: one frame drawn offscreen into a PNG, after the `--frames` timings.

use crate::args::Args;
use crate::draw::{car_lens, choose_camera, demo_hint, draw_world, readout, start_camera, update_dials};
use crate::scene::Scene;
use crate::triple;
use glam::Mat4;
use rbr_counters::{Counts, Mark};
use rbr_recording::pose::CarPose;
use rbr_render::camera::Lens;
use rbr_render::hud::camera_page::{CameraPage, Fov};
use rbr_render::hud::ffb_page::FfbPage;
use rbr_render::hud::hud_page::{self, HudPage};
use rbr_render::hud::menu::Device;
use rbr_render::hud::pause::{self, Outcome, PauseMenu};
use rbr_render::hud::results::{self, ResultsMenu};
use rbr_render::hud::school;
use rbr_render::hud::sound_page::SoundPage;
use rbr_render::hud::stock::Stock;
use rbr_render::hud::{self as hud_overlay, Overlay};
use rbr_render::perf_log;
use rbr_render::playback::ChaseLook;
use rbr_render::renderer::{self, FrameStats, FrameView, Gpu, Renderer};
use rbr_render::triple::Screens;
use rbr_render::views::Shown;
use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::time::{Duration, Instant};

/// Window and screenshot size, pixels.
pub const SIZE: (u32, u32) = (1280, 720);

pub fn screenshot(scene: &mut Scene, args: &Args, path: &Path) -> Result<(), Box<dyn Error>> {
    let Args { camera, fov, enhance, frames, time, .. } = *args;
    let view = scene.cameras.start_view(args.view);
    let menu = match (&scene.live, &args.pause_menu) {
        (Some(live), Some(moves)) => {
            // The Force feedback page as with a wheel, once the drive said the car's surface.
            let ffb = live.hud.ffb_surface.map(|surface| FfbPage::of(&scene.ffb, surface));
            let fov = Fov { views: fov, chase: args.chase_fov };
            let camera = CameraPage::new(view, scene.cameras.nudges(), scene.cameras.cockpit(), fov);
            let hud = HudPage::new(scene.hud.parts, scene.hud.layout);
            let finished = live.splits.as_ref().is_some_and(|splits| splits.finished);
            let mut menu = PauseMenu::open(live.menu, finished, camera, ffb)
                .with_hud(hud)
                .with_sound(args.sound.then(|| SoundPage::new(args.volumes, args.spatial)))
                .with_drive(
                    &crate::loading::title(args),
                    live.hud.race.as_ref(),
                    live.hud_view().progress.map(|(along, _)| along),
                );
            if moves.iter().any(|&nav| matches!(menu.nav(nav), Some(Outcome::Chosen(_)))) {
                return Err("--pause-menu: the moves close the menu".into());
            }
            Some(menu)
        }
        _ => None,
    };
    // The HUD page's parts and layout, and the Camera page's view, nudges and fields of view, shown as the window shows
    // them (the file is not written).
    let sampled = menu.as_ref().and_then(PauseMenu::hud).copied();
    if let Some(page) = sampled {
        (scene.hud.parts, scene.hud.layout) = (page.parts, page.layout);
    }
    let page = menu.as_ref().and_then(PauseMenu::camera);
    let view = page.map_or(view, |page| page.view);
    let fov = page.map_or(fov, |page| page.fov.views);
    if let Some(page) = page {
        scene.cameras.set(page.view, page.nudges, page.cockpit);
        if let (Some(mounts), Some(playback)) = (&mut scene.mounts, &mut scene.playback) {
            scene.cameras.apply(mounts, playback);
            playback.chase_fov = page.fov.chase;
        }
    }
    let size = args.size.unwrap_or(SIZE);
    // The school demo playing: each `--at` payload stands for one step of wall time (7 ms), the first frame one
    // more; past the replay's end the brief shows.
    let brief = scene
        .live
        .as_ref()
        .is_some_and(|live| live.hud_model.view().school.is_some_and(|school| school.phase == school::Phase::Brief));
    let demo_t = (1 + args.at.unwrap_or(0) * args.at_periods) as f32 * rbr_recording::STEP_SECONDS;
    let demo = scene.school_demo.as_ref().and_then(|demo| {
        (brief && demo_t < demo.duration()).then(|| demo.pose(demo_t)).flatten().map(|pose| {
            (demo.ride(), CarPose { position: pose.position, orientation: pose.rotation, velocity: [0.0; 3] })
        })
    });
    if let Some(school_demo) = &scene.school_demo {
        match &demo {
            Some((ride, _)) => eprintln!(
                "screenshot: school {} at {demo_t:.2} s of {:.2} s, the hint shows",
                if *ride { "ride" } else { "demonstration" },
                school_demo.duration()
            ),
            None => eprintln!(
                "screenshot: past the school demo ({demo_t:.2} s, {})",
                if brief { "the brief shows" } else { "the lesson is driven" }
            ),
        }
    }
    let demo_ride = demo.as_ref().map(|(ride, _)| *ride);
    let instance = renderer::instance();
    let gpu = renderer::request_gpu(&instance, None)?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = scene.renderer(&gpu, format, enhance, args.render_scale, &mut |_| {});
    rbr_btb::phases::mark("renderer built");
    renderer.set_time(time);
    renderer.wait_for_grass();
    rbr_btb::phases::mark("grass field wait");
    let live = scene.live.as_ref().filter(|_| demo_ride.is_none());
    renderer.set_start_clock(live.and_then(|l| l.hud_model.view().start_clock));
    renderer.set_start_lamps(live.and_then(|l| l.hud.race.as_ref()));
    let shots = args.sequence.max(1);
    for shot in 0..shots {
        // A drive's frame at its time, with the car's velocity standing for the eye's (the rain's streaks) when the
        // camera rides with the car; a fly-by or `--camera` eye stands still.
        if let Some(playback) = &mut scene.playback {
            let (index, now, here) = (playback.index(), playback.time(), playback.position());
            playback.step(-1);
            let (then, there) = (playback.time(), playback.position());
            playback.step((index - playback.index()) as isize);
            if args.time == 0.0 {
                renderer.set_time(now as f32);
            }
            if now > then && args.flyby.is_none() && camera.is_none() {
                renderer.set_eye_velocity((here - there) / (now - then) as f32);
            }
        }
        let (shown, _) = choose_camera(scene, &mut renderer, view, None, page.is_some(), 0.0, args.look_back);
        let look = ChaseLook::default();
        let camera = match (args.flyby, &scene.playback) {
            (Some(offset), Some(playback)) => Some(playback.flyby(offset)),
            _ => camera,
        };
        // One screen's size: the image's, or a third of it holding a triple rig's three views side by side.
        let spanned = matches!(args.screens, Some(Screens::Triple(_)));
        let screen = triple::screen(size, spanned);
        // The school demo replaces the player's camera: the chase follows the demo car, the ride watches
        // from the cockpit (or the bonnet).
        let demo_lens = demo.as_ref().and_then(|(ride, car)| car_lens(scene, shown, Some((car, *ride)), look, fov));
        let lens = match (camera, demo_lens) {
            (Some(camera), _) => camera.lens(fov),
            (None, Some(lens)) => lens,
            (None, None) => lens(scene, shown, look, fov),
        };
        let (views, centre) = triple::views(&lens, args.screens.as_ref(), screen, args.screen_aspect);
        let view_projections: Vec<_> = views.iter().map(|&(view_projection, _)| view_projection).collect();
        let (view_projection, sky_view_projection) = views[centre];
        // The live drive's lamps on the car; the school demo draws the player's car at the replay's pose instead.
        if let (Some(playback), None) = (&mut scene.playback, &demo) {
            playback.reverse = scene.live.as_ref().is_some_and(|live| live.hud.car.driveline.gear == 0);
            if let Some(lamps) = scene.live.as_ref().and_then(|live| live.lamps) {
                playback.set_lamps(lamps);
            }
        }
        let demo_car = demo.as_ref().map(|(ride, car)| (car, *ride));
        draw_world(scene, &mut renderer, &view_projections, centre, shown, demo_car, false);
        if camera.is_some() {
            renderer.set_meter_mount(None, None);
        }
        update_dials(scene, &mut renderer, None);
        // The school demo shows no HUD of the player's car, only its hint.
        let readout = scene
            .playback
            .as_ref()
            .filter(|_| scene.hud.show && demo_ride.is_none())
            .map(|p| readout(p, scene.live.as_ref(), scene.ghost.as_ref().and_then(|g| g.gap()), scene.hud, None))
            .map(|r| if sampled.is_some() { hud_page::sample(r) } else { r });
        let mut overlay = Overlay::with_hud(&gpu.device, format, Box::new(Stock::default()));
        // The probes show a first frame's sky and shadows (as the window's load draws them).
        if shot == 0 && renderer.has_probes() {
            renderer.render_offscreen(screen, view_projection, sky_view_projection)?;
            rbr_btb::phases::mark("first frame");
            renderer.bake_probes();
            rbr_btb::phases::mark("bake: probes");
        }
        if frames > 0 && shot == 0 {
            time_frames(&gpu, &mut renderer, format, screen, (view_projection, sky_view_projection), args)?;
        }
        // The menu's own screen: a triple's centre screen, else the whole image (`Running::layout`).
        let region = args.screens.as_ref().filter(|_| spanned).map(|screens| triple::hud_region(screens, size));
        let menu_screen = hud_overlay::screen(region, size).0;
        let paint = |ctx: &egui::Context, hud: &mut dyn hud_overlay::Hud| {
            readout.iter().for_each(|r| hud_overlay::paint_readout(ctx, hud, r));
            menu.iter().for_each(|m| pause::paint(ctx, menu_screen, hud, m, Device::Keys));
            if menu.is_none() {
                if let Some(actions) = scene.live.as_ref().and_then(|live| ResultsMenu::open(live.menu)) {
                    results::paint(ctx, &actions, Device::Keys);
                }
            }
            if let Some(ride) = demo_ride {
                demo_hint(ctx, ride);
            }
        };
        let pixels = match &args.screens {
            None => {
                let frame_view = FrameView { views: &views, index: 0, first: true, at: None };
                let (stats, pixels) = renderer.render_offscreen_view(screen, frame_view, |encoder, target| {
                    overlay.draw_with(&gpu.device, &gpu.queue, encoder, target, screen, paint);
                })?;
                eprintln!("screenshot: {stats:?}");
                pixels
            }
            Some(screens) => match screens {
                // As the window draws the three: each into its place in one image, the centre first (it draws what
                // the views share), each submitted before the next, then the HUD over them.
                Screens::Triple(_) => {
                    let target = renderer.offscreen_target(size);
                    let view = target.create_view(&Default::default());
                    let encoder = || gpu.device.create_command_encoder(&Default::default());
                    let mut clear = encoder();
                    triple::clear(&mut clear, &view);
                    gpu.queue.submit([clear.finish()]);
                    for index in triple::order(views.len()) {
                        if let Some(drawn) = scene.particles.as_ref().filter(|_| index != centre) {
                            drawn.view(&mut renderer, views[index].0);
                        }
                        let (mut encoder, at) = (encoder(), Some(triple::spanned_at(index, screen, size.0)));
                        let frame_view = FrameView { views: &views, index, first: index == centre, at };
                        let stats = renderer.render_view(&mut encoder, &view, screen, frame_view);
                        if index == centre {
                            eprintln!("screenshot: {stats:?}");
                        }
                        gpu.queue.submit([encoder.finish()]);
                    }
                    let mut encoder = encoder();
                    overlay.set_region(Some(triple::hud_region(screens, size)));
                    overlay.draw_with(&gpu.device, &gpu.queue, &mut encoder, &view, size, paint);
                    renderer.read_back(encoder, &target)?
                }
                // As the window draws the one: the flat view offscreen, warped into the image, then the HUD over
                // it in the panel's middle.
                Screens::Curved(panel) => {
                    let panel = *panel;
                    let aspect = args.screen_aspect.unwrap_or(size.0 as f32 / size.1 as f32);
                    let max = gpu.adapter.limits().max_texture_dimension_2d;
                    let flat_size = rbr_render::curved::flat_size(&panel, aspect, lens.fov, size, max);
                    let flat = renderer.offscreen_target(flat_size);
                    let flat_view = flat.create_view(&Default::default());
                    let mut encoder = gpu.device.create_command_encoder(&Default::default());
                    let frame_view = FrameView { views: &views, index: 0, first: true, at: None };
                    let stats = renderer.render_view(&mut encoder, &flat_view, flat_size, frame_view);
                    eprintln!("screenshot: {stats:?}");
                    gpu.queue.submit([encoder.finish()]);
                    let target = renderer.offscreen_target(size);
                    let view = target.create_view(&Default::default());
                    let warp = rbr_render::curved::Warp::new(&gpu.device, format);
                    let params = rbr_render::curved::Params::of(&panel, aspect, lens.fov);
                    let mut encoder = gpu.device.create_command_encoder(&Default::default());
                    warp.draw(&gpu.device, &gpu.queue, &mut encoder, &flat_view, &view, &params);
                    gpu.queue.submit([encoder.finish()]);
                    let mut encoder = gpu.device.create_command_encoder(&Default::default());
                    overlay.set_region(Some(triple::hud_region(screens, size)));
                    overlay.draw_with(&gpu.device, &gpu.queue, &mut encoder, &view, size, paint);
                    renderer.read_back(encoder, &target)?
                }
            },
        };
        let path = match args.sequence {
            0 => path.to_path_buf(),
            _ => {
                path.with_file_name(format!("{}-{shot:03}.png", path.file_stem().unwrap_or_default().to_string_lossy()))
            }
        };
        rbr_btb::phases::mark("screenshot frame (draw + read back)");
        write_png(&path, size, &pixels)?;
        if let Some(chart) = &scene.chart {
            chart.write(&path, screen)?;
        }
        if args.light {
            renderer.light()?.write(&path)?;
        }
        // `--sequence`: the next frame is the drive's next, `--sequence-step` frames on.
        if let Some(playback) = &mut scene.playback {
            playback.step(args.sequence_step);
        }
    }
    Ok(())
}

/// `--frames` and `--profile`: times `frames` frames read back, drawn only, and with the GPU idle, then each stage's.
fn time_frames(
    gpu: &Gpu,
    renderer: &mut Renderer,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    (view_projection, sky_view_projection): (Mat4, Mat4),
    args: &Args,
) -> Result<(), Box<dyn Error>> {
    let (frames, profile) = (args.frames, args.profile);
    if perf_log::enabled() {
        crate::perf::begin(args, &gpu.adapter, size, size, "offscreen".into(), renderer);
    }
    // The first frame builds the reflection cube; time the steady ones after it.
    renderer.render_offscreen(size, view_projection, sky_view_projection)?;
    let start = Instant::now();
    for _ in 0..frames {
        renderer.render_offscreen(size, view_projection, sky_view_projection)?;
    }
    let mean = start.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    // As a window draws them: submitted back to back into one target, nothing read back.
    let view = timed_target(&gpu.device, format, size);
    let (drawn, encoding) =
        draw_only((&gpu.device, &gpu.queue), renderer, &view, size, (view_projection, sky_view_projection), frames)?;
    // The CPU's share alone: each frame recorded and encoded with the GPU idle, so that no wait for it counts.
    let mut idle = Duration::ZERO;
    let mut counts = Counts::default();
    for _ in 0..frames {
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        let counting = Mark::now();
        let encode = Instant::now();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.render(&mut encoder, &view, size, view_projection, sky_view_projection);
        let commands = encoder.finish();
        idle += encode.elapsed();
        counts += counting.elapsed();
        gpu.queue.submit([commands]);
    }
    let idle = idle.as_secs_f64() * 1000.0 / f64::from(frames);
    eprintln!(
        "frames: {frames}, {mean:.2} ms each read back, {drawn:.2} ms each drawn only ({encoding:.2} encoding, \
         {idle:.2} with the GPU idle)"
    );
    let per_frame = |n: u64| n / u64::from(frames);
    let cpu = if counts.instructions > 0 {
        format!("{} instructions, {} cycles, ", per_frame(counts.instructions), per_frame(counts.cycles))
    } else {
        String::new()
    };
    eprintln!(
        "  with the GPU idle, per frame: {cpu}{} allocations ({} bytes)",
        per_frame(counts.allocations),
        per_frame(counts.allocated)
    );
    if profile {
        renderer.enable_profiling();
        for _ in 0..frames {
            renderer.render_offscreen(size, view_projection, sky_view_projection)?;
        }
        for (stage, ms) in renderer.profile() {
            eprintln!("  {stage}: {ms:.2} ms");
        }
    }
    Ok(())
}

/// Milliseconds a frame, each GPU stage's, and the frame's counts.
pub type Timed = (f64, Vec<(&'static str, f64)>, FrameStats);

/// The camera's frame timed (`serve`'s `time`): `frames` submitted back to back as a window draws them, the
/// milliseconds each took, then as many each profiled: the stages' medians and the last frame's counts.
pub fn time_view(
    renderer: &mut Renderer,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    view: (Mat4, Mat4),
    frames: u32,
) -> Result<Timed, Box<dyn Error>> {
    let (device, queue) = renderer.gpu_pair();
    let (device, queue) = (device.clone(), queue.clone());
    let target = timed_target(&device, format, size);
    // The first frames stream the grass in and settle the histories.
    draw_only((&device, &queue), renderer, &target, size, view, frames)?;
    let (drawn, _) = draw_only((&device, &queue), renderer, &target, size, view, frames)?;
    renderer.enable_profiling();
    let mut stats = FrameStats::default();
    for _ in 0..frames {
        stats = renderer.render_offscreen(size, view.0, view.1)?.0;
    }
    Ok((drawn, renderer.end_profiling(), stats))
}

/// A target for timed frames, never read back.
fn timed_target(device: &wgpu::Device, format: wgpu::TextureFormat, (width, height): (u32, u32)) -> wgpu::TextureView {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("timed frames"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    target.create_view(&Default::default())
}

/// `frames` frames submitted back to back into `view` as a window draws them, nothing read back: the milliseconds each
/// took and the share of it spent recording and encoding. Feeds the performance log when it is on.
fn draw_only(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    renderer: &mut Renderer,
    view: &wgpu::TextureView,
    size: (u32, u32),
    (view_projection, sky_view_projection): (Mat4, Mat4),
    frames: u32,
) -> Result<(f64, f64), Box<dyn Error>> {
    let start = Instant::now();
    let mut encoding = Duration::ZERO;
    for _ in 0..frames {
        perf_log::frame();
        let encode = Instant::now();
        let mut span = perf_log::span("render");
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.render(&mut encoder, view, size, view_projection, sky_view_projection);
        let commands = encoder.finish();
        encoding += encode.elapsed();
        span.next("submit");
        queue.submit([commands]);
        span.next("GPU timing readback");
        renderer.end_frame();
    }
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let ms = |time: Duration| time.as_secs_f64() * 1000.0 / f64::from(frames);
    Ok((ms(start.elapsed()), ms(encoding)))
}

/// The view-projection and the sky's view-projection for the scene's camera at horizontal field of view `fov` and
/// `aspect`: the orbit camera when there is one, otherwise the stage start view.
pub fn view_projections(scene: &Scene, shown: Shown, look: ChaseLook, fov: f32, aspect: f32) -> (Mat4, Mat4) {
    let lens = lens(scene, shown, look, fov);
    (lens.view_projection(aspect), lens.sky_view_projection(aspect))
}

/// The scene's camera at horizontal field of view `fov` ([`view_projections`]).
fn lens(scene: &Scene, shown: Shown, look: ChaseLook, fov: f32) -> Lens {
    match (&scene.orbit, &scene.playback, &scene.mounts) {
        (Some(orbit), _, _) => orbit.lens(fov),
        (None, Some(playback), Some(mounts)) => shown.lens(playback, mounts, scene.actors.camera().2, look, fov),
        _ => start_camera(&scene.stage, scene.chase).lens(fov),
    }
}

/// Writes the colour without the alpha channel. The game's back buffer is `D3DFMT_X8R8G8B8` (the capture's
/// `CreateDevice`), so what the draws leave in alpha is never shown: opaque car draws write their texture's alpha,
/// which is 0 on COROLLA's number plates and showed as a black or white patch in the PNG.
fn write_png(path: &Path, (width, height): (u32, u32), rgba: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    encoder.write_header()?.write_image_data(&rgb)?;
    Ok(())
}
