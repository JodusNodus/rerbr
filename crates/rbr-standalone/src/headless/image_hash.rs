//! A hash of the whole image after each step, for comparing two builds where a change must leave every word as it
//! was (`scripts/same-image.py`): `$RBR_IMAGE_HASH` names the file, a `u64` a step. The stack is left out, where a
//! change of the call structure moves words. With `$RBR_IMAGE_HASH_AT=N` the image at step `N` (the address and the
//! words of each page) goes to the file with `.image` added, for the words that differ.

use rbr_physics::mem::{Mem, Pages};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::ops::Range;
use std::path::PathBuf;

pub struct ImageHash {
    path: PathBuf,
    out: BufWriter<File>,
    /// The step whose image is written whole, the words outside the hash, and the steps hashed.
    dump_at: Option<u64>,
    skip: Range<u32>,
    steps: u64,
    /// The epoch the last step's hash ended, each page's hash then, and their sum.
    epoch: u64,
    pages: HashMap<u32, u64>,
    sum: u64,
}

fn page_hash(pages: &Pages, at: u32) -> u64 {
    // FNV-1a over the address and the words.
    let mix = |h: u64, word: u32| (h ^ u64::from(word)).wrapping_mul(0x0000_0100_0000_01b3);
    pages.page_words(at).fold(mix(0xcbf2_9ce4_8422_2325, at), mix)
}

impl ImageHash {
    /// The hash `$RBR_IMAGE_HASH` asks for, if any, without the words of `skip`.
    pub fn from_env(skip: Range<u32>) -> Result<Option<Self>, String> {
        let Some(path) = std::env::var_os("RBR_IMAGE_HASH").map(PathBuf::from) else { return Ok(None) };
        let out = File::create(&path).map(BufWriter::new).map_err(|e| format!("{}: {e}", path.display()))?;
        let dump_at = std::env::var("RBR_IMAGE_HASH_AT").ok().and_then(|n| n.parse().ok());
        Ok(Some(Self { path, out, dump_at, skip, steps: 0, epoch: 0, pages: HashMap::new(), sum: 0 }))
    }

    /// The image `mem` after a step.
    pub fn step(&mut self, mem: &Mem) -> Result<(), String> {
        let Some(pages) = mem.pages() else { return Err("RBR_IMAGE_HASH: the image is not in pages".into()) };
        for at in pages.pages_written_after(self.epoch).filter(|at| !self.skip.contains(at)) {
            let hash = page_hash(pages, at);
            self.sum ^= self.pages.insert(at, hash).unwrap_or(0) ^ hash;
        }
        self.epoch = pages.end_epoch();
        let io = |e| format!("RBR_IMAGE_HASH: {e}");
        self.out.write_all(&self.sum.to_le_bytes()).map_err(io)?;
        if self.dump_at == Some(self.steps) {
            let mut path = self.path.clone().into_os_string();
            path.push(".image");
            let mut image = File::create(&path).map(BufWriter::new).map_err(io)?;
            let mut at: Vec<_> = self.pages.keys().copied().collect();
            at.sort_unstable();
            for at in at {
                let words = std::iter::once(at).chain(pages.page_words(at));
                image.write_all(&words.flat_map(u32::to_le_bytes).collect::<Vec<_>>()).map_err(io)?;
            }
            image.flush().map_err(io)?;
        }
        self.steps += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.out.flush().map_err(|e| format!("RBR_IMAGE_HASH: {e}"))
    }
}

/// A hash of the held typed state (`rbr_physics::step::read::typed_state_hash`) after each step, independent of image-memory
/// layout: `$RBR_TYPED_HASH` names the file (a `u64` a step). With `$RBR_TYPED_HASH_AT=N` the per-subsystem section
/// hashes at step `N` go to the file with `.sections` added.
pub struct TypedHash {
    path: PathBuf,
    out: BufWriter<File>,
    dump_at: Option<u64>,
    steps: u64,
}

impl TypedHash {
    pub fn from_env() -> Result<Option<Self>, String> {
        let Some(path) = std::env::var_os("RBR_TYPED_HASH").map(PathBuf::from) else { return Ok(None) };
        let out = File::create(&path).map(BufWriter::new).map_err(|e| format!("{}: {e}", path.display()))?;
        let dump_at = std::env::var("RBR_TYPED_HASH_AT").ok().and_then(|n| n.parse().ok());
        Ok(Some(Self { path, out, dump_at, steps: 0 }))
    }

    pub fn step(&mut self, runner: &rbr_physics::step::runner::Runner) -> Result<(), String> {
        let io = |e| format!("RBR_TYPED_HASH: {e}");
        let hash = rbr_physics::step::read::typed_state_hash(runner).unwrap_or(0);
        self.out.write_all(&hash.to_le_bytes()).map_err(io)?;
        if self.dump_at == Some(self.steps) {
            let mut path = self.path.clone().into_os_string();
            path.push(".sections");
            let mut f = File::create(&path).map(BufWriter::new).map_err(io)?;
            if let Some(sections) = rbr_physics::step::read::typed_state_sections(runner) {
                for (name, h) in sections {
                    writeln!(f, "{name} {h:016x}").map_err(io)?;
                }
            }
            f.flush().map_err(io)?;
        }
        self.steps += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.out.flush().map_err(|e| format!("RBR_TYPED_HASH: {e}"))
    }
}
