//! The camera record `rbr-standalone --live` writes after each frame's DMG1 record (a tagged record: tag, u32 length,
//! body), which the viewer's start camera follows. Little-endian body:
//!
//! ```text
//! u32 mode   the camera host's mode (`E15CamHost` +0x00): 10 while the start orbit runs, 1 from the go on
//! f32 angle  the start orbit's swing angle (`g_1660da0`), radians; 0 outside mode 10
//! ```
//!
//! The game side is `rbr_gameplay::camera_go`.

use crate::live::{put, Fields, Record};

/// The start orbit's mode, and the go's.
pub const MODE_START_ORBIT: u32 = 10;
pub const MODE_CHASE: u32 = 1;

/// One camera record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub mode: u32,
    pub angle: f32,
}

impl Camera {
    /// The swing angle while the start orbit runs.
    pub fn start_orbit(self) -> Option<f32> {
        (self.mode == MODE_START_ORBIT).then_some(self.angle)
    }
}

impl Record for Camera {
    const TAG: [u8; 4] = *b"CAM1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.mode, self.angle.to_bits()]);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(Camera { mode: payload.u32()?, angle: payload.f32()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn the_record_round_trips() {
        let camera = Camera { mode: MODE_START_ORBIT, angle: 1.5 };
        assert_eq!(round_trip(&camera).len(), 8);
        assert_eq!(camera.start_orbit(), Some(1.5));
        assert_eq!(Camera { mode: MODE_CHASE, angle: 0.0 }.start_orbit(), None);
    }
}
