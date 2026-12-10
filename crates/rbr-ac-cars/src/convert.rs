//! AC cars onto packs, the entry points: [`convert_synth`] is the launcher's path (the baseline is the median of the
//! nearest seven installed packs, AC's values only), [`convert`] a donor's, [`convert_spec`] the spec path (AC to a
//! `CarSpec` with the derived groups, then the fill onto the one nearest installed pack). The pack writing itself is
//! `rbr_ngp_car::fill`'s.
use crate::car::AcCar;
use crate::spec::to_spec;
use rbr_car_spec::CarSpec;
use std::path::Path;

pub use rbr_ngp_car::fill::Report;

/// Converts `car` onto a copy of the donor pack at `donor`, written to `out`.
pub fn convert(car: &AcCar, donor: &Path, out: &Path) -> Result<Report, String> {
    rbr_ngp_car::fill::from_donor(&to_spec(car), donor, out)
}

/// Converts `car` onto a baseline made from the installed NGP cars nearest it (`fill`'s median): no donor.
pub fn convert_synth(car: &AcCar, corpus: &[rbr_ngp_car::fill::Peer], out: &Path) -> Result<Report, String> {
    let spec = to_spec(car);
    let want = rbr_ngp_car::fill::Want::from_spec(&spec);
    rbr_ngp_car::fill::from_median(&spec, &want, corpus, out)
}

/// The spec onto the pack of the installed NGP car nearest it.
pub fn convert_spec(spec: &CarSpec, corpus: &[rbr_ngp_car::fill::Peer], out: &Path) -> Result<Report, String> {
    rbr_ngp_car::fill::adapt(spec, corpus, out)
}
