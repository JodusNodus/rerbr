//! Loading what the viewer shows, and the reports of what loaded.

use crate::args::{Args, HudOptions};
use crate::loading::Step;
use rbr_formats::data::Data;
use rbr_recording::detach::{DoorAngle, PartPose};
use rbr_render::atmosphere::Rain;
use rbr_render::camera::Orbit;
use rbr_render::camera_prefs;
use rbr_render::car::{self, CarReport};
use rbr_render::characters::incar::Crew;
use rbr_render::characters::{self, Characters};
use rbr_render::damage::{Cracks, MeshDamage};
use rbr_render::dials::Dials;
use rbr_render::fences;
use rbr_render::ghost;
use rbr_render::glass;
use rbr_render::hud::model::{CustomKey, HudModel};
use rbr_render::hud::pace;
use rbr_render::hud::school;
use rbr_render::live::{Controls, Live};
use rbr_render::mirrors;
use rbr_render::particles;
use rbr_render::playback::{Drive, Playback};
use rbr_render::relight;
use rbr_render::renderer::{Enhance, Gpu, Renderer};
use rbr_render::school_demo::{self, Demo};
use rbr_render::stage::{self, Mesh, Stage};
use rbr_render::stage_probe::StageProbe;
use rbr_render::upscale;
use rbr_render::views::Mounts;
use rbr_sound::custom_codriver::{self, CustomCoDriver};
use std::path::Path;

/// What the viewer shows: a stage, with the car on it when `--car` names one, or the car alone under
/// an orbit camera.
pub struct Scene {
    pub stage: Stage,
    /// The orbit camera of a car shown alone. `None` uses the free-fly camera of a window.
    pub orbit: Option<Orbit>,
    /// The car is at the start: the start view is the chase view.
    pub chase: bool,
    /// A recorded drive on the car (`--drive`), or the live one (`--live`); the camera follows it.
    pub playback: Option<Playback>,
    pub live: Option<Live>,
    /// The car's fixed camera views, with the playback.
    pub mounts: Option<Mounts>,
    /// The player's camera choices for the car.
    pub cameras: camera_prefs::Session,
    /// The car's force-feedback sensitivities, which the pause menu sets.
    pub ffb: rbr_render::ffb::Session,
    /// The particles a drive throws.
    pub particles: Option<particles::Drawn>,
    /// The stage's characters (`rbr_render::characters`).
    pub characters: Option<Characters>,
    /// The driver and co-driver in the car, with the playback.
    pub crew: Option<Crew>,
    /// The windscreen's water and wipers in the in-car views.
    pub glass: Option<glass::Drawn>,
    /// The rain or snow, as the sky, the particles, the glass and the sound take it.
    pub precipitation: Option<particles::Precipitation>,
    /// The fences a drive goes through.
    pub fences: Option<fences::Drawn>,
    /// The cockpit's working dials, with a drive.
    pub dials: Option<Dials>,
    /// The cockpit's moving needles (`rbr_render::needles`), with a drive.
    pub needles: Option<rbr_render::needles::Needles>,
    pub hud: HudOptions,
    /// The ghost car and the ghost recording, with a drive.
    pub ghost: Option<ghost::Session>,
    /// The school lesson's demonstration or ride (a lesson's drive in the brief state).
    pub school_demo: Option<Demo>,
    /// How much sun gets into the cabin, with the cabin light (`car::cabin::SunIn`).
    pub cabin_sun: Option<car::cabin::SunIn>,
    /// The bulkhead under the windscreen, drawn only in its reflection (`glass::bulkhead`).
    pub bulkhead: Option<Mesh>,
    /// The car's shape the in-car view draws no particles in, with the playback.
    pub cabin_mask: Option<rbr_render::particles::cabin::CabinMask>,
    /// The grass streamed about the eye (`--enhance grass`, [`rbr_render::grass`]).
    pub grass: Option<std::sync::Arc<rbr_render::grass::Field>>,
    /// The stage's roadside (`rbr_render::roadside`), with a drive: the vegetation the body brushes
    /// (`rbr_render::verge`) and, with `echoes`, what the engine's reflections follow.
    pub roadside: Option<rbr_render::roadside::Roadside>,
    /// The engine's reflections follow the roadside (not `--no-roadside`).
    pub echoes: bool,
    /// The stage's lamps (`rbr_render::stage_lamps`).
    pub stage_lamps: Vec<rbr_render::stage_lamps::StageLamp>,
}

impl Scene {
    /// The renderer for the scene: its stage, the car, the weather's rain or snow and the live drive's scenery poses.
    /// `progress` takes the share of the stage's meshes made ([`Renderer::with_progress`]).
    pub fn renderer(
        &self,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        enhance: Enhance,
        render_scale: f32,
        progress: &mut dyn FnMut(f32),
    ) -> Renderer {
        // The stage's pipelines thatch the ground under the grass only where it grows (`GRASS` in `shader.wgsl`).
        let enhance = Enhance { grass: self.grass.as_ref().map(|field| field.level), ..enhance };
        let mut renderer = Renderer::with_progress(gpu, format, &self.stage, enhance, progress);
        renderer.set_render_scale(render_scale);
        if let Some(playback) = &self.playback {
            let crew: Vec<usize> = self.crew.iter().flat_map(|crew| crew.slots()).collect();
            renderer.set_car(&playback.car_meshes(), &crew);
        }
        renderer.set_stage_lamps(&self.stage_lamps);
        renderer.set_precipitation(self.precipitation);
        renderer.set_cabin_sun(self.cabin_sun.clone());
        renderer.set_cabin_mask(self.cabin_mask);
        if let Some(index) = self.bulkhead.as_ref().and_then(|b| self.stage.meshes.iter().position(|m| m == b)) {
            renderer.set_reflected_only(index);
        }
        if let Some(grass) = &self.grass {
            renderer.set_grass(grass.clone());
        }
        if let Some(live) = &self.live {
            renderer.set_interactive_poses(&live.interactive_poses);
        }
        renderer
    }
}

/// [`load_scene`], with its report, at the `--at` frame.
pub fn load(args: &Args, data: &Data, progress: &mut dyn FnMut(Step)) -> Result<Scene, String> {
    let mut scene = std::thread::scope(|scope| load_scene(scope, args, data, progress))?;
    // The car's textures, once its sets and dials are in the stage.
    if let Some(dir) = &args.textures {
        let replaced = scene.stage.apply_texture_pack(dir, |set| set == stage::TextureSet::Car);
        eprintln!("texture pack {}: {replaced} car textures replaced", dir.display());
    }
    if let Some(dir) = &args.upscale {
        match upscale::Upscaler::find(dir) {
            Some(upscaler) => {
                let mut stage_textures = upscale::stage_textures(&scene.stage);
                // A stage too large upscaled keeps its own textures; its car is still upscaled.
                let size = upscale::stage_size(&scene.stage.textures, &stage_textures);
                if size > upscale::STAGE_BUDGET {
                    let gb = |bytes: u64| bytes as f64 / (1u64 << 30) as f64;
                    eprintln!(
                        "upscale: the stage's textures would take {:.1} GB upscaled, over {:.0} GB: kept as they are",
                        gb(size),
                        gb(upscale::STAGE_BUDGET)
                    );
                    stage_textures.clear();
                }
                // The in-car view's sharper in a 4K frame, by `--size` (the launcher's choice, fullscreen too).
                let interior = scene.playback.as_ref().map(|p| p.interior_textures(&scene.stage)).unwrap_or_default();
                let height = args.size.map_or(720, |(_, height)| height) as f32 * args.render_scale;
                let interior_max = upscale::interior_max(height as u32);
                let pick = |key: stage::TextureRef| match () {
                    _ if interior.contains(&key) => Some(interior_max),
                    _ if key.set == stage::TextureSet::Car => Some(upscale::MAX),
                    _ => stage_textures.get(&key).copied(),
                };
                let mut told = |done, total| progress(Step::Upscale { done, total });
                let cache = dir.join(upscale::CACHE);
                let replaced = upscale::apply(&mut scene.stage.textures, pick, &upscaler, &cache, &mut told);
                eprintln!("upscale: {replaced} car and stage textures upscaled ({})", upscale::MODEL);
            }
            None => {
                eprintln!(
                    "upscale: no upscaler in {} (or RBR_UPSCALER, upscaler/ beside the viewer); textures as they are",
                    dir.display()
                )
            }
        }
    }
    rbr_btb::phases::mark("viewer: scene loaded (cars, upscale)");
    report_load(&scene.stage);
    match (args.at, &mut scene.playback, &scene.live) {
        (Some(step), Some(playback), None) => playback.seek_to_step(step),
        // A live screenshot shows its last frame, `--at` payloads after the first; a `--sequence` ends on it.
        (Some(_), Some(playback), Some(_)) => {
            let back = (args.sequence.max(1) as isize - 1) * args.sequence_step.max(0);
            playback.step(playback.samples().len() as isize - 1 - back - playback.index() as isize)
        }
        _ => {}
    }
    Ok(scene)
}

/// The stage (or the car alone) with the car on it, telling `progress` each [`Step`] as it starts. The car is loaded
/// after the stage's textures, which [`Stage::load_textures`] replaces; the live process starts on a thread of `scope`
/// meanwhile.
fn load_scene<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    args: &'env Args,
    data: &'env Data,
    progress: &mut dyn FnMut(Step),
) -> Result<Scene, String> {
    let error = |e: car::Error| e.to_string();
    let car_key = args.pack_car.key.clone().or_else(|| args.car.as_deref().map(camera_prefs::car_key));
    let started = args.live.as_deref().map_or([100; 3], rbr_render::ffb::started);
    let ffb = rbr_render::ffb::Session::load(args.bindings_file.as_deref(), car_key.clone(), &args.ffb, started);
    let cameras = camera_prefs::Session::load(args.cameras.as_deref(), car_key);
    if (args.drive.is_some() || args.live.is_some()) && (args.stage.is_none() || args.car.is_none()) {
        return Err("--drive and --live need a stage and --car".to_owned());
    }
    if args.live.is_some() && args.drive.is_some() {
        return Err("--live takes no --drive".to_owned());
    }
    if args.view.is_some() && args.drive.is_none() && args.live.is_none() {
        return Err("--view needs --drive or --live".to_owned());
    }
    if (args.ghost.is_some() || args.save_ghost.is_some()) && args.drive.is_none() && args.live.is_none() {
        return Err("--ghost and --save-ghost need --drive or --live".to_owned());
    }
    if args.best_ghost.is_some() && args.live.is_none() {
        return Err("--best-ghost needs --live".to_owned());
    }
    match (&args.stage, &args.car) {
        (None, Some(name)) => {
            progress(Step::Car);
            let mut car = car::load(data, name, car::placement_at(None), car::Set::Exterior, false).map_err(error)?;
            if args.enhance.cabin {
                car.add_inner_glass();
            }
            damage_static(&mut car, args);
            let car = car.at_rest();
            let (lo, hi) = car.bounds().ok_or("the car has no geometry")?;
            let orbit = Orbit::framing(lo, hi, args.fov);
            let (stage, report) = car.into_stage(args.selection);
            report_car(&report);
            Ok(Scene {
                stage,
                orbit: Some(orbit),
                chase: false,
                playback: None,
                live: None,
                mounts: None,
                cameras: camera_prefs::Session::default(),
                ffb: Default::default(),
                particles: None,
                characters: None,
                crew: None,
                glass: None,
                precipitation: None,
                fences: None,
                dials: None,
                needles: None,
                hud: args.hud,
                ghost: None,
                school_demo: None,
                cabin_sun: None,
                bulkhead: None,
                cabin_mask: None,
                grass: None,
                roadside: None,
                echoes: args.roadside,
                stage_lamps: Default::default(),
            })
        }
        (stage_name, car_name) => {
            let name = stage_name.as_deref().unwrap_or(stage::DEFAULT_STAGE);
            let maps = data.install().join("Maps");
            progress(Step::Stage);
            let mut stage = stage::load(&maps, name, args.selection).map_err(|e| e.to_string())?;
            let grass = args.enhance.grass.filter(|_| args.enhance.lighting);
            // The grass field needs the surfaces marked; so does a converted stage's road sheen (the roads only).
            if grass.is_some() || (args.enhance.lighting && stage.has_sheen()) {
                stage.mark_surfaces(&maps, grass.is_some());
            }
            rbr_btb::phases::mark("viewer: stage load + mark surfaces");
            stage.atmosphere.fog = args.fog;
            stage.atmosphere.clouds = args.clouds;
            // The rain or snow, decided once: `--precipitation`, else with `--enhance particles` ours by the road's
            // wetness (`Rain::of_weather`), else the game's by the section's preset (`Precipitation::of`). The sky, the
            // particles, the glass and the sound all take it ([`Scene::precipitation`]). Ours falls from an overcast
            // sky, whatever the section's (its sun stayed out over it), unless `--clouds` says otherwise.
            stage.atmosphere.rain = args.precipitation.or_else(|| {
                let section = stage.atmosphere.section.as_deref();
                args.enhance.particles.then(|| Rain::of_weather(section, stage.selection.weather))
            });
            if args.enhance.particles && stage.atmosphere.rain.is_some_and(|rain| rain != Rain::None) {
                stage.atmosphere.clouds = args.clouds.or(Some(rbr_render::atmosphere::Clouds::Heavy));
            }
            // The sun's shadows take the light maps' place (`sun_shadow.w` in `shader.wgsl`): not loaded.
            if args.enhance.lighting {
                stage.texture_names.retain(|texture, _| texture.set != stage::TextureSet::Shadow);
            }
            stage.load_textures(&maps).map_err(|e| e.to_string())?;
            let day_clock = Some(light(args, &mut stage, name));
            rbr_btb::phases::mark("viewer: day light");
            if let Some(dir) = &args.textures {
                let replaced = stage.apply_texture_pack(dir, |_| true);
                eprintln!("texture pack {}: {replaced} stage textures replaced", dir.display());
            }
            if args.enhance.decals {
                rbr_render::decals::blend_ground_decals(&mut stage);
            }
            let stage_lamps = rbr_render::stage_lamps::take(&mut stage);
            if !stage_lamps.is_empty() {
                eprintln!("stage lamps: {}", stage_lamps.len());
            }
            let grass = grass.and_then(|level| rbr_render::grass::add(&mut stage, level)).map(|field| {
                eprintln!("grass: {} ground triangles", field.triangles());
                std::sync::Arc::new(field)
            });
            rbr_btb::phases::mark("viewer: stage lamps, grass field build");
            progress(Step::Characters);
            let mut characters = load_characters(data, name, &mut stage, args);
            // Before the car: the playback keeps the car's mesh indices.
            let fences = if args.fences { fences::load(data, &mut stage) } else { None };
            let (mut playback, mut live, mut mounts, mut crew, mut car_bounds, mut ghost, mut dials) =
                (None, None, None, None, None, None, None);
            let mut needles = None;
            let mut school_demo = None;
            let mut roadside = None;
            let mut cabin_sun = None;
            let mut tints = glass::Tints::default();
            let mut bulkhead = None;
            if let Some(car_name) = car_name {
                match (&args.drive, &args.live) {
                    (None, None) => {
                        progress(Step::Car);
                        let mut car = car::load(
                            data,
                            car_name,
                            car::placement_at(stage.start),
                            car::Set::Exterior,
                            lit(&day_clock),
                        )
                        .map_err(error)?;
                        car.set_headlamp_year(args.car_year.filter(|_| args.enhance.lighting));
                        damage_static(&mut car, args);
                        report_car(&car.at_rest().add_to_stage(&mut stage));
                    }
                    (drive, command) => {
                        if command.is_some() {
                            progress(Step::Physics);
                        }
                        let command = command.as_deref().map(|command| with_start_time(command, day_clock.as_ref()));
                        // The live process boots and steps to its `--at` frames while the car loads, and the stage's
                        // collision probe loads.
                        let started = scope.spawn(move || match (drive, command) {
                            (Some(path), _) => {
                                let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                                Ok((None, Drive::parse(&bytes)?, Vec::new(), None))
                            }
                            (None, Some(command)) => start_live(args, data, &command)
                                .map(|(process, drive, detached, demo)| (Some(process), drive, detached, demo)),
                            (None, None) => unreachable!(),
                        });
                        let probe = scope.spawn(|| StageProbe::load(data, name).map(std::sync::Arc::new));
                        progress(Step::Car);
                        let mut car =
                            car::load(data, car_name, car::placement_at(None), car::Set::Exterior, lit(&day_clock))
                                .map_err(error)?;
                        car.set_headlamp_year(args.car_year.filter(|_| args.enhance.lighting));
                        if args.enhance.cabin {
                            car.add_inner_glass();
                        }
                        let (model, damage) = (car.meshes.clone(), car.damage.clone());
                        let (lamp_points, (lo, hi)) =
                            (car.lamp_points.clone(), car.bounds().ok_or("the car has no geometry")?);
                        report_car(&car.add_to_stage(&mut stage));
                        // Both sets are in the stage before the playback looks up their meshes: adding sorts it.
                        let cabin = args.enhance.cabin.then_some(model.as_slice());
                        let (mut interior, mut interior_damage, sun_in, window_tints, under_glass) =
                            add_interior(data, car_name, &mut stage, cabin, args.enhance.windscreen, lit(&day_clock))?;
                        (cabin_sun, tints, bulkhead) = (sun_in, window_tints, under_glass);
                        car::follow_dents(&interior, &mut interior_damage, &model, &damage);
                        let rsf = args
                            .pack_car
                            .model
                            .as_deref()
                            .filter(|_| args.dials)
                            .and_then(|model| rbr_formats::car_pack::root_of(model).ok());
                        dials = rsf.as_deref().and_then(|root| load_dials(root, data.install(), car_name, &mut stage));
                        needles = rbr_render::needles::Needles::load(data, car_name).filter(|_| args.dials);
                        if let Some(needles) = &needles {
                            eprintln!("needles: {} turned", needles.len());
                        }
                        for _ in 1..args.gauge_mode {
                            dials.iter_mut().for_each(Dials::next_mode);
                        }
                        if let Some(root) = rsf.as_deref().filter(|_| args.enhance.cabin && dials.is_some()) {
                            mark_gauges(root, car_name, &mut stage, &mut interior);
                        }
                        // Before the mirrors are marked: marking copies their vertices where they are, so the views
                        // stay the same.
                        let mut car_mounts = Mounts::load(data, car_name, lo, hi, &model, &interior)?;
                        let mirrors = args.enhance.mirrors.then(|| {
                            let eye = car_mounts.cockpit.eye;
                            let found = mirrors::add(&mut stage, &mut interior, &mut interior_damage, eye);
                            eprintln!(
                                "mirrors: {} found, {} face sets not flat",
                                found.mirrors.len(),
                                found.unfitted.len()
                            );
                            found.mirrors
                        });
                        crew = load_crew(data, car_name, &mut stage, args);
                        // With the `--at` frames that first list a detached part (`start_live`).
                        let (process, drive, detaching, demo) =
                            started.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
                        live = process;
                        school_demo = demo;
                        let mut loaded = Playback::load(data, car_name, &stage, &model, &damage, drive)?;
                        let probe = probe.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                        roadside = Some(rbr_render::roadside::Roadside::load(data, name, probe.clone()));
                        if let Some(characters) = &mut characters {
                            characters.set_probe(probe.clone());
                        }
                        loaded.set_probe(probe);
                        loaded.chase_fov = args.chase_fov;
                        loaded.add_interior(&stage, &interior, &interior_damage)?;
                        if args.hide_wheel {
                            let wheel =
                                car::node_place(data, car_name, "i_steeringwheel").map_err(|e| e.to_string())?;
                            if wheel.is_none() {
                                eprintln!("viewer: {car_name} has no i_steeringwheel, its wheel stays");
                            }
                            loaded.hide_wheel = wheel.is_some();
                        }
                        loaded.set_mirrors(mirrors.unwrap_or_default());
                        loaded.set_lamp_points(lamp_points);
                        loaded.headlights = rbr_render::lights::Headlights::at_start(lit(&day_clock));
                        if let Some(zones) = &args.damage {
                            loaded.set_damage(zones);
                        }
                        for &(code, index) in &args.cracks {
                            loaded.on_damage(code, index);
                        }
                        if let Some(process) = &mut live {
                            for (frame, poses, doors) in &detaching {
                                loaded.step(frame - loaded.index() as isize);
                                loaded.set_door_angles(doors);
                                loaded.set_detached(poses);
                            }
                            take_damage(&mut loaded, process);
                        }
                        // The rally school's judged replay: watching a replay (`--replay`) of a school lesson
                        // (its live command carries `--school N`) races Richard's ghost for the lesson
                        // (`Ghosts\rse<N>.gho`), unless `--ghost` names one. A live lesson drive keeps no ghost.
                        let options = ghost::Options {
                            play: args.ghost.as_deref(),
                            save: args.save_ghost.as_deref(),
                            best: args.best_ghost.as_deref(),
                            weather: args.ghost_weather,
                            live: live.is_some(),
                            memory: school_ghost(data, args),
                        };
                        ghost = Some(ghost::Session::load(data, &mut stage, name, car_name, &loaded, options)?);
                        cameras.apply(&mut car_mounts, &mut loaded);
                        playback = Some(loaded);
                        mounts = Some(car_mounts);
                        car_bounds = Some((lo, hi));
                    }
                }
            }
            progress(Step::Particles);
            let mut particles = match (&playback, car_name) {
                (Some(_), Some(car)) if args.particles => particles::Drawn::load(data, &stage, Some(car)),
                _ => None,
            };
            if let (Some(drawn), true) = (&mut particles, args.enhance.marks) {
                drawn.particles.lay_tyre_marks();
            }
            // The particles hold the collision ground they use; the stage keeps none.
            stage.collision = None;
            // A recording's lamps and tyre payloads, when given (`particles::sidecar`).
            if let (Some(_), Some(playback)) = (&args.drive, &mut playback) {
                let recorded = particles::sidecar::events();
                playback.set_recorded_lamps(&particles::recorded_lamps(&recorded));
                if let Some(drawn) = &mut particles {
                    drawn.particles.set_recorded(recorded);
                }
            }
            let section = stage.atmosphere.section.as_deref();
            // The particles took it at load, so the file's emitters decide snow or rain.
            let precipitation = particles.as_ref().map_or_else(
                || particles::Precipitation::resolve(stage.atmosphere.rain, section, true, true),
                |p| p.particles.precipitation(),
            );
            // The renderer draws the rain and snow itself under `--enhance particles`.
            if let (Some(drawn), true) = (&mut particles, args.enhance.particles) {
                drawn.particles.drop_weather();
                drawn.particles.light_chimneys();
                drawn.particles.use_wheel_spray(
                    args.enhance.wet,
                    args.enhance.wet && matches!(stage.selection.weather, rbr_render::stage::Weather::Wet),
                );
            }
            let glass = match (&mut playback, car_name) {
                (Some(playback), Some(car)) => {
                    let dust = particles.as_ref().map_or(particles::wheel_spray::NEUTRAL_DUST, |p| p.particles.dust());
                    let mud = glass::Mud::of(dust, stage.selection.weather.wetness());
                    glass::Drawn::load(data, car, precipitation, playback, args.wipers, &tints, mud)
                }
                _ => None,
            };
            if let Some(characters) = &mut characters {
                characters.locate(&stage);
                if let (Some(glass), Some(playback)) = (&glass, &playback) {
                    characters.set_windscreen(glass.windscreen().clone(), playback.model_to_car());
                }
            }
            if let Some(crew) = &mut crew {
                crew.locate(&stage);
            }
            let fences = fences
                .zip(car_bounds)
                .and_then(|(loaded, car)| fences::Drawn::new(loaded, &stage, car))
                .zip(car_name.as_deref().zip(playback.as_ref()))
                .map(|(drawn, (car, playback))| drawn.with_car_and_wind(data, car, name, playback));
            let cabin_mask = car_bounds
                .zip(mounts.as_ref())
                .map(|((lo, hi), m)| rbr_render::particles::cabin::CabinMask::new(lo, hi, m.cockpit.eye));
            Ok(Scene {
                stage,
                orbit: None,
                chase: car_name.is_some(),
                playback,
                live,
                mounts,
                cameras,
                ffb,
                particles,
                characters,
                crew,
                glass,
                precipitation,
                fences,
                dials,
                needles,
                hud: args.hud,
                ghost,
                school_demo,
                cabin_sun,
                bulkhead,
                cabin_mask,
                grass,
                roadside,
                echoes: args.roadside,
                stage_lamps,
            })
        }
    }
}

/// An `--at` frame, the detached parts' poses it first lists, and the doors' hinge angles then.
type Detaching = (isize, Vec<PartPose>, Vec<DoorAngle>);

/// The live process (`--live`) and its drive: the first frame, then the `--at` frames, with the frames that first list
/// a detached part, so that it starts where its body left the car. A screenshot steps the process in lockstep
/// (`Live::lockstep`), a window drives it in real time. A replay's screenshot reads the replay back to back in real
/// time (`--replay-pace free`): lockstep's `--frames -` takes no `--replay` beside it.
/// The live command with the start board's clock at the hour the stage is drawn at (`--start-time`), unless it names
/// one or races a championship stage (the season's clock).
fn with_start_time(command: &[String], clock: Option<&relight::Clock>) -> Vec<String> {
    let mut command = command.to_vec();
    let named = command.iter().any(|a| a == "--start-time" || a == "--championship");
    if let (Some(clock), false) = (clock, named) {
        let minutes = (clock.start * 60.0).round() as u32 % (24 * 60);
        command.extend(["--start-time".to_owned(), format!("{}:{:02}", minutes / 60, minutes % 60)]);
    }
    command
}

fn start_live(
    args: &Args,
    data: &Data,
    command: &[String],
) -> Result<(Live, Drive, Vec<Detaching>, Option<Demo>), String> {
    // Watching a replay serves its frames, not the viewer's payloads, so lockstep's `--frames -` (which takes no
    // `--replay`) cannot step it: the replay runs back to back, its answers read to `--at`.
    let replay = command.iter().any(|a| a == "--replay");
    if replay && args.at_drive.is_some() {
        return Err("--at-drive takes no --replay (the replay drives)".to_owned());
    }
    let mut process = match &args.screenshot {
        Some(_) if !replay => Live::lockstep(command)?,
        Some(_) => Live::spawn(command)?,
        None if args.at.is_some() || args.at_drive.is_some() => {
            return Err("--at and --at-drive with --live need --screenshot".to_owned());
        }
        None => Live::spawn(command)?,
    };
    process.hud_model = HudModel::with_stack(args.hud.stack);
    use_custom_hud(&mut process, args, data, command);
    let first = process.first_frame()?;
    // A school lesson's drive opens on the brief: its demonstration or ride plays there (viewer-only).
    let demo = process
        .hud_model
        .view()
        .school
        .filter(|school| school.phase == school::Phase::Brief)
        .and_then(|school| rbr_school::Lesson::new(school.lesson))
        .and_then(|lesson| Demo::load(data, lesson));
    if let Some(demo) = &demo {
        eprintln!(
            "school demo: lesson {} ({}) {:.1} s{}",
            demo.lesson().index(),
            if demo.ride() { "ride" } else { "demonstration" },
            demo.duration(),
            if demo.ride() { ", the confirm ends it" } else { "" },
        );
    }
    let mut drive = process.parse(&first)?;
    // A school lesson's drive resolves its failed end's reasons through the English table (unknown keys
    // are skipped at the panel; without it the verdict shows no reasons).
    if process.hud_model.view().school.is_some() {
        match rbr_formats::strings::english(data) {
            Ok(strings) => process.hud_model.set_school_strings(strings),
            Err(e) => eprintln!("school reasons unavailable: {e}"),
        }
    }
    // `--at N`: N more frames with no keys pressed, before the screenshot; with `--at-drive` each frame sends the
    // recording's control of the step it feeds, so the first one goes through the countdown's frames, which step nothing.
    // A replay's `--at N` reads its next N answers instead: the replay drives, each answer standing for its periods.
    let (mut stepped, mut seen, mut detaching) = (0, Vec::new(), Vec::new());
    if replay {
        if args.at.unwrap_or(0) > 0 {
            process.resume();
        }
        for k in 0..args.at.unwrap_or(0) {
            let Some((frame, _)) = process.next_answer() else {
                return Err(format!("the replay ends before --at {} (after {k} frames)", args.at.unwrap_or(0)));
            };
            drive.extend(process.parse(&frame)?);
            if process.detached.iter().any(|p| !seen.contains(&p.part)) {
                seen.extend(process.detached.iter().map(|p| p.part));
                detaching.push((k as isize + 1, process.detached.clone(), process.doors.clone()));
            }
        }
        return Ok((process, drive, detaching, demo));
    }
    let recorded = match &args.at_drive {
        Some(path) => recorded_controls(path)?,
        None => Vec::new(),
    };
    let neutral = Controls::default().payload();
    for k in 0..args.at.unwrap_or(0) {
        let frame = process.step_payload_periods(recorded.get(stepped).unwrap_or(&neutral), args.at_periods)?;
        stepped += rbr_recording::Frames::new(&frame).map(|f| f.map_or(0, |f| f.substeps as usize)).sum::<usize>();
        drive.extend(process.parse(&frame)?);
        if process.detached.iter().any(|p| !seen.contains(&p.part)) {
            seen.extend(process.detached.iter().map(|p| p.part));
            detaching.push((k as isize + 1, process.detached.clone(), process.doors.clone()));
        }
    }
    Ok((process, drive, detaching, demo))
}

/// The school lesson's judged-replay ghost for a replay watch: Richard's `rse<N>.gho` stream when the viewer
/// watches a replay (`--replay`) whose live command carries `--school N`, and no explicit `--ghost` names one.
/// A live lesson drive is vanilla (no replay, no ghost). `None` with one log line when the lesson has no ghost file.
fn school_ghost(data: &Data, args: &Args) -> Option<(String, (u32, u32, rbr_formats::ghost::Stream))> {
    let lesson = school_demo::judged_lesson(
        args.live.as_deref().unwrap_or_default(),
        args.replay.is_some(),
        args.ghost.is_some(),
    )?;
    match school_demo::ghost(data, lesson) {
        Some((map, car, stream)) => Some((format!("rse{}.gho", lesson.index()), (map, car, stream))),
        None => {
            eprintln!(
                "school ghost: lesson {} has no {}; racing without one",
                lesson.index(),
                school_demo::ghost_name(lesson)
            );
            None
        }
    }
}

/// Whether the car's lamps light the stage, so its car-parts light options are on: the sun below
/// [`relight::LAMPS_FROM`], where the lamps start ramping, dusk included.
fn lit(clock: &Option<relight::Clock>) -> bool {
    clock.as_ref().is_some_and(|clock| clock.daylight(clock.start).lamps > 0.0)
}

/// The stage's light and the clock that moves it on (`rbr_render::relight`): relit at `--clock`'s time or `--sun`'s
/// moment, else under the bake's own sun (`relight::own_sun`). `--no-relight` keeps the baked light.
fn light(args: &Args, stage: &mut Stage, name: &str) -> relight::Clock {
    let bake = relight::fit(stage);
    eprintln!(
        "relight: bake sun {:.3}, strength {:.3}, r {:.3}, open {:.3}",
        bake.bake_sun, bake.strength, bake.r, bake.open
    );
    stage.atmosphere.sun_direction = relight::own_sun(&bake, stage.atmosphere.sun_direction);
    // The clock and the relight anchor on the stage's own sun (the section's where the fit does not hold).
    let bake = relight::Relight { bake_sun: -stage.atmosphere.sun_direction, ..bake };
    // Every stage draws through the relight (`relit` in `shader.wgsl`).
    stage.atmosphere.relight = args.relight.then_some(bake);
    let (map, letter) = clock_stage(name);
    let letter = stage.atmosphere.section.as_deref().map_or(letter, section_letter);
    let base = stage.atmosphere.clone();
    let (at, country, stage_name, snow) = &args.stage_place;
    let site = relight::site(map, *at, country.as_deref(), stage_name, *snow);
    // `--clock` wins, then `--sun`, then a championship or start-time command's own clock (the bake's, as before), then
    // the time of day the section's comment or the stage's name states, else the bake's hour.
    let own_clock = args.live.as_ref().is_some_and(|c| c.iter().any(|a| a == "--start-time" || a == "--championship"));
    let sun = args.sun.filter(|_| args.clock.is_none());
    let stated = base.stated_time.filter(|_| args.clock.is_none() && sun.is_none() && !own_clock);
    let start = args.clock.or(sun.map(|moment| moment.hour(site)));
    let start = start.or(stated.map(|(word, _)| relight::stated_hour(word, site)));
    let mut clock = relight::Clock::new(base, bake, site, letter, start, args.relight).physical(args.enhance.lighting);
    if let Some(moment @ (relight::Moment::Best | relight::Moment::Golden)) = sun {
        let started = std::time::Instant::now();
        let sunlit = rbr_render::sunlit::Sunlit::of(stage);
        let found = |toward| sunlit.share(toward);
        let fixed = sunlit.share(clock.daylight(clock.start).toward);
        let (hour, share) = if moment == relight::Moment::Best { clock.best(found) } else { clock.golden(found) };
        eprintln!(
            "{} light: {:.0}% of the road sunlit at {hour:.2} h, {:.0}% at {:.2} h with the sun at its fixed place ({} ms)",
            moment.word(),
            share * 100.0,
            fixed * 100.0,
            clock.start,
            started.elapsed().as_millis()
        );
        clock.start = hour;
    }
    let (mut atmosphere, day) = clock.atmosphere();
    // A fixed sun for comparisons against another renderer's frames (`RBR_SUN_AT=elevation,compass`, degrees), on a
    // stage that states its north: the light stays the clock's.
    let fixed = std::env::var("RBR_SUN_AT").ok().and_then(|v| {
        match v.split(',').map(|n| n.trim().parse::<f32>()).collect::<Result<Vec<_>, _>>() {
            Ok(at) if at.len() == 2 => Some((at[0], at[1])),
            _ => None,
        }
    });
    if let (Some((up, compass)), Some(north)) = (fixed, atmosphere.north) {
        atmosphere.sun_direction = -relight::compass_sun(north, up, compass);
        atmosphere.sun_elevation = Some(up);
        eprintln!("clock: sun fixed at {up:.1} degrees up, compass {compass:.1} (RBR_SUN_AT)");
    }
    let source = match (args.clock, sun) {
        (Some(_), _) => "clock",
        (None, Some(moment)) => moment.word(),
        (None, None) => stated.map_or("bake", |(_, from)| from.label()),
    };
    eprintln!(
        "clock: {:.1} h from the {source}, sun {:.1} degrees up, bake at {:.1} h ({letter}), light {:.2}, ambient {:.2}",
        clock.start, day.elevation, clock.bake_hour, day.sun, day.ambient
    );
    stage.atmosphere = atmosphere;
    clock
}

/// The HUD follows the custom co-driver's fired calls instead of the stage's notes when a custom voice calls the
/// notes (`--codriver-mod` without `--no-codriver`): the choice the sound starts with (`start_sound`), stepped
/// without an audio device, so the screen follows the voice even when the sound is off. On an error (on stderr)
/// the 1.02 notes stay.
pub(crate) fn use_custom_hud(process: &mut Live, args: &Args, data: &Data, command: &[String]) {
    let Some(stage) = args.stage.as_deref() else { return };
    if args.builtin_codriver {
        if !args.codriver {
            return;
        }
        let load = || {
            let dls = custom_codriver::stage_notes(data, stage)?;
            rbr_sound::builtin::load_for_hud(dls, crate::args::callout_time(command))
        };
        return use_hud_driver(process, rbr_sound::builtin::VOICE, load);
    }
    let Some(m) = args.codriver_mod.as_ref().filter(|_| args.codriver) else { return };
    let Some(choice) = m.choice() else { return };
    let load = || {
        let dls = if choice.notes.is_none() { custom_codriver::stage_notes(data, stage)? } else { Vec::new() };
        CustomCoDriver::load_for_hud(&choice, dls, crate::args::callout_time(command))
    };
    let voice = choice.voice.clone();
    use_hud_driver(process, &voice, load)
}

/// Steps the loaded driver only for its fired calls, so the screen follows the voice without an audio device. On an
/// error (on stderr) the 1.02 notes stay.
fn use_hud_driver(process: &mut Live, voice: &str, load: impl FnOnce() -> Result<CustomCoDriver, String>) {
    let driver = match load() {
        Ok(driver) => driver,
        Err(e) => return eprintln!("viewer: custom HUD: {e}"),
    };
    let keys: Vec<CustomKey> = driver
        .notes()
        .iter()
        .filter_map(|note| Some(CustomKey { distance: note.distance, symbol: pace::custom_symbol(note)? }))
        .collect();
    eprintln!("viewer: custom HUD: {} notes ({voice})", keys.len());
    process.set_custom(driver, keys);
}

/// The stage's characters, with their meshes in `stage`; `None` (reported) when they do not load.
fn load_characters(data: &Data, name: &str, stage: &mut Stage, args: &Args) -> Option<Characters> {
    let options = characters::load::Options { birdstrike: args.birdstrike, seed: args.seed };
    match Characters::load_with(data, name, stage, options) {
        Ok(mut characters) => {
            characters.set_rescue_step(args.rescue_at);
            let r = &characters.report;
            eprintln!(
                "characters: {} of {} items placed ({} other group variants, {} declined by Load, {} scripted events), \
                 failed {:?}, unmodelled calls {:?}",
                r.spawned, r.items, r.other_variant, r.declined, r.scripted, r.failed, r.unknown_calls
            );
            Some(characters)
        }
        Err(e) => {
            eprintln!("characters: not loaded: {e}");
            None
        }
    }
}

/// The car's driver and co-driver, with their meshes in `stage`; `None` (reported) when they do not load. The wheel
/// turns as the player's: live, the rotation set on it, else the car's lock (`--car-lock`), else the game's.
fn load_crew(data: &Data, car: &str, stage: &mut Stage, args: &Args) -> Option<Crew> {
    let mut crew = Crew::load(data, car, stage).map_err(|e| eprintln!("crew: not loaded: {e}")).ok()?;
    if let Some(degrees) = args.ffb.rotation.filter(|_| args.live.is_some()).or(args.car_lock) {
        crew.set_wheel_lock(degrees);
    }
    Some(crew)
}

/// The car's working dials, reported; `None` when it has no gauges. From the RBRHUD beside the car's RSF install
/// `root`, else the game install's `install`: a pack copied into ReRBR's own folder has none beside it, the install's
/// is read in place.
fn load_dials(root: &Path, install: &Path, car: &str, stage: &mut Stage) -> Option<Dials> {
    let root = [root, install].into_iter().find(|r| rbr_formats::rbrhud::variant(r, car).is_some())?;
    let (dials, skipped) = Dials::load(root, car, stage);
    for skip in &skipped {
        eprintln!("dials: config not drawn: {skip:?}");
    }
    if dials.is_some() {
        eprintln!("dials: RBRHUD gauges of {car} drawn");
    }
    dials
}

/// A car without a drive dented and cracked as `--damage` and `--crack` say.
fn damage_static(car: &mut car::Car, args: &Args) {
    if let Some(zones) = &args.damage {
        car.dent(zones);
    }
    let mut cracks = Cracks::new(car.windows());
    for &(code, index) in &args.cracks {
        cracks.on_damage(code, index);
    }
    car.crack(&cracks);
}

/// The interior set's meshes, what damage does to them, with the cabin light how much sun gets into the cabin, what its
/// windows let through, and with the windscreen's effects the bulkhead in its reflection.
type Interior = (Vec<Mesh>, Vec<MeshDamage>, Option<car::cabin::SunIn>, glass::Tints, Option<Mesh>);

/// Adds the car's interior set, for the in-car views, to `stage` and returns its meshes and what damage does to them.
/// With the cabin light, `exterior`, the exterior set's meshes, shade it (`car::cabin`), and it returns how much sun
/// gets into the cabin. With the windscreen's effects it adds the bulkhead under the glass after the cabin light's bake,
/// for the windscreen's reflection only (`glass::bulkhead`).
fn add_interior(
    data: &Data,
    car_name: &str,
    stage: &mut Stage,
    exterior: Option<&[Mesh]>,
    windscreen: bool,
    lit: bool,
) -> Result<Interior, String> {
    let mut interior = car::load(data, car_name, car::placement_at(None), car::Set::Interior, lit)
        .map_err(|e| e.to_string())?
        .after_textures_of(stage);
    let sun_in = exterior
        .and_then(|exterior| car::cabin::bake(&mut interior.meshes, &interior.damage, exterior, &interior.textures));
    if let Some(sun_in) = &sun_in {
        eprintln!("cabin: mean sky share {:.3}", sun_in.sky);
    }
    let bulkhead = glass::bulkhead(&interior.meshes, &interior.damage).filter(|_| windscreen);
    if let Some(bulkhead) = &bulkhead {
        interior.meshes.push(bulkhead.clone());
        interior.damage.push(MeshDamage::default());
    }
    let tints = glass::Tints::measure(&interior.meshes, &interior.damage, &interior.textures);
    let meshes = (interior.meshes.clone(), interior.damage.clone(), sun_in, tints, bulkhead);
    let report = interior.add_to_stage(stage);
    eprintln!(
        "car interior set (in-car views): {} meshes drawn, {} missing textures, {} bad triangles",
        report.meshes_drawn,
        report.missing_textures.len(),
        report.bad_triangles
    );
    Ok(meshes)
}

/// Marks the dial faces of `interior`, whose meshes are in `stage`, for the cabin light (`car::cabin::mark_gauges`), in
/// both.
fn mark_gauges(root: &Path, car_name: &str, stage: &mut Stage, interior: &mut [Mesh]) {
    let faces = car::cabin::gauge_faces(root, car_name, stage);
    for mesh in interior {
        let mut marked = mesh.clone();
        if car::cabin::mark_gauges(&mut marked, &faces) {
            if let Some(staged) = stage.meshes.iter_mut().find(|m| *m == mesh) {
                *staged = marked.clone();
            }
            *mesh = marked;
        }
    }
}

fn report_car(report: &CarReport) {
    eprintln!(
        "car: {} meshes drawn, {} skipped, {} missing textures, {} bad triangles",
        report.meshes_drawn,
        report.skipped.len(),
        report.missing_textures.len(),
        report.bad_triangles
    );
    if !report.night_options.is_empty() {
        eprintln!("car night options: {}", report.night_options.join(", "));
    }
    for skipped in &report.night_skipped {
        eprintln!("car night option left out: {skipped}");
    }
    if let Some(veto) = &report.night_veto {
        eprintln!("car night options kept installed: {veto}");
    }
    for (name, reason) in &report.skipped {
        eprintln!("skipped {name}: {reason}");
    }
    for request in &report.missing_textures {
        eprintln!("missing texture: {request}");
    }
    eprintln!(
        "base texture only (open: dirt and the game's paint and reflection; the scrape is drawn on CarPaint and CarPaintInt): {:?}",
        report.base_only_shaders
    );
    if !report.unknown_shaders.is_empty() {
        eprintln!("unknown shader classes: {:?}", report.unknown_shaders);
    }
}

/// The map number and variant letter of `track-NN_X` (0 and `O` otherwise; 0 for a BTB stage, which lies where its
/// own files say: `Args::stage_place`).
fn clock_stage(name: &str) -> (u32, char) {
    let letter = rbr_formats::stage_files::parts(name).map_or('O', |(_, letter)| letter);
    let btb = rbr_render::stage::btb_track(name).is_some();
    (if btb { 0 } else { rbr_render::stage::map_number(name).unwrap_or(0) }, letter)
}

/// The bake's letter of a `TrackSettings.ini` section: `54E_crisp_clear` is `E`, `54O_E_norain_lightcloud` is `E`.
fn section_letter(section: &str) -> char {
    let rest = section.trim_start_matches(|c: char| c.is_ascii_digit());
    let mut chars = rest.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some('O' | 'S'), Some('_'), Some(letter)) => letter,
        (Some(letter), _, _) => letter,
        _ => 'O',
    }
}

fn report_load(stage: &Stage) {
    eprintln!(
        "atmosphere: TrackSettings.ini section {}",
        stage.atmosphere.section.as_deref().unwrap_or("none (defaults)")
    );
    eprintln!(
        "{}: {} meshes, {} draws, {} triangles, {} textures",
        stage.name,
        stage.meshes.len(),
        stage.draw_count(),
        stage.triangle_count(),
        stage.textures.len()
    );
    for request in &stage.report.missing_textures {
        eprintln!("missing texture: {request}");
    }
    eprintln!(
        "missing textures: {}, bad triangles: {}, skipped draws: {}",
        stage.report.missing_textures.len(),
        stage.report.bad_triangles,
        stage.report.skipped_draws
    );
    eprintln!(
        "water items parsed/drawn/withheld: {}/{}/{}; reflection items parsed/drawn/withheld: {}/{}/{}",
        stage.report.water_items_parsed,
        stage.report.water_items_drawn,
        stage.report.water_items_not_drawn,
        stage.report.reflection_items_parsed,
        stage.report.reflection_items_drawn,
        stage.report.reflection_items_not_drawn
    );
    eprintln!(
        "interactive draw records parsed/drawn/withheld: {}/{}/{}; visibility instances parsed/drawn/withheld: {}/{}/{}",
        stage.report.interactive_draw_items_parsed,
        stage.report.interactive_draw_items_drawn,
        stage.report.interactive_draw_items_not_drawn,
        stage.report.interactive_instances_parsed,
        stage.report.interactive_instances_drawn,
        stage.report.interactive_instances_withheld
    );
    for (class, count) in &stage.report.interactive_withheld_by_class {
        eprintln!("interactive withheld: {class} ({count} instances)");
    }
}

/// Dents the car as the live process's last damage record says, cracks it by the damage emits since, hangs its
/// attached doors by their hinge angles, and places its detached parts.
pub fn take_damage(playback: &mut Playback, process: &mut Live) {
    playback.set_damage(&process.damage.zones);
    for hit in process.take_impacts() {
        playback.on_damage(hit.code, hit.index);
    }
    playback.set_door_angles(&process.doors);
    playback.set_detached(&process.detached);
}

/// The driving controls of a recording (`--at-drive`): its payloads from the live boot's first driving step on.
fn recorded_controls(path: &Path) -> Result<Vec<[u8; rbr_recording::CONTROL_BYTES]>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let frames = rbr_recording::Frames::new(&bytes).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    Ok(frames.iter().filter(|f| f.pre >= LIVE_BOOT_FIRST_STEP).map(|f| f.control).collect())
}

/// The live boot's first driving step (four 40-substep settle frames).
const LIVE_BOOT_FIRST_STEP: u32 = 160;
