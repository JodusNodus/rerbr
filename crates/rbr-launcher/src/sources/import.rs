//! The retail DVD image as a source (`notes/sources.md` "ISO"): read unpatched, without mounting or the installer
//! (`rbr_formats::iso9660`, `rbr_formats::installshield`), and only what ReRBR uses copied out, once, into
//! `<player>/sources/<name>/`, laid out as an installed game: the installer's `Root` files at the top (but its
//! programs and the retail `physics.rbz`: NGP is its own source) and the content groups ([`CONTENT`]: the stages and
//! the school's maps, the cars, the HUD bank and stage pictures, the characters, the car shaders) under their own
//! names. `audio.dat` holds the retail sounds (its co-driver voice is not offered:
//! dropped). Folder names are unshield's (spaces and
//! `<>[]` as `_`). The image is only read, and not needed afterwards.
//!
//! Everything is written into a temp folder in `<player>/sources/` and renamed into place at the end; the temp folder
//! is removed on every exit path but a killed process, so a cancelled or failed import leaves the earlier copy (a
//! re-run) or nothing. Only the DVD is read: a CD set splits the cabinets over its discs and is refused.
//!
//! `--extract-test-data` reads the disc and the 1.02 patch the same way, for the tests' data.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use rbr_formats::installshield::Cabinet;
use rbr_formats::{installshield, iso9660, rbz};

use super::{Kind, List, Source};
use crate::job::{with_path, Progress, Report, Temp};

/// A few files that show the image is the retail disc (ignoring case), of those the import copies. Other disc releases
/// may differ.
const RETAIL: [&str; 11] = [
    "misc.rbz",
    "audio.dat",
    "RichardBurnsRally.ini",
    "Cars/Cars.ini",
    "Maps/Tracks.ini",
    "Maps/track-54_E.lbs",
    "SGA",
    "SGS",
    "Generic",
    "PixelShaders/fog",
    "VertexShaders/fog",
];
const PATCH: [&str; 7] = [
    "RichardBurnsRally_SSE.exe",
    "HedgeHog3D.dll",
    "LocoMotion.dll",
    "Scripts.rbz",
    "strings.rbz",
    "PixelShaders/Fog/CarGlass.pso",
    "VertexShaders/Fog/CarGlass.vso",
];

/// The disc installer's groups the import copies besides `Root`'s files.
const CONTENT: [&str; 9] =
    ["Maps", "Cars", "Generic", "SGA", "SGS", "Textures", "PixelShaders", "VertexShaders", "sescenes"];
/// The test data's 2.8 GB with some room.
const FREE_BYTES: u64 = 3 << 30;
/// Room kept beside what an import writes.
const SPARE_BYTES: u64 = 100 << 20;
/// The patch's group of game files.
const PATCH_GROUP: &str = "Main group";

/// The files written from the disc and the patch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub retail: usize,
    pub patch: usize,
}

/// A failed or cancelled setup's message.
type Fail = String;

trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// `name` as unshield writes it: its folder separators as `/`, and in folder names (`folder`) also spaces and `<>[]`
/// as `_`; bytes that are not printable ASCII as `_` everywhere.
fn unshield_name(name: &str, folder: bool) -> String {
    name.chars()
        .map(|c| match c {
            '\\' if folder => '/',
            ' ' | '<' | '>' | '[' | ']' if folder => '_',
            ' '..='~' => c,
            _ => '_',
        })
        .collect()
}

/// Whether the paths `have` (lowercase, `/`-separated, with their folders) hold each of `wanted`; the missing ones.
fn missing<'a>(have: &HashSet<String>, wanted: &[&'a str]) -> Vec<&'a str> {
    wanted.iter().copied().filter(|w| !have.contains(&w.to_lowercase())).collect()
}

/// Each of `paths` and their folders, lowercase.
pub(crate) fn with_folders<'a>(paths: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut set = HashSet::new();
    for path in paths {
        let path = path.to_lowercase();
        let mut at = 0;
        while let Some(k) = path[at..].find('/') {
            set.insert(path[..at + k].to_owned());
            at += k + 1;
        }
        set.insert(path);
    }
    set
}

pub(crate) fn require(have: &HashSet<String>, wanted: &[&str], what: String) -> Result<(), Fail> {
    match missing(have, wanted) {
        lacks if lacks.is_empty() => Ok(()),
        lacks => Err(format!("{what} lacks {}: is it the right file?", lacks.join(", "))),
    }
}

/// The game folder being written: each path's name as first written, found ignoring case (as the game, and the
/// Windows file system, find them).
struct Tree {
    root: PathBuf,
    /// Lowercase path to written path, with the folders (`true`).
    names: HashMap<String, (String, bool)>,
}

impl Tree {
    fn new(root: PathBuf) -> io::Result<Tree> {
        fs::create_dir(&root)?;
        Ok(Tree { root, names: HashMap::new() })
    }

    /// The path for `rel` below the game folder: the names already written kept, its new folders made. The entry
    /// goes through `archive::safe_path`, so a `.7z` path cannot escape the folder (`C:/x/y`, `..` and absolute
    /// paths stay inside or fail, and `\` is a separator).
    fn path(&mut self, rel: &str, dir: bool) -> io::Result<PathBuf> {
        let parts = crate::archive::safe_path(rel)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("a bad path {rel}")))?;
        let mut written = String::new();
        for (k, part) in parts.iter().enumerate() {
            let folder = dir || k + 1 < parts.len();
            let joined = if written.is_empty() { part.to_string() } else { format!("{written}/{part}") };
            let (name, is_dir) = match self.names.entry(joined.to_lowercase()) {
                Entry::Occupied(entry) => entry.get().clone(),
                Entry::Vacant(entry) => {
                    if folder {
                        fs::create_dir(self.root.join(&joined))?;
                    }
                    entry.insert((joined, folder)).clone()
                }
            };
            if is_dir != folder {
                let what = if folder { "a file" } else { "a folder" };
                return Err(io::Error::other(format!("{rel} would replace {what}, {name}")));
            }
            written = name;
        }
        Ok(self.root.join(written))
    }

    /// The lowercase paths written, with their folders.
    #[cfg(test)]
    fn have(&self) -> HashSet<String> {
        self.names.keys().cloned().collect()
    }
}

/// Counts the bytes written, reports them, and stops when cancelled.
struct Writer<'a> {
    file: io::BufWriter<File>,
    reporter: &'a Reporter<'a>,
}

impl Writer<'_> {
    fn create<'a>(path: &Path, reporter: &'a Reporter<'a>) -> io::Result<Writer<'a>> {
        Ok(Writer { file: io::BufWriter::with_capacity(1 << 20, File::create(path)?), reporter })
    }
}

impl Write for Writer<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.reporter.stopped() {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.file.write(buf)?;
        self.reporter.add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Passes the progress on, at most every 8 MB, from the writing threads.
pub(crate) struct Reporter<'a> {
    step: &'static str,
    pub(crate) total: u64,
    done: AtomicU64,
    reported: AtomicU64,
    report: Report<'a>,
    cancel: &'a AtomicBool,
    /// A writing thread failed: the others stop too.
    failed: AtomicBool,
}

impl<'a> Reporter<'a> {
    pub(crate) fn new(report: Report<'a>, cancel: &'a AtomicBool) -> Self {
        Reporter {
            step: "",
            total: 0,
            done: AtomicU64::new(0),
            reported: AtomicU64::new(0),
            report,
            cancel,
            failed: AtomicBool::new(false),
        }
    }

    pub(crate) fn step(&mut self, step: &'static str) -> Result<(), Fail> {
        if self.stopped() {
            return Err("cancelled".into());
        }
        self.step = step;
        (self.report)(&self.progress());
        Ok(())
    }

    fn progress(&self) -> Progress {
        Progress { step: self.step, done: self.done.load(Ordering::Relaxed), total: self.total, ..Progress::default() }
    }

    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.failed.load(Ordering::Relaxed)
    }

    fn add(&self, n: u64) {
        let done = self.done.fetch_add(n, Ordering::Relaxed) + n;
        if done - self.reported.load(Ordering::Relaxed) >= 8 << 20 {
            self.reported.store(done, Ordering::Relaxed);
            (self.report)(&self.progress());
        }
    }
}

/// The threads writing files.
const THREADS: usize = 4;

/// One cabinet set: its header and its volumes (`data<n>.cab`).
struct Cabinets<'a> {
    cab: Cabinet,
    open: Box<dyn Fn(u16) -> io::Result<Box<dyn ReadSeek + 'a>> + Sync + 'a>,
}

impl Cabinets<'_> {
    /// Writes the files (index, path) in `tree`, on a few threads; where two have one path, the later one.
    fn extract(&self, tree: &mut Tree, files: &[(usize, String)], reporter: &Reporter) -> Result<(), Fail> {
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for (index, rel) in files.iter().rev() {
            let path = tree.path(rel, false).map_err(|e| format!("{rel}: {e}"))?;
            if seen.insert(path.clone()) {
                jobs.push((*index, rel, path));
            }
        }
        let next = AtomicUsize::new(0);
        let work = || -> Result<(), Fail> {
            while let Some((index, rel, path)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let mut out = Writer::create(path, reporter).map_err(with_path(path))?;
                let result = self.cab.extract(*index, &mut |n| (self.open)(n), &mut out).and_then(|_| out.flush());
                result.map_err(|e| {
                    reporter.failed.store(!reporter.cancel.load(Ordering::Relaxed), Ordering::Relaxed);
                    format!("{rel}: {e}")
                })?;
            }
            Ok(())
        };
        std::thread::scope(|s| {
            let threads: Vec<_> = (0..THREADS).map(|_| s.spawn(work)).collect();
            let results: Vec<_> =
                threads.into_iter().map(|t| t.join().unwrap_or(Err("a writing thread failed".into()))).collect();
            // The failure, not the others' stop it caused.
            let mut errors = results.into_iter().filter_map(Result::err);
            let first = errors.next();
            match errors.find(|e| !e.ends_with("cancelled")) {
                Some(e) if first.as_ref().is_some_and(|f| f.ends_with("cancelled")) => Err(e),
                _ => first.map_or(Ok(()), Err),
            }
        })
    }

    /// The valid files of `group`, with where they go below the group's folder.
    fn files(&self, group: &installshield::Group) -> Vec<(usize, String)> {
        group
            .files
            .clone()
            .filter(|&k| self.cab.files[k].is_valid())
            .map(|k| {
                let file = &self.cab.files[k];
                let dir = unshield_name(&file.dir, true);
                let name = unshield_name(&file.name, false);
                (k, if dir.trim_matches('/').is_empty() { name } else { format!("{}/{name}", dir.trim_matches('/')) })
            })
            .collect()
    }
}

/// The retail disc: its image's tree, or its folder.
enum Disc {
    Image(PathBuf, Vec<iso9660::Entry>),
    Folder(PathBuf),
}

impl Disc {
    fn open(path: &Path) -> Result<Disc, Fail> {
        if path.is_dir() {
            return Ok(Disc::Folder(path.to_owned()));
        }
        let mut image = BufReader::new(File::open(path).map_err(with_path(path))?);
        let entries = iso9660::read_tree(&mut image).map_err(|e| {
            format!("{} is not the Richard Burns Rally disc (its .iso or its folder): {e}", path.display())
        })?;
        Ok(Disc::Image(path.to_owned(), entries))
    }

    /// The file `name` at the disc's top, its name's case ignored.
    fn file(&self, name: &str) -> io::Result<Option<Box<dyn ReadSeek>>> {
        Ok(match self {
            Disc::Image(path, entries) => match entries.iter().find(|e| !e.dir && e.path.eq_ignore_ascii_case(name)) {
                Some(entry) => Some(Box::new(iso9660::Extent::new(BufReader::new(File::open(path)?), entry)?)),
                None => None,
            },
            Disc::Folder(dir) => match fs::read_dir(dir)?
                .filter_map(Result::ok)
                .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name) && e.path().is_file())
            {
                Some(entry) => Some(Box::new(BufReader::new(File::open(entry.path())?))),
                None => None,
            },
        })
    }
}

/// The disc's cabinets.
fn disc_cabinets(disc: &Path) -> Result<Cabinets<'static>, Fail> {
    let source = Disc::open(disc)?;
    let error = with_path(disc);
    let mut hdr = Vec::new();
    source
        .file("data1.hdr")
        .map_err(error)?
        .ok_or_else(|| format!("{} has no data1.hdr: is it the Richard Burns Rally disc?", disc.display()))?
        .read_to_end(&mut hdr)
        .map_err(error)?;
    let cab = Cabinet::parse(&hdr).map_err(error)?;
    let open = move |n: u16| {
        source
            .file(&format!("data{n}.cab"))?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no data{n}.cab")))
    };
    Ok(Cabinets { cab, open: Box::new(open) })
}

fn no_root(disc: &Path) -> Fail {
    format!("{}: the installer has no Root files: is it the Richard Burns Rally disc?", disc.display())
}

/// The patch's `.exe`: from the zip, or the file.
fn patch_exe(path: &Path) -> Result<Vec<u8>, Fail> {
    let file = File::open(path).map_err(with_path(path))?;
    let Ok(mut zip) = rbz::ZipArchive::new(BufReader::new(file)) else {
        return fs::read(path).map_err(with_path(path));
    };
    let exes: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .filter(|n| n.to_lowercase().ends_with(".exe"))
        .map(|n| n.into_owned())
        .collect();
    let [exe] = &exes[..] else {
        return Err(format!("{} should hold one .exe, the patch; it holds {exes:?}", path.display()));
    };
    let mut bytes = Vec::new();
    zip.by_name(exe).and_then(|mut f| Ok(f.read_to_end(&mut bytes)?)).map_err(with_path(path))?;
    Ok(bytes)
}

/// The patch's cabinets, inside its `.exe`'s overlay.
fn patch_cabinets<'a>(path: &Path, exe: &'a [u8]) -> Result<Cabinets<'a>, Fail> {
    let not = |e: String| format!("{} is not the InstallShield patch: {e}", path.display());
    let files = installshield::sfx_files(exe).map_err(|e| not(e.to_string()))?;
    let file = |name: &str| {
        files.iter().find(|(p, _)| p.replace('\\', "/").eq_ignore_ascii_case(name)).map(|(_, r)| &exe[r.clone()])
    };
    let hdr = file("Disk1/data1.hdr")
        .ok_or_else(|| format!("{} has no Disk1/data1.hdr: is it the 1.02 patch?", path.display()))?;
    let cab = Cabinet::parse(hdr).map_err(|e| not(e.to_string()))?;
    let volumes: Vec<Option<&'a [u8]>> = (0..10).map(|n| file(&format!("Disk1/data{n}.cab"))).collect();
    let open = move |n: u16| match volumes.get(n as usize).copied().flatten() {
        Some(bytes) => Ok(Box::new(Cursor::new(bytes)) as Box<dyn ReadSeek + 'a>),
        None => Err(io::Error::new(io::ErrorKind::NotFound, format!("no Disk1/data{n}.cab"))),
    };
    Ok(Cabinets { cab, open: Box::new(open) })
}

/// The free bytes where `dir` is, where the platform tells.
fn free_bytes(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        let stat = rustix::fs::statvfs(dir).ok()?;
        Some(stat.f_bavail.saturating_mul(stat.f_frsize))
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

/// The folder holding `out`, made.
fn make_parent(out: &Path) -> Result<&Path, Fail> {
    let parent = out.parent().ok_or_else(|| format!("{} has no parent folder", out.display()))?;
    fs::create_dir_all(parent).map_err(with_path(parent))?;
    Ok(parent)
}

/// Runs `work` on a folder in a temp folder next to `out` (new or empty), checked that each of `inputs` exists, and
/// renames the folder to `out` when it succeeds. On an error OUT is left as it was.
fn into_new_folder<T>(
    inputs: &[&PathBuf],
    out: &Path,
    report: Report<'_>,
    cancel: &AtomicBool,
    work: impl FnOnce(&Path, &mut Reporter) -> Result<T, Fail>,
) -> Result<T, Fail> {
    for path in inputs {
        if !path.exists() {
            return Err(format!("{} does not exist", path.display()));
        }
    }
    let out = std::path::absolute(out).map_err(with_path(out))?;
    if out.exists() && (!out.is_dir() || fs::read_dir(&out).map_or(true, |mut d| d.next().is_some())) {
        return Err(format!("{} is not empty: choose a new or empty game folder", out.display()));
    }
    let parent = make_parent(&out)?;
    if free_bytes(parent).is_some_and(|free| free < FREE_BYTES) {
        return Err(format!(
            "{} needs {} GB free: make room, or choose a game folder on another disk",
            parent.display(),
            FREE_BYTES >> 30
        ));
    }
    let temp = Temp::create(parent, "rbr-install")?;
    let mut reporter = Reporter::new(report, cancel);
    let done = work(&temp.0.join("game"), &mut reporter)?;
    if out.is_dir() {
        fs::remove_dir(&out).map_err(with_path(&out))?;
    }
    fs::rename(temp.0.join("game"), &out).map_err(with_path(&out))?;
    Ok(done)
}

/// The test data (docs/development.md "Set up") in `out` (new or empty): `retail-install/`, every group of the disc's
/// installer in its own folder as unshield extracts them (`RBR_DATA`), and `Main_group/`, the 1.02 patch's game files
/// (`RBR_PATCH`). The files written from the disc and the patch.
pub fn extract_test_data(
    disc: &Path,
    patch: &Path,
    out: &Path,
    report: Report<'_>,
    cancel: &AtomicBool,
) -> Result<Counts, Fail> {
    let (disc, patch) = (disc.to_owned(), patch.to_owned());
    into_new_folder(&[&disc, &patch], out, report, cancel, |root, reporter| {
        reporter.step("Reading the 1.02 patch")?;
        let exe = patch_exe(&patch)?;
        let patch_cab = patch_cabinets(&patch, &exe)?;
        let group =
            patch_cab.cab.group(PATCH_GROUP).ok_or_else(|| format!("{} has no {PATCH_GROUP}", patch.display()))?;
        let patch_files = patch_cab.files(&group.clone());
        require(
            &with_folders(patch_files.iter().map(|(_, p)| p.as_str())),
            &PATCH,
            format!("the 1.02 patch {}", patch.display()),
        )?;

        reporter.step("Reading the retail disc")?;
        let disc_cab = disc_cabinets(&disc)?;
        if !disc_cab.cab.groups.iter().any(|g| g.name.eq_ignore_ascii_case("Root")) {
            return Err(no_root(&disc));
        }
        let mut retail = Vec::new();
        for group in &disc_cab.cab.groups {
            let name = unshield_name(&group.name, true);
            retail.extend(disc_cab.files(group).into_iter().map(|(index, rel)| (index, format!("{name}/{rel}"))));
        }

        fs::create_dir(root).map_err(with_path(root))?;
        let mut install = Tree::new(root.join("retail-install")).map_err(with_path(root))?;
        let mut main = Tree::new(root.join("Main_group")).map_err(with_path(root))?;
        reporter.total = sizes(&retail, &disc_cab.cab) + sizes(&patch_files, &patch_cab.cab);
        reporter.step("Writing the retail install")?;
        disc_cab.extract(&mut install, &retail, reporter)?;
        reporter.step("Writing the 1.02 patch")?;
        patch_cab.extract(&mut main, &patch_files, reporter)?;
        Ok(Counts { retail: unique(&retail), patch: unique(&patch_files) })
    })
}

/// Writes `bytes` to `path`, making its folder.
pub(crate) fn write_to(path: &Path, bytes: &[u8], reporter: &Reporter) -> Result<(), Fail> {
    let error = with_path(path);
    fs::create_dir_all(path.parent().unwrap_or(path)).map_err(error)?;
    let mut out = Writer::create(path, reporter).map_err(error)?;
    out.write_all(bytes).and_then(|()| out.flush()).map_err(error)
}

/// The bytes of `files` (index, path) in `cab`.
fn sizes(files: &[(usize, String)], cab: &Cabinet) -> u64 {
    files.iter().map(|&(k, _)| cab.files[k].size).sum()
}

/// The number of distinct paths written.
fn unique(files: &[(usize, String)]) -> usize {
    files.iter().map(|(_, p)| p.to_lowercase()).collect::<HashSet<_>>().len()
}

/// The disc's files the import copies and where they go: `Root`'s at the top but its programs and the retail
/// `physics.rbz`, then each [`CONTENT`] group under its name.
fn content_files(disc: &Cabinets, path: &Path) -> Result<Vec<(usize, String)>, Fail> {
    let group = |name: &str| disc.cab.groups.iter().find(|g| unshield_name(&g.name, true).eq_ignore_ascii_case(name));
    let root = group("Root").ok_or_else(|| no_root(path))?;
    let skipped = |rel: &str| {
        let lower = rel.to_ascii_lowercase();
        [".exe", ".dll"].iter().any(|end| lower.ends_with(end)) || lower == "physics.rbz"
    };
    let mut files: Vec<(usize, String)> = disc.files(root).into_iter().filter(|(_, rel)| !skipped(rel)).collect();
    for name in CONTENT {
        if let Some(found) = group(name) {
            let folder = unshield_name(&found.name, true);
            files.extend(disc.files(found).into_iter().map(|(index, rel)| (index, format!("{folder}/{rel}"))));
        }
    }
    Ok(files)
}

/// Why the image is refused when its cabinets go on in a volume it does not hold: a CD set's first disc.
fn whole_set(disc: &Cabinets, files: &[(usize, String)]) -> Result<(), Fail> {
    let mut volumes: Vec<u16> = files.iter().map(|&(k, _)| disc.cab.files[k].volume()).collect();
    volumes.sort_unstable();
    volumes.dedup();
    for n in volumes {
        if (disc.open)(n).is_err() {
            return Err(format!(
                "data{n}.cab is not on this disc: it is a CD set's, and only the DVD (one disc) can be imported"
            ));
        }
    }
    Ok(())
}

/// The folder an image named `image` is imported into, in `<player>/sources/`: its name without the `.iso`.
pub fn folder_for(player: &Path, image: &Path) -> PathBuf {
    let name = image.file_stem().map(|n| unshield_name(&n.to_string_lossy(), false)).unwrap_or_default();
    let name = name.trim().trim_matches('.');
    player.join(super::DIR).join(if name.is_empty() { "disc" } else { name })
}

/// Imports the disc image `image` into the player's folder `player` ([`folder_for`]), replacing an earlier import
/// of it; the source to list. `report` gets the progress, and `cancel` stops it; on an error or a cancel the folder
/// is left as it was.
pub fn import(image: &Path, player: &Path, report: Report<'_>, cancel: &AtomicBool) -> Result<Source, Fail> {
    if !image.exists() {
        return Err(format!("{} does not exist", image.display()));
    }
    let mut reporter = Reporter::new(report, cancel);
    reporter.step("Reading the disc")?;
    let disc = disc_cabinets(image)?;
    let files = content_files(&disc, image)?;
    require(
        &with_folders(files.iter().map(|(_, p)| p.as_str())),
        &RETAIL,
        format!("the disc image {}", image.display()),
    )?;
    whole_set(&disc, &files)?;
    let out = folder_for(player, image);
    let parent = make_parent(&out)?;
    reporter.total = sizes(&files, &disc.cab);
    let needed = reporter.total + SPARE_BYTES;
    if free_bytes(parent).is_some_and(|free| free < needed) {
        let gb = |n: u64| n as f64 / f64::from(1 << 30);
        return Err(format!("{} needs {:.1} GB free: make room first", parent.display(), gb(needed)));
    }
    let temp = Temp::create(parent, "importing")?;
    let mut tree = Tree::new(temp.0.join("new")).map_err(with_path(&temp.0))?;
    reporter.step("Copying the disc's stages, cars and sounds")?;
    disc.extract(&mut tree, &files, &reporter)?;
    // The earlier import goes into the temp folder (removed with it) only once the new one is complete.
    if out.exists() {
        fs::rename(&out, temp.0.join("old")).map_err(with_path(&out))?;
    }
    fs::rename(temp.0.join("new"), &out).map_err(with_path(&out))?;
    let name = image.file_name().map(|n| n.to_string_lossy().into_owned());
    Ok(Source { kind: Kind::Disc, path: out, image: name })
}

/// The command line's `--extract-test-data DISC PATCH OUT`: [`extract_test_data`], its steps and its counts.
pub fn test_data_cli(args: &[String]) -> Result<(), String> {
    let [disc, patch, out] = args else {
        return Err("usage: rerbr --extract-test-data DISC PATCH OUT".into());
    };
    let counts =
        extract_test_data(disc.as_ref(), patch.as_ref(), out.as_ref(), &print_steps(), &AtomicBool::new(false))?;
    let out = Path::new(out);
    println!("{}: {} files from the disc, {} from the patch", out.display(), counts.retail, counts.patch);
    println!("RBR_DATA={}", out.join("retail-install").display());
    println!("RBR_PATCH={}", out.join("Main_group").display());
    Ok(())
}

/// The command line's `--import-disc ISO`: [`import`] into the player's folder `player`, listed last (or in its place
/// when it was imported before).
pub fn cli(player: &Path, args: &[String]) -> Result<(), String> {
    let [image] = args else {
        return Err("usage: rerbr --import-disc ISO".into());
    };
    let source = import(Path::new(image), player, &print_steps(), &AtomicBool::new(false))?;
    let settings = crate::settings::read_settings(&player.join(crate::SETTINGS_FILE));
    let mut list = List::load(player, &settings).unwrap_or_default();
    list.put(source.clone());
    list.write(player)?;
    println!("{}: imported; it is in your sources ({}).", source.path.display(), player.join(super::FILE).display());
    Ok(())
}

/// A progress report for the command line: each step's name once.
pub(crate) fn print_steps() -> impl Fn(&Progress) + Sync {
    let step = Mutex::new("");
    move |p: &Progress| {
        let mut step = step.lock().unwrap();
        if p.step != *step {
            *step = p.step;
            println!("{}…", p.step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::{installshield::fixture as cabinet, iso9660::fixture as iso};

    #[test]
    fn names_are_unshields() {
        assert_eq!(unshield_name("Main group", true), "Main_group");
        assert_eq!(unshield_name("Maps\\Sub [x]", true), "Maps/Sub__x_");
        assert_eq!(unshield_name("RBR Startup.exe", false), "RBR Startup.exe");
        assert_eq!(unshield_name("caf\u{e9}", false), "caf_");
    }

    #[test]
    fn the_checks_name_what_is_missing() {
        let have = with_folders(["Plugins/NGP.dll", "physics.rbz"]);
        assert!(have.contains("plugins"));
        let wanted = ["physics.rbz", "Plugins", "AudioFMOD"];
        assert_eq!(missing(&have, &wanted), ["AudioFMOD"]);
        let err = require(&have, &wanted, "the NGP package x".into()).unwrap_err();
        assert_eq!(err, "the NGP package x lacks AudioFMOD: is it the right file?");
    }

    #[test]
    fn the_tree_keeps_the_first_names_case() {
        let dir = crate::test_dir("disc-tree");
        fs::create_dir_all(&dir).unwrap();
        let mut tree = Tree::new(dir.join("game")).unwrap();
        let a = tree.path("PixelShaders/fog/a.pso", false).unwrap();
        let b = tree.path("PixelShaders/Fog/CarGlass.pso", false).unwrap();
        assert_eq!(b, dir.join("game/PixelShaders/fog/CarGlass.pso"));
        assert_eq!(a.parent(), b.parent());
        assert!(tree.path("PixelShaders", false).is_err());
        assert!(tree.path("../x", false).is_err());
        assert_eq!(missing(&tree.have(), &["pixelshaders/FOG", "x"]), ["x"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// `Tree::path` through `archive::safe_path`: drive letters, parent climbs and stray separators fail, and
    /// backslash-separated and absolute-looking entries land below the folder instead of escaping it.
    #[test]
    fn the_tree_keeps_unsafe_entries_inside() {
        let dir = crate::test_dir("disc-unsafe-tree");
        fs::create_dir_all(&dir).unwrap();
        let mut tree = Tree::new(dir.join("game")).unwrap();
        for bad in ["C:/x/y", "C:\\x", "..", "../x", "..\\x", "a/../../x", "\\", "a/C:x/b"] {
            assert!(tree.path(bad, false).is_err(), "{bad}");
        }
        for good in ["a\\b", "/abs/path", "a/./b"] {
            let path = tree.path(good, false).unwrap();
            assert!(path.starts_with(dir.join("game")), "{good}: {}", path.display());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A synthetic retail DVD image: an ISO 9660 image holding `data1.hdr` and `data1.cab` (stored files) with the
    /// installer's groups, a few files each ([`RETAIL`]'s among them), and what the import leaves out: the programs,
    /// the retail `physics.rbz`, the videos, the manuals and the installer's own groups. With `cd`, one file starts in
    /// `data2.cab`, which the image lacks (a CD set's first disc).
    fn synthetic_dvd(cd: bool) -> Vec<u8> {
        let root: &[(&str, &str, &[u8])] = &[
            ("", "misc.rbz", b"misc"),
            ("", "audio.dat", b"SND1 voices"),
            ("", "RichardBurnsRally.ini", b"[Settings]"),
            ("", "physics.rbz", b"retail physics"),
            ("", "RichardBurnsRally.exe", b"MZ"),
            ("", "HedgeHog3D.dll", b"MZ"),
        ];
        let cars_ini = br#"[Car00]
FileName = "Cars\xsara\xsara.sgc"
IniFile = "Cars\xsara\xsara.ini"
ShaderFile = "Cars\xsara\xsara_shaders.ini"
ShaderSettings = "Cars\xsara\xsara_shader_settings"
TexturePath = "Cars\xsara\Textures\"
"#;
        let maps: &[(&str, &str, &[u8])] = &[
            ("", "Tracks.ini", b"[Map54]"),
            ("", "track-54_E.lbs", b"stage 54"),
            ("", "track-10_O.lbs", b"stage 10"),
            ("Textures", "a.dds", b"texture"),
        ];
        let (hdr, cab) = cabinet::stored(&[
            ("Root", root),
            ("Maps", maps),
            ("Cars", &[("", "Cars.ini", cars_ini), ("xsara", "xsara.sgc", b"car")]),
            ("SGA", &[("", "a.sga", b"anim")]),
            ("SGS", &[("", "a.sgs", b"model")]),
            ("Generic", &[("", "PC_Generic_1280.bnk", b"bank")]),
            ("PixelShaders", &[("fog", "a.pso", b"pso")]),
            ("VertexShaders", &[("fog", "a.vso", b"vso")]),
            ("Video", &[("", "intro.bik", b"video")]),
            ("Manuals", &[("", "RBR_ENG.PDF", b"pdf")]),
            ("_Support_English_Files", &[("", "setup.inx", b"inx")]),
        ]);
        let mut hdr = hdr;
        if cd {
            // The last file's volume (descriptors from 0x200 + 0x400 + 0x800, 0x57 bytes each, volume at 0x55).
            let d = 0x200 + 0x400 + 0x800 + 0x57 * 16;
            hdr[d + 0x55..d + 0x57].copy_from_slice(&2u16.to_le_bytes());
        }
        iso::flat(&[("data1.hdr", &hdr), ("data1.cab", &cab)])
    }

    /// The files below `root`, `/`-separated, sorted.
    fn listing(root: &Path) -> Vec<String> {
        fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
                if entry.path().is_dir() {
                    walk(&entry.path(), &rel, out);
                } else {
                    out.push(rel);
                }
            }
        }
        let mut out = Vec::new();
        walk(root, "", &mut out);
        out.sort();
        out
    }

    /// The import of a synthetic DVD image end to end: only the content is copied, laid out as an installed game; a
    /// cancelled re-run leaves the earlier copy as it was, a re-run replaces it, and a CD set's disc and an image that
    /// is not the game are refused with nothing written. No real disc image is read here.
    #[test]
    fn imports_a_synthetic_dvd_and_runs_again() {
        let dir = crate::test_dir("disc-import");
        let player = dir.join("player");
        let image = dir.join("Richard Burns Rally.iso");
        fs::write(&image, synthetic_dvd(false)).unwrap();
        let run = |report: Report<'_>, cancel: &AtomicBool| import(&image, &player, report, cancel);

        let source = run(&|_| {}, &AtomicBool::new(false)).unwrap();
        let out = player.join("sources/Richard Burns Rally");
        assert_eq!(
            source,
            Source { kind: Kind::Disc, path: out.clone(), image: Some("Richard Burns Rally.iso".into()) }
        );
        let want = [
            "Cars/Cars.ini",
            "Cars/xsara/xsara.sgc",
            "Generic/PC_Generic_1280.bnk",
            "Maps/Textures/a.dds",
            "Maps/Tracks.ini",
            "Maps/track-10_O.lbs",
            "Maps/track-54_E.lbs",
            "PixelShaders/fog/a.pso",
            "RichardBurnsRally.ini",
            "SGA/a.sga",
            "SGS/a.sgs",
            "VertexShaders/fog/a.vso",
            "audio.dat",
            "misc.rbz",
        ];
        assert_eq!(listing(&out), want);
        assert_eq!(fs::read(out.join("Maps/track-54_E.lbs")).unwrap(), b"stage 54");
        // The folder reads as a game folder.
        assert_eq!(super::super::problem(&out), None);
        assert_eq!(crate::catalog::Catalog::scan(&out).unwrap().maps.len(), 2);

        // Cancelled while it copies: the earlier import stays, no temp folder is left.
        fs::write(out.join("misc.rbz"), b"earlier").unwrap();
        let cancel = AtomicBool::new(false);
        let err = run(&|p| cancel.store(p.step.starts_with("Copying"), Ordering::Relaxed), &cancel).unwrap_err();
        assert!(err.ends_with("cancelled"), "{err}");
        assert_eq!(fs::read(out.join("misc.rbz")).unwrap(), b"earlier");
        assert_eq!(listing(&player.join("sources")).len(), want.len());
        // Run again: the copy is replaced.
        run(&|_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(out.join("misc.rbz")).unwrap(), b"misc");
        assert_eq!(listing(&player.join("sources")).len(), want.len());

        // A CD set's disc and a file that is no disc image: refused before anything is written.
        let cd = dir.join("RBR CD1.iso");
        fs::write(&cd, synthetic_dvd(true)).unwrap();
        let err = import(&cd, &player, &|_| {}, &AtomicBool::new(false)).unwrap_err();
        assert!(err.contains("only the DVD"), "{err}");
        let junk = dir.join("junk.iso");
        fs::write(&junk, b"not an image").unwrap();
        let err = import(&junk, &player, &|_| {}, &AtomicBool::new(false)).unwrap_err();
        assert!(err.contains("is not the Richard Burns Rally disc"), "{err}");
        assert!(import(&dir.join("none.iso"), &player, &|_| {}, &AtomicBool::new(false)).is_err());
        assert_eq!(fs::read_dir(player.join("sources")).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The import of the real disc (`RBR_DISC`) against the extracted install (`RBR_DATA`, its groups' folders): the
    /// content's paths (ignoring case) and bytes.
    #[test]
    fn imports_the_retail_disc() {
        let env = |key: &str| std::env::var_os(key).map(PathBuf::from);
        let (Some(disc), Some(data)) = (env("RBR_DISC"), env("RBR_DATA")) else {
            eprintln!("skipping: RBR_DISC or RBR_DATA not set");
            return;
        };
        let player = crate::test_dir("disc-import-retail");
        let source = import(&disc, &player, &|_| {}, &AtomicBool::new(false)).unwrap();
        for rel in listing(&source.path) {
            let top = rel.split('/').next().unwrap_or_default();
            let group =
                if rel.contains('/') && CONTENT.iter().any(|g| g.eq_ignore_ascii_case(top)) { "" } else { "Root/" };
            let want = rbr_formats::cars::resolve(&data, &format!("{group}{rel}")).unwrap_or_else(|| panic!("{rel}"));
            assert!(fs::read(source.path.join(&rel)).unwrap() == fs::read(want).unwrap(), "{rel} differs");
        }
        fs::remove_dir_all(&player).unwrap();
    }
}
