//! Our physical car (experimental, slice 1 of `notes/physical-car.md`): a rigid body on four corners, the
//! brush tyre, an engine through `rbr-engine`'s `Model` (the `curve` model by default, `realistic` selectable
//! in [`BuildOptions`]) and a driveline with the diffs by kind, built from the car spec's core only and
//! stepped through the world–car contract on a fixed step. No NGP code and no NGP values: NGP is the
//! comparison, not the source. Values the core lacks are the documented defaults in [`defaults`].

pub mod aero;
pub mod build;
pub mod car;
pub mod defaults;
pub mod driveline;
pub mod support;
pub mod suspension;
pub mod tyre;

pub use car::Car;

/// What a build chooses beyond the spec's core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildOptions {
    /// The engine model `rbr-engine` runs for the car, by name (`curve` or `realistic` in the library;
    /// `ngp` is NGP's port and not available here).
    pub engine: String,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions { engine: "curve".to_string() }
    }
}

/// Build the physical car from a spec, with the default options. Any simulator-specific data a spec carries is
/// dropped here, at the entry, before anything reads the car: what follows sees the core only.
pub fn build(car: &rbr_car_spec::car::Car) -> Result<Car, String> {
    build_with(car, &BuildOptions::default())
}

/// Build the physical car from a spec with `options` (see [`build`]).
pub fn build_with(car: &rbr_car_spec::car::Car, options: &BuildOptions) -> Result<Car, String> {
    let car = rbr_car_spec::car::Car { namespaces: Default::default(), ..car.clone() };
    build::build_core(&car, options)
}
