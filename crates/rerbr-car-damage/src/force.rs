//! The impact's size, as the game's damage hook takes it, and what ours is.
//!
//! **What the game measures.** The damage handler has two hooks on the car body's contacts (`E36DamageOps`, the hook
//! object at the solid's `+0x3cc`):
//!
//! - the collision solver's events (the car against the stage's solids and props, `collision::solver_pass::solve_event`
//!   and `E43Vf128`'s tail, vtable slot 1 = `Slot1` itself): the impact is the event's **normal impulse**, `size`,
//!   kg m/s (N s), as the solver applies it;
//! - the penalty contacts of the body's sample points (`rigid_body::contact::contact_step`, slot 2 = `ImpactScale`, which
//!   multiplies the length of the contact's force vector, newtons, by 0.08, [`crate::rules::IMPACT_SCALE`]): limited
//!   to `5 g` of the car's mass per point.
//!
//! A car driven into a tree under NGP (the Fiesta Rally2 of 1252 kg, straight on from the start of RSF 504, 14.2 m/s at
//! the first damage) emitted a strongest impact of 21380: 1.2 m v, an impulse and not the penalty's force x 0.08 (which
//! never exceeds 5 g x 1252 kg x 0.08 = 4900 on one point). The crash path of a car is the first. So: the impact is the
//! contact's impulse.
//!
//! **What ours is.** Our contact solver resolves each point of the body as one impulse in the step, normal and friction
//! together ([`rerbr_contacts::solve`]): the same quantity by definition is that impulse's size, N s ([`contact_impact`]),
//! not divided by the step (a rigid stop in one step is `m dv`, whatever the step is; a body resting on a face takes
//! `F dt` per step, little). The hook's own fine print is not carried over: the friction's share is in ours (at most
//! `sqrt(1 + mu^2)` over the normal's alone), and the penalty path's force x 0.08 is not modelled (a car scraping the
//! ground takes the impulses its contact gives).
//!
//! **Steps.** The rule is applied once per solver event, a growth `(a - b) x c` per application, with no step in it
//! (`rbr_physics::car_body::layout::damage_handler::apply_impact`). NGP's `MaxTimeStep` is 1/720 s (`notes/ngp.md`,
//! Stepping), our step, so a contact makes the events per second the game's does and each event weighs 1, whatever the
//! step of a caller. (1.02's 7 ms is not the step of the cars this runs on.)

/// The impact of a contact point whose impulse over a step is `impulse` (N s): its size.
pub fn contact_impact(impulse: [f32; 3]) -> f32 {
    (impulse[0] * impulse[0] + impulse[1] * impulse[1] + impulse[2] * impulse[2]).sqrt()
}
