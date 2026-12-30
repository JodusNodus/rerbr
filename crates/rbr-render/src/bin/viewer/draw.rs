//! Drawing shared by the window, screenshots and replay videos.

use crate::scene::{take_damage, Scene};
use glam::{Mat4, Vec3};
use rbr_lang::t;
use rbr_render::camera::{FreeFly, Lens};
use rbr_render::characters::incar::Crew;
use rbr_render::characters::scripted::Event;
use rbr_render::dials;
use rbr_render::ghost;
use rbr_render::hud::model::Lamp;
use rbr_render::hud::{options, telemetry, Part, Readout};
use rbr_render::live::Live;
use rbr_render::playback::{ChaseLook, Playback, CHASE_DISTANCE, CHASE_HEIGHT, CHASE_TARGET_HEIGHT};
use rbr_render::renderer::Renderer;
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
    playback.reverse = live.hud.car.driveline.gear == 0;
    if let Some(lamps) = live.lamps {
        playback.set_lamps(lamps);
    }
    if live.take_rescue_call() {
        scene.actors.call_rescue();
    }
}

/// The frame's camera and the scripted events: steps the characters and the helicopter to the frame shown
/// ([`rbr_render::actors::Actors::step`], `seconds` of viewer time without a drive), shows the player's `view` under
/// the game's start orbit until the go, the helicam while the helicopter runs and a recovery's camera in its scene
/// (`fixed`: the Camera page shows the view it sets, over all of them), draws the car where that scene has it, clears
/// the anti-aliasing's history on a cut from the last frame's camera (`before`; a recovery's is in the dark, so the
/// eye is adapted at once too) and swings the cameras that follow the car (`looking_back`).
pub fn choose_camera(
    scene: &mut Scene,
    renderer: &mut Renderer,
    view: CarView,
    before: Option<Shown>,
    fixed: bool,
    seconds: f64,
    looking_back: bool,
) -> (Shown, Vec<Event>) {
    let race = scene.live.as_ref().and_then(|l| l.hud.race);
    let events = scene.actors.step(scene.playback.as_ref(), &scene.stage, seconds, race);
    let camera_record = scene.live.as_ref().and_then(|live| live.hud.camera);
    let (heli, recovery, _) = scene.actors.camera();
    let shown = if fixed { Shown::Player(view) } else { Shown::of(view, camera_record, heli, recovery) };
    let (staged, shade) = scene.actors.recovery();
    renderer.set_shade(shade);
    if before.is_some_and(|before| !before.same_camera(shown)) {
        renderer.reset_history();
        if shown == Shown::Recovery || before == Some(Shown::Recovery) {
            renderer.reset_exposure();
        }
    }
    if let Some(playback) = &mut scene.playback {
        playback.stage_car(staged);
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
    let mut span = rbr_render::perf_log::span("world: characters");
    scene.actors.apply(renderer, views);
    if let Some(chart) = &mut scene.chart {
        chart.place(renderer, views[centre]);
    }
    span.next("world: particles");
    draw_particles(scene, renderer, views[centre]);
    span.next("world: car");
    match demo {
        Some((car, ride)) => draw_demo(scene, renderer, ride, car),
        None => draw_car(scene, renderer, shown, lead),
    }
    let driving = scene.orbit.is_none() && demo.map_or(shown.car_view() != CarView::Chase, |(_, ride)| ride);
    let pane = demo.is_none() && shown.car_view().interior() && renderer.enhance().windscreen;
    let windscreen = scene.glass.as_ref().filter(|_| pane).map(|glass| glass.windscreen().normal());
    renderer.set_meter_mount(scene.mounts.as_ref().filter(|_| driving).map(|m| m.cockpit.eye), windscreen);
    span.next("world: ghost and fences");
    if let (Some(ghost), Some(playback)) = (&mut scene.ghost, &scene.playback) {
        ghost.apply(renderer, playback, ghost::hud_time(scene.live.as_ref()), views[centre]);
    }
    if let (Some(drawn), Some(playback)) = (&mut scene.fences, &scene.playback) {
        drawn.draw(renderer, playback, views);
    }
}

/// Turns the cockpit's dials to the frame shown, `dt` seconds on (none: a still frame), and eases the needle meshes that
/// ease ([`draw_car`] turns them).
pub fn update_dials(scene: &mut Scene, renderer: &mut Renderer, dt: Option<f32>) {
    let Some(playback) = scene.playback.as_ref().filter(|_| scene.dials.is_some() || scene.needles.is_some()) else {
        return;
    };
    let values = dial_values(playback, scene.live.as_ref());
    if let Some(needles) = &mut scene.needles {
        needles.ease(&values, dt);
    }
    if let Some(dials) = &mut scene.dials {
        dials.update(&values, dt, renderer);
    }
}

/// Draws the frame's particles, including the rescue helicopter's dust and a recovery's, before the glass, which takes their spray.
fn draw_particles(scene: &mut Scene, renderer: &mut Renderer, view_projection: Mat4) {
    if let (Some(drawn), Some(playback)) = (&mut scene.particles, &scene.playback) {
        if let Some((kind, smoke)) = scene.actors.take_dust() {
            drawn.particles.rescue_smoke(kind, smoke);
        }
        drawn.particles.fall(scene.actors.take_falls());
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
        None => shown.lens(playback, mounts, scene.actors.camera().2, look, fov),
    })
}

/// Draws the glass, crew and car ([`car_lens`] is its camera). Live play (`lead`) turns
/// the wheel to the newest physics step, which can be newer than the displayed frame; a replay turns it with the
/// frame shown, as it draws the car there (its process runs ahead of what is shown, a video's to the drive's end).
fn draw_car(scene: &mut Scene, renderer: &mut Renderer, shown: Shown, lead: bool) {
    let view = shown.car_view();
    let mut span = rbr_render::perf_log::span("car: glass");
    if let (Some(playback), Some(glass)) = (&mut scene.playback, &mut scene.glass) {
        glass.draw(renderer, playback, view.interior(), scene.particles.as_ref().map(|p| &p.particles.spray));
    }
    span.next("car: crew");
    if let (Some(playback), Some(crew)) = (&mut scene.playback, &mut scene.crew) {
        let steer =
            scene.live.as_ref().filter(|_| lead).and_then(|live| live.newest_step()).map(|step| step.steering());
        for (step, seconds) in scene.live.as_mut().map(|live| live.take_calls()).unwrap_or_default() {
            crew.hear(step, seconds);
        }
        show_crew(crew, playback, view, steer, renderer);
    }
    span.next("car: parts");
    let Some(playback) = &mut scene.playback else { return };
    if let Some(needles) = &scene.needles {
        needles.turn(playback, &dial_values(playback, scene.live.as_ref()));
    }
    playback.interior = view.interior();
    renderer.set_outside_view(!view.interior());
    playback.apply(renderer);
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

/// The HUD's values for the frame shown: the live process's gear, engine speed and speed when there is one (the
/// recordings have the speed only), and the controls fed to the frame's step; `ghost` is the time behind the ghost
/// (`ghost::Session::gap`), shown while the race runs.
pub fn readout(
    playback: &Playback,
    live: Option<&Live>,
    ghost: Option<f32>,
    hud: options::Options,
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
        speed: hud.map_or(sample.car.speed(), |h| h.car.speed),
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
        kmh: hud.map_or(playback.sample().car.speed(), |h| h.car.speed) * 3.6,
        gear: hud.map_or(1, |h| h.car.driveline.gear),
        race_time: hud.and_then(|h| h.race).map_or(0.0, |r| r.time),
        throttle,
        brake,
        handbrake,
        steering,
        shift: hud.map(|h| h.car.driveline.shift_points),
        volts: hud.map(|h| h.car.battery),
        oil: hud.and_then(|h| h.car.engine.oil),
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
/// The game's start orbit replaces the view until the go ([`rbr_render::actors::Actors::camera`]); the caller passes the demo lens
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
    let text = if ride { t!("ingame.demo.ride") } else { t!("ingame.demo.demonstration") };
    let at = egui::Pos2::new(ctx.content_rect().center().x, ctx.content_rect().min.y + 96.0);
    hint(ctx, egui::Order::Foreground, at, if ride { 430.0 } else { 340.0 }, text);
}

const YELLOW: egui::Color32 = egui::Color32::from_rgb(255, 196, 0);

/// What a key just set (the wipers' switch), between the HUD's messages and the false-start warning; with a bar along
/// its foot `share` long while a key is held for something.
pub fn notice(ctx: &egui::Context, text: &str, share: Option<f32>) {
    let screen = ctx.content_rect();
    let at = egui::Pos2::new(screen.center().x, screen.min.y + screen.height() * 0.7);
    let (painter, panel) = hint(ctx, egui::Order::Foreground, at, 260.0, text);
    if let Some(share) = share {
        let bar = egui::Vec2::new(panel.width() * share.clamp(0.0, 1.0), 4.0);
        painter.rect_filled(
            egui::Rect::from_min_size(panel.left_bottom() - egui::Vec2::new(0.0, 4.0), bar),
            0.0,
            YELLOW,
        );
    }
}

/// The controllers `names` are gone: over the pause menu it opened and its veil, until they are back.
pub fn lost_notice(ctx: &egui::Context, names: &str) {
    let screen = ctx.content_rect();
    let at = egui::Pos2::new(screen.center().x, screen.min.y + 40.0);
    hint(ctx, egui::Order::Tooltip, at, 260.0, &t!("ingame.not_connected", controllers = names));
}

/// A line of `text` on a panel centred `at`, `width` wide or as wide as the text needs, in the layers of `order` (the
/// menus are in `Foreground`); its painter and the panel.
fn hint(
    ctx: &egui::Context,
    order: egui::Order,
    at: egui::Pos2,
    width: f32,
    text: &str,
) -> (egui::Painter, egui::Rect) {
    let painter = ctx.layer_painter(egui::LayerId::new(order, egui::Id::unique("hint")));
    let font = egui::FontId::new(19.0, rbr_render::fonts::medium());
    let text = painter.layout_no_wrap(text.to_owned(), font, YELLOW);
    let panel = egui::Rect::from_center_size(at, egui::Vec2::new(width.max(text.size().x + 40.0), 40.0));
    painter.rect_filled(panel, 8.0, egui::Color32::from_rgba_premultiplied(10, 10, 12, 235));
    painter.galley(panel.center() - text.size() / 2.0, text, YELLOW);
    (painter, panel)
}
