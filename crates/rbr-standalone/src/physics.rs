//! The physics step used by gameplay, headless replay and live driving. Each step consumes controls and returns
//! car state and stage events. The backend's memory representation and control encoding stay in `layout`.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

use rbr_formats::data::Data;
use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::control::CarControl;
use rbr_gameplay::driveline;
use rbr_gameplay::game::{PhysicsStep, StepSample};
use rbr_gameplay::markers::TickInput;
use rbr_gameplay::stage::{Stage, State};
use rbr_physics::step::runner::{self, Playback};
use rbr_recording::sound::TyreMax;

use crate::boot;
use crate::profile::Profile;
use crate::stage::StageData;

/// `PhysicsEngine.MaxTimeStep` of the retail `physics.lsp`, for an image that does not hold the loaded definition.
pub const DT: f32 = rbr_recording::STEP_SECONDS;
pub mod contacts;
mod layout;
pub mod ngp_car;
pub mod physical;
pub mod rescue;
pub mod walls;

pub use layout::{load_substeps, payload, torque_knots};

/// The car state gameplay reads after a step, independent of its backend storage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CarState {
    pub(crate) driveline_parameter: f32,
    pub(crate) velocity: [f32; 3],
    pub(crate) position: [f32; 3],
    pub(crate) notify_a_speed: f32,
}

impl CarState {
    pub(crate) fn sample(self, track: &[DriveLineRecord]) -> StepSample {
        StepSample {
            driveline_parameter: self.driveline_parameter,
            notify_a_speed: self.notify_a_speed,
            notify_a_vector: None,
            marker: TickInput {
                dot150: driveline::dot150(track, self.driveline_parameter, self.velocity).unwrap_or_default(),
                finish_to_menu: true,
                ..TickInput::default()
            },
            outside_assistance: None,
            speed: self.velocity.iter().map(|v| v * v).sum::<f32>().sqrt(),
            retire: None,
            position: self.position,
            velocity: self.velocity,
            wall_inside: false,
            wall_crossed: false,
            wall_contact: None,
            character_hit: false,
        }
    }
}

/// Decodes a recorded car state for the same gameplay sampling used by live physics.
pub fn sample(car: &[u8], track: &[DriveLineRecord]) -> StepSample {
    layout::recorded_car(car).sample(track)
}

/// The Rust physics on the image's memory.
pub struct Runner<'a> {
    pub playback: &'a Playback,
    pub track: &'a [DriveLineRecord],
    /// The image's own step: its control was emitted before it, so it is not emitted again.
    pub own_step: bool,
    /// Word 6 of the recorded payload: the original's uninitialised stack word, which `CarControl` leaves out.
    pub word6: u32,
    /// The `StepForward` count of the frame's first substep (the load settle's 40 as the original's one
    /// `StepForward(40)`; the image's own call). Each later driving substep is one `StepForward(1)`, as
    /// `TicPhysicsRecording` runs them; the load's later substeps are inside the first call.
    pub substeps: u32,
    /// The frame's tyre block word 1 (`rbr_recording::sound::TyreMax`), for the live sound record (the terms are kept
    /// with the tyre particles).
    pub tyre_max: TyreMax,
}

impl PhysicsStep for Runner<'_> {
    fn step(&mut self, control: Option<CarControl>, index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        // A load settle call's later substeps ran inside its first; a driving substep is its own `StepForward(1)`, with
        // no control on the full replay buffer's step.
        if index == 0 || control.is_some() || self.substeps == 1 {
            let payload = control.filter(|_| !self.own_step).map(|c| payload(&c, self.word6));
            let substeps = if index == 0 { self.substeps } else { 1 };
            self.playback.step(payload.as_ref(), substeps);
            self.own_step = false;
            layout::accumulate_tyre_terms(self.playback, &mut self.tyre_max);
        }
        let (wall_inside, wall_crossed) = self.playback.runner.take_wall_emits();
        inside_step(StepSample {
            notify_a_vector: Some(self.playback.notify_a_vector()),
            wall_inside,
            wall_crossed,
            outside_assistance: self.playback.runner.take_outside_assistance(),
            retire: self.playback.runner.take_retire(),
            ..layout::car_state(self.playback).sample(self.track)
        });
    }

    /// The state goes where the control emit reads its slot (S2).
    fn app_state(&mut self, state: State) {
        layout::set_app_state(self.playback, state);
    }

    fn drive_gear(&self) -> Option<u32> {
        Some(layout::drive_gear(self.playback))
    }

    fn drive_line_point(&self, distance: f32) -> Option<[f32; 3]> {
        Some(layout::drive_line_point(self.playback, distance))
    }

    fn assist(&mut self) {
        self.playback.assist();
    }
}

/// `--physics` (`profile`) on the car in `playback`, `car` its identity: fresh models of the profile's systems for the
/// runs on this thread (none for NGP 7's).
pub fn fit_physics(playback: &Playback, profile: Profile, car: &rbr_engine::Car) -> Result<(), String> {
    if profile.is_physical() {
        return Err(
            "--physics physical steps our physical car against the booted world; it is not fitted into NGP's car"
                .into(),
        );
    }
    let engine = match profile.engine {
        "ngp" => None,
        name => rbr_engine::model(name, &layout::engine_params(playback, car.clone()))?,
    };
    playback.runner.models.set_engine(engine);
    let tyre = match profile.tyre {
        "ngp" => None,
        name => rbr_tyre::model(name, &layout::tyre_wheels(playback), &profile.tyre_tuning)?,
    };
    playback.runner.models.set_tyre(tyre);
    playback.runner.models.set_four_wheel_drive_loss(profile.drive_loss);
    playback.runner.models.set_force_path(profile.force_path);
    playback.runner.models.set_aero(profile.aero)
}

/// `--replay-tyre`: the tyre model `name` (`rbr_tyre::model`'s names, untuned) fitted afresh to the car in `playback`, in place of
/// the profile's from this step on (research).
pub fn switch_tyre_model(playback: &Playback, name: &str) -> Result<(), String> {
    let tyre = rbr_tyre::model(name, &layout::tyre_wheels(playback), &rbr_tyre::Tuning::MODEL)?;
    playback.runner.models.set_tyre(tyre);
    Ok(())
}

/// The car's engine for an engine model, as NGP's car init left it, for `car`.
#[cfg(test)]
pub fn engine_params(playback: &Playback, car: rbr_engine::Car) -> rbr_engine::Params {
    layout::engine_params(playback, car)
}

/// The engine wrapper's last answer as the drive step took it (its ratio ring's newest entry).
#[cfg(test)]
pub fn ratio_ring_newest(playback: &Playback) -> f32 {
    layout::ratio_ring_newest(playback)
}

/// Why a step's panic stopped the run: a port's failure.
pub fn why(e: &(dyn Any + Send)) -> String {
    format!(
        "a port failed: {}",
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    )
}

/// The boot's image at step 0 in the application state `Game` starts in, after `CCar::UpdateA720`, and its
/// playback. Without `track_allocator` the runner's allocator's blocks are in the image's pages and
/// its unwritten reads are not logged ([`rbr_physics::step::runner::Runner::untrack_allocator`]).
pub fn boot_playback(
    data: &Data,
    stage: &StageData,
    name: &str,
    race: &boot::Race,
    track_allocator: bool,
) -> Result<(Playback, boot::Image), String> {
    let state = Stage::quick_race(stage.number, stage.car).load_ready().state();
    let image = boot::build(data, name, state.value(), race)?;
    let mut playback = Playback::from_image(image.mem.clone(), image.physics, image.slot);
    playback.runner.ngp_base = image.ngp.base;
    if !track_allocator {
        playback.runner.untrack_allocator();
    }
    panic::catch_unwind(AssertUnwindSafe(|| {
        boot::adopt_setups(&playback.runner, &image);
        boot::hold_for_mrr(&playback.runner, &image);
        boot::update_mrr(&playback.runner, &image);
    }))
    .map_err(|e| format!("the boot's CCar::UpdateA720: {} in {}", why(e.as_ref()), chain(&playback.runner)))?;
    let mut typed = playback.runner.take_boot_typed();
    let init = boot::ngp_init(&mut playback.runner.image_mut(), &image, &mut typed);
    if race.keep_tyre_image {
        playback.runner.keep_tyre_image(&typed, &init.defs);
    }
    boot::cut_stack(&image);
    let typed = typed.finish_boot(playback.runner.image(), init);
    playback.runner.end_boot();
    playback.runner.set_typed(typed);
    playback.runner.models.set_water(image.water.clone());
    Ok((playback, image))
}

/// The stage of `race` without a car (ours, `--physics physical`): the world's boot ([`boot::build_world`]) on an unheld
/// runner, the stage's entities and definitions held beside it ([`rbr_physics::step::runner::Runner::set_world`]), for
/// the world queries and the scenery. No NGP car, runtime or init, and no physics archive: the world's definitions
/// are the generated tables'. The runner is never stepped.
pub fn boot_world(
    data: &Data,
    stage: &StageData,
    name: &str,
    race: &boot::Race,
) -> Result<(Playback, boot::Image), String> {
    let state = Stage::quick_race(stage.number, stage.car).load_ready().state();
    let image = boot::build_world(data, name, state.value(), race)?;
    let mut playback = Playback::from_image(image.mem.clone(), image.physics, image.slot);
    // The boot's route stays as the image's memory: the stage's words live in the store, which nothing freezes.
    let world = boot::world_of(&image, playback.runner.unheld_image());
    playback.runner.set_world(world);
    playback.runner.models.set_water(image.water.clone());
    Ok((playback, image))
}

/// The running frames at a panic (`runner::Runner::take_chain`, outermost first) as it prints them:
/// `0x4ea720 > 0x4e9800`.
pub fn chain(runner: &runner::Runner) -> String {
    runner.take_chain().iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>().join(" > ")
}

/// Runs `f` on a thread of its own: bindings call each other directly, and a deep step wants more stack than the main
/// thread's.
pub fn on_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> std::thread::Result<T> {
    std::thread::scope(|s| std::thread::Builder::new().stack_size(1 << 28).spawn_scoped(s, f).expect("spawn").join())
}

/// `f` on the big stack, with a panic outside a step as its report: `{what} panicked outside a step`.
pub fn run_guarded<T: Send>(what: &str, f: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    on_big_stack(f).unwrap_or_else(|e| Err(format!("{what} panicked outside a step: {}", why(&*e))))
}
#[cfg(test)]
mod contact_runs;
#[cfg(test)]
pub mod crash_runs;
#[cfg(test)]
mod damage_runs;
#[cfg(test)]
mod world_boot;
