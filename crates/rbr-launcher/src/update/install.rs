//! The update's install, on Windows: the release's zip, checked against its `update.txt` (its first line our signature
//! of the rest, as the pack list's), takes the place of the files the launcher runs from. All of it is unpacked before
//! a file is touched. Windows lets a running program's file be renamed, but not written over or removed: the old files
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

impl Package {
    /// One for `--screenshot`.
    pub fn example() -> Package {
        Package { url: String::new(), size: 165_499_149, sha256: String::new() }
    }
}

/// The folder whose files an update replaces: the running launcher's, when it is one of our packages for Windows
/// (`scripts/package.sh` sets `RERBR_PACKAGE`), is unpacked (Explorer runs a program in a zip from a copy of it alone)
/// and can be written to.
pub fn folder() -> Option<PathBuf> {
    if !cfg!(windows) || option_env!("RERBR_PACKAGE").is_none() {
        return None;
    }
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let dir = folder.join(DIR);
    let writable = folder.join("viewer.exe").is_file() && fs::create_dir_all(&dir).is_ok();
    // Only when it is empty.
    let _ = fs::remove_dir(&dir);
    writable.then_some(folder)
}

/// The package of `release` for this system.
pub fn package(release: &Release) -> Result<Package, Fail> {
    let url = release.asset(LIST).ok_or_else(|| format!("{} has no {LIST}", release.tag))?;
    let text = crate::gvrc::agent().get(url).call().and_then(|mut r| r.body_mut().read_to_string());
    parse(release, &text.map_err(|e| format!("{LIST}: {e}"))?, KEYS)
}

/// The package of `release` that its list `text` names, signed by one of `keys`.
fn parse(release: &Release, text: &str, keys: &[[u8; 32]]) -> Result<Package, Fail> {
    let list = signed_json(LIST, text, keys)?;
    // Another release's list is signed too.
    if list["version"].as_str() != release.tag.strip_prefix('v') {
        return Err(format!("{LIST} is not {}'s", release.tag));
    }
    let file = &list["windows"];
    let url = file["name"].as_str().and_then(|name| release.asset(name));
    let package = |url: &str| Some(Package { url: url.to_owned(), size: file["size"].as_u64()?, sha256: hash(file)? });
    url.and_then(package).ok_or_else(|| format!("{LIST} names no file of {}", release.tag))
}

/// Downloads `package` and puts its files in the place of `folder`'s: the launcher to start in this one's place.
pub fn install(folder: &Path, package: &Package, report: Report<'_>, cancel: &AtomicBool) -> Result<PathBuf, Fail> {
    let dir = folder.join(DIR);
    clear(&dir, &package.sha256)?;
    let zip = download(&dir, &package.url, package.size, &package.sha256, report, cancel)?;
    let files = unpack(&zip, &dir.join(NEW), report, cancel)?;
    swap(folder, files)?;
    Ok(folder.join(LAUNCHER))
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

    /// The package of the zip `path`, already downloaded into `folder`.
    fn downloaded(folder: &Path, path: &Path) -> Package {
        let bytes = fs::read(path).unwrap();
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        fs::create_dir_all(folder.join(DIR)).unwrap();
        fs::copy(path, folder.join(DIR).join(format!("{sha256}.zip"))).unwrap();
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
        assert_eq!(parse(&release, &list("0.2.0", "a.zip"), &[key]), Ok(package));
        let why = |text: &str, key| parse(&release, text, &[key]).unwrap_err();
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
        let package = downloaded(&folder, &zip);
        fs::write(folder.join(DIR).join("earlier.part"), "x").unwrap();
        assert_eq!(install(&folder, &package, &|_| {}, &NOTHING), Ok(folder.join(LAUNCHER)));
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
            let package = downloaded(&folder, &zip);
            let failed = install(&folder, &package, &|_| {}, &AtomicBool::new(cancelled)).unwrap_err();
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
        let package = downloaded(&folder, &zip);
        let failed = install(&folder, &package, &|_| {}, &NOTHING).unwrap_err();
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
        install(&folder, &downloaded(&folder, &zip), &|_| {}, &NOTHING).unwrap();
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
