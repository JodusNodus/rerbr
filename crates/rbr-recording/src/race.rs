//! The race clock (`RAC1`, `rbr_gameplay::race_clock`) a live stepping process writes with each frame, as the HUD shows it.

use crate::parts::{part_record, parts};

/// The race clock.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RaceHud {
    /// The race time, s, penalties included.
    pub time: f32,
    /// The start countdown, s (at or below 0 after the go).
    pub countdown: f32,
    /// The outside-assistance penalties added so far, s.
    pub penalties: f32,
    /// The clock runs.
    pub running: bool,
    /// The jump start was taken.
    pub jump_start: bool,
}

parts! { RaceHud { time, countdown, penalties, running, jump_start } }
part_record!(RaceHud, b"RAC1");
