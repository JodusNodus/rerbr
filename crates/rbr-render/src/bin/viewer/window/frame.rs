//! Each frame of the drive or the free-fly camera ([`App::frame`]).

use super::feed::Feed;
use super::input::{movement, select_gear};
use crate::draw::{self, car_lens, choose_camera, demo_hint, draw_world, readout, take_live, update_dials};
use crate::shown::{self, Feedback};
use crate::triple;
use rbr_input::bindings::{self, Action};
use rbr_input::controls;
use rbr_input::nav::Nav;
use rbr_input::shifter;
use rbr_lang::t;
use rbr_recording::pose::CarPose;
use rbr_render::hud::hud_page;
use rbr_render::hud::menu::Device;
use rbr_render::hud::pause;
use rbr_render::hud::results::{self as result_actions};
use rbr_render::hud::school;
use rbr_render::hud::{self as hud_overlay};
use rbr_render::perf_log;
use rbr_render::present::Acquired;
use rbr_render::renderer::FrameView;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

use super::{App, DemoPlay, FAST_FACTOR, HIDDEN_FRAME, MAX_FRAME_SECONDS, NOTICE_SECONDS, WALK_SPEED, ZOOM_RATE};

impl App {
    /// Whether the lesson stands on the brief (the SCH1 record's brief state, the countdown waiting for the
    /// confirm): the school demo plays then.
    fn school_brief(&self) -> bool {
        self.scene
            .live
            .as_ref()
            .is_some_and(|live| live.hud_model.view().school.is_some_and(|school| school.phase == school::Phase::Brief))
    }

    /// Plays the school demo on while the brief shows (viewer-only): the replay's time runs with the frame, and at
    /// its end the scene returns to the player's car at the start and the brief shows. A ride sends the brief's
    /// confirm at its end, so the lesson ends with its award and the verdict panel. Once the drive starts the demo
    /// is gone; a restart brings the brief, and the demo, back.
    fn advance_demo(&mut self, dt: f32) {
        let Some(demo) = &self.scene.school_demo else {
            self.demo = None;
            return;
        };
        if !self.school_brief() {
            self.demo = None;
            return;
        }
        let fresh = self.demo.is_none();
        let play = self.demo.get_or_insert(DemoPlay { t: 0.0, finished: false });
        if fresh {
            self.running.renderer.reset_history();
        }
        if play.finished {
            return;
        }
        play.t += dt;
        if play.t < demo.duration() {
            return;
        }
        play.finished = true;
        self.running.renderer.reset_history();
        if demo.ride() {
            // The brief's confirm ends the ride with its award.
            self.controls.flags |= controls::ACCEPT_MESSAGE;
        }
    }

    /// The demo car playing now: its pose and whether it is the ride.
    fn demo_car(&self) -> Option<(CarPose, bool)> {
        let (Some(play), Some(demo)) = (&self.demo, &self.scene.school_demo) else { return None };
        if play.finished || !self.school_brief() {
            return None;
        }
        let pose = demo.pose(play.t)?;
        Some((CarPose { position: pose.position, orientation: pose.rotation, velocity: [0.0; 3] }, demo.ride()))
    }

    /// Skips the school demo playing (Enter): the brief shows instead, and a ride sends its confirm, ending the
    /// lesson. Whether one played (consumed: the Enter must not reach the standalone as the brief's confirm).
    pub(super) fn skip_demo(&mut self) -> bool {
        if !self.school_brief() {
            return false;
        }
        let (Some(play), Some(demo)) = (&mut self.demo, &self.scene.school_demo) else { return false };
        if play.finished {
            return false;
        }
        let ride = demo.ride();
        play.finished = true;
        self.running.renderer.reset_history();
        if ride {
            self.controls.flags |= controls::ACCEPT_MESSAGE;
        }
        true
    }

    pub(super) fn frame(&mut self) {
        perf_log::frame();
        let mut span = perf_log::span("acquire surface");
        // The surface's texture first: acquiring it is where the loop waits (for a free image, the display's
        // refresh under fifo), so the input read and the live answers after it are the newest the frame can show.
        let acquire = Instant::now();
        let running = &mut self.running;
        if running.stale {
            running.stale = !rbr_render::present::configure(&running.surface, &running.gpu.device, &running.config);
            if running.stale {
                return;
            }
        }
        let frame = match rbr_render::present::acquire(&running.surface) {
            Acquired::Frame(frame) => Some(frame),
            // Hidden, the frame runs all the same (the input, the live process's steps, the sound) without being
            // drawn, at most once a `HIDDEN_FRAME`: nothing waits for a free image then.
            Acquired::Hidden => {
                if let Some(wait) = (self.last_frame + HIDDEN_FRAME).checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                None
            }
            Acquired::Failed => {
                running.stale = !rbr_render::present::configure(&running.surface, &running.gpu.device, &running.config);
                return;
            }
        };
        let now = Instant::now();
        if let Some(latency) = &mut self.latency {
            latency.acquired(acquire, now);
        }
        let dt = (now - self.last_frame).as_secs_f32().min(MAX_FRAME_SECONDS);
        self.last_frame = now;
        span.next("input");
        let pads = self.gamepads.as_mut().map(|gamepads| gamepads.poll(now)).unwrap_or_default();
        let wheel = self.feed.as_ref().map(Feed::menu).unwrap_or_default();
        // The wheel's own press of a move both devices read ([`nav::Held::moves`]).
        let turned = wheel.contains(&true);
        let paddles = (self.menu.is_some() || self.results.is_some()) && now >= self.paddles_from;
        let navs = self.nav_held.moves(pads, wheel, paddles, now);
        if !navs.is_empty() {
            self.device = if turned { Device::Wheel } else { Device::Gamepad };
        }
        if self.menu.is_some() {
            navs.into_iter().for_each(|nav| self.menu_nav(nav));
        } else if self.results.is_some() {
            navs.into_iter().for_each(|nav| self.results_nav(nav));
        } else if navs.contains(&Nav::Select) {
            self.accept_message();
        }
        // The devices' presses, as the input thread last polled them.
        let polled = self.feed.as_ref().map(Feed::polled);
        if let Some((pads, _)) = polled {
            let before = std::mem::replace(&mut self.pads, pads);
            for action in bindings::pad_presses(before, pads) {
                self.device = match self.feed.as_ref().is_some_and(Feed::wheel_menu) {
                    true => Device::Wheel,
                    false => Device::Gamepad,
                };
                self.press(action);
            }
        }
        let restarting = self.hold_restart();
        self.show_pointer();
        let lost = self.feed.as_ref().map(Feed::lost).unwrap_or_default();
        if lost.len() > self.lost.len() {
            eprintln!("viewer: not answering: {}", lost.join(", "));
            self.pause_for_lost();
        }
        self.lost = lost;
        if !self.replay {
            self.sync_results();
        }
        if let Some(feed) = &self.feed {
            feed.set_menu_open(self.menu.is_some() || self.results.is_some());
        }
        self.ffb_frame(dt);
        // On the Sound page the last seconds of the drive play while it stands paused.
        let auditions = self.menu.as_ref().is_some_and(|menu| menu.sound().is_some());
        if let Some(sound) = &mut self.sound {
            sound.audition(auditions.then_some(dt));
        }
        if self.menu.is_none() {
            self.advance_demo(dt);
        }
        let demo = self.demo_car();
        let demo_ride = demo.as_ref().map(|(_, ride)| *ride);
        let running = &mut self.running;
        let speed = WALK_SPEED * if self.held.contains(&KeyCode::ShiftLeft) { FAST_FACTOR } else { 1.0 };
        let movement = movement(&self.held);
        let (width, height) = (running.config.width, running.config.height);
        // One screen's size: the window's, or a third of it holding the three views.
        let screen = triple::screen((width, height), running.spanned());
        let mut live_failed = false;
        // The live drive's sound stepped since the last frame, played once the frame's camera is known.
        let mut heard = None;
        if self.menu.is_some() {
            // Paused: the stepping process's clock is stopped, so its game, clocks and car stand still.
        } else if let (Some(process), Some(playback)) = (&mut self.scene.live, &mut self.scene.playback) {
            let held = Action::ALL.map(|a| self.bindings.get(a).key.is_some_and(|k| self.held.contains(&k)));
            // The input thread polls the devices (and `RBR_LATENCY`'s script) over these: the frame gives the flags
            // and the gear it selects.
            if let Some(shifter) = &mut self.shifter {
                // The realistic H-shifter selects itself: NGP's poll sees no direct gear actions.
                let polled = polled.map_or(self.controls, |(_, c)| c);
                let held = |a: Action| held[a as usize] || self.pads[a as usize] > bindings::PRESS;
                let action = |word| Action::ALL.into_iter().find(|a| a.gear() == Some(word)).is_some_and(held);
                let car = &process.hud.car;
                let inputs = shifter::Inputs {
                    lever: if held(Action::Neutral) { Some(shifter::NEUTRAL) } else { shifter::lever(action) },
                    engaged: u8::try_from(car.driveline.gear).unwrap_or(shifter::NEUTRAL),
                    clutch: polled.clutch,
                    throttle: polled.throttle,
                    engine_speed: car.engine.speed,
                    ratios: Some(car.driveline.ratios),
                };
                if let Some(gear) = shifter.update((now - self.started).as_secs_f32(), inputs) {
                    select_gear(&mut self.controls, gear);
                }
                if let Some(sound) = &mut self.sound {
                    sound.grind(shifter.grind().map(|pitch| match shifter.gearbox.engagement {
                        shifter::Engagement::Dog => rbr_sound::Grind::Dog(pitch),
                        shifter::Engagement::Synchro => rbr_sound::Grind::Synchro(pitch),
                    }));
                }
            }
            if let Some(feed) = &self.feed {
                feed.post(&mut self.controls, &self.held, self.takes);
            }
            span.next("live link");
            let pumped = process.pump();
            if let (Some(latency), Some(feed)) = (&mut self.latency, &self.feed) {
                latency.input(feed.take_sends(), process.take_steps(), process.newest_step());
            }
            match pumped {
                Ok(frames) => frames.into_iter().for_each(|frame| playback.push(frame)),
                Err(e) => {
                    eprintln!("viewer: {e}");
                    // Nothing goes on without the live process: the exit's error is what the launcher shows.
                    self.failure = Some(e);
                    self.exit = true;
                    live_failed = true;
                }
            }
            // The car drawn at the physics' newest step, between the answers (`playback::lead`).
            playback.lead_to(process.newest_step().filter(|_| !self.replay).map(|step| step.step));
            span.next("live state and sound");
            running.renderer.set_interactive_poses(&process.interactive_poses);
            if self.went.is_none() && process.hud.race.is_some_and(|race| race.countdown <= 0.0) {
                self.went = Some(now);
                perf_log::mark("go");
                if let Some(latency) = &mut self.latency {
                    latency.go();
                }
            }
            if process.splits.as_ref().is_some_and(|s| s.over) {
                self.ended.get_or_insert(now);
            }
            // The rally school's speech, from the live record's school state.
            let (school_stop, school_ids) = process.take_school_speech();
            heard = Some((process.take_sounds(), school_stop, school_ids, process.hud_view().school));
            take_live(&mut self.scene, !self.replay);
        } else if let Some(playback) = &mut self.scene.playback {
            playback.advance(dt as f64);
        }
        span.next("scene update");
        if live_failed {
            self.scene.live = None;
            // Dropping the wheel stops its force.
            self.wheel = None;
        }
        if self.menu.is_none() {
            self.clock += f64::from(dt);
        }
        let scripted = !self.scene.actors.is_empty();
        let looking_back = self.bindings.get(Action::LookBack).key.is_some_and(|k| self.held.contains(&k))
            || self.pads[Action::LookBack as usize] > bindings::PRESS;
        let page = self.menu.as_ref().is_some_and(|menu| menu.camera().is_some());
        let renderer = &mut running.renderer;
        let (shown, events) =
            choose_camera(&mut self.scene, renderer, self.view, Some(self.shown), page, self.clock, looking_back);
        self.shown = shown;
        let scripted_events = scripted.then(|| self.scene.actors.sound(&events));
        // The sound hears from this frame's camera, as the video's: set before the last frame's, it lagged a cut.
        if let Some(sound) = &mut self.sound {
            if let (Some((sounds, school_stop, school_ids, school)), Some(playback)) = (heard, &self.scene.playback) {
                if let Some(mounts) = &self.scene.mounts {
                    let scripted = self.scene.actors.camera().2;
                    let lens = self.shown.lens(playback, mounts, scripted, self.look, self.fov);
                    let interior = self.shown.car_view().interior();
                    sound.set_scene(rbr_render::sound::scene(
                        &lens,
                        &playback.sample().car,
                        interior,
                        self.replay,
                        self.scene.roadside.as_ref().filter(|_| self.scene.echoes),
                    ));
                }
                sound.set_context(rbr_render::sound::context(
                    self.scene.particles.as_ref().map(|p| &p.particles),
                    self.scene.glass.as_ref(),
                    self.scene.roadside.as_ref(),
                    Some(playback.sample()),
                    (&self.scene.people, self.scene.actors.cheering()),
                ));
                sounds.iter().for_each(|s| sound.step(s));
                self.school_frame = self.school_frame.wrapping_add(1);
                let frame = self.school_frame;
                self.school_speech.feed(sound, school.as_ref(), school_stop, &school_ids, frame);
            }
            if let Some(events) = &scripted_events {
                sound.events(events);
            }
        }
        let fov = self.fov;
        // The school demo: the player's car at the replay's pose, the player's camera replaced.
        let demo_pose = demo.as_ref().map(|(car, ride)| (car, *ride));
        let car_lens = car_lens(&self.scene, self.shown, demo_pose, self.look, fov);
        let lens = match (&mut self.scene.orbit, car_lens) {
            (Some(orbit), _) => {
                orbit.zoom((movement.forward * -ZOOM_RATE * dt).exp());
                orbit.lens(fov)
            }
            (None, Some(lens)) => lens,
            (None, None) => {
                if self.scene.playback.is_none() {
                    running.camera.step(movement, speed * dt);
                }
                running.camera.lens(fov)
            }
        };
        // The frame's views: the one, a triple rig's left, centre and right, or a curved panel's one flat view.
        let (views, centre) = triple::views(&lens, running.screens.as_ref(), screen, running.screen_aspect);
        let view_projections: Vec<_> = views.iter().map(|&(view_projection, _)| view_projection).collect();
        draw_world(
            &mut self.scene,
            &mut running.renderer,
            &view_projections,
            centre,
            self.shown,
            demo_pose,
            !self.replay,
        );
        // The side screens' windows' textures (`--triple-monitors`); without one of them the frame is not drawn.
        let device = &running.gpu.device;
        let sides: Option<Vec<_>> = running.sides.iter_mut().map(|side| side.acquire(device)).collect();
        let (Some(frame), Some(sides)) = (frame, sides) else {
            running.renderer.skip_frame();
            return;
        };
        let view = running.hdr.target(device, &frame, (width, height));
        let side_views: Vec<_> = running
            .sides
            .iter_mut()
            .zip(&sides)
            .map(|(side, frame)| match &mut side.encode {
                Some(encode) => encode.target(device, (side.config.width, side.config.height)),
                None => frame.texture.create_view(&Default::default()),
            })
            .collect();
        let mut encoder = running.gpu.device.create_command_encoder(&Default::default());
        let paused = self.paused + self.paused_at.map_or(Duration::ZERO, |at| at.elapsed());
        let elapsed = self.started.elapsed() - paused;
        running.renderer.set_time(elapsed.as_secs_f32());
        let levels = running.hdr.levels(&running.surface, &running.gpu.adapter);
        if let Some((_, headroom)) = levels {
            running.renderer.set_headroom(headroom);
        }
        // The school demo shows no HUD of the player's car (start lamps, dials, times), only its hint.
        let live = self.scene.live.as_ref().filter(|_| demo_ride.is_none());
        running.renderer.set_start_clock(live.and_then(|l| l.hud_model.view().start_clock));
        running.renderer.set_start_lamps(live.and_then(|l| l.hud.race.as_ref()));
        update_dials(&mut self.scene, &mut running.renderer, Some(dt));
        if let Some(lights) = &self.lights {
            lights.show(self.scene.live.as_ref().map(|l| {
                let drive = l.hud.car.driveline;
                (l.hud.rpm(), drive.gear, drive.shift_points)
            }));
        }
        span.next("render");
        // A curved panel draws one flat view covering it, then warps it onto the panel; anything else draws each
        // view into its window, or into its third of the window (cleared first: a width not of three leaves
        // columns no view draws); the centre's first, then the others, each submitted before the next.
        let curved = match running.screens {
            Some(rbr_render::triple::Screens::Curved(panel)) => Some(panel),
            _ => None,
        };
        match curved {
            Some(panel) => {
                let aspect = running.screen_aspect.unwrap_or(width as f32 / height.max(1) as f32);
                let max = running.gpu.adapter.limits().max_texture_dimension_2d;
                let flat_size = rbr_render::curved::flat_size(&panel, aspect, lens.fov, (width, height), max);
                let format = running.hdr.drawn_format;
                if running.curved.as_ref().is_none_or(|cache| !cache.fresh(flat_size, format)) {
                    running.curved =
                        Some(triple::CurvedCache::new(&running.gpu.device, &running.renderer, flat_size, format));
                }
                let cache = running.curved.as_ref().expect("made above");
                let flat_view = cache.view();
                let frame_view = FrameView { views: &views, index: 0, first: true, at: None };
                running.renderer.render_view(&mut encoder, &flat_view, flat_size, frame_view);
                span.next("submit");
                running.gpu.queue.submit([encoder.finish()]);
                let mut encoder = running.gpu.device.create_command_encoder(&Default::default());
                let params = rbr_render::curved::Params::of(&panel, aspect, lens.fov);
                cache.warp().draw(&running.gpu.device, &running.gpu.queue, &mut encoder, &flat_view, &view, &params);
                span.next("submit");
                running.gpu.queue.submit([encoder.finish()]);
            }
            None => {
                let spanned = running.spanned();
                if spanned {
                    triple::clear(&mut encoder, &view);
                }
                // A single screen at `--resolution` below the window's: drawn offscreen, stretched over the window.
                let stretched = Some(running.frame_size()).filter(|&size| size != (width, height));
                if stretched != running.stretch.as_ref().map(rbr_render::stretch::Stretch::size) {
                    running.stretch = stretched
                        .map(|size| rbr_render::stretch::Stretch::new(&running.gpu.device, &running.renderer, size));
                }
                let stretch_view = running.stretch.as_ref().map(rbr_render::stretch::Stretch::view);
                let target = |index: usize| match (spanned, index.cmp(&centre)) {
                    (true, _) => (&view, Some(triple::spanned_at(index, screen, width))),
                    (false, std::cmp::Ordering::Less) => (&side_views[0], None),
                    (false, std::cmp::Ordering::Greater) => (&side_views[1], None),
                    (false, std::cmp::Ordering::Equal) => (stretch_view.as_ref().unwrap_or(&view), None),
                };
                let (target_view, at) = target(centre);
                let frame_view = FrameView { views: &views, index: centre, first: true, at };
                running.renderer.render_view(&mut encoder, target_view, stretched.unwrap_or(screen), frame_view);
                if let Some(stretch) = &running.stretch {
                    stretch.draw(&running.gpu.device, &mut encoder, &view);
                }
                span.next("submit");
                running.gpu.queue.submit([encoder.finish()]);
                for index in triple::order(views.len()).skip(1) {
                    span.next("render");
                    // Each view's particles face it.
                    if let Some(drawn) = &self.scene.particles {
                        drawn.view(&mut running.renderer, views[index].0);
                    }
                    let (target_view, at) = target(index);
                    let mut encoder = running.gpu.device.create_command_encoder(&Default::default());
                    let frame_view = FrameView { views: &views, index, first: false, at };
                    running.renderer.render_view(&mut encoder, target_view, screen, frame_view);
                    span.next("submit");
                    running.gpu.queue.submit([encoder.finish()]);
                }
            }
        }
        span.next("HUD");
        // Over the frame: a curved panel's warp already mapped its view, the HUD goes in its middle.
        let mut encoder = running.gpu.device.create_command_encoder(&Default::default());
        let readout =
            self.scene.playback.as_ref().filter(|_| self.scene.hud.show && demo_ride.is_none()).map(|playback| {
                let fps = if self.scene.hud.fps { self.meter.update(dt) } else { None };
                let ghost = self.scene.ghost.as_ref().and_then(|ghost| ghost.gap());
                let readout = readout(playback, self.scene.live.as_ref(), ghost, self.scene.hud, fps);
                // The open HUD page shows every part filled in, where the page has them.
                if let Some(page) = self.menu.as_ref().and_then(|menu| menu.hud()) {
                    return hud_page::sample(hud_overlay::Readout { layout: page.layout, ..readout });
                }
                readout
            });
        let shown = readout.is_some() || self.menu.is_some() || self.results.is_some() || demo_ride.is_some();
        let shown = shown || restarting.is_some();
        if shown || !self.lost.is_empty() {
            // Spanned, the HUD and the menus go on the centre screen, or a curved panel's middle.
            running.overlay.set_region(running.hud_region());
            let (_, menu_screen, _) = running.layout();
            let (gpu, menu) = (&running.gpu, &self.menu);
            let notice = self.notice.as_ref().filter(|(_, at)| at.elapsed().as_secs_f32() < NOTICE_SECONDS);
            running.overlay.draw_with(&gpu.device, &gpu.queue, &mut encoder, &view, (width, height), |ctx, hud| {
                readout.iter().for_each(|r| hud_overlay::paint_readout(ctx, hud, r));
                // With the HUD: hidden with it, and under the menus.
                if let Some((text, _)) = notice.filter(|_| readout.is_some() && menu.is_none()) {
                    draw::notice(ctx, text, None);
                }
                if let Some(share) = restarting {
                    draw::notice(ctx, t!("ingame.restart.keep_holding"), Some(share));
                }
                menu.iter().for_each(|m| pause::paint(ctx, menu_screen, hud, m, self.device));
                self.results.iter().for_each(|m| result_actions::paint(ctx, m, self.device));
                if let Some(ride) = demo_ride {
                    demo_hint(ctx, ride);
                }
                if !self.lost.is_empty() {
                    draw::lost_notice(ctx, &self.lost.join(", "));
                }
            });
        }
        // HDR10 and scRGB: what was drawn, encoded into the windows.
        if let Some((levels, _)) = levels {
            let (device, queue) = (&running.gpu.device, &running.gpu.queue);
            let windows = std::iter::once((&running.hdr.encode, &frame))
                .chain(running.sides.iter().map(|s| &s.encode).zip(&sides));
            for (encode, frame) in windows {
                if let Some(encode) = encode {
                    encode.draw(device, queue, &mut encoder, &frame.texture.create_view(&Default::default()), levels);
                }
            }
        }
        span.next("submit");
        running.gpu.queue.submit([encoder.finish()]);
        let submitted = Instant::now();
        if let Some(pacer) = &mut self.pacer {
            pacer.submitted(&running.gpu.queue, self.presented, self.last_frame, submitted);
        }
        span.next("GPU timing readback");
        running.renderer.end_frame();
        span.next("present");
        if let Some(feedback) = &mut self.feedback {
            feedback.ask(self.presented);
        }
        running.window.pre_present_notify();
        running.gpu.queue.present(frame);
        for (side, frame) in running.sides.iter().zip(sides) {
            side.window.pre_present_notify();
            running.gpu.queue.present(frame);
        }
        let feedback = self.feedback.as_mut().map(shown::Shown::take).unwrap_or_default();
        if let Some(pacer) = &mut self.pacer {
            for &(frame, shown) in &feedback {
                if let Feedback::Shown { at, .. } = shown {
                    pacer.shown(frame, at);
                }
            }
        }
        if let Some(latency) = &mut self.latency {
            let step = self.scene.playback.as_ref().map(|p| p.shown_step());
            if latency.drawn(submitted, step, &feedback) {
                latency.watch_gpu(&running.gpu.device, &running.gpu.queue);
            }
        }
        self.presented += 1;
    }

    /// Writes the live drive's ghost (`--save-ghost`); a replay saves none.
    pub(super) fn finish_ghost(&mut self) {
        if self.replay {
            return;
        }
        if let (Some(ghost), Some(playback)) = (&mut self.scene.ghost, &self.scene.playback) {
            ghost.finish(playback);
        }
    }
}
