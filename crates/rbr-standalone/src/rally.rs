//! A championship stage's ends for the rally flow (`rbr_season::rally`): the damage the car carries out of the
//! stage, whether it can still drive and the stage's time, read from the physics memory after the run, the race
//! flow's end (`Game::end_now`), and the files the launcher passes between stages (ours: `--damage-in`,
//! `--damage-out`, `--result-out`).

use std::path::Path;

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

/// The end of the stage: the car in `runner` and the race's `end`
/// ([`read::carried_damage`] + [`read::drivable`]).
pub fn stage_out(runner: &rbr_physics::step::runner::Runner, end: StageEnd, false_start: bool) -> StageOut {
    let damage = read::carried_damage(runner);
    let result = StageReport { end, drivable: read::drivable(runner), false_start };
    StageOut { damage, result }
}

/// Reads a carried-damage file.
pub fn read_damage(path: &Path) -> Result<CarriedDamage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    CarriedDamage::from_bytes(&bytes).ok_or(format!("{}: not a carried-damage file", path.display()))
}

/// Writes the damage file and the result ([`StageReport::to_text`]).
pub fn write(out: &StageOut, damage_path: Option<&Path>, result_path: Option<&Path>) -> Result<(), String> {
    if let Some(path) = damage_path {
        rbr_formats::saves::write_atomic(path, &out.damage.to_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if let Some(path) = result_path {
        rbr_formats::saves::write_atomic(path, out.result.to_text().as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
