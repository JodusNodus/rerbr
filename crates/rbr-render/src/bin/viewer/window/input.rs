//! The keys, gamepad presses and the pause menu.

use super::{App, PADDLES_WAIT, RESTART_HOLD};
use crate::args::Args;
use rbr_gameplay::pause_menu::{Item, Page};
use rbr_input::bindings::Action;
use rbr_input::controls::{self, Controls};
use rbr_input::nav::Nav;
use rbr_input::shifter::{Shifter, Takes};
use rbr_lang::t;
use rbr_render::glass::model::Switch;
use rbr_render::hud::camera_page::{CameraPage, Fov};
use rbr_render::hud::ffb_page::FfbPage;
use rbr_render::hud::hud_page::HudPage;
use rbr_render::hud::menu::Device;
use rbr_render::hud::pause::{Outcome, PauseMenu};
use rbr_render::hud::sound_page::SoundPage;
use rbr_render::playback::ChaseLook;
use rbr_sound::Lever;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

impl App {
    /// A live-mode press of a gear, restart, call-for-help or pause key or gamepad input, or in either mode of the
    /// wipers, headlights, camera or gauge mode ones. While the pause menu is open only the pause goes through: it
    /// closes the menu. While a message box is up the pause accepts it.
    pub fn press(&mut self, action: Action) {
        if self.results.is_some() {
            match action {
                Action::Pause => self.results_nav(Nav::Back),
                Action::Restart
                    if self
                        .scene
                        .live
                        .as_ref()
                        .is_some_and(|p| Page::of(rbr_gameplay::flow::FlowMode(p.menu.mode)) == Page::Race) =>
                {
                    self.restart_live()
                }
                _ => {}
            }
            return;
        }
        if action == Action::Pause && self.accept_message() {
            return;
        }
        // A replay pauses with no menu: the pause key (or P, Space) pauses and goes on.
        if action == Action::Pause && self.replay {
            if self.paused_at.is_some() {
                self.resume_replay();
            } else {
                self.pause_replay();
            }
            return;
        }
        if action == Action::Pause && self.scene.live.is_some() {
            match self.menu {
                Some(_) => self.menu_nav(Nav::Back),
                None => self.open_menu(),
            }
            return;
        }
        if self.menu.is_some() {
            return;
        }
        if let (Action::Wipers, Some(glass)) = (action, &mut self.scene.glass) {
            glass.switch = glass.switch.next();
            eprintln!("viewer: wipers {}", glass.switch.name());
            let text = match glass.switch {
                Switch::Off => t!("ingame.wipers.off"),
                Switch::Intermittent => t!("ingame.wipers.intermittent"),
                Switch::Continuous => t!("ingame.wipers.continuous"),
                Switch::Auto => t!("ingame.wipers.auto"),
            };
            self.notice = Some((text.into(), Instant::now()));
        }
        if let (Action::Headlights, Some(playback)) = (action, &mut self.scene.playback) {
            playback.headlights = playback.headlights.next();
            eprintln!("viewer: headlights {}", playback.headlights.name());
        }
        if action == Action::Camera && self.scene.playback.is_some() && self.shown.may_cycle() {
            self.view = self.view.next();
            self.scene.cameras.chose(self.view);
        }
        if let (Action::GaugeMode, Some(dials)) = (action, &mut self.scene.dials) {
            dials.next_mode();
        }
        let Some(process) = &self.scene.live else {
            return;
        };
        match action {
            // The poll gives the shifts and the direct gear actions (`rbr_input::devices`).
            a if matches!(a, Action::GearUp | Action::GearDown) || a.gear().is_some() => {
                if let Some(text) = self.takes.refusal(a) {
                    self.notice = Some((text.to_owned(), Instant::now()));
                }
            }
            Action::CallForHelp => self.controls.flags |= controls::CALL_FOR_HELP,
            // The game restarts from its pause page 1 only: a championship stage has no restart. A drive restarts once
            // it was held ([`App::hold_restart`]).
            Action::Restart if Page::of(rbr_gameplay::flow::FlowMode(process.menu.mode)) == Page::Race => {
                match self.replay {
                    true => self.restart_live(),
                    false => self.restarting = Some(Instant::now()),
                }
            }
            _ => {}
        }
    }

    /// Accepts the race's message box (a retire's) if one is up, or confirms the start of a championship stage
    /// or a rally-school lesson, whose countdown waits for it (`rbr_gameplay::flow::FlowMode::start_waits`); whether
    /// either was. The game's box keeps the menu's input until it is accepted, so the pause, Enter, the gamepad's
    /// South and a click all accept it.
    pub fn accept_message(&mut self) -> bool {
        // A school demo playing is skipped first: the brief shows instead (a ride sends its confirm, ending
        // the lesson), and the Enter never reaches the standalone as the brief's confirm.
        if self.skip_demo() {
            return true;
        }
        let up = self.message_up();
        if up {
            self.controls.flags |= controls::ACCEPT_MESSAGE;
        }
        up
    }

    /// Whether the race waits for a confirm ([`App::accept_message`]).
    fn message_up(&self) -> bool {
        self.scene.live.as_ref().is_some_and(|live| {
            let waits =
                rbr_gameplay::flow::FlowMode(live.menu.mode).start_waits() && !live.menu.driving && !live.menu.over;
            live.hud_model.view().message_box.is_some() || waits
        })
    }

    /// Pauses the drive when a controller is gone. A replay, the results, a menu and a confirm the race waits for need
    /// no pause.
    pub fn pause_for_lost(&mut self) {
        if !self.replay && self.menu.is_none() && self.results.is_none() && !self.message_up() {
            self.open_menu();
            self.paddles_from = Instant::now() + PADDLES_WAIT;
        }
    }

    /// Restarts the drive once the restart was held for [`RESTART_HOLD`]; one let go before says how. How far it is, 0
    /// to 1.
    pub fn hold_restart(&mut self) -> Option<f32> {
        let since = self.restarting?.elapsed();
        let key = self.bindings.get(Action::Restart).key.is_some_and(|key| self.held.contains(&key));
        let held = key || self.pads[Action::Restart as usize] > rbr_input::bindings::PRESS;
        if self.menu.is_some() || self.results.is_some() {
            self.restarting = None;
        } else if since >= RESTART_HOLD {
            self.restarting = None;
            self.restart_live();
        } else if !held {
            self.restarting = None;
            self.notice = Some((t!("ingame.restart.hold_it").into(), Instant::now()));
        }
        self.restarting.map(|_| since.as_secs_f32() / RESTART_HOLD.as_secs_f32())
    }

    /// Starts the stage over in the live process (the stage's start).
    pub fn restart_live(&mut self) {
        // A restart brings the brief, and the school demo, back.
        self.demo = None;
        // The drive so far ends: its samples go into the car's reference.
        self.scene.ffb.finish();
        let next = self.keep_finished_run();
        let (Some(process), Some(playback)) = (&mut self.scene.live, &mut self.scene.playback) else {
            return;
        };
        // A replay's restart serves its first frame again too.
        match process.restart(next.as_ref().map_or(0, |&(start, _)| start)) {
            Ok(drive) => {
                if let Some((_, replay)) = next {
                    self.save_replay = Some(replay);
                }
                playback.reset(drive);
                self.running.renderer.reset_history();
                if let Some(sound) = &mut self.sound {
                    sound.restart();
                }
                if self.results.take().is_some() {
                    // The stage result paused them.
                    self.pause_outputs(false);
                }
                self.ended = None;
                self.controls = Controls::default();
                if let Some(shifter) = &mut self.shifter {
                    *shifter = Shifter::new(shifter.gearbox, shifter.auto_neutral);
                }
            }
            Err(e) => eprintln!("viewer: {e}"),
        }
    }

    /// Before a restart, keeps a finished run as closing the window does: the best ghost, and its result beside its
    /// replay. The new run gets a replay of its own, returned with its start (unix seconds); none when the run had not
    /// finished, whose replay starts over.
    fn keep_finished_run(&mut self) -> Option<(u32, PathBuf)> {
        let splits = self.scene.live.as_ref()?.splits.as_ref()?;
        if self.replay || !splits.finished || splits.retired {
            return None;
        }
        if let (Some(ghost), Some(playback)) = (&mut self.scene.ghost, &self.scene.playback) {
            ghost.keep_best(playback);
        }
        self.save_result();
        let start = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
        match rbr_recording::replay::start_next(self.save_replay.as_ref()?, start) {
            Ok(replay) => Some((start, replay)),
            Err(e) => {
                eprintln!("viewer: the next run's replay: {e}; it goes into this one's");
                None
            }
        }
    }

    /// Keeps the stage's result beside the drive's replay.
    pub fn save_result(&self) {
        let splits = self.scene.live.as_ref().and_then(|live| live.splits.as_ref());
        if let (Some(path), Some(splits)) = (&self.save_replay, splits) {
            if let Err(e) = rbr_recording::replay::save_result(path, splits) {
                eprintln!("viewer: replay result: {e}");
            }
        }
    }

    /// A key press while watching a replay: P or Space pauses the replay and goes on, R starts it over, V
    /// resets the mouse look, the camera key cycles the views as in live, Escape closes.
    pub fn replay_key(&mut self, code: KeyCode, event_loop: &ActiveEventLoop) {
        match code {
            KeyCode::Escape => {
                self.finish_ghost();
                event_loop.exit();
            }
            KeyCode::KeyP | KeyCode::Space => {
                if self.paused_at.is_some() {
                    self.resume_replay();
                } else {
                    self.pause_replay();
                }
            }
            KeyCode::KeyR => self.restart_live(),
            KeyCode::KeyV => self.look = ChaseLook::default(),
            _ => {
                if let Some(action) = self.bindings.action_for_key(code) {
                    self.press(action);
                }
            }
        }
        self.held.insert(code);
    }

    /// Pauses the replay: the process's clock stopped (`Live::pause`), the sound stopped where it is, and the
    /// viewer's clocks (the characters, the renderer's time) held, as with the pause menu but with no menu.
    pub fn pause_replay(&mut self) {
        if self.paused_at.is_some() {
            return;
        }
        if let Some(process) = &mut self.scene.live {
            process.pause();
        }
        self.pause_outputs(true);
        self.paused_at = Some(Instant::now());
    }

    /// Goes on after pausing the replay, from where the clock stopped, with no catch-up.
    pub fn resume_replay(&mut self) {
        let Some(at) = self.paused_at.take() else {
            return;
        };
        self.paused += at.elapsed();
        if let Some(process) = &mut self.scene.live {
            process.resume();
        }
        self.pause_outputs(false);
    }

    /// Stops or restarts the drive's sound where it is, holds the wheel's force at 0 and darkens its rev lights (the
    /// pause menu, a paused replay, the stage result).
    pub fn pause_outputs(&mut self, paused: bool) {
        if let Some(sound) = &mut self.sound {
            sound.set_paused(paused);
        }
        if let Some(wheel) = &self.wheel {
            wheel.set_paused(paused);
        }
        if let Some(lights) = &self.lights {
            lights.set_paused(paused);
        }
    }

    /// Opens the pause menu and pauses the drive: the process's clock stopped (`Live::pause`), the sound stopped
    /// where it is, the wheel's force at 0, and the viewer's clocks (the characters, the renderer's time) held.
    pub fn open_menu(&mut self) {
        let fov = self.drawn_fov();
        let Some(process) = &mut self.scene.live else {
            return;
        };
        // The Force feedback page with the wheel's force on, once the live process said the car's surface.
        let ffb = (process.hud.ffb_surface.zip(self.wheel.as_ref()))
            .map(|(surface, _)| FfbPage::of(&self.scene.ffb, surface));
        self.menu = Some(
            PauseMenu::open(
                process.menu,
                process.splits.as_ref().is_some_and(|splits| splits.finished),
                CameraPage::new(self.view, self.scene.cameras.nudges(), self.scene.cameras.cockpit(), fov),
                ffb,
            )
            .with_hud(HudPage::new(self.scene.hud.parts, self.scene.hud.layout))
            .with_sound(self.sound.as_ref().map(|sound| SoundPage::new(sound.volumes(), sound.listening())))
            .with_drive(
                &self.title,
                process.hud.race.as_ref(),
                process.hud_view().progress.map(|(along, _)| along),
            ),
        );
        process.pause();
        self.pause_outputs(true);
        self.paused_at = Some(Instant::now());
    }

    /// One move in the open menu, and what it did.
    pub fn menu_nav(&mut self, nav: Nav) {
        let outcome = self.menu.as_mut().and_then(|menu| menu.nav(nav));
        self.apply(outcome, true);
    }

    /// Does what a move in the menu asks: shows what a page changed and, to `keep` it (not while the pointer drags a
    /// slider), writes it to the file; or closes the menu and does what the chosen item does.
    fn apply(&mut self, outcome: Option<Outcome>, keep: bool) {
        let item = match outcome {
            Some(Outcome::Camera) => return self.camera_changed(keep),
            Some(Outcome::Sound) => return self.sound_changed(keep),
            Some(Outcome::ForceFeedback) if keep => return self.ffb_changed(),
            Some(Outcome::Hud) if keep => return self.hud_changed(),
            Some(Outcome::ForceFeedback | Outcome::Hud) | None => return,
            Some(Outcome::Chosen(item)) => item,
        };
        self.menu = None;
        self.grab = None;
        if let Some(process) = &mut self.scene.live {
            process.resume();
        }
        self.pause_outputs(false);
        if let Some(at) = self.paused_at.take() {
            self.paused += at.elapsed();
        }
        self.choose_item(item);
    }

    /// Both the pause menu and stage results use the same live actions.
    pub fn choose_item(&mut self, item: Item) {
        match item {
            Item::Resume => {}
            Item::CallForHelp => self.controls.flags |= controls::CALL_FOR_HELP,
            Item::Retire | Item::Finish => self.controls.flags |= controls::RETIRE,
            Item::Restart => self.restart_live(),
            Item::Exit | Item::Continue => self.exit = true,
        }
    }

    /// Keeps what the Force feedback page set: the strength, the smoothing, the force model, and the car's
    /// sensitivity (or drops the car's own), and writes them to the file; the wheel takes the first two at once, the
    /// live process and the wheel the model from the next frame, and the sensitivity with the next frame
    /// ([`Self::ffb_frame`]).
    fn ffb_changed(&mut self) {
        let Some(page) = self.menu.as_ref().and_then(PauseMenu::ffb) else {
            return;
        };
        let (surface, session) = (page.surface, &mut self.scene.ffb);
        // The page shows the strength in whole percent: changed only when the player moved it.
        if page.strength != (session.strength * 100.0).round() as i32 {
            let strength = page.strength as f32 / 100.0;
            session.set_strength(strength);
            if let Some(wheel) = &self.wheel {
                wheel.set_strength(strength);
            }
        }
        if page.smoothing != session.smoothing {
            session.set_smoothing(page.smoothing);
            if let Some(wheel) = &self.wheel {
                wheel.set_smoothing(page.smoothing);
            }
        }
        if page.model != session.model {
            session.set_model(page.model);
            if let Some(wheel) = &self.wheel {
                wheel.set_linearity(session.linearity);
            }
            if let Some(process) = &self.scene.live {
                process.set_force(page.model.bits());
            }
        }
        if (page.own, page.value) != (session.own(), session.now()[surface]) {
            session.set(surface, page.own.then_some(page.value));
        }
    }

    /// The frame's force feedback: the drive's steering-load sample (kept while racing a live NGP drive above
    /// `load::MIN_SPEED`, not paused, not a replay), the drive's end at the stage result, and the wheel's
    /// force pointed at the car's sensitivity now on the drive's surface, from the one NGP's car started with
    /// (`ffb::reshape`).
    pub fn ffb_frame(&mut self, dt: f32) {
        let Some(process) = &self.scene.live else { return };
        let Some(surface) = process.hud.ffb_surface.map(|s| s.min(2) as usize) else { return };
        let paused = self.menu.is_some() || self.results.is_some();
        let racing = process.hud.race.is_some_and(|race| race.running);
        let kept = !self.replay && !paused && racing && process.hud.car.speed > rbr_input::ffb::load::MIN_SPEED;
        let session = &mut self.scene.ffb;
        if let Some(force) = process.hud.force.filter(|_| kept) {
            session.frame(surface, force, dt, true);
        }
        if self.results.is_some() || process.splits.as_ref().is_some_and(|s| s.over) {
            session.finish();
        }
        if let Some(wheel) = &self.wheel {
            wheel.set_sensitivity(session.started[surface], session.now()[surface]);
        }
    }

    /// The pointer goes down (`pressed`) or up over the open menu: it acts on the row there or takes its slider, and beside
    /// the HUD page it takes the part of the HUD under it; let go, what it held keeps its place. Whether it was on
    /// something.
    pub fn menu_press(&mut self, pressed: bool) -> bool {
        let pointer = self.pointer_on();
        let Some(menu) = &mut self.menu else { return false };
        let Some((_, screen, pointer)) = pointer.filter(|_| pressed) else {
            let kept = menu.release().or(self.grab.take().map(|_| Outcome::Hud));
            self.apply(kept, true);
            return false;
        };
        self.device = Device::Keys;
        let (on, outcome) = menu.press(screen, pointer);
        if !on {
            let hud = self.running.overlay.hud();
            self.grab = menu.hud_mut().and_then(|page| page.grab(hud, screen, pointer));
        }
        // A press on a slider is kept when it is let go.
        let held = menu.holds();
        self.apply(outcome, !held);
        on || self.grab.is_some()
    }

    /// The pointer moved over the open menu: it selects the row there, or what it holds follows it.
    pub fn menu_hover(&mut self) {
        let (Some((hud, screen, pointer)), Some(menu)) = (self.pointer_on(), &mut self.menu) else { return };
        if let (Some(grab), Some(page)) = (&self.grab, menu.hud_mut()) {
            page.drag(grab, hud, pointer);
            return;
        }
        let outcome = menu.hover(screen, pointer);
        self.apply(outcome, false);
    }

    /// Shows the parts, places and size the HUD page set, and writes them to the file as the launcher's keys, which
    /// it passes the next drive.
    fn hud_changed(&mut self) {
        let Some(page) = self.menu.as_ref().and_then(PauseMenu::hud) else {
            return;
        };
        let (hud, cameras) = (&mut self.scene.hud, &self.scene.cameras);
        if page.parts != hud.parts {
            hud.parts = page.parts;
            cameras.save_setting("hud_hide", &page.parts.hidden().unwrap_or_default());
            cameras.save_setting("hud_show", &page.parts.shown().unwrap_or_default());
        }
        if page.layout != hud.layout {
            hud.layout = page.layout;
            cameras.save_setting("hud_scale", &page.layout.scale.to_string());
            cameras.save_setting("hud_layout", &page.layout.list().unwrap_or_default());
        }
    }

    /// Plays at the volumes and for the speakers or headphones the Sound page set and, to `keep` them, writes them to the
    /// file as the launcher's keys, which it passes the next drive.
    fn sound_changed(&mut self, keep: bool) {
        let page = self.menu.as_ref().and_then(PauseMenu::sound);
        let (Some((volumes, listening)), Some(sound)) =
            (page.map(|page| (page.volumes, page.listening)), &mut self.sound)
        else {
            return;
        };
        if volumes != sound.volumes() {
            sound.set_volumes(volumes);
        }
        if listening != sound.listening() {
            sound.listen(listening);
        }
        if keep && (volumes, listening) != self.saved_sound {
            self.saved_sound = (volumes, listening);
            let levers = Lever::ALL.map(|lever| (lever.key(), volumes[lever].to_string()));
            let keys: Vec<_> = levers.into_iter().chain([("spatial_sound", listening.name().to_owned())]).collect();
            self.scene.cameras.save_settings(&keys);
        }
    }

    /// The fields of view drawn now: the fixed views' and the chase's.
    fn drawn_fov(&self) -> Fov {
        let chase = self.scene.playback.as_ref().map_or(Fov::default().chase, |playback| playback.chase_fov);
        Fov { views: self.fov, chase }
    }

    /// Shows the view, the car's nudges, the head and the fields of view the Camera page set and, to `keep` them, writes
    /// them to the file.
    fn camera_changed(&mut self, keep: bool) {
        let Some(page) = self.menu.as_ref().and_then(PauseMenu::camera) else {
            return;
        };
        self.fov = page.fov.views;
        self.view = page.view;
        self.scene.cameras.set(page.view, page.nudges, page.cockpit);
        if let Some(playback) = &mut self.scene.playback {
            playback.chase_fov = page.fov.chase;
            if let Some(mounts) = &mut self.scene.mounts {
                self.scene.cameras.apply(mounts, playback);
            }
        }
        if keep {
            let was = std::mem::replace(&mut self.saved_fov, page.fov);
            for (key, now, was) in [("fov", page.fov.views, was.views), ("chase_fov", page.fov.chase, was.chase)] {
                if now != was {
                    self.scene.cameras.save_fov(key, now);
                }
            }
            self.scene.cameras.save();
        }
    }
}

/// The gear actions a live drive takes, by the player's shifting and the car's gearbox (`--car-gearbox`, a synchro box
/// without it), and the shifter of the realistic H-pattern.
pub fn shifter(args: &Args, live: bool) -> (Takes, Option<Shifter>) {
    let (bindings, gearbox) = (&args.bindings, args.car_gearbox.unwrap_or_default());
    if !live {
        return (Takes::All, None);
    }
    let takes = bindings.shifting.takes(gearbox, bindings.gears_bound() != 0);
    eprintln!("viewer: {} shifting, {}", bindings.shifting.name(), gearbox.arg());
    (takes, (takes == Takes::Lever).then(|| Shifter::new(gearbox, bindings.neutral_on_release())))
}

/// Sends `gear` with the next step (`CDrive::M6840`).
pub fn select_gear(controls: &mut Controls, gear: u8) {
    controls.flags |= controls::SELECT_GEAR;
    controls.gear = gear;
}

/// The movement the held keys ask for, in the camera's axes.
pub fn movement(held: &HashSet<KeyCode>) -> rbr_render::camera::Movement {
    let axis = |plus: KeyCode, minus: KeyCode| (held.contains(&plus) as i32 - held.contains(&minus) as i32) as f32;
    rbr_render::camera::Movement {
        forward: axis(KeyCode::KeyW, KeyCode::KeyS),
        right: axis(KeyCode::KeyD, KeyCode::KeyA),
        up: axis(KeyCode::Space, KeyCode::KeyC),
    }
}
