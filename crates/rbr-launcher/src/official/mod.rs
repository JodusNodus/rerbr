//! ReRBR's own content packs (`docs/packs.md`): a car's folder (`docs/cars.md`) or a BTB stage's with a manifest
//! ([`MANIFEST`]) in it. An installed pack is that folder in `<player>/official/`, apart from what the player added
//! themselves; the manifest in it is the record of its version. The Add installs one (`content::kind::pack`), and
//! `rerbr --pack` makes the archive to publish, checked by installing it; [`catalogue`] downloads the published ones, which [`gallery`] shows.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::content::kind::pack;
use crate::job::{with_path, Temp};

pub mod catalogue;
pub mod gallery;

/// The packs' folder in the player's folder: `vehicles/<folder>/` and `tracks/<folder>/`, as the player's own.
pub const DIR: &str = "official";
/// The manifest's name in a pack's folder.
pub const MANIFEST: &str = "rerbr-pack.json";
/// What the lists call the source of a pack's car or stage.
pub const SOURCE: &str = "ReRBR pack";
/// The newest manifest format this launcher reads.
const FORMAT: u64 = 1;

/// The file in a car's folder in `vehicles/` that says an earlier ReRBR put it there: it kept its own cars so, before
/// they were packs. A player's own folder has none.
const COPY_STAMP: &str = "builtin-version";
/// The version such a copy counts as, of the pack of its name.
pub const COPY_VERSION: &str = "0";

type Fail = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Car,
    Stage,
}

impl Kind {
    /// The folder in `home` with this kind's installed packs.
    pub fn dir(self, home: &Path) -> PathBuf {
        home.join(DIR).join(match self {
            Kind::Car => rbr_btb::player::VEHICLES,
            Kind::Stage => rbr_btb::player::TRACKS,
        })
    }
}

/// A pack's manifest. The fields' rules are in `docs/packs.md`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    /// What it is, in a line.
    pub about: String,
    pub version: String,
    /// The installed folder's name, which times, setups and ghosts are kept under: the same in every version.
    pub folder: String,
    /// Raised by a version that drives differently: times compare only within one number.
    pub driving: u32,
    /// The oldest ReRBR that plays it.
    pub min_rerbr: String,
    pub licence: String,
    /// The credits its licences ask for, a line each.
    pub credits: Vec<String>,
}

impl Manifest {
    /// Reads and checks a manifest's text.
    pub fn parse(text: &str) -> Result<Manifest, Fail> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{MANIFEST}: {e}"))?;
        let format = value["format"].as_u64().ok_or_else(|| format!("{MANIFEST}: no format number"))?;
        if format > FORMAT {
            return Err("it is made for a newer ReRBR: update ReRBR first".into());
        }
        let manifest: Manifest = serde_json::from_value(value).map_err(|e| format!("{MANIFEST}: {e}"))?;
        let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        let version = crate::update::key;
        let bad = [
            ("id", !manifest.id.split('-').all(word)),
            ("name", manifest.name.trim().is_empty()),
            ("about", manifest.about.trim().is_empty()),
            ("version", version(&manifest.version).is_none() || manifest.version.contains(['/', '\\'])),
            ("folder", crate::archive::safe_folder(&manifest.folder).as_ref() != Some(&manifest.folder)),
            ("min_rerbr", version(&manifest.min_rerbr).is_none()),
            ("licence", manifest.licence.trim().is_empty()),
        ];
        if let Some((field, _)) = bad.iter().find(|(_, bad)| *bad) {
            return Err(format!("{MANIFEST}: a bad {field}"));
        }
        Ok(manifest)
    }

    /// The ReRBR it needs, when that is newer than this one.
    pub fn needs(&self) -> Option<&str> {
        let version = crate::update::key;
        (version(&self.min_rerbr) > version(env!("CARGO_PKG_VERSION"))).then_some(self.min_rerbr.as_str())
    }

    /// Itself, when this ReRBR plays it.
    fn usable(self) -> Result<Manifest, Fail> {
        match self.needs() {
            Some(version) => Err(format!("it needs ReRBR {version} or newer: update ReRBR first")),
            None => Ok(self),
        }
    }

    /// Whether this version is above `other`'s.
    pub fn newer_than(&self, other: &Manifest) -> bool {
        crate::update::key(&self.version) > crate::update::key(&other.version)
    }

    /// The manifest of the pack in `folder`, when this ReRBR plays it.
    pub fn read(folder: &Path) -> Result<Manifest, Fail> {
        let path = folder.join(MANIFEST);
        Manifest::parse(&fs::read_to_string(&path).map_err(with_path(&path))?)?.usable()
    }
}

/// The manifests of the packs installed in `home`, and one of version [`COPY_VERSION`] for each of the [`copies`]
/// without its pack: a published pack is an update of it.
pub fn installed(home: &Path) -> Vec<Manifest> {
    let dirs = [Kind::Car, Kind::Stage].map(|kind| fs::read_dir(kind.dir(home)));
    let folders = dirs.into_iter().flatten().flatten().filter_map(Result::ok);
    let mut packs: Vec<Manifest> = folders.filter_map(|e| Manifest::read(&e.path()).ok()).collect();
    for copy in copies(home) {
        let id = copy.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !packs.iter().any(|m| m.id == id) {
            packs.push(Manifest {
                name: id.clone(),
                folder: id.clone(),
                id,
                kind: Kind::Car,
                version: COPY_VERSION.to_owned(),
                about: String::new(),
                driving: 0,
                min_rerbr: String::new(),
                licence: String::new(),
                credits: Vec::new(),
            });
        }
    }
    packs
}

/// Whether the car in `folder` is a copy an earlier ReRBR left ([`COPY_STAMP`]).
pub fn is_copy(folder: &Path) -> bool {
    folder.join(COPY_STAMP).is_file()
}

/// The folders of those copies in `home`. The player goes on driving them as they are.
pub fn copies(home: &Path) -> impl Iterator<Item = PathBuf> {
    let folders = fs::read_dir(home.join(rbr_btb::player::VEHICLES)).into_iter().flatten().filter_map(Result::ok);
    folders.map(|e| e.path()).filter(|folder| is_copy(folder))
}

/// Removes the copies in `home` whose pack is installed: it has their name and their setups.
pub fn drop_replaced_copies(home: &Path) {
    let packs = Kind::Car.dir(home);
    for copy in copies(home) {
        if copy.file_name().is_some_and(|name| Manifest::read(&packs.join(name)).is_ok()) {
            if let Err(e) = fs::remove_dir_all(&copy) {
                eprintln!("launcher: {}: {e}", copy.display());
            }
        }
    }
}

/// `rerbr --pack FOLDER MANIFEST OUT [TEXT…]`.
pub fn cli(args: &[String]) -> Result<(), Fail> {
    let [folder, manifest, out, texts @ ..] = args else {
        return Err("usage: rerbr --pack FOLDER MANIFEST OUT [TEXT…]".into());
    };
    let path = pack_folder(Path::new(folder), Path::new(manifest), texts, Path::new(out))?;
    let mut hash = Sha256::new();
    let size = File::open(&path).and_then(|mut f| io::copy(&mut f, &mut hash)).map_err(with_path(&path))?;
    println!("{}\nsize   {size}\nsha256 {:x}", path.display(), hash.finalize());
    Ok(())
}

/// Packs the car or stage in `folder` with the manifest file `manifest` and its licences' `texts` (files) as
/// `<out>/<id>-<version>.zip`, once a trial install of the archive has worked. A version packed already is never
/// written over.
fn pack_folder(folder: &Path, manifest: &Path, texts: &[String], out: &Path) -> Result<PathBuf, Fail> {
    let text = fs::read_to_string(manifest).map_err(with_path(manifest))?;
    let about = Manifest::parse(&text)?.usable()?;
    // A car is only known to work with the ReRBR it was made with: an older one may lack what it needs.
    let (version, this) = (crate::update::key, env!("CARGO_PKG_VERSION"));
    if about.kind == Kind::Car && version(&about.min_rerbr) < version(this) {
        let (name, min) = (&about.name, &about.min_rerbr);
        return Err(format!("{name} says it works from ReRBR {min}, but this is {this}: set its min_rerbr to that"));
    }
    let name = format!("{}-{}.zip", about.id, about.version);
    let path = out.join(&name);
    if path.exists() {
        return Err(format!("{} is there already: raise the version", path.display()));
    }
    fs::create_dir_all(out).map_err(with_path(out))?;
    let temp = Temp::create(out, "packing")?;
    let staged = temp.0.join(&name);
    write_zip(folder, &about.folder, &text, texts, &staged).map_err(with_path(&staged))?;
    let source = crate::content::source::open(&staged)?;
    let top = [about.folder.clone()];
    pack::install(&*source, &top, &temp.0.join("trial"), &|_| {}, &AtomicBool::new(false))?;
    fs::rename(&staged, &path).map_err(with_path(&path))?;
    Ok(path)
}

/// Writes the files of `folder`, the manifest `text` and the `licences` (files, into `licences/`) under `<top>/` into
/// the zip `to`: the same files give the same bytes. Hidden files and programs are left out.
fn write_zip(folder: &Path, top: &str, text: &str, licences: &[String], to: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(File::create(to)?));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    zip.start_file(format!("{top}/{MANIFEST}"), options)?;
    zip.write_all(text.as_bytes())?;
    for path in licences.iter().map(Path::new) {
        zip.start_file(format!("{top}/licences/{}", path.file_name().unwrap_or_default().to_string_lossy()), options)?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    for (rel, path) in crate::codriver_packs::walk(folder) {
        if rel == MANIFEST || rel.split('/').any(|part| part.starts_with('.')) || crate::content::kind::program(&rel) {
            continue;
        }
        zip.start_file(format!("{top}/{rel}"), options)?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    zip.finish()?.flush()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::content::kind::btb::tests::{synthetic_stage, write};

    /// A manifest's text for the stage folder `Yard`.
    pub fn manifest(version: &str, driving: u32) -> String {
        format!(
            r#"{{"format": 1, "id": "yard", "kind": "stage", "name": "The Yard", "about": "A yard", "version": "{version}", "folder": "Yard",
            "driving": {driving}, "min_rerbr": "0.1.0-alpha.1", "licence": "GPL-3.0-or-later", "credits": []}}"#
        )
    }

    #[test]
    fn a_manifest_is_read_and_a_bad_one_says_why() {
        let good = manifest("1.2.0", 3);
        let read = Manifest::parse(&good).unwrap();
        assert_eq!((read.id.as_str(), read.kind, read.driving), ("yard", Kind::Stage, 3));
        let why = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            Manifest::parse(&good.replace(from, to)).unwrap_err()
        };
        assert!(why("\"format\": 1", "\"format\": 2").contains("newer ReRBR"));
        let newer = Manifest::parse(&good.replace("0.1.0-alpha.1", "99.0.0")).unwrap();
        assert_eq!((read.needs(), newer.needs()), (None, Some("99.0.0")));
        assert!(newer.usable().unwrap_err().contains("needs ReRBR 99.0.0"));
        assert!(why("\"yard\"", "\"../yard\"").ends_with("a bad id"));
        assert!(why("\"Yard\"", "\"../Yard\"").ends_with("a bad folder"));
        assert!(why("1.2.0", "new").ends_with("a bad version"));
        assert!(why("1.2.0", "1.2.0-a/b").ends_with("a bad version"));
        assert!(why("GPL-3.0-or-later", " ").ends_with("a bad licence"));
        assert!(why("\"credits\": []", "\"credit\": []").contains("credits"));
    }

    #[test]
    fn a_packed_folder_is_the_same_each_time_and_never_written_over() {
        let dir = crate::test_dir("official-pack");
        let (stage, about) = (dir.join("Kiln"), dir.join("yard.json"));
        synthetic_stage(&stage, "The Yard");
        write(&stage.join(".notes"), b"mine");
        write(&about, manifest("1.0.0", 1).as_bytes());
        write(&dir.join("GPL.txt"), b"the licence");
        let texts = [dir.join("GPL.txt").display().to_string()];
        let first = pack_folder(&stage, &about, &texts, &dir.join("a")).unwrap();
        assert_eq!(first, dir.join("a/yard-1.0.0.zip"));
        let second = pack_folder(&stage, &about, &texts, &dir.join("b")).unwrap();
        assert_eq!(fs::read(&first).unwrap(), fs::read(second).unwrap());
        let names = crate::content::source::names(&*crate::content::source::open(&first).unwrap());
        assert!(names.contains(&format!("Yard/{MANIFEST}")) && names.contains(&"Yard/sub/keep.txt".to_owned()));
        assert!(names.contains(&"Yard/licences/GPL.txt".to_owned()), "{names:?}");
        assert!(
            !names.iter().any(|n| n.ends_with(".exe") || n.ends_with(".dll") || n.ends_with(".notes")),
            "{names:?}"
        );
        assert!(pack_folder(&stage, &about, &texts, &dir.join("a")).unwrap_err().contains("raise the version"));
        // A car is packed only for the ReRBR it is packed with.
        let car = |min: &str| manifest("1.0.0", 1).replace("stage", "car").replace("0.1.0-alpha.1", min);
        let car = |min: &str| {
            write(&about, car(min).as_bytes());
            pack_folder(&stage, &about, &texts, &dir.join("c")).unwrap_err()
        };
        assert!(car("0.1.0-alpha.1").contains("set its min_rerbr"));
        assert!(car("99.0.0").contains("needs ReRBR 99.0.0"));
        assert!(car(env!("CARGO_PKG_VERSION")).starts_with("the car can't start"));
        // A folder that does not install is not packed.
        write(&about, manifest("1.0.0", 1).as_bytes());
        fs::remove_file(stage.join("Textures.ZIP")).unwrap();
        assert!(pack_folder(&stage, &about, &texts, &dir.join("c")).unwrap_err().starts_with("not a BTB stage"));
        assert_eq!(fs::read_dir(dir.join("c")).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
