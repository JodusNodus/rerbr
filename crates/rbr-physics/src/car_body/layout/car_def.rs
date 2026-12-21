//! The car's definition (`CCar::CDef`) words a step reads, decoded once at the boot's end (`store::defs`): the
//! definition is constant after `ngp_init`. The solid head (`CSolid::CDef`) is the solids' (`rigid_body::layout::Def`);
//! the VCU's, drive's and engine's definitions inside it are theirs.

use crate::mem::Mem;

/// The words of the car's definition a step reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarDef {
    /// The front and rear downforce words (`+0x1fc`, `+0x20c`).
    pub downforce: [f32; 2],
    /// `MaxSteeringLock` (the key's CReal at `+0x220`, value `+0x22c`).
    pub max_steering_lock: f32,
    /// `SteeringRackRatio` (`+0x23c`).
    pub steering_rack_ratio: f32,
    /// The gain of the drive's torque term in `Vf6cx`'s position (`+0x24c`, a working name).
    pub eff_wheel_radius: f32,
    /// The four roll-bar dampers' setup gains (`+0x4460 + 0x10 i`).
    pub roll_bar_stiffness: [f32; 4],
    /// The frontal area `A` (`+0x4480`).
    pub frontal_area: f32,
    /// The drag coefficient `Cd` (`+0x4490`).
    pub drag_coefficient: f32,
    /// `MaxFFTorque` (`+0x44a0`), which `FfbNorm` divides by.
    pub max_ff_torque: f32,
    /// `CDef::m_dangerousAcceleration` (`+0x44b0`).
    pub dangerous_acceleration: f32,
    /// The car's surface word (`+0x44c0`), by which the per-car init takes the force-feedback sensitivity.
    pub surface: u32,
}

impl CarDef {
    /// The definition at `at`, from the image (the boot's capture).
    pub fn lift(mem: &Mem, at: u32) -> Self {
        let f = |off: u32| mem.f32(at + off);
        CarDef {
            downforce: [f(0x1fc), f(0x20c)],
            max_steering_lock: f(0x22c),
            steering_rack_ratio: f(0x23c),
            eff_wheel_radius: f(0x24c),
            roll_bar_stiffness: [0, 1, 2, 3].map(|i| f(0x4460 + 0x10 * i)),
            frontal_area: f(super::DEF_FRONTAL_AREA),
            drag_coefficient: f(super::DEF_DRAG_COEFFICIENT),
            max_ff_torque: f(0x44a0),
            dangerous_acceleration: f(super::DEF_DANGEROUS_ACCELERATION),
            surface: mem.u32(at + 0x44c0),
        }
    }
}
