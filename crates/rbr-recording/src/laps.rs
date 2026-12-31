//! The circuit record `rbr-standalone --live` writes after SCH1, only for a circuit session (`--laps`,
//! `notes/gameplay.md` "Sessions and circuits"): where the laps stand, for the viewer's lap panel
//! (`rbr_render::hud::laps`). A reader without the record (an older process) shows no lap panel. Little-endian body:
//!
//! ```text
//! u32 lap       the lap in progress, from 1; 0 before the first lap starts
//! u32 laps      the session's laps; 0 for free practice
//! u32 finished  1 once the end rule was met
//! f32 elapsed   the time into the lap in progress, s (0 before the start and once finished)
//! f32 last      the last completed lap's time, s (0 none)
//! f32 best      the best completed lap's time, s (0 none)
//! u32 count     the sector times of the lap in progress that follow
//! f32[count]    this lap's sector times so far, s since the lap began
//! u32 bcount    the sector times of the best lap that follow
//! f32[bcount]   the best lap's sector times, s since its lap began
//! ```

use crate::live::{put, put_floats, Fields, Record};

/// One circuit record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laps {
    pub lap: u32,
    pub laps: u32,
    pub finished: bool,
    pub elapsed: f32,
    pub last: f32,
    pub best: f32,
    pub sectors: Vec<f32>,
    pub best_sectors: Vec<f32>,
}

impl Record for Laps {
    const TAG: [u8; 4] = *b"LAP1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.lap, self.laps, u32::from(self.finished)]);
        put_floats(out, [self.elapsed, self.last, self.best]);
        for times in [&self.sectors, &self.best_sectors] {
            put(out, [times.len() as u32]);
            put_floats(out, times.iter().copied());
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(Laps {
            lap: payload.u32()?,
            laps: payload.u32()?,
            finished: payload.u32()? != 0,
            elapsed: payload.f32()?,
            last: payload.f32()?,
            best: payload.f32()?,
            sectors: payload.list(Fields::f32)?,
            best_sectors: payload.list(Fields::f32)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn the_record_round_trips() {
        let laps = Laps {
            lap: 3,
            laps: 5,
            finished: false,
            elapsed: 41.5,
            last: 445.25,
            best: 440.0,
            sectors: vec![150.5],
            best_sectors: vec![148.0, 301.25],
        };
        round_trip(&laps);
        round_trip(&Laps::default());
    }
}
