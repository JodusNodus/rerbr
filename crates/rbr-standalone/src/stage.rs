//! What a stage gives the loop: its markers, driveline and reference times, read from the data (`stage_files`).

use rbr_formats::data::Data;
use rbr_formats::markers::{self, StageMarkers};
use rbr_formats::times::{self, StageTimes};
use rbr_formats::trk::{self, ChunkPayload, DriveLineRecord};
use rbr_formats::{dls, lbs, stage_files};
use rbr_gameplay::flow::FinishZone;
use rbr_recording::physics::PhysicsId;
use std::path::Path;

use crate::profile::Profile;
use crate::saves::Saves;
use crate::{autopilot, boot};

/// What the stage gives the loop.
pub struct StageData {
    pub markers: StageMarkers,
    pub track: Vec<DriveLineRecord>,
    /// The track's values, computed once for `Game`, the dash and the autopilot.
    pub track_values: Vec<f32>,
    pub number: u32,
    /// The stage's reference times from `misc/times.ini`, when the file has the stage.
    pub reference: Option<StageTimes>,
    pub car: u32,
    /// End-exclusive range for the `.lbs` `(1,6)` solid handles.
    pub interactive_handle_end: u32,
    /// The heavy props the autopilot steers around.
    pub obstacles: Vec<autopilot::Obstacle>,
    /// The `.dls` finish zone (table 8).
    pub finish_zone: FinishZone,
    /// The `Driveline` set's replay stream, the rally school's filter bank (`rbr_school::Bank`).
    pub replay: dls::DlsReplayStream,
    /// The `.dls`'s table-7 string block: `Trigger`'s pair codes are the speech digit strings' offsets in it
    /// (`rbr_school::speech`; the pair-code block base 0).
    pub school_strings: Vec<u8>,
    /// A BTB stage (`--btb`): the jump start is armed whatever the number.
    pub btb: bool,
    /// A circuit's drive line unrolled for the autopilot (which follows an open line): [`AUTOPILOT_LAPS`] laps and the
    /// lap's start once more, with the distances running on. None for an open line.
    pub(crate) unrolled: Option<(Vec<DriveLineRecord>, Vec<f32>)>,
}

/// The laps of a closed line the autopilot's unrolled copy holds, plus the lap's start once more.
const AUTOPILOT_LAPS: usize = 3;

/// A closed line (`rbr_formats::trk::CLOSED_LINE_WORDS` on its first record, the last record the first's copy) run
/// round `laps` times and to its start once more as one open line: each lap's records but the repeated last, the
/// distances continuing.
fn unroll(track: &[DriveLineRecord], laps: usize) -> (Vec<DriveLineRecord>, Vec<f32>) {
    let lap = &track[..track.len() - 1];
    let length = track[track.len() - 1].value;
    let mut records = Vec::with_capacity(lap.len() * laps + 1);
    for k in 0..laps {
        records.extend(lap.iter().map(|r| DriveLineRecord { value: r.value + k as f32 * length, ..r.clone() }));
    }
    records
        .push(DriveLineRecord { value: track[track.len() - 1].value + (laps - 1) as f32 * length, ..track[0].clone() });
    let values = records.iter().map(|r| r.value).collect();
    (records, values)
}

/// The stage `stage` (a name or path, `stage_files`) of `data`, with `car` the race's car.
pub fn stage_data(data: &Data, stage: &str, car: u32) -> Result<StageData, String> {
    let read = |ext: &str| stage_files::read(data, stage, ext);
    let lbs_bytes = read("lbs")?;
    let stage_lbs = lbs::parse(&lbs_bytes).map_err(|e| format!("{stage}.lbs: {e}"))?;
    let interactive_count: usize = stage_lbs
        .chunks
        .iter()
        .filter_map(|chunk| match chunk {
            lbs::Chunk::Interactive(objects) => {
                Some(objects.objects.iter().map(|object| object.visibility.len()).sum::<usize>())
            }
            _ => None,
        })
        .sum();
    let dls_bytes = read("dls")?;
    let markers = markers::parse(&dls_bytes).map_err(|e| format!("{stage}.dls: {e}"))?;
    let dls_file = dls::parse(&dls_bytes).map_err(|e| format!("{stage}.dls: {e}"))?;
    let finish_zone = FinishZone::load(dls_file.world_vector);
    let replay = markers::driveline_entry(&dls_file).map_err(|e| format!("{stage}.dls: {e}"))?.replay.clone();
    let school_strings = dls_file.string_bytes.clone();
    let trk = trk::parse(&read("trk")?).map_err(|e| format!("{stage}.trk: {e}"))?;
    let track = trk
        .chunks
        .iter()
        .find_map(|chunk| match &chunk.payload {
            ChunkPayload::DriveLine(d) => Some(d.records.clone()),
            _ => None,
        })
        .ok_or_else(|| format!("{stage}.trk: no driveline"))?;
    let obstacles = autopilot::obstacles(&trk);
    let track_values = track.iter().map(|r| r.value).collect();
    let closed = track.len() > 2 && track[0].unknown_u16 == trk::CLOSED_LINE_WORDS;
    let unrolled = closed.then(|| unroll(&track, AUTOPILOT_LAPS));
    let (number, _) = stage_files::parts(stage).ok_or_else(|| format!("{stage}: not track-<number>_<variant>"))?;
    // The embedded reference times (a disc-less setup has them too).
    let reference = times::read_data().ok().and_then(|stages| stages.into_iter().find(|t| t.stage == number));
    let interactive_handle_end = boot::INTERACTIVE_HANDLE_BASE + interactive_count as u32;
    Ok(StageData {
        markers,
        track,
        track_values,
        number,
        reference,
        car,
        interactive_handle_end,
        obstacles,
        finish_zone,
        replay,
        school_strings,
        btb: false,
        unrolled,
    })
}

impl StageData {
    /// The line the autopilot follows and its distances: the drive line, or a circuit's unrolled copy
    /// ([`Self::period`] maps the car's wrapping progress onto it).
    pub fn line(&self) -> (&[DriveLineRecord], &[f32]) {
        match &self.unrolled {
            Some((records, values)) => (records, values),
            None => (&self.track, &self.track_values),
        }
    }

    /// The progress period of a closed line (its segments), `None` for an open one: the unrolled copy's lap length in
    /// the car's progress values (`CCar` +0x17c).
    pub fn period(&self) -> Option<f32> {
        self.unrolled.as_ref().map(|_| (self.track.len() - 1) as f32)
    }

    /// The player's stage record and personal best for this stage and car in the save files in `dir` (`saves.rs`), a
    /// physics other than NGP's in its own folder of it.
    pub fn saves(&self, dir: &Path, physics: Profile, profile: Option<&str>) -> Result<Saves, String> {
        let times: Vec<StageTimes> = self.reference.into_iter().collect();
        let id = PhysicsId::current(physics.name).ok_or(format!("no version for the physics {}", physics.name))?;
        Saves::open(dir, &id, profile, &times, self.number, self.car)
    }
}
