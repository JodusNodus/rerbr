//! The tyre models' physics (ours): `brush` (brush-v1), `loose` (loose-v1), `thermal` and `bore`
//! over their own inputs, with `tuning`. No `rbr-physics` (`notes/physical-car.md`, "Crates and dependency rules").

pub mod bore;
pub mod brush;
pub mod camber;
pub mod catalogue;
pub mod flat;
pub mod loose;
pub mod pressure;
pub mod thermal;
pub mod tread;
pub mod tuning;
pub mod wheel;
