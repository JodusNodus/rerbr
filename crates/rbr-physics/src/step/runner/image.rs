//! What the drivers read from the game image: the car, the time keeper and the physics clock.

/// `CCar *` of the player's car.
pub const CAR_PTR: u32 = 0x8ef660;
/// The car block a recording frame holds.
pub const CAR_BYTES: usize = 0x1700;

/// The application state of the load (`M004801d0` case 0xd), whose frames step the physics 40 substeps at a time.
pub(super) const LOAD_STATE: u32 = 0xd;
