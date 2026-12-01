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
//! Our own fallback files come last, after the car root ([`Data::base`], `notes/standalone.md` "Standalone data
//! layer"): the `base/` folder of the repository, whose paths mirror the game's DOS paths (archive members as
//! loose files at their member path, e.g. `base/Misc/prime.lsp`). Retail and patch always win, so nothing changes
//! while an install is present.

use crate::cars;
use std::path::{Path, PathBuf};

/// The install root and the patch overlay, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    install: PathBuf,
    patch: Option<PathBuf>,
    car: Option<(PathBuf, cars::CarEntry)>,
    /// The model folder a skin dresses (`Cars\\<model>`) and the skin's folder.
    skin: Option<(String, PathBuf)>,
    /// Our own fallback files ([`locate_base`]), looked up after the car root.
    base: Option<PathBuf>,
}

impl Data {
    pub fn new(install: impl Into<PathBuf>, patch: Option<PathBuf>) -> Data {
        Data { install: install.into(), patch, car: None, skin: None, base: locate_base() }
    }

    /// The data with the fallback `base/` folder `dir` (its files at the game's DOS paths).
    pub fn with_base(mut self, dir: PathBuf) -> Data {
        self.base = Some(dir);
        self
    }

    /// The data without the fallback `base/` folder.
    pub fn without_base(mut self) -> Data {
        self.base = None;
        self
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

    /// The data named by `RBR_DATA` (and `RBR_PATCH`, if set). `None` when `RBR_DATA` is not set.
    pub fn from_env() -> Option<Data> {
        let install = std::env::var_os("RBR_DATA")?;
        Some(Data::new(install, std::env::var_os("RBR_PATCH").map(PathBuf::from)))
    }

    /// The install root.
    pub fn install(&self) -> &Path {
        &self.install
    }

    /// Our own fallback files' folder, if one was found ([`locate_base`]).
    pub fn base(&self) -> Option<&Path> {
        self.base.as_deref()
    }

    /// The patch overlay's root, if one is set.
    pub fn patch(&self) -> Option<&Path> {
        self.patch.as_deref()
    }

    /// The file for `dos_path`: the car's skin's when it has one, else the patch's when the patch has one, else the
    /// install's, else the car's root's, else the fallback `base/` folder's ([`locate_base`]). The install's `Root\`
    /// path (the extracted retail layout's folder of the game folder's own files) is also looked up without it, as an
    /// installed game holds those files at its top.
    ///
    /// When `RBR_DATA_TRACE` names a file, one line per distinct `dos_path` is appended there (which layer
    /// answered and what it resolved to; [`crate::trace`]). Nothing changes when it is unset.
    pub fn resolve(&self, dos_path: &str) -> Option<PathBuf> {
        let (outcome, found) = self.resolve_in(dos_path);
        crate::trace::resolve(dos_path, outcome, found.as_deref());
        found
    }

    /// An archive member's bytes: from the resolved archive (`archive_dos_path`) when it exists and holds it, else
    /// from the base's loose file at the member path (`base/<member>`, e.g. `base/Misc/prime.lsp`). `None` when
    /// neither has it. NGP's `physics.rbz` and the stage texture archives stay on their own reads.
    ///
    /// Traced like [`rbz::by_name_in`](crate::rbz::by_name_in): one line per distinct archive member lookup, `found`
    /// when either source held it. When the archive itself does not resolve, nothing is traced unless the base has
    /// the member (a `resolve` line already says the archive is missing).
    pub fn member(&self, archive_dos_path: &str, member: &str) -> Option<Vec<u8>> {
        let archive = self.resolve(archive_dos_path);
        if let Some(path) = archive.as_deref() {
            if let Ok(bytes) = read_member(path, member) {
                crate::trace::member(path, member, true);
                return Some(bytes);
            }
            if let Some(bytes) = self.base_member(member) {
                crate::trace::member(path, member, true);
                return Some(bytes);
            }
            crate::trace::member(path, member, false);
            return None;
        }
        if let Some((file, bytes)) = self.base_member_file(member) {
            crate::trace::member(&file, member, true);
            return Some(bytes);
        }
        None
    }

    /// The base's loose file at the archive member path `member`, read.
    fn base_member(&self, member: &str) -> Option<Vec<u8>> {
        let (_, bytes) = self.base_member_file(member)?;
        Some(bytes)
    }

    /// The base's loose file at the archive member path `member`: its path and its bytes.
    fn base_member_file(&self, member: &str) -> Option<(PathBuf, Vec<u8>)> {
        let base = self.base.as_deref()?;
        let file = components(member).into_iter().fold(base.to_path_buf(), |file, c| file.join(c));
        std::fs::read(&file).ok().map(|bytes| (file, bytes))
    }

    /// [`resolve`](Self::resolve) with which layer answered: `skin`, `patch`, `install`, `install-top`,
    /// `car-root` or `base` (`missing` when none did).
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
        if let Some(top) = top {
            if let Some(found) = cars::resolve(&self.install, top) {
                return ("install-top", Some(found));
            }
        }
        let car = (|| {
            let (root, _) = self.car.as_ref()?;
            let first = dos_path.split(['\\', '/']).find(|c| !c.is_empty())?;
            first.eq_ignore_ascii_case("Cars").then(|| cars::resolve(root, dos_path))?
        })();
        if let Some(found) = car {
            return ("car-root", Some(found));
        }
        if let Some(base) = self.base.as_deref() {
            let found = components(dos_path).into_iter().fold(base.to_path_buf(), |found, c| found.join(c));
            if found.is_file() {
                return ("base", Some(found));
            }
        }
        ("missing", None)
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

/// The fallback `base/` folder: the first that exists wins.
///
/// 1. `RERBR_BASE` (an explicit folder);
/// 2. beside the executable, per platform package layout: macOS `../Resources/base`, Linux AppImage
///    `../share/rerbr/base` (relative to `usr/bin`), Windows `base` beside the exe (plain `base` beside the exe
///    anywhere);
/// 3. in development, the repository's `base/` (`base/` beside this crate's manifest, two up).
///
/// The executable's folder is computed once; `RERBR_BASE` is read on every call so tests can override it.
pub fn locate_base() -> Option<PathBuf> {
    locate_base_in(std::env::var_os("RBR_BASE").map(PathBuf::from), exe_base_dir())
}

/// [`locate_base`] with its inputs given: the `RBR_BASE` folder and the executable's folder.
fn locate_base_in(rerbr_base: Option<PathBuf>, exe_dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    candidates.extend(rerbr_base);
    if let Some(dir) = exe_dir {
        candidates.push(platform_base(&dir));
        let plain = dir.join("base");
        if plain != platform_base(&dir) {
            candidates.push(plain);
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../base"));

    candidates.into_iter().find(|dir| dir.is_dir())
}

/// The `base/` folder beside the executable at `dir`, per platform package layout.
fn platform_base(dir: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        dir.join("../Resources/base")
    } else if cfg!(target_os = "linux") {
        dir.join("../share/rerbr/base")
    } else {
        dir.join("base")
    }
}

/// The executable's folder, computed once.
fn exe_base_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf))).clone()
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

    #[test]
    fn base_is_the_last_layer() {
        let install = tree("base-install", &[("Maps/Tracks.ini", "retail")]);
        let base = tree("base-dir", &[("Maps/Tracks.ini", "base"), ("Maps/TrackSettings.ini", "base")]);
        let data = Data::new(&install, None).with_base(base.clone());
        // Retail wins over the base.
        let tracks = data.resolve("Maps\\Tracks.ini").expect("tracks");
        assert!(tracks.starts_with(&install));
        assert_eq!(data.resolve_in("Maps\\Tracks.ini").0, "install");
        // The base supplies what nothing else has, traced as `base`.
        assert_eq!(data.resolve("Maps\\TrackSettings.ini"), Some(base.join("Maps/TrackSettings.ini")));
        assert_eq!(data.resolve_in("Maps\\TrackSettings.ini").0, "base");
        assert_eq!(data.resolve("Maps\\Missing.ini"), None);
        assert_eq!(data.resolve_in("Maps\\Missing.ini").0, "missing");
        // Without the base, the fallback file is gone.
        assert_eq!(data.without_base().resolve("Maps\\TrackSettings.ini"), None);
    }

    #[test]
    fn member_prefers_the_archive_then_the_base() {
        let install = tree("member-install", &[]);
        zip(&install, "misc.rbz", "Misc/prime.lsp", b"archive");
        let base = tree("member-base", &[("Misc/prime.lsp", "loose")]);
        let data = Data::new(&install, None).with_base(base);
        // The archive holds the member: its bytes win.
        assert_eq!(data.member("Root\\misc.rbz", "Misc/prime.lsp"), Some(b"archive".to_vec()));
        // Case and separators are ignored, as the game reads them.
        assert_eq!(data.member("Root/misc.rbz", "misc\\PRIME.lsp"), Some(b"archive".to_vec()));
    }

    #[test]
    fn member_falls_back_to_the_base_loose_file() {
        let install = tree("member-fallback-install", &[]);
        zip(&install, "misc.rbz", "Misc/other.ini", b"other");
        let base = tree("member-fallback-base", &[("Misc/prime.lsp", "loose"), ("Strings/bstrings.eng", "strings")]);
        let data = Data::new(&install, None).with_base(base);
        // The archive lacks the member: the base's loose file answers.
        assert_eq!(data.member("Root\\misc.rbz", "Misc/prime.lsp"), Some(b"loose".to_vec()));
        // Neither has it.
        assert_eq!(data.member("Root\\misc.rbz", "Misc/absent.ini"), None);
        // The archive itself is missing: the base still answers, then nothing.
        assert_eq!(data.member("Root\\strings.rbz", "Strings/bstrings.eng"), Some(b"strings".to_vec()));
        assert_eq!(data.member("Root\\strings.rbz", "Strings/absent.eng"), None);
        // Without the base, the fallback is gone but the archive still answers.
        let bare = data.without_base();
        assert_eq!(bare.member("Root\\misc.rbz", "Misc/prime.lsp"), None);
        assert_eq!(bare.member("Root\\misc.rbz", "Misc/other.ini"), Some(b"other".to_vec()));
    }

    #[test]
    fn locate_base_prefers_rerbr_base_exe_then_repo() {
        let root = tree("locate", &[]);
        let (rerbr, exe) = (root.join("rerbr"), root.join("exe"));
        let platform = platform_base(&exe);
        std::fs::create_dir_all(&platform).unwrap();
        std::fs::create_dir_all(&rerbr).unwrap();
        assert_eq!(locate_base_in(Some(rerbr.clone()), Some(exe.clone())), Some(rerbr));
        assert_eq!(locate_base_in(None, Some(exe.clone())), Some(platform));
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../base");
        assert_eq!(locate_base_in(None, Some(root.join("nope"))), repo.is_dir().then_some(repo));
    }

    #[test]
    fn rerbr_base_sets_the_data_base() {
        let dir = tree("rerbr-base-env", &[("Maps/Tracks.ini", "base")]);
        std::env::set_var("RBR_BASE", &dir);
        let data = Data::new(dir.join("nowhere"), None);
        assert_eq!(data.base(), Some(dir.as_path()));
        assert_eq!(data.resolve("Maps\\Tracks.ini"), Some(dir.join("Maps/Tracks.ini")));
        std::env::remove_var("RBR_BASE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
