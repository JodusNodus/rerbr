//! The step clock record `rbr-standalone --live` writes after each frame's DMG1 record (a tagged record: tag, u32
//! length, body): what one physics step of the frame header's counters is in game time, and how many steps the load's
//! settle spent before the race (state 1). 1.02 steps 7 ms ([`crate::STEP_SECONDS`]) and settles 160 steps; NGP
//! 7.4.778 steps 1/720 s and settles 1520 (`notes/ngp.md`, "Stepping"). A reader without the record (a
//! recording) takes 1.02's ([`StepClock::default`]). Little-endian body:
//!
//! ```text
//! f32 step     the image's `MaxTimeStep`, seconds per `StepForward(1)`
//! u32 settle   the load settle's steps (`StepForward(40)` frames until the load countdown is spent)
//! ```

use crate::live::{put, Fields, Record};

/// One step clock record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepClock {
    pub step: f32,
    pub settle: u32,
}

impl Default for StepClock {
    /// 1.02's: 7 ms steps after the four settle calls of 40.
    fn default() -> Self {
        StepClock { step: crate::STEP_SECONDS, settle: 160 }
    }
}

impl StepClock {
    /// Game seconds of `steps` physics steps.
    pub fn seconds(self, steps: u64) -> f64 {
        steps as f64 * f64::from(self.step)
    }
}

impl Record for StepClock {
    const TAG: [u8; 4] = *b"CLK1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.step.to_bits(), self.settle]);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(StepClock { step: payload.f32()?, settle: payload.u32()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn the_record_round_trips() {
        let clock = StepClock { step: f32::from_bits(0x3ab6_0b61), settle: 1520 };
        assert_eq!(round_trip(&clock).len(), 8);
        assert_eq!(StepClock::default().seconds(1000), 1000.0 * f64::from(crate::STEP_SECONDS));
    }
}
