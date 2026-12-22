//! Between-step reads on the runner that are not the world's queries (those are
//! `rbr_world::StageWorld` over a `rbr_world::WorldHandle`).

use crate::step::runner::Runner;

/// The time keeper after the step, for the autopilot's finish check.
pub fn time_keeper(runner: &Runner) -> rbr_gameplay::timing::TimeKeeper {
    runner.with_held(|held| {
        held.expect("a booted run holds its typed state")
            .time_keeper
            .as_ref()
            .expect("a booted run holds its time keeper")
            .load_keeper()
    })
}

/// The physics clock after the step: the held core's.
pub fn clock(runner: &Runner) -> f64 {
    runner.with_held(|held| held.expect("a booted run holds its typed state").core.clock())
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's.
pub fn load_substeps(runner: &Runner) -> u32 {
    match runner.unheld_image().ngp_runtime() {
        Some(_) => rbr_gameplay::stage::NGP_LOAD_SUBSTEPS,
        None => rbr_gameplay::stage::LOAD_SUBSTEPS,
    }
}

/// The physics step's maximum time step, for the new game's clock.
pub fn max_time_step(runner: &Runner) -> f32 {
    runner.with_held(|held| match (held, runner.world()) {
        (Some(t), _) => t.defs.max_time_step(),
        (None, Some(w)) => w.defs.max_time_step(),
        (None, None) => panic!("the physics definition is held"),
    })
}
