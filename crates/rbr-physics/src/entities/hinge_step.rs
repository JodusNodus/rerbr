//! The hinged body's sequence functions over the store: the loads, the port, the stores, in step order
//! (the hinge advance, the pivot and settle read, the solve, the slip term, the pose products, the end stops and
//! the limit sums). The words are the store's ([`HingeStore`]).

use super::hinge_advance;
use super::hinge_limits::{self, RotationBlock};
use super::hinge_pivot::{self, PivotCalls};
use super::hinge_pose::{self, PoseCalls};
use super::hinge_slip::{self, SlipCalls};
use super::hinge_solve::{self, Outcome, SolveCalls};
use super::hinge_stops;
use super::layout::EntityId;
use super::layout::{angle_tweak, pivot_frame, position_at, rate_tweak, scaled_vector, slip_frame, solve_frame};
use super::store::HingeStore;

/// The sum of the active limits' residuals at `body`. The limit states the limits move are stored back
/// (both words, in order).
pub fn hinge_limit_sum<S: HingeStore>(store: &mut S, body: EntityId) -> f32 {
    let limits = store.body_limits(body);
    let mut state = store.load_hinge_state(body);
    let sum = hinge_limits::limit_torque_sum(&limits, &mut state);
    store.store_limit_positions(body, state.spring_position);
    sum
}

/// The rotation block of the hinge angle at `body`.
pub fn hinge_rotation<S: HingeStore>(store: &mut S, body: EntityId) -> RotationBlock {
    let block = hinge_limits::rotation_block(store.hinge_angle(body));
    store.store_rotation_block(body, &block);
    block
}

/// The limit update on `body`: reads the fields, takes the window, stores it, calls the limit object and stores the
/// residual, in step order. Returns the result.
pub fn limit_update_at<S: HingeStore>(store: &mut S, body: EntityId, calls: &mut impl hinge_stops::Calls) -> u32 {
    let Some(update) = hinge_stops::apply_stops(&store.limit_inputs(body)) else {
        return store.hinge_definition(body);
    };
    store.store_limit_window(body, update.record);
    if let Some(rate) = update.rate {
        calls.mark_dirty();
        store.store_limit_rate(body, rate);
    }
    update.result
}

/// The hinge advance on `body` with the step `dt`. `sig` is the state payload's slot in the frame; the payload's
/// padding words are not written. Returns the link's flag pointer for a settled body, the integrate's for a body
/// with no owner car, else the emit's.
pub fn hinge_advance_at<S: HingeStore>(
    store: &mut S,
    body: EntityId,
    dt: f32,
    sig: u32,
    calls: &mut impl hinge_advance::Calls,
) -> u32 {
    let this = store.body_address(body);
    if store.hinge_linked(body) {
        return store.hinge_link(body);
    }
    if !store.hinge_owned(body) {
        return calls.integrate_unowned(this, dt);
    }
    let input = store.advance_input(body);
    let step = hinge_advance::advance(input.solved, dt, input.rate, input.angle);
    calls.mark_dirty(rate_tweak(this));
    store.store_rate(body, step.rate);
    calls.scale_vector(store.rate_axis(body), step.rate, scaled_vector(this));
    store.clear_linear_velocity(body);
    calls.mark_dirty(angle_tweak(this));
    store.store_angle(body, step.angle);
    calls.apply_stops(this);
    calls.update_pose(this);
    let payload = store.state_payload(body);
    store.store_state_payload(sig, &payload);
    calls.emit_state(store.state_signal(), sig)
}

/// The slip term at `body`, through `calls` (its walks and copy).
pub fn slip_term_at<S: HingeStore>(store: &S, body: EntityId, base: u32, calls: &mut impl SlipCalls) -> f32 {
    hinge_slip::slip_torque(calls, &store.slip_input(body), &slip_frame(base))
}

/// The pivot and the settle value at `body`, through `calls`, stored in the body. Returns the settle value.
pub fn pivot_at<S: HingeStore>(store: &mut S, body: EntityId, base: u32, calls: &mut impl PivotCalls) -> u32 {
    let this = store.body_address(body);
    let input = store.pivot_input(body);
    let pivot = hinge_pivot::pivot_terms(calls, &input, &pivot_frame(base, this));
    store.store_pivot(body, &pivot);
    store.settle_axis(body)
}

/// The frame's products at `body`, through `calls`. Returns the position.
pub fn pose_at<S: HingeStore>(store: &S, body: EntityId, calls: &mut impl PoseCalls) -> u32 {
    let this = store.body_address(body);
    hinge_pose::update_pose(calls, &store.pose_handles(body));
    position_at(this)
}

/// The hinge solve at `body`, through `calls`. A solved value is stored.
pub fn hinge_solve_at<S: HingeStore>(store: &mut S, body: EntityId, base: u32, calls: &mut impl SolveCalls) -> Outcome {
    let this = store.body_address(body);
    let outcome = hinge_solve::hinge_solve(calls, this, &solve_frame(base));
    if let Outcome::Solved(value) = outcome {
        store.store_solved(body, value);
    }
    outcome
}
