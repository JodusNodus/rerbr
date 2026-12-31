//! A tyre that loses its air and runs on its rim (ours, `notes/physical-damage.md` "Phase 4"). Pure state and rules the
//! brush ([`crate::wheel::Brush`]) carries once it is given a rim ([`crate::wheel::Brush::with_flat`]); a tyre without
//! one is the tyre as it was, bit for bit.
//!
//! **The rim.** The section height `h` is the outer radius less the rim's at the bead seat. The rim's edge stands
//! [`FLANGE`] above the seat, and the tyre's wall can be squeezed to a crushed layer between it and the ground (the
//! tread, the belt and the folded wall), [`CRUSHED_LAYER`]. Past that deflection `d_b = h - flange - layer` the crushed
//! layer takes the load as a spring of [`RIM_OVER_TYRE`] times the tyre's own vertical stiffness (G: a
//! confined rubber layer 20-25 mm thick under a flange line of about 0.1 m by 0.02 m at 20 MPa is 1.7 MN/m, 5 times a
//! rally tyre's 0.37 MN/m). The wheel goes on rolling the length of the tyre's belt, which hardly stretches: its rolling
//! radius falls by [`ROLLING_LOSS`] only, whatever its hub's height.
//!
//! **The pinch.** The energy stored in the crushed layer, `E = K_rim (d - d_b)^2 / 2`, against [`PINCH_ENERGY`]: the
//! 1950 in lb (220 J) DOT 139 sets as the least energy a passenger tyre's tread must take in the plunger test without
//! rupture (`gent-walter-2006` ch. 17, "plunger strength": 1950-5200 in lb, half the force times the travel; G for taking
//! the least, a rim-edge pinch of the wall is a harsher loading than the plunger's into the tread). The tyre reports
//! `E / PINCH_ENERGY` ([`crate::wheel::Tyre::pinch`]); the damage rules decide whether it cuts.
//!
//! **The leak.** Once cut, the gauge pressure falls exponentially from the whole tyre's, `p = p0 exp(-t / tau)`: a hole
//! smaller than the tyre's volume over its area chokes the flow while the gauge pressure is above 0.9 bar, and the mass
//! flow is then proportional to the pressure (isothermal). `tau` runs from [`LEAK_TAU_SLOW`] for a pinch just over the
//! limit to [`LEAK_TAU_FAST`] for a large cut (G: a slit of a few millimetres loses a tyre in tens of seconds, one of
//! centimetres in a few seconds: a pinch is a slow-to-medium leak).

use crate::loose::Loose;
use crate::pressure::{at_temperature, Factors};
use crate::wheel::{rolling_pressure, BrushCompound, Surface, Vertical};

/// The height of a rim's flange over its bead seat, m ("rims have a constant flange height of 17.5mm", `gent-walter-2006`
/// ch. 5).
pub const FLANGE: f64 = 0.0175;
/// The thickness of the crushed layer under the flange, m: a rallycross 225/640 D17 on a plate meets its rim at 57-62 mm
/// of its 104 mm section (`kth-2015-rallycross-jump-simulation` Fig. 3, read off the plot), which leaves 25-30 mm.
pub const CRUSHED_LAYER: f64 = 0.0275;
/// The rolling radius a tyre loses with all its air: 0.9 % for 46 % of the pressure, 260 to 140 kPa, a passenger car's
/// tyre ("The measurement of dynamic radii for passenger car tyre", fig. 3, IOP Conf. Ser. 252, 2017), carried on in a line.
pub const ROLLING_LOSS: f64 = 0.02;
/// The crushed layer's stiffness over the tyre's vertical stiffness. A guess: a rallycross tyre pressed onto its rim
/// adds 1.5 to 5 times its own over the first 1-2 mm, still rising (`kth-2015-rallycross-tyre-load-deflection`); the
/// 2 MN/m tyre sets carry by default is 6 to 10 times a road tyre's.
pub const RIM_OVER_TYRE: f64 = 5.0;
/// The crushed layer's energy at which the wall is cut, J: DOT 139's least plunger energy, 1950 in lb.
pub const PINCH_ENERGY: f64 = 220.0;
/// A pinch just over the limit leaks with this time constant, s, and a large one no faster than [`LEAK_TAU_FAST`]: the
/// time constant is `SLOW / (1 + GAIN x excess)` for `excess` the ratio over the limit less 1. Guesses: by choked
/// outflow from a tyre of about 31 l, 20 s is a hole of about 2.7 mm and 4 s one of 6 mm, the size past which Gent &
/// Walter (ch. 15) call the loss rapid.
pub const LEAK_TAU_SLOW: f64 = 20.0;
pub const LEAK_TAU_FAST: f64 = 4.0;
pub const LEAK_GAIN: f64 = 2.0;
/// A tyre carried into a stage already low keeps leaking at this time constant, s (the hole is still there).
pub const CARRIED_TAU: f64 = LEAK_TAU_SLOW;
/// The rim's sliding friction on a surface by NGP's material class (0 the fallback material, 1 gravel, 2 tarmac, 3 snow,
/// 4 rock, 5 ice) and, last, grass and other soil under class 5, and the share of it a wet surface takes
/// ([`RIM_WET_LOSS`]). Guesses, no metal rim is measured: cars on their roof slide at 0.3-0.4 on hard roads, 0.5-0.7
/// on gravel and 0.5 on dry grass, bare sheet at 0.4 on asphalt and 0.2 on dirt (`warner-1983-sae830612`).
pub const RIM_FRICTION: [f64; 7] = [0.5, 0.45, 0.55, 0.25, 0.5, 0.08, 0.4];
pub const RIM_WET_LOSS: f64 = 0.3;
/// The rim's friction is the Coulomb law smoothed below this slip speed, m/s (the solver's setting).
pub const RIM_SLIP_SMOOTHING: f64 = 0.3;
/// The shortest section height taken, m (the solver's setting).
const MIN_SECTION: f64 = 0.01;

/// The pressure state of a tyre that can lose air, and its rim.
#[derive(Clone, Debug)]
pub struct Flat {
    /// The rim's radius, m.
    pub rim_radius: f64,
    /// Catalogue reference and the compound's calibration pressure in kPa.
    /// The air charge can vary without changing the stiffness of the crushed layer.
    pub reference_kpa: f64,
    pub built_kpa: f64,
    /// Intact pressure at the current gas temperature and remaining pressure on the
    /// setup's scale, kPa. Cooling alone must never register as damage or change a leak's progress.
    whole_kpa: f64,
    remaining_kpa: f64,
    /// The leak's time constant, s; 0 where the tyre does not leak.
    pub tau: f64,
    /// The tyre's vertical stiffness at its built pressure, N/m (the crushed layer's is a multiple of it).
    pub k_ref: f64,
    /// The compound as built, kept when the pressure first moves, and the loose tyre's slip stiffnesses with it.
    base: Option<(BrushCompound, Option<(f64, f64)>)>,
}

impl Flat {
    pub fn new(rim_radius: f64, reference_kpa: f64, built_kpa: f64, k_ref: f64) -> Flat {
        Flat {
            rim_radius,
            reference_kpa,
            built_kpa,
            whole_kpa: built_kpa,
            remaining_kpa: built_kpa,
            tau: 0.0,
            k_ref,
            base: None,
        }
    }

    /// The pressure now, kPa.
    pub fn kpa(&self) -> f64 {
        if self.whole_kpa == self.built_kpa {
            self.remaining_kpa
        } else {
            self.whole_kpa * (self.remaining_kpa / self.built_kpa)
        }
    }

    /// The pressure at `gas` K of a charge measured as `kpa` gauge at `measured_at` K.
    /// Preserve the original pressure scale for both the spring and any leak.
    pub fn warm(&mut self, kpa: f64, measured_at: f64, gas: f64) -> bool {
        self.fill(at_temperature(kpa, measured_at, gas))
    }

    /// Change the intact tyre's pressure without altering how much air a leak lost.
    pub(crate) fn fill(&mut self, kpa: f64) -> bool {
        let was = self.whole_kpa;
        if self.built_kpa > 0.0 {
            self.whole_kpa = kpa.max(0.0);
        }
        self.whole_kpa != was
    }

    fn section(&self, radius: f64) -> f64 {
        (radius - self.rim_radius).max(MIN_SECTION)
    }

    /// The deflection at which the rim's edge takes the load, m.
    pub fn bottom(&self, radius: f64) -> f64 {
        (self.section(radius) - FLANGE - CRUSHED_LAYER).max(MIN_SECTION)
    }

    pub fn rim_stiffness(&self) -> f64 {
        RIM_OVER_TYRE * self.k_ref
    }

    /// How far the crushed layer is squeezed at `deflection`, m.
    pub fn crush(&self, deflection: f64, radius: f64) -> f64 {
        (deflection - self.bottom(radius)).max(0.0)
    }

    /// The crushed layer's force at `deflection`, N.
    pub fn rim_force(&self, deflection: f64, radius: f64) -> f64 {
        self.rim_stiffness() * self.crush(deflection, radius)
    }

    /// The energy in the crushed layer over the pinch limit, the layer's stored energy held to the `energy` (J) the wheel
    /// brings to it: a layer squeezed by the ground's jump takes no more than the wheel's motion gives.
    pub fn pinch(&self, deflection: f64, radius: f64, energy: f64) -> f64 {
        let crush = self.crush(deflection, radius);
        (0.5 * self.rim_stiffness() * crush * crush).min(energy.max(0.0)) / PINCH_ENERGY
    }

    /// The share of the pressure lost, 0 whole to 1 flat.
    pub fn deflation(&self) -> f64 {
        if self.built_kpa > 0.0 {
            (1.0 - self.remaining_kpa / self.built_kpa).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The share of the whole tyre's rolling radius left.
    pub fn rolling_share(&self) -> f64 {
        1.0 - ROLLING_LOSS * self.deflation()
    }

    /// Start a leak of time constant `tau` s (no effect on a tyre that already leaks).
    pub fn leak(&mut self, tau: f64) {
        if self.tau == 0.0 && tau > 0.0 {
            self.tau = tau;
        }
    }

    /// The pressure after `dt` s of the leak; true when it moved.
    pub fn tick(&mut self, dt: f64) -> bool {
        if self.tau <= 0.0 || self.remaining_kpa <= 0.0 {
            return false;
        }
        self.remaining_kpa *= libm::exp(-dt / self.tau);
        if self.remaining_kpa < 1e-3 * self.built_kpa {
            self.remaining_kpa = 0.0;
        }
        true
    }

    /// The tyre carried at `deflation` (0 to 1): the pressure that much lower, leaking on while it is lower.
    pub fn set_deflation(&mut self, deflation: f64) {
        let d = if deflation.is_finite() { deflation.clamp(0.0, 1.0) } else { 0.0 };
        self.remaining_kpa = self.built_kpa * (1.0 - d);
        self.tau = if d > 0.0 { CARRIED_TAU } else { 0.0 };
    }

    /// The compound at the pressure now, from the one built: the vertical stiffness, the slip stiffnesses, the lateral
    /// carcass stiffness and the patch's half length, each by the ratio of [`Factors::flat`] now to the built
    /// pressure's. The loose tyre's slip stiffnesses follow a leak only (G: no published term is for soil, the same
    /// carcass argument), as they stay at a setup's pressure ([`crate::catalogue::Type::build_at`]).
    pub fn compound_now(&mut self, now: &BrushCompound, loose: Option<&Loose>) -> (BrushCompound, Option<(f64, f64)>) {
        let kpa = self.kpa();
        let (base, base_loose) = self.base.get_or_insert_with(|| (*now, loose.map(|l| (l.cal.cy0, l.cal.cx0))));
        let (was, is) = (Factors::flat(self.reference_kpa, self.built_kpa), Factors::flat(self.reference_kpa, kpa));
        let mut c = *base;
        c.calibration.cy0 = base.calibration.cy0 * is.cy / was.cy;
        c.calibration.cx0 = base.calibration.cx0 * is.cx / was.cx;
        c.carcass_y = base.carcass_y * is.carcass_y / was.carcass_y;
        c.half_length = base.half_length * was.pressure_kpa / is.pressure_kpa;
        c.dpi = is.dpi;
        c.rolling_pressure = rolling_pressure(self.reference_kpa, kpa);
        c.vertical.stiffness = base.vertical.stiffness * is.vertical / was.vertical;
        let loose = if self.whole_kpa != self.built_kpa && self.remaining_kpa == self.built_kpa {
            *base_loose
        } else {
            base_loose.map(|(cy, cx)| {
                let whole = if self.whole_kpa == self.built_kpa {
                    was
                } else {
                    Factors::flat(self.reference_kpa, self.whole_kpa)
                };
                (cy * is.cy / whole.cy, cx * is.cx / whole.cx)
            })
        };
        (c, loose)
    }

    /// The vertical stiffness is set by the car (a spec states one), at the pressure the tyre was built at.
    pub fn set_spring(&mut self, stiffness: f64) {
        self.k_ref = stiffness;
        if let Some((compound, _)) = self.base.as_mut() {
            compound.vertical = Vertical::spring(stiffness);
        }
    }
}

/// The leak's time constant for a pinch at `ratio` times the limit.
pub fn leak_time_constant(ratio: f64) -> f64 {
    let excess = if ratio.is_finite() { (ratio - 1.0).max(0.0) } else { 0.0 };
    (LEAK_TAU_SLOW / (1.0 + LEAK_GAIN * excess)).max(LEAK_TAU_FAST)
}

/// The rim's friction on `surface`: [`RIM_FRICTION`] by the two classes' blend, less the wet loss.
pub fn rim_friction(surface: &Surface) -> f64 {
    let of = |k: usize| {
        let class = surface.class[k];
        if class == crate::loose::ICE_CLASS && surface.is_soil(k) {
            RIM_FRICTION[6]
        } else {
            RIM_FRICTION.get(class as usize).filter(|_| class <= 5).copied().unwrap_or(RIM_FRICTION[0])
        }
    };
    surface.mean(|k| of(k) * (1.0 - RIM_WET_LOSS * f64::from(surface.wetness[k])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Flat {
        // A 235/40R18-like tyre: outer radius 0.3226, rim 0.2286, 366 kN/m at 220 kPa.
        Flat::new(0.2286, 220.0, 220.0, 366_000.0)
    }

    #[test]
    fn the_rim_meets_the_ground_where_a_measured_one_does_and_the_pinch_grows_with_the_crush() {
        let f = flat();
        let radius = 0.3226;
        // The rallycross 225/640 D17 on a plate: 57-62 mm.
        let bottom = Flat::new(0.2159, 160.0, 160.0, 270_000.0).bottom(0.320);
        assert!((0.057..0.062).contains(&bottom), "{bottom}");
        assert_eq!((f.rim_force(0.045, radius), f.pinch(0.045, radius, f64::INFINITY)), (0.0, 0.0));
        let (a, b) = (
            f.pinch(f.bottom(radius) + 0.01, radius, f64::INFINITY),
            f.pinch(f.bottom(radius) + 0.02, radius, f64::INFINITY),
        );
        assert!(a > 0.0 && (b / a - 4.0).abs() < 1e-9, "{a} {b}");
        // 220 J at 15.5 mm of crush: the limit.
        let at_limit = f.bottom(radius) + (2.0 * PINCH_ENERGY / f.rim_stiffness()).sqrt();
        assert!((f.pinch(at_limit, radius, f64::INFINITY) - 1.0).abs() < 1e-9);
        // A layer deeper than the wheel's own energy gives (the ground's jump, not the wheel's motion) is held to it.
        assert!((f.pinch(at_limit + 0.1, radius, 110.0) - 0.5).abs() < 1e-9);
        assert_eq!(f.pinch(at_limit + 0.1, radius, 0.0), 0.0);
    }

    #[test]
    fn the_leak_is_exponential_and_a_bigger_pinch_leaks_faster() {
        let mut f = flat();
        f.leak(leak_time_constant(1.0));
        assert_eq!(f.tau, LEAK_TAU_SLOW);
        for _ in 0..2000 {
            f.tick(0.01);
        }
        assert!((f.kpa() - 220.0 * (-1.0f64).exp()).abs() < 1e-6, "{}", f.kpa());
        assert!(leak_time_constant(2.0) < leak_time_constant(1.2) && leak_time_constant(100.0) == LEAK_TAU_FAST);
        assert!(f.deflation() > 0.6 && f.rolling_share() < 1.0);
        let mut flat = flat();
        flat.set_deflation(1.0);
        assert_eq!(flat.rolling_share(), 1.0 - ROLLING_LOSS);
    }

    #[test]
    fn reheating_keeps_a_leaks_progress_and_cannot_reinflate_a_flat() {
        let mut hot = flat();
        hot.leak(leak_time_constant(1.5));
        let mut cold = hot.clone();
        cold.warm(hot.built_kpa, 348.15, 283.15);
        for _ in 0..100 {
            hot.tick(0.01);
            cold.tick(0.01);
        }
        assert!(cold.kpa() < hot.kpa());
        assert_eq!(cold.deflation(), hot.deflation());
        cold.warm(hot.built_kpa, 348.15, 348.15);
        assert_eq!(cold.kpa(), hot.kpa());
        cold.set_deflation(1.0);
        cold.warm(hot.built_kpa, 348.15, 383.15);
        assert_eq!(cold.kpa(), 0.0);
    }

    #[test]
    fn a_rim_grips_least_on_ice_and_less_wet() {
        let surface = |class, wetness| Surface { class: [class; 2], wetness: [wetness; 2], ..Surface::default() };
        assert!(rim_friction(&surface(2, 0.0)) > rim_friction(&surface(1, 0.0)));
        assert!(rim_friction(&surface(5, 0.0)) < 0.1);
        assert!(rim_friction(&surface(2, 1.0)) < rim_friction(&surface(2, 0.0)));
        assert_eq!(rim_friction(&surface(99, 0.0)), RIM_FRICTION[0]);
    }
}
