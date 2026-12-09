//! Where a car's data files come from: the folder `<car>/data`, or the archive `<car>/data.acd` read in memory.
//! The game reads the archive when it is there (rustyAC's `acd.rs`, ported from the game); `Prefer` picks otherwise.
use crate::acd;
use std::collections::HashMap;
use std::path::Path;

/// Which of a car's two copies to read when it has both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefer {
    /// The game's choice: the archive.
    Archive,
    Folder,
}

/// A car's data files by lower-case name.
#[derive(Debug, Default)]
pub struct CarData {
    files: HashMap<String, Vec<u8>>,
    /// `"folder"` or `"data.acd"`.
    pub from: &'static str,
}

impl CarData {
    pub fn open(car: &Path, prefer: Prefer) -> Result<CarData, String> {
        let (folder, archive) = (car.join("data"), car.join("data.acd"));
        let use_archive = archive.is_file() && (prefer == Prefer::Archive || !folder.is_dir());
        if use_archive {
            Self::archive(car)
        } else if folder.is_dir() {
            Self::folder(&folder)
        } else {
            Err(format!("{}: no data folder or data.acd", car.display()))
        }
    }

    pub fn folder(dir: &Path) -> Result<CarData, String> {
        let mut files = HashMap::new();
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            if entry.path().is_file() {
                let bytes = std::fs::read(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
                files.insert(entry.file_name().to_string_lossy().to_lowercase(), bytes);
            }
        }
        Ok(CarData { files, from: "folder" })
    }

    /// `<car>/data.acd`, keyed by the car folder's name in lower case (the game's rule: 6 archives of the install,
    /// `Ford_Fiesta_Rally2` among them, only decrypt under the lower-cased name), else as the path spells it or as it is
    /// on disk.
    pub fn archive(car: &Path) -> Result<CarData, String> {
        let path = car.join("data.acd");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut names: Vec<String> = Vec::new();
        for name in [name_of(car), car.canonicalize().ok().and_then(|p| name_of(&p))].into_iter().flatten() {
            for n in [name.to_lowercase(), name] {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        for name in &names {
            let files = acd::decrypt(&bytes, &acd::key_from_name(name)?)?;
            // The right key turns `car.ini` into text with a `[HEADER]` section.
            if files.iter().any(|(n, b)| n.eq_ignore_ascii_case("car.ini") && b.windows(8).any(|w| w == b"[HEADER]")) {
                return Ok(CarData {
                    files: files.into_iter().map(|(n, b)| (n.to_lowercase(), b)).collect(),
                    from: "data.acd",
                });
            }
        }
        Err(format!("{}: does not decrypt with the key of its folder name (or its lower-case form): the archive belongs to a differently named folder", path.display()))
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.files.get(&name.to_lowercase()).map(Vec::as_slice)
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|b| String::from_utf8_lossy(b).into_owned())
    }

    pub fn names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.files.keys().map(String::as_str).collect();
        v.sort_unstable();
        v
    }
}
