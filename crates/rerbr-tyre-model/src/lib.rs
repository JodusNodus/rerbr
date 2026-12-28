//! The tyre models' physics (ours): `brush` (brush-v1), `loose` (loose-v1), `thermal` and `bore`
//! over their own inputs. No `rbr-physics` (`notes/physical-car.md`, "Crates and dependency rules").

pub mod bore;
pub mod brush;
pub mod camber;
pub mod catalogue;
pub mod flat;
pub mod grip;
pub mod loose;
pub mod pressure;
pub mod rig;
pub mod thermal;
pub mod tread;
pub mod wheel;
