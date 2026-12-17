//! The impact's size: the contact's force, N, as the game's damage hook takes it.
//!
//! **What the game measures.** `CSolid::BigA` (`rbr-physics` `rigid_body::contact::contact_step`) resolves each of the
//! car body's contact points once per physics step (`MaxTimeStep`, 7 ms) as a force: the normal force
//! `-depth x stiffness x damping`, limited to `force_cap x damping` and to `damping x mass x 49.05` (5 g of the car's mass
//! per point; `damping` is 1 while the point closes on the surface), pushed along the normal and, for a sliding
//! point, tangentially (capped by the friction share of the normal force). The hook's `length` is the length of that force
//! vector (`scaled.length3()`, in newtons, one contact point in one step); `ImpactScale` (0x4ec140) multiplies it by
//! 0.08 and the damage handler (`Slot1`) takes the product as the impact. Nothing is summed over the points or the
//! steps: each point and each step is one impact (the zones keep the largest, the parts grow by each).
//!
//! **What ours is.** Our contact solver resolves each point as an impulse in the step, normal and friction together
//! (`rerbr_contacts::solve`). The same quantity by definition is that point's force over the step, `|j| / dt`, N. The game's
//! contact never exceeds `mass x 49.05` per point (the limit above, which is the contact law's, not the damage
//! rule's); a rigid impulse has no such limit (a stop in one step is `m dv / dt`, hundreds of times it), so the force
//! is limited to it: the damage tables' thresholds are in the range the game's contact gives, and a force it cannot
//! give is outside what they were made for.
//!
//! **Steps.** The game applies the rule once per 7 ms step. A functor's growth (`(a - b) x c`) is per application, so a
//! finer step grows it more often for the same contact: the growth is weighted by `dt / 7 ms` ([`GAME_STEP`]), the same
//! growth per second.

/// The game's physics step, s (`MaxTimeStep`, `physics.lsp`: 0.007 retail).
pub const GAME_STEP: f32 = 0.007;

/// The contact force limit per kg of the car's mass (`damping / inverse_mass x 49.05`, `contact_step`), N/kg: 5 g.
pub const FORCE_LIMIT: f32 = 49.05;

/// The force of a contact point whose impulse over a step of `dt` seconds is `impulse` (N s), on a car of `mass` kg: the
/// impulse over the step, limited to the contact law's limit.
pub fn contact_force(impulse: [f32; 3], dt: f32, mass: f32) -> f32 {
    let j = (impulse[0] * impulse[0] + impulse[1] * impulse[1] + impulse[2] * impulse[2]).sqrt();
    (j / dt).min(mass * FORCE_LIMIT)
}
