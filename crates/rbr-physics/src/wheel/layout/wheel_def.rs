//! The wheel's definition (`CWheel::CDef`) words a step reads, decoded once at the boot's end (`store::defs`): the
//! definition is constant after `ngp_init`. The solid head is the solids' (`rigid_body::layout::Def`), the strut's and the
//! tyre setup's embedded definitions are theirs, and the frames `+0x880..+0x900` a step writes are the wheels' typed
//! frames (`CarWheels::frames`).

use super::fields::{
    DEF_ANTI_ROLL_BAR_ID, DEF_ANTI_ROLL_BAR_SLOT, DEF_AXIS_INCLINATION, DEF_HUB_DAMAGE_MAX_TORQUE,
    DEF_HUB_DAMAGE_THRESHOLD, DEF_INCLINATION_DAMAGE_ANGLE, DEF_MAX_DEFORM_SIDE, DEF_MAX_DEFORM_UP,
    DEF_PLATFORM_HEIGHT, DEF_REBOUND_RATIO, DEF_TOP_MOUNT_DAMAGE_MAX_FORCE, DEF_TOP_MOUNT_DAMAGE_THRESHOLD,
    XFORM_PAIRS,
};
use super::refresh_pose::{
    DEF_DRIVE_AXLE_MOUNT_OFFSET, DEF_IS_STEERED, DEF_STEERING_ROD_LENGTH, DEF_STEERING_SIGN, DEF_STRUT_DIM_X,
    DEF_STRUT_DIM_Z, DEF_STRUT_HUB_POINT, DEF_STRUT_ROD_MOUNT, DEF_WISHBONE_HEADER, DEF_WISHBONE_LENGTH,
    DEF_WISHBONE_SIGN,
};
use crate::math::vec::{Vec3, Vec4};
use crate::store::Raw;

/// The words of a wheel's definition a step reads (the frames excluded).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelDef {
    /// The bump stop's rebound ratio (`+0x1fc`).
    pub rebound_ratio: f32,
    /// `IsSteered` (`+0x21c`).
    pub is_steered: bool,
    /// `SteeringRodLength` (`+0x23c`).
    pub steering_rod_length: f32,
    /// The two header words of the `WishboneLength` real (`+0x244`), and its value (`+0x24c`).
    pub wishbone_header: [u32; 2],
    pub wishbone_length: f32,
    /// The sources of the car's eight transforms (`XFORM_PAIRS`' second offsets, `+0x260..+0x340`).
    pub xform_sources: [Vec4; 8],
    /// `SteeringSign` (`+0x35c`) and `WishboneSign` (`+0x36c`).
    pub steering_sign: f32,
    pub wishbone_sign: f32,
    /// `vecStrutRodMount` (`+0x380`) and `vecStrutHubPoint` (`+0x3a0`).
    pub strut_rod_mount: Vec3,
    pub strut_hub_point: Vec3,
    /// `StrutDimX` (`+0x3ec`) and the strut's z extent (`+0x3fc`, with the platform height added).
    pub strut_dim_x: f32,
    pub strut_dim_z: f32,
    /// `StrutPlatformHeight` (`+0x41c`).
    pub platform_height: f32,
    /// `DriveAxleMountOffset` (`+0x42c`).
    pub drive_axle_mount_offset: f32,
    /// The anti-roll bar's id (`+0x43c`) and slot (`+0x44c`).
    pub anti_roll_bar: [u32; 2],
    /// The axis inclination (`+0x900`), the deformation limits (`+0x910` side, `+0x920` up), the top-mount damage
    /// threshold and maximum force (`+0x930`, `+0x940`), the inclination damage angle (`+0x950`) and the hub damage
    /// threshold and maximum torque (`+0x960`, `+0x970`).
    pub axis_inclination: f32,
    pub max_deform_side: f32,
    pub max_deform_up: f32,
    pub top_mount_damage_threshold: f32,
    pub top_mount_damage_max_force: f32,
    pub inclination_damage_angle: f32,
    pub hub_damage_threshold: f32,
    pub hub_damage_max_torque: f32,
}

impl WheelDef {
    /// The definition at `at` of `store`'s words (the image's at the boot's capture and on the per-call path).
    pub fn lift<R: Raw + ?Sized>(store: &R, at: u32) -> Self {
        let f = |off: u32| store.f32(at + off);
        let w = |off: u32| store.u32(at + off);
        let vec3 = |off: u32| Vec3 { x: f(off), y: f(off + 4), z: f(off + 8) };
        WheelDef {
            rebound_ratio: f(DEF_REBOUND_RATIO),
            is_steered: w(DEF_IS_STEERED) != 0,
            steering_rod_length: f(DEF_STEERING_ROD_LENGTH),
            wishbone_header: [w(DEF_WISHBONE_HEADER), w(DEF_WISHBONE_HEADER + 4)],
            wishbone_length: f(DEF_WISHBONE_LENGTH),
            xform_sources: XFORM_PAIRS.map(|(_, src, _)| Vec4 {
                x: f(src),
                y: f(src + 4),
                z: f(src + 8),
                w: f(src + 12),
            }),
            steering_sign: f(DEF_STEERING_SIGN),
            wishbone_sign: f(DEF_WISHBONE_SIGN),
            strut_rod_mount: vec3(DEF_STRUT_ROD_MOUNT),
            strut_hub_point: vec3(DEF_STRUT_HUB_POINT),
            strut_dim_x: f(DEF_STRUT_DIM_X),
            strut_dim_z: f(DEF_STRUT_DIM_Z),
            platform_height: f(DEF_PLATFORM_HEIGHT),
            drive_axle_mount_offset: f(DEF_DRIVE_AXLE_MOUNT_OFFSET),
            anti_roll_bar: [w(DEF_ANTI_ROLL_BAR_ID), w(DEF_ANTI_ROLL_BAR_SLOT)],
            axis_inclination: f(DEF_AXIS_INCLINATION),
            max_deform_side: f(DEF_MAX_DEFORM_SIDE),
            max_deform_up: f(DEF_MAX_DEFORM_UP),
            top_mount_damage_threshold: f(DEF_TOP_MOUNT_DAMAGE_THRESHOLD),
            top_mount_damage_max_force: f(DEF_TOP_MOUNT_DAMAGE_MAX_FORCE),
            inclination_damage_angle: f(DEF_INCLINATION_DAMAGE_ANGLE),
            hub_damage_threshold: f(DEF_HUB_DAMAGE_THRESHOLD),
            hub_damage_max_torque: f(DEF_HUB_DAMAGE_MAX_TORQUE),
        }
    }
}
