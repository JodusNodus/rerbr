//! The game's sound archive, `Root/audio.dat` (`notes/formats.md` "Audio"), whose files the game opens as `Audio\...`.

use std::path::Path;

use crate::dat::{self, Entry};

/// The archive's root directory, which the game's `Audio\` paths replace.
const ROOT: &str = "C:/Projects/Rally_7/TargetMedia_Develop/Pc/Debug/World/Audio/";

/// `Root/audio.dat`, read whole.
pub struct AudioDat {
    bytes: Vec<u8>,
    entries: Vec<Entry>,
}

impl AudioDat {
    pub fn open(path: &Path) -> Result<AudioDat, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        AudioDat::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<AudioDat, String> {
        let entries = dat::parse(&bytes).map_err(|e| e.to_string())?;
        Ok(AudioDat { bytes, entries })
    }

    /// The files, by the path under `Audio/` with `/` separators (`Cars/subaru.eng`).
    pub fn files(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.entries.iter().filter(|e| !e.is_dir).filter_map(|e| {
            let path = e.path.get(ROOT.len()..).filter(|_| e.path.starts_with(ROOT))?;
            Some((path, dat::file_data(&self.bytes, e)?))
        })
    }
}
