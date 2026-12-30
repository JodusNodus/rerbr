//! Our physical car (experimental, slice 1 of `notes/physical-car.md`): a rigid body on four corners, an
//! engine through `rbr-engine`'s `Model` (the `realistic` model by default, `curve` selectable in
//! [`BuildOptions`]) and a driveline with the diffs by kind, built from the car spec's core only and
//! stepped through the world–car contract on a fixed step. The tyre is not part of the car (decision 2):
//! the caller supplies the four wheel tyres behind `rerbr-tyre-model`'s car-neutral interface in
//! [`BuildOptions`], whose default is the library's brush compound. No NGP code and no NGP values: NGP is the comparison, not
//! the source. Values the core lacks are the documented defaults in [`defaults`].

use rerbr_tyre_model::wheel::Tyre;

pub mod aero;
pub mod aids;
pub mod air;
pub mod brakes;
pub mod build;
pub mod car;
pub mod catalogue;
pub mod compliance;
pub mod damage;
pub mod defaults;
pub mod driveline;
pub mod figures;
pub mod kinematics;
pub mod obstacle;
pub mod support;
pub mod suspension;
mod turn;
mod wake;

pub use car::{Car, Resets, RimRead, StrutRead, WheelLoads, WheelSound};
pub use damage::Effects;

/// What a build chooses beyond the spec's core: the four wheel tyres (`[left front, right front, left rear,
/// right rear]`, any of our tyre models: our brush on any compound), the engine
/// model `rbr-engine` runs, by name (`curve` or `realistic`; `ngp` is NGP's port and not available here),
/// and the car's named variant and setup ([`Car::resolve`]), resolved before the build reads any field.
/// The defaults are the `tarmac` variant (by [`Car::variant_for`]) and its `default-<variant>` setup: for a
/// car without variants that is its base car.
pub struct BuildOptions {
    pub tyres: [Box<dyn Tyre>; 4],
    pub engine: String,
    pub variant: Option<String>,
    pub setup: Option<String>,
}

impl Default for BuildOptions {
    /// The library's default brush compound on each wheel and the `realistic` engine.
    fn default() -> Self {
        BuildOptions { tyres: default_tyres(), engine: "realistic".to_string(), variant: None, setup: None }
    }
}

/// The default tyres: the tyre-model library's built-in brush compound on each wheel.
pub fn default_tyres() -> [Box<dyn Tyre>; 4] {
    std::array::from_fn(|_| {
        Box::new(rerbr_tyre_model::wheel::Brush::new(rerbr_tyre_model::wheel::default_compound())) as Box<dyn Tyre>
    })
}

/// Build the physical car from a spec with the default options.
pub fn build(car: &rbr_car_spec::car::Car) -> Result<Car, String> {
    build_with(car, BuildOptions::default())
}

/// Build the physical car from a spec with `options`. Any simulator-specific data a spec carries is dropped
/// here, at the entry, before anything reads the car: what follows sees the core only.
pub fn build_with(car: &rbr_car_spec::car::Car, options: BuildOptions) -> Result<Car, String> {
    let variant = options.variant.clone().or_else(|| car.variant_for("tarmac").map(str::to_owned));
    let setup = options.setup.clone().or_else(|| {
        variant.as_ref().and_then(|v| car.setups.contains_key(&format!("default-{v}")).then(|| format!("default-{v}")))
    });
    // The surface the fallbacks at the wheel are chosen for: loose where the variant is built for gravel or snow
    // and not tarmac; tarmac otherwise (no variant, or one for any surface).
    let loose = variant.as_ref().and_then(|v| car.variants.get(v)).is_some_and(|v| {
        let on = |s: &str| v.surfaces.iter().any(|x| x == s);
        (on("gravel") || on("snow")) && !on("tarmac")
    });
    let mut resolved = car.resolve(variant.as_deref(), setup.as_deref())?;
    // A balance bar shares out the pedal's force only, so a handbrake the car does not state is sized on its own balance,
    // before the setup's.
    if resolved.brakes.handbrake_torque.is_none() {
        let own = car.resolve(variant.as_deref(), None)?;
        resolved.brakes.handbrake_torque = build::handbrake_torque(&own.brakes);
    }
    let car = rbr_car_spec::car::Car { namespaces: Default::default(), ..resolved };
    build::build_core(&car, options, loose)
}
