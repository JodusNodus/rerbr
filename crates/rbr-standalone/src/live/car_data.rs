//! The car's values that both the HUD's records (`super::picture`, `super::record`) and the SimHub packet
//! (`super::simhub`) show, read in one place for each physics. Plain values; reads the car, writes nothing.

use rbr_physics::step::{read, runner::Runner};
use rbr_recording::dash::DashState;
use rbr_recording::gearbox::Gearbox;
use rbr_recording::hud::{Hud, RaceHud};
use rbr_recording::shift::ShiftPoints;
use rerbr_car_contract::CarPhysics;

use crate::physics::physical::Physical;

pub struct CarData {
    /// 0 reverse, 1 neutral, 2 first.
    pub gear: u32,
    /// rad/s.
    pub engine_speed: f32,
    /// The body's speed, m/s.
    pub speed: f32,
    pub gearbox: Gearbox,
    pub shift: ShiftPoints,
    pub dash: DashState,
}

impl CarData {
    pub fn ngp(runner: &Runner) -> Self {
        Self {
            gear: read::hud_gear(runner),
            engine_speed: read::hud_engine_speed(runner),
            speed: read::car_speed(runner),
            gearbox: read::gearbox(runner),
            shift: read::shift_points(runner),
            dash: read::dash_state(runner),
        }
    }

    pub fn physical(car: &Physical) -> Self {
        let drive = car.car.drive();
        Self {
            gear: (drive.gear + 1).max(0) as u32,
            engine_speed: drive.engine_speed,
            speed: car.pose().speed(),
            gearbox: car.gearbox(),
            shift: car.shift_points(),
            dash: car.dash_state(),
        }
    }

    /// The HUD record.
    pub fn hud(&self, race: RaceHud) -> Hud {
        Hud { gear: self.gear, engine_speed: self.engine_speed, speed: self.speed, race: Some(race) }
    }

    /// The GBX1 and SHF1 records.
    pub fn gearbox_records(&self) -> Vec<u8> {
        [self.gearbox.to_bytes(), self.shift.to_bytes()].concat()
    }
}
