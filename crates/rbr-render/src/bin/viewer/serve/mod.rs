//! `--serve SOCKET`: the viewer kept running on one stage, taking JSON-line commands on a Unix socket (`goto`, `camera`,
//! `shot`, `reload`, `load`, `state`, `quit`), headless (`--headless`) or in its window, so that a stage change is seen
//! in seconds without loading the stage again. `--watch` reloads when the stage's folder changes. Presentation only.
//!
//! One command per line in, one reply line out: `{"ok":true,...}` or `{"ok":false,"error":"..."}`.
//!
//! ```text
//! {"cmd":"goto","s":5100,"side":0,"height":1.2,"yaw":0,"pitch":0}   the driver's camera at stage s (as the review's)
//! {"cmd":"camera","eye":[x,y,z],"dir":[x,y,z],"fov":75}              any camera, viewer world
//! {"cmd":"shot","path":"/abs/x.png","settle":1,"size":[1280,720]}    the frame, after `settle` frames before it
//! {"cmd":"shot","path":"/abs/x.png","ui":true}                      the frame with the editor's panels over it
//! {"cmd":"shot","path":"/abs/x.rgb","settle":0,"keep":true}          the frame's raw RGB rows, uncompressed, as the
//!                                                                    next frame of a moving camera (fast)
//! {"cmd":"reload"}  {"cmd":"load","stage":"/abs/track-1_M"}          the stage again from disk, or another one
//! {"cmd":"state"}  {"cmd":"quit"}
//! ```
//!
//! With `--edit FILE` (headless or windowed) the editor's own commands work too ([`edit`]): `map` (the top-down
//! map as a PNG with a JSON sidecar), `objects` (what stands where, with the edits format's addressing), `edit`
//! (add, move, set, remove, undo, redo, save through the panel's `Doc`) and `where` (s to map position and back).

pub mod edit;

use crate::args::Args;
use crate::draw::start_camera;
use crate::edit::Editor;
use crate::review::line::{self, Line};
use crate::scene::{self, Scene};
use crate::screenshot::SIZE;
use rbr_formats::data::Data;
use rbr_render::camera::FreeFly;
use rbr_render::renderer::{self, FrameView, Gpu, Renderer};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// A command and where its reply goes (nowhere for the watcher's).
pub struct Request {
    pub command: Value,
    reply: Option<Sender<String>>,
}

impl Request {
    pub fn answer(self, reply: &Value) {
        match self.reply {
            Some(reply_to) => drop(reply_to.send(reply.to_string())),
            None if reply["ok"] == false => eprintln!("serve: {}", reply["error"]),
            None => eprintln!("serve: reloaded in {} ms", reply["ms"]),
        }
    }
}

/// The socket's requests, in order.
pub struct Server {
    requests: Receiver<Request>,
}

impl Server {
    /// Listens on `socket` (a stale file there is replaced) and, with `watch`, sends a reload when the files of that
    /// folder (and its parent's entries) have changed and held still for a moment.
    #[cfg(unix)]
    pub fn start(socket: &Path, watch: Option<PathBuf>) -> Result<Server, String> {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).map_err(|e| format!("--serve {}: {e}", socket.display()))?;
        let (send, requests) = channel::<Request>();
        let accepted = send.clone();
        std::thread::Builder::new()
            .name("serve".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let send = accepted.clone();
                    std::thread::spawn(move || {
                        let Ok(read) = stream.try_clone() else { return };
                        let mut write = stream;
                        for line in BufReader::new(read).lines().map_while(Result::ok) {
                            if line.trim().is_empty() {
                                continue;
                            }
                            let reply = match serde_json::from_str::<Value>(&line) {
                                Ok(command) => {
                                    let (reply, back) = channel();
                                    if send.send(Request { command, reply: Some(reply) }).is_err() {
                                        return;
                                    }
                                    back.recv().unwrap_or_else(|_| failed("the viewer closed"))
                                }
                                Err(e) => failed(&format!("not JSON: {e}")),
                            };
                            if writeln!(write, "{reply}").is_err() {
                                return;
                            }
                        }
                    });
                }
            })
            .map_err(|e| e.to_string())?;
        if let Some(folder) = watch {
            std::thread::Builder::new().name("watch".into()).spawn(move || watch_folder(&folder, &send)).ok();
        }
        Ok(Server { requests })
    }

    #[cfg(not(unix))]
    pub fn start(_: &Path, _: Option<PathBuf>) -> Result<Server, String> {
        Err("--serve needs a Unix socket".to_owned())
    }

    pub fn try_next(&self) -> Option<Request> {
        self.requests.try_recv().ok()
    }

    pub fn next(&self) -> Option<Request> {
        self.requests.recv().ok()
    }
}

fn failed(error: &str) -> String {
    json!({"ok": false, "error": error}).to_string()
}

/// The folder's files (names, sizes, times) and the folder's own identity and its parent's entries' times: a swap of
/// the whole folder changes the identity.
fn signature(folder: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(folder).ok()?;
    let mut text = format!("{}:{:?};", meta.ino(), meta.modified().ok());
    let mut files: Vec<_> = std::fs::read_dir(folder).ok()?.flatten().collect();
    files.sort_by_key(|f| f.file_name());
    for file in files {
        let m = file.metadata().ok()?;
        text += &format!("{:?}:{}:{:?};", file.file_name(), m.len(), m.modified().ok());
    }
    folder.join("driveline.ini").is_file().then_some(text)
}

/// Polls the folder twice a second and asks for a reload once what it holds has changed and stayed as it is for 1.5 s.
#[cfg(unix)]
fn watch_folder(folder: &Path, send: &Sender<Request>) {
    let mut loaded = signature(folder);
    let mut seen = loaded.clone();
    let mut still = 0;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let now = signature(folder);
        if now == seen {
            still += 1;
        } else {
            (seen, still) = (now, 0);
        }
        if still >= 3 && seen.is_some() && seen != loaded {
            loaded = seen.clone();
            let command = json!({"cmd": "reload"});
            if send.send(Request { command, reply: None }).is_err() {
                return;
            }
        }
    }
}

/// The folder a stage argument (`<folder>/track-1_M`) names.
pub fn stage_folder(args: &Args) -> Option<PathBuf> {
    Path::new(args.stage.as_deref()?).parent().filter(|p| p.is_dir()).map(Path::to_owned)
}

/// What the commands keep between them.
#[derive(Default)]
pub struct State {
    line: Option<Line>,
    /// Loads made, and the last one's milliseconds.
    loads: u32,
    load_ms: f64,
}

impl State {
    pub fn loaded(&mut self, ms: f64) {
        self.line = None;
        self.loads += 1;
        self.load_ms = ms;
    }
}

/// What the commands act on: the renderer and the camera of a headless server or of the window.
pub struct Target<'a> {
    pub args: &'a Args,
    pub renderer: &'a mut Renderer,
    pub camera: &'a mut FreeFly,
    /// Horizontal field of view, radians.
    pub fov: &'a mut f32,
    pub size: (u32, u32),
    pub format: wgpu::TextureFormat,
    /// The stage editor (`--edit FILE`): the `edit` command's `Doc`, and the `map` command's edits layer.
    pub editor: Option<&'a mut Editor>,
}

/// What the host does after a command.
pub enum Done {
    Reply(Value),
    /// Load the stage again (`Some`: another stage first), then reply with [`loaded`].
    Reload(Option<String>),
    Quit,
}

pub fn loaded(args: &Args, ms: f64) -> Value {
    json!({"ok": true, "ms": ms.round(), "stage": args.stage})
}

pub fn error(e: impl std::fmt::Display) -> Value {
    json!({"ok": false, "error": e.to_string()})
}

/// The load a reload or a `--serve` start does: the scene, its renderer, the first frame and the probes baked. Left at
/// the stage's own state (as a screenshot's).
pub fn build(args: &Args, data: &Data, gpu: &Gpu, format: wgpu::TextureFormat) -> Result<(Scene, Renderer), String> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut scene = scene::load(args, data, &mut |_| {})?;
        let mut renderer = scene.renderer(gpu, format, args.enhance, args.render_scale, &mut |_| {});
        renderer.set_time(args.time);
        renderer.wait_for_grass();
        crate::loading::warm_up(&mut scene, &mut renderer, args, gpu, format, args.size.unwrap_or(SIZE));
        renderer.bake_probes();
        Ok((scene, renderer))
    }));
    result.unwrap_or_else(|_| Err("the load panicked (see the messages above)".to_owned()))
}

/// The camera a freshly loaded scene starts with: `--camera`, else the stage's start.
pub fn start(args: &Args, scene: &Scene) -> FreeFly {
    args.camera.unwrap_or_else(|| start_camera(&scene.stage, scene.chase))
}

pub fn handle(target: &mut Target, state: &mut State, command: &Value) -> Done {
    let reply = match command["cmd"].as_str().unwrap_or("") {
        "goto" => goto(target, state, command),
        "camera" => camera(target, command),
        "shot" => shot(target, command),
        "map" => edit::map_cmd(target, command),
        "objects" => edit::objects_cmd(target, command),
        "where" => edit::where_cmd(target, command),
        "edit" => edit::edit_cmd(target, command),
        "state" => Ok(describe(target, state)),
        "reload" => return Done::Reload(None),
        "load" => match command["stage"].as_str() {
            Some(stage) => return Done::Reload(Some(stage.to_owned())),
            None => Err("load needs \"stage\"".to_owned()),
        },
        "quit" => return Done::Quit,
        other => Err(format!("unknown command {other:?}")),
    };
    Done::Reply(reply.unwrap_or_else(error))
}

fn number(command: &Value, key: &str) -> Option<f64> {
    command[key].as_f64()
}

fn vector(command: &Value, key: &str) -> Result<glam::Vec3, String> {
    let v: Vec<f32> = command[key]
        .as_array()
        .map_or_else(Vec::new, |a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect());
    match v[..] {
        [x, y, z] => Ok(glam::Vec3::new(x, y, z)),
        _ => Err(format!("{key} needs three numbers")),
    }
}

fn goto(target: &mut Target, state: &mut State, command: &Value) -> Result<Value, String> {
    if state.line.is_none() {
        let folder = stage_folder(target.args).ok_or("the stage has no folder (give <folder>/track-1_M)")?;
        state.line = Some(Line::load(&folder)?);
    }
    let line = state.line.as_ref().ok_or("no driveline")?;
    let s = number(command, "s").ok_or("goto needs \"s\"")?;
    let (first, last) = line.range();
    if !(first..=last).contains(&s) {
        return Err(format!("s {s} is off the driveline ({first:.0}..{last:.0})"));
    }
    let mut camera = line.pose(s);
    let degrees = |key| number(command, key).unwrap_or(0.0).to_radians() as f32;
    camera.yaw += degrees("yaw");
    camera.pitch += degrees("pitch");
    // `side` metres to the driver's right and `height` metres over the line, instead of the driver's 1.2.
    let flat = camera.right();
    camera.position +=
        glam::Vec3::new(flat.x, 0.0, flat.z).normalize_or_zero() * number(command, "side").unwrap_or(0.0) as f32;
    camera.position.y += (number(command, "height").unwrap_or(line::EYE) - line::EYE) as f32;
    *target.camera = camera;
    Ok(json!({"ok": true, "s": s, "camera": line::camera_string(&camera), "range": [first, last]}))
}

fn camera(target: &mut Target, command: &Value) -> Result<Value, String> {
    let (eye, dir) = (vector(command, "eye")?, vector(command, "dir")?);
    if dir.length() < 1e-6 {
        return Err("dir is zero".to_owned());
    }
    *target.camera = FreeFly::looking_along(eye, dir);
    if let Some(fov) = number(command, "fov") {
        if !(10.0..=150.0).contains(&fov) {
            return Err("fov needs 10 to 150 degrees".to_owned());
        }
        *target.fov = fov.to_radians() as f32;
    }
    Ok(json!({"ok": true, "camera": line::camera_string(target.camera)}))
}

/// The frame of the camera written to a PNG. The history is started over (the exposure set outright, as a first frame
/// does), then `settle` frames are drawn before the shot's, as a screenshot's first frame is.
fn shot(target: &mut Target, command: &Value) -> Result<Value, String> {
    let path = PathBuf::from(command["path"].as_str().ok_or("shot needs \"path\"")?);
    let settle = number(command, "settle").map_or(1, |n| n.clamp(0.0, 600.0) as u32);
    let size = match command["size"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>()) {
        Some(v) if v.len() == 2 && v.iter().all(|&n| (16..=8192).contains(&n)) => (v[0] as u32, v[1] as u32),
        Some(_) => return Err("size needs [width, height]".to_owned()),
        None => target.size,
    };
    let started = Instant::now();
    let renderer = &mut *target.renderer;
    // `"keep": true` is one frame of a moving camera (a caller asking frame after frame along a path): the histories,
    // the exposure and the cascades carry on from the frame before, as in the window, in place of a first frame's.
    let keep = command["keep"].as_bool().unwrap_or(false);
    if keep {
        renderer.next_still();
    } else {
        renderer.restart_frames();
    }
    let views = target.camera.lens(*target.fov).views(None, size.0 as f32 / size.1 as f32);
    for _ in 0..settle {
        renderer.render_offscreen(size, views[0].0, views[0].1).map_err(|e| format!("{e:?}"))?;
    }
    let frame = FrameView { views: &views, index: 0, first: true, at: None };
    // The edit mode's library models over the scene (their files load on first sight): the handles are
    // cloned first, as the render holds the renderer while the overlay closure draws.
    let (device, queue) = renderer.gpu_pair();
    let (device, queue, depth) = (device.clone(), queue.clone(), renderer.depth_view().clone());
    let (format, view_projection) = (target.format, views[0].0);
    let editor = target.editor.as_mut();
    let (_, pixels) = renderer
        .render_offscreen_view(size, frame, |encoder, view| {
            if let Some(edit) = editor {
                edit.draw_preview(crate::edit::preview::Draw {
                    device: &device,
                    queue: &queue,
                    encoder,
                    target: view,
                    depth: &depth,
                    format,
                    view_projection,
                    viewport: None,
                });
            }
        })
        .map_err(|e| format!("{e:?}"))?;
    // The window's next frame starts from its own camera again.
    if !keep {
        renderer.reset_history();
    }
    let pixels =
        if command["ui"].as_bool().unwrap_or(false) { ui_over(target, size, views[0].0, pixels)? } else { pixels };
    // A path ending `.rgb` takes the frame's RGB rows as they are: no PNG to compress, for a caller that reads many
    // frames a second (the PNG is most of a small shot's time).
    if path.extension().is_some_and(|e| e == "rgb") {
        std::fs::write(&path, to_rgb(&pixels, target.format)).map_err(|e| format!("{}: {e}", path.display()))?;
    } else {
        write_png(&path, size, &pixels, target.format)?;
    }
    Ok(json!({"ok": true, "path": path, "size": [size.0, size.1], "ms": started.elapsed().as_secs_f64() * 1000.0}))
}

/// The editor's panels and overlay over a `shot` frame (`shot ... "ui": true`), as the window draws them: the
/// UI pass renders into a cleared texture, then blends over the scene. Needs `--edit` (the 3D overlay's projection
/// comes from the shot's camera).
fn ui_over(
    target: &mut Target,
    size: (u32, u32),
    view_projection: glam::Mat4,
    scene: Vec<u8>,
) -> Result<Vec<u8>, String> {
    use rbr_render::hud::{Hud, Overlay, Readout};
    struct NoHud;
    impl Hud for NoHud {
        fn paint(&mut self, _ctx: &egui::Context, _readout: &Readout) {}
    }
    let Some(editor) = target.editor.as_mut() else {
        return Err("shot ui needs --edit".to_owned());
    };
    let lens = target.camera.lens(*target.fov);
    // The overlay's points, as the window passes them (the context scales by height over `REFERENCE_HEIGHT`).
    let points = glam::Vec2::new(size.0 as f32, size.1 as f32) * (rbr_render::hud::REFERENCE_HEIGHT / size.1 as f32);
    editor.set_view(view_projection, &lens, points);
    editor.clear_thumbs();
    let (device, queue) = target.renderer.gpu_pair();
    let mut overlay = Overlay::with_hud(device, target.format, Box::new(NoHud));
    let ui_target = target.renderer.offscreen_target(size);
    let view = ui_target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    // Transparent black under the panels (the HUD pass loads what is there).
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("ui clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            depth_slice: None,
        })],
        depth_stencil_attachment: None,
        ..Default::default()
    });
    overlay.draw_with(device, queue, &mut encoder, &view, size, |ctx, _| editor.paint(ctx));
    let ui = target.renderer.read_back(encoder, &ui_target).map_err(|e| format!("{e:?}"))?;
    // "Over": the UI's stored channels over the scene's (both read back in the target's order).
    let blended = scene
        .chunks_exact(4)
        .zip(ui.chunks_exact(4))
        .flat_map(|(bg, fg)| {
            let a = f32::from(fg[3]) / 255.0;
            let mix = |k: usize| (f32::from(fg[k]) * a + f32::from(bg[k]) * (1.0 - a)).round() as u8;
            [mix(0), mix(1), mix(2), 255]
        })
        .collect();
    Ok(blended)
}

fn describe(target: &Target, state: &State) -> Value {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mb = |key: &str| {
        let kb =
            status.lines().find_map(|l| l.strip_prefix(key)?.trim().strip_suffix("kB")?.trim().parse::<f64>().ok());
        kb.map(|kb| (kb / 1024.0).round())
    };
    json!({
        "ok": true,
        "stage": target.args.stage,
        "camera": line::camera_string(target.camera),
        "fov": target.fov.to_degrees(),
        "size": target.size,
        "loads": state.loads,
        "load_ms": state.load_ms.round(),
        "rss_mb": mb("VmRSS:"),
        "peak_mb": mb("VmHWM:"),
    })
}

/// An 8-bit RGB PNG of the frame's `rgba` pixels (in the order of `format`), its folder made.
pub(crate) fn write_png(
    path: &Path,
    (width, height): (u32, u32),
    rgba: &[u8],
    format: wgpu::TextureFormat,
) -> Result<(), String> {
    use wgpu::TextureFormat as F;
    let order = match format {
        F::Rgba8Unorm | F::Rgba8UnormSrgb => [0, 1, 2],
        F::Bgra8Unorm | F::Bgra8UnormSrgb => [2, 1, 0],
        other => return Err(format!("colour format {other:?} not saved")),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| order.map(|k| p[k])).collect();
    encoder.write_header().and_then(|mut w| w.write_image_data(&rgb)).map_err(|e| e.to_string())
}

/// A frame's RGBA pixels (in the order of `format`) as RGB rows, for the map's overlay.
pub(crate) fn to_rgb(rgba: &[u8], format: wgpu::TextureFormat) -> Vec<u8> {
    use wgpu::TextureFormat as F;
    let order = match format {
        F::Rgba8Unorm | F::Rgba8UnormSrgb => [0, 1, 2],
        _ => [2, 1, 0],
    };
    rgba.chunks_exact(4).flat_map(|p| order.map(|k| p[k])).collect()
}

/// RGB rows as an 8-bit PNG, its folder made (the map's overlay draws RGB already).
pub(crate) fn write_rgb_png(path: &Path, (width, height): (u32, u32), rgb: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(rgb)).map_err(|e| e.to_string())
}

/// The headless server: no window, the GPU alone, until `quit`.
pub fn run_headless(mut args: Args, data: Data) -> Result<(), String> {
    let socket = args.serve.clone().ok_or("--headless needs --serve")?;
    let instance = renderer::instance();
    // Kept to the process's end, as the window's is (the Vulkan loader's exit handlers).
    std::mem::forget(instance.clone());
    let gpu = renderer::request_gpu(&instance, None).map_err(|e| e.to_string())?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let size = args.size.unwrap_or(SIZE);
    let started = Instant::now();
    let (scene, renderer) = build(&args, &data, &gpu, format)?;
    let mut camera = start(&args, &scene);
    let mut fov = args.fov;
    let mut live = Some(renderer);
    drop(scene);
    let mut state = State::default();
    state.loaded(started.elapsed().as_secs_f64() * 1000.0);
    let watch = args.watch.then(|| stage_folder(&args)).flatten();
    let server = Server::start(&socket, watch)?;
    // The editor (`--edit FILE`) shares its Doc with the window's panel and the `edit` command.
    let mut editor = Editor::open(&args, &data)?;
    if editor.is_some() {
        eprintln!("serve: editing {}", args.edit.as_ref().unwrap().display());
    }
    eprintln!("serve: ready on {} ({} ms)", socket.display(), state.load_ms);
    while let Some(request) = server.next() {
        let done = match &mut live {
            Some(renderer) => {
                let mut target = Target {
                    args: &args,
                    renderer,
                    camera: &mut camera,
                    fov: &mut fov,
                    size,
                    format,
                    editor: editor.as_mut(),
                };
                handle(&mut target, &mut state, &request.command)
            }
            None => match request.command["cmd"].as_str() {
                Some("reload") => Done::Reload(None),
                Some("load") => Done::Reload(request.command["stage"].as_str().map(str::to_owned)),
                Some("quit") => Done::Quit,
                _ => Done::Reply(error("no stage is loaded: reload or load one")),
            },
        };
        match done {
            Done::Reply(reply) => request.answer(&reply),
            Done::Quit => {
                request.answer(&json!({"ok": true}));
                break;
            }
            Done::Reload(stage) => {
                let previous = args.stage.clone();
                args.stage = stage.or(previous.clone());
                // The old stage goes before the new one loads: one stage in memory at a time.
                live = None;
                let started = Instant::now();
                match build(&args, &data, &gpu, format) {
                    Ok((scene, renderer)) => {
                        camera = if previous != args.stage { start(&args, &scene) } else { camera };
                        live = Some(renderer);
                        state.loaded(started.elapsed().as_secs_f64() * 1000.0);
                        request.answer(&loaded(&args, state.load_ms));
                    }
                    Err(e) => request.answer(&error(e)),
                }
            }
        }
    }
    Ok(())
}
