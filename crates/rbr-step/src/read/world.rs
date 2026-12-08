use crate::runner::Runner;

/// The time keeper after the step, for the autopilot's finish check.
/// Lowers once (same value as `runner::time_keeper` on the lowered image).
pub fn time_keeper(runner: &Runner) -> rbr_gameplay::timing::TimeKeeper {
    crate::runner::time_keeper(runner.image())
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's.
/// Reads the runtime through the image as before; takes the runner so the
/// standalone passes no `Mem`.
pub fn load_substeps(runner: &Runner) -> u32 {
    match runner.image().ngp_runtime() {
        Some(_) => rbr_gameplay::stage::NGP_LOAD_SUBSTEPS,
        None => rbr_gameplay::stage::LOAD_SUBSTEPS,
    }
}

/// The physics step's maximum time step, for the new game's clock. Lowers
/// once, as the start did (`Runner::image`).
pub fn max_time_step(runner: &Runner) -> f32 {
    crate::timekeeper::layout::max_time_step(runner.image())
}
