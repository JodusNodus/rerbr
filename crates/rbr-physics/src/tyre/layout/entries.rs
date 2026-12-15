//! The tyre functions' sequences that run on the car's held tyres, on the concrete [`TyreView`]: each loads the
//! tyre's frame, runs its model and stores the frame. The blocks are the caller's: an output that a pointer into
//! the tyre's own words takes is written after the tyre's state (on the per-call path, after its lower), as the
//! original leaves it. (The remaining entries run their models inside `step::step` on the frame.)
//!
//! An `Outside` leaves the view as it was.

use super::construct::{SetupCopies, INITIAL_EFFECTIVE_RADIUS};
use super::frame_inputs::{apply_inner_air_terms, apply_relax, count_relax, inner_air_terms, relax_input};
use super::frame_types::Frame;
use super::typed::TyreView;
use super::{Outside, StepArgs, StepOut};
use crate::tyre::heat_transfer::TyreThermal;
use crate::tyre::model::Model;
use crate::tyre::surface::SurfaceFriction;
use crate::tyre::tyres::TyreId;
use crate::tyre::{relax, state, step, surface};

/// Runs a frame model on the tyre: the frame is loaded once, `run` edits it, and it is stored once when `run`
/// succeeds.
pub fn with_frame<T>(
    view: &mut TyreView<'_>,
    tyre: TyreId,
    run: impl FnOnce(&mut Frame) -> Result<T, Outside>,
) -> Result<T, Outside> {
    let mut frame = view.load_frame(tyre);
    let out = run(&mut frame)?;
    view.store_frame(tyre, &frame);
    Ok(out)
}

/// [`with_frame`] for a model that cannot decline.
fn on_frame<T>(view: &mut TyreView<'_>, tyre: TyreId, run: impl FnOnce(&mut Frame) -> T) -> T {
    let mut frame = view.load_frame(tyre);
    let out = run(&mut frame);
    view.store_frame(tyre, &frame);
    out
}

/// `CScratch::SetStateField (flag)`: the active flag.
pub fn set_active(view: &mut TyreView<'_>, tyre: TyreId, flag: u32) {
    on_frame(view, tyre, |f| state::set_active(f, flag))
}

/// `CScratch::SetState48 (height)`.
pub fn set_penetration_depth(view: &mut TyreView<'_>, tyre: TyreId, height: f32) {
    on_frame(view, tyre, |f| state::set_penetration_depth(f, height))
}

/// `CScratch::BlendTable (first_class, second_class, first_wetness, second_wetness, first*, second*)`: the two
/// frictions, which the caller stores.
pub fn surface_friction(
    view: &TyreView<'_>,
    tyre: TyreId,
    classes: [u32; 2],
    wetness: [f32; 2],
) -> Result<SurfaceFriction, Outside> {
    Ok(surface::surface_friction(&view.load_surface_input(tyre, classes, wetness)?))
}

/// `CScratch::RelaxCount (dt)`: `RelaxStep`, then the relaxation counter.
pub fn relax_and_count(view: &mut TyreView<'_>, tyre: TyreId, dt: f32, ngp: &TyreThermal) {
    on_frame(view, tyre, |f| {
        let out = relax::relax(&relax_input(f, dt), ngp);
        apply_relax(f, &out);
        count_relax(f);
    })
}

/// `CScratch::Step`: `Step` on the frame with its stack words' values `args`; the outputs, which the caller stores.
/// `tyre_model` (ours, experimental) takes the contact patch's forces ([`step::step`]).
pub fn step(
    view: &mut TyreView<'_>,
    tyre: TyreId,
    args: &StepArgs,
    ngp: &TyreThermal,
    tyre_model: Option<Model>,
) -> Result<StepOut, Outside> {
    with_frame(view, tyre, |f| step::step(f, args, ngp, tyre_model))
}

/// `CScratch::CopyDefFrom`'s state copies after the def's ([`super::copy_setup_into_def`]): the setup's copies, the
/// initial effective radius, then the inner air's mass from its gas state (`DamperUpdateB` with dry air's R).
/// The boot's per-call path only.
pub fn adopt_setup(view: &mut TyreView<'_>, tyre: TyreId, copies: SetupCopies) {
    on_frame(view, tyre, |f| {
        let st = &mut f.state;
        st.vertical_stiffness = copies.vertical_stiffness;
        st.tread_elasticity = copies.tread_elasticity;
        st.tread_coverage = copies.tread_coverage;
        st.air_pressure = copies.air_pressure;
        st.effective_radius = INITIAL_EFFECTIVE_RADIUS;
        let mut terms = inner_air_terms(st);
        crate::spring_damper::solve_scale(&mut terms, 287.0);
        apply_inner_air_terms(st, &terms);
    })
}
