//! The closeness tests (ours, `notes/physical-car.md` "Closeness tests"): the pad manoeuvres and the
//! straight-line schedules, the metrics ported from the harness scripts, and the report — all generic
//! over the world–car contract (`&mut dyn CarPhysics`, `&mut dyn WorldQuery`), so both NGP's car
//! (behind the contract in `rbr-standalone`) and the physical car run the same manoeuvres. This
//! crate depends on neither car's crate: `rbr-standalone --car-tests` wires them in.

pub mod manoeuvre;
pub mod metrics;
pub mod outcomes;
pub mod report;
mod road;
pub mod schedules;
pub mod trace;

pub use manoeuvre::{Kind, Manoeuvre, Pad, PadControl, PadSense};
pub use report::{Band, Report, Row};
pub use road::{Bumpy, Road};
