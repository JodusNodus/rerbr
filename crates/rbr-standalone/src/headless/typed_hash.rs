//! A hash of the held typed state and the constant blocks after each step, for comparing two builds where a change must
//! leave every value as it was (`scripts/same-image.py`). The image after the boot's handover is the constant blocks
//! alone, so this covers every word a step or presentation reads.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

/// A hash of the held typed state and the constant blocks (`rbr_physics::step::read::typed_and_const_hash`) after
/// each step, independent of image-memory layout: `$RBR_TYPED_HASH` names the file (a `u64` a step). With
/// `$RBR_TYPED_HASH_AT=N` the per-subsystem section hashes at step `N` go to the file with `.sections` added.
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
        let hash = rbr_physics::step::read::typed_and_const_hash(runner).unwrap_or(0);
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
