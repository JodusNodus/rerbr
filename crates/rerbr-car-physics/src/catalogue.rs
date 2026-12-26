//! The tyres a physical car is built on: the tyre catalogue's type for a tyre kind (`rerbr_tyre_model::catalogue`),
//! sized per axle by the spec. The one place the drive, the closeness tests and the launcher's setup figures take them.

use rbr_car_spec::car::{Car, Source};
use rerbr_tyre_model::catalogue::{for_kind, Built, Size, Type};
use rerbr_tyre_model::wheel::{Brush, Tyre};

/// [`sized_on`] the Pro set's type for the tyre `kind`.
pub fn sized(spec: &Car, kind: u32, surface: &str, setup: Option<&str>) -> Result<[Built; 4], String> {
    sized_on(spec, for_kind(kind), surface, setup)
}

/// The spec's per-axle tyre sizes on the catalogue's type `ty`, the spec resolved for `surface` (its
/// variant and `setup`, or its default setup, as the build resolves it); what an axle does not state comes from the
/// type's reference size, and a wheel's running pressure (`corners[w].tyre_pressure`, Pa) from the type's reference
/// pressure. A pack states the tread, not the section: the section from the type's tread ratio.
pub fn sized_on(spec: &Car, ty: &Type, surface: &str, setup: Option<&str>) -> Result<[Built; 4], String> {
    let variant = spec.variant_for(surface).map(str::to_owned);
    let spec = spec.resolve(variant.as_deref(), setup.or_else(|| spec.default_setup_for(surface)))?;
    let reference = ty.reference_size();
    Ok(std::array::from_fn(|i| {
        let axle = &spec.tyres[i / 2];
        let tread = axle.tread_width.filter(|w| *w > 0.0);
        let width = axle.width.filter(|w| *w > 0.0).or(tread.map(|t| t / ty.reference.tread_ratio));
        let radius = axle.radius.or(spec.tyre_radius).filter(|r| *r > 0.0);
        let size = match (width, radius) {
            (None, None) => reference,
            _ => Size {
                width: width.unwrap_or(reference.width),
                radius: radius.unwrap_or(reference.radius),
                rim_radius: axle.rim_radius.or_else(|| {
                    if ty.loose.is_some() && spec.source == Some(Source::Ngp) {
                        pack_rim(&spec, i / 2, radius?, ty.reference.rim_radius / ty.reference.radius)
                    } else {
                        None
                    }
                }),
                tread_width: tread,
                vertical_stiffness: axle.vertical_stiffness,
            },
        };
        ty.build_at(&size, spec.corners[i].tyre_pressure.map(|p| p / 1000.0))
    }))
}

/// A loose-surface pack can state a very narrow studded tread or a wide gravel
/// tread on the same wheel. Scale the catalogue rim with the outside diameter,
/// independent of tread width. Round to a nominal inch size and leave an estimated
/// 15 mm beyond the larger disc on this axle for the barrel and caliper.
fn pack_rim(spec: &Car, axle: usize, radius: f64, rim_ratio: f64) -> Option<f64> {
    const HALF_INCH: f64 = 0.0127;
    let disc = (2 * axle..2 * axle + 2).filter_map(|i| crate::build::disc_radius(spec, i)).reduce(f64::max);
    let minimum = disc.map_or(0.0, |r| ((r + 0.015) / HALF_INCH).ceil());
    let rim = (radius * rim_ratio / HALF_INCH).round().max(minimum) * HALF_INCH;
    (rim > 0.0 && rim < radius).then_some(rim)
}

/// The four wheels' tyres from [`sized`]: the brush on the compound, with the loose tyre where the type has one and
/// the thermal model where it has one.
pub fn boxes(built: &[Built; 4]) -> [Box<dyn Tyre>; 4] {
    std::array::from_fn(|i| {
        let t = &built[i];
        let brush = match &t.loose {
            Some(loose) => Brush::with_loose(t.compound, loose.clone()),
            None => Brush::new(t.compound),
        }
        .with_pressure(t.pressure_kpa)
        .with_flat(t.rim_radius, t.reference_kpa);
        Box::new(match t.thermal {
            Some(params) => brush.with_thermal(params),
            None => brush,
        }) as Box<dyn Tyre>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_pack_rims_clear_both_brakes_and_do_not_follow_tread_width() {
        let mut spec = Car::new("pack");
        spec.source = Some(Source::Ngp);
        spec.tyre_radius = Some(0.31);
        spec.tyres[0].tread_width = Some(0.20);
        spec.tyres[1].tread_width = Some(0.11);
        let wheels = sized(&spec, 6, "snow", None).unwrap();
        assert_eq!(wheels[0].rim_radius, wheels[2].rim_radius);
        assert!(wheels[0].compound.calibration.fz0 > wheels[2].compound.calibration.fz0);
        // The larger caliper on the right sets the minimum for the axle.
        spec.brakes.wheels[1].effective_radius = Some(0.15);
        let gravel = sized(&spec, 3, "gravel", None).unwrap();
        assert_eq!(gravel[0].rim_radius, gravel[1].rim_radius);
        assert!(gravel[0].rim_radius > 0.15 / 0.83 + 0.015);
        assert!(gravel[0].rim_radius < 0.31);
        spec.tyres[0].rim_radius = Some(0.21);
        assert_eq!(sized(&spec, 3, "gravel", None).unwrap()[0].rim_radius, 0.21);
    }
}
