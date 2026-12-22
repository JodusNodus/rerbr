//! `--serve` in the window ([`crate::serve`]): the socket's commands run between frames, on the window's renderer and
//! free-fly camera.

use super::App;
use crate::args::Args;
use crate::screenshot::SIZE;
use crate::serve::{self, Done, Server, State, Target};
use rbr_formats::data::Data;
use std::time::Instant;

/// The socket, what its commands keep, and what a reload loads with.
pub(super) struct Hosted {
    pub server: Server,
    pub state: State,
    pub args: Args,
    pub data: Data,
}

impl App {
    /// Runs the commands that have come in. A reload or load blocks the window while it loads (the old stage stays
    /// until the new one is ready, so both are in memory for that time).
    pub(super) fn serve_poll(&mut self) {
        while let Some(request) = self.serve.as_ref().and_then(|hosted| hosted.server.try_next()) {
            let Some(hosted) = self.serve.as_mut() else { return };
            let running = &mut self.running;
            let mut fov = self.fov;
            let size = SIZE;
            let format = running.config.format;
            let mut target = Target {
                args: &hosted.args,
                renderer: &mut running.renderer,
                camera: &mut running.camera,
                fov: &mut fov,
                size,
                format,
                editor: self.edit.as_mut(),
            };
            let done = serve::handle(&mut target, &mut hosted.state, &request.command);
            self.fov = fov;
            match done {
                Done::Reply(reply) => request.answer(&reply),
                Done::Quit => {
                    request.answer(&serde_json::json!({"ok": true}));
                    self.exit = true;
                }
                Done::Reload(stage) => {
                    let previous = hosted.args.stage.clone();
                    hosted.args.stage = stage.or(previous.clone());
                    let started = Instant::now();
                    match serve::build(&hosted.args, &hosted.data, &running.gpu, format) {
                        Ok((scene, renderer)) => {
                            if previous != hosted.args.stage {
                                running.camera = serve::start(&hosted.args, &scene);
                            }
                            self.scene = scene;
                            running.renderer = renderer;
                            let ms = started.elapsed().as_secs_f64() * 1000.0;
                            hosted.state.loaded(ms);
                            request.answer(&serve::loaded(&hosted.args, ms));
                        }
                        Err(e) => {
                            hosted.args.stage = previous;
                            request.answer(&serve::error(e));
                        }
                    }
                }
            }
        }
    }
}
