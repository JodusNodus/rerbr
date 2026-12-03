//! Drawing shared by the window, screenshots and replay videos.

use crate::args::HudOptions;
use crate::scene::{take_damage, Scene};
use glam::{Mat4, Vec3};
use rbr_render::camera::{FreeFly, Lens};
use rbr_render::characters::incar::Crew;
use rbr_render::characters::scripted::Event;
use rbr_render::characters::Characters;
use rbr_render::dials;
use rbr_render::game_camera;
use rbr_render::ghost;
use rbr_render::hud::model::Lamp;
use rbr_render::hud::{telemetry, Part, Readout};
use rbr_render::live::{self, Live};
use rbr_render::playback::{ChaseLook, Playback, CHASE_DISTANCE, CHASE_HEIGHT, CHASE_TARGET_HEIGHT};
use rbr_render::renderer::Renderer;
use rbr_render::rescue::Helicopter;
use rbr_render::stage::Stage;
use rbr_render::views::{CarView, Shown};

/// Eye height above the car start position, metres.
const EYE_HEIGHT: f32 = 1.5;

/// What the live process's answers since the last frame do to the scene: the car dents and loses parts, the ghost
/// watches (`ghost`: not in the window's replay), the lamps and the reversing light follow, and the race flow's retire
/// codes 1 and 2 (and a rally incident with the gate shut) call the helicopter.
pub fn take_live(scene: &mut Scene, ghost: bool) {
    let (Some(live), Some(playback)) = (&mut scene.live, &mut scene.playback) else { return };
    take_damage(playback, live);
    if let Some(session) = scene.ghost.as_mut().filter(|_| ghost) {
        let penalties = live.hud.race.map_or(0.0, |race| race.penalties);
        session.observe(live.splits.as_ref(), penalties, playback.sample().step);
    }
    playback.reverse = live.hud.gear == 0;
    if let Some(lamps) = live.lamps {
        playback.set_lamps(lamps);
    }
    if live.take_rescue_call() {
        if let Some(rescue) = &mut scene.rescue {
            rescue.call();
        }
    }
}

/// The frame's camera and the scripted events: steps the characters and the helicopter to the frame shown
/// ([`step_scripted`], `seconds` of viewer time without a drive), shows the player's `view` under the game's start
/// orbit until the go and the helicam while the helicopter runs (`fixed`: the Camera page shows the view it sets, over
/// both), clears the anti-aliasing's history on a cut from the last frame's camera (`before`) and swings the cameras
/// that follow the car (`looking_back`).
pub fn choose_camera(
    scene: &mut Scene,
    renderer: &mut Renderer,
    view: CarView,
    before: Option<Shown>,
    fixed: bool,
    seconds: f64,
    looking_back: bool,
) -> (Shown, Vec<Event>) {
    let events = step_scripted(scene, seconds, scene.live.as_ref().and_then(|l| l.hud.race));
    let camera_record = scene.live.as_ref().and_then(|live| live.hud.camera);
    let (heli, flip, _) = scripted_camera(scene);
    let shown = if fixed { Shown::Player(view) } else { Shown::of(view, camera_record, heli, flip) };
    if before.is_some_and(|before| !before.same_camera(shown)) {
        renderer.reset_history();
    }
    if let Some(playback) = &mut scene.playback {
        playback.follow_cameras(shown.swing(), looking_back);
    }
    (shown, events)
}

/// Draws the world the frame shows through `views` (`centre` the main one): the characters and the helicopter, the
/// particles (before the car: the glass takes their spray), the school `demo` car ([`draw_demo`], with whether it is
/// the ride) or the drive's ([`draw_car`]), the ghost and the fences.
pub fn draw_world(
    scene: &mut Scene,
    renderer: &mut Renderer,
    views: &[Mat4],
    centre: usize,
    shown: Shown,
    demo: Option<(&rbr_recording::pose::CarPose, bool)>,
    lead: bool,
) {
    apply_scripted(scene, renderer, views);
    draw_particles(scene, renderer, views[centre]);
    match demo {
        Some((car, ride)) => draw_demo(scene, renderer, ride, car),
        None => draw_car(scene, renderer, shown, lead),
    }
    if let (Some(ghost), Some(playback)) = (&mut scene.ghost, &scene.playback) {
        ghost.apply(renderer, playback, ghost::hud_time(scene.live.as_ref()), views[centre]);
    }
    if let (Some(drawn), Some(playback)) = (&mut scene.fences, &scene.playback) {
        drawn.draw(renderer, playback, views);
    }
}

/// Turns the cockpit's dials to the frame shown, `dt` seconds on (none: a still frame).
pub fn update_dials(scene: &mut Scene, renderer: &mut Renderer, dt: Option<f32>) {
    if let (Some(dials), Some(playback)) = (&mut scene.dials, &scene.playback) {
        dials.update(&dial_values(playback, scene.live.as_ref()), dt, renderer);
    }
}

/// Draws the frame's particles, including the rescue helicopter's dust, before the glass, which takes their spray.
fn draw_particles(scene: &mut Scene, renderer: &mut Renderer, view_projection: Mat4) {
    if let (Some(drawn), Some(playback)) = (&mut scene.particles, &scene.playback) {
        if let Some((kind, smoke)) = scene.rescue.as_mut().and_then(Helicopter::take_smoke) {
            drawn.particles.rescue_smoke(kind, smoke);
        }
        drawn.draw(renderer, playback, scene.live.as_mut(), view_projection);
        // The wheel spray's dry-dust emission feeds the volumetric fog's trail (nothing without it).
        renderer.set_dust_colour(drawn.particles.dust());
        renderer.feed_dust_from(&mut drawn.particles);
    }
}

/// The camera the frame shows the car from, worked out before anything is drawn (the particles go first: the glass
/// takes their spray): the school demo's for its car's pose (`demo`, with whether it is a ride), else the drive's
/// `shown` view under the scripted cameras; none without a drive.
pub fn car_lens(
    scene: &Scene,
    shown: Shown,
    demo: Option<(&rbr_recording::pose::CarPose, bool)>,
    look: ChaseLook,
    fov: f32,
) -> Option<Lens> {
    let (Some(playback), Some(mounts)) = (&scene.playback, &scene.mounts) else { return None };
    Some(match demo {
        Some((car, true)) => playback.lens_at(mounts, rbr_render::school_demo::ride_view(mounts), car, fov),
        Some((car, false)) => playback.camera_at(car, look).lens(playback.chase_fov),
        None => shown.lens(playback, mounts, scripted_camera(scene).2, look, fov),
    })
}

/// Draws the glass, crew and car ([`car_lens`] is its camera). Live play (`lead`) turns
/// the wheel to the newest physics step, which can be newer than the displayed frame; a replay turns it with the
/// frame shown, as it draws the car there (its process runs ahead of what is shown, a video's to the drive's end).
fn draw_car(scene: &mut Scene, renderer: &mut Renderer, shown: Shown, lead: bool) {
    let view = shown.car_view();
    if let (Some(playback), Some(glass)) = (&mut scene.playback, &mut scene.glass) {
        glass.draw(renderer, playback, view.interior(), scene.particles.as_ref().map(|p| &p.particles.spray));
    }
    if let (Some(playback), Some(crew)) = (&mut scene.playback, &mut scene.crew) {
        let steer =
            scene.live.as_ref().filter(|_| lead).and_then(|live| live.newest_step()).map(|step| step.steering());
        show_crew(crew, playback, view, steer, renderer);
    }
    let Some(playback) = &mut scene.playback else { return };
    if let Some(needles) = &scene.needles {
        needles.turn(playback, &dial_values(playback, scene.live.as_ref()));
    }
    playback.interior = view.interior();
    renderer.set_outside_view(!view.interior());
    playback.apply(renderer);
}

/// The camera the scripted events force, and the lens for [`Shown::lens`]: the helicam over the flip camera. The
/// rescue helicopter's mode 8 sets no field of view and keeps the last mode's, the game's 75 in every mode the player
/// reaches (`game_camera::fov`); the car-flip camera's mode 13 sets the same 75.
pub fn scripted_camera(scene: &Scene) -> (bool, bool, Option<Lens>) {
    let fov = game_camera::fov(game_camera::FOV_DEGREES);
    let heli = scene.rescue.as_ref().and_then(|r| r.helicam(fov));
    let flip = scene.characters.as_ref().and_then(|c| c.flipcam(fov));
    (heli.is_some(), flip.is_some(), heli.or(flip))
}

/// Steps the crew to the frame shown, turns the steering wheel (to `steer` when given, a step newer than the frame)
/// and poses them in the car.
fn show_crew(crew: &mut Crew, playback: &mut Playback, view: CarView, steer: Option<f32>, renderer: &mut Renderer) {
    crew.follow(playback.frames(), playback.index());
    if let Some(steer) = steer {
        crew.steer_to(steer);
    }
    playback.turn = crew.wheel_turn();
    crew.apply(renderer, playback.body(), view.crew(playback.cockpit_crew()));
}

/// Steps the characters and the rescue helicopter to the frame shown ([`step_characters`]; the helicopter with a drive
/// only) and returns the scripted events. [`apply_scripted`] poses them once the frame's camera is known.
fn step_scripted(scene: &mut Scene, seconds: f64, race: Option<live::RaceHud>) -> Vec<Event> {
    let mut events = match &mut scene.characters {
        Some(characters) => step_characters(characters, scene.playback.as_ref(), seconds, race),
        None => Vec::new(),
    };
    if let (Some(rescue), Some(playback)) = (&mut scene.rescue, &scene.playback) {
        // The people standing on the stage, kept from under it.
        let characters = scene.characters.as_ref();
        let people = || characters.map_or_else(Vec::new, |c| c.states().iter().map(|s| s.position).collect());
        rescue.follow(playback.frames(), playback.index(), &scene.stage, people);
        let called = rescue.take_events();
        for event in &called {
            eprintln!("scripted event: {event:?}");
        }
        events.extend(called);
    }
    events
}

/// Poses the characters seen through `views` and places the rescue helicopter.
fn apply_scripted(scene: &mut Scene, renderer: &mut Renderer, views: &[Mat4]) {
    if let Some(characters) = &mut scene.characters {
        characters.apply(renderer, views);
    }
    if let Some(rescue) = &mut scene.rescue {
        rescue.apply(renderer);
    }
}

/// The scripted events' sound: their `events` and the rescue helicopter's body.
pub fn scripted_sound(scene: &Scene, events: &[Event]) -> rbr_render::sound::Events {
    rbr_render::sound::events(events, scene.rescue.as_ref().and_then(Helicopter::position))
}

/// Steps the characters to the frame shown (the drive's frames, else `seconds` of viewer time), with the start
/// countdown (live play's HUD2, else the drive's race time from 7 s, ours); returns the scripted events.
fn step_characters(
    characters: &mut Characters,
    playback: Option<&Playback>,
    seconds: f64,
    race: Option<live::RaceHud>,
) -> Vec<Event> {
    match playback {
        Some(playback) => {
            // Live play's HUD is the shown frame's.
            let shown = playback.sample().step;
            let countdown = |sample: &rbr_render::playback::Sample| match race {
                Some(race) => (sample.step == shown).then_some((race.countdown, race.jump_start)),
                None => {
                    let time = ghost::race_time(sample, playback.step_clock());
                    Some((rbr_gameplay::race_clock::COUNTDOWN - time, false))
                }
            };
            characters.follow(playback.frames(), playback.index(), countdown)
        }
        None => characters.step(seconds, None),
    }
    let events = characters.take_events();
    for event in &events {
        eprintln!("scripted event: {event:?}");
    }
    events
}

/// The HUD's values for the frame shown: the live process's gear, engine speed and speed when there is one (the
/// recordings have the speed only), and the controls fed to the frame's step; `ghost` is the time behind the ghost
/// (`ghost::Session::gap`), shown while the race runs.
pub fn readout(
    playback: &Playback,
    live: Option<&Live>,
    ghost: Option<f32>,
    hud: HudOptions,
    fps: Option<f32>,
) -> Readout {
    let sample = playback.sample();
    let [throttle, brake, handbrake, clutch, steering, ..] = sample.control;
    let options = hud;
    let hud = live.map(|l| l.hud);
    let trace = options.parts.shows(Part::Trace).then(|| telemetry::trace(playback.recent(telemetry::TRACE_SECONDS)));
    let splits = live.and_then(|l| l.splits.clone());
    let racing =
        hud.and_then(|h| h.race).is_none_or(|race| race.running) && !splits.as_ref().is_some_and(|s| s.finished);
    Readout {
        time: playback.time(),
        speed: hud.map_or(sample.car.speed(), |h| h.speed),
        mph: options.mph,
        fps,
        gear: hud.map(|h| h.gear_label()),
        rpm: hud.map(|h| h.rpm()),
        throttle,
        brake,
        handbrake,
        clutch,
        steering,
        race: hud.and_then(|h| h.race),
        ghost_gap: ghost.filter(|_| racing),
        splits,
        state: live.map(Live::hud_view).unwrap_or_default(),
        trace: trace.unwrap_or_default(),
        parts: options.parts,
        layout: options.layout,
        pace: options.card,
    }
}

/// The camera at the car start location, looking where the car faces. With `chase`, it is behind the
/// car and looks at it. Without a start location it looks along +z from the origin.
pub fn start_camera(stage: &Stage, chase: bool) -> FreeFly {
    match stage.start {
        Some(pose) if chase => {
            let eye = pose.position - pose.forward * CHASE_DISTANCE + Vec3::Y * CHASE_HEIGHT;
            let target = pose.position + Vec3::Y * CHASE_TARGET_HEIGHT;
            FreeFly::looking_along(eye, target - eye)
        }
        Some(pose) => FreeFly::looking_along(pose.position + Vec3::Y * EYE_HEIGHT, pose.forward),
        None => FreeFly::looking_along(Vec3::ZERO, Vec3::Z),
    }
}

/// The values the dials show for the frame shown: the live process's engine speed, gear, race clock and dashboard when
/// there is one (a recording has the speed only).
fn dial_values(playback: &Playback, live: Option<&Live>) -> dials::Values {
    let hud = live.map(|l| l.hud);
    let view = live.map(|l| l.hud_model.view()).unwrap_or_default();
    let lit = |i: usize| view.lamps.is_some_and(|lamps| lamps[i] != Lamp::Off);
    let [throttle, brake, handbrake, _, steering, ..] = playback.sample().control;
    dials::Values {
        water: view.water,
        boost: view.boost,
        odometer: view.odometer.map(|(m, _)| m),
        to_go: view.odometer.and_then(|(_, to_go)| to_go),
        hot: lit(0),
        engine: lit(2),
        battery: lit(3),
        stalled: lit(4),
        rpm: hud.map_or(0.0, |h| h.rpm()),
        kmh: hud.map_or(playback.sample().car.speed(), |h| h.speed) * 3.6,
        gear: hud.map_or(1, |h| h.gear),
        race_time: hud.and_then(|h| h.race).map_or(0.0, |r| r.time),
        throttle,
        brake,
        handbrake,
        steering,
        shift: hud.and_then(|h| h.shift),
        volts: hud.and_then(|h| h.volts),
        body: view.body,
    }
}

/// Draws the school demo car (viewer-only): the player's own car meshes at the replay's `car` pose, the crew
/// hidden ([`car_lens`] is its camera). `ride` watches from the cockpit, or the bonnet when the car has no cockpit
/// mount; a demonstration is watched from the chase camera.
///
/// The glass and the dials are not updated for the demo: the wipers ride rigidly with the car and the dials keep
/// the standing car's values.
///
/// The game's start orbit replaces the view until the go ([`scripted_camera`]); the caller passes the demo lens
/// instead while the demo plays.
fn draw_demo(scene: &mut Scene, renderer: &mut Renderer, ride: bool, car: &rbr_recording::pose::CarPose) {
    let (Some(playback), Some(mounts)) = (&mut scene.playback, &scene.mounts) else { return };
    let body = playback.model_to_stage(car);
    if ride {
        let view = rbr_render::school_demo::ride_view(mounts);
        playback.interior = view.interior();
        renderer.set_outside_view(!view.interior());
        playback.apply_demo(renderer, car, view.interior());
        if let Some(crew) = &mut scene.crew {
            crew.apply(renderer, body, Default::default());
        }
    } else {
        playback.interior = false;
        renderer.set_outside_view(true);
        playback.apply_demo(renderer, car, false);
        if let Some(crew) = &mut scene.crew {
            crew.apply(renderer, body, Default::default());
        }
    }
}

/// The demo's hint over the HUD: what plays and that Enter skips it.
///
/// The brief's panel stays hidden while the demo plays (the viewer clears the school record before painting it);
/// at the demo's end, or on Enter, the scene returns to the player's car at the start and the brief shows.
pub fn demo_hint(ctx: &egui::Context, ride: bool) {
    let text = if ride { "Ride with Richard Burns · Enter or A: skip" } else { "Demonstration · Enter or A: skip" };
    let screen = ctx.content_rect();
    let panel = egui::Rect::from_center_size(
        egui::Pos2::new(screen.center().x, screen.min.y + 96.0),
        egui::Vec2::new(if ride { 430.0 } else { 340.0 }, 40.0),
    );
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("school demo")));
    painter.rect_filled(panel, 8.0, egui::Color32::from_rgba_premultiplied(10, 10, 12, 235));
    painter.text(
        panel.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(20.0),
        egui::Color32::from_rgb(255, 196, 0),
    );
}
