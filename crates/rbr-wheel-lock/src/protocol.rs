//! HID command payloads for wheel lock protocols.

/// Thrustmaster lock command (4 bytes): report id 0x40, command 0x11, then lock value as u16 LE.
/// Value maps 1..=max degrees to 0..=65535 over a 1080-degree range.
pub fn thrustmaster_command(degrees: u16) -> [u8; 4] {
    let value = ((65535.0 / 1080.0) * ((degrees.max(1) - 1) as f64)) as u16;
    let b = value.to_le_bytes();
    [0x40, 0x11, b[0], b[1]]
}

/// SimuCUBE / MMos-style temporary steering angle command (60 bytes).
pub fn simucube_angle_command(degrees: u16) -> [u8; 60] {
    let mut data = [0u8; 60];
    data[0] = 0x6B; // report id
    data[1] = 100; // set temporary variable
    data[2] = 1; // temporary steering angle
    data[3] = 0;
    let b = degrees.to_le_bytes();
    data[4] = b[0];
    data[5] = b[1];
    data
}

/// Open FFBoard axis angle command (64 bytes).
pub fn openffb_angle_command(degrees: u16) -> [u8; 64] {
    let mut data = [0u8; 64];
    data[0] = 0xA1; // report id
    data[1] = 0x00; // write
    data[2] = 0x01; // axis class (u16 LE)
    data[3] = 0xA0;
    data[4] = 0x00; // axis instance
    data[5] = 0x01; // angle command (u16 LE)
    data[6] = 0x00;
    data[7] = 0x00;
    data[8] = 0x00;
    data[9..17].copy_from_slice(&(degrees as u64).to_le_bytes());
    data
}

/// InnerTesting lock commands (three 8-byte reports).
pub fn innertesting_commands(degrees: u16) -> ([u8; 8], [u8; 8], [u8; 8]) {
    let cmd0 = [0x01, 0xF5, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    let cmd1 = [0x01, 0xF8, 0x09, 0x01, 0x06, 0x01, 0x00, 0x00];
    let b = degrees.to_le_bytes();
    let cmd2 = [0x01, 0xF8, 0x81, b[0], b[1], 0x00, 0x00, 0x00];
    (cmd0, cmd1, cmd2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thrustmaster_command_values() {
        assert_eq!(thrustmaster_command(1), [0x40, 0x11, 0x00, 0x00]);
        assert_eq!(thrustmaster_command(2), [0x40, 0x11, 60, 0x00]);
        assert_eq!(thrustmaster_command(1080), [0x40, 0x11, 0xC2, 0xFF]);
    }

    #[test]
    fn simucube_command_shape() {
        let data = simucube_angle_command(540);
        assert_eq!(&data[0..4], &[0x6B, 100, 1, 0]);
        assert_eq!(&data[4..6], &540u16.to_le_bytes());
        assert!(data[6..].iter().all(|&b| b == 0));
    }

    #[test]
    fn openffb_command_shape() {
        let data = openffb_angle_command(1000);
        assert_eq!(&data[0..6], &[0xA1, 0x00, 0x01, 0xA0, 0x00, 0x01]);
        assert_eq!(&data[9..17], &1000u64.to_le_bytes());
        assert_eq!(data.len(), 64);
    }

    #[test]
    fn innertesting_command_shape() {
        let (a, b, c) = innertesting_commands(540);
        assert_eq!(a, [0x01, 0xF5, 0, 0, 0, 0, 0, 0]);
        assert_eq!(b, [0x01, 0xF8, 0x09, 0x01, 0x06, 0x01, 0, 0]);
        assert_eq!(&c[0..3], &[0x01, 0xF8, 0x81]);
        assert_eq!(&c[3..5], &540u16.to_le_bytes());
    }
}
