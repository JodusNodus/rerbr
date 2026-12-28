//! The launcher's window: winit, wgpu and egui, and the page without a game.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

use crate::pages::Page;
use crate::settings::{load, read_settings};
use crate::sources::{self, List};
use crate::welcome::Welcome;
use crate::{data_folder, install};
use crate::{Form, Start};

/// Window sizes offered besides the monitor's modes, when they fit the monitor.
const COMMON_SIZES: [(u32, u32); 7] =
    [(3840, 2160), (2560, 1440), (1920, 1080), (1600, 900), (1280, 720), (1024, 768), (800, 600)];

impl Form {
    /// The window sizes: the monitor's modes and the common sizes that fit it, largest first, with the current one.
    fn set_monitor(&mut self, window: &Window) {
        // Wayland names no monitor for a window it hasn't shown yet: the first one listed instead.
        self.monitors = window.available_monitors().filter_map(|m| m.name()).collect();
        let Some(monitor) = window.current_monitor().or_else(|| window.available_monitors().next()) else {
            return;
        };
        let full = monitor.size();
        self.monitor = Some((full.width, full.height));
        let mut sizes: Vec<(u32, u32)> = monitor
            .video_modes()
            .map(|m| (m.size().width, m.size().height))
            .chain([(full.width, full.height)])
            .chain(COMMON_SIZES.into_iter().filter(|&(w, h)| w <= full.width && h <= full.height))
            .chain([self.display.size])
            .collect();
        sizes.sort_by_key(|&(w, h)| std::cmp::Reverse((w * h, w)));
        sizes.dedup();
        self.sizes = sizes;
    }

    /// Sets the starting quality preset from the graphics adapter's type when no Quality key was saved yet.
    pub fn apply_device_default(&mut self, device_type: wgpu::DeviceType) {
        if self.graphics_defaulted {
            self.graphics = crate::graphics_page::Quality::for_device(device_type).over(self.graphics);
            self.graphics_defaulted = false;
        }
    }
}

/// The window, its surface and egui's state and renderer.
struct Gfx {
    window: Arc<Window>,
    device_type: wgpu::DeviceType,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// `config` is not yet the surface's ([`rbr_render::present::configure`]).
    stale: bool,
    egui: egui_winit::State,
    renderer: egui_wgpu::Renderer,
}

impl Gfx {
    pub fn new(event_loop: &ActiveEventLoop) -> Result<Gfx, String> {
        let attributes = Window::default_attributes()
            .with_title(concat!("ReRBR ", env!("CARGO_PKG_VERSION")))
            .with_inner_size(LogicalSize::new(1280.0, 760.0))
            .with_min_inner_size(LogicalSize::new(crate::responsive::MIN_WINDOW.0, crate::responsive::MIN_WINDOW.1))
            .with_window_icon(rbr_render::icon::window_icon());
        #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
        let attributes = winit::platform::wayland::WindowAttributesExtWayland::with_name(
            attributes,
            rbr_render::icon::APP_ID,
            rbr_render::icon::APP_ID,
        );
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        let instance = rbr_render::renderer::instance();
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = futures_executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let device_type = adapter.get_info().device_type;
        let (device, queue) = futures_executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|e| e.to_string())?;
        let capabilities = surface.get_capabilities(&adapter);
        let format = rbr_render::present::surface_format(&capabilities.formats);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
            desired_maximum_frame_latency: 2,
        };
        let stale = !rbr_render::present::configure(&surface, &device, &config);
        let context = egui::Context::default();
        let egui = egui_winit::State::new(
            context.clone(),
            context.viewport_id(),
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        let renderer = egui_wgpu::Renderer::new(&device, format, Default::default());
        Ok(Gfx { window, device_type, surface, device, queue, config, stale, egui, renderer })
    }

    fn configure(&mut self) {
        self.stale = !rbr_render::present::configure(&self.surface, &self.device, &self.config);
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.configure();
    }

    /// Runs the form and draws it; returns when egui wants the next frame.
    fn redraw(&mut self, mut ui: impl FnMut(&egui::Context)) -> Duration {
        let input = self.egui.take_egui_input(&self.window);
        let context = self.egui.egui_ctx().clone();
        let mut output = context.run_pass(input, |ctx| ui(ctx));
        self.egui.handle_platform_output(&self.window, output.platform_output);
        let primitives = context.tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                self.renderer.update_texture(&self.device, &self.queue, id, &delta);
            }
        }
        let early = self.draw(&primitives, &screen);
        // After drawing, or when the frame was not drawn (egui checks that no delta is dropped unapplied).
        for id in output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }
        early.unwrap_or_else(|| {
            output.viewport_output.get(&context.viewport_id()).map_or(Duration::MAX, |v| v.repaint_delay)
        })
    }

    /// Draws `primitives` into the window; when the frame cannot be drawn, how soon to try again.
    fn draw(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        screen: &egui_wgpu::ScreenDescriptor,
    ) -> Option<Duration> {
        if self.stale {
            self.configure();
            if self.stale {
                return Some(Duration::ZERO);
            }
        }
        let frame = match rbr_render::present::acquire(&self.surface) {
            rbr_render::present::Acquired::Frame(frame) => frame,
            // Hidden: look again in a while rather than at once.
            rbr_render::present::Acquired::Hidden => return Some(Duration::from_millis(100)),
            rbr_render::present::Acquired::Failed => {
                self.configure();
                return Some(Duration::ZERO);
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut buffers = self.renderer.update_buffers(&self.device, &self.queue, &mut encoder, primitives, screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.render(&mut pass.forget_lifetime(), primitives, screen);
        }
        buffers.push(encoder.finish());
        self.queue.submit(buffers);
        self.queue.present(frame);
        None
    }
}

/// The window: the form, or without a game the first start's steps (`welcome`; at first offering the install found in
/// the usual places, and saying why a saved list did not load).
pub struct App {
    start: Start,
    form: Option<Form>,
    welcome: Welcome,
    /// The list was chosen on the first start's steps: the form opens on their last one.
    welcomed: bool,
    gfx: Option<Gfx>,
    /// Change… of the files' folder, and the move (`data_folder`).
    pub folder: data_folder::Chooser,
}

impl App {
    pub fn new(start: Start, mut form: Option<Form>) -> App {
        if let Some(form) = &mut form {
            form.log_missing_programs();
            // A player from before there were packs is shown them, once.
            if crate::official::catalogue::unseen(&App::player(&start)) {
                form.page = Page::News;
            } else {
                form.page = form.first_page();
                form.offer_cars();
            }
        }
        let list = List::load(&App::player(&start), &read_settings(&start.settings));
        // A saved list that does not load says why; at the first start, the usual install places' first with NGP.
        let error = match (&form, &list) {
            (None, Some(list)) => App::problem(list),
            _ => String::new(),
        };
        let found = list.is_none().then(install::detect).flatten();
        let welcome = Welcome::new(found, error);
        App { start, form, welcome, welcomed: false, gfx: None, folder: Default::default() }
    }

    fn player(start: &Start) -> PathBuf {
        start.settings.parent().unwrap_or(Path::new("")).to_path_buf()
    }

    /// Why the list's first folder does not load.
    fn problem(list: &List) -> String {
        let first = list.game_folders().first().map(|s| s.path.clone()).unwrap_or_default();
        sources::problem(&first).unwrap_or_else(|| {
            format!("ReRBR can't read the game in {}: import the disc, or add another folder.", first.display())
        })
    }

    /// The page without a game (`welcome`): the files' folder, then the first source; whether the list was saved, to
    /// load.
    fn choose_folder(&mut self, ctx: &egui::Context) -> bool {
        let player = App::player(&self.start);
        let list = self.welcome.ui(ctx, &player, &mut self.folder);
        self.folder.ui(ctx);
        let Some(list) = list else { return false };
        match list.write(&player) {
            Ok(()) => {
                self.welcomed = true;
                true
            }
            Err(e) => {
                self.welcome.error = e;
                false
            }
        }
    }

    /// `--screenshot` without a game (`error`): the page as it opens.
    pub fn screenshots(mut self, error: &str, dir: &Path) -> Result<(), String> {
        eprintln!("launcher: {error}");
        crate::capture::shot(&dir.join("first-start.png"), |ctx| _ = self.choose_folder(ctx))?;
        self.welcome.game = true;
        crate::capture::shot(&dir.join("first-start-game.png"), |ctx| _ = self.choose_folder(ctx))?;
        let found = if cfg!(windows) { r"C:\Games\Richard Burns Rally" } else { "/mnt/games/Richard Burns Rally" };
        self.welcome.found = Some(PathBuf::from(found));
        crate::capture::shot(&dir.join("first-start-found.png"), |ctx| _ = self.choose_folder(ctx))?;
        data_folder::screenshots(dir, &App::player(&self.start))
    }

    fn on_event(&mut self, gfx: &mut Gfx, event_loop: &ActiveEventLoop, event: WindowEvent) {
        // While a binding is being set, the keys go to it and not to egui (Enter would start, Space click).
        if let Some(form) = self.form.as_mut().filter(|f| f.controls.capturing()) {
            if let WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(key), state, .. },
                ..
            } = event
            {
                if state == ElementState::Pressed {
                    form.controls.key(&mut form.bindings, key);
                }
                gfx.window.request_redraw();
                return;
            }
        }
        let response = gfx.egui.on_window_event(&gfx.window, &event);
        match event {
            WindowEvent::CloseRequested => {
                if let Some(form) = &mut self.form {
                    form.save();
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => gfx.resize(size.width, size.height),
            WindowEvent::RedrawRequested => {
                let delay = if self.folder.covers() {
                    gfx.redraw(|ctx| self.folder.ui(ctx))
                } else if let Some(form) = &mut self.form {
                    let (folder, home) = (&mut self.folder, App::player(&self.start));
                    let delay = gfx.redraw(|ctx| {
                        form.ui(ctx);
                        if std::mem::take(&mut form.change_folder) {
                            folder.change(&home);
                        }
                        folder.ui(ctx);
                    });
                    form.menu_sound();
                    delay
                } else {
                    let mut saved = false;
                    let delay = gfx.redraw(|ctx| saved = self.choose_folder(ctx));
                    if saved {
                        self.load(&gfx.window, gfx.device_type);
                    }
                    delay
                };
                // A confirmed change: the form saved and closed (its work stopped) before the files move.
                if self.folder.ready() {
                    if let Some(mut form) = self.form.take() {
                        form.save();
                    }
                }
                match self.folder.step() {
                    data_folder::Step::Restart => {
                        if let Err(e) = data_folder::restart() {
                            eprintln!("launcher: {e}");
                        }
                        event_loop.exit();
                        return;
                    }
                    data_folder::Step::Reload => self.load(&gfx.window, gfx.device_type),
                    data_folder::Step::Stay => {}
                }
                // An update is in its place: the new launcher takes over.
                if let Some(form) = &mut self.form {
                    if let Some(launcher) = form.update.installed.take() {
                        form.save();
                        if let Err(e) = data_folder::start(&launcher) {
                            eprintln!("launcher: {e}");
                        }
                        event_loop.exit();
                        return;
                    }
                }
                // New content: the form is saved and loaded again (once the viewer has closed and a car download, which goes
                // with the form, has ended).
                let idle = |f: &Form| f.child.is_none() && f.adding_running().is_none();
                if let Some(form) = self.form.as_mut().filter(|f| f.reload && idle(f)) {
                    form.save();
                    self.load(&gfx.window, gfx.device_type);
                }
                if delay.is_zero() {
                    gfx.window.request_redraw();
                } else if let Some(at) = std::time::Instant::now().checked_add(delay) {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                }
                return;
            }
            _ => {}
        }
        if response.repaint {
            gfx.window.request_redraw();
        }
    }

    /// Loads the form from the settings file.
    pub fn load(&mut self, window: &Window, device_type: wgpu::DeviceType) {
        let settings = read_settings(&self.start.settings);
        // The Add's notice and toast, and the first start's picks, survive the reload that follows an NGP or a pack being
        // added.
        let kept =
            |f: &mut Form| (std::mem::take(&mut f.content.notice), f.content.toast.take(), f.picked_packs.take());
        let kept = self.form.as_mut().map(kept);
        match load(&self.start, settings) {
            Ok(mut form) => {
                form.apply_device_default(device_type);
                (form.content.notice, form.content.toast, form.picked_packs) = kept.unwrap_or_default();
                form.set_monitor(window);
                form.log_missing_programs();
                let first = |form: &Form| if self.welcomed { Page::Pick } else { form.first_page() };
                form.page = self.form.as_ref().map_or_else(|| first(&form), |f| f.page);
                self.welcomed = false;
                // The rally school is retail-only: a saved School page gives way disc-less.
                if form.no_install && form.page == Page::School {
                    form.page = form.first_page();
                }
                // The first start offers them itself.
                if !form.page.first_start() {
                    form.offer_cars();
                }
                self.form = Some(form);
                self.welcome.error.clear();
            }
            Err(e) => {
                eprintln!("launcher: {e}");
                self.form = None;
                self.welcome.error = List::load(&App::player(&self.start), &read_settings(&self.start.settings))
                    .map_or(e, |list| App::problem(&list));
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
        if winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(event_loop) {
            crate::content::drop::no_drop();
        }
        match Gfx::new(event_loop) {
            Ok(gfx) => {
                if let Some(form) = &mut self.form {
                    form.apply_device_default(gfx.device_type);
                    form.set_monitor(&gfx.window);
                }
                gfx.window.request_redraw();
                self.gfx = Some(gfx);
            }
            Err(e) => {
                eprintln!("launcher: {e}");
                event_loop.exit();
            }
        }
    }

    /// The window goes while the event loop's Wayland connection is open: egui's clipboard thread uses it as it ends.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.gfx = None;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // Out of `self` while it draws, so that the pages can load the form.
        let Some(mut gfx) = self.gfx.take() else {
            return;
        };
        self.on_event(&mut gfx, event_loop, event);
        self.gfx = Some(gfx);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let (ControlFlow::WaitUntil(at), Some(gfx)) = (event_loop.control_flow(), &self.gfx) {
            if std::time::Instant::now() >= at {
                event_loop.set_control_flow(ControlFlow::Wait);
                gfx.window.request_redraw();
            }
        }
    }
}
