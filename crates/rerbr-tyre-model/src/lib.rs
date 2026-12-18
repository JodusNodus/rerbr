//! The tyre models' physics (ours, experimental): `brush` (brush-v1), `loose` (loose-v1), `thermal` and `bore`
//! over their own inputs, with `calibrate` and `tuning`. No `rbr-physics`: `rbr-tyre` keeps NGP's hook on this
//! crate (`notes/physical-car.md`, "Crates and dependency rules").

pub mod bore;
pub mod brush;
pub mod calibrate;
pub mod camber;
pub mod catalogue;
pub mod flat;
pub mod loose;
pub mod pressure;
pub mod thermal;
pub mod tread;
pub mod tuning;
pub mod wheel;
