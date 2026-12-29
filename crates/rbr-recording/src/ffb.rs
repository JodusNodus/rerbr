//! The steering-force record a live stepping process writes after each frame (`rbr-standalone --live`; the viewer
//! drives the wheel's force feedback from it). Ours: the game sends the force to the wheel, not a record.
//! Little-endian:
//!
//! ```text
//! u32 tag     'FFB1'
//! u32 length  8
//! f32 force   the steering force (`steering_ffb::force`), [-1, 1] before the player's settings
//! u32 surface the percentage NGP's car took its force-feedback sensitivity by: 0 gravel, 1 tarmac, 2 snow
//!             (`rbr_physics::car_body::ffb_curve::surface_index`; the viewer's pause menu reshapes the force to a new one)
//! ```
//!
//! An older process's record ends after the force (length 4): the surface is not known.

use crate::live::{put, Fields, Record};

/// One steering-force record.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Steering {
    pub force: f32,
    /// 0 gravel, 1 tarmac, 2 snow; `None` from an older process.
    pub surface: Option<u32>,
}

impl Record for Steering {
    const TAG: [u8; 4] = *b"FFB1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.force.to_bits()].into_iter().chain(self.surface));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let force = payload.f32()?;
        let surface = if payload.is_empty() { None } else { Some(payload.u32()?) };
        Some(Steering { force, surface })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{from_payload, tests::round_trip};

    #[test]
    fn a_record_round_trips() {
        assert_eq!(round_trip(&Steering { force: -0.375, surface: Some(2) }).len(), 8);
    }

    /// An older process's 4-byte record reads without the surface.
    #[test]
    fn an_old_record_reads() {
        assert_eq!(round_trip(&Steering { force: 0.5, surface: None }), 0.5f32.to_le_bytes());
        assert!(from_payload::<Steering>(&[0; 6]).is_err());
    }
}
