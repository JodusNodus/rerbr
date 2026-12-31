//! One wheel's tyre behind a car-neutral interface: what a car asks of a tyre model and what it gets back,
//! in the car's own signs (the ones `rerbr-car-physics` stepped its slice-1 brush with). The tyre is not
//! part of the car (user decision 2026-12-11, `notes/physical-car.md` decision 2): a car fits a wheel of a
//! stated size, the run picks the tyre model and compound, and every car runs on any of them. Only our models
//! implement it (the brush here, [`Brush`]; NGP's tyre stays in NGP's own physics); no model's internals
//! shape these inputs.
//!
//! Signs: `v_forward`/`v_left` are the contact point's velocities along the wheel's rolling and left
//! directions (m/s), `spin` positive rolling forward (rad/s), `load` the normal force (N, 0 airborne),
//! `radius` the fitted wheel's unloaded outer radius (m) and `width` its tread width (m). `camber_sin` is
//! the sine of the wheel's inclination to the ground, positive with the top leaning to the wheel's left (its
//! camber thrust is then leftward; the car signs it per side). Forces back are
//! on the car: `forward` along the rolling direction (positive driving), `left` along the wheel's left,
//! `moment_up` about the ground normal through the contact (positive leftward, counter-clockwise from
//! above); `long_slip`/`lat_slip` are the theoretical slips (positive driving / sliding left) the car's
//! reads report. `rolling_moment` is the rolling resistance's moment on the wheel about its spin axis
//! (positive in the spin direction, so negative while rolling forward): it is a moment on the wheel, not
//! a force on the car — the car applies it to the wheel's spin, and the slip it builds is what drags the
//! car (NGP's own form, `notes/tyre-evidence.md` "Rolling resistance"); its coefficient is the compound's for
//! the material class under the wheel ([`ROLLING_RESISTANCE`]). `loaded_radius` is the hub's height
//! over the ground under the load: the tyre's deflection
//! under load is the tyre model's, not the car's, so the car places the hub by it while the slips above
//! take the radius the tyre rolls on ([`ROLLING_OVER_FREE`]).

use crate::bore;
use crate::brush::{self, Calibration, EvalInput, TransState};
use crate::flat;
use crate::grip::{Grip, Ground, Table};
use crate::loose::{self, Loose, Soil};
use crate::pressure;
use crate::tread;

/// Rolling resistance coefficient per material class (NGP's class indices: 0 the fallback material, 1 gravel, 2
/// tarmac, 3 snow, 4 rock, 5 ice on a hard surface), and at [`GRASS`] grass (class 5 on soil, told from ice by
/// the soil depth), for [`Force::rolling_moment`]. Tarmac 0.0095: a soft rally tread, the EU label's class D
/// (0.0091-0.0105, a Yokohama A052 semi-slick; rally tyres are exempt from labelling; `eu-2020-740-tyre-labelling-regulation`,
/// `mytyres-yokohama-a052-eu-label`), where class A's 0.0065 bound is a road tyre's; measured passenger tyres on
/// smooth asphalt 0.0105 (`jansson-2022-kth-rolling-resistance-literature`). Gravel 0.018: CRREL's instrumented
/// vehicle coasting on rally gravel roads, free rolling, MPG's normal surface of 0.64 cm pea stone on recycled asphalt
/// (Buck, Coutermarsh & Shoop, ERDC/CRREL TR-10-11, 2010, p. 6; Team O'Neil's dry road 0.016; car tyres on rolled
/// gravel 0.02, Bosch Automotive Handbook 4th ed. via Wong Table 1.1). Snow 0.015, a guess inside the packed-snow
/// band 0.010-0.030: the hard surface's plus a compaction share (+0.002-0.015 on compact snow, Fenre & Klein-Paste
/// 2019 via KTH 2022; hard-packed snow near the hard surface's, VTI 971A; a trailing tyre in a packed rut 0.017 of
/// snow resistance alone, CRREL 95-7). Rock 0.02: blocks, cobbles and setts have HDM-4's surface factor 2, paved roads
/// 0.5 + 0.1 IRI (`bennett-greenwood-2003-hdm4-road-user-effects`; low confidence). Grass 0.05: low-pressure tyres on
/// 10-20 cm grass 0.05-0.07 at 10-18 m/s (`pytka-2019-grass-airfield-rolling-resistance`; low). The fallback material
/// and ice take tarmac's, a guess: VTI 748A's model with no texture term stays near the hard surface's and CRREL's has
/// one figure for main roads and ice (`richmond-1995-crrel`), but old road tyres on ice at 8 km/h measured 0.018-0.041
/// (`crrel-1983-ice-allseason`).
/// `notes/tyre-evidence.md` "Rolling resistance".
pub const ROLLING_RESISTANCE: [f32; 7] = [0.0095, 0.018, 0.0095, 0.015, 0.02, 0.0095, 0.05];

/// The speed term of the rolling resistance per material class, per (m/s)²: `f = f0 + f2 v²` (the form of SAE J2452's
/// and Bosch's fits). Hard surfaces (tarmac, the fallback, ice) take Bosch's radial car tyre fit on smooth road at rated
/// load and pressure, `f = 0.0136 + 0.40e-7 V²` with V in km/h up to 150 (Wong, Theory of Ground Vehicles, eq. 1.1,
/// Fig. 1.3; in the library): 0.40e-7 × 3.6² = 5.184e-7 per (m/s)², +0.0013 at 50 m/s (a bias-ply tyre's fit,
/// 0.19e-6 per (km/h)², would give +0.0062). Grade G for that figure, and above 150 km/h an extrapolation. Gravel, snow, rock
/// and grass: no source for a speed term, 0 (their coefficient is measured at 10-17 m/s).
pub const ROLLING_SPEED: [f32; 7] = [5.184e-7, 0.0, 5.184e-7, 0.0, 0.0, 5.184e-7, 0.0];

/// [`pressure::rolling_added`] to the tyre's own coefficient, tarmac's. A soft tyre sinks less into soil, so there too
/// the air changes the tyre's own share alone.
pub fn rolling_pressure(reference_kpa: f64, kpa: f64) -> f32 {
    pressure::rolling_added(f64::from(ROLLING_RESISTANCE[brush::TARMAC_CLASS as usize]), reference_kpa, kpa) as f32
}

/// The speed, m/s, the rolling resistance is whole from; under it it fades to 0 at rest, so a stopped car is held by it
/// to within a creep of a few cm/s (the solver's setting).
const ROLLING_KNEE: f32 = 0.1;

/// The radius a tyre rolls on over its unloaded one where its type states none ([`BrushCompound::rolling_over_free`]):
/// ETRTO's rolling circumference of a radial car tyre at 60 km/h, 3.05 of the design diameter (Standards Manual 2005)
/// against π.
pub const ROLLING_OVER_FREE: f64 = 3.05 / std::f64::consts::PI;

/// The index of grass in the per-class tables: NGP's class 5 on soil (on a hard surface the class is ice).
pub const GRASS: usize = 6;

/// The surface under the wheel as the world gives it: two materials, each with its class, friction (wetness included),
/// wetness and soil depth, and how much of the contact each has. Decision 3 (`notes/physical-car.md`): the world gives
/// the class; each compound gives its friction for the class.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surface {
    /// The materials' classes (the first whole at blend 0).
    pub class: [u32; 2],
    /// Blend from the first material to the second, 0 to 1.
    pub blend: f32,
    /// The world's static friction on each material.
    pub friction: [f32; 2],
    /// Each material's wetness, 0 dry to 1 wet.
    pub wetness: [f32; 2],
    /// Each material's soil depth, m (0 on hard ground).
    pub soil_depth: [f32; 2],
    /// The water standing above the road texture's tops at the hit, m, where the world's water map knows it
    /// (`rerbr_water`); `None` takes the wetness's uniform film.
    pub water_depth: Option<f32>,
    /// What the material's own depth costs a rolling wheel past its class's coefficient, per newton of load
    /// (a snowbank's; 0 on a road).
    pub resistance: f32,
}

impl Surface {
    /// Whether the material `k` is soil here.
    pub fn is_soil(&self, k: usize) -> bool {
        self.soil_depth[k] > 0.0
    }

    /// The mean of what each material `k` has over the contact.
    pub(crate) fn mean(&self, of: impl Fn(usize) -> f64) -> f64 {
        let b = f64::from(self.blend.clamp(0.0, 1.0));
        of(0) * (1.0 - b) + of(1) * b
    }

    /// The share of the contact on hard ground: whole without soil.
    pub fn hard_share(&self) -> f64 {
        self.mean(|k| if self.is_soil(k) { 0.0 } else { 1.0 })
    }
}

/// One step's inputs to a tyre: the car's own quantities at one wheel.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// The step, s.
    pub dt: f32,
    /// Normal load, N.
    pub load: f32,
    /// Contact-point velocity along the rolling and left directions, m/s.
    pub v_forward: f32,
    pub v_left: f32,
    /// Wheel spin, rad/s, positive rolling forward.
    pub spin: f32,
    /// The fitted wheel's unloaded outer radius, m, and tread width, m.
    pub radius: f32,
    pub width: f32,
    /// Sine of the wheel's inclination, positive with the top leaning to the wheel's left.
    pub camber_sin: f32,
    /// The wheel's turn about the ground's normal, rad/s, positive leftward.
    pub turn: f32,
    /// The surface under the wheel.
    pub surface: Surface,
}

/// One step's answer from a tyre, in the car's signs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Force {
    /// Longitudinal force on the car along the rolling direction, N (positive driving).
    pub forward: f32,
    /// Lateral force on the car along the wheel's left, N (positive leftward).
    pub left: f32,
    /// Aligning moment about the ground normal through the contact, with the patch's own against being twisted
    /// ([`crate::bore`]), N·m (positive leftward).
    pub moment_up: f32,
    /// Rolling-resistance moment on the wheel about its spin axis, N·m (positive in the spin direction,
    /// so it opposes a forward roll): `-coefficient × load × radius`, smoothed to zero at standstill.
    /// The car adds it to the wheel's spin torque; it is not part of `forward`.
    pub rolling_moment: f32,
    /// Standing water's and a snowbank's push on the tyre's front along the rolling direction, N (negative rolling
    /// forward). It acts on the car at the wheel's centre: pressure on a round tyre turns no wheel, so it is no part of
    /// `forward` nor of the spin, and a braked, locked or planing wheel drags as a rolling one.
    pub front_drag: f32,
    /// Theoretical longitudinal slip (positive driving) and lateral slip (positive sliding left).
    pub long_slip: f32,
    pub lat_slip: f32,
    /// How far the patch slides: the brush's combined slip psi (0 gripping, 1 the whole patch sliding, which is
    /// also where the force peaks for a pure slip). What a sound hears of a tyre losing grip.
    pub slide: f32,
    /// The hub's height over the ground under this load, m: the unloaded radius less the deflection.
    pub loaded_radius: f32,
    /// A state of the tyre stopped being a finite number in this step and was put back: a bug, which the car counts.
    pub lost: bool,
}

/// One wheel's tyre model: stepped with the car's inputs, answering with the contact forces. A wheel off
/// the ground is stepped through [`Tyre::airborne`]; [`Tyre::reset`] clears any deflection the model holds
/// (a placement, or a wheel that left the ground).
pub trait Tyre {
    fn reset(&mut self);
    fn contact(&mut self, x: &Input) -> Force;
    /// One step of `dt` s with the wheel off the ground at `spin` (rad/s, positive rolling forward) on a
    /// wheel of unloaded outer `radius` (m): no contact force, and whatever the model holds off the ground
    /// (a thermal state cools in the air at the wheel's own speed) goes on stepping rather than freezing
    /// until touchdown. The default lets the held deflection go, as [`Tyre::reset`] does.
    fn airborne(&mut self, _dt: f32, _spin: f32, _radius: f32) {
        self.reset();
    }
    /// The hub's height over the ground under `load` (N) at the unloaded outer `radius` (m): the tyre's
    /// deflection under load, asked before the step so the car can place the hub by it while solving the
    /// corner's travel for that load (the two agree to the iteration's accuracy; [`Force::loaded_radius`]
    /// reports the same figure at the stepped load). The default is no deflection.
    fn loaded_radius(&self, _load: f32, radius: f32) -> f32 {
        radius
    }
    /// The tyre's vertical force (N) at `deflection` (m) of the unloaded outer `radius`: the inverse of
    /// [`Tyre::loaded_radius`]. The default is a linear spring of 200 kN/m (a stand-in for a tyre with no vertical curve).
    fn vertical_force(&self, deflection: f32, _radius: f32) -> f32 {
        200_000.0 * deflection.max(0.0)
    }
    /// Makes the tyre's vertical behaviour a plain linear spring of `stiffness` N/m (the spec's stated rate,
    /// the whole tyre's at the calibration pressure). The default keeps the tyre's own curve.
    fn set_vertical_spring(&mut self, _stiffness: f64) {}
    /// The tread's temperatures and the grip factor they give, for presentation (none: the tyre has no temperature).
    fn tread_report(&self) -> Option<tread::Report> {
        None
    }
    /// The heat (W) the wheel's brake disc radiates onto the rim in this step, for the tyre's carcass (none: ignored).
    fn rim_heat(&mut self, _watts: f64) {}
    /// A new tyre on the wheel: the temperatures at a stage start and no wear (a restart, or a service; none: ignored).
    fn renew(&mut self) {}
    /// The tyre's pressure now, Pa, where it was built at one (telemetry; none: not stated).
    fn pressure(&self) -> Option<f64> {
        None
    }
    /// Advance the tyre's air by `dt` seconds. A leak lowers pressure and the gas
    /// can warm or cool with the carcass.
    fn tick(&mut self, _dt: f32) {}
    /// The tyre's wall squeezed against its rim at `deflection` (m) of the unloaded outer `radius`: the energy in the
    /// crushed layer over the limit that cuts it ([`crate::flat`]; 1 cuts), held to the `energy` (J) the wheel brings to it.
    /// 0 for a tyre with no rim.
    fn pinch(&self, _deflection: f32, _radius: f32, _energy: f32) -> f32 {
        0.0
    }
    /// The force the rim's edge carries through the crushed layer at `deflection` (m) of the unloaded outer `radius`, N:
    /// the part of the vertical force the tyre's air does not take. 0 for a whole tyre and for a tyre with no rim.
    fn rim_force(&self, _deflection: f32, _radius: f32) -> f32 {
        0.0
    }
    /// Cut the tyre by a pinch of `ratio` times the limit: it leaks from here on, faster for a bigger pinch.
    fn puncture(&mut self, _ratio: f32) {}
    /// The share of the tyre's pressure lost, 0 whole to 1 flat.
    fn deflation(&self) -> f32 {
        0.0
    }
    /// The tyre carried at `deflation`, leaking on while it is above 0 (a stage that starts on a low tyre).
    fn set_deflation(&mut self, _deflation: f32) {}

    /// Whether the tyre is leaking (cut, or carried in low): a cut tyre is not cut again.
    fn leaking(&self) -> bool {
        false
    }
    /// The radius the wheel rolls on, m, at the unloaded outer `radius` (its speed over its spin, free rolling).
    fn rolling_radius(&self, radius: f32) -> f32 {
        radius
    }
}

/// The tyre's vertical behaviour, a spring: how far it deflects under a load, for [`Force::loaded_radius`].
#[derive(Clone, Copy, Debug)]
pub struct Vertical {
    /// Vertical stiffness, N/m.
    pub stiffness: f64,
}

impl Vertical {
    /// A spring of `stiffness` N/m: the deflection is `load / stiffness`.
    pub fn spring(stiffness: f64) -> Vertical {
        Vertical { stiffness }
    }
}

/// The tyre's vertical force at penetration `pen` (m): the inverse of [`penetration`]. Zero at or under zero
/// penetration.
pub fn vertical_force(pen: f64, v: &Vertical) -> f64 {
    if pen.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return 0.0;
    }
    pen * v.stiffness.max(0.0)
}

/// The tyre's penetration under `load` (N) at the outer radius `outer` (m): how far the hub sits below the
/// unloaded radius. Always within `[0, outer / 2]`.
pub fn penetration(load: f64, outer: f64, v: &Vertical) -> f64 {
    if load.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        || outer.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        return 0.0;
    }
    if v.stiffness > 0.0 {
        (load / v.stiffness).min(outer * 0.5)
    } else {
        0.0
    }
}

/// The hub's height over the ground under `load` at the outer radius `outer`: `outer` less the penetration.
pub fn loaded_radius(outer: f64, load: f64, v: &Vertical) -> f64 {
    outer - penetration(load, outer, v)
}

/// A brush compound: everything the brush needs that is the tyre's, not the car's — the brush calibration
/// ([`brush::Calibration`], its friction levels left to the grip table), the carcass stiffness its force
/// dynamics relax over, the contact half-length at the calibration load, the rolling resistance
/// coefficient, the vertical behaviour, and the compound's grip on every ground (decision 3: the world gives the
/// class and the material's friction, the compound its friction for the class).
#[derive(Clone, Copy, Debug)]
pub struct BrushCompound {
    pub calibration: Calibration,
    /// Lateral carcass stiffness, N/m, for the brush's relaxation length.
    pub carcass_y: f64,
    /// Contact half-length at the calibration load, m, at the 0.20 m reference tread width.
    pub half_length: f64,
    /// The tread width (m) `half_length` is for, which the tyre's input width scales it from (the wrong way round:
    /// a wider patch is shorter at a load); 0 where `half_length` already is the fitted tyre's (the catalogue's).
    pub half_length_width: f64,
    /// Rolling resistance coefficient per material class (the brush has none at zero slip): the resisting
    /// moment is `coefficient × load × radius`, opposing the spin, so a free-rolling wheel costs the car about
    /// this share of its load as a drag force ([`BrushCompound::rolling_coefficient`]).
    pub rolling_resistance: [f32; 7],
    /// The rolling resistance's speed term per material class, per (m/s)² of the wheel's rim speed, added to the
    /// coefficient as `term × v²` ([`ROLLING_SPEED`]).
    pub rolling_speed: [f32; 7],
    /// What the pressure adds to the tyre's own rolling resistance ([`rolling_pressure`]).
    pub rolling_pressure: f32,
    /// The running pressure against the one the data hold at ([`pressure::Factors::dpi`]).
    pub dpi: f64,
    /// Vertical behaviour under load.
    pub vertical: Vertical,
    /// The grip on every ground.
    pub grip: Table,
    /// Whether the tread carries studs ([`Table::on`]).
    pub studded: bool,
    /// The peak frictions' camber terms, `[PDY3, PDX3]` of MF 6.1's `1 - P γ²` ([`brush::camber_mu_factor`]); 0 for
    /// none (NGP's tyre, the default compound). The brush only: the loose tyre (soil) keeps its levels.
    pub camber_mu: [f64; 2],
    /// The radius the tyre rolls on over its unloaded one, whole.
    pub rolling_over_free: f64,
}

impl BrushCompound {
    /// The grip on the material `k` of `surface`.
    pub fn grip_on(&self, surface: &Surface, k: usize) -> Grip {
        let ground = Ground::of(surface.class[k], surface.is_soil(k));
        let [friction, depth, wetness] =
            [surface.friction[k], surface.soil_depth[k], surface.wetness[k]].map(f64::from);
        self.grip.on(ground, friction, depth, wetness, self.studded)
    }

    /// The rolling resistance coefficient over a hit's two classes, blended (grass for class 5 on soil, tarmac's past
    /// the classes).
    pub fn rolling_coefficient(&self, surface: &Surface, speed: f32) -> f32 {
        let of = |k: usize| {
            let class = surface.class[k];
            let index = if class == loose::ICE_CLASS && surface.is_soil(k) {
                GRASS
            } else if (class as usize) < GRASS {
                class as usize
            } else {
                brush::TARMAC_CLASS as usize
            };
            self.rolling_resistance[index] + self.rolling_speed[index] * speed * speed
        };
        let b = surface.blend.clamp(0.0, 1.0);
        of(0) * (1.0 - b) + of(1) * b + self.rolling_pressure
    }
}

/// A calibration with every friction level 1 and no stiffness: a compound's friction is its grip table's, which
/// each contact puts in ([`Grip`]).
pub(crate) const UNIT_CALIBRATION: Calibration = Calibration {
    fz0: 4_000.0,
    cy0: 0.0,
    cx0: 0.0,
    mu_ys: 1.0,
    mu_yk: 1.0,
    mu_xs: 1.0,
    mu_xk: 1.0,
    slide_slip: [0.0; 2],
    thin_film_loss: 0.0,
};

/// The built-in default brush compound: one documented parameter set (a nominal load, slip stiffnesses of a
/// racing radial at that load, friction levels of dry tarmac, a guess at the carcass and vertical
/// stiffnesses and rolling resistance), so a car runs with no install data at all. Every number is a guess
/// in the sense of `notes/physical-car.md`'s defaults (slice 1's set, moved here from the car crate when the
/// tyre stopped being the car's), except the rolling resistance ([`ROLLING_RESISTANCE`]; no pack states its
/// own). A run that cares
/// takes a catalogue compound instead (`crate::catalogue`). It takes every material's friction as it is (no opinion per
/// ground), a wheel locked on a paved road at 0.95 over 1.15 of it.
pub fn default_compound() -> BrushCompound {
    let calibration = Calibration {
        fz0: 4_000.0,
        cy0: 85_000.0,
        cx0: brush::HARD_KX_OVER_KY * 85_000.0,
        slide_slip: [0.2, 0.5],
        thin_film_loss: brush::THIN_FILM_LOSS,
        ..UNIT_CALIBRATION
    };
    BrushCompound {
        calibration,
        carcass_y: 180_000.0,
        half_length: 0.07,
        half_length_width: 0.20,
        rolling_resistance: ROLLING_RESISTANCE,
        rolling_speed: ROLLING_SPEED,
        rolling_pressure: 0.0,
        dpi: 0.0,
        vertical: Vertical::spring(500_000.0),
        grip: Table::plain(0.95 / 1.15),
        studded: false,
        camber_mu: [0.0; 2],
        rolling_over_free: ROLLING_OVER_FREE,
    }
}

/// The brush (brush-v1) behind [`Tyre`], on one compound: the slice-1 sign mapping (the brush's
/// longitudinal velocity is forward-negative and its forces oppose sliding, so with `v_forward`/`v_left`
/// the contact speeds and `spin` positive rolling forward, the inputs are `vx = -v_forward`,
/// `vy = v_left` plus the camber slip, and the forces on the car are `forward = -fx`, `left = fy`; the
/// aligning moment is `-trail * left`). Rolling resistance is returned as a moment on the wheel
/// ([`Force::rolling_moment`]), not subtracted from `forward`: as a car force it would spin the wheel up
/// through the car's `-radius × forward` spin torque and cancel itself, which is how the physical car
/// coasted with no rolling resistance at all.
///
/// On soil (`surface.soil_depth > 0`) a tyre with a loose calibration ([`Brush::with_loose`]) runs loose-v1
/// (`loose::physical`) in place of the brush: gravel's shear law and berm at the soil's depth, snow's two stages, the flat
/// brush on the other soils, at every speed down to standstill (the berm fades there by itself). On two materials at once
/// each carries its share of the load as it would the whole; the carcass deflections are one state. Without a loose
/// calibration the hard-surface brush runs on soil too, at the world's friction there. Gravel also displaces soil sideways
/// (see [`gravel_drag`]), and water deeper than the tread lifts the tyre there too. Left out: snow displacement and the
/// soil/hard friction blend by sink depth (the world gives the hard material's levels); the tread's temperature grip acts
/// only on the share on hard ground.
#[derive(Clone, Debug)]
pub struct Brush {
    compound: BrushCompound,
    loose: Option<Loose>,
    trans: TransState,
    /// The patch's twist about the ground's normal.
    twist: bore::Twist,
    /// The tread's temperature, where the tyre has it (`with_thermal`): the grip reads it.
    thermal: Option<(tread::Params, tread::Tread)>,
    /// The brake disc's radiation onto the rim, W, as last given.
    rim_heat: f64,
    /// The rubber-contact share of the last loaded patch (1 on a hard surface, 0 on a full loose layer): the share
    /// of the temperature's grip factor the force took, so the report shows the factor as applied.
    rubber_share: f64,
    /// The pressure now, Pa: the one it was built at ([`Brush::with_pressure`]) until its air warms, cools or leaks.
    pressure: Option<f64>,
    /// The rim and the air: the tyre can be cut, leak and run flat ([`Brush::with_flat`]).
    flat: Option<flat::Flat>,
}

impl Brush {
    pub fn new(compound: BrushCompound) -> Brush {
        Brush {
            compound,
            loose: None,
            trans: TransState::default(),
            twist: bore::Twist::default(),
            thermal: None,
            rim_heat: 0.0,
            rubber_share: 1.0,
            pressure: None,
            flat: None,
        }
    }

    /// The brush on `compound` on hard ground and the loose tyre `loose` on soil.
    pub fn with_loose(compound: BrushCompound, loose: Loose) -> Brush {
        Brush { loose: Some(loose), ..Brush::new(compound) }
    }

    /// The tyre built at the running pressure `kpa` (a label for telemetry: the compound already holds its effect).
    pub fn with_pressure(self, kpa: f64) -> Brush {
        Brush { pressure: Some(kpa * 1000.0), ..self }
    }

    /// The tyre on a rim of radius `rim_radius` m, its data holding at `reference_kpa` ([`crate::flat`]): it can be cut by
    /// the rim's pinch, leak and run flat. Call after [`Brush::with_pressure`] (the pressure it was built at is the
    /// whole one).
    pub fn with_flat(self, rim_radius: f64, reference_kpa: f64) -> Brush {
        let built = self.pressure.map_or(reference_kpa, |p| p / 1000.0);
        let k = self.compound.vertical.stiffness;
        Brush { flat: Some(flat::Flat::new(rim_radius, reference_kpa, built, k)), ..self }
    }

    /// The compound and loose tyre at the pressure now, once it has moved.
    fn follow_pressure(&mut self) {
        let Some(f) = self.flat.as_mut() else { return };
        let (compound, loose) = f.compound_now(&self.compound, self.loose.as_ref());
        self.compound = compound;
        if let (Some(l), Some((cy, cx))) = (self.loose.as_mut(), loose) {
            (l.cal.cy0, l.cal.cx0) = (cy, cx);
        }
        self.pressure = Some(f.kpa() * 1000.0);
    }

    /// The carcass stands in for the gas. The initial fill is measured after the warmers
    /// and air temperature have set the actual starting temperature.
    fn warm_air(&mut self, start: bool) -> bool {
        match (&mut self.flat, &self.thermal) {
            (Some(f), Some((p, t))) => match p.inflation {
                tread::Inflation::FromStart { kpa } => f.warm(kpa, p.start, t.carcass),
                tread::Inflation::Fixed => false,
                tread::Inflation::AtStart { .. } if !start => false,
                tread::Inflation::AtStart { kpa, reference_c } | tread::Inflation::Carcass { kpa, reference_c } => {
                    f.warm(kpa, reference_c + 273.15, t.carcass)
                }
            },
            _ => false,
        }
    }

    /// Set the pressure after fitting the tyre and any thermal model. A tyre without
    /// temperature data holds its charge at this pressure until it leaks.
    pub fn with_start_pressure(mut self, kpa: f64) -> Self {
        if let Some((p, _)) = &mut self.thermal {
            p.inflation = tread::Inflation::FromStart { kpa };
        }
        if self.flat.as_mut().is_some_and(|f| f.fill(kpa)) {
            self.follow_pressure();
        }
        self
    }

    /// The hub's penetration under `load` at outer radius `outer`, with the rim's crushed layer once the tyre is squeezed
    /// to it.
    fn penetration_under(&self, load: f64, outer: f64) -> f64 {
        let v = &self.compound.vertical;
        let pen = penetration(load, outer, v);
        let Some(f) = self.flat.as_ref().filter(|f| pen > f.bottom(outer)) else { return pen };
        let total = |d: f64| vertical_force(d, v) + f.rim_force(d, outer);
        let (mut lo, mut hi) = (f.bottom(outer), outer * 0.5);
        if total(hi) < load {
            return hi;
        }
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if total(mid) < load {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// The tyre with a temperature at a stage start (`tread`): the tread's grip is the compound's curve of it, and its
    /// air can follow the carcass. Call after [`Brush::with_flat`].
    pub fn with_thermal(self, params: tread::Params) -> Brush {
        let mut tyre = Brush { thermal: Some((params, tread::Tread::start(&params))), ..self };
        if tyre.warm_air(true) {
            tyre.follow_pressure();
        }
        tyre
    }

    /// The compound this tyre runs on.
    pub fn compound(&self) -> BrushCompound {
        self.compound
    }

    /// One step off the ground, shared by [`Tyre::airborne`] and `contact` at no load: the tread cools in
    /// the air at the wheel's own speed (no slip, rolling or road heat; the brake rim heat still reaches
    /// the carcass), and the held patch deflection lets go.
    fn step_unloaded(&mut self, dt: f32, spin: f32, radius: f32) {
        if let Some((p, t)) = &mut self.thermal {
            let speed = f64::from((spin * radius).abs());
            *t = t.step(
                p,
                &tread::Input {
                    dt: f64::from(dt.max(0.0)),
                    slip_long: 0.0,
                    slip_lat: 0.0,
                    deformation: 0.0,
                    rolling_power: 0.0,
                    rim_power: self.rim_heat,
                    surface_share: 1.0,
                    contact_area: 0.0,
                    wetness: 0.0,
                    speed,
                },
            );
        }
        self.reset();
    }
}

/// Side force from sweeping gravel out of the rut. Mass flow is density times submerged side area times
/// transverse speed. Hold the force above 8 m/s to avoid ever-increasing grip in a slide: on 30 mm of loose
/// gravel four cars' steering ramps peak at 0.81, 0.83 and 0.85 g with a hold at 6, 8 and 10 m/s (NGP 0.84),
/// and slides at 30-45° pull 0.92, 0.94 and 0.98 g (NGP 0.87). Use actual motion,
/// excluding camber thrust. This force acts at the patch centre, outside the rubber shear budget,
/// with neither pneumatic trail nor tread friction heat.
///
/// Material 17 density and the firm end of the gravel compliance range (notes/tyre-evidence.md, Loose surfaces).
/// Approximate sink as compliance times mean patch pressure up to the layer depth. Multiplying by length
/// first keeps the area bounded by load even as the tyre lifts. The world supplies depth, not compaction.
fn gravel_drag(load: f64, length: f64, width: f64, depth: f64, lateral: f64) -> f64 {
    const DENSITY: f64 = 1300.0; // kg/m³, NGP's gravel material 17
    const COMPLIANCE: f64 = 1.5e-7; // m/Pa, inferred: the firm end of gravel's range
    if width <= 0.0 {
        return 0.0;
    }
    let area = (length * depth).min(COMPLIANCE * load / width);
    const MAX_SPEED: f64 = 8.0; // m/s, set to match the ramp and the slides
    let speed = lateral.clamp(-MAX_SPEED, MAX_SPEED);
    -DENSITY * area * speed.abs() * speed
}

impl Tyre for Brush {
    fn reset(&mut self) {
        self.trans = TransState::default();
        self.twist = bore::Twist::default();
    }

    fn airborne(&mut self, dt: f32, spin: f32, radius: f32) {
        self.step_unloaded(dt, spin, radius);
    }

    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        if self.flat.is_some() {
            let outer = f64::from(radius);
            return (outer - self.penetration_under(f64::from(load.max(0.0)), outer)) as f32;
        }
        loaded_radius(f64::from(radius), f64::from(load.max(0.0)), &self.compound.vertical) as f32
    }

    fn vertical_force(&self, deflection: f32, radius: f32) -> f32 {
        let tyre = vertical_force(f64::from(deflection), &self.compound.vertical);
        match &self.flat {
            Some(f) => (tyre + f.rim_force(f64::from(deflection), f64::from(radius))) as f32,
            None => tyre as f32,
        }
    }

    fn set_vertical_spring(&mut self, stiffness: f64) {
        self.compound.vertical = Vertical::spring(stiffness);
        if let Some(f) = self.flat.as_mut() {
            f.set_spring(stiffness);
            if f.kpa() != f.built_kpa {
                self.follow_pressure();
            }
        }
    }

    fn tick(&mut self, dt: f32) {
        let warmed = self.warm_air(false);
        let leaked = self.flat.as_mut().is_some_and(|f| f.tick(f64::from(dt)));
        if warmed || leaked {
            self.follow_pressure();
        }
    }

    fn pinch(&self, deflection: f32, radius: f32, energy: f32) -> f32 {
        self.flat.as_ref().map_or(0.0, |f| f.pinch(f64::from(deflection), f64::from(radius), f64::from(energy)) as f32)
    }

    fn rim_force(&self, deflection: f32, radius: f32) -> f32 {
        self.flat.as_ref().map_or(0.0, |f| f.rim_force(f64::from(deflection), f64::from(radius)) as f32)
    }

    fn puncture(&mut self, ratio: f32) {
        if let Some(f) = self.flat.as_mut() {
            f.leak(flat::leak_time_constant(f64::from(ratio)));
        }
    }

    fn deflation(&self) -> f32 {
        self.flat.as_ref().map_or(0.0, |f| f.deflation() as f32)
    }

    fn set_deflation(&mut self, deflation: f32) {
        if let Some(f) = self.flat.as_mut() {
            f.set_deflation(f64::from(deflation));
            self.follow_pressure();
        }
    }

    fn leaking(&self) -> bool {
        self.flat.as_ref().is_some_and(|f| f.tau > 0.0)
    }

    fn rolling_radius(&self, radius: f32) -> f32 {
        let left = self.flat.as_ref().map_or(1.0, |f| f.rolling_share());
        (f64::from(radius) * self.compound.rolling_over_free * left) as f32
    }

    fn rim_heat(&mut self, watts: f64) {
        self.rim_heat = watts.max(0.0);
    }

    fn renew(&mut self) {
        if let Some((p, t)) = &mut self.thermal {
            *t = tread::Tread::start(p);
        }
        if self.warm_air(true) || self.flat.as_ref().is_some_and(|f| f.deflation() > 0.0 || f.tau != 0.0) {
            Tyre::set_deflation(self, 0.0);
        }
        // The last drive's brake heat is not the new tyre's.
        (self.rim_heat, self.rubber_share) = (0.0, 1.0);
        self.reset();
    }

    fn pressure(&self) -> Option<f64> {
        self.pressure
    }

    fn tread_report(&self) -> Option<tread::Report> {
        self.thermal.as_ref().map(|(p, t)| {
            let r = t.report(p);
            tread::Report { grip: 1.0 + (r.grip - 1.0) * self.rubber_share, ..r }
        })
    }

    fn contact(&mut self, x: &Input) -> Force {
        let loaded = if self.flat.is_some() {
            (f64::from(x.radius) - self.penetration_under(f64::from(x.load), f64::from(x.radius))) as f32
        } else {
            loaded_radius(f64::from(x.radius), f64::from(x.load), &self.compound.vertical) as f32
        };
        if x.load <= 1.0 || x.radius <= 0.0 || x.dt <= 0.0 {
            self.step_unloaded(x.dt, x.spin, x.radius);
            return Force { loaded_radius: x.radius.max(loaded), ..Force::default() };
        }
        // A tyre squeezed to its rim shares the load with the rim's edge: the tread carries what the crushed layer does
        // not, on the radius the wheel rolls on, and the rim drags on the ground by its own friction.
        let outer = x.radius;
        let rim = match &self.flat {
            Some(f) => f.rim_force(f64::from(outer - loaded), f64::from(outer)),
            None => 0.0,
        };
        let on_wheel = x.load;
        let x = &Input {
            load: if rim > 0.0 { (f64::from(x.load) - rim).max(0.0) as f32 } else { x.load },
            radius: Tyre::rolling_radius(self, outer),
            ..*x
        };
        let fz = f64::from(x.load);
        let cal = &Calibration {
            // The pressure's bend of the cornering stiffness's load curve; the rest of its effect is in the compound.
            cy0: self.compound.calibration.cy0
                * pressure::cornering_at_load(self.compound.dpi, fz / self.compound.calibration.fz0),
            ..self.compound.calibration
        };
        let reference = self.compound.half_length_width;
        let width_scale = if x.width > 0.0 && reference > 0.0 { f64::from(x.width) / reference } else { 1.0 };
        let vr = f64::from(x.spin * x.radius);
        let camber_slip = brush::camber_slip_velocity(f64::from(x.camber_sin), vr);
        // The rubber's share of the contact: on a loose layer the shear plane is in the soil, so the tread's temperature
        // and its surface-friction heat act only here (0.1.21 gravel-heat review).
        let hard = if self.loose.is_some() { x.surface.hard_share() } else { 1.0 };
        // Two materials under one wheel are two tyres side by side, each on its own ground alone: the loose one on soil.
        let loose = |k: usize| self.loose.as_ref().filter(|_| x.surface.is_soil(k));
        let grip = [0, 1].map(|k| self.compound.grip_on(&x.surface, k));
        // On hard ground of low friction (ice) the slip stiffnesses fall with it (Svendenius's fits,
        // `brush::low_mu_stiffness_factor`) on the type's own stiffness; not on soil (snow and gravel are the loose
        // tyre's, and keep a tarmac tyre's stiffness there as before).
        let low_mu =
            [0, 1].map(|k| if loose(k).is_some() { 1.0 } else { brush::low_mu_stiffness_factor(grip[k].brake) });
        // The tread's temperature and its wear act on the grip; the wear on soil too, where the temperature does not.
        let (warmth, worn) = match &self.thermal {
            Some((p, t)) => {
                let warm = tread::GRIP_FROM_TEMPERATURE;
                let warmth = if warm { tread::grip_factor(&p.data, t.grip_temperature()) } else { 1.0 };
                (warmth, t.worn_share(p))
            }
            None => (1.0, 0.0),
        };
        let wear = tread::wear_grip(worn);
        let half_length = brush::half_length_at(self.compound.half_length * width_scale, fz, cal.fz0);
        let e = EvalInput {
            fz,
            half_length: brush::trail_half_length(half_length, fz, cal.fz0),
            vx: f64::from(-x.v_forward),
            vy: f64::from(x.v_left) + camber_slip,
            spin: f64::from(x.spin),
            radius: f64::from(x.radius),
            groove_remaining: 1.0 - worn,
            low_mu: 1.0,
            wetness: x.surface.mean(|k| f64::from(x.surface.wetness[k])),
            water_depth: x.surface.water_depth.map(f64::from),
            temp_grip: warmth * wear,
        };
        // Water deeper than the tread carries the tyre on soil as on a road.
        let lift = e.water_depth.map_or(1.0, |h| {
            let speed = libm::hypot(e.vx, e.vy);
            brush::partial_lift(speed, e.groove_remaining * brush::TREAD_NEW, brush::ROAD_TEXTURE, h)
        });
        let on = |k: usize| {
            let wetness = f64::from(x.surface.wetness[k]);
            match loose(k) {
                Some(l) => {
                    let soil = Soil::of(x.surface.class[k], f64::from(x.surface.soil_depth[k]));
                    let e = EvalInput { temp_grip: wear, wetness, ..e };
                    loose::physical(&e, l, soil, &grip[k].times(lift))
                }
                None => {
                    let sliding = grip[k].brake * grip[k].locked;
                    let cal = Calibration {
                        mu_ys: grip[k].side,
                        mu_yk: sliding,
                        mu_xs: grip[k].brake,
                        mu_xk: sliding,
                        ..*cal
                    };
                    let e = EvalInput { low_mu: low_mu[k], wetness, ..e };
                    brush::eval(&e, &cal.with_camber(f64::from(x.camber_sin), self.compound.camber_mu))
                }
            }
        };
        let second = f64::from(x.surface.blend.clamp(0.0, 1.0));
        let steady = match second {
            0.0 => on(0),
            1.0 => on(1),
            _ => brush::side_by_side(&on(0), &on(1), second),
        };
        let soil_left = x.surface.mean(|k| match loose(k) {
            Some(_) if x.surface.class[k] == loose::GRAVEL_CLASS => {
                let depth = f64::from(x.surface.soil_depth[k]);
                gravel_drag(fz * lift, 2.0 * half_length, f64::from(x.width), depth, f64::from(x.v_left))
            }
            _ => 0.0,
        });
        self.rubber_share = hard;
        let limit = steady.mu * fz;
        let (fx, fy) = brush::step_dynamic(
            &mut self.trans,
            &steady,
            vr,
            brush::CARCASS_X,
            self.compound.carcass_y,
            limit,
            f64::from(x.dt),
        );
        if !fx.is_finite() || !fy.is_finite() {
            self.reset();
            return Force { loaded_radius: loaded, lost: true, ..Force::default() };
        }
        let mut lost = false;
        let mut forward = -fx as f32;
        let mut left = fy as f32;
        if rim > 0.0 {
            // The rim's Coulomb friction against the ground's slip under it, smoothed at rest.
            let mu = flat::rim_friction(&x.surface);
            let slip = (f64::from(x.v_forward - x.spin * x.radius), f64::from(x.v_left));
            let speed =
                (slip.0 * slip.0 + slip.1 * slip.1 + flat::RIM_SLIP_SMOOTHING * flat::RIM_SLIP_SMOOTHING).sqrt();
            forward -= (mu * rim * slip.0 / speed) as f32;
            left -= (mu * rim * slip.1 / speed) as f32;
        }
        // Rolling resistance (the brush has none at zero slip): a moment on the wheel opposing its spin,
        // smoothed to zero at standstill ([`ROLLING_KNEE`], on the spin's own speed).
        let spin_speed = x.spin * x.radius;
        let rolling = self.compound.rolling_coefficient(&x.surface, spin_speed);
        let sign = |v: f32| v / (v * v + ROLLING_KNEE * ROLLING_KNEE).sqrt();
        let rolling_moment = -rolling * on_wheel * x.radius * sign(spin_speed);
        let water = |h: f32| brush::water_drag(f64::from(h), f64::from(x.width), f64::from(x.v_forward.abs())) as f32;
        let front_drag = -x.surface.water_depth.map_or(0.0, water) * x.v_forward.signum()
            - x.surface.resistance * x.load * sign(x.v_forward);
        // The patch's twist, on the slip stiffnesses the tyre has at this load and the friction its forces leave.
        let zero_slip = |c0: fn(&Calibration) -> f64, m: f64| {
            x.surface.mean(|k| {
                let cal = loose(k).map_or(cal, |l| &l.cal);
                brush::stiffness_at(fz, low_mu[k], c0(cal), m, cal)
            })
        };
        let patch = bore::Patch::new(&bore::PatchInput {
            half_length,
            width: f64::from(x.width),
            limit,
            force: libm::hypot(fx, fy),
            zero_slip: (zero_slip(|c| c.cx0, brush::M_CX), zero_slip(|c| c.cy0, brush::M_CY)),
            secant: (steady.kx, steady.ky),
            damping: 0.5 * (brush::DAMPING_X + brush::DAMPING_Y),
        });
        let twist = match &patch {
            Some(p) => bore::step(&mut self.twist, p, vr.abs(), f64::from(x.turn * x.dt), f64::from(x.dt)),
            None => 0.0,
        };
        if let Some((p, t)) = &mut self.thermal {
            // The patch's slip power (the force held times the slip velocity, each axis), the tread blocks' elastic
            // cycle at the tread's own stiffness (on soil too, whose give is the soil's work), and the rolling
            // resistance's power heat the tyre; the next step's grip reads the result.
            let own = self.compound.rolling_resistance[brush::TARMAC_CLASS as usize] + self.compound.rolling_pressure;
            let all = self.compound.rolling_coefficient(&x.surface, 0.0);
            let rolling_heat_share = if hard < 1.0 && all > 0.0 { f64::from(own / all).clamp(0.0, 1.0) } else { 1.0 };
            let low_mu = x.surface.mean(|k| low_mu[k]);
            let stiffness = |c0: f64, m: f64| brush::stiffness_at(fz, low_mu, c0, m, cal);
            let input = tread::Input {
                dt: f64::from(x.dt),
                slip_long: (fx * (e.vx + vr)).abs(),
                slip_lat: (fy * e.vy).abs(),
                deformation: tread::elastic_power(
                    fx,
                    fy,
                    stiffness(cal.cx0, brush::M_CX),
                    stiffness(cal.cy0, brush::M_CY),
                    vr,
                ),
                // Use the same smoothed torque as the spin solve, including the approach to lock. On soil only
                // the hysteresis share heats the tyre: the coefficient over a loose layer carries the soil's
                // compaction work (the hard surface's coefficient is the tyre's own), so the rolling power enters
                // scaled by their ratio (0.1.21 gravel-heat review).
                rolling_power: -f64::from(rolling_moment) * f64::from(x.spin) * rolling_heat_share,
                surface_share: hard,
                rim_power: self.rim_heat,
                contact_area: p.patch_area(half_length),
                wetness: e.wetness,
                speed: f64::from(spin_speed.abs()).max(f64::from(x.v_forward.abs())),
            };
            let next = t.step(p, &input);
            if next.temps.surface.is_finite() && next.temps.bulk.is_finite() && next.carcass.is_finite() {
                *t = next;
            } else {
                lost = true;
            }
        }
        Force {
            forward,
            left: left + soil_left as f32,
            rolling_moment,
            front_drag,
            moment_up: (twist - steady.trail * brush::trail_rolling_share(vr) * f64::from(left)) as f32,
            long_slip: steady.sx as f32,
            lat_slip: steady.sy as f32,
            slide: steady.psi as f32,
            loaded_radius: loaded,
            lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grip::Weather;
    use crate::rig::settle;

    /// The rolling radius of the tests' 0.315 m tyre, m.
    const ROLLS: f32 = 0.315 * ROLLING_OVER_FREE as f32;

    /// A tyre that puts a lost state back says so, and rolls on whole in the next step.
    #[test]
    fn a_tyre_says_when_its_state_was_lost() {
        let mut tyre = Brush::new(default_compound());
        let good = rolling(20.0, 0.05);
        assert!(!tyre.contact(&good).lost);
        assert!(tyre.contact(&Input { v_left: f32::NAN, ..good }).lost);
        let after = tyre.contact(&good);
        assert!(!after.lost && after.left.is_finite());
    }

    fn rolling(speed: f32, alpha: f32) -> Input {
        let (s, c) = alpha.sin_cos();
        Input {
            dt: 0.007,
            load: 4000.0,
            radius: 0.315,
            width: 0.2,
            surface: Surface::hard(2, 1.15),
            ..Input::rolling([speed * c, speed * s], ROLLS)
        }
    }

    /// The catalogue type of `kind`'s brush at its reference size on bare ice (NGP's material 116: class 5, 0.10, hard),
    /// swept in slip angle at 15 m/s: the peak lateral force over the load and the angle (deg) it is reached at.
    fn ice_sweep(kind: u32) -> (f64, f64) {
        let ty = crate::catalogue::for_kind(kind);
        let mut tyre = Brush::new(ty.build(&ty.reference_size()).compound);
        let ice = Surface { class: [5, 5], friction: [0.10; 2], ..rolling(15.0, 0.0).surface };
        (1..=60)
            .map(|i| {
                let deg = 0.25 * f64::from(i);
                let x = Input { surface: ice, ..rolling(15.0, deg.to_radians() as f32) };
                (f64::from(settle(&mut tyre, &x, 300).left.abs() / x.load), deg)
            })
            .fold((0.0, 0.0), |best, at| if at.0 > best.0 { at } else { best })
    }

    #[test]
    fn a_studded_tyre_grips_bare_ice_at_the_studs_level_and_the_others_at_the_ices() {
        let built =
            |kind: u32| crate::catalogue::for_kind(kind).build(&crate::catalogue::for_kind(kind).reference_size());
        assert!((0..=6).all(|kind| built(kind).compound.studded == (kind == 6)));
        let (studded, _) = ice_sweep(6);
        let (tarmac, _) = ice_sweep(0);
        assert!((0.70..0.80).contains(&studded), "{studded}");
        assert!((0.11..0.14).contains(&tarmac), "{tarmac}");
    }

    #[test]
    fn a_tyre_on_bare_ice_peaks_near_the_measured_slip_angle() {
        // Measured on ice 4-5° (TR0713; SAE 2010-01-0374 Fig. 8); at the tarmac stiffness the brush slid whole by 1°.
        let (mu, deg) = ice_sweep(0);
        assert!((3.0..=6.0).contains(&deg), "{mu} at {deg}°");
    }

    /// Gravel duty at 20 m/s and 0.1 rad slip (alternating sign done by the caller links), 1/144 s steps.
    fn gravel_duty(tyre: &mut Brush, surface: Surface, secs: f64) -> (f64, f64) {
        // (rolling power the wheel saw, J; the budget's rolling entry is its hysteresis share of it on soil)
        let dt = 1.0f32 / 144.0;
        let steps = (secs / f64::from(dt)) as usize;
        let mut rolling_j = 0.0f64;
        for i in 0..steps {
            let a = ((i / (5 * 144)) % 2) as f32 * 0.2 - 0.1;
            let (sn, cs) = a.sin_cos();
            let x = Input {
                dt,
                load: 4000.0,
                radius: 0.32,
                width: 0.2,
                surface,
                ..Input::rolling([20.0 * cs, 20.0 * sn], 0.32 * ROLLING_OVER_FREE as f32)
            };
            let f = tyre.contact(&x);
            rolling_j += f64::from(-f.rolling_moment * x.spin * dt);
        }
        (rolling_j, secs)
    }

    fn gravel_surface() -> Surface {
        Surface { soil_depth: [0.009; 2], ..Surface::hard(loose::GRAVEL_CLASS, 0.9) }
    }

    #[test]
    fn on_soil_the_surface_and_soil_rolling_heat_stay_in_the_soil() {
        // The loose layer takes the surface friction's return and the compaction share of the rolling power; the
        // blocks' kept deformation heat (the force still passes through the blocks) stays in the tyre (0.1.21).
        let ty = crate::catalogue::for_kind(4);
        let built = ty.build(&ty.reference_size());
        let mut tyre =
            Brush::with_loose(built.compound, built.loose.clone().unwrap()).with_thermal(built.thermal.unwrap());
        let (rolling_j, _) = gravel_duty(&mut tyre, gravel_surface(), 60.0);
        let r = tyre.tread_report().unwrap();
        assert_eq!(r.budget.friction, 0.0, "{r:?}");
        assert!(r.budget.deformation > 0.0, "{r:?}");
        let share = f64::from(ROLLING_RESISTANCE[brush::TARMAC_CLASS as usize])
            / f64::from(built.compound.rolling_resistance[loose::GRAVEL_CLASS as usize]);
        assert!(
            (r.budget.rolling / rolling_j - share).abs() < 0.01,
            "{} vs share {share}",
            r.budget.rolling / rolling_j
        );
    }

    #[test]
    fn a_hot_tyre_keeps_its_gravel_force_and_loses_tarmac_force() {
        // A tread at 110 C (past both windows; the grip factor it reports is < 1): the gravel force is the soil's
        // shear strength and does not read the rubber's temperature, the tarmac force (rubber on stone) falls by
        // the grip factor.
        let measure = |kind: u32, surface: Surface| -> (f32, tread::Report) {
            let ty = crate::catalogue::for_kind(kind);
            let built = ty.build(&ty.reference_size());
            let params = built.thermal.unwrap();
            let make = |thermal: tread::Tread| match &built.loose {
                Some(l) => Brush { thermal: Some((params, thermal)), ..Brush::with_loose(built.compound, l.clone()) },
                None => Brush { thermal: Some((params, thermal)), ..Brush::new(built.compound) },
            };
            let mut fresh = make(tread::Tread::start(&params));
            let hot = tread::Tread {
                temps: crate::thermal::Temperatures { surface: 383.15, bulk: 383.15 },
                carcass: 353.15,
                budget: tread::Budget::default(),
                worn: 0.0,
            };
            let mut dutied = make(hot);
            // 0.1 rad slip angle at 20 m/s.
            let x = Input {
                dt: 1.0 / 144.0,
                load: 4000.0,
                radius: 0.32,
                width: 0.2,
                surface,
                ..Input::rolling([20.0 * 0.1f32.cos(), 20.0 * 0.1f32.sin()], 0.32 * ROLLING_OVER_FREE as f32)
            };
            let f_fresh = settle(&mut fresh, &x, 432);
            let f_dutied = settle(&mut dutied, &x, 432);
            (f_dutied.left.abs() / f_fresh.left.abs(), dutied.tread_report().unwrap())
        };
        let (ratio_gravel, hot_gravel) = measure(4, gravel_surface());
        // The report gives the factor as the force took it: none on a full gravel layer.
        assert_eq!(hot_gravel.grip, 1.0, "{hot_gravel:?}");
        assert!(ratio_gravel > 0.99, "{ratio_gravel} {hot_gravel:?}");
        let tarmac = Surface { class: [2, 2], soil_depth: [0.0; 2], ..gravel_surface() };
        let (ratio_tarmac, hot_tarmac) = measure(0, tarmac);
        assert!(hot_tarmac.grip < 0.99, "{hot_tarmac:?}");
        assert!((0.85..0.99).contains(&ratio_tarmac), "{ratio_tarmac} {hot_tarmac:?}");
        assert!((f64::from(ratio_tarmac) - hot_tarmac.grip).abs() < 0.03, "{ratio_tarmac} vs grip {}", hot_tarmac.grip);
    }

    #[test]
    fn a_preheated_tyre_gives_the_catalogues_grip_and_a_cold_one_less() {
        let ty = crate::catalogue::for_kind(0);
        let built = ty.build(&ty.reference_size());
        let params = built.thermal.unwrap();
        let mut warm = Brush::new(built.compound).with_thermal(params);
        let mut cold = Brush::new(built.compound).with_thermal(params.on_stage(20.0, 20.0, 30.0));
        let mut plain = Brush::new(built.compound);
        // 8° of slip at 15 m/s for a second, past the peak: the preheated tyre is the plain brush, the cold one (30 K
        // under the window at 0.5 %/K) about 15 % short.
        let x = rolling(15.0, 0.14);
        let (mut f_warm, mut f_cold, mut f_plain) = (Force::default(), Force::default(), Force::default());
        for _ in 0..140 {
            f_warm = warm.contact(&x);
            f_cold = cold.contact(&x);
            f_plain = plain.contact(&x);
        }
        assert!(plain.tread_report().is_none());
        assert_eq!(warm.tread_report().unwrap().grip, 1.0);
        assert_eq!(f_warm.left, f_plain.left);
        let ratio = f_cold.left / f_plain.left;
        assert!(tread::GRIP_FROM_TEMPERATURE && (0.8..0.9).contains(&ratio), "{ratio} {:?}", cold.tread_report());
        // A restart puts the tyre back at its own start.
        cold.renew();
        assert!((cold.tread_report().unwrap().tread - 20.0).abs() < 1e-9, "{:?}", cold.tread_report());
    }

    /// A restart is on new tyres, whatever the last drive's brakes heated: the first step after it is a new tyre's.
    #[test]
    fn a_renewed_tyre_steps_as_a_new_one() {
        let ty = crate::catalogue::for_kind(0);
        let tyre = || {
            let built = ty.build(&ty.reference_size());
            Brush::new(built.compound)
                .with_pressure(built.pressure_kpa)
                .with_flat(built.rim_radius, built.reference_kpa)
                .with_thermal({
                    let mut p = built.thermal.unwrap().on_stage(35.0, 20.0, 30.0);
                    p.inflation =
                        tread::Inflation::Carcass { kpa: built.pressure_kpa, reference_c: p.data.reference_c };
                    p
                })
        };
        let (mut new, mut driven) = (tyre(), tyre());
        driven.rim_heat(5000.0);
        settle(&mut driven, &rolling(25.0, 0.2), 2000);
        driven.tick(0.007);
        assert!(driven.pressure() > new.pressure());
        driven.renew();
        assert_eq!(new.pressure(), driven.pressure());
        for _ in 0..3 {
            let x = rolling(15.0, 0.05);
            assert_eq!(format!("{:?}", new.contact(&x)), format!("{:?}", driven.contact(&x)));
            assert_eq!(format!("{:?}", new.tread_report()), format!("{:?}", driven.tread_report()));
        }
    }

    #[test]
    fn a_tyre_wears_when_it_slides_not_when_it_rolls_and_loses_grip_as_it_wears() {
        let ty = crate::catalogue::for_kind(0);
        let built = ty.build(&ty.reference_size());
        let new = Brush::new(built.compound).with_thermal(built.thermal.unwrap());
        let (mut rolls, mut slides) = (new.clone(), new.clone());
        // Free rolling: spin matches the speed, no slip power. A slide at 8°: the slip power wears it.
        let rolling_x = Input { spin: 15.0 / new.rolling_radius(0.315), ..rolling(15.0, 0.0) };
        let sliding_x = rolling(15.0, 0.14);
        for _ in 0..300 {
            rolls.contact(&rolling_x);
            slides.contact(&sliding_x);
        }
        let worn = |t: &Brush| t.tread_report().unwrap().worn;
        assert!(worn(&rolls) < 1e-9 && worn(&slides) > 10.0 * worn(&rolls), "{} {}", worn(&rolls), worn(&slides));
        let hot = slides.tread_report().unwrap();
        // Sliding whole, a half worn tread has a fortieth less grip, less still in standing water; on gravel too.
        let grip = |x: &Input, worn: f64| {
            let start =
                |p: tread::Params| Brush::with_loose(built.compound, crate::loose::tests::loose()).with_thermal(p);
            f64::from(settle(&mut start(built.thermal.unwrap().worn(worn)), x, 60).left)
        };
        let slide = rolling(25.0, 0.5);
        let wet = Input { surface: Surface { wetness: [1.0; 2], water_depth: Some(4e-3), ..slide.surface }, ..slide };
        let kept = |x: &Input| grip(x, 0.5) / grip(x, 0.0);
        assert!((kept(&slide) - 0.975).abs() < 1e-3, "{}", kept(&slide));
        assert!(kept(&wet) < 0.97, "{}", kept(&wet));
        assert!((0.97..0.985).contains(&kept(&on_gravel(slide))), "{}", kept(&on_gravel(slide)));
        // A new tyre brings it back as the stage starts it (75 °C here, no heat budget run).
        slides.renew();
        let fresh = slides.tread_report().unwrap();
        assert_eq!(fresh.worn, 0.0);
        assert!(hot.budget.seconds > 1.0 && fresh.budget.seconds == 0.0 && fresh.surface == 75.0, "{fresh:?} {hot:?}");
    }

    #[test]
    fn standing_water_pushes_the_wheel_back_whatever_its_spin_and_a_film_does_not() {
        let at_spin = |depth: Option<f32>, spin: f32| {
            let mut x = rolling(25.0, 0.0);
            x.spin *= spin;
            x.surface.wetness = [1.0; 2];
            x.surface.water_depth = depth;
            settle(&mut Brush::new(default_compound()), &x, 300)
        };
        let at = |depth| at_spin(depth, 1.0);
        let (dry_map, film, puddle) = (at(None), at(Some(0.3e-3)), at(Some(0.02)));
        assert_eq!((film.front_drag, dry_map.front_drag), (0.0, 0.0), "a film under the texture's drain drags nothing");
        let drag = brush::water_drag(0.02, 0.2, 25.0) as f32;
        assert!(drag > 900.0 && puddle.front_drag == -drag, "{puddle:?} {drag}");
        assert_eq!(at_spin(Some(0.02), 0.0).front_drag, -drag, "a locked wheel's as a rolling one's");
        // Neither the patch nor the spin carries it.
        assert!(puddle.forward.abs() < 0.01 && puddle.rolling_moment == dry_map.rolling_moment, "{puddle:?}");
    }

    #[test]
    fn driving_pushes_braking_pulls_and_sliding_left_pushes_right() {
        let mut t = Brush::new(default_compound());
        // Free rolling straight: no patch force (zero slip), and the rolling resistance is a moment
        // on the wheel opposing the spin, not a force on the car.
        let straight = settle(&mut t, &rolling(15.0, 0.0), 300);
        assert!(straight.forward.abs() < 0.01, "{straight:?}");
        let rr = ROLLING_RESISTANCE[brush::TARMAC_CLASS as usize];
        assert!(
            straight.rolling_moment < 0.0 && (straight.rolling_moment + rr * 4000.0 * ROLLS).abs() < 1.0,
            "{straight:?}"
        );
        assert!(straight.left.abs() < 0.01 && straight.long_slip.abs() < 1e-6, "{straight:?}");
        // Driving: spin above rolling speed.
        let driving = settle(&mut t, &Input { spin: rolling(15.0, 0.0).spin * 1.1, ..rolling(15.0, 0.0) }, 300);
        assert!(driving.forward > 1000.0 && driving.long_slip > 0.05, "{driving:?}");
        // Braking: spin below.
        let braking = settle(&mut t, &Input { spin: rolling(15.0, 0.0).spin * 0.85, ..rolling(15.0, 0.0) }, 300);
        assert!(braking.forward < -1000.0 && braking.long_slip < -0.05, "{braking:?}");
        // Sliding left at 5 degrees: the force on the car is rightward, the slip positive left.
        let slide = settle(&mut t, &rolling(15.0, 5f32.to_radians()), 300);
        assert!(slide.left < -500.0 && slide.lat_slip > 0.05, "{slide:?}");
        assert!(slide.moment_up > 0.0, "aligning moment turns the wheel back: {slide:?}");
    }

    #[test]
    fn a_free_rolling_wheel_decelerates_by_the_rolling_coefficient() {
        // One wheel carrying one corner's share of a car (load Fz, mass Fz/g) and its own spin inertia,
        // rolling free (no drive, no brake): the tyre's forward force drags the mass, the contact's
        // reaction torque and the rolling moment drag the spin. At the stated coefficient the pair
        // settles to a steady slip whose force is -coefficient × load, so the mass decelerates at
        // coefficient × g, less the wheel inertia's share m / (m + I/R²).
        let compound = default_compound();
        let coeff = f64::from(compound.rolling_coefficient(&rolling(20.0, 0.0).surface, 20.0));
        let mut tyre = Brush::new(compound);
        let (load, radius, inertia) = (4000.0f32, ROLLS, 1.0f32);
        let mass = load / 9.80665;
        let (mut v, mut spin) = (20.0f32, 20.0 / ROLLS);
        let dt = 0.007f32;
        let mut at_2s = None;
        for step in 0..(6.0 / dt) as usize {
            // rolling() carries this test's load (4 kN) and radius (0.315 m).
            let f = tyre.contact(&Input { spin, v_forward: v, ..rolling(v, 0.0) });
            spin += (-radius * f.forward + f.rolling_moment) / inertia * dt;
            v += f.forward / mass * dt;
            if step == (2.0 / dt) as usize {
                at_2s = Some(v);
            }
        }
        let decel = f64::from((at_2s.unwrap() - v) / 4.0);
        let expected =
            coeff * 9.80665 * f64::from(mass) / (f64::from(mass) + f64::from(inertia) / f64::from(radius).powi(2));
        assert!(
            (decel / expected - 1.0).abs() < 0.10,
            "decel {decel} expected {expected} (v {} -> {v})",
            at_2s.unwrap()
        );
        // And the coefficient is the compound's: doubling it (nearly) doubles the deceleration.
        let mut tyre2 =
            Brush::new(BrushCompound { rolling_resistance: compound.rolling_resistance.map(|r| r * 2.0), ..compound });
        let (mut v2, mut spin2) = (20.0f32, 20.0 / ROLLS);
        let mut at_2s2 = None;
        for step in 0..(6.0 / dt) as usize {
            let f = tyre2.contact(&Input { spin: spin2, v_forward: v2, ..rolling(v2, 0.0) });
            spin2 += (-radius * f.forward + f.rolling_moment) / inertia * dt;
            v2 += f.forward / mass * dt;
            if step == (2.0 / dt) as usize {
                at_2s2 = Some(v2);
            }
        }
        let decel2 = f64::from((at_2s2.unwrap() - v2) / 4.0);
        assert!((decel2 / decel - 2.0).abs() < 0.2, "decel {decel} doubled {decel2}");
    }

    #[test]
    fn a_load_deflects_the_hub_but_not_the_slips_radius() {
        let mut t = Brush::new(default_compound());
        let mut at = |load: f32| settle(&mut t, &Input { load, ..rolling(15.0, 0.0) }, 5).loaded_radius;
        let (light, heavy) = (at(1000.0), at(6000.0));
        assert!(light < 0.315 && heavy < light, "{light} {heavy}");
        // The default vertical spring: 4 kN deflects 8 mm.
        let loaded = loaded_radius(0.315, 4000.0, &Vertical::spring(500_000.0));
        assert!((loaded - (0.315 - 0.008)).abs() < 1e-9, "{loaded}");
        assert_eq!(penetration(0.0, 0.315, &Vertical::spring(500_000.0)), 0.0);
        // Airborne: no deflection, no force, and the held deflection is cleared.
        let off = t.contact(&Input { load: 0.0, ..rolling(0.0, 0.0) });
        assert_eq!((off.forward, off.left, off.loaded_radius), (0.0, 0.0, 0.315));
    }

    #[test]
    fn rolling_heat_matches_the_resisting_moment_through_lock_and_reverse() {
        let kind = crate::catalogue::for_kind(0);
        let built = kind.build(&kind.reference_size());
        let mut tyre = Brush::new(built.compound).with_thermal(built.thermal.unwrap());
        for v in [25., 0.5, 0.02, 0., -0.02, -0.5, -25.] {
            let input = Input { spin: v / ROLLS, ..rolling(25., 0.) };
            let before = tyre.tread_report().unwrap().budget.rolling;
            let force = tyre.contact(&input);
            let heat = tyre.tread_report().unwrap().budget.rolling - before;
            let work = -f64::from(force.rolling_moment) * f64::from(input.spin) * f64::from(input.dt);
            assert!(work >= 0. && (work - heat).abs() < 1e-9, "speed {v}, heat {heat} J, work {work} J");
        }
    }

    #[test]
    fn airborne_steps_the_thermal_state_just_as_an_unloaded_contact_does() {
        let ty = crate::catalogue::for_kind(0);
        let built = ty.build(&ty.reference_size());
        let spun = |tyre: &mut Brush| {
            // A slide first, so the skin and the tread sit apart (75/75 would only cool together).
            let x = rolling(15.0, 0.14);
            for _ in 0..70 {
                tyre.contact(&x);
            }
        };
        let mut airborne = Brush::new(built.compound).with_thermal(built.thermal.unwrap());
        let mut unloaded = airborne.clone();
        spun(&mut airborne);
        spun(&mut unloaded);
        let before = airborne.tread_report().unwrap();
        // Half a second off the ground at the slide's rim speed: the thermal time runs and the tread cools in
        // the air, identically by `airborne` and by an unloaded `contact` (the one shared path).
        let spin = 15.0 / ROLLS;
        for _ in 0..71 {
            airborne.airborne(0.007, spin, 0.315);
            unloaded.contact(&Input { load: 0.0, spin, ..rolling(15.0, 0.0) });
        }
        let (a, b) = (airborne.tread_report().unwrap(), unloaded.tread_report().unwrap());
        assert_eq!(a, b, "before {before:?}");
        assert!((a.budget.seconds - before.budget.seconds - 71.0 * 0.007).abs() < 1e-6, "{before:?} -> {a:?}");
        assert!(a.surface < before.surface && a.tread < before.tread, "{before:?} -> {a:?}");
        assert!(a.budget.air > before.budget.air && a.budget.road == before.budget.road, "{before:?} -> {a:?}");
    }

    #[test]
    fn the_compound_scales_the_world_friction_by_its_ground() {
        let x = rolling(15.0, 20f32.to_radians());
        let mut halved = default_compound();
        halved.grip.tarmac = Weather { dry: halved.grip.tarmac.dry.times(0.5), ..halved.grip.tarmac };
        let left = |compound| settle(&mut Brush::new(compound), &x, 300).left;
        // Sliding whole, the force follows the friction level.
        let (a, b) = (left(default_compound()), left(halved));
        assert!((b / a - 0.5).abs() < 0.03, "{a} {b}");
    }

    /// `rolling` on 15 mm of dry gravel (NGP's class 1), the world's static friction 0.9.
    fn on_gravel(x: Input) -> Input {
        Input {
            surface: Surface {
                class: [loose::GRAVEL_CLASS; 2],
                friction: [0.9; 2],
                soil_depth: [0.015; 2],
                ..x.surface
            },
            ..x
        }
    }

    #[test]
    fn displaced_gravel_opposes_motion_and_is_limited_by_depth_load_and_speed() {
        let drag = |load, depth, speed| gravel_drag(load, 0.14, 0.20, depth, speed);
        // 9 mm layer, 14 cm patch, 5 m/s sideways, 1300 kg/m³.
        assert!((drag(4000.0, 0.009, 5.0) + 40.95).abs() < 1e-9);
        assert_eq!(drag(4000.0, 0.009, -5.0), -drag(4000.0, 0.009, 5.0));
        assert_eq!(drag(4000.0, 0.009, 0.0), 0.0);
        assert_eq!(drag(4000.0, 0.0, 5.0), 0.0);
        assert_eq!(drag(0.0, 0.009, 5.0), 0.0);
        assert_eq!(drag(4000.0, 0.009, 20.0), drag(4000.0, 0.009, 8.0));
        assert_eq!(drag(400.0, 0.009, 5.0), drag(400.0, 0.03, 5.0));
    }

    #[test]
    fn a_tyre_with_a_loose_calibration_runs_loose_v1_on_soil_and_the_brush_on_hard_ground() {
        let loose = crate::loose::tests::loose();
        let mut both = Brush::with_loose(default_compound(), loose.clone());
        let mut brush = Brush::new(default_compound());
        // Hard ground: the brush's forces, bit for bit.
        let hard = rolling(15.0, 4f32.to_radians());
        assert_eq!(settle(&mut both, &hard, 300).left, settle(&mut brush, &hard, 300).left);
        // Gravel: the loose tyre's steady force (gravel's shear law at its depth), once the carcass settles.
        let x = on_gravel(rolling(15.0, 4f32.to_radians()));
        let got = settle(&mut both, &x, 600);
        let e = EvalInput {
            fz: 4000.0,
            half_length: brush::trail_half_length(0.07, 4000.0, 4000.0),
            vx: f64::from(-x.v_forward),
            vy: f64::from(x.v_left),
            spin: f64::from(x.spin),
            radius: f64::from(ROLLS),
            groove_remaining: 1.0,
            low_mu: 1.0,
            wetness: 0.0,
            water_depth: None,
            temp_grip: 1.0,
        };
        let grip = default_compound().grip_on(&x.surface, 0);
        assert_eq!((grip.side, grip.brake), (0.9f32.into(), 0.9f32.into()));
        let want = loose::physical(&e, &loose, Soil::Gravel { depth: 0.015 }, &grip);
        let drag = gravel_drag(4000.0, 0.14, f64::from(x.width), 0.015, f64::from(x.v_left));
        assert!(((f64::from(got.left) - drag) / want.fy - 1.0).abs() < 1e-3, "{got:?} {want:?}");
        // Without a loose calibration the brush runs on soil, at another force.
        assert!((f64::from(got.left) / f64::from(settle(&mut brush, &x, 600).left) - 1.0).abs() > 0.02);
        // Locked on gravel the berm brakes harder than the free rolling peak (its level times the load).
        let mut rally = rally();
        let level = rally.compound.grip_on(&x.surface, 0).brake * 4000.0;
        let locked = settle(&mut rally, &on_gravel(Input { spin: 0.0, ..rolling(15.0, 0.0) }), 600);
        assert!(f64::from(-locked.forward) > 1.02 * level, "{locked:?} level {level}");
    }

    #[test]
    fn rolling_resistance_grows_with_speed_on_hard_surfaces_only() {
        let c = default_compound();
        let tarmac = rolling(15.0, 0.0).surface;
        let gravel = on_gravel(rolling(15.0, 0.0)).surface;
        assert_eq!(c.rolling_coefficient(&tarmac, 0.0), 0.0095);
        // Bosch's radial fit: 0.40e-7 per (km/h)², +0.001296 at 50 m/s (180 km/h).
        let at_50 = c.rolling_coefficient(&tarmac, 50.0);
        assert!((at_50 - (0.0095 + 0.40e-7 * 180.0 * 180.0)).abs() < 1e-6, "{at_50}");
        assert_eq!(c.rolling_coefficient(&gravel, 50.0), 0.018);
    }

    #[test]
    fn rolling_resistance_follows_the_material_class() {
        let c = default_compound();
        let tarmac = rolling(15.0, 0.0);
        let gravel = on_gravel(tarmac);
        assert_eq!(c.rolling_coefficient(&tarmac.surface, 0.0), 0.0095);
        assert_eq!(c.rolling_coefficient(&gravel.surface, 0.0), 0.018);
        // A blend is linear in its shares; a class past the table takes tarmac's (6 is no class: grass is 5 on soil).
        let half = Surface { class: [2, loose::GRAVEL_CLASS], blend: 0.5, ..tarmac.surface };
        assert!((c.rolling_coefficient(&half, 0.0) - 0.01375).abs() < 1e-7);
        assert_eq!(c.rolling_coefficient(&Surface { class: [9, 9], ..tarmac.surface }, 0.0), 0.0095);
        assert_eq!(c.rolling_coefficient(&Surface { class: [6, 6], ..tarmac.surface }, 0.0), 0.0095);
        // Class 5: ice on a hard surface, grass on soil.
        let class5 = Surface { class: [5, 5], ..tarmac.surface };
        assert_eq!(c.rolling_coefficient(&class5, 0.0), 0.0095);
        assert_eq!(c.rolling_coefficient(&Surface { soil_depth: [0.03; 2], ..class5 }, 0.0), 0.05);
        let mut t = Brush::new(c);
        let (on_tarmac, on_gravel) = (settle(&mut t, &tarmac, 300), settle(&mut t, &gravel, 300));
        assert!(
            (on_gravel.rolling_moment / on_tarmac.rolling_moment - 0.018 / (0.0095 + 5.184e-7 * 225.0)).abs() < 1e-3
        );
    }

    /// The brush of a 235/40R18-like type with a rim, at its reference pressure.
    fn rimmed() -> Brush {
        let ty = crate::catalogue::for_kind(0);
        let built = ty.build_at(&ty.reference_size(), None);
        Brush::new(built.compound).with_pressure(built.reference_kpa).with_flat(built.rim_radius, built.reference_kpa)
    }

    #[test]
    fn a_tyre_with_a_rim_is_the_tyre_it_was_while_it_is_whole() {
        let ty = crate::catalogue::for_kind(0);
        let built = ty.build_at(&ty.reference_size(), None);
        let (mut plain, mut rim) = (Brush::new(built.compound), rimmed());
        let x = Input { radius: 0.315, ..rolling(20.0, 0.05) };
        for _ in 0..200 {
            let (a, b) = (plain.contact(&x), rim.contact(&x));
            assert_eq!((a.forward, a.left, a.rolling_moment), (b.forward, b.left, b.rolling_moment));
            rim.tick(0.007);
        }
        assert_eq!((rim.deflation(), rim.rolling_radius(0.315)), (0.0, plain.rolling_radius(0.315)));
        assert_eq!(plain.vertical_force(0.02, 0.315), rim.vertical_force(0.02, 0.315));
    }

    #[test]
    fn a_cold_tyre_is_soft_and_not_damaged_and_warms_to_the_pressure_it_was_built_at() {
        let ty = crate::catalogue::for_kind(0);
        let mut thermal = ty.build(&ty.reference_size()).thermal.unwrap();
        thermal.inflation = tread::Inflation::Carcass { kpa: ty.pressure_kpa, reference_c: thermal.data.reference_c };
        let at = |c: f64| rimmed().with_thermal(thermal.on_stage(c, 20.0, 30.0));
        let (mut cold, warm, plain) = (at(35.0), at(ty.thermal.unwrap().reference_c), rimmed());
        assert_eq!(format!("{:?}", warm.compound), format!("{:?}", plain.compound));
        let kpa = |t: &Brush| t.pressure().unwrap() / 1000.0;
        assert!((kpa(&cold) - 183.0).abs() < 1.0 && kpa(&warm) == ty.pressure_kpa, "{}", kpa(&cold));
        let k = |t: &Brush| t.vertical_force(0.02, 0.315);
        assert!((k(&cold) / k(&warm) - 0.85).abs() < 0.01, "{}", k(&cold) / k(&warm));
        assert_eq!((cold.deflation(), cold.leaking()), (0.0, false));
        assert_eq!(cold.rolling_radius(0.315), plain.rolling_radius(0.315));
        // A rate the car states is the warm tyre's, whenever it is given.
        let mut stated = at(35.0);
        stated.set_vertical_spring(200_000.0);
        assert!((k(&stated) - 0.85 * 4000.0).abs() < 20.0, "{}", k(&stated));
        // Driven, it warms; cut, it loses the air it has.
        cold.rim_heat(20_000.0);
        for _ in 0..50_000 {
            if cold.tread_report().unwrap().carcass >= ty.thermal.unwrap().reference_c {
                break;
            }
            cold.contact(&rolling(25.0, 0.05));
            cold.tick(0.007);
        }
        assert!((kpa(&cold) - ty.pressure_kpa).abs() < 0.5 && cold.deflation() == 0.0, "{}", kpa(&cold));
        cold.set_deflation(0.5);
        assert!((kpa(&cold) - 0.5 * ty.pressure_kpa).abs() < 0.5 && cold.deflation() == 0.5);
    }

    #[test]
    fn measuring_the_same_charge_cold_or_hot_preserves_the_rated_spring() {
        let ty = crate::catalogue::for_kind(0);
        let at = |kpa, reference_c| {
            let mut p = ty.build(&ty.reference_size()).thermal.unwrap().on_stage(20.0, 20.0, 30.0);
            p.inflation = tread::Inflation::Carcass { kpa, reference_c };
            let mut tyre = rimmed().with_thermal(p);
            tyre.set_vertical_spring(200_000.0);
            tyre
        };
        // Same tyre, rated at 220 kPa. Gauge readings for one sealed charge at 20 and 60 °C.
        let cold = at(180.0, 20.0);
        let hot = at(218.39, 60.0);
        let load = |t: &Brush| t.vertical_force(0.02, 0.315);
        assert!(load(&cold) < 3600.0);
        assert!((load(&cold) - load(&hot)).abs() < 1.0);
        assert_eq!(cold.deflation(), 0.0);
    }

    #[test]
    fn on_soil_a_tyres_slip_stiffness_follows_a_leak_and_not_the_heat() {
        let ty = crate::catalogue::for_kind(3);
        let mut thermal = ty.build(&ty.reference_size()).thermal.unwrap();
        thermal.inflation = tread::Inflation::Carcass { kpa: ty.pressure_kpa, reference_c: thermal.data.reference_c };
        let slip = |t: &Brush| t.loose.as_ref().map(|l| (l.cal.cy0, l.cal.cx0)).unwrap();
        let mut cold = rally().with_thermal(thermal.on_stage(20.0, 20.0, 30.0));
        assert!(cold.compound.vertical.stiffness < rally().compound.vertical.stiffness);
        assert_eq!(slip(&cold), slip(&rally()));
        cold.set_deflation(0.9);
        assert!(slip(&cold).0 < 0.8 * slip(&rally()).0);
    }

    #[test]
    fn a_leaking_tyre_softens_rolls_on_a_smaller_radius_and_carries_the_load_on_its_rim() {
        let mut t = rimmed();
        let whole_k = t.vertical_force(0.02, 0.315);
        assert_eq!(t.pinch(0.01, 0.315, f32::INFINITY), 0.0);
        t.puncture(1.5);
        for _ in 0..(60.0 / 0.007) as usize {
            t.tick(0.007);
        }
        assert!(t.deflation() > 0.9, "{}", t.deflation());
        assert!(t.vertical_force(0.02, 0.315) < 0.5 * whole_k, "{} {}", t.vertical_force(0.02, 0.315), whole_k);
        // The belt keeps its length, so the wheel rolls almost as far a turn (`flat::ROLLING_LOSS`), however low its hub.
        assert!(t.rolling_radius(0.315) < ROLLS && t.rolling_radius(0.315) > 0.98 * ROLLS);
        // The rim takes what the wall cannot: a load far over the tyre's own stiffness is borne at a finite deflection.
        let x = Input { load: 8000.0, radius: 0.315, ..rolling(5.0, 0.0) };
        let f = settle(&mut t, &x, 400);
        assert!(f.forward.is_finite() && f.left.is_finite());
        // A locked flat wheel is held back by the rim's friction on the load, below a whole tyre's grip.
        let mut whole = rimmed();
        let slide = Input { spin: 0.0, ..x };
        let (flat_slide, whole_slide) = (settle(&mut t, &slide, 400), settle(&mut whole, &slide, 400));
        assert!(flat_slide.forward.abs() > 0.4 * x.load && flat_slide.forward.abs() < whole_slide.forward.abs());
        assert!(flat_slide.loaded_radius < 0.5 * (0.315 + 0.2286));
    }

    #[test]
    fn a_pinch_needs_the_crushed_layer_and_a_carried_deflation_starts_low() {
        let mut t = rimmed();
        let bottom = (0.315 - 0.2286 - crate::flat::FLANGE - crate::flat::CRUSHED_LAYER) as f32;
        assert_eq!(t.pinch(bottom - 0.001, 0.315, f32::INFINITY), 0.0);
        assert!(t.pinch(bottom + 0.02, 0.315, f32::INFINITY) > 1.0);
        t.set_deflation(0.6);
        assert!((t.deflation() - 0.6).abs() < 1e-6);
        t.tick(0.007);
        assert!(t.deflation() > 0.6, "a carried hole still leaks");
        t.renew();
        assert_eq!(t.deflation(), 0.0);
    }

    /// A tyre with the gravel table, as the catalogue builds one.
    fn rally() -> Brush {
        let ty = crate::catalogue::for_kind(3);
        let built = ty.build(&ty.reference_size());
        Brush::with_loose(built.compound, built.loose.unwrap()).with_flat(0.19, ty.pressure_kpa)
    }

    /// `x` on material classes `class` blended at `blend`, each with its soil `soil_depth` m deep.
    fn on(x: Input, class: [u32; 2], blend: f32, soil_depth: [f32; 2]) -> Input {
        Input { surface: Surface { class, blend, soil_depth, ..x.surface }, ..x }
    }

    #[test]
    fn a_trace_of_gravel_on_tarmac_changes_the_tyre_by_a_trace() {
        let side = |blend: f32| {
            let x = on(rolling(15.0, 0.05), [2, 1], blend, [0.0, 0.015]);
            settle(&mut rally(), &x, 600).left
        };
        let (tarmac, gravel) = (side(0.0), side(1.0));
        assert!((side(0.01) / tarmac - 1.0).abs() < 0.02, "{} {tarmac}", side(0.01));
        assert!((side(0.99) / gravel - 1.0).abs() < 0.03, "{} {gravel}", side(0.99));
        assert!(side(0.5).abs() < tarmac.abs() && side(0.5).abs() > gravel.abs());
    }

    /// Over two grounds at once a tyre holds no more than on the one that suits it better and no less than on the other,
    /// braking, sideways and locked.
    #[test]
    fn on_two_grounds_at_once_a_tyre_is_between_what_it_is_on_each() {
        use Ground::{Dirt, Grass, Gravel, Ice, OtherHard, Rough, Snow, Tarmac};
        let grounds =
            [(Tarmac, 2), (Gravel, 1), (Dirt, 4), (Grass, 5), (Rough, 0), (OtherHard, 0), (Snow, 3), (Ice, 5)];
        let runs = [rolling(15.0, 0.12), Input { spin: 0.95 * 15.0 / ROLLS, ..rolling(15.0, 0.0) }, {
            Input { spin: 0.0, ..rolling(15.0, 0.0) }
        }];
        for ty in crate::catalogue::types() {
            let built = ty.build(&ty.reference_size());
            let force = |x: &Input, [a, b]: [usize; 2], wet: usize, blend: f32| {
                let at = [grounds[a], grounds[b]].map(|(ground, class)| (class, ground.reference()[wet]));
                let surface = Surface {
                    class: at.map(|(class, _)| class),
                    blend,
                    friction: at.map(|(_, r)| r.friction as f32),
                    wetness: [wet as f32; 2],
                    soil_depth: at.map(|(_, r)| r.depth as f32),
                    ..Surface::default()
                };
                let mut tyre = Brush::with_loose(built.compound, built.loose.clone().unwrap());
                let f = settle(&mut tyre, &Input { surface, ..*x }, 200);
                f64::from(f.forward).hypot(f64::from(f.left))
            };
            for (x, wet) in runs.iter().flat_map(|x| [(x, 0), (x, 1)]) {
                let alone: Vec<f64> = (0..8).map(|g| force(x, [g; 2], wet, 0.0)).collect();
                for (a, b) in (0..8).flat_map(|a| (0..a).map(move |b| (a, b))) {
                    let (low, high) = (alone[a].min(alone[b]), alone[a].max(alone[b]));
                    let both = force(x, [a, b], wet, 0.5);
                    let name = &ty.name;
                    assert!((0.999 * low..1.001 * high).contains(&both), "{name} {a} {b}: {both} of {low} to {high}");
                }
            }
        }
    }

    #[test]
    fn the_steering_moment_turns_over_in_reverse() {
        let forward = settle(&mut Brush::new(default_compound()), &rolling(5.0, 0.05), 600);
        let x = rolling(5.0, 0.05);
        let back =
            settle(&mut Brush::new(default_compound()), &Input { v_forward: -x.v_forward, spin: -x.spin, ..x }, 600);
        assert!((back.left / forward.left - 1.0).abs() < 1e-3 && forward.moment_up > 5.0);
        assert!((back.moment_up / forward.moment_up + 1.0).abs() < 1e-3, "{back:?} {forward:?}");
    }

    /// Parked, the patch holds against being twisted up to its slide, near the 0.2-0.3 kN·m published loops reach; rolling,
    /// it gives the turn slip's small moment.
    #[test]
    fn a_tyre_turned_on_the_spot_resists_and_barely_does_rolling() {
        let mut t = Brush::new(default_compound());
        let parked = settle(&mut t, &Input { turn: 0.5, ..rolling(0.0, 0.0) }, 400);
        assert!((-350.0..-150.0).contains(&parked.moment_up), "{parked:?}");
        let rolling = settle(&mut t, &Input { turn: 0.5, ..rolling(10.0, 0.0) }, 400);
        assert!((-30.0..-3.0).contains(&rolling.moment_up), "{rolling:?}");
    }

    #[test]
    fn deep_water_lifts_the_tyre_on_gravel_too() {
        let side = |v: f32, h: f32| {
            let x = on(rolling(v, 0.2), [1, 1], 0.0, [0.015; 2]);
            let x = Input { surface: Surface { wetness: [1.0; 2], water_depth: Some(h), ..x.surface }, ..x };
            settle(&mut rally(), &x, 600).left
        };
        assert!((side(8.0, 0.02) / side(8.0, 0.0) - 1.0).abs() < 0.01, "slow, the tread drains it");
        assert!(side(28.0, 0.02) / side(28.0, 0.0) < 0.8);
    }

    #[test]
    fn a_snowbank_holds_the_car_back_and_a_flat_tyre_rolls_hard() {
        let x = rolling(15.0, 0.0);
        let bank = Input { surface: Surface { resistance: 0.15, ..x.surface }, ..x };
        assert!((settle(&mut rally(), &bank, 10).front_drag / (-0.15 * x.load) - 1.0).abs() < 1e-3);
        let mut flat = rally();
        let whole = settle(&mut flat, &x, 10).rolling_moment;
        Tyre::set_deflation(&mut flat, 1.0);
        let ratio = settle(&mut flat, &x, 10).rolling_moment / whole;
        assert!((5.0..7.0).contains(&ratio), "{ratio}");
    }
}
