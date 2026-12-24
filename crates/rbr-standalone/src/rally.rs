//! A championship stage's ends for the rally flow (`rbr_season::rally`): the damage the car carries out of the
//! stage, whether it can still drive and the stage's time, read from the physics memory after the run, the race
//! flow's end (`Game::end_now`), and the files the launcher passes between stages (ours: `--damage-in`,
//! `--damage-out`, `--result-out`).

use std::path::{Path, PathBuf};

use rbr_gameplay::car_damage::CarriedDamage;
use rbr_gameplay::flow::StageEnd;
use rbr_physics::step::read;
use rbr_season::rally::StageReport;

/// The stage's end as the rally takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct StageOut {
    pub damage: CarriedDamage,
    pub result: StageReport,
}

/// `CCarDamageHandler::Test3B20` on the car ([`read::drivable`]): the engine
/// runs and two wheels are on.
pub fn drivable(runner: &rbr_physics::step::runner::Runner) -> bool {
    read::drivable(runner)
}

/// The end of the stage: the damage the car carries ([`read::carried_damage`], or the physical car's), whether it can
/// drive ([`drivable`]), the physical car's tyre wear and the race's `end`.
pub fn stage_out(
    damage: CarriedDamage,
    drivable: bool,
    tyre_wear: [f32; 4],
    end: StageEnd,
    false_start: bool,
) -> StageOut {
    StageOut { damage, result: StageReport { end, drivable, false_start, tyre_wear } }
}

/// The files a live stage writes (`--damage-out`, `--result-out`), as it goes: the result from the go on, a stage left,
/// so its absence says that the stage never started and a drive that breaks off leaves that much; both files at the
/// finish line, at the race's end and when the viewer closes.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub damage: Option<PathBuf>,
    pub result: Option<PathBuf>,
}

/// Reads a carried-damage file.
pub fn read_damage(path: &Path) -> Result<CarriedDamage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    CarriedDamage::from_bytes(&bytes).ok_or(format!("{}: not a carried-damage file", path.display()))
}

/// Writes the damage file alone.
pub fn write_damage(damage: &CarriedDamage, path: &Path) -> Result<(), String> {
    rbr_formats::saves::write_atomic(path, &damage.to_bytes()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes the damage file and the result ([`StageReport::to_text`]).
pub fn write(out: &StageOut, damage_path: Option<&Path>, result_path: Option<&Path>) -> Result<(), String> {
    if let Some(path) = damage_path {
        write_damage(&out.damage, path)?;
    }
    if let Some(path) = result_path {
        rbr_formats::saves::write_atomic(path, out.result.to_text().as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
