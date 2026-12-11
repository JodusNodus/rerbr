//! Contract item 3 over the recorded drives: the typed drive line's progress (`stage::typed::DriveLine::progress`)
//! against the car's `+0x17c` at every recorded frame. Each frame's position and previous frame's `+0x17c` (the
//! hint the pose step carries) go in. The line is the typed one built from the stage's `.trk` drive line, as the
//! boot builds it. Skipped when the test data is unset.
//!
//! Not bit-exact at every frame, and the numbers are the reason: the pose step samples the line at each window
//! substep's position inside a `StepForward`, so a frame's `+0x17c` is `project` at an intermediate position, not
//! at the frame's final recorded position. `progress` is that same `project` (the exact float NGP computes for
//! the inputs it is given), so re-running it from the frame's final position differs only where the sampled
//! substep's position did: drive2/5 136 of 84084 frames (worst 0.0035 of a segment), drive1/2 24 of 103802
//! (worst 0.0046), ap-fwd-gravel 9 of 19554 (worst 0.0031), ap-rwd-gravel none. The assertion bounds that
//! (under 1% of frames, worst under 0.01 of a segment) rather than demanding an equality the recorded inputs
//! cannot give.

use std::path::{Path, PathBuf};

use rbr_formats::trk;
use rbr_physics::stage::typed::{DriveLine, Stage};
use rbr_recording::{read_all, read_f32};

/// `CCar` +0x140 (position) and +0x17c (drive-line parameter) in a recording frame's car block.
const POSITION: usize = 0x140;
const PARAMETER: usize = 0x17c;

/// The typed drive line of the stage `name`'s `.trk` under `maps` (the first `track-<name>_*.trk` there).
fn drive_line(maps: &Path, name: &str) -> Option<DriveLine> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(maps)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|f| f.to_str())
                .is_some_and(|f| f.starts_with(&format!("{name}_")) && f.ends_with(".trk"))
        })
        .collect();
    files.sort();
    let bytes = std::fs::read(files.first()?).ok()?;
    let file = trk::parse(&bytes).ok()?;
    let data = file.chunks.iter().find_map(|c| match &c.payload {
        trk::ChunkPayload::DriveLine(data) => Some(data),
        _ => None,
    })?;
    Some(Stage::build_drive_line(&rbr_physics::stage::drive_line_entries(data)))
}

/// One recorded drive's frames against its stage's line: `(frames compared, bit mismatches, first mismatch, worst
/// absolute difference)`.
fn drive(recordings: &Path, drive: &str, line: &DriveLine) -> (usize, usize, Option<(usize, f32, f32)>, f32) {
    let bytes = std::fs::read(recordings.join(drive).join("physics.bin")).expect("the recording");
    let frames = read_all(&bytes).expect("the recording's frames");
    let (mut compared, mut mismatched, mut first, mut worst) = (0, 0, None, 0.0f32);
    let mut hint = 0.0f32;
    for (index, frame) in frames.iter().enumerate() {
        let (Some(position), Some(parameter)) = (
            [0, 4, 8].map(|k| read_f32(frame.car, POSITION + k)).into_iter().collect::<Option<Vec<_>>>(),
            read_f32(frame.car, PARAMETER),
        ) else {
            continue;
        };
        let got = line.progress([position[0], position[1], position[2]], hint);
        compared += 1;
        if got.to_bits() != parameter.to_bits() {
            mismatched += 1;
            worst = worst.max((got - parameter).abs());
            first.get_or_insert((index, parameter, got));
        }
        hint = parameter;
    }
    (compared, mismatched, first, worst)
}

#[test]
fn the_typed_drive_lines_progress_equals_the_cars_17c_on_the_recorded_drives() {
    let (Some(recordings), Some(data), Some(rsf)) = (
        std::env::var_os("RBR_RECORDINGS").map(PathBuf::from),
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
    ) else {
        eprintln!("RBR_RECORDINGS, RBR_DATA or RBR_RSF unset; skipped");
        return;
    };
    // The gate's drives: drive2 attempt 5 (snow, map 10), drive1 attempt 2 (tarmac, RSF map 176), and the
    // driverless gravel playbacks (maps 54 and 21), each on its stage's line.
    let rsf176 = rsf.join("Maps").join("176-Semetin 2009");
    let cases = [
        ("rsf/drive2/5", drive_line(&data.join("Maps"), "track-10")),
        ("rsf/drive1/2", drive_line(&rsf176, "track-176")),
        ("rsf/ap-fwd-gravel/1", drive_line(&data.join("Maps"), "track-54")),
        ("rsf/ap-rwd-gravel/1", drive_line(&data.join("Maps"), "track-21")),
    ];
    for (name, line) in &cases {
        let line = line.as_ref().unwrap_or_else(|| panic!("{name}: no drive line for its stage"));
        let (compared, mismatched, first, worst) = drive(&recordings, name, line);
        assert!(compared > 0, "{name}: no frames compared");
        eprintln!("{name}: {mismatched} of {compared} frames differ, worst {worst}, first {first:?}");
        assert!(
            mismatched * 100 < compared && worst < 0.01,
            "{name}: {mismatched} of {compared} frames differ, worst {worst}, first {first:?}"
        );
    }
}
