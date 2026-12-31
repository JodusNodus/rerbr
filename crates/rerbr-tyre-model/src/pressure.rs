//! The catalogue tyre against its running pressure (ours): factors on the
//! values a type states at its reference pressure, from MF 6.1's pressure terms.
//!
//! The set is the MF 6.1 example (`mf61-example/source.tir` in the local library, 255/55R20, nominal 2.6 bar,
//! `Fz0` 6752 N), the one of the three published sets that states every pressure term (TNO 205/60R15 has no PCFX3,
//! Continental 225/50R18 none of PCFX3 and PCFY3). The three disagree in size and the peak friction's sign, so every
//! constant here is one set's.
//!
//! With `dpi = (p - p0) / p0`, p the running pressure and p0 the type's reference (where its data hold), MF 6.1 gives
//! (Besselink, Schmeitz & Pacejka, VSD 48 S1 (2010); Pacejka, Tyre and Vehicle Dynamics 3rd ed., 4.E and MF 6.1 manual):
//! `Cz = Cz0 (1 + PFZ1 dpi)`, `Kyα ∝ (1 + PPY1 dpi) sin(PKY4 atan(Fz/Fz0' / ((PKY2) (1 + PPY2 dpi))))`,
//! `Kxκ ∝ 1 + PPX1 dpi + PPX2 dpi²` and the lateral carcass `c_y ∝ 1 + PCFY3 dpi`. The peak frictions are held: the
//! three sets disagree in sign at +0.5 bar (μ_y: TNO -2.3 %, Continental +3.3 %, the example +1.5 %; μ_x -1.9 /
//! +2.4 / -1.9 %) and Goodyear (arXiv 2305.18422) finds no clear trend. The factors follow the current pressure.
//! Every factor is exactly 1 at `dpi = 0`.

/// MF 6.1 example, `VERTICAL_STIFFNESS`'s pressure term (the other sets 0.71, 0.85; Lee, Yoon & Kim 2021's 225/45R17
/// +0.71 kN/m per kPa is +0.15 per +0.5 bar at ~240 kN/m, MF's 0.88 gives +0.20 at 2.2 bar; Richardson's slick 1.9 →
/// 2.1 bar +9.7 %, MF +9.3 %).
pub const PFZ1: f64 = 0.88241;
/// MF 6.1 example, the cornering stiffness against pressure (`PPY1`) and the pressure's share in the load that sets its
/// curve (`PPY2`). At 4 kN and 0.5 bar more the TNO set falls by 13.6 %, Continental's by 6.1 % and op het Veld's tyre
/// by 4 %. Past about 1.5 times the nominal load Goodyear's rises (arXiv 2305.18422, Fig. 9), which the form lacks.
pub const PPY1: f64 = 0.34039;
pub const PPY2: f64 = 1.1056;
/// MF 6.1 example, the load shape of the cornering stiffness (`PKY2`, `PKY4`), which `PPY2` bends.
pub const PKY2: f64 = 3.313;
pub const PKY4: f64 = 2.7364;
/// The brush's `fz0` over the MF 6.1 example's `Fz0`, so the load the cornering stiffness's pressure term is read at:
/// `fz0` is 0.5 of the rated load (TMeasy's P_N), the example's `Fz0` 0.69 of its size's at ETRTO's formula.
pub const LOAD_OVER_SET_LOAD: f64 = 0.5 / 0.69;
/// MF 6.1 example, the longitudinal slip stiffness against pressure, linear and quadratic (`PPX1`, `PPX2`): -16 % for
/// 0.5 bar more, as Continental's; TNO's -6 %. The longitudinal carcass stays put (`brush::carcass_x`; the set's PCFX3
/// would add 4 %).
pub const PPX1: f64 = -0.8733;
pub const PPX2: f64 = 0.7035;
/// MF 6.1 example, the lateral carcass stiffness against pressure (`PCFY3`; op het Veld's measured +9.5 % per +0.5 bar,
/// MF's +13 %).
pub const PCFY3: f64 = 0.69715;

/// MF 6.1 example, the rolling resistance against pressure, `(p / p0)^QSY8` (Continental's the same, TNO's -0.409).
pub const QSY8: f64 = -0.4;
/// The rolling resistance coefficient of an airless tyre, a guess: cars coasting in drive on a flat front tyre slow at
/// 0.03-0.07 g and on a flat rear one at 0.02-0.04 g, on whole tyres at 0.024-0.048 g (Robinette & Fay and White et al.,
/// quoted in SAE 2017-01-1427; Cliff & Bowler 0.05-0.07 g, front): about 0.015 g more on the 30 % of the weight a front wheel
/// carries. Blowout models take 12 to 30 times the whole tyre's (0.1-0.3), over those coasts; an older table has 0.017
/// (`warner-1983-sae830612`).
pub const FLAT_ROLLING: f64 = 0.06;

/// The standard atmosphere, kPa, by definition: a tyre's stated pressure is over it.
const ATMOSPHERE: f64 = 101.325;

/// The pressure (kPa, gauge) at the gas temperature `gas` (K) of a tyre that has `warm_kpa` at `warm` (K): the absolute
/// pressure of a fixed gas charge at constant volume scales with absolute temperature.
pub fn at_temperature(warm_kpa: f64, warm: f64, gas: f64) -> f64 {
    warm_kpa + (warm_kpa + ATMOSPHERE) * (gas / warm - 1.0)
}

/// What the pressure adds to a tyre's own rolling resistance coefficient `own` (at the reference): MF's power within the
/// sets' range, then a line to [`FLAT_ROLLING`] at no air.
pub fn rolling_added(own: f64, reference_kpa: f64, kpa: f64) -> f64 {
    if !(reference_kpa > 0.0 && kpa.is_finite()) {
        return 0.0;
    }
    let share = (kpa.max(0.0) / reference_kpa).min(1.0 + DPI_LIMIT);
    let low = 1.0 - DPI_LIMIT;
    if share >= low {
        return own * (libm::pow(share, QSY8) - 1.0);
    }
    let edge = own * libm::pow(low, QSY8);
    FLAT_ROLLING + (edge - FLAT_ROLLING) * share / low - own
}

/// The cornering stiffness's pressure factor at `load_share` times the brush's `fz0`, over the one at `fz0`
/// ([`Factors::cy`]): MF's pressure term bends the stiffness's load curve, so a soft tyre is stiffer than the reference
/// under a light load and gives out sooner under a heavy one. 1 at the reference pressure (`dpi` 0).
pub fn cornering_at_load(dpi: f64, load_share: f64) -> f64 {
    if dpi == 0.0 {
        return 1.0;
    }
    let factor = |load: f64| cy_shape(dpi, load) / cy_shape(0.0, load);
    factor(load_share.clamp(LOAD_SHARES[0], LOAD_SHARES[1])) / factor(1.0)
}

/// The loads, over the brush's `fz0`, the sets' load curve is taken at (a setting: it turns down past its peak, far
/// over any fit).
const LOAD_SHARES: [f64; 2] = [0.1, 2.5];

fn cy_shape(dpi: f64, load_share: f64) -> f64 {
    let load = LOAD_OVER_SET_LOAD * load_share;
    (1.0 + PPY1 * dpi) * libm::sin(PKY4 * libm::atan(load / (PKY2 * (1.0 + PPY2 * dpi))))
}

/// The range of `dpi` the factors are held to, a guess: their set holds from 200 to 400 kPa at 260 nominal, -0.23 to
/// 0.54 (`mf61-example`), and its quadratic terms leave sense well past it. ±0.5 is 110-330 kPa on the 220 kPa types;
/// rally tyres run from 1.5 bar cold to 2.6 hot, -0.32 to 0.18, so the soft side is carried on below the fit.
pub const DPI_LIMIT: f64 = 0.5;

/// The zero-pressure share of the vertical stiffness: the carcass alone. MF 6.1's linear term `1 + PFZ1 dpi` is the
/// carcass plus the air, `(1 - PFZ1) + PFZ1 p / p0`, so its intercept at no pressure is the structure's own stiffness,
/// 12 % of the nominal one. ETRTO's load formula has the same shape (linear in the pressure with a coefficient `P0` for
/// "the load capacity of the structure at zero pressure", `etrto-2015-malinverni-standardisation` section 8); a measured
/// regression of a 225/45R17's vertical stiffness over 186-297 kPa (Lee, Yoon & Kim 2021, `lee-yoon-kim-2021-tire-stiffness-pressure`,
/// 713.91 N/m per kPa + 60.9 kN/m) puts the intercept at 26-28 %: the bracket, MF's low end taken (G: it is the end that
/// lets a rally tyre's flat collapse onto its rim under a wheel's load, as a flat does).
pub const CARCASS_VERTICAL: f64 = 1.0 - PFZ1;
/// The zero-pressure share of the cornering and longitudinal slip stiffnesses: the lateral carcass stiffness's own
/// (`1 - PCFY3`, 30 %: the structure that carries the slip force when the air does not; G for using it for the slip
/// stiffnesses, no published term reaches that low).
pub const CARCASS_SLIP: f64 = 1.0 - PCFY3;

/// The factors on a type's reference values at one running pressure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    /// The pressure used (clamped), kPa: the contact half length follows it as `p0 / p` (the pressure balance).
    pub pressure_kpa: f64,
    /// `dpi` at it.
    pub dpi: f64,
    /// Vertical stiffness.
    pub vertical: f64,
    /// Cornering stiffness `cy0`, at the brush's `fz0`.
    pub cy: f64,
    /// Longitudinal slip stiffness `cx0`.
    pub cx: f64,
    /// Lateral carcass stiffness.
    pub carcass_y: f64,
}

impl Factors {
    /// The factors at any pressure from no air up (a flat or a leaking tyre). Within the sets' range (`dpi` within
    /// [`DPI_LIMIT`]) they are [`Factors::at`]'s. Below it the vertical and the lateral carcass stiffness are the
    /// carcass plus the pressure term (MF's own linear form, whose intercepts are [`CARCASS_VERTICAL`] and `1 - PCFY3`), the
    /// two slip stiffnesses run in a line from the range's lower edge to [`CARCASS_SLIP`] at no air (the sets' fits are
    /// not defined there: `PPY2`'s term turns the cornering stiffness negative), and the patch's length holds at the
    /// edge's (the pressure balance gives the air's share of it; with none the carcass sets it, G).
    pub fn flat(reference_kpa: f64, pressure_kpa: f64) -> Self {
        let low = reference_kpa * (1.0 - DPI_LIMIT);
        if reference_kpa.is_nan() || reference_kpa <= 0.0 || !pressure_kpa.is_finite() || pressure_kpa >= low {
            return Self::at(reference_kpa, Some(pressure_kpa).filter(|p| p.is_finite()));
        }
        let p = pressure_kpa.max(0.0);
        let edge = Self::at(reference_kpa, Some(low));
        let t = p / low;
        let line = |zero: f64, at_edge: f64| zero + (at_edge - zero) * t;
        let dpi = (p - reference_kpa) / reference_kpa;
        Self {
            pressure_kpa: edge.pressure_kpa,
            dpi: edge.dpi,
            vertical: 1.0 + PFZ1 * dpi,
            cy: line(CARCASS_SLIP, edge.cy),
            cx: line(CARCASS_SLIP, edge.cx),
            carcass_y: 1.0 + PCFY3 * dpi,
        }
    }

    /// The factors at `pressure_kpa` for a type whose data hold at `reference_kpa`. `None`, a non-finite pressure or a
    /// non-positive reference gives the reference (all 1). The pressure is held to `dpi` within [`DPI_LIMIT`] of the
    /// reference: past it the sets are extrapolated and the quadratic terms leave sense.
    pub fn at(reference_kpa: f64, pressure_kpa: Option<f64>) -> Self {
        let p = pressure_kpa
            .filter(|p| p.is_finite() && reference_kpa > 0.0)
            .map_or(reference_kpa, |p| p.clamp(reference_kpa * (1.0 - DPI_LIMIT), reference_kpa * (1.0 + DPI_LIMIT)));
        let dpi = (p - reference_kpa) / reference_kpa;
        Self {
            pressure_kpa: p,
            dpi,
            vertical: 1.0 + PFZ1 * dpi,
            cy: cy_shape(dpi, 1.0) / cy_shape(0.0, 1.0),
            cx: 1.0 + PPX1 * dpi + PPX2 * dpi * dpi,
            carcass_y: 1.0 + PCFY3 * dpi,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soft_tyre_is_stiffer_under_a_light_load_and_gives_out_under_a_heavy_one() {
        let dpi = -0.32;
        let at = |share: f64| Factors::at(1.0, Some(1.0 + dpi)).cy * cornering_at_load(dpi, share);
        assert!(at(0.5) > at(1.0) && at(1.0) > 1.0 && at(2.0) < 1.0, "{} {} {}", at(0.5), at(1.0), at(2.0));
        assert_eq!((cornering_at_load(dpi, 1.0), cornering_at_load(0.0, 2.0)), (1.0, 1.0));
    }

    #[test]
    fn a_cold_tyre_has_the_makers_cold_pressure() {
        // 2.2 bar at 75 C is 1.7 at 20 C: Pirelli and Michelin set rally tyres to 1.6-1.8 cold for 2.0-2.4 warm.
        let at = |c: f64| at_temperature(220.0, 348.15, c + 273.15);
        assert_eq!(at(75.0), 220.0);
        assert!((at(20.0) - 169.2).abs() < 0.1 && (at(95.0) - 238.5).abs() < 0.1, "{} {}", at(20.0), at(95.0));
    }

    #[test]
    fn a_tyre_rolls_harder_with_less_air() {
        let total = |kpa: f64| 0.0095 + rolling_added(0.0095, 220.0, kpa);
        assert_eq!(rolling_added(0.0095, 220.0, 220.0), 0.0);
        assert!((total(150.0) / 0.0095 - 1.166).abs() < 0.01 && total(300.0) < 0.0095);
        assert!((total(109.999) - total(110.0)).abs() < 1e-6 && (total(0.0) - FLAT_ROLLING).abs() < 1e-12);
    }

    #[test]
    fn the_flat_factors_are_the_sets_in_range_and_continuous_and_falling_below_it() {
        let p0 = 220.0;
        for p in [110.0, 150.0, 220.0, 300.0, 330.0] {
            assert_eq!(Factors::flat(p0, p), Factors::at(p0, Some(p)), "{p}");
        }
        let (mut last, edge) = (Factors::flat(p0, 110.0), Factors::flat(p0, 109.999));
        assert!((edge.vertical - last.vertical).abs() < 1e-4 && (edge.cy - last.cy).abs() < 1e-4);
        for k in (0..=10).rev() {
            let now = Factors::flat(p0, 11.0 * k as f64);
            assert!(
                now.vertical <= last.vertical + 1e-12 && now.cy <= last.cy + 1e-12 && now.carcass_y <= last.carcass_y
            );
            assert!(now.vertical > 0.0 && now.cy > 0.0 && now.cx > 0.0 && now.carcass_y > 0.0);
            last = now;
        }
        let none = Factors::flat(p0, 0.0);
        assert!((none.vertical - CARCASS_VERTICAL).abs() < 1e-12 && (none.cy - CARCASS_SLIP).abs() < 1e-12);
        assert!((none.carcass_y - (1.0 - PCFY3)).abs() < 1e-12);
        assert_eq!(none.pressure_kpa, 110.0);
    }
}
