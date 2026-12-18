//! The tyres a physical car is built on: the tyre catalogue's type for a tyre kind (`rerbr_tyre_model::catalogue`),
//! sized per axle by the spec. The one place the drive, the closeness tests and the launcher's setup figures take them.

use rerbr_tyre_model::catalogue::{for_kind, Built, Size};
use rerbr_tyre_model::wheel::{Brush, Tyre};

/// The spec's per-axle tyre sizes on the catalogue's type for the tyre `kind`, the spec resolved for `surface` (its
/// variant and `setup`, or its default setup, as the build resolves it); what an axle does not state comes from the
/// type's reference size, and a wheel's running pressure (`corners[w].tyre_pressure`, Pa) from the type's reference
/// pressure. A pack states the tread, not the section: the section from the type's tread ratio.
pub fn sized(
    spec: &rbr_car_spec::car::Car,
    kind: u32,
    surface: &str,
    setup: Option<&str>,
) -> Result<[Built; 4], String> {
    let variant = spec.variant_for(surface).map(str::to_owned);
    let spec = spec.resolve(variant.as_deref(), setup.or_else(|| spec.default_setup_for(surface)))?;
    let ty = for_kind(kind);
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
                rim_radius: axle.rim_radius,
                tread_width: tread,
                vertical_stiffness: axle.vertical_stiffness,
            },
        };
        ty.build_at(&size, spec.corners[i].tyre_pressure.map(|p| p / 1000.0))
    }))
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
