//! The blocks the tyre functions read and write through their callers' pointers (`Locate`'s table and segment,
//! `CTyreMatData::CopyFrom`'s material, the contact solve's blocks, the output pointers of `Step`, `StepInner`,
//! `ComputeOutputs` and `BlendTable`, `Step`'s stack words), the scratch's pointer words, and the small tyre calls
//! (the tail getters, the noise signal). All on the image: the tyre's own state is the typed state's (`typed.rs`).

use crate::math::vec::Vec4;
use crate::mem::Mem;

use crate::tyre::material::Material;
use crate::tyre::output_block::OutputBlock;

/// `this+0x410`: the contact record (the wheel), whose `+0x5ac` is the contact angle.
pub(super) const RECORD: u32 = 0x410;
/// `this+0x414`: the wear table (`m_wear`, eight floats in the damage handler).
pub(super) const WEAR_TABLE: u32 = 0x414;
/// The contact record's contact angle.
pub(super) const RECORD_CONTACT_ANGLE: u32 = 0x5AC;

/// `v * s + base` over the four lanes (the asm's `mulps` by `s`, then `addps` to `base`).
pub fn scaled_sum(v: Vec4, s: f32, base: Vec4) -> Vec4 {
    Vec4 { x: v.x * s + base.x, y: v.y * s + base.y, z: v.z * s + base.z, w: v.w * s + base.w }
}

/// The address of word `index` of the table at `base`. The indices are Locate's `lo`, which is -1 (0xffffffff) when a NaN
/// input walks below the table, so the address wraps as the original's 32-bit one does.
pub fn word_at(base: u32, index: u32) -> u32 {
    base.wrapping_add(index.wrapping_mul(4))
}

/// The stack words of the tyre step as typed values, loaded once at entry. `torque_in` is the caller's torque vector,
/// which the forces add to.
#[derive(Clone, Copy, Debug)]
pub struct StepArgs {
    /// The wheel's spin, rad/s, and the time step, s.
    pub spin: f32,
    pub dt: f32,
    /// The height of the hub above the surface, m, and the scale of the slipped area.
    pub hub_height: f32,
    pub slip_area_scale: f32,
    pub material: Material,
    pub debug_words: [u32; 3],
    /// The game's debug flag that copies the debug words into the scratch.
    pub copy_debug_words: bool,
    /// The surface normal and the wheel's axle direction.
    pub normal: Vec4,
    pub axle: Vec4,
    /// The velocity and the position of the contact point.
    pub velocity: Vec4,
    pub contact_point: Vec4,
    pub torque_in: Vec4,
}

/// The outputs of the tyre step. The no-contact path sets the force, the torque and the reaction torque to zero and
/// leaves the sticking load and the output block as they were, so those are `None` there.
#[derive(Clone, Copy, Debug)]
pub struct StepOut {
    /// The force and the torque on the wheel.
    pub force: Vec4,
    pub torque: Vec4,
    /// The rolling resistance torque plus the torsion torque, N·m.
    pub reaction_torque: f32,
    /// The normal force scaled by 0.025 and the sticking weight (named by use).
    pub sticking_load: Option<f32>,
    pub block: Option<OutputBlock>,
}

/// `CU32Value8::Clear` (0x5317f0, thiscall): the eight floats at `this` become 0.0.
pub fn clear_eight_floats(mem: &mut Mem, this: u32) {
    for k in 0..8 {
        mem.set_f32(this + 4 * k, 0.0);
    }
}
