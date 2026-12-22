//! The hub record a live stepping process writes after each frame (`rbr-standalone --live`; the viewer places the
//! tyres and the body by it, `rbr_render::playback`). Ours. Little-endian:
//!
//! ```text
//! u32 tag         'HUB1'
//! u32 length      28, or 16 without the root
//! f32 offset[4]   each wheel's tyre `HubOffset` (the tyre tail's +0x6c, `wheel/layout/fields.rs`), wheels 0 to 3
//! f32 root[3]     the car model's origin in the car's frame (`-vecCenterOfGravity`), m
//! ```
//!
//! The wheel block's hub (`+0x140`) is the hub moved along the axle by `-HubOffset` (`M3B900`), and `Copy100` moves it
//! back to place the wheel; the recordings' wheel blocks do not hold the offset, which lives in the tyre.
//!
//! The root is where the original draws the model (`CCar::Vf28x`, 0x4ea020, sends it; `rbr_render::ghost`). A car built
//! from a spec of ours has none: its physics' origin is not its model's.
//!
//! It is one of the tagged records (`crate::live`), so a reader that does not know it skips it by its length.

use std::io;

use crate::{sized, word, WHEELS};

/// The tag.
pub const HUB1: [u8; 4] = *b"HUB1";
const OFFSET_BYTES: usize = 4 * WHEELS;
const PAYLOAD_BYTES: usize = OFFSET_BYTES + 12;

/// Where a car's tyres and model sit on its physics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hub {
    /// Each wheel's tyre `HubOffset`, m.
    pub offsets: [f32; WHEELS],
    /// The car model's origin in the car's frame, m, where the physics knows it.
    pub root: Option<[f32; 3]>,
}

/// The tagged record of `hub`.
pub fn record(hub: Hub) -> Vec<u8> {
    let payload: Vec<u8> = hub.offsets.iter().chain(hub.root.iter().flatten()).flat_map(|o| o.to_le_bytes()).collect();
    crate::live::record(HUB1, &payload)
}

/// Reads the record's payload (the bytes after its tag and length, `crate::live::read_records`).
pub fn from_payload(payload: &[u8]) -> io::Result<Hub> {
    let wrong = format!("a hub record of {} bytes", payload.len());
    if payload.len() == OFFSET_BYTES {
        let payload: &[u8; OFFSET_BYTES] = sized(payload, wrong)?;
        return Ok(Hub { offsets: std::array::from_fn(|k| f32::from_bits(word(payload, k))), root: None });
    }
    let payload: &[u8; PAYLOAD_BYTES] = sized(payload, wrong)?;
    let at = |k| f32::from_bits(word(payload, k));
    Ok(Hub { offsets: std::array::from_fn(at), root: Some(std::array::from_fn(|i| at(WHEELS + i))) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_round_trips() {
        let hub = Hub { offsets: [-0.045, -0.045, -0.04, 0.0], root: Some([0.0, 1.24, -0.31]) };
        let mut out = record(hub);
        out.extend_from_slice(b"SCN1");
        let records = crate::live::read_records(&mut &out[..]).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].0, HUB1);
        assert_eq!(from_payload(&records[0].1).unwrap(), hub);
        let bare = Hub { root: None, ..hub };
        let records = crate::live::read_records(&mut &[&record(bare)[..], b"SCN1"].concat()[..]).unwrap();
        assert_eq!(from_payload(&records[0].1).unwrap(), bare);
        assert!(from_payload(&[0; 4]).is_err());
    }
}
