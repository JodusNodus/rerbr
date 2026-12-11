//! Our physical car (experimental, slice 1 of `notes/physical-car.md`): a rigid body on four corners, an
//! engine through `rbr-engine`'s `Model` (the `curve` model by default, `realistic` selectable in
//! [`BuildOptions`]) and a driveline with the diffs by kind, built from the car spec's core only and
//! stepped through the world–car contract on a fixed step. The tyre is not part of the car (decision 2):
//! the caller supplies the four wheel tyres behind `rerbr-tyre-model`'s car-neutral interface, and [`build`]
//! supplies the library's default brush compound. No NGP code and no NGP values: NGP is the comparison, not
//! the source. Values the core lacks are the documented defaults in [`defaults`].

use rerbr_tyre_model::wheel::Tyre;

pub mod aero;
pub mod build;
pub mod car;
pub mod defaults;
pub mod driveline;
pub mod support;
pub mod suspension;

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

/// The default tyres: the tyre-model library's built-in brush compound on each wheel.
pub fn default_tyres() -> [Box<dyn Tyre>; 4] {
    std::array::from_fn(|_| {
        Box::new(rerbr_tyre_model::wheel::Brush::new(rerbr_tyre_model::wheel::default_compound())) as Box<dyn Tyre>
    })
}

/// Build the physical car from a spec on the default brush compound, with the default engine model. Any
/// simulator-specific data a spec carries is dropped here, at the entry, before anything reads the car:
/// what follows sees the core only.
pub fn build(car: &rbr_car_spec::car::Car) -> Result<Car, String> {
    build_with_tyres(car, default_tyres())
}

/// Build the physical car from a spec on the caller's four wheel tyres (`[left front, right front, left
/// rear, right rear]`), every model of our physics library: our brush on any compound, or NGP's tyre, with
/// the default engine model.
pub fn build_with_tyres(car: &rbr_car_spec::car::Car, tyres: [Box<dyn Tyre>; 4]) -> Result<Car, String> {
    build_with_tyres_and_options(car, tyres, &BuildOptions::default())
}

/// Build the physical car from a spec on the default brush compound, with `options`.
pub fn build_with(car: &rbr_car_spec::car::Car, options: &BuildOptions) -> Result<Car, String> {
    build_with_tyres_and_options(car, default_tyres(), options)
}

/// Build the physical car from a spec on the caller's tyres with `options` (see [`build_with_tyres`] and
/// [`build_with`]).
pub fn build_with_tyres_and_options(
    car: &rbr_car_spec::car::Car,
    tyres: [Box<dyn Tyre>; 4],
    options: &BuildOptions,
) -> Result<Car, String> {
    let car = rbr_car_spec::car::Car { namespaces: Default::default(), ..car.clone() };
    build::build_core(&car, tyres, options)
}
