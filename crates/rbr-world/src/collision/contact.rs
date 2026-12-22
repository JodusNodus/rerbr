//! A rigid body's contact with a surface, as the collision solver hands it to the body step: the
//! material tag and the plane the solver composed. Defined here with the collision solver that
//! produces it; `rbr-physics`'s `rigid_body::contact` re-exports it.

use crate::math::vec::Vec4;

/// A contact and its force coefficients, named by their use in the formulas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// Identifier passed through to the sample hook.
    pub id: u32,
    /// The contact stiffness, N/m. Zero clamps the depth at -0.02 and selects the gravity-derived
    /// branch; above zero it is the force slope (`force = -depth * stiffness * damping`) and gates the reach
    /// correction.
    pub stiffness: f32,
    /// The capped branch's force-limit gain. Above zero it selects the capped force branch and caps
    /// the force at `force_cap * damping`.
    pub force_cap: f32,
    /// The tangential correction's cap gains, named by use; their meaning beyond the formula is open.
    /// Their mean, times the normal force, caps the tangential push.
    pub tangent_cap_0: f32,
    pub tangent_cap_1: f32,
    /// The point the depth is measured from.
    pub point: Vec4,
    /// The contact normal.
    pub normal: Vec4,
    /// The vector transformed for the response, and the torque cross product's left operand.
    pub vector: Vec4,
}
