//! The original's functions the car-body steps call through the host, by role. The addresses are the exe's;
//! the roles are named by use where the original's meaning is open.

/// Copies 16 bytes from the argument into `this`.
pub const VEC4_COPY_FROM: u32 = 0x43C5B0;
/// Zeroes the 16-byte vector at `this`.
pub const VEC4_CLEAR: u32 = 0x465D80;

/// The setup step's callees: each takes the setup's words for one of the car's members.
pub mod setup {
    /// On the drive, with the drive's word.
    pub const DRIVE_APPLY: u32 = 0x508770;
    /// On the engine, with the engine's word (the original's callee does nothing).
    pub const ENGINE_APPLY: u32 = 0x50D300;
    /// On the scratch sim, with the scratch sim's word.
    pub const SCRATCH_APPLY: u32 = 0x537C90;
    /// On each wheel, with its three words.
    pub const WHEEL_APPLY: u32 = 0x53CF30;
}

/// The damage wiring's callees: each attaches the handler's state to a part, or refreshes the part after it.
pub mod wiring {
    /// On the drive, with the drive's damage state.
    pub const DRIVE_ATTACH: u32 = 0x503AB0;
    /// On the engine, with the engine's damage state.
    pub const ENGINE_ATTACH: u32 = 0x50D310;
    /// The light system's attach (on the light system, with its damage block).
    pub const LIGHTS_ATTACH: u32 = 0x4F1E00;
    /// On each wheel, with its damage, value pair and eight-byte value.
    pub const WHEEL_ATTACH: u32 = 0x53A860;
    /// On the same wheel, after the attach.
    pub const WHEEL_REFRESH: u32 = 0x53D030;
    /// On each hinged body, with its damage triple.
    pub const HINGED_ATTACH: u32 = 0x51DA50;
    /// On the same hinged body: its frame setup (`entities/hinge_refresh.rs`).
    pub const HINGED_FRAME_SETUP: u32 = 0x51EFE0;
    /// On each mounted body, with its state word.
    pub const MOUNTED_ATTACH: u32 = 0x521910;
    /// On the same mounted body, after the attach.
    pub const MOUNTED_REFRESH: u32 = 0x521980;
    /// On the drive, last: a hook that returns at once.
    pub const DRIVE_HOOK: u32 = 0x503AA0;
    /// The damage object's vtable slot the wiring calls first.
    pub const DAMAGE_FIRST_SLOT: u32 = 4;
}
