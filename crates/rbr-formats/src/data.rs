//! Data lookup over the retail install, with an optional 1.02 patch overlay.
//!
//! `RBR_DATA` is the extracted retail 1.0 install. `RBR_PATCH` (optional) is the 1.02 patch's
//! `files/Main_group` folder (`original/patch-1.02/files/Main_group`). The patch replaces some files
//! (the car shaders in `Fog/`, the executables), so a file the patch has wins over the install's, per
//! file. Names are DOS paths matched ignoring case, as in [`cars::resolve`]. See `notes/formats.md` "Shaders and vertex layouts".
//!
//! A car from outside the install (an RSF car, [`crate::rsf`]) takes one `Cars.ini` slot ([`Data::with_car`]): its
//! entry replaces the slot's in [`Data::car_slots`], and `Cars\` paths the install lacks resolve under its root. A
//! car's skin ([`Data::with_skin`], any car's) holds files over its model folder's.
//!
//! Further game folders ([`Data::with_layers`], `RBR_DATA_LAYERS`: the launcher's other RBR-family sources,
//! `notes/sources.md`) answer what the install and the patch lack, in their order, before the car root. Without
//! layers nothing changes.
//!
//! Our own fallback files come last, after the car root ([`crate::embedded`], `notes/standalone.md` "Standalone
//! data layer"): the repo's `base/` tree, compiled into the binary. Retail and patch always win, so nothing
//! changes while an install is present.

use crate::cars;
use std::path::{Path, PathBuf};

/// The environment variable [`Data::from_env`] reads the layers from: a path list, as `PATH`.
pub const LAYERS_ENV: &str = "RBR_DATA_LAYERS";

/// The install root and the patch overlay, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    install: PathBuf,
    patch: Option<PathBuf>,
    /// Further game folders, read after the install in their order.
    layers: Vec<PathBuf>,
    car: Option<(PathBuf, cars::CarEntry)>,
    /// The model folder a skin dresses (`Cars\\<model>`) and the skin's folder.
    skin: Option<(String, PathBuf)>,
}

impl Data {
    pub fn new(install: impl Into<PathBuf>, patch: Option<PathBuf>) -> Data {
        Data { install: install.into(), patch, layers: Vec::new(), car: None, skin: None }
    }

    /// The data with the game folders `layers` after the install, each file from the first that has it.
    pub fn with_layers(self, layers: Vec<PathBuf>) -> Data {
        Data { layers, ..self }
    }

    /// The further game folders ([`Data::with_layers`]).
    pub fn layers(&self) -> &[PathBuf] {
        &self.layers
    }

    /// The data with car `entry` in its slot (`entry.index`), its files under `root` (the RSF install).
    pub fn with_car(self, root: PathBuf, entry: cars::CarEntry) -> Data {
        Data { car: Some((root, entry)), ..self }
    }

    /// The data with the skin at `dir` over model folder `Cars\<model>`: a file the skin holds at the same path below
    /// it (`textures/<name>.dds`, `<model>_shader_settings_clear.ini`) replaces the model folder's.
    pub fn with_skin(self, model: &str, dir: PathBuf) -> Data {
        Data { skin: Some((format!("Cars\\{model}"), dir)), ..self }
    }

    /// The data without a skin: the model's own textures.
    pub fn without_skin(self) -> Data {
        Data { skin: None, ..self }
    }

    /// `Cars.ini`'s `entries` with [`Data::with_car`]'s entry in its slot.
    pub fn car_slots(&self, mut entries: Vec<cars::CarEntry>) -> Vec<cars::CarEntry> {
        if let Some((_, car)) = &self.car {
            entries.retain(|e| e.index != car.index);
            entries.push(car.clone());
            entries.sort_by_key(|e| e.index);
        }
        entries
    }

    /// The data named by `RBR_DATA` (and `RBR_PATCH`, and the path list `RBR_DATA_LAYERS`, if set). `None` when
    /// `RBR_DATA` is not set.
    pub fn from_env() -> Option<Data> {
        let install = std::env::var_os("RBR_DATA")?;
        let layers = std::env::var_os(LAYERS_ENV).map(|v| std::env::split_paths(&v).collect()).unwrap_or_default();
        Some(Data::new(install, std::env::var_os("RBR_PATCH").map(PathBuf::from)).with_layers(layers))
    }

    /// The install root.
    pub fn install(&self) -> &Path {
        &self.install
    }

    /// The patch overlay's root, if one is set.
    pub fn patch(&self) -> Option<&Path> {
        self.patch.as_deref()
    }

    /// The file for `dos_path`: the car's skin's when it has one, else the patch's when the patch has one, else the
    /// install's, else the car's root's. The embedded base layer ([`crate::embedded`]) is never returned: it has no
    /// path; [`read`](Self::read) serves its bytes. The install's `Root\` path (the extracted retail layout's folder
    /// of the game folder's own files) is also looked up without it, as an installed game holds those files at its
    /// top.
    ///
    /// When `RBR_DATA_TRACE` names a file, one line per distinct `dos_path` is appended there (which layer
    /// answered and what it resolved to; [`crate::trace`]). Nothing changes when it is unset.
    pub fn resolve(&self, dos_path: &str) -> Option<PathBuf> {
        let (outcome, found) = self.resolve_in(dos_path);
        crate::trace::resolve(dos_path, outcome, found.as_deref());
        found
    }

    /// The file's bytes for `dos_path`: the existing layers' file by path ([`resolve`](Self::resolve)), else the
    /// embedded base layer's bytes at the path. `None` when neither has it. The readers of base-able files
    /// (`notes/standalone.md` "Standalone data layer") use this; every other reader keeps [`resolve`](Self::resolve).
    ///
    /// Traced like [`resolve`](Self::resolve): the layer that answered (`embedded` for the compiled-in base).
    pub fn read(&self, dos_path: &str) -> Option<Vec<u8>> {
        let (outcome, found) = self.resolve_in(dos_path);
        match found {
            Some(path) => {
                let bytes = std::fs::read(&path).ok();
                crate::trace::resolve(dos_path, outcome, Some(&path));
                bytes
            }
            None => match crate::embedded::file(dos_path) {
                Some(bytes) => {
                    crate::trace::resolve(dos_path, "embedded", None);
                    Some(bytes.to_vec())
                }
                None => {
                    crate::trace::resolve(dos_path, "missing", None);
                    None
                }
            },
        }
    }

    /// An archive member's bytes: from the resolved archive (`archive_dos_path`) when it exists and holds it, else
    /// from the embedded base layer at the member path (e.g. `Misc/prime.lsp`). `None` when neither has it. NGP's
    /// `physics.rbz` and the stage texture archives stay on their own reads.
    ///
    /// Traced like [`rbz::by_name_in`](crate::rbz::by_name_in): the archive's lookup, then the embedded file's when it
    /// answers (a `resolve` line already says when the archive is missing; the embedded answer traces as `embedded`).
    pub fn member(&self, archive_dos_path: &str, member: &str) -> Option<Vec<u8>> {
        if let Some(path) = self.resolve(archive_dos_path) {
            let bytes = read_member(&path, member).ok();
            crate::trace::member(&path, member, bytes.is_some());
            if bytes.is_some() {
                return bytes;
            }
        }
        let bytes = crate::embedded::file(member)?;
        crate::trace::resolve(member, "embedded", None);
        Some(bytes.to_vec())
    }

    /// [`resolve`](Self::resolve) with which layer answered: `skin`, `patch`, `install`, `install-top`, `layer` or
    /// `car-root` (`missing` when none did).
    fn resolve_in(&self, dos_path: &str) -> (&'static str, Option<PathBuf>) {
        if let Some(found) = self.skin_file(dos_path) {
            return ("skin", Some(found));
        }
        if let Some(patch) = self.patch.as_deref() {
            if let Some(found) = cars::resolve(patch, dos_path) {
                return ("patch", Some(found));
            }
        }
        if let Some(found) = cars::resolve(&self.install, dos_path) {
            return ("install", Some(found));
        }
        let top = dos_path.strip_prefix("Root\\").or_else(|| dos_path.strip_prefix("Root/"));
        if let Some(found) = top.and_then(|top| cars::resolve(&self.install, top)) {
            return ("install-top", Some(found));
        }
        for layer in &self.layers {
            if let Some(found) = cars::resolve(layer, dos_path).or_else(|| cars::resolve(layer, top?)) {
                return ("layer", Some(found));
            }
        }
        let car = (|| {
            let (root, _) = self.car.as_ref()?;
            let first = dos_path.split(['\\', '/']).find(|c| !c.is_empty())?;
            first.eq_ignore_ascii_case("Cars").then(|| cars::resolve(root, dos_path))?
        })();
        match car {
            Some(found) => ("car-root", Some(found)),
            None => ("missing", None),
        }
    }

    /// The sound archive `Root\audio.dat`, else `audio.dat.disabled`, as a RallySimFans install renames it (read only;
    /// RSF plays FMOD banks instead).
    pub fn audio_dat(&self) -> Option<PathBuf> {
        self.resolve("Root\\audio.dat").or_else(|| self.resolve("Root\\audio.dat.disabled"))
    }

    /// The skin's file for `dos_path`, a path in the skinned model folder.
    fn skin_file(&self, dos_path: &str) -> Option<PathBuf> {
        let (folder, skin) = self.skin.as_ref()?;
        let folder = components(folder);
        let path = components(dos_path);
        let inside = path.len() > folder.len() && path.iter().zip(&folder).all(|(a, b)| a.eq_ignore_ascii_case(b));
        inside.then(|| cars::resolve(skin, &path[folder.len()..].join("\\")))?
    }
}

/// A DOS path's components.
fn components(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|c| !c.is_empty()).collect()
}

/// The archive member `member`'s bytes from the archive at `path` (case and separators ignored, as the game reads
/// them; [`crate::rbz::by_name`]). Untraced: [`Data::member`] traces the lookup.
fn read_member(path: &Path, member: &str) -> Result<Vec<u8>, String> {
    let mut zip = crate::rbz::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut entry = crate::rbz::by_name(&mut zip, member).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory for one test, with a file at each `(path, contents)` pair.
    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("rbr-data-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, contents) in files {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
            std::fs::write(file, contents).expect("write");
        }
        root
    }

    #[test]
    fn the_patch_file_wins_per_file_and_matches_case() {
        let install = tree(
            "install",
            &[("VertexShaders/fog/CarGlass.vso", "retail"), ("VertexShaders/fog/CarTexture.vso", "retail")],
        );
        let patch = tree("patch", &[("VertexShaders/Fog/CarGlass.vso", "1.02")]);
        let data = Data::new(&install, Some(patch.clone()));

        let glass = data.resolve("VertexShaders\\Fog\\CarGlass.vso").expect("glass");
        assert!(glass.starts_with(&patch));
        let texture = data.resolve("VertexShaders\\Fog\\CarTexture.vso").expect("texture");
        assert!(texture.starts_with(&install));
        assert_eq!(data.resolve("VertexShaders\\Fog\\Missing.vso"), None);
    }

    #[test]
    fn root_files_resolve_at_the_top_of_an_installed_game() {
        let extracted = tree("extracted", &[("Root/misc.rbz", "retail")]);
        let installed = tree("installed", &[("misc.rbz", "retail"), ("Scripts.rbz", "1.02")]);
        let file = Data::new(&extracted, None).resolve("Root/misc.rbz").expect("extracted");
        assert!(file.starts_with(&extracted));
        let data = Data::new(&installed, Some(installed.clone()));
        assert_eq!(data.resolve("Root\\misc.rbz"), Some(installed.join("misc.rbz")));
        assert_eq!(data.resolve("Root/Scripts.rbz"), Some(installed.join("Scripts.rbz")));
        assert_eq!(data.resolve("Root/season.dat"), None);
    }

    #[test]
    fn an_rsf_install_gives_its_renamed_audio_dat() {
        let rsf = tree("rsf-audio", &[("audio.dat.disabled", "retail")]);
        assert_eq!(Data::new(&rsf, None).audio_dat(), Some(rsf.join("audio.dat.disabled")));
        let both = tree("both-audio", &[("Root/audio.dat", "retail"), ("Root/audio.dat.disabled", "old")]);
        assert_eq!(Data::new(&both, None).audio_dat(), Some(both.join("Root/audio.dat")));
    }

    #[test]
    fn a_retail_car_takes_a_skin_too() {
        let install = tree("skin-retail", &[("Cars/IMPREZA03/Textures/body.dds", "car")]);
        let skin = tree("skin-retail-dir", &[("textures/body.dds", "skin")]);
        let data = Data::new(&install, None).with_skin("impreza03", skin.clone());
        let read = |data: &Data| std::fs::read_to_string(data.resolve("Cars\\IMPREZA03\\Textures\\body.dds").unwrap());
        assert_eq!(read(&data).unwrap(), "skin");
        assert_eq!(read(&data.without_skin()).unwrap(), "car");
    }

    #[test]
    fn the_skin_file_wins_in_the_model_folder() {
        let install = tree("skin-install", &[("Cars/Cars.ini", "")]);
        let root = tree(
            "skin-root",
            &[
                ("Cars/Fiesta/Textures/body.dds", "car"),
                ("Cars/Fiesta/Textures/glass.dds", "car"),
                ("Cars/Fiesta/fiesta_shader_settings_clear.ini", "car"),
                ("Cars/Fiesta/skins/Monte/textures/body.dds", "skin"),
                ("Cars/Fiesta/skins/Monte/fiesta_shader_settings_clear.ini", "skin"),
            ],
        );
        let entry = crate::car_pack::model_entry("Fiesta", "fiesta");
        let data = Data::new(&install, None).with_car(root.clone(), entry);
        let skinned = data.clone().with_skin("Fiesta", root.join("Cars/Fiesta/skins/Monte"));
        let read = |data: &Data, path: &str| std::fs::read_to_string(data.resolve(path).expect(path)).unwrap();
        assert_eq!(read(&data, "Cars\\Fiesta\\Textures\\body.dds"), "car");
        assert_eq!(read(&skinned, "Cars\\fiesta\\Textures\\BODY.dds"), "skin");
        assert_eq!(read(&skinned, "Cars\\Fiesta\\fiesta_shader_settings_clear.ini"), "skin");
        assert_eq!(read(&skinned, "Cars\\Fiesta\\Textures\\glass.dds"), "car");
        assert!(skinned.resolve("Cars\\Cars.ini").unwrap().starts_with(&install));
    }

    /// A layer answers only what the install lacks, the first layer before the next, its `Root\` files at its top too.
    #[test]
    fn layers_answer_what_the_install_lacks_in_order() {
        let install = tree("layers-install", &[("Maps/track-10_O.lbs", "install")]);
        let first = tree("layers-first", &[("Maps/track-10_O.lbs", "first"), ("audio.dat", "first")]);
        let second = tree("layers-second", &[("audio.dat", "second"), ("Maps/track-11_O.lbs", "second")]);
        let data = Data::new(&install, None).with_layers(vec![first.clone(), second.clone()]);
        let read = |path: &str| std::fs::read_to_string(data.resolve(path).expect(path)).unwrap();
        assert_eq!(read("Maps\\track-10_O.lbs"), "install");
        assert_eq!(read("Root\\audio.dat"), "first");
        assert_eq!(read("Maps\\track-11_O.lbs"), "second");
        assert_eq!(data.resolve_in("Maps\\track-11_O.lbs").0, "layer");
        assert_eq!(data.resolve("Maps\\track-12_O.lbs"), None);
    }

    #[test]
    fn without_a_patch_only_the_install_is_read() {
        let install = tree("no-patch", &[("PixelShaders/fog/CarGlass.pso", "retail")]);
        let data = Data::new(&install, None);
        let glass = data.resolve("PixelShaders\\Fog\\CarGlass.pso").expect("glass");
        assert!(glass.starts_with(&install));
    }

    /// A small `.rbz` holding `member` with `contents`, at `dir/name`.
    fn zip(dir: &Path, name: &str, member: &str, contents: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        let file = std::fs::File::create(&path).expect("zip");
        let mut writer = zip::ZipWriter::new(file);
        writer.start_file(member, zip::write::SimpleFileOptions::default()).expect("entry");
        use std::io::Write;
        writer.write_all(contents).expect("write");
        writer.finish().expect("finish");
        path
    }

    /// An embedded file: its DOS path and bytes.
    fn embedded_file() -> (&'static str, &'static [u8]) {
        let path = "Strings\\bstrings.eng";
        (path, crate::embedded::file(path).expect("embedded"))
    }

    #[test]
    fn read_serves_the_layers_then_the_embedded() {
        let install = tree("read-install", &[("Maps/Tracks.ini", "retail")]);
        let data = Data::new(&install, None);
        // The filesystem layers win: `resolve` never returns the embedded files.
        let tracks = data.resolve("Maps\\Tracks.ini").expect("tracks");
        assert!(tracks.starts_with(&install));
        assert_eq!(data.resolve_in("Maps\\Tracks.ini").0, "install");
        assert_eq!(data.read("Maps\\Tracks.ini"), Some(b"retail".to_vec()));
        assert_eq!(data.read("Maps\\Missing.ini"), None);
        assert_eq!(data.resolve("Maps\\Missing.ini"), None);
        assert_eq!(data.resolve_in("Maps\\Missing.ini").0, "missing");
        // What nothing else has comes from the embedded base (case and separators ignored).
        let (path, bytes) = embedded_file();
        let missing = Data::new(tree("read-empty", &[]), None);
        assert_eq!(missing.resolve(path), None);
        assert_eq!(missing.read(path), Some(bytes.to_vec()));
        assert_eq!(missing.read(&path.to_ascii_lowercase().replace('\\', "/")), Some(bytes.to_vec()));
        // ... but never when a layer has it (as a filesystem path, with separators for the platform).
        let file = path.replace('\\', "/");
        let shadowed = Data::new(tree("read-shadow", &[(file.as_str(), "retail")]), None);
        assert_eq!(shadowed.read(path), Some(b"retail".to_vec()));
    }

    #[test]
    fn member_prefers_the_archive_then_the_embedded() {
        let install = tree("member-install", &[]);
        zip(&install, "misc.rbz", "Misc/prime.lsp", b"archive");
        let data = Data::new(&install, None);
        // The archive holds the member: its bytes win.
        assert_eq!(data.member("Root\\misc.rbz", "Misc/prime.lsp"), Some(b"archive".to_vec()));
        // Case and separators are ignored, as the game reads them.
        assert_eq!(data.member("Root/misc.rbz", "misc\\PRIME.lsp"), Some(b"archive".to_vec()));
        // The archive lacks the member: the embedded file answers, else nothing.
        let (path, bytes) = embedded_file();
        let nowhere = Data::new(tree("member-nowhere", &[]), None);
        assert_eq!(nowhere.member("Root\\misc.rbz", path), Some(bytes.to_vec()));
        assert_eq!(nowhere.member("Root\\misc.rbz", "Misc/absent.ini"), None);
    }
}
