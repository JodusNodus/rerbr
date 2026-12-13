//! Tyre models (ours, experimental): a model gives the contact patch's forces in place of NGP's sliding model's
//! (`rbr_physics::tyre::model`) in NGP's tyre step (the runner's `rbr_physics::step::models::Models`). [`model`] builds one by name for
//! a car's [`Wheel`]s; the host builds a fresh one at each start and asks it at each wheel's step.

pub mod car;
pub mod fit;
pub mod pack;

pub use rerbr_tyre_model::{bore, brush, calibrate, loose, thermal, tuning};

use rbr_physics::tyre::layout::{Setup, Table};
pub use rbr_physics::tyre::model::{ForceInput, ForceOutput, TyreModel as Model};
pub use tuning::Tuning;

/// One wheel's tyre as NGP's car init leaves it: the tables of its type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wheel {
    /// The tyre's address (its `CScratch`, the step's `this`), which names it at each step.
    pub tyre: u32,
    /// `ReferenceFriction`.
    pub reference_friction: f32,
    /// The load axis, N, and the tables over it: `CrnMyFct_L`, `TrctMyFct_L` (friction), `SlpPkCrn_L`, `SlpPkTrct_L`
    /// (peak slip), `CrnStf_L`, `TrctStf_L` (stiffness).
    pub load_axis: Vec<f32>,
    pub cornering_friction: Vec<f32>,
    pub traction_friction: Vec<f32>,
    pub cornering_peak_slip: Vec<f32>,
    pub traction_peak_slip: Vec<f32>,
    pub cornering_stiffness: Vec<f32>,
    pub traction_stiffness: Vec<f32>,
    /// The temperature axis, K, and `RubMyFct_T` over it.
    pub temperature_axis: Vec<f32>,
    pub rubber_friction: Vec<f32>,
    /// The air pressure axis, Pa, and the stiffness factor (`StfFct_P`) over it.
    pub pressure_axis: Vec<f32>,
    pub stiffness_factor: Vec<f32>,
    /// The type's friction per surface class (`load_surface_input`): base (`SFric`, `def+0x2c4`) and wet slope
    /// (`WetSlope`, `+0x2e0`) of classes 0-5, and its design wetness (`WetnessDesign`, `+0x2dc`). Zero unless the host
    /// reads them.
    pub class_friction: [f32; 6],
    pub class_wet_slope: [f32; 6],
    pub design_wetness: f32,
    /// The setup's geometry and carcass lateral stiffness (`CarcassStiffnessLateral`, `CarcassRadius`,
    /// `TreadDepth`, `TreadWidth`, `CarcassWidth`, `SideWallHeight`, `CarcassThickness`, `TreadCoverage`,
    /// `PressureRatio`), as NGP's car init left them; 0 where the source does not state them.
    pub carcass_stiffness_lateral: f32,
    /// The carcass torsional stiffness, N·m/rad (the definition's `CarcassStiffnessTorsional`); 0 where
    /// unstated, in which case the sticking model's longitudinal spring falls back to the traction
    /// stiffness at the load.
    pub carcass_stiffness_torsional: f32,
    pub carcass_radius: f32,
    pub tread_depth: f32,
    pub tread_width: f32,
    pub carcass_width: f32,
    pub sidewall_height: f32,
    pub carcass_thickness: f32,
    pub tread_coverage: f32,
    pub pressure_ratio: f32,
    /// The wheel state's vertical stiffness (N/m) and tread elasticity, as the tyre preset's wheel words
    /// scaled by the car's ratio left them; 0 unless the host states them (a pack-built wheel does).
    pub vertical_stiffness: f32,
    pub tread_elasticity: f32,
}

impl Wheel {
    /// The tyre at `tyre` with the type `setup`.
    pub fn new(tyre: u32, setup: &Setup) -> Wheel {
        let entries = |t: &Table| (0..t.count() as i32).filter_map(|i| t.at(i)).collect();
        Wheel {
            tyre,
            reference_friction: setup.reference_friction,
            load_axis: entries(&setup.load_axis),
            cornering_friction: entries(&setup.cornering_friction_by_load),
            traction_friction: entries(&setup.traction_friction_by_load),
            cornering_peak_slip: entries(&setup.cornering_peak_slip_by_load),
            traction_peak_slip: entries(&setup.traction_peak_slip_by_load),
            cornering_stiffness: entries(&setup.cornering_stiffness_by_load),
            traction_stiffness: entries(&setup.traction_stiffness_by_load),
            temperature_axis: entries(&setup.temperature_axis),
            rubber_friction: entries(&setup.rubber_friction_by_temperature),
            pressure_axis: entries(&setup.pressure_axis),
            stiffness_factor: entries(&setup.stiffness_factor_by_pressure),
            carcass_stiffness_lateral: setup.carcass_stiffness_lateral,
            carcass_stiffness_torsional: setup.carcass_stiffness_torsional,
            carcass_radius: setup.carcass_radius,
            tread_depth: setup.tread_depth,
            tread_width: setup.tread_width,
            carcass_width: setup.carcass_width,
            sidewall_height: setup.sidewall_height,
            carcass_thickness: setup.carcass_thickness,
            tread_coverage: setup.tread_coverage,
            pressure_ratio: setup.pressure_ratio,
            ..Wheel::default()
        }
    }

    /// Whether it is NGP's damp tarmac tyre (kind 1): design wetness 0.5 and tarmac its best class (the damp gravel
    /// tyre, kind 4, has design wetness 0.5 and gravel best).
    pub fn is_damp_tarmac(&self) -> bool {
        let tarmac = self.class_friction[brush::TARMAC_CLASS as usize];
        self.design_wetness == 0.5 && self.class_friction.iter().all(|&f| f <= tarmac)
    }

    /// The type's thin-film loss on a wet hard surface: a tarmac tyre's (tarmac stated and its best class: kinds 0-2)
    /// by its design wetness ([`brush::tarmac_thin_film_loss`]), any other tyre's [`brush::THIN_FILM_LOSS`].
    pub fn thin_film_loss(&self) -> f64 {
        let tarmac = self.class_friction[brush::TARMAC_CLASS as usize];
        match tarmac > 0.0 && self.class_friction.iter().all(|&f| f <= tarmac) {
            true => brush::tarmac_thin_film_loss(f64::from(self.design_wetness)),
            false => brush::THIN_FILM_LOSS,
        }
    }

    /// Whether it is NGP's snow tyre (kind 6), which is studded: the only one better on snow than on tarmac.
    pub fn is_studded(&self) -> bool {
        self.class_friction[loose::SNOW_CLASS as usize] > self.class_friction[brush::TARMAC_CLASS as usize]
    }
}

/// The names [`model`] takes.
pub const NAMES: [&str; 2] = ["ngp", "brush"];

/// The tyre model `name` for a car with these wheels, the brush tuned by `tuning`: `None` for `ngp` (NGP's sliding
/// model runs as it is).
pub fn model(name: &str, wheels: &[Wheel], tuning: &Tuning) -> Result<Option<Box<dyn Model>>, String> {
    match name {
        "ngp" => Ok(None),
        "brush" => Ok(Some(Box::new(car::Brush::new(wheels, tuning)?))),
        _ => Err(format!("tyre model {name}: one of {}", NAMES.join(", "))),
    }
}
