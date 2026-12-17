//! The catalogue tyre against its running pressure (ours, `notes/tyre-catalogue.md` "Pressure"): factors on the
//! values a type states at its reference pressure, from MF 6.1's pressure terms.
//!
//! The set is the MF 6.1 example (`mf61-example/source.tir` in the local library, 255/55R20, nominal 2.6 bar,
//! `Fz0` 6752 N), the one of the three published sets that states every pressure term (TNO 205/60R15 has no PCFX3,
//! Continental 225/50R18 none of PCFX3 and PCFY3). The three disagree in size and the peak friction's sign (table in
//! `notes/tyre-catalogue.md`), so every constant here is one set's, graded in `data/tyres/SOURCES.md`.
//!
//! With `dpi = (p - p0) / p0`, p the running pressure and p0 the type's reference (where its data hold), MF 6.1 gives
//! (Besselink, Schmeitz & Pacejka, VSD 48 S1 (2010); Pacejka, Tyre and Vehicle Dynamics 3rd ed., 4.E and MF 6.1 manual):
//! `Cz = Cz0 (1 + PFZ1 dpi)`, `Kyα ∝ (1 + PPY1 dpi) sin(PKY4 atan(Fz/Fz0' / ((PKY2) (1 + PPY2 dpi))))`,
//! `Kxκ ∝ 1 + PPX1 dpi + PPX2 dpi²`, `μy ∝ 1 + PPY3 dpi + PPY4 dpi²`, `μx ∝ 1 + PPX3 dpi + PPX4 dpi²` and the lateral
//! carcass `c_y ∝ 1 + PCFY3 dpi`. The pressure is the running one (as a setup states it): no gas law, no rise with
//! temperature. Every factor is exactly 1 at `dpi = 0`.

/// MF 6.1 example, `VERTICAL_STIFFNESS`'s pressure term (the other sets 0.71, 0.85; Lee, Yoon & Kim 2021's 225/45R17
/// +0.71 kN/m per kPa is +0.15 per +0.5 bar at ~240 kN/m, MF's 0.88 gives +0.20 at 2.2 bar; Richardson's slick 1.9 →
/// 2.1 bar +9.7 %, MF +9.3 %).
pub const PFZ1: f64 = 0.88241;
/// Cornering stiffness against pressure (`PPY1`) and the pressure's share in the load that sets its curve (`PPY2`).
pub const PPY1: f64 = 0.34039;
pub const PPY2: f64 = 1.1056;
/// The set's load shape of the cornering stiffness (`PKY2`, `PKY4`), which `PPY2` bends.
pub const PKY2: f64 = 3.313;
pub const PKY4: f64 = 2.7364;
/// The brush's `fz0` over the set's `Fz0`, so the load the cornering stiffness's pressure term is read at: `fz0` is
/// 0.5 of the rated load (TMeasy's P_N), the set's `Fz0` 0.69 of it (`notes/tyre-catalogue.md`, "Reference point").
pub const LOAD_OVER_SET_LOAD: f64 = 0.5 / 0.69;
/// Longitudinal slip stiffness against pressure, linear and quadratic (`PPX1`, `PPX2`).
pub const PPX1: f64 = -0.8733;
pub const PPX2: f64 = 0.7035;
/// Peak lateral friction against pressure, linear and quadratic (`PPY3`, `PPY4`).
pub const PPY3: f64 = 0.098508;
pub const PPY4: f64 = -0.10018;
/// Peak longitudinal friction against pressure, linear and quadratic (`PPX3`, `PPX4`).
pub const PPX3: f64 = -0.0080216;
pub const PPX4: f64 = -0.47776;
/// Lateral carcass stiffness against pressure (`PCFY3`; op het Veld's measured +9.5 % per +0.5 bar, MF's +13 %).
pub const PCFY3: f64 = 0.69715;

/// The range of `dpi` the factors are held to (G): the sets' quadratic terms turn a peak friction factor negative
/// at about +2 and are fitted within a few tenths of nominal, so ±0.5 (110-330 kPa on the tarmac type, 80-240 on the
/// hard gravel type).
pub const DPI_LIMIT: f64 = 0.5;

/// The factors on a type's reference values at one running pressure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    /// The pressure used (clamped), kPa: the contact half length follows it as `p0 / p` (the pressure balance).
    pub pressure_kpa: f64,
    /// Vertical stiffness.
    pub vertical: f64,
    /// Cornering stiffness `cy0`, at the brush's `fz0`.
    pub cy: f64,
    /// Longitudinal slip stiffness `cx0`.
    pub cx: f64,
    /// Lateral carcass stiffness.
    pub carcass_y: f64,
    /// Peak lateral and longitudinal friction.
    pub mu_y: f64,
    pub mu_x: f64,
}

impl Factors {
    /// The factors at `pressure_kpa` for a type whose data hold at `reference_kpa`. `None`, a non-finite pressure or a
    /// non-positive reference gives the reference (all 1). The pressure is held to `dpi` within [`DPI_LIMIT`] of the
    /// reference: past it the sets are extrapolated and the quadratic terms leave sense.
    pub fn at(reference_kpa: f64, pressure_kpa: Option<f64>) -> Self {
        let p = pressure_kpa
            .filter(|p| p.is_finite() && reference_kpa > 0.0)
            .map_or(reference_kpa, |p| p.clamp(reference_kpa * (1.0 - DPI_LIMIT), reference_kpa * (1.0 + DPI_LIMIT)));
        let dpi = (p - reference_kpa) / reference_kpa;
        let load = LOAD_OVER_SET_LOAD;
        let cy_shape = |dpi: f64| (1.0 + PPY1 * dpi) * libm::sin(PKY4 * libm::atan(load / (PKY2 * (1.0 + PPY2 * dpi))));
        Self {
            pressure_kpa: p,
            vertical: 1.0 + PFZ1 * dpi,
            cy: cy_shape(dpi) / cy_shape(0.0),
            cx: 1.0 + PPX1 * dpi + PPX2 * dpi * dpi,
            carcass_y: 1.0 + PCFY3 * dpi,
            mu_y: 1.0 + PPY3 * dpi + PPY4 * dpi * dpi,
            mu_x: 1.0 + PPX3 * dpi + PPX4 * dpi * dpi,
        }
    }
}
