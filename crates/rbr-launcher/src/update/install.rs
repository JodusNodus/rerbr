//! The update's install: the release's file for this system, checked against its `update.txt` (its first line our
//! signature of the rest, as the pack list's), takes the place of the one that runs.
//!
//! On Linux that is the AppImage: one file, renamed over the old one. The old one runs on until it is closed.
//!
//! On Windows the zip's files take the place of the files the launcher runs from. All of it is unpacked before a file
//! is touched. Windows lets a running program's file be renamed, but not written over or removed: the old files
//! move to `.update/old` beside the programs and go at the next start ([`finish`]). A swap that fails, or that was cut
//! short, puts them back.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::thread::JoinHandle;
use std::time::Duration;

use rbr_formats::rbz;
use rbr_lang::t;

use super::Release;
use crate::job::{with_path, Counter, Report};
use crate::official::catalogue::{download, hash, signed_json, KEYS};

type Fail = String;

/// The release's file that names its packages, made by `scripts/sign-release.sh`.
const LIST: &str = "update.txt";
/// The update's folder in the programs' folder: the download, and the files on their way in and out.
const DIR: &str = ".update";
/// The download's folder beside the AppImage, whose folder is the player's own (Downloads, say).
const APPIMAGE_DIR: &str = ".rerbr-update";
const NEW: &str = "new";
const OLD: &str = "old";
/// The launcher's file.
const LAUNCHER: &str = "rerbr.exe";

/// A release's package for this system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    url: String,
    pub size: u64,
    sha256: String,
}

/// What an update replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The files of the programs' folder, on Windows.
    Folder(PathBuf),
    /// The AppImage's file, on Linux.
    AppImage(PathBuf),
}

impl Place {
    /// The running launcher's, when it is one of our packages (`scripts/package.sh` sets `RERBR_PACKAGE`) and can be
    /// written to.
    pub fn find() -> Option<Place> {
        option_env!("RERBR_PACKAGE")?;
        let program = std::env::current_exe().ok()?;
        if cfg!(windows) {
            let folder = program.parent()?;
            // Explorer runs a program in a zip from a copy of it alone.
            let unpacked = folder.join("viewer.exe").is_file();
            (unpacked && writable(&folder.join(DIR))).then(|| Place::Folder(folder.to_path_buf()))
        } else if cfg!(target_os = "linux") {
            let var = |name| std::env::var_os(name).map(PathBuf::from);
            let file = appimage(&program, var("APPIMAGE")?, &var("APPDIR")?)?;
            writable(&file.with_file_name(APPIMAGE_DIR)).then_some(Place::AppImage(file))
        } else {
            None
        }
    }

    /// Its package's name in the release's list.
    fn key(&self) -> String {
        match self {
            Place::Folder(_) => "windows".into(),
            Place::AppImage(_) => format!("linux-{}", std::env::consts::ARCH),
        }
    }
}

/// An update for `--screenshot`.
pub fn example() -> (Place, Package) {
    (Place::Folder(PathBuf::new()), Package { url: String::new(), size: 165_499_149, sha256: String::new() })
}

/// The AppImage `file`, mounted or extracted at `dir`, when `program` is in it: a program started from another AppImage
/// (a terminal, say) has that one's variables.
fn appimage(program: &Path, file: PathBuf, dir: &Path) -> Option<PathBuf> {
    (program.starts_with(dir.canonicalize().ok()?) && file.is_file()).then_some(file)
}

/// Whether the update's folder `dir` can be made.
fn writable(dir: &Path) -> bool {
    let made = fs::create_dir_all(dir).is_ok();
    // Only when it is empty.
    let _ = fs::remove_dir(dir);
    made
}

/// The package of `release` for `place`.
pub fn package(release: &Release, place: &Place) -> Result<Package, Fail> {
    let url = release.asset(LIST).ok_or_else(|| format!("{} has no {LIST}", release.tag))?;
    let text = crate::gvrc::agent().get(url).call().and_then(|mut r| r.body_mut().read_to_string());
    parse(release, &place.key(), &text.map_err(|e| format!("{LIST}: {e}"))?, KEYS)
}

/// The package `key` of `release` that its list `text` names, signed by one of `keys`.
fn parse(release: &Release, key: &str, text: &str, keys: &[[u8; 32]]) -> Result<Package, Fail> {
    let list = signed_json(LIST, text, keys)?;
    // Another release's list is signed too.
    if list["version"].as_str() != release.tag.strip_prefix('v') {
        return Err(format!("{LIST} is not {}'s", release.tag));
    }
    let file = &list[key];
    let url = file["name"].as_str().and_then(|name| release.asset(name));
    let package = |url: &str| Some(Package { url: url.to_owned(), size: file["size"].as_u64()?, sha256: hash(file)? });
    url.and_then(package).ok_or_else(|| format!("{LIST} names no file of {}", release.tag))
}

/// Downloads `package` and puts it in `place`: the launcher to start in this one's place.
pub fn install(place: &Place, package: &Package, report: Report<'_>, cancel: &AtomicBool) -> Result<PathBuf, Fail> {
    match place {
        Place::Folder(folder) => install_zip(folder, package, report, cancel),
        Place::AppImage(file) => install_appimage(file, package, report, cancel),
    }
}

/// Puts the AppImage `package` in the place of `file`, whose name stays: the player's shortcuts have it.
fn install_appimage(file: &Path, package: &Package, report: Report<'_>, cancel: &AtomicBool) -> Result<PathBuf, Fail> {
    let dir = file.with_file_name(APPIMAGE_DIR);
    clear(&dir, &package.sha256)?;
    let new = download(&dir, &package.url, package.size, &package.sha256, report, cancel)?;
    // It may be run by whom the old one may.
    let permissions = fs::metadata(file).map_err(with_path(file))?.permissions();
    fs::set_permissions(&new, permissions).map_err(with_path(&new))?;
    // On the disk before the old file goes.
    File::open(&new).and_then(|f| f.sync_all()).map_err(with_path(&new))?;
    fs::rename(&new, file).map_err(with_path(file))?;
    let _ = fs::remove_dir(&dir);
    Ok(file.to_path_buf())
}

/// Puts the files of the zip `package` in the place of `folder`'s.
fn install_zip(folder: &Path, package: &Package, report: Report<'_>, cancel: &AtomicBool) -> Result<PathBuf, Fail> {
    let dir = folder.join(DIR);
    clear(&dir, &package.sha256)?;
    let zip = download(&dir, &package.url, package.size, &package.sha256, report, cancel)?;
    let files = unpack(&zip, &dir.join(NEW), report, cancel)?;
    swap(folder, files)?;
    Ok(folder.join(LAUNCHER))
}

/// Starts the installed `launcher` with this one's arguments.
pub fn restart(launcher: &Path) -> Result<(), String> {
    // An AppImage started with this flag, for want of FUSE, is not told of it, and the new one needs it too.
    let dir = std::env::var_os("APPDIR").map(PathBuf::from);
    let name = dir.as_deref().and_then(Path::file_name).map(|name| name.to_string_lossy());
    let extracted = name.is_some_and(|name| name.starts_with("appimage_extracted_"));
    // The runtime reads the first flag only.
    crate::data_folder::start(launcher, extracted.then_some("--appimage-extract-and-run"))
}

/// Removes what earlier tries left in the update's folder `dir`, but for the download of the package `sha256`.
fn clear(dir: &Path, sha256: &str) -> Result<(), Fail> {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with(sha256) {
            continue;
        }
        let removed = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        removed.map_err(with_path(&path))?;
    }
    Ok(())
}

/// Unpacks `zip` into the folder `to`: its files, by their paths in the zip's one folder.
fn unpack(zip: &Path, to: &Path, report: Report<'_>, cancel: &AtomicBool) -> Result<Vec<PathBuf>, Fail> {
    let mut archive = rbz::open(zip).map_err(with_path(zip))?;
    let mut count = Counter { step: t!("update.unpacking"), done: 0, total: 0, report, cancel };
    for index in 0..archive.len() {
        count.total += archive.by_index_raw(index).map_err(with_path(zip))?.size();
    }
    let mut files = Vec::new();
    let mut buffer = vec![0; 64 << 10];
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(with_path(zip))?;
        let name = String::from_utf8_lossy(entry.name_raw()).into_owned();
        if name.ends_with(['/', '\\']) {
            continue;
        }
        let file = below(&name).ok_or_else(|| t!("update.bad_path", file = zip.display(), path = name))?;
        let path = to.join(&file);
        fs::create_dir_all(path.parent().unwrap_or(to)).map_err(with_path(&path))?;
        let mut out = File::create(&path).map_err(with_path(&path))?;
        loop {
            let n = entry.read(&mut buffer).map_err(with_path(&path))?;
            if n == 0 {
                break;
            }
            out.write_all(&buffer[..n]).map_err(with_path(&path))?;
            count.add(n as u64)?;
        }
        // On the disk before the old file goes.
        out.sync_all().map_err(with_path(&path))?;
        files.push(file);
    }
    if !files.iter().any(|f| f == Path::new(LAUNCHER)) {
        return Err(t!("update.no_launcher", file = zip.display(), launcher = LAUNCHER));
    }
    Ok(files)
}

/// The path `name` has below the zip's one folder; PowerShell, which makes our zip, divides folders with `\`.
fn below(name: &str) -> Option<PathBuf> {
    let (_, rest) = name.split_once(['/', '\\'])?;
    let plain = |part: &str| !matches!(part, "" | "." | "..") && !part.contains(':');
    rest.split(['/', '\\']).map(|part| plain(part).then_some(part)).collect()
}

/// Puts the unpacked `files` in their places in `folder`, the old ones aside; on a failure the old ones are back.
fn swap(folder: &Path, mut files: Vec<PathBuf>) -> Result<(), Fail> {
    let (new, old) = (folder.join(DIR).join(NEW), folder.join(DIR).join(OLD));
    fs::create_dir_all(&old).map_err(with_path(&old))?;
    // The launcher last: cut short before it, the next start is still the old one's, which puts its files back.
    files.sort_by_key(|f| f == Path::new(LAUNCHER));
    let one = |file: &PathBuf| {
        let place = folder.join(file);
        if place.exists() {
            rename(&place, &old.join(file))?;
        }
        rename(&new.join(file), &place)
    };
    files.iter().try_for_each(one).map_err(|e| match undo(folder) {
        Ok(()) => t!("update.undone", why = e),
        Err(undone) => t!("update.not_undone", why = e, then = undone),
    })
}

/// Puts the old files back in `folder`.
fn undo(folder: &Path) -> Result<(), Fail> {
    let old = folder.join(DIR).join(OLD);
    files_in(&old).iter().try_for_each(|file| rename(&old.join(file), &folder.join(file)))
}

/// Ends the update the last run made in `folder`, if any: puts the old files back when it was cut short, and removes
/// what is left of it on a thread, since the old launcher may still be closing.
pub fn finish(folder: &Path) -> Option<JoinHandle<()>> {
    let dir = folder.join(DIR);
    if !dir.join(OLD).is_dir() {
        return None;
    }
    if !files_in(&dir.join(NEW)).is_empty() {
        if let Err(e) = undo(folder) {
            eprintln!("launcher: the update that was cut short: {e}");
            return None;
        }
    }
    Some(std::thread::spawn(move || {
        if let Err(e) = patiently(|| fs::remove_dir_all(&dir)) {
            eprintln!("launcher: {}: {e}", dir.display());
        }
    }))
}

/// The files in `dir` and its folders, by their paths in it.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = PathBuf::from(entry.file_name());
        if entry.path().is_dir() {
            files.extend(files_in(&entry.path()).into_iter().map(|file| name.join(file)));
        } else {
            files.push(name);
        }
    }
    files
}

/// Moves the file `from` to `to`, its folder made.
fn rename(from: &Path, to: &Path) -> Result<(), Fail> {
    fs::create_dir_all(to.parent().unwrap_or(to)).map_err(with_path(to))?;
    patiently(|| fs::rename(from, to)).map_err(with_path(to))
}

/// `act`, tried again for two seconds: a virus scanner may hold a file just written, and a closing program its own.
fn patiently(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..20 {
        if act().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    act()
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};
    use zip::write::SimpleFileOptions;

    use super::*;

    static NOTHING: AtomicBool = AtomicBool::new(false);

    /// A zip as `scripts/package.sh` makes it, with `files`.
    fn zipped(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// An installed ReRBR in `dir`, with a file of the player's.
    fn installed(dir: &Path) -> PathBuf {
        let folder = dir.join("ReRBR");
        fs::create_dir_all(&folder).unwrap();
        for name in [LAUNCHER, "viewer.exe", "mine.old"] {
            fs::write(folder.join(name), "old").unwrap();
        }
        folder
    }

    /// The text of each of `folder`'s files, but for the update's.
    fn texts(folder: &Path) -> Vec<(String, String)> {
        let files = files_in(folder).into_iter().filter(|f| !f.starts_with(DIR));
        let text =
            |f: PathBuf| (f.display().to_string().replace('\\', "/"), fs::read_to_string(folder.join(&f)).unwrap());
        let mut texts: Vec<_> = files.map(text).collect();
        texts.sort();
        texts
    }

    fn named(texts: &[(&str, &str)]) -> Vec<(String, String)> {
        texts.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
    }

    /// The package of the file `path`, already downloaded into the update's folder `dir`.
    fn downloaded(dir: &Path, path: &Path) -> Package {
        let bytes = fs::read(path).unwrap();
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        fs::create_dir_all(dir).unwrap();
        fs::copy(path, dir.join(format!("{sha256}.zip"))).unwrap();
        Package { url: "http://127.0.0.1:9/none".into(), size: bytes.len() as u64, sha256 }
    }

    #[test]
    fn the_package_is_the_one_our_list_names_for_the_release() {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
        let signed = |json: serde_json::Value| {
            let json = json.to_string();
            let signature: String = pair.sign(json.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect();
            format!("{signature}\n{json}")
        };
        let sha256 = "ab".repeat(32);
        let list = |version: &str, name: &str| {
            signed(serde_json::json!({ "version": version, "windows": { "name": name, "size": 5, "sha256": sha256 } }))
        };
        let assets = vec![("a.zip".to_owned(), "https://x/a.zip".to_owned())];
        let release = Release { tag: "v0.2.0".into(), notes: String::new(), assets };
        let package = Package { url: "https://x/a.zip".into(), size: 5, sha256: sha256.clone() };
        assert_eq!(parse(&release, "windows", &list("0.2.0", "a.zip"), &[key]), Ok(package));
        // Signed for Windows alone, as the releases before Linux's updates.
        assert!(parse(&release, "linux-x86_64", &list("0.2.0", "a.zip"), &[key])
            .unwrap_err()
            .contains("names no file"));
        let why = |text: &str, key| parse(&release, "windows", text, &[key]).unwrap_err();
        assert!(why(&list("0.2.0", "a.zip"), [0; 32]).contains("wrong signature"));
        assert!(why(&list("0.2.0", "a.zip").replace("0.2.0", "0.3.0"), key).contains("wrong signature"));
        assert!(why(&list("0.1.0", "a.zip"), key).contains("is not v0.2.0's"));
        assert!(why(&list("0.2.0", "b.zip"), key).contains("names no file"));
        assert!(why(&signed(serde_json::json!({ "version": "0.2.0" })), key).contains("names no file"));
    }

    #[test]
    fn an_update_replaces_our_files_keeps_the_player_s_and_goes_at_the_next_start() {
        let dir = crate::test_dir("update-install");
        let folder = installed(&dir);
        let zip = dir.join("a.zip");
        // PowerShell's separators, and a file in a folder of its own.
        zipped(&zip, &[(r"ReRBR\rerbr.exe", "new"), (r"ReRBR\viewer.exe", "new"), (r"ReRBR\more\a.txt", "new")]);
        let package = downloaded(&folder.join(DIR), &zip);
        fs::write(folder.join(DIR).join("earlier.part"), "x").unwrap();
        assert_eq!(install_zip(&folder, &package, &|_| {}, &NOTHING), Ok(folder.join(LAUNCHER)));
        let updated = named(&[("mine.old", "old"), ("more/a.txt", "new"), (LAUNCHER, "new"), ("viewer.exe", "new")]);
        assert_eq!(texts(&folder), updated);
        finish(&folder).unwrap().join().unwrap();
        assert!(!folder.join(DIR).exists());
        assert_eq!(texts(&folder), updated);
        assert!(finish(&folder).is_none());
    }

    #[test]
    fn a_package_that_is_wrong_or_cancelled_changes_nothing() {
        let dir = crate::test_dir("update-refused");
        let folder = installed(&dir);
        let before = texts(&folder);
        let zip = dir.join("a.zip");
        let run = |files: &[(&str, &str)], cancelled| {
            zipped(&zip, files);
            let package = downloaded(&folder.join(DIR), &zip);
            let failed = install_zip(&folder, &package, &|_| {}, &AtomicBool::new(cancelled)).unwrap_err();
            assert_eq!(texts(&folder), before, "{failed}");
            failed
        };
        assert!(run(&[("ReRBR/viewer.exe", "new")], false).contains("no rerbr.exe"));
        assert!(run(&[("ReRBR/rerbr.exe", "new"), ("ReRBR/../../a", "new")], false).contains("a bad path"));
        assert!(run(&[("ReRBR/rerbr.exe", "new"), (r"ReRBR\C:\a", "new")], false).contains("a bad path"));
        assert_eq!(run(&[("ReRBR/rerbr.exe", "new")], true), "cancelled");
        // A file that can't be put in its place, after others were: `viewer.exe` is no folder.
        let blocked = [("ReRBR/a.txt", "new"), ("ReRBR/viewer.exe/b.txt", "new"), ("ReRBR/rerbr.exe", "new")];
        zipped(&zip, &blocked);
        let package = downloaded(&folder.join(DIR), &zip);
        let failed = install_zip(&folder, &package, &|_| {}, &NOTHING).unwrap_err();
        assert!(failed.ends_with("Nothing was changed"), "{failed}");
        assert_eq!(fs::read_to_string(folder.join(LAUNCHER)).unwrap(), "old");
        assert_eq!(fs::read_to_string(folder.join("viewer.exe")).unwrap(), "old");
    }

    #[test]
    fn an_update_cut_short_is_undone_at_the_next_start() {
        let dir = crate::test_dir("update-cut");
        let folder = installed(&dir);
        let before = texts(&folder);
        let (new, old) = (folder.join(DIR).join(NEW), folder.join(DIR).join(OLD));
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join(LAUNCHER), "new").unwrap();
        rename(&folder.join("viewer.exe"), &old.join("viewer.exe")).unwrap();
        fs::write(folder.join("viewer.exe"), "new").unwrap();
        finish(&folder).unwrap().join().unwrap();
        assert_eq!(texts(&folder), before);
        assert!(!folder.join(DIR).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_running_appimage_is_replaced_and_keeps_its_name_and_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::test_dir("update-appimage");
        let (file, new, folder) = (dir.join("My ReRBR.AppImage"), dir.join("new"), dir.join(APPIMAGE_DIR));
        fs::copy("/bin/sleep", &file).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
        fs::write(&new, "new").unwrap();
        let mut running = std::process::Command::new(&file).arg("60").spawn().unwrap();
        let package = downloaded(&folder, &new);
        let place = Place::AppImage(file.clone());
        let installed = install(&place, &package, &|_| {}, &NOTHING);
        let still_runs = running.try_wait().unwrap().is_none();
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(installed, Ok(file.clone()));
        assert!(still_runs);
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o750);
        assert!(!folder.exists());
        // One that does not arrive leaves the old one.
        let lost = Package { sha256: "ab".repeat(32), ..package };
        assert!(install(&place, &lost, &|_| {}, &NOTHING).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    }

    #[test]
    fn only_the_appimage_the_launcher_is_in_is_replaced() {
        let dir = crate::test_dir("update-place");
        let file = dir.join("a.AppImage");
        fs::write(&file, "").unwrap();
        let mount = dir.canonicalize().unwrap();
        let inside = mount.join("usr/bin/rerbr");
        assert_eq!(appimage(&inside, file.clone(), &dir), Some(file.clone()));
        assert_eq!(appimage(Path::new("/usr/bin/rerbr"), file, &dir), None);
        assert_eq!(appimage(&inside, dir.join("gone.AppImage"), &dir), None);
    }

    /// The launcher's own file while it runs, which Windows keeps from being written over or removed.
    #[cfg(windows)]
    #[test]
    fn a_running_program_is_replaced_and_goes_once_it_ends() {
        let dir = crate::test_dir("update-running");
        let folder = installed(&dir);
        let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        fs::copy(shell, folder.join(LAUNCHER)).unwrap();
        // It waits for its input.
        let mut command = std::process::Command::new(folder.join(LAUNCHER));
        let mut running = command.stdin(std::process::Stdio::piped()).spawn().unwrap();
        assert!(fs::write(folder.join(LAUNCHER), "new").is_err(), "it is held while it runs");
        let zip = dir.join("a.zip");
        zipped(&zip, &[(r"ReRBR\rerbr.exe", "new"), (r"ReRBR\viewer.exe", "new")]);
        install_zip(&folder, &downloaded(&folder.join(DIR), &zip), &|_| {}, &NOTHING).unwrap();
        assert_eq!(fs::read_to_string(folder.join(LAUNCHER)).unwrap(), "new");
        // The next start comes while the old one is still closing.
        let finished = finish(&folder).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(folder.join(DIR).join(OLD).join(LAUNCHER).exists());
        running.kill().unwrap();
        running.wait().unwrap();
        finished.join().unwrap();
        assert!(!folder.join(DIR).exists());
    }
}
