//! The air the car drives in: what the engine breathes, the cooling and the brakes lose heat to and the body pushes
//! through. The day gives its temperature, the car's height in the stage its pressure, by the standard atmosphere. A
//! stage's zero is taken as sea level, as NGP takes it: no stage format states an altitude.

/// The air's temperature where a stage gives none ([`crate::Car::set_air`]), °C. A setting of ours: a mild stage day,
/// the same 20 °C as the race's default and the engine's calibration. Rally days run from about 0 °C to over 30.
pub const AMBIENT_C: f32 = 20.0;
/// The density the cars' downforce is stated at, kg/m³: the standard atmosphere's at sea level and 15 °C, by
/// definition.
pub const STATED_DENSITY: f32 = 1.225;
/// 0 °C in K, by definition.
pub const KELVIN: f32 = 273.15;

/// The air at the car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// K.
    pub temperature: f32,
    /// Pa.
    pub pressure: f32,
}

impl Air {
    /// The air at `height` m over sea level on a day of `temperature` °C. A stage's temperature is the whole stage's:
    /// the 0.65 K a climb of 100 m takes off it is left out.
    pub fn at(height: f32, temperature: f32) -> Air {
        // The troposphere's barometric formula (US Standard Atmosphere 1976), held to the heights roads reach.
        let height = f64::from(height.clamp(-500.0, 6000.0));
        let share = libm::pow(1.0 - 2.25577e-5 * height, 5.25588);
        Air { temperature: temperature + KELVIN, pressure: (rbr_engine::gas::P_REF * share) as f32 }
    }

    /// kg/m³.
    pub fn density(&self) -> f32 {
        self.pressure / (rbr_engine::gas::R as f32 * self.temperature)
    }
}

impl Default for Air {
    fn default() -> Air {
        Air::at(0.0, AMBIENT_C)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The standard atmosphere's table (15 °C at sea level) and the air the engines are calibrated in.
    #[test]
    fn the_air_is_the_standard_atmosphere_s() {
        for (height, pressure) in [(0.0, 101_325.0), (1000.0, 89_875.0), (2000.0, 79_495.0), (3000.0, 70_109.0)] {
            let air = Air::at(height, 15.0);
            assert!((air.pressure - pressure).abs() < 15.0, "{height} m: {} Pa", air.pressure);
        }
        assert!((Air::at(0.0, 15.0).density() - STATED_DENSITY).abs() < 1e-3);
        let (air, engine) = (Air::default(), rbr_engine::gas::T_REF as f32);
        assert_eq!((air.temperature, air.pressure), (engine, rbr_engine::gas::P_REF as f32));
    }
}
