//! The tyre catalogue (ours): a few shared tyre types (`data/tyres/*.json`, built into
//! the binary) that grip the same on every car, sized by the car's stated tyre. A [`Type`] states its curves at its
//! own reference load on a reference size (`data/tyres/SOURCES.md` has what they rest on); [`Type::build`] scales them
//! to a [`Size`] by the size law below and gives the brush compound (and the loose tyre where the type has one). Pure:
//! no NGP, no run-time files.
//!
//! The size law (its constants below say what they rest on): with V the annulus volume, the brush's `fz0` follows the
//! rated load, `fz0 = fz0_ref (V / V_ref)^0.8` (ETRTO's load formula); the slip stiffness at `fz0` is the type's
//! `c_alpha · fz0`; the vertical stiffness `4.3 · 2 fz0 / h` (h the sidewall with tread); the contact half length
//! at `fz0` from the pressure balance `fz0 / (2 w f p)`; the lateral carcass stiffness `Cα(fz0) / (1.5 R)`.
//!
//! The type's data hold at its `pressure_kpa`; [`Type::build_at`] moves them to another running pressure by MF 6.1's
//! pressure terms ([`crate::pressure`]), [`Type::build`] stays at the reference.

use crate::brush::{self, Calibration};
use crate::grip;
use crate::loose::{Levels, Loose};
use crate::pressure::Factors;
use crate::tread;
use crate::wheel::{rolling_pressure, BrushCompound, Vertical, ROLLING_RESISTANCE, ROLLING_SPEED, UNIT_CALIBRATION};
use serde::Deserialize;
use std::sync::OnceLock;

/// Rated-load exponent on the annulus volume (ETRTO's formula, `etrto-2015-malinverni-standardisation`; D).
pub const LOAD_EXPONENT: f64 = 0.8;
/// Vertical stiffness times sidewall height over the rated load (TNO's, Continental's and MF 6.1's example sets 4.2 to
/// 4.5; D). The rated load is `2 fz0`.
pub const VERTICAL_OVER_LOAD_PER_HEIGHT: f64 = 4.3;
/// The share of the contact pressure balance the patch's tread area takes, `f` in `a0 = fz0 / (2 w f p)`. The middle of
/// eleven measured road tyres' 0.67 to 0.95 (Pacejka Table 9.3, `tno-205-60r15`, `continental-225-50r18` among them): a
/// 205/60R15 has 0.060 m at 4 kN and 2.2 bar, where this makes it 0.065.
pub const PATCH_FILL: f64 = 0.8;
/// The lateral carcass relaxation length over the outer radius, `σ = 1.5 R` (0.48 m on the tarmac size). A guess: three
/// MF-Swift sets give 0.9 to 1.8 at the reference load, six summer tyres 0.25 to 0.42 m at 3 kN and 0.47 to 0.83 at 6
/// (`lboro-2024-utane-tyre-fingerprinting`, Fig. 7.52). Higuchi's 205/60R15 has 0.62 m at 4 kN and 0.5° of slip,
/// falling to 0.07 at 4° (Pacejka, Fig. 7.8). The one set that grows with speed, 0.021 m for each m/s (`vera-2022-sensors`,
/// eq. 6), is 0.41 m and 18 ms at every speed from 30 to 70 km/h, a delay its rig's filter would also give; the brush has none.
pub const SIGMA_OVER_RADIUS: f64 = 1.5;

/// The longitudinal over cornering slip stiffness at fz0: the mean of the MF and TMeasy sets' 1.62 and 1.15 (D),
/// inside a slick's measured Kx/Fz 29-36 at Cα/Fz 22.9 (the A2RL racer's). [`crate::wheel::default_compound`] alone
/// takes the stiffer `brush::HARD_KX_OVER_KY`.
pub const CX_OVER_CY: f64 = brush::KX_OVER_KY;

/// A tyre's stated size, m. `rim_radius` and `tread_width` fall back to the type's reference proportions; a stated
/// `vertical_stiffness` (N/m, at the working pressure) replaces the law's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub radius: f64,
    pub rim_radius: Option<f64>,
    pub tread_width: Option<f64>,
    pub vertical_stiffness: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Reference {
    pub width: f64,
    pub radius: f64,
    pub rim_radius: f64,
    /// Tread width over section width.
    pub tread_ratio: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BrushData {
    /// Cornering stiffness at `fz0` over `fz0`, per rad.
    pub c_alpha: f64,
    /// [`Calibration::slide_slip`].
    pub slide_slip: [f64; 2],
    /// [`Calibration::thin_film_loss`].
    pub thin_film_loss: f64,
}

/// The loose tyre's data: the peak friction over the reference load's ([`Type::grip`] has that), at each load as a share of
/// `fz0`.
#[derive(Clone, Debug, Deserialize)]
pub struct LooseData {
    pub c_alpha: f64,
    pub x: Vec<f64>,
    pub lateral: Vec<f64>,
    pub longitudinal: Vec<f64>,
}

/// A set of tyres, one of which a car runs whole: today's rally tyres, or the 1970s' and 80s'
/// (`data/tyres/SOURCES.md`, "The Classic set").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    #[default]
    Pro,
    Classic,
}

/// One tyre type of the catalogue.
#[derive(Clone, Debug, Deserialize)]
pub struct Type {
    pub name: String,
    #[serde(default)]
    pub set: Set,
    /// The game's tyre kinds this type takes in its set, its own first.
    pub kinds: Vec<u32>,
    pub reference: Reference,
    /// `fz0` at the reference size, N.
    pub reference_load: f64,
    /// Working pressure, kPa.
    pub pressure_kpa: f64,
    /// [`BrushCompound::rolling_over_free`].
    pub rolling_over_free: f64,
    /// Whether the tread carries studs.
    #[serde(default)]
    pub studded: bool,
    /// The grip on every ground.
    pub grip: grip::Table,
    pub brush: BrushData,
    #[serde(default)]
    pub loose: Option<LooseData>,
    /// The compound's working window and grip against tread temperature; none: the grip stays the type's whole
    /// (snow, data only).
    #[serde(default)]
    pub thermal: Option<tread::Data>,
}

/// A built tyre: the brush compound and the loose tyre (on soil) where the type has one.
#[derive(Clone, Debug)]
pub struct Built {
    /// Optional stage fill in gauge kPa, independent of the compound's calibration.
    pub start_kpa: Option<f64>,
    pub compound: BrushCompound,
    pub loose: Option<Loose>,
    /// The tyre's temperature parameters on this size (`None`: no temperature, the type's grip whole).
    pub thermal: Option<tread::Params>,
    /// The running pressure the tyre was built at, kPa: the stated one held to the catalogue's range, else the type's
    /// reference ([`Factors::pressure_kpa`]).
    pub pressure_kpa: f64,
    /// The type's reference pressure, kPa (where its data hold), and the tyre's rim radius, m: what a leak and the rim
    /// need ([`crate::flat`]).
    pub reference_kpa: f64,
    pub rim_radius: f64,
}

fn volume(width: f64, radius: f64, rim: f64) -> f64 {
    std::f64::consts::PI * width * (radius * radius - rim * rim)
}

impl Type {
    /// The type's reference size.
    pub fn reference_size(&self) -> Size {
        let r = &self.reference;
        Size {
            width: r.width,
            radius: r.radius,
            rim_radius: Some(r.rim_radius),
            tread_width: Some(r.width * r.tread_ratio),
            vertical_stiffness: None,
        }
    }

    /// The rim radius of `size`: stated, else the reference's sidewall-to-width proportion.
    fn rim(&self, size: &Size) -> f64 {
        size.rim_radius.filter(|r| *r > 0.0 && *r < size.radius).unwrap_or_else(|| {
            let r = &self.reference;
            size.radius - (r.radius - r.rim_radius) / r.width * size.width
        })
    }

    /// `fz0` at `size`, N: the size law's rated-load scaling of the reference load.
    pub fn fz0(&self, size: &Size) -> f64 {
        let r = &self.reference;
        let ratio = volume(size.width, size.radius, self.rim(size)) / volume(r.width, r.radius, r.rim_radius);
        self.reference_load * libm::pow(ratio, LOAD_EXPONENT)
    }

    /// The type on `size` at its reference pressure.
    pub fn build(&self, size: &Size) -> Built {
        self.build_at(size, None)
    }

    /// The type on `size` at the running pressure `pressure_kpa` (`None`: the type's reference, where every factor
    /// is exactly 1). The value moves the contact half length
    /// (`p0 / p`), the vertical stiffness (a stated `size.vertical_stiffness` is at the reference pressure and moves
    /// the same), the cornering and longitudinal slip stiffnesses and the lateral carcass stiffness (the peak frictions
    /// are held), each by [`crate::pressure::Factors`] (MF 6.1 example set). The
    /// pressure is held to ±50 % of the reference (no panic on any value; non-finite is the reference). The loose
    /// tyre (soil) takes the shared parts only, the vertical and the lateral carcass stiffness: its slip stiffnesses
    /// and levels stay, as no published pressure term is for a tyre on soil (MF 6.1 is a hard-road model).
    pub fn build_at(&self, size: &Size, pressure_kpa: Option<f64>) -> Built {
        let b = &self.brush;
        let f = Factors::at(self.pressure_kpa, pressure_kpa);
        let fz0 = self.fz0(size);
        let rim = self.rim(size);
        let tread = size.tread_width.filter(|w| *w > 0.0).unwrap_or(size.width * self.reference.tread_ratio);
        let cy0 = b.c_alpha * fz0;
        let reference = Calibration {
            fz0,
            cy0,
            cx0: CX_OVER_CY * cy0,
            slide_slip: b.slide_slip,
            thin_film_loss: b.thin_film_loss,
            ..UNIT_CALIBRATION
        };
        let calibration = Calibration { cy0: cy0 * f.cy, cx0: reference.cx0 * f.cx, ..reference };
        let height = (size.radius - rim).max(0.01);
        let stiffness =
            size.vertical_stiffness.filter(|k| *k > 0.0).unwrap_or(VERTICAL_OVER_LOAD_PER_HEIGHT * 2.0 * fz0 / height)
                * f.vertical;
        let compound = BrushCompound {
            calibration,
            carcass_y: cy0 / (SIGMA_OVER_RADIUS * size.radius) * f.carcass_y,
            half_length: fz0 / (2.0 * tread * PATCH_FILL * f.pressure_kpa * 1000.0),
            half_length_width: 0.0,
            rolling_resistance: ROLLING_RESISTANCE,
            rolling_speed: ROLLING_SPEED,
            rolling_pressure: rolling_pressure(self.pressure_kpa, f.pressure_kpa),
            dpi: f.dpi,
            vertical: Vertical::spring(stiffness),
            grip: self.grip,
            studded: self.studded,
            camber_mu: crate::camber::CAMBER_MU,
            rolling_over_free: self.rolling_over_free,
        };
        let loose = self.loose.as_ref().map(|l| {
            let cy0 = l.c_alpha * fz0;
            Loose {
                cal: Calibration {
                    cy0,
                    cx0: brush::KX_OVER_KY * cy0,
                    thin_film_loss: brush::THIN_FILM_LOSS,
                    ..reference
                },
                levels: Levels {
                    load: l.x.iter().map(|x| x * fz0).collect(),
                    lateral: l.lateral.clone(),
                    longitudinal: l.longitudinal.clone(),
                },
            }
        });
        let thermal = self.thermal.map(|d| tread::Params::new(d, size.radius, rim, tread));
        Built {
            start_kpa: None,
            compound,
            loose,
            thermal,
            pressure_kpa: f.pressure_kpa,
            reference_kpa: self.pressure_kpa,
            rim_radius: rim,
        }
    }
}

const FILES: [&str; 10] = [
    include_str!("../../../data/tyres/rally-tarmac-dry.json"),
    include_str!("../../../data/tyres/rally-tarmac-soft.json"),
    include_str!("../../../data/tyres/rally-tarmac-wet.json"),
    include_str!("../../../data/tyres/rally-gravel-hard.json"),
    include_str!("../../../data/tyres/rally-gravel-soft.json"),
    include_str!("../../../data/tyres/rally-snow.json"),
    include_str!("../../../data/tyres/classic-tarmac.json"),
    include_str!("../../../data/tyres/classic-wet.json"),
    include_str!("../../../data/tyres/classic-gravel.json"),
    include_str!("../../../data/tyres/classic-snow.json"),
];

/// Every type of the catalogue.
pub fn types() -> &'static [Type] {
    static TYPES: OnceLock<Vec<Type>> = OnceLock::new();
    TYPES.get_or_init(|| {
        FILES.iter().map(|t| serde_json::from_str(t).expect("data/tyres/*.json is built into the binary")).collect()
    })
}

/// The type named `name`.
pub fn by_name(name: &str) -> Option<&'static Type> {
    types().iter().find(|t| t.name == name)
}

/// The type the game's tyre kind runs in the Pro set ([`of`]).
pub fn for_kind(kind: u32) -> &'static Type {
    of(Set::Pro, kind)
}

/// The type `set` runs for the game's tyre kind: Pro 0 tarmac dry, 1 tarmac soft, 2 wet, 3 gravel hard, 4 and 5 gravel
/// soft, 6 snow; Classic has one compound a surface (0 and 1, 2, 3 to 5, 6). A kind past 6 takes the set's dry tarmac
/// tyre.
pub fn of(set: Set, kind: u32) -> &'static Type {
    let mut own = types().iter().filter(|t| t.set == set);
    own.clone().find(|t| t.kinds.contains(&kind)).or_else(|| own.next()).expect("every set has a type")
}

/// The kind of the tyre `set` runs for `kind`: the type's own first ([`of`]), so kinds that run one tyre are one choice.
pub fn own_kind(set: Set, kind: u32) -> u32 {
    of(set, kind).kinds[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_type_and_the_reference_size_keeps_the_reference_load() {
        for (set, kind) in [Set::Pro, Set::Classic].into_iter().flat_map(|set| (0..=6).map(move |kind| (set, kind))) {
            let t = of(set, kind);
            assert!(t.set == set && t.kinds.contains(&kind), "{kind}");
            let b = t.build(&t.reference_size());
            assert!((b.compound.calibration.fz0 - t.reference_load).abs() < 1e-9);
            assert!(b.loose.is_some(), "{}", t.name);
        }
        assert_eq!(for_kind(1).name, "rally-tarmac-soft");
        assert_eq!(for_kind(3).name, "rally-gravel-hard");
        assert_eq!(for_kind(5).name, "rally-gravel-soft");
        assert_eq!((0..=7).map(|kind| own_kind(Set::Pro, kind)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 4, 6, 0]);
        assert_eq!((0..=7).map(|kind| own_kind(Set::Classic, kind)).collect::<Vec<_>>(), [0, 0, 2, 3, 3, 3, 6, 0]);
    }

    #[test]
    fn a_bigger_tyre_has_a_higher_rated_load_stiffness_and_a_shorter_patch_at_its_own_load() {
        let t = for_kind(0);
        let (small, big) = (
            Size { width: 0.16, radius: 0.28, rim_radius: Some(0.19), tread_width: None, vertical_stiffness: None },
            Size { width: 0.25, radius: 0.31, rim_radius: Some(0.19), tread_width: None, vertical_stiffness: None },
        );
        let (a, b) = (t.build(&small), t.build(&big));
        assert!(b.compound.calibration.fz0 > 1.5 * a.compound.calibration.fz0);
        assert!(b.compound.calibration.cy0 > a.compound.calibration.cy0);
        assert!(b.compound.carcass_y > 0.0 && a.compound.half_length > 0.0);
        // A stated vertical stiffness replaces the law's.
        let stated = t.build(&Size { vertical_stiffness: Some(250_000.0), ..big });
        assert_eq!(stated.compound.vertical.stiffness, 250_000.0);
    }

    #[test]
    fn a_wet_tarmac_tyre_loses_less_with_speed_on_a_wet_road_than_a_dry_one() {
        let film = |name: &str, kmh: f64| brush::thin_film(1.0, kmh / 3.6, by_name(name).unwrap().brush.thin_film_loss);
        // The wet tyre over the dry one, on top of NGP's 1.076: España 2018's full wets over the others 1.10 (1.07-1.12)
        // at 98 km/h and 1.19 at 138 (5 apexes), nothing below 60 km/h.
        let gain = |kmh: f64| film("rally-tarmac-wet", kmh) / film("rally-tarmac-dry", kmh);
        assert_eq!(gain(50.0), 1.0);
        assert!((1.07..=1.12).contains(&(1.076 * gain(98.0))), "{}", 1.076 * gain(98.0));
        assert!((1.14..=1.20).contains(&(1.076 * gain(138.0))), "{}", 1.076 * gain(138.0));
        // The dry tyre's stops (`tarmac-wet-speed-loss`): the mean factor of a stop from 100 km/h over one from 80.
        let stop = |from: f64| (0..=1000).map(|i| film("rally-tarmac-dry", from * f64::from(i) / 1000.0)).sum::<f64>();
        assert!(stop(100.0) / stop(80.0) >= 0.97, "{}", stop(100.0) / stop(80.0));
    }

    #[test]
    fn every_type_but_snow_states_the_makers_window_and_builds_its_thermal_parameters() {
        for t in types() {
            let b = t.build(&t.reference_size());
            assert_eq!(b.thermal.is_some(), !t.kinds.contains(&6), "{}", t.name);
        }
        let window = |n: &str| by_name(n).unwrap().thermal.unwrap().window_c;
        assert_eq!(window("rally-tarmac-dry"), [50.0, 90.0]);
        assert_eq!(window("rally-tarmac-soft"), [20.0, 60.0]);
        assert_eq!(window("rally-gravel-soft"), [20.0, 60.0]);
        assert_eq!(window("rally-gravel-hard"), [50.0, 100.0]);
    }
}
