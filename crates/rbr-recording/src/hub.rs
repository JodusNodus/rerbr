//! The hub record a live stepping process writes after each frame (`rbr-standalone --live`; the viewer places the
//! tyres and the body by it, `rbr_render::playback`). Ours. Little-endian:
//!
//! ```text
//! u32 tag         'HUB1'
//! u32 length      28
//! f32 offset[4]   each wheel's tyre `HubOffset` (the tyre tail's +0x6c, `wheel/layout/fields.rs`), wheels 0 to 3
//! f32 root[3]     the car model's origin in the car's frame, m
//! ```
//!
//! The wheel block's hub (`+0x140`) is the hub moved along the axle by `-HubOffset` (`M3B900`), and `Copy100` moves it
//! back to place the wheel; the recordings' wheel blocks do not hold the offset, which lives in the tyre.
//!
//! The root is where the original draws the model (`-vecCenterOfGravity`, which `CCar::Vf28x`, 0x4ea020, sends;
//! `rbr_render::ghost`).

use crate::live::{put_floats, Fields, Record};
use crate::WHEELS;

/// Where a car's tyres and model sit on its physics.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hub {
    /// Each wheel's tyre `HubOffset`, m.
    pub offsets: [f32; WHEELS],
    /// The car model's origin in the car's frame, m.
    pub root: [f32; 3],
}

impl Record for Hub {
    const TAG: [u8; 4] = *b"HUB1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, self.offsets.into_iter().chain(self.root));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(Hub { offsets: payload.f32s()?, root: payload.f32s()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips() {
        let hub = Hub { offsets: [-0.045, -0.045, -0.04, 0.0], root: [0.0, 1.24, -0.31] };
        assert_eq!(round_trip(&hub).len(), 28);
    }
}
