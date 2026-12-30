//! Importing downloads and folders into the owned packs ([`import`], [`cli`]).
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rbr_formats::pacenote::notes;
use rbr_lang::t;

use super::scan::{check_voice, is_note_file, walk};
use super::{Fail, NOTES_DIR, VOICES_DIR};
use crate::archive::{safe_folder, within};
use crate::content::source::{self, Source};
use crate::job::{with_path, Temp};

/// The most packs of one source that still get a line each; more get one summary line.
const LINES_PER_SOURCE: usize = 4;

/// How many folders below a source an install's plugin folder may sit.
const INSTALL_DEPTH: usize = 4;

/// Imports `src` (a plugin's folder, stage notes, both, several installs, or a whole install to copy from) into
/// `home`: the lines saying what was added. The source is only read; existing packs are never overwritten. What is
/// taken is extracted once (a solid archive decodes whole on every read) into a temp folder beside the packs, and a pack
/// is published from there by rename once it validates: a cancelled or failed import publishes nothing.
pub fn import(home: &Path, src: &dyn Source, cancel: &AtomicBool) -> Result<Vec<String>, Fail> {
    // A whole install gives its plugin and its MyPacenotes folder, wherever its settings put that: the INIs of its own
    // stages are no player's notes.
    let install = src.is_dir() && crate::sources::problem(src.path()).is_none();
    let my_pacenotes = install.then(|| notes::my_pacenotes_dir(src.path())).flatten();
    let my_pacenotes = my_pacenotes.map(|dir| source::open(&dir)).transpose()?;
    let plugin = ["Plugins", "Pacenote"].map(str::to_owned);
    let files: Vec<&[String]> =
        src.entries().iter().map(|e| &e.path[..]).filter(|path| !install || within(path, &plugin)).collect();
    let plugins = plugins(&files);
    // The plugins' files go to a numbered folder each, the INIs that may be notes to `notes`. Their paths stay whole,
    // so the stage folders keep their names.
    let below = |folder: String, path: &[String]| [&[folder], path].concat();
    let wanted: Vec<_> = (files.iter())
        .filter_map(|path| {
            let plugin = plugins.iter().position(|dir| path.starts_with(dir));
            let to = match plugin.map(|i| (i, &path[plugins[i].len()..])) {
                Some((i, rel)) if keep_voice(rel) => below(i.to_string(), rel),
                _ if is_ini(path) => below("notes".into(), path),
                _ => return None,
            };
            Some((path.to_vec(), to))
        })
        .collect();
    let notes = my_pacenotes.iter().flat_map(|src| src.entries()).filter(|e| is_ini(&e.path));
    let my_notes: Vec<_> = notes.map(|e| (e.path.clone(), below("notes".into(), &e.path))).collect();
    if wanted.is_empty() && my_notes.is_empty() {
        return Err(t!("codriver.import.nothing").into());
    }
    let temp = Temp::create(&home.join(VOICES_DIR), "import")?;
    src.extract(&wanted, &temp.0, &mut |_| cancelled(cancel))?;
    if let Some(my_pacenotes) = my_pacenotes {
        my_pacenotes.extract(&my_notes, &temp.0, &mut |_| cancelled(cancel))?;
    }
    let name = pack_name(src);
    let notes = extracted_notes(&temp.0, src.is_dir().then_some(&name), cancel)?;
    let voice = |i: usize| temp.0.join(i.to_string());
    match (&plugins[..], notes) {
        ([], None) => Err(t!("codriver.import.no_notes").into()),
        ([], notes) => publish(home, &name, None, notes, cancel),
        ([_], notes) => publish(home, &name, Some(voice(0)), notes, cancel),
        (plugins, notes) => {
            let packs = plugins.iter().map(|dir| format!("{name} - {}", install_name(dir).unwrap_or(&name)));
            let voices = packs.enumerate().map(|(i, pack)| ("co-driver", pack, Some(voice(i)), None));
            let notes = notes.map(|notes| ("stage notes", name.clone(), None, Some(notes)));
            let (mut added, mut failed) = (Vec::new(), Vec::new());
            for (kind, pack, voice, notes) in voices.chain(notes) {
                match publish(home, &pack, voice, notes, cancel) {
                    Ok(lines) => added.extend(lines),
                    Err(e) => {
                        cancelled(cancel)?;
                        failed.push((kind, pack, e));
                    }
                }
            }
            if added.is_empty() {
                let line = |(kind, pack, why): (&str, String, Fail)| match kind {
                    "co-driver" => t!("codriver.import.failed_codriver", pack = pack, why = why),
                    _ => t!("codriver.import.failed_notes", pack = pack, why = why),
                };
                return Err(failed.into_iter().map(line).collect::<Vec<_>>().join("\n"));
            }
            // As `content` reads them.
            let failed = failed.into_iter().map(|(kind, pack, e)| format!("Failed {kind} {pack}: {e}")).collect();
            Ok([summary(&name, added), failed].concat())
        }
    }
}

/// The lines of the packs added from the source `name`: with more than [`LINES_PER_SOURCE`], one for all co-drivers.
fn summary(name: &str, added: Vec<String>) -> Vec<String> {
    if added.len() <= LINES_PER_SOURCE {
        return added;
    }
    let (voices, others): (Vec<_>, Vec<_>) = added.into_iter().partition(|l| l.starts_with("Co-driver "));
    let packs: Vec<&str> = voices.iter().filter_map(|l| l.strip_prefix("Co-driver ")?.split(':').next()).collect();
    let line = format!("Co-driver {name}: {} packs ({})", packs.len(), packs.join(", "));
    std::iter::once(line).chain(others).collect()
}

/// The plugin folders among the files, sorted: at any depth to [`INSTALL_DEPTH`], never one inside another. A folder
/// counts when it has a plugin's settings, voices or definitions, and more of it to own than the settings.
fn plugins<'a>(files: &[&'a [String]]) -> Vec<&'a [String]> {
    let owned: BTreeSet<&[String]> = files
        .iter()
        .flat_map(|path| (0..path.len().min(INSTALL_DEPTH + 1)).map(|n| path.split_at(n)))
        .filter(|(_, rel)| rel.len() > 1 && keep_voice(rel))
        .map(|(dir, _)| dir)
        .collect();
    let is_plugin = |dir: &[String]| {
        files.iter().filter_map(|path| path.strip_prefix(dir)).any(|rel| {
            let rel = rel.join("/").to_ascii_lowercase();
            let folders = ["sounds/", "config/pacenotes/", "config/ranges/"];
            rel == "pacenote.ini" || folders.iter().any(|folder| rel.starts_with(folder))
        })
    };
    let mut found: Vec<&[String]> = Vec::new();
    for dir in owned {
        if !found.iter().any(|f| dir.starts_with(f)) && is_plugin(dir) {
            found.push(dir);
        }
    }
    found
}

/// The install folder's name for the plugin folder `dir`: the folder holding `Plugins/Pacenote` or the `Pacenote`
/// folder, else the plugin folder itself. `None` when that is the source itself.
fn install_name(dir: &[String]) -> Option<&String> {
    let is = |at: usize, name: &str| dir.len().checked_sub(at).is_some_and(|i| dir[i].eq_ignore_ascii_case(name));
    let up = match (is(1, "Pacenote"), is(2, "Plugins")) {
        (true, true) if dir.len() > 2 => 3,
        (true, _) => 2,
        _ => 1,
    };
    dir.len().checked_sub(up).map(|i| &dir[i])
}

fn is_ini(path: &[String]) -> bool {
    source::file_lower(path).ends_with(".ini")
}

fn is_audio(path: &[String]) -> bool {
    let lower = source::file_lower(path);
    [".ogg", ".wav", ".mp3", ".flac", ".oga"].iter().any(|e| lower.ends_with(e))
}

/// Whether the path (from a plugin's folder) is a co-driver file worth owning: the settings, a config definition, a
/// text file (`language/`: how the style says its calls), or voice audio. Everything else (DLLs, executables, editors,
/// pictures) stays out.
fn keep_voice(rel: &[String]) -> bool {
    let top = |name: &str| rel.len() > 1 && rel[0].eq_ignore_ascii_case(name);
    match rel {
        [only] => only.eq_ignore_ascii_case("pacenote.ini"),
        _ if top("config") || top("language") => is_ini(rel),
        _ => top("sounds") && rel.len() > 2 && is_audio(rel),
    }
}

/// The source's pack name: its folder's, or its archive's without the ending.
fn pack_name(src: &dyn Source) -> String {
    safe_folder(crate::content::stem(&src.name())).unwrap_or_else(|| "pack".to_owned())
}

/// The note files extracted to `notes` in the folder `temp`, without the INIs that are none and the folders they leave
/// empty: their folder and how many there are; none without any. Notes at the top of a folder, with none deeper, are one stage's: `stage`, the folder's
/// name, stays over them.
fn extracted_notes(temp: &Path, stage: Option<&String>, cancel: &AtomicBool) -> Result<Option<(PathBuf, usize)>, Fail> {
    let dir = temp.join("notes");
    let (mut found, mut deeper) = (0, false);
    for (rel, path) in walk(&dir) {
        cancelled(cancel)?;
        if is_note_file(&path) {
            found += 1;
            deeper |= rel.contains('/');
        } else {
            let _ = fs::remove_file(&path);
            let folders = path.ancestors().skip(1).take_while(|folder| *folder != dir);
            let _ = folders.map(fs::remove_dir).all(|removed| removed.is_ok());
        }
    }
    let Some(stage) = stage.filter(|_| found > 0 && !deeper) else {
        return Ok((found > 0).then_some((dir, found)));
    };
    let over = temp.join("stage");
    fs::create_dir(&over).map_err(with_path(&over))?;
    fs::rename(&dir, over.join(stage)).map_err(with_path(&dir))?;
    Ok(Some((over, found)))
}

/// Publishes a voice folder that validates and a folder with so many note files as packs called `name`: both or
/// neither, and nothing once cancelled. The lines saying what was added.
pub(super) fn publish(
    home: &Path,
    name: &str,
    voice: Option<PathBuf>,
    notes: Option<(PathBuf, usize)>,
    cancel: &AtomicBool,
) -> Result<Vec<String>, Fail> {
    let place = |from: &Path, dir: &str| {
        cancelled(cancel)?;
        let base = home.join(dir);
        fs::create_dir_all(&base).map_err(with_path(&base))?;
        let to = free_dir(&base, name);
        fs::rename(from, &to).map_err(with_path(&to))?;
        Ok::<_, Fail>(to)
    };
    let pack = |dir: &Path| dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (mut lines, mut placed) = (Vec::new(), None);
    if let Some(voice) = voice {
        let (styles, ranges) = check_voice(&voice)?;
        let dir = place(&voice, VOICES_DIR)?;
        lines.push(format!("Co-driver {}: {} call styles, {} range sets.", pack(&dir), styles.len(), ranges.len()));
        placed = Some(dir);
    }
    if let Some((notes, files)) = notes {
        let dir = place(&notes, NOTES_DIR).inspect_err(|_| {
            if let Some(voice) = &placed {
                let _ = fs::remove_dir_all(voice);
            }
        })?;
        lines.push(format!("Stage notes {}: {files} files.", pack(&dir)));
    }
    Ok(lines)
}

/// A free pack folder below `dir` for `name`: `name`, else `name-2`, `name-3`, ... (existing packs are never
/// overwritten).
fn free_dir(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{name}-{n}"))).find(|next| !next.exists()).unwrap()
}

/// Stops the import when `cancel` is set.
fn cancelled(cancel: &AtomicBool) -> Result<(), Fail> {
    match cancel.load(Ordering::Relaxed) {
        true => Err(crate::job::CANCELLED.into()),
        false => Ok(()),
    }
}

/// [`import`] of the folder or archive at `src`, without a cancel.
pub fn import_path(home: &Path, src: &Path) -> Result<Vec<String>, Fail> {
    let opened = source::open(&source::item(src));
    opened.and_then(|src| import(home, src.as_ref(), &AtomicBool::new(false))).map_err(with_path(src))
}

/// Removes the owned pack `name` below `home/dir` (its folder when there).
fn remove_pack(home: &Path, dir: &str, name: &str) -> Result<(), Fail> {
    let folder = safe_folder(name).ok_or_else(|| t!("codriver.import.bad_name", name = name))?;
    let path = home.join(dir).join(folder);
    match path.is_dir() {
        true => fs::remove_dir_all(&path).map_err(with_path(&path)),
        false => Ok(()),
    }
}

/// Removes the voice pack `name` from `home`.
pub fn remove_voice(home: &Path, name: &str) -> Result<(), Fail> {
    remove_pack(home, VOICES_DIR, name)
}

/// Removes the note pack `name` from `home`.
pub fn remove_notes(home: &Path, name: &str) -> Result<(), Fail> {
    remove_pack(home, NOTES_DIR, name)
}

/// The command line's `--import-codriver SRC`, into the player's folder.
pub fn cli(home: &Path, args: &[String]) -> Result<(), String> {
    let [src] = args else { return Err("usage: rerbr --import-codriver SRC".into()) };
    let lines = import_path(home, Path::new(src))?;
    lines.iter().for_each(|l| println!("{l}"));
    println!("{}", home.display());
    Ok(())
}
