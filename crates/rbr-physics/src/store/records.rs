//! The definition walk's records (`notes/physics.md` "Store seam", slice C4): each object the physics files, the
//! setups and the options are built in, as a word record in the original's layout, keyed by its allocation address
//! (the boot heap hands the addresses out in the original's order, so they are the original's and serve as ids).
//! The walk and the definitions' constructors write them through [`Words`], with no memory around them: an access
//! outside every record, or across a record's edge, panics. The boot store holds them as its blocks after the walk
//! (`BootStore::absorb`).

/// Word and byte access by address: the records' and the game memory's (`Mem`), so the definitions' constructors and
/// the NTweak walk run on either.
pub trait Words {
    fn u8(&self, at: u32) -> u8;
    fn set_u8(&mut self, at: u32, value: u8);
    fn u32(&self, at: u32) -> u32;
    fn set_u32(&mut self, at: u32, value: u32);
    /// Writes `bytes` from `at`.
    fn write(&mut self, at: u32, bytes: &[u8]);

    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }
    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits());
    }
}

impl Words for crate::mem::Mem {
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        crate::mem::Mem::u8(self, at)
    }
    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        crate::mem::Mem::set_u8(self, at, value)
    }
    #[inline]
    fn u32(&self, at: u32) -> u32 {
        crate::mem::Mem::u32(self, at)
    }
    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        crate::mem::Mem::set_u32(self, at, value)
    }
    #[inline]
    fn write(&mut self, at: u32, bytes: &[u8]) {
        self.map(at, bytes)
    }
}

/// `E09Vec4::Clear` (0x465d80) on the row at `at`: four zero words.
pub fn clear_row<W: Words + ?Sized>(words: &mut W, at: u32) {
    for k in 0..4 {
        words.set_u32(at + 4 * k, 0);
    }
}

/// The records, by start address, ascending (the boot heap allocates upward; the boot's fixed-address blocks above
/// the heap, NGP's image, are registered before it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Records(Vec<(u32, Box<[u8]>)>);

impl Records {
    /// Adds the zeroed record `at..at + len`, overlapping none.
    pub fn add(&mut self, at: u32, len: u32) {
        self.insert(at, vec![0; len as usize].into_boxed_slice());
    }

    /// Moves `other`'s records in, overlapping none.
    pub fn append(&mut self, other: Records) {
        for (at, bytes) in other.0 {
            self.insert(at, bytes);
        }
    }

    fn insert(&mut self, at: u32, bytes: Box<[u8]>) {
        let k = self.0.partition_point(|(start, _)| *start < at);
        if let Some((before, b)) = k.checked_sub(1).map(|j| &self.0[j]) {
            assert!(at >= before + b.len() as u32, "{at:#x}: overlaps the record at {before:#x}");
        }
        if let Some((after, _)) = self.0.get(k) {
            assert!(
                u64::from(at) + bytes.len() as u64 <= u64::from(*after),
                "{at:#x}: overlaps the record at {after:#x}"
            );
        }
        self.0.insert(k, (at, bytes));
    }

    /// The record that holds `at..at + len` and the offset there; `None` outside every record, an error across a
    /// record's edge.
    pub fn place(&self, at: u32, len: usize) -> Option<(usize, usize)> {
        let end = u64::from(at) + len as u64;
        let k = self.0.partition_point(|(start, b)| u64::from(*start) + b.len() as u64 <= u64::from(at));
        let (start, b) = self.0.get(k).filter(|(start, _)| u64::from(*start) < end)?;
        let inside = *start <= at && end <= u64::from(*start) + b.len() as u64;
        assert!(inside, "{at:#x}+{len:#x} crosses the record at {start:#x}+{:#x}", b.len());
        Some((k, (at - start) as usize))
    }

    /// The bytes `at..at + len`, where a record holds them.
    pub fn slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        self.place(at, len).map(|(k, o)| &self.0[k].1[o..o + len])
    }

    /// The bytes `at..at + len`, where a record holds them, to write.
    pub fn slice_mut(&mut self, at: u32, len: usize) -> Option<&mut [u8]> {
        self.place(at, len).map(|(k, o)| &mut self.0[k].1[o..o + len])
    }

    /// Cuts `at..at + len` out of the record that holds it (the record splits around it).
    pub fn cut(&mut self, at: u32, len: u32) {
        let (k, offset) = self.place(at, len as usize).unwrap_or_else(|| panic!("{at:#x}+{len:#x} is in no record"));
        let (start, bytes) = self.0.remove(k);
        let end = offset + len as usize;
        let parts = [(start, &bytes[..offset]), (at + len, &bytes[end..])];
        for (j, (part_at, part)) in parts.into_iter().filter(|(_, p)| !p.is_empty()).enumerate() {
            self.0.insert(k + j, (part_at, part.into()));
        }
    }

    /// The bytes of the record that starts at `at`.
    pub fn block(&self, at: u32) -> &[u8] {
        let k = self.0.binary_search_by_key(&at, |&(start, _)| start).expect("a record starts there");
        &self.0[k].1
    }

    /// The records' ranges.
    pub fn ranges(&self) -> impl Iterator<Item = std::ops::Range<u32>> + '_ {
        self.0.iter().map(|(at, b)| *at..at + b.len() as u32)
    }

    fn get(&self, at: u32, len: usize) -> &[u8] {
        self.slice(at, len).unwrap_or_else(|| panic!("{at:#x}+{len:#x} is in no record"))
    }

    fn get_mut(&mut self, at: u32, len: usize) -> &mut [u8] {
        self.slice_mut(at, len).unwrap_or_else(|| panic!("{at:#x}+{len:#x} is in no record"))
    }
}

impl Words for Records {
    fn u8(&self, at: u32) -> u8 {
        self.get(at, 1)[0]
    }
    fn set_u8(&mut self, at: u32, value: u8) {
        self.get_mut(at, 1)[0] = value;
    }
    fn u32(&self, at: u32) -> u32 {
        u32::from_le_bytes(self.get(at, 4).try_into().expect("a word"))
    }
    fn set_u32(&mut self, at: u32, value: u32) {
        self.get_mut(at, 4).copy_from_slice(&value.to_le_bytes());
    }
    fn write(&mut self, at: u32, bytes: &[u8]) {
        self.get_mut(at, bytes.len()).copy_from_slice(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_go_to_their_record() {
        let mut r = Records::default();
        r.add(0x100, 0x10);
        r.add(0x120, 0x10);
        r.set_u32(0x124, 7);
        r.write(0x108, b"ab\0");
        assert_eq!((r.u32(0x124), r.u8(0x109)), (7, b'b'));
        assert_eq!(r.slice(0x110, 4), None);
        r.cut(0x104, 4);
        assert_eq!(r.ranges().collect::<Vec<_>>(), [0x100..0x104, 0x108..0x110, 0x120..0x130]);
    }

    #[test]
    #[should_panic(expected = "is in no record")]
    fn a_word_outside_every_record_panics() {
        Records::default().u32(0x100);
    }

    #[test]
    #[should_panic(expected = "crosses the record")]
    fn a_word_across_an_edge_panics() {
        let mut r = Records::default();
        r.add(0x100, 0x10);
        r.u32(0x10e);
    }
}
