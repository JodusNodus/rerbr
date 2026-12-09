//! AC cars onto packs, the entry points: [`convert_synth`] is the launcher's path (the baseline is the median of the
//! nearest seven installed packs, AC's values only), [`convert`] a donor's, [`convert_spec`] the spec path (AC to a
//! `CarSpec` with the derived groups, then `ngp_adapter::adapt` on the one nearest installed pack).
use crate::car::AcCar;
use crate::ngp_adapter;
use crate::spec::to_spec;
use rbr_car_spec::CarSpec;
use std::path::Path;

pub use crate::ngp_adapter::Report;

/// Converts `car` onto a copy of the donor pack at `donor`, written to `out`.
pub fn convert(car: &AcCar, donor: &Path, out: &Path) -> Result<Report, String> {
    ngp_adapter::from_donor(&to_spec(car), donor, out)
}

/// Converts `car` onto a baseline made from the installed NGP cars nearest it (`synth`): no donor.
pub fn convert_synth(car: &AcCar, corpus: &[crate::corpus::Peer], out: &Path) -> Result<Report, String> {
    ngp_adapter::from_median(&to_spec(car), &crate::synth::Want::from_car(car), corpus, out)
}

/// The spec onto the pack of the installed NGP car nearest it.
pub fn convert_spec(spec: &CarSpec, corpus: &[crate::corpus::Peer], out: &Path) -> Result<Report, String> {
    ngp_adapter::adapt(spec, corpus, out)
}
