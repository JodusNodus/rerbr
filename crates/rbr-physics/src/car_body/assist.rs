//! The car's outside-assistance announcers: the lane test, the outside-assistance worker, and the retire announcer
//! that calls it. The order of the calls and the constants are the original's; the reconstructed C++ is approximate in
//! places (its lane test moves the car's xy to the world frame, the original `(0, -1, 0)`). The call sequences are in
//! `layout`; the calls are answered by the caller (host calls to the original, or ports).

/// The calls the outside-assistance worker makes out of its own body. Each is answered by the original's code or by
/// its port.
pub trait AssistCalls {
    /// The lane test on the car: nonzero when the lane verdict fails.
    fn lane_test(&mut self, car: u32) -> u32;
    /// The outside-assistance signal's emit, with its code word's value.
    fn emit_outside(&mut self, code: u32);
    /// The car's reset (the solid's reset method).
    fn reset_car(&mut self, car: u32);
    /// The control update on the car, with the seed block's words (words 0 and 7 the residue 0 the original
    /// leaves unwritten; the caller stages them for the seed port, which reads the block by address).
    fn apply_control(&mut self, car: u32, block: [u32; 9]);
    /// Marks the filtered steering torque cell at `torque` changed.
    fn set_dirty(&mut self, torque: u32);
}

/// The calls the retire announcer makes: the retire emit with its code, and the outside-assistance
/// worker on the car.
pub trait RetireCalls {
    /// The retire signal's emit, with its code word's value.
    fn emit_retire(&mut self, code: u32);
    /// The outside-assistance worker on the car, with its three argument words.
    fn assist(&mut self, car: u32, a: u32, b: u32, c: u32);
}

pub use rbr_world::drive_line::lane_verdict;
