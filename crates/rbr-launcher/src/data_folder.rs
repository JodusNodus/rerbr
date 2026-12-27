//! Where the player's files go, changed (issue #11): Settings' "Your files" row and the first start's page offer
//! Change…. The files move to the chosen folder (renamed where it is on the same drive, else copied with progress and
//! then removed), the paths the settings and the sources list keep into them follow, the platform's folder names the
//! new one in its location file (`rbr_btb::player::LOCATION`), and the launcher starts again on it. Choosing a folder
//! that already has ReRBR files uses them instead and leaves the current ones where they are. A moved folder that is
//! not there at the start (its drive not connected) gets a page of its own rather than a new, empty one.

use std::ffi::OsStr;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use egui::RichText;
use rbr_btb::player;

use crate::job::{with_path, Counter, Job, Progress, Report};
use crate::theme::{TEXT_LABEL, WARN};
use crate::{home, kit, sources, welcome, SETTINGS_FILE};

/// What a move leaves behind, built again where needed: the prepared stages and pads (which name the folder they were
/// built in), the viewer's cache and the running launcher's logs.
const LEFT: [&str; 5] = ["btb", "pad", home::CACHE, home::LOGS, rbr_render::console::LOG_FILE];
/// The folder dialog's prompt.
const PICK: &str = "Choose where ReRBR keeps your files";
/// The files whose `key = value` paths into the folder follow it.
const FOLLOW: [&str; 2] = [SETTINGS_FILE, sources::FILE];

/// What choosing a folder does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The files move from `from` to `to`.
    Move { from: PathBuf, to: PathBuf },
    /// The files in this folder are used from now on; the current ones stay where they are.
    Use(PathBuf),
}

/// What choosing the folder `chosen` does while the files are in `current`: a folder with ReRBR files is used; an empty
/// one gets the files, else its new `ReRBR` folder does.
pub fn plan(chosen: &Path, current: &Path) -> Result<Plan, String> {
    let to = if ours(chosen) || empty(chosen) { chosen.to_path_buf() } else { chosen.join("ReRBR") };
    let (real_to, real_current) = (real(&to), real(current));
    if real_to == real_current {
        return Err("Your files are already in this folder.".into());
    }
    if ours(&to) {
        return Ok(Plan::Use(to));
    }
    if !empty(&to) {
        return Err(format!("{} has other files in it: choose an empty folder.", to.display()));
    }
    if real_to.starts_with(&real_current) || real_current.starts_with(&real_to) {
        return Err("Choose a folder outside your files' folder.".into());
    }
    Ok(Plan::Move { from: current.to_path_buf(), to })
}

/// Whether `dir` has ReRBR files (a settings file).
fn ours(dir: &Path) -> bool {
    dir.join(SETTINGS_FILE).is_file()
}

/// Whether `dir` is not there or has nothing a move would put there: [`LEFT`] and the location file (back in the
/// platform's folder) are not in the way.
fn empty(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().all(|e| stays(&e.file_name())),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}

/// Whether the entry `name` stays where it is in a move.
fn stays(name: &OsStr) -> bool {
    name == player::LOCATION || LEFT.iter().any(|left| name == *left)
}

/// `path` with its links and `..` resolved as far as it is there (the rest joined as written).
fn real(path: &Path) -> PathBuf {
    match (path.canonicalize(), path.parent(), path.file_name()) {
        (Ok(real), _, _) => real,
        (Err(_), Some(parent), Some(name)) => real(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Moves the files from `from` to `to` and points the platform's folder `default` at `to`. Each entry is renamed, else
/// (another drive) copied; until the location file is written, a failure or Cancel puts everything back. The copied
/// originals and what stays behind are removed last; what can't be is left (logged).
fn move_files(from: &Path, to: &Path, default: &Path, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    fs::create_dir_all(to).map_err(with_path(to))?;
    let names: Vec<_> = fs::read_dir(from)
        .map_err(with_path(from))?
        .flatten()
        .map(|e| e.file_name())
        .filter(|name| !stays(name))
        .collect();
    let (mut renamed, mut copy) = (Vec::new(), Vec::new());
    for name in names {
        match fs::rename(from.join(&name), to.join(&name)) {
            Ok(()) => renamed.push(name),
            Err(_) => copy.push(name),
        }
    }
    let undo = |copied: &[std::ffi::OsString]| {
        for name in &renamed {
            let _ = fs::rename(to.join(name), from.join(name));
        }
        copied.iter().for_each(|name| remove(&to.join(name)));
    };
    report(&Progress { step: "Counting your files", ..Progress::default() });
    let total = copy.iter().map(|name| size(&from.join(name))).sum();
    let mut counter = Counter { step: "Moving your files", done: 0, total, report, cancel };
    for (i, name) in copy.iter().enumerate() {
        if let Err(e) = copy_tree(&from.join(name), &to.join(name), &mut counter) {
            undo(&copy[..=i]);
            return Err(e);
        }
    }
    let pointed = FOLLOW.iter().try_for_each(|file| follow_file(&to.join(file), from, to)).and_then(|()| {
        player::point(default, to).map_err(|e| format!("{}: {e}", default.join(player::LOCATION).display()))
    });
    if let Err(e) = pointed {
        FOLLOW.iter().for_each(|file| _ = follow_file(&to.join(file), to, from));
        undo(&copy);
        return Err(e);
    }
    for name in copy.iter().map(|n| n.as_os_str()).chain(LEFT.iter().map(OsStr::new)) {
        remove(&from.join(name));
    }
    if from != default {
        let _ = fs::remove_dir(from);
    }
    Ok(())
}

/// Removes the file or folder `path`, saying what it could not.
fn remove(path: &Path) {
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(_) => Ok(()),
    };
    if let Err(e) = removed {
        eprintln!("launcher: {}: {e}", path.display());
    }
}

/// The bytes of the files in `path`.
fn size(path: &Path) -> u64 {
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum(),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    }
}

/// Copies the file or folder `from` to `to`, keeping the files' modification times.
fn copy_tree(from: &Path, to: &Path, counter: &mut Counter) -> Result<(), String> {
    let meta = fs::metadata(from).map_err(with_path(from))?;
    if meta.is_dir() {
        fs::create_dir_all(to).map_err(with_path(to))?;
        for entry in fs::read_dir(from).map_err(with_path(from))? {
            let entry = entry.map_err(with_path(from))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), counter)?;
        }
        return Ok(());
    }
    let mut source = fs::File::open(from).map_err(with_path(from))?;
    let mut target = fs::File::create(to).map_err(with_path(to))?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = source.read(&mut buf).map_err(with_path(from))?;
        if n == 0 {
            break;
        }
        target.write_all(&buf[..n]).map_err(with_path(to))?;
        counter.add(n as u64)?;
    }
    if let Ok(time) = meta.modified() {
        let _ = target.set_modified(time);
    }
    Ok(())
}

/// The file `path`'s paths into `from` in `to`; nothing without the file.
fn follow_file(path: &Path, from: &Path, to: &Path) -> Result<(), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    rbr_formats::saves::write_atomic(path, follow(&text, from, to).as_bytes()).map_err(with_path(path))
}

/// `text`'s `key = value` lines whose value is a path in `from`, in `to` instead.
fn follow(text: &str, from: &Path, to: &Path) -> String {
    let line = |line: &str| {
        let Some((key, value)) = line.split_once('=') else { return line.to_owned() };
        let (lead, path) = value.split_at(value.len() - value.trim_start().len());
        match Path::new(path.trim_end()).strip_prefix(from) {
            Ok(rest) if !path.trim().is_empty() => {
                let moved = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
                format!("{key}={lead}{}", moved.display())
            }
            _ => line.to_owned(),
        }
    };
    let mut out = text.lines().map(line).collect::<Vec<_>>().join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The folder `home` when it is the one the files were moved to and it is not there.
pub fn missing(home: &Path) -> Option<PathBuf> {
    let moved = player::moved(&player::default_folder()?)?;
    (moved == home && !home.is_dir()).then_some(moved)
}

/// Starts the launcher again with its arguments (the AppImage's file on Linux, not its mounted copy).
pub fn restart() -> Result<(), String> {
    let appimage = std::env::var_os("APPIMAGE").filter(|_| cfg!(target_os = "linux")).map(PathBuf::from);
    start(&appimage.or_else(|| std::env::current_exe().ok()).ok_or("no program to start")?)
}

/// Starts the launcher `program` with this one's arguments.
pub fn start(program: &Path) -> Result<(), String> {
    std::process::Command::new(program)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map(drop)
        .map_err(|e| format!("{}: {e}", program.display()))
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// Asking whether to go ahead.
    Confirm(Plan),
    /// Going ahead once the window has closed the form (whose work writes the files).
    Ready(Plan),
    Moving(Job<()>, PathBuf),
    /// The moved folder is not there at the start; why the folder chosen instead can't be.
    Missing(PathBuf, String),
    Failed(String),
}

/// What the window does next ([`Chooser::step`]).
pub enum Step {
    Stay,
    /// The files are in a new folder: start again on it.
    Restart,
    /// It failed: load the form again from the files where they are.
    Reload,
}

/// Change…'s dialogs and the move, over the form or the first start's page.
#[derive(Default)]
pub struct Chooser {
    state: State,
}

impl Chooser {
    /// The start's page for the moved folder `path` that is not there.
    pub fn missing(&mut self, path: PathBuf) {
        self.state = State::Missing(path, String::new());
    }

    /// Whether Change… is offered: not while `$RERBR_HOME` decides the folder.
    pub fn offered() -> bool {
        player::default_folder().is_some()
    }

    /// Change…: the platform's folder dialog, then what the chosen folder does, to confirm.
    pub fn change(&mut self, current: &Path) {
        let Some(chosen) = crate::job::pick_folder(PICK) else { return };
        self.state = match plan(Path::new(&chosen), current) {
            Ok(plan) => State::Confirm(plan),
            Err(e) => State::Failed(e),
        };
    }

    /// Whether the window shows [`Chooser::ui`]'s page in place of its own.
    pub fn covers(&self) -> bool {
        matches!(self.state, State::Moving(..) | State::Missing(..) | State::Ready(_))
    }

    /// Whether the window should save and close its form now.
    pub fn ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    /// Goes ahead with a confirmed plan once the form is closed, and follows the move.
    pub fn step(&mut self) -> Step {
        match std::mem::take(&mut self.state) {
            State::Ready(Plan::Move { from, to }) => {
                let Some(default) = player::default_folder() else { return Step::Reload };
                let target = to.clone();
                let job = Job::start(move |report, cancel| move_files(&from, &to, &default, report, cancel));
                self.state = State::Moving(job, target);
                Step::Stay
            }
            State::Ready(Plan::Use(to)) => {
                let pointed = player::default_folder().ok_or("RERBR_HOME is set".to_owned()).and_then(|default| {
                    player::point(&default, &to)
                        .map_err(|e| format!("{}: {e}", default.join(player::LOCATION).display()))
                });
                match pointed {
                    Ok(()) => Step::Restart,
                    Err(e) => {
                        self.state = State::Failed(e);
                        Step::Reload
                    }
                }
            }
            State::Moving(mut job, to) => match job.result() {
                None => {
                    self.state = State::Moving(job, to);
                    Step::Stay
                }
                Some(Ok(())) => Step::Restart,
                Some(Err(e)) => {
                    self.state = State::Failed(format!("Your files stay where they are: {e}"));
                    Step::Reload
                }
            },
            state => {
                self.state = state;
                Step::Stay
            }
        }
    }

    /// The confirmation or the failure over the page; the move's or the missing folder's page in its place
    /// ([`Chooser::covers`]).
    pub fn ui(&mut self, ctx: &egui::Context) {
        crate::theme::apply(ctx);
        let mut next = None;
        match &self.state {
            State::Idle | State::Ready(_) => {}
            State::Confirm(plan) => {
                let (title, body, go) = match plan {
                    Plan::Move { from, to } => (
                        "Move your files?",
                        format!(
                            "From {}\nTo {}\n\nYour settings, saves, times, replays, added cars, stages and the \
                             imported disc move there, and ReRBR starts again. Prepared stages and caches are built \
                             again when needed.",
                            from.display(),
                            to.display()
                        ),
                        "Move",
                    ),
                    Plan::Use(to) => (
                        "Use the files in this folder?",
                        format!(
                            "{} already has ReRBR files: ReRBR starts again with them. Your current files stay \
                             where they are.",
                            to.display()
                        ),
                        "Use them",
                    ),
                };
                let closed = dialog(
                    ctx,
                    title,
                    |ui| _ = ui.label(RichText::new(body).color(TEXT_LABEL)),
                    |ui| {
                        if ui.add(kit::primary_button(go, None)).clicked() {
                            next = Some(State::Ready(plan.clone()));
                        }
                        if ui.button("Cancel").clicked() {
                            next = Some(State::Idle);
                        }
                    },
                );
                if closed {
                    next = next.or(Some(State::Idle));
                }
            }
            State::Failed(message) => {
                let closed = dialog(
                    ctx,
                    "Your files' folder",
                    |ui| _ = ui.colored_label(WARN, message),
                    |ui| {
                        if ui.button("OK").clicked() {
                            next = Some(State::Idle);
                        }
                    },
                );
                if closed {
                    next = next.or(Some(State::Idle));
                }
            }
            State::Moving(job, to) => welcome::page(ctx, |ui| {
                let about = format!("To {}. ReRBR starts again once they have moved.", to.display());
                welcome::heading(ui, "Moving your files", &about);
                ui.horizontal(|ui| job.progress_ui(ui));
            }),
            State::Missing(path, problem) => welcome::page(ctx, |ui| {
                let about = format!(
                    "ReRBR keeps your files in {}, which is not there now. If it is on a drive that is not connected, \
                     connect it and try again.",
                    path.display()
                );
                welcome::heading(ui, "Your files' folder is not there", &about);
                if !problem.is_empty() {
                    ui.add(egui::Label::new(RichText::new(problem).color(WARN)).wrap());
                }
                welcome::actions(ui, |ui| {
                    if ui.add(kit::primary_button("Try again", None)).clicked() {
                        next = Some(State::Ready(Plan::Use(path.clone())));
                    }
                    if ui.button("Choose another folder…").clicked() {
                        // Nothing to move: the folder chosen (or its new ReRBR folder) is used as it is.
                        next = crate::job::pick_folder(PICK).map(|chosen| match plan(Path::new(&chosen), path) {
                            Ok(Plan::Use(to) | Plan::Move { to, .. }) => State::Ready(Plan::Use(to)),
                            Err(e) => State::Missing(path.clone(), e),
                        });
                    }
                    if let Some(default) = player::default_folder() {
                        let tip = default.display().to_string();
                        if ui.button("Use the default folder").on_hover_text(tip).clicked() {
                            next = Some(State::Ready(Plan::Use(default)));
                        }
                    }
                });
            }),
        }
        if let Some(next) = next {
            self.state = next;
            ctx.request_repaint();
        }
    }
}

/// `--screenshot`: Change…'s confirmation, the move and the start without the moved folder, the files being in
/// `current`.
pub fn screenshots(dir: &Path, current: &Path) -> Result<(), String> {
    let to = PathBuf::from(if cfg!(windows) { r"D:\Games\ReRBR" } else { "/mnt/games/ReRBR" });
    let mut job = Job::start(|report, _| {
        report(&Progress { step: "Moving your files", done: 12 << 30, total: 79 << 30, ..Progress::default() });
        Ok(())
    });
    while job.result().is_none() {
        std::thread::yield_now();
    }
    let states = [
        ("data-folder-confirm", State::Confirm(Plan::Move { from: current.to_path_buf(), to: to.clone() })),
        ("data-folder-moving", State::Moving(job, to.clone())),
        ("data-folder-missing", State::Missing(to, String::new())),
    ];
    for (name, state) in states {
        let mut chooser = Chooser { state };
        crate::capture::shot(&dir.join(format!("{name}.png")), |ctx| chooser.ui(ctx))?;
    }
    Ok(())
}

/// A dialog over the page with its buttons (added right to left); whether it was closed.
fn dialog(
    ctx: &egui::Context,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
    buttons: impl FnOnce(&mut egui::Ui),
) -> bool {
    kit::modal(ctx, "data folder", title, None, body, buttons).closed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn file(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// An empty folder gets the files; one with other files its new ReRBR folder; one with ReRBR files is used; the
    /// files' own folder, or one inside it, is refused.
    #[test]
    fn the_chosen_folder_says_what_happens() {
        let root = crate::test_dir("data-folder-plan");
        let (current, default) = (root.join("current"), root.join("default"));
        file(&current.join(SETTINGS_FILE), "");
        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        let mv = |to: &Path| Ok(Plan::Move { from: current.clone(), to: to.to_path_buf() });
        assert_eq!(plan(&empty, &current), mv(&empty));
        assert_eq!(plan(&root.join("new"), &current), mv(&root.join("new")));
        file(&root.join("games/other.txt"), "");
        assert_eq!(plan(&root.join("games"), &current), mv(&root.join("games/ReRBR")));
        file(&root.join("games/ReRBR/launcher-settings.ini"), "");
        assert_eq!(plan(&root.join("games"), &current), Ok(Plan::Use(root.join("games/ReRBR"))));
        assert!(plan(&current, &current).is_err());
        assert!(plan(&current.join("tracks"), &current).is_err());
        file(&root.join("games/ReRBR/other.txt"), "");
        fs::remove_file(root.join("games/ReRBR/launcher-settings.ini")).unwrap();
        assert!(plan(&root.join("games"), &current).is_err());
        // The platform's folder with its location file and log is empty enough to move back to.
        file(&default.join(player::LOCATION), "/x\n");
        file(&default.join(home::LOGS).join("a.log"), "");
        assert_eq!(plan(&default, &current), mv(&default));
        fs::remove_dir_all(&root).unwrap();
    }

    /// Paths into the folder follow it; others, and lines that are no path, stay.
    #[test]
    fn paths_into_the_folder_follow_it() {
        let (from, to) = (Path::new("/home/p/.local/share/rerbr"), Path::new("/mnt/d/ReRBR"));
        let text = "[launcher]\nngp_dll = /home/p/.local/share/rerbr/NGP 7.4.778/NGP.dll\n\
                    install_folder = /mnt/games/RBR\nfolder=/home/p/.local/share/rerbr\ncar = 3\n";
        let want = "[launcher]\nngp_dll = /mnt/d/ReRBR/NGP 7.4.778/NGP.dll\n\
                    install_folder = /mnt/games/RBR\nfolder=/mnt/d/ReRBR\ncar = 3\n";
        // Windows joins with its own separator, which its paths take beside `/`.
        assert_eq!(follow(text, from, to).replace('\\', "/"), want);
        assert_eq!(follow("a = /home/p/.local/share/rerbr-old/x", from, to), "a = /home/p/.local/share/rerbr-old/x");
    }

    /// A move takes the files and their paths along, leaves what is built again, and points the platform's folder at
    /// the new one; moving back removes the location file.
    #[test]
    fn the_files_move_and_back() {
        let root = crate::test_dir("data-folder-move");
        let (default, to) = (root.join("default"), root.join("elsewhere/ReRBR"));
        let dll = default.join("NGP/NGP.dll");
        file(&default.join(SETTINGS_FILE), &format!("[launcher]\nngp_dll = {}\n", dll.display()));
        file(&dll, "dll");
        file(&default.join("btb/x/btb.ini"), "built");
        file(&default.join(sources::DIR).join("disc/Maps/a"), "map");
        let (report, cancel) = (&|_: &Progress| {}, &AtomicBool::new(false));
        move_files(&default, &to, &default, report, cancel).unwrap();
        assert_eq!(player::moved(&default), Some(to.clone()));
        assert_eq!(fs::read_to_string(to.join("NGP/NGP.dll")).unwrap(), "dll");
        assert_eq!(fs::read_to_string(to.join("sources/disc/Maps/a")).unwrap(), "map");
        let settings = fs::read_to_string(to.join(SETTINGS_FILE)).unwrap();
        let moved = settings.lines().find_map(|line| line.strip_prefix("ngp_dll = ")).map(Path::new);
        assert_eq!(moved, Some(to.join("NGP/NGP.dll").as_path()), "{settings}");
        assert!(!to.join("btb").exists() && !default.join("btb").exists() && !default.join("NGP").exists());
        move_files(&to, &default, &default, report, cancel).unwrap();
        assert_eq!(player::moved(&default), None);
        assert_eq!(fs::read_to_string(&dll).unwrap(), "dll");
        assert!(!to.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    /// A copy cut short (Cancel) puts back what was renamed, removes what was copied and points nowhere.
    #[test]
    fn a_cancelled_copy_leaves_the_files_where_they_were() {
        let root = crate::test_dir("data-folder-cancel");
        let (from, to, default) = (root.join("from"), root.join("to"), root.join("default"));
        file(&from.join("saves/a"), "save");
        file(&from.join("cars/a"), "car");
        // A folder in the way can't be renamed onto: `cars` copies, as it would to another drive.
        file(&to.join("cars/b"), "");
        let cancel = AtomicBool::new(true);
        assert_eq!(move_files(&from, &to, &default, &|_| {}, &cancel), Err("cancelled".into()));
        assert_eq!(fs::read_to_string(from.join("saves/a")).unwrap(), "save");
        assert_eq!(fs::read_to_string(from.join("cars/a")).unwrap(), "car");
        assert!(!to.join("saves").exists() && !to.join("cars").exists());
        assert_eq!(player::moved(&default), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
