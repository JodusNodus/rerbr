//! NGP's atmosphere: temperature, pressure and density at the car's height, recomputed every engine step
//! (`notes/ngp.md`, "Atmosphere"). The engine and heat models read them.
//!
//! The coefficients are the standard atmosphere's and the ideal gas law's, built in with the bits NGP 7.4.778 holds
//! (its `.rdata` `0x10148a48..0x10148ad4`), so the physics stays bit-exact without reading them from the DLL.

/// The air at one height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Atmosphere {
    /// K.
    pub temperature: f32,
    /// Pa.
    pub pressure: f32,
    /// kg/m^3.
    pub density: f32,
    /// 1 / pressure.
    pub inv_pressure: f32,
    /// 1.15 pressure (named by the factor).
    pub pressure_115: f32,
    /// 0.9871668 pressure (named by the factor).
    pub pressure_0987: f32,
}

/// Air temperature at height 0 (K): 20 °C, not the standard atmosphere's 15 °C.
const GROUND_TEMPERATURE: f32 = 293.15;
/// Temperature lapse rate (K/m): the standard 0.0065, one f32 step below it in NGP's data (`0x3bd4fdf3`).
const TEMPERATURE_LAPSE: f32 = f32::from_bits(0x3bd4_fdf3);
/// The lapse rate in the barometric formula (K/m).
const PRESSURE_LAPSE: f32 = 0.0065;
/// The barometric formula's sea-level temperature (K), the standard atmosphere's.
const REFERENCE_TEMPERATURE: f32 = 288.15;
/// g M / (R L), the barometric exponent, as NGP holds it: the f32 5.255 widened.
const BAROMETRIC_EXPONENT: f64 = 5.255_f32 as f64;
/// Pressure at height 0 (Pa): 101300, not the standard 101325.
const GROUND_PRESSURE: f32 = 101_300.0;
/// Specific gas constant of dry air (J/(kg K)).
const AIR_GAS_CONSTANT: f32 = 287.0;

/// The air at `height` (m), at f32 with the barometric power in double.
pub fn atmosphere(height: f32) -> Atmosphere {
    let temperature = GROUND_TEMPERATURE - height * TEMPERATURE_LAPSE;
    let base = 1.0 - height * PRESSURE_LAPSE / REFERENCE_TEMPERATURE;
    let pressure = (f64::from(base).powf(BAROMETRIC_EXPONENT) as f32) * GROUND_PRESSURE;
    Atmosphere {
        temperature,
        pressure,
        density: pressure / (temperature * AIR_GAS_CONSTANT),
        inv_pressure: 1.0 / pressure,
        pressure_115: pressure * 1.15,
        pressure_0987: pressure * 0.987_166_8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bits NGP 7.4.778 holds, read from its DLL (2026-12-09).
    #[test]
    fn coefficients_are_ngp_778s() {
        assert_eq!(GROUND_TEMPERATURE.to_bits(), 0x4392_9333);
        assert_eq!(PRESSURE_LAPSE.to_bits(), 0x3bd4_fdf4);
        assert_eq!(REFERENCE_TEMPERATURE.to_bits(), 0x4390_1333);
        assert_eq!(BAROMETRIC_EXPONENT.to_bits(), 0x4015_051e_c000_0000);
        assert_eq!(GROUND_PRESSURE.to_bits(), 0x47c5_da00);
        assert_eq!(AIR_GAS_CONSTANT.to_bits(), 0x438f_8000);
        assert_eq!(1.15_f32.to_bits(), 0x3f93_3333);
        assert_eq!(0.987_166_8_f32.to_bits(), 0x3f7c_b6f7);
    }

    /// Tanner, z 684.1458 (`notes/ngp.md`, "Atmosphere").
    #[test]
    fn tanner() {
        let a = atmosphere(684.1458);
        assert!((a.pressure - 93349.91).abs() < 0.05, "{}", a.pressure);
        assert!((a.temperature - 288.7030).abs() < 1e-3, "{}", a.temperature);
    }
}
