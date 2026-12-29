//! What the car told the rest of the game in the answer's steps (`SIG1`): each once, in the answer of the step it
//! happened in. The state it is in is [`crate::car`]'s, what it hit and threw up [`crate::particles`]'.

use crate::parts::{part_record, parts};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Signals {
    /// The engine fires that broke out, and the co-driver's damage calls, a bit per code (`1 << code`).
    pub fires: u32,
    pub speech: u32,
    /// The last `CSigCarStandStill` (the HUD's receiver 0x5735b0): its count and its kind.
    pub still: Option<[u32; 2]>,
    /// The last `CSigCarProblem`'s kind (0x573740).
    pub problem: Option<u32>,
}

parts! { Signals { fires, speech, still, problem } }
part_record!(Signals, b"SIG1");
