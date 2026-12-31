//! The tyres a physical car is built on: the tyre catalogue's type for a tyre kind (`rerbr_tyre_model::catalogue`),
//! sized per axle by the spec. The one place the drive, the closeness tests and the launcher's setup figures take them.

use rbr_car_spec::car::{Car, Setup, Source, WHEELS};
use rerbr_tyre_model::catalogue::{for_kind, Built, Size, Type};
use rerbr_tyre_model::wheel::{Brush, Tyre};

/// Gauge Pa for cars predating starting pressures. The allowance for warming is an
/// estimate from the stage trials. Snow has no thermal model. A missing setting
/// gets a representative rally start, independent of the selected compound.
fn starting_pressure_pa(surface: &str, legacy_pa: Option<f64>) -> f64 {
    match surface {
        "snow" => legacy_pa.unwrap_or(230_000.0),
        "gravel" => legacy_pa.map_or(200_000.0, |p| (p - 20_000.0).max(170_000.0)),
        _ => legacy_pa.map_or(180_000.0, |p| (p - 20_000.0).max(160_000.0)),
    }
}

fn in_range(car: &Car, wheel: &str, mut pa: f64) -> f64 {
    let get = |field: &str| car.setup.get(&format!("corners.{wheel}.{field}"));
    if let Some(range) = get("tyre_start_pressure").or_else(|| get("tyre_pressure")) {
        if let Some(min) = range.min {
            pa = pa.max(min);
        }
        if let Some(max) = range.max {
            pa = pa.min(max);
        }
    }
    // Guard malformed data. Only the empirical force factors saturate at the
    // narrower fit limits, so the gauge still shows the requested fill.
    pa.clamp(100_000.0, 350_000.0)
}

/// A saved Physical setup includes its old defaults. Carry a wheel's adjustment
/// across to the new default once, keeping the running pressure intact for NGP.
pub fn migrate_setup(car: &Car, surface: &str, setup: &mut Setup) -> Result<(), String> {
    let defaults = car.resolve(car.variant_for(surface), car.default_setup_for(surface))?;
    for (wheel, corner) in WHEELS.into_iter().zip(&defaults.corners) {
        let start = format!("corners.{wheel}.tyre_start_pressure");
        if let Some(value) = setup.patch.get_mut(&start) {
            if let Some(pa) = value.as_f64() {
                let limited = in_range(&defaults, wheel, pa);
                if limited != pa {
                    *value = limited.into();
                }
            }
            continue;
        }
        let old = format!("corners.{wheel}.tyre_pressure");
        let saved = setup.patch.get(&old).and_then(|v| v.as_f64());
        let base = corner.tyre_start_pressure.unwrap_or_else(|| starting_pressure_pa(surface, corner.tyre_pressure));
        let pa = match (saved, corner.tyre_pressure) {
            (Some(p), Some(was)) => base + (p - was),
            (Some(p), None) => starting_pressure_pa(surface, Some(p)),
            _ => base,
        };
        let pa = in_range(&defaults, wheel, pa);
        setup.patch.insert(start, pa.into());
    }
    Ok(())
}

/// [`sized_on`] the Pro set's type for the tyre `kind`.
pub fn sized(spec: &Car, kind: u32, surface: &str, setup: Option<&str>) -> Result<[Built; 4], String> {
    sized_on(spec, for_kind(kind), surface, setup)
}

/// The spec's per-axle tyre sizes on the catalogue's type `ty`, the spec resolved for `surface` (its
/// variant and `setup`, or its default setup, as the build resolves it); what an axle does not state comes from the
/// type's reference size. The tyre's spring rating stays at the catalogue reference.
pub fn sized_on(spec: &Car, ty: &Type, surface: &str, setup: Option<&str>) -> Result<[Built; 4], String> {
    fit(spec, ty, surface, setup, true)
}

/// Reproduce the historical GT86 and landing comparisons with their original
/// running-pressure calibration. Only the research examples use this build.
pub fn historical(spec: &Car, ty: &Type, surface: &str, setup: Option<&str>) -> Result<[Built; 4], String> {
    fit(spec, ty, surface, setup, false)
}

fn fit(spec: &Car, ty: &Type, surface: &str, setup: Option<&str>, starting: bool) -> Result<[Built; 4], String> {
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
        let corner = &spec.corners[i];
        if !starting {
            return ty.build_at(&size, corner.tyre_pressure.map(|p| p / 1000.0));
        }
        let pa = corner.tyre_start_pressure.unwrap_or_else(|| starting_pressure_pa(surface, corner.tyre_pressure));
        let mut built = ty.build(&size);
        built.start_kpa = Some(in_range(&spec, WHEELS[i], pa) / 1000.0);
        built
    }))
}

/// A loose-surface pack can state a very narrow studded tread or a wide gravel
/// tread on the same wheel. Scale the catalogue rim with the outside diameter,
/// independent of tread width. Round to a nominal inch size and leave an estimated
/// 15 mm beyond the larger disc on this axle for the barrel and caliper.
fn pack_rim(spec: &Car, axle: usize, radius: f64, rim_ratio: f64) -> Option<f64> {
    const HALF_INCH: f64 = 0.0127; // m, by definition
    let disc = (2 * axle..2 * axle + 2).filter_map(|i| crate::build::disc_radius(spec, i)).reduce(f64::max);
    let minimum = disc.map_or(0.0, |r| ((r + 0.015) / HALF_INCH).ceil());
    let rim = (radius * rim_ratio / HALF_INCH).round().max(minimum) * HALF_INCH;
    (rim > 0.0 && rim < radius).then_some(rim)
}

/// The four wheels' tyres from [`sized`].
pub fn boxes(built: &[Built; 4]) -> [Box<dyn Tyre>; 4] {
    std::array::from_fn(|i| Box::new(brush(&built[i])) as Box<dyn Tyre>)
}

/// A fitted tyre with the same pressure, rim, soil and tread models for driving and for the rig.
pub fn brush(t: &Built) -> Brush {
    let brush = match &t.loose {
        Some(loose) => Brush::with_loose(t.compound, loose.clone()),
        None => Brush::new(t.compound),
    }
    .with_pressure(t.pressure_kpa)
    .with_flat(t.rim_radius, t.reference_kpa);
    let brush = match t.thermal {
        Some(params) => brush.with_thermal(params),
        None => brush,
    };
    match t.start_kpa {
        Some(kpa) => brush.with_start_pressure(kpa),
        None => brush,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brake_heat_changes_the_charge_until_the_tyres_are_renewed() {
        let mut car = Car::new("test");
        car.corners[0].tyre_start_pressure = Some(185_000.0);
        for kind in [0, 2, 3] {
            let mut t = sized(&car, kind, if kind == 3 { "gravel" } else { "tarmac" }, None).unwrap();
            t[0].thermal = t[0].thermal.map(|p| p.on_stage(35.0, 20.0, 30.0));
            let mut tyre = brush(&t[0]);
            let initial = tyre.pressure().unwrap();
            tyre.rim_heat(20_000.0);
            for _ in 0..2000 {
                tyre.airborne(0.007, 30.0, 0.315);
                tyre.tick(0.007);
            }
            assert!(tyre.pressure().unwrap() > initial, "kind {kind}");
            assert!(!tyre.leaking());
            tyre.renew();
            assert_eq!(tyre.pressure(), Some(initial));
        }
    }

    #[test]
    fn starting_pressure_changes_a_whole_tyre_but_not_its_crushed_rubber() {
        let mut car = Car::new("test");
        car.corners[0].tyre_start_pressure = Some(160_000.0);
        car.corners[1].tyre_start_pressure = Some(320_000.0);
        for (kind, surface) in [(2, "tarmac"), (6, "snow")] {
            let [mut soft, mut hard, ..] = sized(&car, kind, surface, None).unwrap().each_ref().map(brush);
            assert_eq!(hard.pressure(), Some(320_000.0));
            for tyre in [&mut soft, &mut hard] {
                tyre.set_vertical_spring(200_000.0);
            }
            assert!(hard.vertical_force(0.015, 0.315) > soft.vertical_force(0.015, 0.315));
            for tyre in [&mut soft, &mut hard] {
                tyre.set_deflation(1.0);
            }
            assert!(hard.rim_force(0.15, 0.315) > 0.0);
            assert_eq!(hard.vertical_force(0.15, 0.315), soft.vertical_force(0.15, 0.315));
        }
    }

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
