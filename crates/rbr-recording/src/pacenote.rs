//! The pace-note record (`PCN1`) a live stepping process writes with each frame (`rbr_recording::live`): the step's
//! `CSigPaceNoteCallout` payloads (`rbr_gameplay::markers::PaceCallout`) with what the co-driver's handler (0x4b65b0,
//! `rbr-recomp/notes/sound.md` 10.2) looks up in the key list besides. Payload, little-endian:
//!
//! ```text
//! u32 count
//! then per callout:
//! u32 tag        the key's tag
//! u32 word1      the key's flag word (bit 31, the fired bit, cleared)
//! f32 seek_d     the payload's distance (E12_SeekD, 0x476bf0, at the callout's x)
//! f32 gap        E12_KeyGap (0x476b10): the key's distance to the next spoken key, -1 without one
//! i32 next_tag   the next key's tag (E12_KeyList::NextKey, 0x475de0), -1 at the end of the list
//! ```

use crate::live::{put, Fields, Record};

/// One callout as the co-driver's handler sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Callout {
    pub tag: u32,
    pub word1: u32,
    pub seek_d: f32,
    pub gap: f32,
    pub next_tag: i32,
}

impl Record for Vec<Callout> {
    const TAG: [u8; 4] = *b"PCN1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.len() as u32]);
        put(out, self.iter().flat_map(|c| [c.tag, c.word1, c.seek_d.to_bits(), c.gap.to_bits(), c.next_tag as u32]));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        payload.list(|callout| {
            Some(Callout {
                tag: callout.u32()?,
                word1: callout.u32()?,
                seek_d: callout.f32()?,
                gap: callout.f32()?,
                next_tag: callout.u32()? as i32,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn callouts_round_trip() {
        let callouts = vec![
            Callout { tag: 3, word1: 0x400, seek_d: 120.0, gap: 40.0, next_tag: 10 },
            Callout { tag: 0x16, next_tag: -1, ..Callout::default() },
        ];
        assert_eq!(round_trip(&callouts).len(), 4 + 2 * 20);
        round_trip(&Vec::<Callout>::new());
    }
}
