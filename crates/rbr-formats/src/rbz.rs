//! Reader for the game's `.rbz` archives.
//!
//! An `.rbz` file is a plain ZIP archive using only method 0 (stored) and 8 (deflate), with no
//! encryption or extra fields. The game reads them with a statically linked minizip `unzip.c` (1.00), which checks no
//! CRC. `CFile::OpenExe` (0x401ba0) looks for a file loose first, then puts `.rbz` in place of its extension and tries
//! each folder of its path as an archive's name, all ignoring case.

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

pub use zip::read::ZipFile;
pub use zip::result::ZipError as Error;
pub use zip::ZipArchive;

/// The most bytes deflate packs into one (a match of 258 bytes in two bits). A file that states more than its own size
/// times this is damaged.
pub const DEFLATE_MOST: usize = 1032;

/// Opens an `.rbz` archive. Reading an entry to the end verifies its CRC-32.
pub fn open(path: &Path) -> Result<ZipArchive<BufReader<File>>, Error> {
    ZipArchive::new(BufReader::new(File::open(path)?))
}

/// The entry `name` (`Physics/physics.lsp`), its case and separators ignored: the game finds its files in archives
/// stored with `\` too (RallySimFans rewrites `physics.rbz` so).
///
/// [`by_name_in`] is the same lookup with the archive for the trace: when `RBR_DATA_TRACE` names a file, one line
/// per distinct `(archive, member)` pair is appended there ([`crate::trace`]). Nothing changes when it is unset.
pub fn by_name<'a, R: Read + Seek>(zip: &'a mut ZipArchive<R>, name: &str) -> Result<ZipFile<'a, R>, Error> {
    let same = |entry: &str| {
        entry.len() == name.len()
            && entry
                .bytes()
                .zip(name.bytes())
                .all(|(a, b)| a.eq_ignore_ascii_case(&b) || matches!((a, b), (b'/', b'\\') | (b'\\', b'/')))
    };
    match zip.index_for_name(name).or_else(|| zip.file_names().position(|entry| entry.is_ok_and(|entry| same(&entry))))
    {
        Some(index) => zip.by_index(index),
        None => Err(Error::FileNotFound),
    }
}

/// The entry `name` in the archive at `archive`: [`by_name`], tracing the lookup when `RBR_DATA_TRACE` names a
/// file (which archive, which member, found or not; [`crate::trace`]). The return value is unchanged.
pub fn by_name_in<'a, R: Read + Seek>(
    archive: &Path,
    zip: &'a mut ZipArchive<R>,
    name: &str,
) -> Result<ZipFile<'a, R>, Error> {
    match by_name(zip, name) {
        Ok(file) => {
            crate::trace::member(archive, name, true);
            Ok(file)
        }
        Err(e) => {
            crate::trace::member(archive, name, false);
            Err(e)
        }
    }
}

/// The bytes of the entry `name` in the open `zip` ([`by_name`], untraced). The error names the entry.
pub fn read<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<Vec<u8>, String> {
    bytes(by_name(zip, name)).map_err(|e| format!("{name}: {e}"))
}

/// The bytes of the entry `name` in the archive at `path`, the lookup traced ([`by_name_in`]). The error names both.
pub fn read_from(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut zip = open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let read = bytes(by_name_in(path, &mut zip, name));
    read.map_err(|e| format!("{}: {name}: {e}", path.display()))
}

fn bytes<R: Read>(entry: Result<ZipFile<'_, R>, Error>) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    entry?.read_to_end(&mut bytes)?;
    Ok(bytes)
}
