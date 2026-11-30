//! A disk memo for the build's slow, pure steps (the road's long textures, the hedge prototypes): the result of a function
//! of its inputs is kept in `CACHE/fast-v2/` under a key made of the inputs and of the source of the modules the step runs,
//! so it is read back instead of made again, and a change to that source (or to an input file) makes a new entry.
//! Results are byte for byte what the step makes. `RBR_TM_NO_MEMO=1` (or `--no-memo` of `build`) turns it off.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder under the stage's cache; bump it with any change to what the memo stores or how it keys.
pub const FOLDER: &str = "fast-v2";

static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Sets the memo's folder (`CACHE/fast-v2`) for the process; `None` (or the environment's switch) turns it off. First call wins.
pub fn set_cache(cache: Option<&Path>) {
    let off = std::env::var_os("RBR_TM_NO_MEMO").is_some_and(|v| !v.is_empty() && v != "0");
    let _ = DIR.set(cache.filter(|_| !off).map(|c| c.join(FOLDER)));
}

/// A 128-bit FNV-style hash (two lanes) of the parts, as 32 hex digits. Each part is length-prefixed.
pub fn key(parts: &[&[u8]]) -> String {
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4u64);
    let mut eat = |byte: u8| {
        a = (a ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        b = (b.rotate_left(5) ^ u64::from(byte)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    };
    for part in parts {
        part.len().to_le_bytes().into_iter().for_each(&mut eat);
        part.iter().copied().for_each(&mut eat);
    }
    format!("{a:016x}{b:016x}")
}

/// The hash of a file's bytes (a missing file hashes as such).
pub fn file_key(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => key(&[&bytes]),
        Err(e) => key(&[e.to_string().as_bytes()]),
    }
}

/// The hash of a folder's files (names and bytes, subfolders included, in name order).
pub fn dir_key(dir: &Path) -> String {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = read.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    let keys: Vec<String> =
        files.iter().map(|f| format!("{} {}", f.strip_prefix(dir).unwrap_or(f).display(), file_key(f))).collect();
    key(&[keys.join("\n").as_bytes()])
}

/// The file of `name` for `inputs` made by `sources`: `NAME-INPUTS-SOURCES.bin`.
fn file(dir: &Path, name: &str, inputs: &str, sources: &str) -> PathBuf {
    dir.join(format!("{name}-{inputs}-{sources}.bin"))
}

/// The bytes kept under `name` for `inputs` made by `sources` (both are [`key`]s), if any.
pub fn get(name: &str, inputs: &str, sources: &str) -> Option<Vec<u8>> {
    let dir = DIR.get()?.as_ref()?;
    std::fs::read(file(dir, name, inputs, sources)).ok()
}

/// Keeps `bytes` under `name` for `inputs` made by `sources`, and drops the entries of the same inputs made by other sources
/// (an edit of the code leaves one entry of each, not one for every edit). Best effort: a failure only costs the next build its speed-up.
pub fn put(name: &str, inputs: &str, sources: &str, bytes: &[u8]) {
    let Some(Some(dir)) = DIR.get() else { return };
    let path = file(dir, name, inputs, sources);
    let tmp = dir.join(format!("{name}-{inputs}.tmp{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::create_dir_all(dir);
    if std::fs::write(&tmp, bytes).is_err() || std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    let prefix = format!("{name}-{inputs}-");
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file_name = old.file_name();
        let file_name = file_name.to_string_lossy();
        if file_name.starts_with(&prefix) && file_name.ends_with(".bin") && old.path() != path {
            let _ = std::fs::remove_file(old.path());
        }
    }
}

/// `make()`'s bytes, from the memo when `inputs` were seen before with the same `sources` (the text of the modules `make` runs).
pub fn bytes(
    name: &str,
    inputs: &[&[u8]],
    sources: &[&str],
    make: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let (inputs, sources) = (key(inputs), key(&sources.iter().map(|s| s.as_bytes()).collect::<Vec<_>>()));
    if let Some(hit) = get(name, &inputs, &sources) {
        return Ok(hit);
    }
    let made = make()?;
    put(name, &inputs, &sources, &made);
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_differ_by_part_boundaries_and_content() {
        assert_ne!(key(&[b"ab", b"c"]), key(&[b"a", b"bc"]));
        assert_ne!(key(&[b"a"]), key(&[b"b"]));
        assert_eq!(key(&[b"a", b"b"]), key(&[b"a", b"b"]));
    }
}
