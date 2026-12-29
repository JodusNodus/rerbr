//! A replay (ours): a live drive kept to watch again. The physics is not stored but run again from the drive's
//! frames, which replay it bit for bit (`crate::realtime`), so a replay plays only on the physics, install and setup
//! that drove it; each frame's digest tells where it does not. The setup, the physics' version and the fingerprint of the
//! stage's and the car's files are kept beside the replay ([`setup_path`], [`physics_path`], [`fingerprint_path`]). All
//! values little-endian:
//!
//! ```text
//! u8  magic[4]   RRP1
//! u32 count      the viewer's command line that drove (its arguments, without the program)
//! count times:
//!   u32 bytes
//!   u8  text[bytes]   UTF-8
//! then a frame log: RTF1 and its frames (`realtime::Logged`), a restart a frame of no periods (`Logged::RESTART`)
//! ```
//!
//! The viewer writes the header (`viewer --save-replay`), the stepping process appends the log
//! (`rbr-standalone --replay-out`), and `rbr-standalone --replay` runs the frames of the last start.

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use crate::physics::PhysicsId;
use crate::realtime::{Logged, LOGGED_BYTES, LOG_MAGIC};
use crate::splits::{Splits, SPL1};
use crate::{invalid, live, word_at};

/// The first bytes of a replay.
pub const MAGIC: [u8; 4] = *b"RRP1";

/// The last displayed stage result, kept beside the replay without changing its frame stream.
pub fn result_path(replay: &Path) -> PathBuf {
    replay.with_extension("rrp.splits")
}

/// Saves the existing SPL1 record when a recorded drive closes, including an unfinished drive's last clock.
pub fn save_result(replay: &Path, result: &Splits) -> std::io::Result<()> {
    std::fs::write(result_path(replay), live::record(result))
}

/// Reads the optional result. Older recordings have none; damaged metadata never supplies a guessed time.
pub fn read_result(replay: &Path) -> std::io::Result<Splits> {
    let mut bytes = Vec::new();
    std::fs::File::open(result_path(replay))?.take(512).read_to_end(&mut bytes)?;
    if bytes.len() < 8 || bytes[..4] != SPL1 || word_at(&bytes, 4) as usize != bytes.len() - 8 {
        return Err(invalid("invalid replay result"));
    }
    live::from_payload(&bytes[8..]).map_err(invalid)
}

/// The drive's setup file, kept beside the replay: the header's `--setup` names the launcher's one current setup,
/// which the next drive overwrites.
pub fn setup_path(replay: &Path) -> PathBuf {
    replay.with_extension("rrp.setup")
}

/// The damage a rally's car started the drive with, kept beside the replay: the header's `--damage-in` names the
/// rally's one file, which its next stage overwrites. Replays from before have none.
pub fn damage_path(replay: &Path) -> PathBuf {
    replay.with_extension("rrp.damage")
}

/// Every file kept beside a replay.
pub fn beside(replay: &Path) -> [PathBuf; 5] {
    [result_path(replay), setup_path(replay), physics_path(replay), damage_path(replay), fingerprint_path(replay)]
}

/// Keeps the drive's `file` as `kept` beside its replay ([`setup_path`], [`damage_path`]); a drive without one (the
/// default setup, a whole car) removes an earlier one.
pub fn keep(kept: &Path, file: Option<&Path>) -> std::io::Result<()> {
    match file {
        Some(file) => std::fs::copy(file, kept).map(|_| ()),
        None => match std::fs::remove_file(kept) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// A replay's start in its name, and the rest of it: the launcher names one `<stamp>-<stage>.rrp`, epoch nanoseconds
/// (seconds in older files); another name has no stamp.
fn name_parts(replay: &Path) -> (Option<u64>, &str) {
    let stem = replay.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    match stem.split_once('-').map(|(stamp, stage)| (stamp.parse(), stage)) {
        Some((Ok(stamp), stage)) => (Some(stamp), stage),
        _ => (None, stem),
    }
}

/// The replay beside `replay` of the same drive's run that starts at `seconds` (unix).
pub fn next_path(replay: &Path, seconds: u32) -> PathBuf {
    replay.with_file_name(format!("{}-{}.rrp", u64::from(seconds) * 1_000_000_000, name_parts(replay).1))
}

/// Starts the replay of the run after the finished one in `replay` ([`next_path`]): the same header and files kept
/// beside it, no result yet. The finished run stays whole, with its own result.
pub fn start_next(replay: &Path, seconds: u32) -> std::io::Result<PathBuf> {
    let next = next_path(replay, seconds);
    let args = read_args(BufReader::new(File::open(replay)?)).map_err(invalid)?;
    let mut file = File::create_new(&next)?;
    let written = file.write_all(&header(&args)).and_then(|()| {
        [setup_path, damage_path, physics_path, fingerprint_path].iter().try_for_each(|path| {
            let kept = path(replay);
            keep(&path(&next), kept.exists().then_some(&*kept))
        })
    });
    written.inspect_err(|_| _ = std::fs::remove_file(&next)).map(|()| next)
}

/// The replays of the drive that started with `first`, in order: it and those [`start_next`] made after it.
pub fn of_drive(first: &Path) -> Vec<PathBuf> {
    let (Some(start), stage) = name_parts(first) else { return vec![first.to_owned()] };
    let beside = first.parent().and_then(|dir| std::fs::read_dir(dir).ok()).into_iter().flatten().flatten();
    let mut runs: Vec<(u64, PathBuf)> = beside
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "rrp"))
        .filter_map(|path| match name_parts(&path) {
            (Some(stamp), of) if stamp >= start && of == stage => Some((stamp, path)),
            _ => None,
        })
        .collect();
    runs.sort();
    runs.into_iter().map(|(_, path)| path).collect()
}

/// The value of `flag` in a viewer's or a stepping command's `args`: the last one, which is the one their parsers keep.
pub fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2).rev().find(|pair| pair[0] == flag).map(|pair| pair[1].as_str())
}

/// Whether `flag` is among `args`.
pub fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

/// The two argument lists stored in an RRP1 header. The first `--live` introduces
/// the stepping command, which includes the executable and its own `--live`.
#[derive(Clone, Copy, Debug)]
pub struct DriveArgs<'a> {
    pub viewer: &'a [String],
    /// Absent in viewer-only headers. An empty command still has a separator.
    pub command: Option<&'a [String]>,
}

impl<'a> DriveArgs<'a> {
    pub fn split(args: &'a [String]) -> Self {
        match args.iter().position(|arg| arg == "--live") {
            Some(i) => Self { viewer: &args[..i], command: Some(&args[i + 1..]) },
            None => Self { viewer: args, command: None },
        }
    }

    /// The original title, even when the frame log was never completed.
    pub fn title(self) -> Option<&'a str> {
        value(self.viewer, "--title")
    }
}

/// The physics the drive stepped (`PhysicsId::text`), kept beside the replay: a replay is stepped again, so it plays
/// only on that exact version ([`PhysicsId::is_current`]).
pub fn physics_path(replay: &Path) -> PathBuf {
    replay.with_extension("rrp.physics")
}

/// Keeps the physics `physics` the drive steps beside its replay.
pub fn keep_physics(replay: &Path, physics: &PhysicsId) -> std::io::Result<()> {
    std::fs::write(physics_path(replay), physics.text())
}

/// The physics kept beside the replay; `None` when none reads (a replay from before they were kept: its command's
/// `--physics` from before versioning, `PhysicsId::unversioned`).
pub fn kept_physics(replay: &Path) -> Option<PhysicsId> {
    PhysicsId::parse(std::fs::read_to_string(physics_path(replay)).ok()?.trim())
}

/// The physics the drive of `replay` with the header `args` stepped: the kept one, else its command's `--physics`
/// (after `--live`; NGP's without one) from before versioning. `None` for a profile no build has.
pub fn drove(replay: &Path, args: &[String]) -> Option<PhysicsId> {
    kept_physics(replay).or_else(|| {
        let command = DriveArgs::split(args).command.unwrap_or_default();
        PhysicsId::unversioned(value(command, "--physics").unwrap_or("ngp"))
    })
}

/// What the stage's and the car's files held that a drive ran on: a SHA-256 of each as hex, the same wherever the files
/// are installed. A stepped-again drive needs the same ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub stage: String,
    pub car: String,
}

/// The drive's [`Fingerprint`], kept beside the replay. Replays from before have none.
pub fn fingerprint_path(replay: &Path) -> PathBuf {
    replay.with_extension("rrp.fingerprint")
}

/// Keeps `fingerprint` beside the replay: a `stage` and a `car` line.
pub fn keep_fingerprint(replay: &Path, fingerprint: &Fingerprint) -> std::io::Result<()> {
    std::fs::write(fingerprint_path(replay), format!("stage {}\ncar {}\n", fingerprint.stage, fingerprint.car))
}

/// The fingerprint kept beside the replay; `None` when none reads.
pub fn kept_fingerprint(replay: &Path) -> Option<Fingerprint> {
    let text = std::fs::read_to_string(fingerprint_path(replay)).ok()?;
    let of = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' ')).map(str::to_owned);
    Some(Fingerprint { stage: of("stage")?, car: of("car")? })
}

/// Reads only the viewer arguments, leaving `input` at the frame log. Bounds the header before allocating,
/// so browsing a damaged replay cannot allocate its declared lengths.
pub fn read_args(mut input: impl Read) -> Result<Vec<String>, String> {
    let mut magic = [0; 4];
    input.read_exact(&mut magic).map_err(|_| "a replay cut short in its header")?;
    if magic != MAGIC {
        return Err("not a replay (RRP1)".into());
    }
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes).map_err(|_| "a replay cut short in its header")?;
    let count = u32::from_le_bytes(bytes) as usize;
    if count > 4096 {
        return Err("too many replay arguments".into());
    }
    let mut args = Vec::with_capacity(count);
    let mut remaining: usize = 1024 * 1024;
    for _ in 0..count {
        let mut bytes = [0; 4];
        input.read_exact(&mut bytes).map_err(|_| "a replay cut short in its header")?;
        let len = u32::from_le_bytes(bytes) as usize;
        remaining = remaining.checked_sub(len).ok_or("replay arguments exceed 1 MiB")?;
        let mut text = vec![0; len];
        input.read_exact(&mut text).map_err(|_| "a replay cut short in its header")?;
        args.push(String::from_utf8(text).map_err(|_| "a replay argument that is not UTF-8")?);
    }
    Ok(args)
}

/// The header of a replay of a drive by the viewer's `args`.
pub fn header(args: &[String]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(args.len() as u32).to_le_bytes());
    for arg in args {
        out.extend_from_slice(&(arg.len() as u32).to_le_bytes());
        out.extend_from_slice(arg.as_bytes());
    }
    out
}

/// A replay as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// The viewer's arguments that drove.
    pub args: Vec<String>,
    /// The frames from the drive's last start: those before a restart are not watched.
    pub frames: Vec<Logged>,
}

impl Replay {
    /// Reads a replay; a log cut short (a process that did not end) keeps its whole frames.
    pub fn read(bytes: &[u8]) -> Result<Replay, String> {
        let mut input = Cursor::new(bytes);
        let args = read_args(&mut input)?;
        let log = &bytes[input.position() as usize..];
        if log.get(..4) != Some(&LOG_MAGIC[..]) {
            return Err("a replay without its frames (RTF1)".to_owned());
        }
        let all = log[4..].chunks_exact(LOGGED_BYTES).map(|r| Logged::from_bytes(r.try_into().unwrap()));
        let frames = all.fold(Vec::new(), |mut frames, frame| {
            if frame.is_restart() {
                frames.clear();
            } else {
                frames.push(frame);
            }
            frames
        });
        Ok(Replay { args, frames })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CONTROL_BYTES;

    #[test]
    fn only_the_first_live_separates_viewer_and_command() {
        let args = ["--title", "Stage", "--live", "runner", "--live", "--title", "other"].map(String::from);
        let drive = DriveArgs::split(&args);
        assert_eq!(drive.viewer, &args[..2]);
        assert_eq!(drive.title(), Some("Stage"));
        assert_eq!(drive.command, Some(&args[3..]));
        assert_eq!(DriveArgs::split(&args[..2]).command, None);
        assert_eq!(DriveArgs::split(&args[..3]).command, Some(&args[3..3]));
        assert_eq!(DriveArgs::split(&args[2..]).title(), None);
    }

    #[test]
    fn a_flag_given_twice_has_its_last_value() {
        let args = ["--tyre", "2", "--tyre", "4", "--laps"].map(String::from);
        assert_eq!(value(&args, "--tyre"), Some("4"));
        assert_eq!((value(&args, "--laps"), has(&args, "--laps")), (None, true));
        assert_eq!((value(&args, "--stage"), has(&args, "--stage")), (None, false));
    }

    #[test]
    fn a_replay_keeps_the_last_start() {
        let args = vec!["--stage".to_owned(), "Rally Cote d'Azur".to_owned()];
        let frame = |n| Logged { payload: [n; CONTROL_BYTES], periods: 1, substeps: 1, digest: 9 };
        let mut bytes = header(&args);
        bytes.extend_from_slice(&LOG_MAGIC);
        for logged in [frame(1), frame(2), Logged::RESTART, frame(3), frame(4)] {
            bytes.extend_from_slice(&logged.to_bytes());
        }
        // A frame cut short at the end.
        bytes.extend_from_slice(&frame(5).to_bytes()[..10]);
        assert_eq!(Replay::read(&bytes), Ok(Replay { args, frames: vec![frame(3), frame(4)] }));
        assert!(Replay::read(&bytes[..6]).is_err());
        assert!(Replay::read(b"RTF1").is_err());
    }

    #[test]
    fn a_header_is_bounded_and_leaves_the_log_unread() {
        let args = vec!["--title".into(), "Stage · Car".into()];
        let mut bytes = header(&args);
        let end = bytes.len();
        bytes.extend_from_slice(&LOG_MAGIC);
        let mut input = Cursor::new(bytes);
        assert_eq!(read_args(&mut input).unwrap(), args);
        assert_eq!(input.position() as usize, end);
        assert!(read_args(&b"RRP1\xff\xff\xff\xff"[..]).is_err());
        assert!(read_args(&b"RRP1\x01\0\0\0\xff\xff\xff\xff"[..]).is_err());
    }

    #[test]
    fn results_keep_penalties_and_status_without_changing_the_replay() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-result-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drive.rrp");
        let bytes = header(&[]);
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(read_result(&path).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        for result in [
            Splits { finished: true, race_time: 389.123, penalties: 20.0, ..Default::default() },
            Splits { retired: true, race_time: 72.0, ..Default::default() },
            Splits { race_time: 12.0, ..Default::default() },
        ] {
            save_result(&path, &result).unwrap();
            assert_eq!(read_result(&path).unwrap(), result);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        std::fs::write(result_path(&path), b"SPL1\xff\xff\xff\xff").unwrap();
        assert_eq!(read_result(&path).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_after_a_finished_one_has_its_own_replay() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-next-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("1793268612123456789-track_54_E.rrp");
        let args = ["--title".to_owned(), "Torsby".to_owned()];
        std::fs::write(&first, [&header(&args)[..], &LOG_MAGIC, &Logged::RESTART.to_bytes()].concat()).unwrap();
        std::fs::write(setup_path(&first), "setup").unwrap();
        save_result(&first, &Splits { finished: true, race_time: 300.0, ..Default::default() }).unwrap();
        let next = start_next(&first, 1_793_269_000).unwrap();
        assert_eq!(next, dir.join("1793269000000000000-track_54_E.rrp"));
        assert_eq!(std::fs::read(&next).unwrap(), header(&args), "the header alone");
        assert_eq!(std::fs::read_to_string(setup_path(&next)).unwrap(), "setup");
        assert!(!result_path(&next).exists() && !damage_path(&next).exists());
        assert!(start_next(&first, 1_793_269_000).is_err(), "a replay there is never written over");
        assert!(next.exists());
        // The drive's replays: not an earlier one, another stage's, or the files beside them.
        for other in ["1793268000000000000-track_54_E.rrp", "1793269500000000000-track_71_E.rrp", "mine.rrp"] {
            std::fs::write(dir.join(other), header(&args)).unwrap();
        }
        assert_eq!(of_drive(&first), [first.clone(), next.clone()]);
        assert_eq!(of_drive(&next), [next]);
        assert_eq!(of_drive(&dir.join("mine.rrp")), [dir.join("mine.rrp")]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_drive_keeps_its_setup_beside_the_replay() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (replay, current) = (dir.join("drive.rrp"), dir.join("setup-current.lsp"));
        // A drive on the default setup has none to keep, and none to remove.
        keep(&setup_path(&replay), None).unwrap();
        std::fs::write(&current, "first").unwrap();
        keep(&setup_path(&replay), Some(&current)).unwrap();
        // The next drive overwrites the current setup; the replay's own stays.
        std::fs::write(&current, "second").unwrap();
        assert_eq!(setup_path(&replay), dir.join("drive.rrp.setup"));
        assert_eq!(damage_path(&replay), dir.join("drive.rrp.damage"));
        assert_eq!(std::fs::read_to_string(setup_path(&replay)).unwrap(), "first");
        keep(&setup_path(&replay), None).unwrap();
        assert!(!setup_path(&replay).exists());
        assert!(keep(&setup_path(&replay), Some(&dir.join("gone.lsp"))).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_drive_keeps_its_physics_beside_the_replay() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-physics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("drive.rrp");
        assert_eq!(kept_physics(&replay), None);
        // One from before they were kept: its command's profile from before versioning, NGP's whole.
        let args = |physics: &[&str]| -> Vec<String> {
            ["--title", "x", "--live", "standalone"].iter().chain(physics).map(|s| s.to_string()).collect()
        };
        assert_eq!(drove(&replay, &args(&[])), PhysicsId::current("ngp"));
        let old = drove(&replay, &args(&["--physics", "experimental"])).unwrap();
        assert_eq!(old.text(), "experimental@unversioned");
        let id = PhysicsId::current("physical").unwrap();
        keep_physics(&replay, &id).unwrap();
        assert_eq!(physics_path(&replay), dir.join("drive.rrp.physics"));
        assert_eq!(kept_physics(&replay), Some(id.clone()));
        assert_eq!(drove(&replay, &args(&["--physics", "ngp"])), Some(id));
        std::fs::write(physics_path(&replay), "junk").unwrap();
        assert_eq!(kept_physics(&replay), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_drive_keeps_its_fingerprint_beside_the_replay() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-fingerprint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("1793268612000000000-track_54_E.rrp");
        assert_eq!(kept_fingerprint(&replay), None);
        let fingerprint = Fingerprint { stage: "ab12".into(), car: "cd34".into() };
        keep_fingerprint(&replay, &fingerprint).unwrap();
        assert_eq!(kept_fingerprint(&replay), Some(fingerprint.clone()));
        // The next run of the drive is on the same files.
        std::fs::write(&replay, header(&[])).unwrap();
        let next = start_next(&replay, 1793269000).unwrap();
        assert_eq!(kept_fingerprint(&next), Some(fingerprint));
        assert!(beside(&replay).contains(&fingerprint_path(&replay)));
        std::fs::write(fingerprint_path(&replay), "stage ab12\n").unwrap();
        assert_eq!(kept_fingerprint(&replay), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
