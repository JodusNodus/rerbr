//! Our physical car (experimental, slice 1 of `notes/physical-car.md`): a rigid body on four corners, the
//! brush tyre, a torque-curve engine and an open-diff driveline, built from the car spec's core only and
//! stepped through the world–car contract on a fixed step. No NGP code and no NGP values: NGP is the
//! comparison, not the source. Values the core lacks are the documented defaults in [`defaults`].

pub mod aero;
pub mod build;
pub mod car;
pub mod defaults;
pub mod driveline;
pub mod math3;
pub mod support;
pub mod suspension;
pub mod tyre;

pub use car::Car;

/// Build the physical car from a spec. Any simulator-specific data a spec carries is dropped here, at the entry,
/// before anything reads the car: what follows sees the core only.
pub fn build(car: &rbr_car_spec::car::Car) -> Result<Car, String> {
    let car = rbr_car_spec::car::Car { namespaces: Default::default(), ..car.clone() };
    build::build_core(&car)
}
