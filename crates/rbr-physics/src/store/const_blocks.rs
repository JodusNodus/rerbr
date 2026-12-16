//! The constant blocks (`ConstBlocks`): the only image words a step or presentation reads after the boot hands over,
//! named per owner, copied from the boot's image where the typed state is built ([`ConstBlocks::capture`]). They are
//! boot-built words no run writes and no typed home holds yet: the NGP collision system copies, the drive2-style
//! brake wall's tree outside the `.col` image, the car's and the bodies' member words (pointers and the dispatching
//! vtables), the flow object's words and the collect object's extents. The runner's image after the handover is
//! these blocks alone ([`ConstBlocks::into_mem`]): a read outside them, and any write, panics in every build.
//!
//! The set only shrinks: each owner's words leave it when a typed home or a decoded definition takes them.

use std::ops::Range;
use std::sync::Arc;

use crate::mem::{Backend, Mem};
use crate::store::defs::Blocks;

/// The named ranges, read once from the boot's image.
#[derive(Debug, Default)]
pub struct ConstBlocks {
    blocks: Blocks,
    /// Reads per owner (`image-survey`: the progress meter of the blocks' retirement).
    #[cfg(feature = "image-survey")]
    reads: std::sync::Mutex<std::collections::BTreeMap<&'static str, u64>>,
}

impl ConstBlocks {
    /// The `ranges` as `mem` holds them.
    pub fn capture(mem: &Mem, ranges: impl IntoIterator<Item = (Range<u32>, &'static str)>) -> Self {
        let mut blocks = Blocks::default();
        for (range, name) in ranges {
            blocks.add(mem, range.start, range.end - range.start, name);
        }
        Self {
            blocks,
            #[cfg(feature = "image-survey")]
            reads: Default::default(),
        }
    }

    /// Holds `words` (address, value, owner), decoded at the boot rather than read from its image.
    pub fn insert_words(&mut self, words: &[(u32, u32, &'static str)]) {
        for &(at, value, name) in words {
            self.blocks.insert(at, &value.to_le_bytes(), name);
        }
    }

    /// Each block's address, name and bytes, in address order.
    pub fn chunks(&self) -> impl Iterator<Item = (u32, &'static str, &[u8])> + '_ {
        self.blocks.chunks()
    }

    /// An image of the blocks alone, with NGP's runtime (`runtime`) where the boot's image has one.
    pub fn into_mem(self: Arc<Self>, runtime: Option<Arc<crate::ngp::layout::runtime::Runtime>>) -> Mem {
        let mut mem = Mem::with_backend(self);
        if let Some(runtime) = runtime {
            mem.set_ngp_runtime(runtime);
        }
        mem
    }
}

/// The reads per owner since the handover, written as the blocks go (`image-survey`): a line `OWNER READS` each to the
/// file `$RBR_IMAGE_SURVEY` names, else to stderr.
#[cfg(feature = "image-survey")]
impl Drop for ConstBlocks {
    fn drop(&mut self) {
        let reads = self.reads.get_mut().expect("the counter");
        if reads.is_empty() {
            return;
        }
        let lines: String = reads.iter().map(|(name, n)| format!("{name} {n}\n")).collect();
        match std::env::var_os("RBR_IMAGE_SURVEY") {
            Some(path) => {
                if let Err(e) = std::fs::write(&path, lines) {
                    eprintln!("RBR_IMAGE_SURVEY: {e}");
                }
            }
            None => eprint!("{lines}"),
        }
    }
}

impl Backend for ConstBlocks {
    #[inline]
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        let Some(bytes) = self.blocks.slice(at, out.len()) else { return false };
        #[cfg(feature = "image-survey")]
        if let Some(name) = self.blocks.name_at(at) {
            *self.reads.lock().expect("the counter").entry(name).or_default() += 1;
        }
        out.copy_from_slice(bytes);
        true
    }

    fn write(&self, at: u32, bytes: &[u8]) {
        panic!(
            "a write of {} bytes at {at:#x} after the handover: the image is the constant blocks alone",
            bytes.len()
        );
    }
}
