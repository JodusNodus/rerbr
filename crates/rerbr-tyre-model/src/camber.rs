//! The catalogue tyre's peak friction against its inclination to the road (ours, `notes/tyre-catalogue.md`): MF 6.1's
//! camber terms on the peak frictions, `μ_y ∝ 1 - PDY3 γ²` and `μ_x ∝ 1 - PDX3 γ²`, γ in rad
//! ([`crate::brush::camber_mu_factor`]).
//!
//! The set is the MF 6.1 example (`mf61-example/source.tir` in the local library, 255/55R20), the one of the three
//! published MF 6.1 sets with a camber term: TNO 205/60R15 and Continental 225/50R18 state both 0. The MF 5.2 example
//! (`mf52-example`, a truck tyre) states -7.088 and -8.768 in the book's older form `1 + P γ²` (Pacejka, Tyre and
//! Vehicle Dynamics, eq. 4.E23, opposite in sign to 6.1's): a loss of 1.9 % and 2.4 % at 3 deg, three to nine times
//! the 6.1 example's 0.7 % and 0.26 %. The 6.1 car tyre's is taken, the middle of what the car sets state (0, 0.7 %)
//! and the truck's; the tyre's inclination costs a little peak grip either way, so the best static camber keeps the
//! loaded tyre upright under roll (G: one set).

/// MF 6.1 example, `PDY3`: the lateral peak friction's variation with camber squared. -0.7 % at 3 deg; Avon's and
/// Hoosier's slicks state 3.4-3.8.
pub const PDY3: f64 = 2.4957;
/// MF 6.1 example, `PDX3`: the longitudinal peak friction's. -0.26 % at 3 deg.
pub const PDX3: f64 = 0.94173;
/// The compound's `camber_mu`: `[PDY3, PDX3]`.
pub const CAMBER_MU: [f64; 2] = [PDY3, PDX3];
