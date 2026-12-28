//! The pause-menu record `rbr-standalone --live` writes after each answer's other tagged records, before SCN1 (ours):
//! where the race stands for the viewer's pause menu (`rbr_gameplay::pause_menu`), so it shows the game's items for
//! the mode and the moment. A viewer that gets no record (an older process) offers the quick rally's
//! page without the call for help and the retire. Little-endian body:
//!
//! ```text
//! u32 mode     the flow word (1 the quick rally, 3 the championship)
//! u32 flags    bit 0: the application state is 1 (driving) with no message box up; bit 1: the call for help is
//!              offered (`0x56a620`); bit 2: the race is over
//! ```

use crate::live::{flags, put, Fields, Record};

const DRIVING: u32 = 1;
const HELP: u32 = 2;
const OVER: u32 = 4;

/// One pause-menu record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Menu {
    pub mode: u32,
    pub driving: bool,
    pub help: bool,
    pub over: bool,
}

impl Default for Menu {
    /// The quick rally's, nothing offered beyond the page.
    fn default() -> Menu {
        Menu { mode: 1, driving: false, help: false, over: false }
    }
}

impl Record for Menu {
    const TAG: [u8; 4] = *b"MNU1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.mode, flags([(self.driving, DRIVING), (self.help, HELP), (self.over, OVER)])]);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let [mode, flags] = payload.u32s()?;
        Some(Menu { mode, driving: flags & DRIVING != 0, help: flags & HELP != 0, over: flags & OVER != 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn the_record_round_trips() {
        round_trip(&Menu { mode: 3, driving: true, help: true, over: false });
        assert_eq!(round_trip(&Menu { over: true, ..Menu::default() }).len(), 8);
    }
}
