//! The driveline's part of the car. Gears are numbered 0 reverse, 1 neutral, 2 first, and so on.

use crate::parts::parts;

/// The gears [`Ratios`] and [`ShiftPoints`] hold.
pub const GEARS: usize = 9;
pub const SHIFT_GEARS: usize = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Driveline {
    /// The gear in.
    pub gear: i32,
    /// The gear in mesh, turning with the engine, and the final drive, turning with the driven wheels (backwards below 0).
    pub gearbox: Gears,
    pub final_drive: Gears,
    /// How far a gear is going in, 0 to 1.
    pub shift: f32,
    /// A broken gearbox's dogs: how fast they pass each other, rad/s, and how hard they grind.
    pub grind_speed: f32,
    pub grind: f32,
    /// The speed over the ground the driven wheels turn for, m/s.
    pub road_speed: f32,
    pub ratios: Ratios,
    pub shift_points: ShiftPoints,
}

/// A pair of gears in mesh.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gears {
    /// The speed, rad/s, and the teeth of the wheel of the two that the speed is of.
    pub speed: f32,
    pub teeth: u32,
    /// The torque through them over what they whine loudest at, a little over the engine's peak.
    pub load: f32,
}

impl Gears {
    /// The gears at `speed` with `torque` through them, `full` what they whine loudest at (none known: no whine).
    pub fn new(speed: f32, teeth: u32, torque: f32, full: f32) -> Gears {
        Gears { speed, teeth, load: if full > 0.0 { torque / full } else { 0.0 } }
    }
}

/// The gears' ratios and the speed the wheels turn them at, which the H-shifter matches the revs by.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ratios {
    /// The engine speed per unit of ratio the wheels give, rad/s.
    pub drive_speed: f32,
    /// The gears the car has, reverse and neutral in.
    pub count: u32,
    pub gears: [f32; GEARS],
}

impl Ratios {
    /// The engine speed gear `gear` would give with the clutch engaged, rad/s; `None` for a gear the car does not have.
    pub fn engine_speed(&self, gear: u8) -> Option<f32> {
        let ratio = *self.gears.get(usize::from(gear)).filter(|_| u32::from(gear) < self.count)?;
        Some((ratio * self.drive_speed).abs())
    }
}

/// Where the car wants its gears changed, rpm (0: nowhere), and the rev limit.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ShiftPoints {
    pub up: [f32; SHIFT_GEARS],
    pub down: [f32; SHIFT_GEARS],
    pub limit: f32,
}

parts! {
    Driveline { gear, gearbox, final_drive, shift, grind_speed, grind, road_speed, ratios, shift_points }
    Gears { speed, teeth, load }
    Ratios { drive_speed, count, gears }
    ShiftPoints { up, down, limit }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gear_the_car_lacks_has_no_engine_speed() {
        let gears = [-3.5, 0.0, 3.2, 2.1, 1.5, 1.2, 1.0, 0.0, 0.0];
        let ratios = Ratios { drive_speed: 42.5, count: 7, gears };
        assert_eq!(ratios.engine_speed(0), Some(148.75));
        assert_eq!(ratios.engine_speed(3), Some(2.1 * 42.5));
        assert_eq!(ratios.engine_speed(7), None);
    }
}
