//! The physical car's tread temperatures (`crate::tread`): per wheel a thin surface layer and the tread under it
//! (the bulk), driven by the patch's friction power. This module holds the constants and the forced-convection
//! coefficient the tread's heat step takes; the step itself is `crate::tread`'s.

/// The share of the patch's friction power that goes into the tyre (the rest into the road): 0.5, as Kobayashi,
/// Weber & Gerdes assume for a drifting car's rear tyre (arXiv 2407.12989, 2024, Table I); West & Limebeer's fit to
/// a race car's tread temperatures gives 0.49-0.68 per tyre (VSD 2022, Table 3).
pub const TYRE_SHARE: f64 = 0.5;

/// The tread rubber's thermal conductivity, W/(m·K): elastomers 0.2-0.3, fillers changing it little (Gent & Walter,
/// The Pneumatic Tire, NHTSA DOT HS 810 561, 2006, ch. 1); Fina's racing tread model 0.33 (PhD Surrey 2016, §5.4).
/// The surface layer conducts into the rubber under it across its own thickness, so its time constant is its
/// thickness squared over the diffusivity (NGP's layer, 0.5 mm of a 10 mm tread: about 1.5 s).
pub const RUBBER_CONDUCTIVITY: f64 = 0.25;

/// Air at 20 °C: conductivity, W/(m·K), and kinematic viscosity, m²/s (textbook: dry air).
pub const AIR_CONDUCTIVITY: f64 = 0.0257;
pub const AIR_VISCOSITY: f64 = 1.51e-5;

/// A standing tyre's cooling in still air, W/(m²·K): natural convection, 1.32 (ΔT/D)^0.25 = 4 on a 0.6 m cylinder 60 K
/// over the air (textbook: Holman, Heat Transfer), and radiation, 4 ε σ T³ = 6 at 320 K.
pub const STILL_AIR: f64 = 10.0;

/// The tread's forced convection coefficient at the speed `v` (m/s), W/(m²·K): Nu = 0.0239 Re^0.805 over the length
/// 1/(1/D + 1/W) of the tyre's outer diameter D and tread width W (West & Limebeer, VSD 2022, eq. 10; the same form in
/// Farroni et al.'s thermoRIDE, Appl. Sci. 2020, eq. 13). The Fiesta Rally2's tyre: 44 / 75 / 104 at 10 / 20 / 30 m/s
/// (NGP's sectors 45 from 10 m/s on). A free wheel on a belt lost about twice that, part of it into the belt
/// (`mavros-2018-flash-temperature-tyre`). Never under [`STILL_AIR`].
pub fn convection(v: f64, diameter: f64, width: f64) -> f64 {
    let length = 1.0 / (1.0 / diameter + 1.0 / width);
    let re = v.abs() * length / AIR_VISCOSITY;
    (AIR_CONDUCTIVITY / length * 0.0239 * libm::pow(re, 0.805)).max(STILL_AIR)
}

/// One wheel's temperatures, K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temperatures {
    pub surface: f64,
    pub bulk: f64,
}
