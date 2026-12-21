//! `--boot-digest FILE`: the finished boot's typed state as a digest (`scripts/same-boot.sh`): one
//! `section hash` line per section of the [`Typed`](rbr_physics::store::typed::Typed) after `finish_boot`
//! (`rbr_physics::store::digest::sections`), then one `step N hash` line per step for the first
//! [`STEPS`](rbr_physics::store::digest::STEPS) steps, the per-step typed hash (`RBR_TYPED_HASH`'s) after
//! each bare `StepForward(1)` with no control. Two builds' digests compare line by line: a section that
//! differs names the field the boot rebuild changed.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use rbr_formats::data::Data;

use crate::args::Args;
use crate::boot;
use crate::physics::boot_playback;
use crate::stage::StageData;

/// Boots `race` on `stage` (as `--live`/`--autopilot` boot it, through `finish_boot`), writes the digest
/// to `out` and returns.
pub fn run(args: &Args, out: &Path, data: &Data, stage: &StageData, race: &boot::Race) -> Result<(), String> {
    let (playback, _image) = boot_playback(data, stage, &args.stage, race, true)?;
    let mut file = BufWriter::new(File::create(out).map_err(|e| format!("{}: {e}", out.display()))?);
    let io = |e: std::io::Error| format!("{}: {e}", out.display());
    let sections = playback
        .runner
        .with_held(|held| held.map(rbr_physics::store::digest::sections))
        .ok_or("the boot holds no typed state")?;
    let handover = rbr_physics::store::digest::handover(&playback.runner);
    for (section, hash) in sections.into_iter().chain(handover) {
        writeln!(file, "{section} {hash:016x}").map_err(io)?;
    }
    for step in 0..rbr_physics::store::digest::STEPS {
        playback.step(None, 1);
        let hash = rbr_physics::step::read::typed_state_hash(&playback.runner).unwrap_or(0);
        writeln!(file, "step {step} {hash:016x}").map_err(io)?;
    }
    file.flush().map_err(io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::data::Data;
    use rbr_gameplay::weather::{self, Draws, Preset, Season};
    use std::path::PathBuf;

    /// Two boots of one case (map 54, car 2, tyre 4, fresh damage) give equal digests, and changing one
    /// `Typed` field changes exactly its section.
    #[test]
    fn two_boots_agree_and_a_changed_field_changes_only_its_section() {
        let (Some(install), Some(patch), Some(ngp)) = (
            std::env::var_os("RBR_DATA").map(PathBuf::from),
            std::env::var_os("RBR_PATCH").map(PathBuf::from),
            std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
        ) else {
            eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
            return;
        };
        crate::physics::on_big_stack(move || {
            let data = Data::new(install, Some(patch));
            let season = Season::load();
            let weather = weather::quick_race(&season, 54, Preset::Good, Draws::default()).unwrap();
            let name = weather.stage();
            let race = boot::Race::quick_race(54, 2, 4, weather, ngp);
            let stage = crate::stage::stage_data(&data, &name, race.car).unwrap();
            let sections = |typed: &rbr_physics::store::typed::Typed| {
                rbr_physics::store::digest::sections(typed).into_iter().collect::<std::collections::BTreeMap<_, _>>()
            };
            let boot = || {
                let (playback, _) = boot_playback(&data, &stage, &name, &race, true).unwrap();
                playback.runner.with_held(|held| held.expect("the boot installs its typed state").clone())
            };
            let first = boot();
            let second = boot();
            let (a, b) = (sections(&first), sections(&second));
            assert_eq!(a, b, "two boots of one case give different digests");
            // And their first steps' typed hashes agree step by step (in this process, as `--boot-digest`
            // steps them: bare `StepForward(1)`s with no control).
            let (one, _) = boot_playback(&data, &stage, &name, &race, true).unwrap();
            let (two, _) = boot_playback(&data, &stage, &name, &race, true).unwrap();
            for step in 0..rbr_physics::store::digest::STEPS {
                one.step(None, 1);
                two.step(None, 1);
                let hash =
                    |p: &rbr_physics::step::runner::Playback| rbr_physics::step::read::typed_state_hash(&p.runner);
                assert_eq!(hash(&one), hash(&two), "step {step} of two boots differs");
            }
            assert!(a.len() > 20, "the digest names every field: {}", a.len());

            let changed = |mut typed: rbr_physics::store::typed::Typed,
                           section: &str,
                           f: &dyn Fn(&mut rbr_physics::store::typed::Typed)| {
                f(&mut typed);
                let now = sections(&typed);
                let differ: Vec<_> =
                    a.iter().filter(|(name, hash)| now.get(*name) != Some(*hash)).map(|(name, _)| *name).collect();
                assert_eq!(differ, [section], "sections that differ from the boot's");
            };
            changed(first.clone(), "drive_line", &|t| t.drive_line ^= 4);
            changed(first.clone(), "frame_boot", &|t| {
                let frame = std::sync::Arc::make_mut(&mut t.frame_boot);
                frame[8] ^= 0xff;
            });
            changed(first, "air", &|t| t.air.set_drag_factor(1.5));
        })
        .unwrap();
    }
}
