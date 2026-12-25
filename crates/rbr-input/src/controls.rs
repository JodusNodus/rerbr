//! One step's controls as the live drive sends them (`rbr_recording::input`): the devices' poll ([`crate::devices`])
//! fills [`Controls`], and [`Controls::payload`] is the 32-byte input payload the stepping process reads.

use rbr_recording::input::{Input, CELL_AXIS, CELL_BUTTON};
use rbr_recording::CONTROL_BYTES;

/// Flag bits of the payload's word 5.
pub const GEAR_UP: u32 = 1;
pub const GEAR_DOWN: u32 = 2;
/// Selects `Controls::gear` (`CDrive::M6840`, 0x506840).
pub const SELECT_GEAR: u32 = 4;
/// The call for help: flag 0x20 of the input's action bits (the quantized byte 0's, which the car's payload carries
/// as 0x10).
pub const CALL_FOR_HELP: u32 = rbr_gameplay::control::CALL_FOR_HELP as u32;
/// Accepts the race's message box (`rbr_recording::input::ACCEPT_MESSAGE`).
pub const ACCEPT_MESSAGE: u32 = rbr_recording::input::ACCEPT_MESSAGE as u32;
/// The pause menu's confirmed retire (`rbr_recording::input::RETIRE`).
pub const RETIRE: u32 = rbr_recording::input::RETIRE as u32;

/// One step's controls.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Controls {
    pub brake: f32,
    pub throttle: f32,
    pub handbrake: f32,
    pub clutch: f32,
    /// -1 (left) to 1 (right).
    pub steering: f32,
    pub flags: u32,
    /// The gear [`SELECT_GEAR`] selects: 0 reverse, 1 neutral, 2 first.
    pub gear: u8,
    /// The steering is the keys' (the game filters it through its digital button cell), not an axis.
    pub keys_steer: bool,
    /// The ignition is held ([`crate::bindings::Action::Ignition`]): the payload's aux bit.
    pub ignition: bool,
    /// The direct gear actions held and bound, bit `k` for reverse, neutral, first to seventh
    /// (`rbr_recording::input::Input::gears_held`).
    pub gears_held: u16,
    pub gears_bound: u16,
    /// The filter cell per channel when the poll chose them ([`crate::devices::Input`]); else the steering's by
    /// `keys_steer` and the axis cell for the rest.
    pub cells: Option<[u8; 5]>,
}

impl Controls {
    /// The 32-byte input payload (`rbr_recording::input`).
    pub fn payload(&self) -> [u8; CONTROL_BYTES] {
        let steering = if self.keys_steer { CELL_BUTTON } else { CELL_AXIS };
        Input {
            throttle: self.throttle,
            brake: self.brake,
            handbrake: self.handbrake,
            clutch: self.clutch,
            steering: self.steering,
            flags: self.flags as u8,
            cells: self.cells.unwrap_or([steering, CELL_AXIS, CELL_AXIS, CELL_AXIS, CELL_AXIS]),
            aux: self.ignition,
            gear: self.gear,
            frames: 0,
            gears_held: self.gears_held,
            gears_bound: self.gears_bound,
        }
        .to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eight payload words.
    fn words(p: [u8; CONTROL_BYTES]) -> [u32; 8] {
        std::array::from_fn(|i| u32::from_le_bytes(p[4 * i..4 * i + 4].try_into().unwrap()))
    }

    #[test]
    fn payload_is_the_input_at_full_precision() {
        use rbr_recording::input::Payload;
        let controls = Controls {
            throttle: 0.3,
            brake: 1.0,
            steering: -0.123_456,
            flags: GEAR_UP,
            keys_steer: true,
            ..Default::default()
        };
        let Ok(Payload::Input(input)) = Payload::read(&controls.payload()) else { panic!("an input payload") };
        assert_eq!((input.throttle, input.brake, input.steering), (0.3, 1.0, -0.123_456));
        assert_eq!((input.flags, input.cells), (GEAR_UP as u8, [CELL_BUTTON, 0, 0, 0, 0]));
        let w = words(Controls { flags: SELECT_GEAR, gear: 3, ..Default::default() }.payload());
        assert_eq!((w[5], w[6], w[7]), (SELECT_GEAR, 3, rbr_recording::input::INPUT_MAGIC));
        assert_eq!(Payload::read(&controls.payload()).map(|p| p.periods()), Ok(1));
    }
}
